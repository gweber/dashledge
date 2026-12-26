//! The HTTP clients that reach a connection, and the CA certificate one may trust.
use reqwest::Client;
use serde_json::{json, Value};
use std::{sync::OnceLock, time::Duration};

/// Sent on every request to a connection: sign-ins, Test, plugin data, actions, images
/// and streams. Some servers refuse a request without a `name/version` User-Agent, and
/// reqwest sends none by default. CrowdSec's Local API refuses a machine sign-in unless
/// the header splits on `/` into exactly two parts.
pub(crate) const USER_AGENT: &str = concat!("Dashledge/", env!("CARGO_PKG_VERSION"));

/// Trusts the system's roots and follows no redirects.
pub(super) fn http() -> &'static Client {
    static CLIENT: OnceLock<Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        Client::builder()
            .user_agent(USER_AGENT)
            .timeout(Duration::from_secs(5))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("HTTP client")
    })
}
pub(crate) fn validate_ca(bytes: &[u8]) -> Result<Vec<reqwest::Certificate>, String> {
    let certs = reqwest::Certificate::from_pem_bundle(bytes)
        .map_err(|_| "Invalid CA certificate")?;
    if certs.is_empty() {
        return Err("Missing CA certificate".into());
    }
    Ok(certs)
}

/// A client that trusts a connection's saved CA certificate, as well as the system roots.
pub(super) fn ca_client(pem: &str) -> Result<Client, String> {
    let mut builder = Client::builder()
        .user_agent(USER_AGENT)
        .timeout(Duration::from_secs(5))
        .redirect(reqwest::redirect::Policy::none());
    for cert in validate_ca(pem.as_bytes())? {
        builder = builder.add_root_certificate(cert);
    }
    builder
        .build()
        .map_err(|_| "Could not load the CA certificate".into())
}

/// Subject and expiry of the first certificate in a PEM bundle. Returns null fields when
/// they can't be read. Parsed here rather than by an `openssl` tool, which Windows lacks.
pub(super) fn describe_certificate(pem: &str) -> Value {
    let (subject, expires) = certificate_fields(pem.as_bytes()).unzip();
    json!({"subject": subject, "expires": expires, "count": validate_ca(pem.as_bytes()).map(|c| c.len()).unwrap_or(0)})
}

/// The first certificate's subject, as RFC 4514 text, and its expiry, as RFC 3339.
fn certificate_fields(pem: &[u8]) -> Option<(String, String)> {
    let (_, block) = x509_parser::pem::parse_x509_pem(pem).ok()?;
    let cert = block.parse_x509().ok()?;
    let subject = cert.subject().to_string();
    let expires = chrono::DateTime::from_timestamp(cert.validity().not_after.timestamp(), 0)?.to_rfc3339();
    Some((subject, expires))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An HTTPS server whose certificate names only its IP address, signed by a private
    /// CA, as Dashledge Host Helper's is, and valid from yesterday for `days`. Answers
    /// every request with `{}`.
    fn ip_only_server(days: i64) -> (u16, String) {
        use rcgen::{BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, SanType};
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let ca_key = KeyPair::generate().unwrap();
        let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.distinguished_name.push(DnType::CommonName, "Helper test CA");
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(Vec::<String>::new()).unwrap();
        params.subject_alt_names.push(SanType::IpAddress("127.0.0.1".parse().unwrap()));
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        // rcgen's default dates start in 1975, before macOS's limit on certificate life applies.
        let now = time::OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::days(1);
        params.not_after = now + time::Duration::days(days - 1);
        let cert = params.signed_by(&key, &ca, &ca_key).unwrap();
        let config = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(rustls::crypto::ring::default_provider()))
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(cert.der().to_vec())], PrivateKeyDer::try_from(key.serialize_der()).unwrap())
            .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(config));
        let port = crate::websocket::tests::server(move |stream| {
            let acceptor = acceptor.clone();
            async move {
                let Ok(mut tls) = acceptor.accept(stream).await else { return };
                let mut buf = [0u8; 1024];
                let _ = tls.read(&mut buf).await;
                let _ = tls.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}").await;
                let _ = tls.shutdown().await;
            }
        });
        (port, ca.pem())
    }

    #[test]
    fn a_saved_ca_trusts_a_server_known_only_by_its_ip_address() {
        // Host Helper's certificates last 801 days, under the 825 macOS allows.
        let (port, ca) = ip_only_server(801);
        let url = format!("https://127.0.0.1:{port}/v1/system");
        let trusted = tauri::async_runtime::block_on(async { ca_client(&ca).unwrap().get(&url).send().await });
        assert_eq!(trusted.map(|r| r.status().as_u16()).map_err(|e| e.to_string()), Ok(200));
        let untrusted = tauri::async_runtime::block_on(async { http().get(&url).send().await });
        assert!(untrusted.is_err(), "the system roots don't know the helper's CA");
    }

    /// macOS refuses a server certificate valid for more than 825 days, even under a
    /// saved private CA. Host Helper 0.1.0's lasted three years, and no Mac could connect.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_refuses_a_certificate_that_lasts_too_long() {
        let (port, ca) = ip_only_server(3 * 365);
        let url = format!("https://127.0.0.1:{port}/");
        let reply = tauri::async_runtime::block_on(async { ca_client(&ca).unwrap().get(&url).send().await });
        assert!(reply.is_err(), "macOS changed its limit: {reply:?}");
    }

    /// Reads `DASHLEDGE_HELPER_URL` with the CA at `DASHLEDGE_HELPER_CA` and the token on
    /// stdin, as a saved Host Helper connection does. Run by hand against a real helper.
    #[test]
    #[ignore]
    fn probe_host_helper() {
        let url = std::env::var("DASHLEDGE_HELPER_URL").unwrap();
        let ca = std::fs::read_to_string(std::env::var("DASHLEDGE_HELPER_CA").unwrap()).unwrap();
        let mut token = String::new();
        std::io::stdin().read_line(&mut token).unwrap();
        let reply = tauri::async_runtime::block_on(async { ca_client(&ca).unwrap().get(&url).bearer_auth(token.trim()).send().await }).map_err(|e| format!("{e:?}")).unwrap();
        println!("{url} → {}", reply.status());
        assert!(reply.status().is_success());
    }

    #[test]
    fn a_saved_certificate_shows_its_subject_and_expiry_without_openssl() {
        let mut params = rcgen::CertificateParams::new(vec!["goliath.local".into()]).unwrap();
        params.distinguished_name.push(rcgen::DnType::CommonName, "Goliath CA");
        params.distinguished_name.push(rcgen::DnType::OrganizationName, "Homelab");
        params.not_after = rcgen::date_time_ymd(2030, 1, 2);
        let key = rcgen::KeyPair::generate().unwrap();
        let pem = params.self_signed(&key).unwrap().pem();
        let info = describe_certificate(&pem);
        let subject = info["subject"].as_str().unwrap();
        assert!(subject.contains("CN=Goliath CA") && subject.contains("O=Homelab"), "{subject}");
        assert_eq!(info["expires"], "2030-01-02T00:00:00+00:00");
        assert_eq!(info["count"], 1);
        // A bundle describes its first certificate and counts them all.
        assert_eq!(describe_certificate(&format!("{pem}{pem}"))["count"], 2);
        let junk = describe_certificate("not a certificate");
        assert!(junk["subject"].is_null() && junk["expires"].is_null());
        assert_eq!(junk["count"], 0);
    }
}
