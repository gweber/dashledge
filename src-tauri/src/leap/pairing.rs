//! Pairing with a Lutron bridge, ported from pylutron-caseta's `pairing.py`.
//!
//! The pairing port (8083) accepts Lutron's public app identity. After the bridge's
//! button is pressed it reports `PhysicalAccess`, signs a CSR for a key made here, and
//! returns the certificate and its CA. The key never leaves this computer: it goes into the
//! vault with the certificate, under the connection's `kind|leap://host`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use tokio::io::BufReader;
use tokio::sync::Notify;

use super::{assets, read_line, tls, write_line, Identity, Session, WRONG_CA};

/// The pairing port on Caseta and RA3 bridges.
pub const PAIR_PORT: u16 = 8083;
/// How long the bridge waits for its button, as in pylutron-caseta.
const BUTTON_TIMEOUT: Duration = if cfg!(test) { Duration::from_millis(500) } else { Duration::from_secs(180) };
const REPLY_TIMEOUT: Duration = if cfg!(test) { Duration::from_secs(2) } else { Duration::from_secs(10) };
/// The name the bridge lists this pairing under in the Lutron app.
const DISPLAY_NAME: &str = "Campo-Deck";
const LINE_LIMIT: usize = 64 * 1024;

/// What pairing returns: the identity to save and the bridge's LEAP version.
pub struct Paired {
    pub identity: Identity,
    pub version: Value,
}

/// A new RSA-2048 key, made in memory and never stored outside the vault, as an
/// rcgen key pair that signs with ring. Lutron bridges sign RSA requests, and ring
/// can't generate RSA keys, so the `rsa` crate makes it from ring's system random.
fn new_key() -> Result<rcgen::KeyPair, String> {
    use rsa::pkcs8::EncodePrivateKey;
    let key = rsa::PrivateKey::new(&mut SystemRng, 2048).map_err(|_| "Couldn’t make a pairing key.")?;
    let pkcs8 = key.to_pkcs8_der().map_err(|_| "Couldn’t make a pairing key.")?;
    rcgen::KeyPair::try_from(pkcs8.as_bytes()).map_err(|_| "Couldn’t make a pairing key.".into())
}

/// ring's system random source, as the RNG the `rsa` crate asks for.
struct SystemRng;
#[derive(Debug)]
struct RandomFailed;
impl std::fmt::Display for RandomFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("the system random source failed")
    }
}
impl std::error::Error for RandomFailed {}
impl rsa::rand_core::TryRng for SystemRng {
    type Error = RandomFailed;
    fn try_next_u32(&mut self) -> Result<u32, RandomFailed> {
        let mut b = [0; 4];
        self.try_fill_bytes(&mut b)?;
        Ok(u32::from_le_bytes(b))
    }
    fn try_next_u64(&mut self) -> Result<u64, RandomFailed> {
        let mut b = [0; 8];
        self.try_fill_bytes(&mut b)?;
        Ok(u64::from_le_bytes(b))
    }
    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), RandomFailed> {
        ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), dst).map_err(|_| RandomFailed)
    }
}
impl rsa::rand_core::TryCryptoRng for SystemRng {}

fn csr(key: &rcgen::KeyPair) -> Result<String, String> {
    let mut params = rcgen::CertificateParams::default();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params.distinguished_name.push(rcgen::DnType::CommonName, DISPLAY_NAME);
    params.serialize_request(key).and_then(|r| r.pem()).map_err(|_| "Couldn’t make the pairing request.".into())
}

/// The pairing port's identity and the CAs to try, in order.
pub struct Lap {
    pub identity: Identity,
    /// Trusted when the bridge's pairing certificate isn't from `identity.ca` (RA3).
    pub fallback_ca: Option<String>,
}

impl Lap {
    pub fn lutron() -> Lap {
        Lap {
            identity: Identity { key: assets::LAP_KEY.into(), cert: assets::LAP_CERT.into(), ca: assets::LAP_CA.into() },
            fallback_ca: Some(assets::LUTRON_ROOT_CA.into()),
        }
    }
}

/// Pairs with the bridge at `host`. `ready` runs once the bridge is waiting for its
/// button; `cancel` ends the wait.
pub async fn pair(host: &str, pair_port: u16, leap_port: u16, lap: &Lap, cancel: Arc<Notify>, ready: impl Fn()) -> Result<Paired, String> {
    let key = new_key()?;
    let request = csr(&key)?;
    let first = tls::client_config(&lap.identity.key, &lap.identity.cert, &lap.identity.ca)?;
    let (signed, ca_override) = match exchange(host, pair_port, first, &request, &cancel, &ready).await {
        Err(error) if error == WRONG_CA && lap.fallback_ca.is_some() => {
            let root = lap.fallback_ca.clone().unwrap();
            let config = tls::client_config(&lap.identity.key, &lap.identity.cert, &root)?;
            // An RA3 processor: its LEAP port is signed by the root, not the CA it returns.
            (exchange(host, pair_port, config, &request, &cancel, &ready).await?, Some(root))
        }
        other => (other?, None),
    };
    let identity = Identity { key: key.serialize_pem(), cert: signed.0, ca: ca_override.unwrap_or(signed.1) };
    let version = ping(host, leap_port, &identity).await?;
    Ok(Paired { identity, version })
}

/// On the pairing port: wait for the button, send the CSR, return (certificate, CA).
async fn exchange(host: &str, port: u16, config: Arc<rustls::ClientConfig>, request: &str, cancel: &Notify, ready: &impl Fn()) -> Result<(String, String), String> {
    let stream = super::connect(host, port, config).await?;
    let (read, mut write) = tokio::io::split(stream);
    let mut read = BufReader::new(read);
    ready();
    let pressed = async {
        loop {
            let message = next(&mut read).await?;
            let status = message["Header"]["ContentType"].as_str().is_some_and(|t| t.starts_with("status;"));
            let access = message["Body"]["Status"]["Permissions"].as_array().is_some_and(|p| p.iter().any(|v| v == "PhysicalAccess"));
            if status && access {
                return Ok::<(), String>(());
            }
        }
    };
    tokio::select! {
        result = tokio::time::timeout(BUTTON_TIMEOUT, pressed) => result.map_err(|_| "The bridge’s button wasn’t pressed in time. Try again.")??,
        _ = cancel.notified() => return Err("Pairing was cancelled.".into()),
    }
    let message = json!({
        "Header": {"RequestType": "Execute", "Url": "/pair", "ClientTag": "get-cert"},
        "Body": {"CommandType": "CSR", "Parameters": {"CSR": request, "DisplayName": DISPLAY_NAME, "DeviceUID": "000000000000", "Role": "Admin"}}
    });
    write_line(&mut write, &message).await?;
    let answer = tokio::time::timeout(REPLY_TIMEOUT, async {
        loop {
            let message = next(&mut read).await?;
            if message["Header"]["ClientTag"] == "get-cert" {
                return Ok::<Value, String>(message);
            }
        }
    })
    .await
    .map_err(|_| "The bridge didn’t sign the pairing request.")??;
    let result = &answer["Body"]["SigningResult"];
    match (result["Certificate"].as_str(), result["RootCertificate"].as_str()) {
        (Some(cert), Some(ca)) if cert.len() < 16 * 1024 && ca.len() < 16 * 1024 => Ok((cert.to_string(), ca.to_string())),
        _ => Err("The bridge refused the pairing request.".into()),
    }
}

async fn next<R: tokio::io::AsyncBufRead + Unpin>(read: &mut R) -> Result<Value, String> {
    loop {
        let line = read_line(read, LINE_LIMIT).await?.ok_or("The bridge closed the pairing connection.")?;
        if let Ok(message) = serde_json::from_slice::<Value>(&line) {
            if message.is_object() {
                return Ok(message);
            }
        }
    }
}

/// Opens a session with a paired identity and asks the bridge's LEAP version.
pub async fn ping(host: &str, port: u16, identity: &Identity) -> Result<Value, String> {
    let session = Session::open(host, port, identity, Arc::new(|_| {})).await?;
    let answer = session.request("ReadRequest", "/server/1/status/ping", None).await;
    session.close();
    let answer = answer?;
    if !super::status_ok(&answer) {
        return Err("The bridge refused this pairing. Pair again.".into());
    }
    Ok(answer["Body"]["PingResponse"]["LEAPVersion"].clone())
}

/// Pairings in progress, by `kind|address`, so Cancel reaches the right one.
fn waiting() -> &'static Mutex<HashMap<String, Arc<Notify>>> {
    static WAITING: OnceLock<Mutex<HashMap<String, Arc<Notify>>>> = OnceLock::new();
    WAITING.get_or_init(Default::default)
}

/// Pairs a connection and saves its identity. Settings only; the package must use
/// lutron-leap auth.
#[tauri::command]
pub async fn leap_pair(window: tauri::WebviewWindow, kind: String, address: String) -> Result<Value, String> {
    if window.label() != "settings" {
        return Err("Open Settings to pair a bridge.".into());
    }
    let base = crate::connections::endpoint(&address)?;
    if !super::uses_leap(&kind) {
        return Err("This widget doesn’t pair with a Lutron bridge.".into());
    }
    let (host, port) = super::host_port(&base)?;
    let account = format!("{kind}|{base}");
    let cancel = Arc::new(Notify::new());
    if let Some(earlier) = waiting().lock().unwrap().insert(account.clone(), cancel.clone()) {
        earlier.notify_one();
    }
    let result = pair(&host, PAIR_PORT, port, &Lap::lutron(), cancel.clone(), || {}).await;
    {
        let mut map = waiting().lock().unwrap();
        if map.get(&account).is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
            map.remove(&account);
        }
    }
    let paired = result?;
    super::save(&kind, &base, &paired.identity)?;
    crate::widget_host::invalidate(&kind, &base);
    Ok(json!({"ok": true, "leapVersion": paired.version}))
}

/// Whether this connection's bridge is already paired: a saved key, certificate and CA.
/// The form uses it so re-adding a bridge doesn't need its button again.
#[tauri::command]
pub fn leap_paired(window: tauri::WebviewWindow, kind: String, address: String) -> Result<bool, String> {
    if window.label() != "settings" {
        return Err("Open Settings to pair a bridge.".into());
    }
    let base = crate::connections::endpoint(&address)?;
    if !super::uses_leap(&kind) {
        return Ok(false);
    }
    Ok(super::identity(&kind, &base).is_ok())
}

/// Ends a pairing that is waiting for the bridge's button.
#[tauri::command]
pub fn leap_pair_cancel(kind: String, address: String) -> Result<(), String> {
    let base = crate::connections::endpoint(&address)?;
    if let Some(cancel) = waiting().lock().unwrap().remove(&format!("{kind}|{base}")) {
        cancel.notify_one();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leap::tests::{bridge, pki, reply, Pki};

    /// The CA signs whatever CSR the mock pairing port receives.
    fn sign(pki: &Pki, csr: &str) -> String {
        use rcgen::{CertificateParams, CertificateSigningRequestParams, KeyPair};
        let ca_key = KeyPair::from_pem(&pki.ca_key).unwrap();
        let ca = CertificateParams::from_ca_cert_pem(&pki.ca).unwrap().self_signed(&ca_key).unwrap();
        CertificateSigningRequestParams::from_pem(csr).unwrap().signed_by(&ca, &ca_key).unwrap().pem()
    }

    fn status(permissions: &[&str]) -> String {
        json!({"Header": {"ContentType": "status;plurality=single", "StatusCode": "200 OK"}, "Body": {"Status": {"Permissions": permissions}}}).to_string()
    }

    // Checked with the system's OpenSSL, which Windows doesn't have. The CSR is built
    // by rcgen and ring, the same on every system.
    #[cfg(unix)]
    #[test]
    fn the_key_is_rsa_2048_and_the_csr_verifies() {
        let key = new_key().unwrap();
        let request = csr(&key).unwrap();
        let mut child = std::process::Command::new("/usr/bin/openssl")
            .args(["req", "-verify", "-noout", "-text"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(request.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        assert!(text.contains("verify OK") || text.contains("verify ok"), "{text}");
        assert!(text.contains("2048 bit") && text.contains("CN=Campo-Deck") || text.contains("CN = Campo-Deck"), "{text}");
    }

    #[test]
    fn pairing_waits_for_the_button_then_saves_a_working_identity() {
        let pki = pki();
        let signer = pki.clone();
        let (pair_port, push) = bridge(&pki, move |r| {
            assert_eq!(r["Header"]["Url"], "/pair");
            assert_eq!(r["Body"]["Parameters"]["DisplayName"], DISPLAY_NAME);
            let cert = sign(&signer, r["Body"]["Parameters"]["CSR"].as_str().unwrap());
            vec![json!({"Header": {"ClientTag": "get-cert", "StatusCode": "200 OK"}, "Body": {"SigningResult": {"Certificate": cert, "RootCertificate": signer.ca}}}).to_string()]
        });
        let (leap_port, _) = bridge(&pki, |r| vec![reply(&r, json!({"PingResponse": {"LEAPVersion": 1.123}}))]);
        push.send(status(&["Public"])).unwrap();
        push.send(status(&["Public", "PhysicalAccess"])).unwrap();
        let lap = Lap { identity: pki.client.clone(), fallback_ca: None };
        let ready = std::sync::atomic::AtomicBool::new(false);
        let paired = tauri::async_runtime::block_on(pair("127.0.0.1", pair_port, leap_port, &lap, Arc::new(Notify::new()), || ready.store(true, std::sync::atomic::Ordering::SeqCst))).unwrap();
        assert!(ready.load(std::sync::atomic::Ordering::SeqCst));
        assert_eq!(paired.version, json!(1.123));
        assert_eq!(paired.identity.ca, pki.ca);
        assert!(paired.identity.cert.contains("CERTIFICATE") && !paired.identity.key.is_empty());
    }

    #[test]
    fn a_button_nobody_presses_times_out_and_cancel_ends_the_wait() {
        let pki = pki();
        let lap = Lap { identity: pki.client.clone(), fallback_ca: None };
        let (port, _) = bridge(&pki, |_| vec![]);
        let error = tauri::async_runtime::block_on(pair("127.0.0.1", port, 1, &lap, Arc::new(Notify::new()), || {})).err().unwrap();
        assert_eq!(error, "The bridge’s button wasn’t pressed in time. Try again.");

        let (port, _) = bridge(&pki, |_| vec![]);
        let cancel = Arc::new(Notify::new());
        let later = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            later.notify_one();
        });
        let error = tauri::async_runtime::block_on(pair("127.0.0.1", port, 1, &lap, cancel, || {})).err().unwrap();
        assert_eq!(error, "Pairing was cancelled.");
    }

    #[test]
    fn a_pairing_port_from_another_ca_tries_the_fallback_root() {
        let (pki, other) = (pki(), pki());
        let (port, push) = bridge(&pki, |_| vec![]);
        // The first CA is wrong; the fallback is the bridge's real one, so the second
        // attempt gets as far as waiting for the button.
        let lap = Lap { identity: Identity { ca: other.ca.clone(), ..pki.client.clone() }, fallback_ca: Some(pki.ca.clone()) };
        let _ = push;
        let error = tauri::async_runtime::block_on(pair("127.0.0.1", port, 1, &lap, Arc::new(Notify::new()), || {})).err().unwrap();
        assert_eq!(error, "The bridge’s button wasn’t pressed in time. Try again.", "the fallback CA got as far as the button");
    }
}
