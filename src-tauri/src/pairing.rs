//! Pairing with devices that hand out a key when their button is pressed and show a
//! certificate no authority signed, such as a Philips Hue bridge (`auth: {"pair": …}`).
//!
//! The usual certificate check refuses such a device. Whichever certificate it shows while
//! the user pairs is remembered beside its key in the vault, and from then on only a device
//! that proves it holds that certificate gets the key. The rest of the app keeps the
//! system's TLS; only these clients use rustls, which can ask us before anything is sent.
//!
//! A device found over Bonjour is saved by its `.local` name, so it is found again after the
//! router gives it another address, and the certificate shows it's the same one.
use crate::package_manifest::{Auth, Pair, PAIRABLE};
use reqwest::{Client, Url};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;
use tokio::sync::Notify;

/// How long the user has to press the button, and how often the device is asked meanwhile.
const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(400) } else { Duration::from_secs(60) };
const EVERY: Duration = if cfg!(test) { Duration::from_millis(20) } else { Duration::from_secs(2) };
const REPLY_LIMIT: usize = 64 * 1024;

/// The TLS error when the device that answers isn't the paired one.
const OTHER: &str = "another certificate";
/// Why a request to a paired device failed, in fixed text: its address may now be another
/// device's, as when two share one.
pub(crate) fn failure(error: &reqwest::Error) -> &'static str {
    let mut cause: Option<&dyn std::error::Error> = Some(error);
    while let Some(e) = cause {
        if e.to_string().contains(OTHER) {
            return "Another device answers at this address, or the device was reset. If it was, pair it again in Settings.";
        }
        cause = e.source();
    }
    "Server unreachable"
}

/// Accepts one certificate, or on pairing whichever comes first and then only that one.
#[derive(Debug)]
struct Pinned {
    accept: Mutex<Option<String>>,
    provider: Arc<CryptoProvider>,
}
impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, cert: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let seen: String = Sha256::digest(cert).iter().map(|b| format!("{b:02x}")).collect();
        if *lock(&self.accept).get_or_insert_with(|| seen.clone()) == seen {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(OTHER.into()))
        }
    }
    // The handshake proves that the device holds the certificate's key.
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn pinned(accept: Option<String>) -> Result<(Client, Arc<Pinned>), String> {
    let failed = || "Could not set up TLS for this device.".to_string();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let pin = Arc::new(Pinned { accept: Mutex::new(accept), provider: provider.clone() });
    let config = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().map_err(|_| failed())?
        .dangerous().with_custom_certificate_verifier(pin.clone()).with_no_client_auth();
    let client = Client::builder()
        .user_agent(crate::connections::USER_AGENT)
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        // The device is on this network, whatever proxy the system uses for the rest.
        .no_proxy()
        .use_preconfigured_tls(config)
        .build()
        .map_err(|_| failed())?;
    Ok((client, pin))
}

/// A client that trusts the first certificate it meets.
#[cfg(test)]
pub(crate) fn first_seen() -> Result<Client, String> {
    Ok(pinned(None)?.0)
}

/// The client for a paired device: it talks only to the one with that certificate. Kept,
/// because small devices take long over each new TLS connection.
pub(crate) fn client(pin: &str) -> Result<Client, String> {
    static CLIENTS: LazyLock<Mutex<HashMap<String, Client>>> = LazyLock::new(Default::default);
    let mut clients = lock(&CLIENTS);
    if let Some(found) = clients.get(pin) {
        return Ok(found.clone());
    }
    let (new, _) = pinned(Some(pin.to_owned()))?;
    clients.insert(pin.to_owned(), new.clone());
    Ok(new)
}

/// Asks the device for a key until its button is pressed. Returns the key and the
/// certificate's fingerprint.
async fn ask(base: &Url, pair: &Pair, cancel: &Notify) -> Result<(String, String), String> {
    let (client, pin) = pinned(None)?;
    let url = base.join(&pair.path).map_err(|_| "Invalid pairing route")?;
    let asking = async {
        loop {
            let sent = client.post(url.clone()).json(&pair.body).send().await;
            let mut reply = sent.map_err(|_| "The device doesn’t answer. Check its address and that it’s on the same network.")?;
            let mut body = Vec::new();
            while let Some(piece) = reply.chunk().await.map_err(|_| "Connection interrupted")? {
                if body.len() + piece.len() > REPLY_LIMIT {
                    return Err("That isn’t the device this widget pairs with.".to_string());
                }
                body.extend_from_slice(&piece);
            }
            let reply: Value = serde_json::from_slice(&body).map_err(|_| "That isn’t the device this widget pairs with.")?;
            if let Some(key) = reply.pointer(&pair.key).and_then(Value::as_str).filter(|k| !k.is_empty() && k.len() <= 1024 && !k.chars().any(char::is_control)) {
                let seen = lock(&pin.accept).clone().ok_or("The device showed no certificate.")?;
                return Ok((key.to_owned(), seen));
            }
            tokio::time::sleep(EVERY).await;
        }
    };
    tokio::select! {
        result = tokio::time::timeout(PATIENCE, asking) => result.map_err(|_| "The button wasn’t pressed in time. Try again.")?,
        _ = cancel.notified() => Err("Pairing was cancelled.".into()),
    }
}

/// A widget's pairing, for the connection type the form shows.
fn pair_of(kind: &str, source_type: Option<&str>) -> Result<Pair, String> {
    match crate::package_store::lookup(kind).and_then(|(info, _)| info.manifest.sources).map(|s| s.auth_for(source_type)) {
        Some(Auth::Pair(pair)) => Ok(pair),
        _ => Err("This widget doesn’t pair with a device.".into()),
    }
}
fn settings_only(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" { Ok(()) } else { Err("Open Settings to pair a device.".into()) }
}
fn address_of(address: &str) -> Result<Url, String> {
    let base = crate::connections::endpoint(address)?;
    if base.scheme() == "https" { Ok(base) } else { Err("A paired device is reached over https.".into()) }
}

/// Pairings that wait for a button, by `kind|address`, so Cancel reaches the right one.
static WAITING: LazyLock<Mutex<HashMap<String, Arc<Notify>>>> = LazyLock::new(Default::default);

/// Pairs with the device at `address` and saves its key and certificate. Settings only.
#[tauri::command]
pub async fn device_pair(window: tauri::WebviewWindow, kind: String, source_type: Option<String>, address: String) -> Result<(), String> {
    settings_only(&window)?;
    let (pair, base) = (pair_of(&kind, source_type.as_deref())?, address_of(&address)?);
    let (account, cancel) = (format!("{kind}|{base}"), Arc::new(Notify::new()));
    if let Some(earlier) = lock(&WAITING).insert(account.clone(), cancel.clone()) {
        earlier.notify_one();
    }
    let result = ask(&base, &pair, &cancel).await;
    let mut waiting = lock(&WAITING);
    if waiting.get(&account).is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
        waiting.remove(&account);
    }
    drop(waiting);
    let (key, pin) = result?;
    crate::vault::set_paired(&kind, &base, key, pin)?;
    crate::widget_host::invalidate(&kind, &base);
    Ok(())
}

/// Ends a pairing that waits for the button.
#[tauri::command]
pub fn device_pair_cancel(window: tauri::WebviewWindow, kind: String, address: String) -> Result<(), String> {
    settings_only(&window)?;
    if let Some(cancel) = lock(&WAITING).remove(&format!("{kind}|{}", address_of(&address)?)) {
        cancel.notify_one();
    }
    Ok(())
}

/// Whether the device at this address is already paired.
#[tauri::command]
pub fn device_paired(window: tauri::WebviewWindow, kind: String, address: String) -> Result<bool, String> {
    settings_only(&window)?;
    let saved = crate::vault::get(&kind, &address_of(&address)?)?;
    Ok(saved.pin.is_some() && saved.key.is_some())
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    /// The `.local` name to save as the connection's address.
    pub host: String,
    pub label: String,
}
/// The devices of this kind on the network. Blocking: it listens for a few seconds.
fn find(service: &str) -> Result<Vec<Found>, String> {
    use crate::bonjour::{browse_once, host_name, resolve, BROWSE, LIMIT};
    let mut found: Vec<Found> = Vec::new();
    for instance in browse_once(service, BROWSE)?.iter().take(LIMIT) {
        let Some(host) = resolve(service, instance).and_then(|r| r.host).map(|h| host_name(&h)) else { continue };
        // Each interface announces the same device; keep one.
        if found.iter().all(|f| f.host != host) {
            found.push(Found { host, label: instance.name.clone() });
        }
    }
    found.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(found)
}
/// Looks for devices this widget pairs with, for the form's **Find device**.
#[tauri::command]
pub async fn device_find(window: tauri::WebviewWindow, kind: String, source_type: Option<String>) -> Result<Vec<Found>, String> {
    settings_only(&window)?;
    let service = pair_of(&kind, source_type.as_deref())?.find.filter(|f| PAIRABLE.contains(&f.as_str())).ok_or("Type the device’s address.")?;
    tauri::async_runtime::spawn_blocking(move || find(&service)).await.map_err(|_| "Couldn’t look for devices.")?
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    /// A device whose certificate names nothing useful. Returns its address and what it was
    /// asked, with the key it was shown; it gives `answers` in turn, then repeats the last.
    pub(crate) fn device(answers: Vec<&'static str>) -> (Url, Arc<Mutex<Vec<String>>>) {
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["001788fffe000000".to_owned()]).unwrap().self_signed(&key).unwrap();
        let config = Arc::new(rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().unwrap()
            .with_no_client_auth().with_single_cert(vec![cert.der().clone()], rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap()).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = Url::parse(&format!("https://{}/", listener.local_addr().unwrap())).unwrap();
        let heard = Arc::new(Mutex::new(Vec::new()));
        let log = heard.clone();
        std::thread::spawn(move || {
            let mut turn = 0;
            while let Ok((stream, _)) = listener.accept() {
                let mut tls = BufReader::new(rustls::StreamOwned::new(rustls::ServerConnection::new(config.clone()).unwrap(), stream));
                loop {
                    let (mut first, mut key, mut length) = (String::new(), String::new(), 0);
                    if tls.read_line(&mut first).unwrap_or(0) == 0 {
                        break;
                    }
                    loop {
                        let mut line = String::new();
                        if tls.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                            break;
                        }
                        let (name, value) = line.trim().split_once(": ").unwrap();
                        match name.to_ascii_lowercase().as_str() {
                            "content-length" => length = value.parse().unwrap(),
                            "x-device-key" => key = value.into(),
                            _ => {}
                        }
                    }
                    let mut body = vec![0; length];
                    tls.read_exact(&mut body).unwrap();
                    log.lock().unwrap().push(format!("{} {} key={key}", first.trim().trim_end_matches(" HTTP/1.1"), String::from_utf8_lossy(&body)).replace("  ", " "));
                    let answer = answers[turn.min(answers.len() - 1)];
                    turn += 1;
                    let _ = write!(tls.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{answer}", answer.len());
                    let _ = tls.get_mut().flush();
                }
            }
        });
        (base, heard)
    }
    fn pair() -> Pair {
        serde_json::from_value(json!({"path": "api", "body": {"app": "d"}, "key": "/0/success/username", "header": "x-device-key", "prompt": "Press it"})).unwrap()
    }
    fn block<T>(work: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(work)
    }

    #[test]
    fn the_key_comes_with_the_button_and_goes_only_to_the_paired_device() {
        let (base, heard) = device(vec![r#"[{"error":{"type":101}}]"#, r#"[{"success":{"username":"key-one"}}]"#, "{}"]);
        let (key, pin) = block(ask(&base, &pair(), &Notify::new())).unwrap();
        assert_eq!((key.as_str(), pin.len()), ("key-one", 64));
        let get = |pin: &str, to: &Url| block(async { client(pin).unwrap().get(to.clone()).header("x-device-key", &key).send().await }).is_ok();
        assert!(get(&pin, &base) && get(&pin, &base));
        let (stranger, asked) = device(vec!["{}"]);
        assert!(!get(&pin, &stranger), "the same address, another certificate");
        let refused = block(async { client(&pin).unwrap().get(stranger.clone()).send().await }).unwrap_err();
        assert!(failure(&refused).starts_with("Another device answers"), "{refused:?}");
        assert!(asked.lock().unwrap().is_empty(), "the key never left");
        assert_eq!(*heard.lock().unwrap(), ["POST /api {\"app\":\"d\"} key=", "POST /api {\"app\":\"d\"} key=", "GET / key=key-one", "GET / key=key-one"]);
        assert!(!get(&pin, &Url::parse(&base.as_str().replace("https", "http")).unwrap()), "never without TLS");
    }

    #[test]
    fn pairing_ends_without_a_button_or_when_cancelled_and_names_the_cause() {
        let (base, _) = device(vec!["[]"]);
        assert_eq!(block(ask(&base, &pair(), &Notify::new())).unwrap_err(), "The button wasn’t pressed in time. Try again.");
        let cancel = Notify::new();
        cancel.notify_one();
        assert_eq!(block(ask(&base, &pair(), &cancel)).unwrap_err(), "Pairing was cancelled.");
        let (other, _) = device(vec!["<html>"]);
        assert_eq!(block(ask(&other, &pair(), &Notify::new())).unwrap_err(), "That isn’t the device this widget pairs with.");
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(block(ask(&Url::parse(&format!("https://{gone}/")).unwrap(), &pair(), &Notify::new())).unwrap_err().starts_with("The device doesn’t answer"));
    }

    #[test]
    fn only_https_addresses_pair() {
        assert!(address_of("https://001788fffe123456.local/").is_ok());
        assert!(address_of("http://192.168.1.20/").is_err());
    }
}
