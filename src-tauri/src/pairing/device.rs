//! The device at the other end: TLS that remembers its certificate, and the request that
//! asks for a key.
//!
//! The usual certificate check refuses such a device. The rest of the app keeps the system's
//! TLS; only these clients use rustls, which can ask us before anything is sent.
use super::core::{Button, Refusal};
use crate::package_manifest::Pair;
use reqwest::{Client, Url};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, SignatureScheme};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard};
use std::time::Duration;

/// How often the device is asked while the user walks to it.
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

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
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

/// A device not yet paired, at an address the user gave.
pub(super) struct Unpaired {
    client: Client,
    shown: Arc<Pinned>,
    url: Url,
    body: BTreeMap<String, Value>,
}
impl Unpaired {
    pub fn at(base: &Url, pair: &Pair) -> Result<Self, String> {
        let (client, shown) = pinned(None)?;
        let url = base.join(&pair.path).map_err(|_| "Invalid pairing route")?;
        Ok(Self { client, shown, url, body: pair.body.clone() })
    }
}
impl Button for Unpaired {
    async fn ask(&self) -> Result<Value, Refusal> {
        let mut reply = self.client.post(self.url.clone()).json(&self.body).send().await.map_err(|_| Refusal::Unreachable)?;
        let mut body = Vec::new();
        while let Some(piece) = reply.chunk().await.map_err(|_| Refusal::Interrupted)? {
            if body.len() + piece.len() > REPLY_LIMIT {
                return Err(Refusal::Stranger);
            }
            body.extend_from_slice(&piece);
        }
        serde_json::from_slice(&body).map_err(|_| Refusal::Stranger)
    }
    fn certificate(&self) -> Option<String> {
        lock(&self.shown.accept).clone()
    }
    async fn pause(&self) {
        tokio::time::sleep(EVERY).await;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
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
}
