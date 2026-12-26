use reqwest::{Client, Url};
use serde_json::{json, Value};
use std::{sync::OnceLock, time::Duration};

pub(crate) fn endpoint(raw: &str) -> Result<Url, String> {
    if raw.starts_with("snmp://") {
        return snmp_endpoint(raw);
    }
    let url = Url::parse(raw).map_err(|_| "Enter a full server URL".to_string())?;
    // A Lutron bridge: `leap://host[:port]`, nothing more.
    if url.scheme() == "leap" {
        let bare = url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none();
        if bare && url.host_str().is_some_and(|h| !h.is_empty()) && matches!(url.path(), "" | "/") {
            return Ok(url);
        }
        return Err("Enter the bridge’s address, such as 192.168.1.20.".into());
    }
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
        || url.host_str().is_none()
    {
        return Err("Use an HTTP(S) URL without embedded credentials or a query".into());
    }
    Ok(url)
}
/// The default SNMP agent port.
pub(crate) const SNMP_PORT: u16 = 161;

/// An SNMP agent's address, `host`, `host:port`, `[v6]:port` or `snmp://host[:port]`, as
/// the canonical `snmp://host:port`, which keys the vault. Nothing else may ride along:
/// no path, query, fragment or credentials.
pub(crate) fn snmp_endpoint(raw: &str) -> Result<Url, String> {
    let invalid = || "Enter the device’s address, such as switch.local or 192.168.1.2:161.".to_string();
    let raw = raw.trim();
    let rest = raw.strip_prefix("snmp://").unwrap_or(raw).trim_end_matches('/');
    if rest.is_empty() || rest.len() > 260 || rest.contains(['/', '?', '#', '@', ' ']) {
        return Err(invalid());
    }
    let url = Url::parse(&format!("snmp://{rest}")).map_err(|_| invalid())?;
    let host = url.host_str().filter(|h| !h.is_empty()).ok_or_else(invalid)?;
    if !url.username().is_empty() || url.password().is_some() || !matches!(url.path(), "" | "/") {
        return Err(invalid());
    }
    let port = url.port().unwrap_or(SNMP_PORT);
    if port == 0 {
        return Err(invalid());
    }
    // `snmp:` isn't a special scheme, so the URL parser keeps the host's case; a vault key
    // must not depend on how it was typed.
    Url::parse(&format!("snmp://{}:{port}", host.to_ascii_lowercase())).map_err(|_| invalid())
}

fn protocol_of(kind: &str) -> crate::package_manifest::Protocol {
    crate::package_store::lookup(kind).and_then(|(info, _)| info.manifest.sources.map(|s| s.protocol)).unwrap_or_default()
}

/// A connection's address for its widget: an SNMP widget takes an agent address, any
/// other an HTTP(S) URL. Either way it refuses the other kind.
pub(crate) fn endpoint_for(kind: &str, raw: &str) -> Result<Url, String> {
    endpoint_with(protocol_of(kind), raw)
}

/// `endpoint_for` with the widget's protocol already known, as when its manifest is in hand.
pub(crate) fn endpoint_with(protocol: crate::package_manifest::Protocol, raw: &str) -> Result<Url, String> {
    use crate::package_manifest::Protocol;
    match protocol {
        Protocol::Snmp => snmp_endpoint(raw),
        Protocol::Http if raw.trim_start().starts_with("snmp://") => Err("This widget connects to an HTTP(S) server, not an SNMP device.".into()),
        Protocol::Http => endpoint(raw),
    }
}

/// The base URL a widget's requests start from, for Test and the widget alike.
/// `address: origin` keeps only the scheme, host and port; `path` keeps the path as a
/// directory, so routes join beneath a reverse-proxy prefix. Saved credentials stay
/// keyed by `endpoint(address)`.
pub(crate) fn resolve(kind: &str, address: &str) -> Result<Url, String> {
    let base = endpoint_for(kind, address)?;
    if base.scheme() == "snmp" {
        return Ok(base);
    }
    if let Some(own) = crate::helpers::base(kind, &base) {
        return Ok(own);
    }
    let mode = crate::package_store::lookup(kind).and_then(|(info, _)| info.manifest.sources.map(|s| s.address));
    Ok(with_mode(base, mode))
}
fn with_mode(mut url: Url, mode: Option<crate::package_manifest::AddressMode>) -> Url {
    use crate::package_manifest::AddressMode;
    match mode {
        Some(AddressMode::Origin) => url.set_path("/"),
        Some(AddressMode::Path) if !url.path().ends_with('/') => {
            let path = format!("{}/", url.path());
            url.set_path(&path);
        }
        _ => {}
    }
    url
}
/// Only the Mac's legacy vault import reads these.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub(crate) fn account_ids(kind: &str, base: &Url) -> Vec<String> {
    let exact = format!("{kind}|{base}");
    // Earlier releases saved bundled widgets' credentials with or without a trailing slash,
    // including those of widgets since handed to a plugin, whose credentials still move.
    let was_bundled = crate::package_store::is_bundled(kind) || crate::handoff::HANDOFFS.iter().any(|(from, _)| *from == kind);
    if base.path() == "/" || !was_bundled {
        return vec![exact];
    }
    let alternate = if base.as_str().ends_with('/') {
        base.as_str().trim_end_matches('/').to_owned()
    } else {
        format!("{base}/")
    };
    vec![exact, format!("{kind}|{alternate}")]
}
/// A client for hosts other than a connection: system roots, no redirects.
pub(crate) fn plain_client() -> Client {
    http().clone()
}
/// The stored username and key for a connection; empty when none are saved.
pub(crate) fn secret(kind: &str, base: &Url) -> Result<crate::package_connector::Secret, String> {
    Ok(secret_and_ca(kind, base)?.0)
}
/// The stored username, key and CA certificate for a connection.
pub(crate) fn secret_and_ca(kind: &str, base: &Url) -> Result<(crate::package_connector::Secret, Option<String>), String> {
    if let Some(key) = crate::helpers::key(kind, base) {
        return Ok((crate::package_connector::Secret { user: String::new(), key }, None));
    }
    let value = crate::vault::get(kind, base)?;
    Ok((crate::package_connector::Secret { user: value.user.unwrap_or_default(), key: value.key.unwrap_or_default() }, value.ca))
}
/// An SNMP connection's saved community or SNMPv3 user, as the SNMP client takes it.
/// `None` in the second place means no SNMPv3 settings are saved.
pub(crate) fn snmp_secret(kind: &str, base: &Url) -> Result<(crate::package_connector::Secret, Option<crate::vault::SnmpUsm>), String> {
    let value = crate::vault::get(kind, base)?;
    Ok((crate::package_connector::Secret { user: value.user.unwrap_or_default(), key: value.key.unwrap_or_default() }, value.snmp))
}

/// Save an SNMPv3 connection's security level and protocols, and its privacy
/// passphrase when one is given (`None` keeps the saved one). `level: None` removes
/// them, as when a connection changes to SNMP v2c. The username and authentication
/// passphrase are saved with `set_secret`.
#[tauri::command]
pub fn set_snmp_usm(
    window: tauri::WebviewWindow,
    kind: String,
    address: String,
    level: Option<String>,
    auth_protocol: Option<String>,
    priv_protocol: Option<String>,
    priv_passphrase: Option<String>,
) -> Result<(), String> {
    use crate::snmp::usm::{AuthProtocol, Level, PrivProtocol, MAX_PASSPHRASE, MIN_PASSPHRASE};
    if window.label() != "settings" {
        return Err("Open Settings to change credentials".into());
    }
    let base = endpoint_for(&kind, &address)?;
    if base.scheme() != "snmp" {
        return Err("Only SNMP connections have SNMPv3 settings.".into());
    }
    let usm = match level {
        None => None,
        Some(level) => {
            let parsed = Level::parse(&level)?;
            let auth = auth_protocol.unwrap_or_default();
            let privacy = priv_protocol.unwrap_or_default();
            if parsed != Level::NoAuthNoPriv {
                AuthProtocol::parse(&auth)?;
            }
            if parsed == Level::AuthPriv {
                PrivProtocol::parse(&privacy)?;
            }
            let saved = crate::vault::get(&kind, &base)?.snmp.and_then(|s| s.priv_key);
            let priv_key = match priv_passphrase {
                Some(p) if !p.is_empty() => {
                    if !(MIN_PASSPHRASE..=MAX_PASSPHRASE).contains(&p.len()) {
                        return Err(format!("The SNMPv3 privacy passphrase must be {MIN_PASSPHRASE}–{MAX_PASSPHRASE} characters."));
                    }
                    Some(p)
                }
                _ => saved,
            };
            if parsed == Level::AuthPriv && priv_key.is_none() {
                return Err("Enter the SNMPv3 privacy passphrase.".into());
            }
            let keep = |on: bool, text: String| if on { text } else { String::new() };
            Some(crate::vault::SnmpUsm {
                level,
                auth_protocol: keep(parsed != Level::NoAuthNoPriv, auth),
                priv_protocol: keep(parsed == Level::AuthPriv, privacy),
                priv_key: priv_key.filter(|_| parsed == Level::AuthPriv),
            })
        }
    };
    crate::vault::set_snmp(&kind, &base, usm)?;
    crate::widget_host::invalidate(&kind, &base);
    crate::sessions::forget(&kind, &base);
    Ok(())
}

/// An SNMPv3 connection's saved level and protocols, for the form. Never a passphrase:
/// only whether a privacy passphrase is saved.
#[tauri::command]
pub fn snmp_usm_info(window: tauri::WebviewWindow, kind: String, address: String) -> Result<Value, String> {
    if window.label() != "settings" {
        return Err("Open Settings to view credentials".into());
    }
    let base = endpoint_for(&kind, &address)?;
    Ok(crate::vault::get(&kind, &base)?.snmp.map_or(Value::Null, |u| {
        json!({"level": u.level, "authProtocol": u.auth_protocol, "privProtocol": u.priv_protocol, "privacySaved": u.priv_key.is_some()})
    }))
}

pub(crate) fn widget_credentials(
    kind: &str,
    base: &Url,
) -> Result<(String, Option<String>), String> {
    let value = crate::vault::get(kind, base)?;
    Ok((value.key.unwrap_or_default(), value.ca))
}

#[tauri::command]
pub fn set_secret(
    window: tauri::WebviewWindow,
    kind: String,
    address: String,
    secret: String,
    user: Option<String>,
) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to change credentials".into());
    }
    let base = endpoint_for(&kind, &address)?;
    match user {
        // A username alone keeps the saved key; an empty secret with no username removes everything.
        Some(user) => {
            if user.len() > 256 || user.chars().any(char::is_control) {
                return Err("Enter a username of up to 256 characters.".into());
            }
            if !secret.is_empty() {
                crate::vault::set(&kind, &base, secret)?;
            }
            crate::vault::set_user(&kind, &base, Some(user))?;
        }
        None => crate::vault::set(&kind, &base, secret)?,
    }
    crate::widget_host::invalidate(&kind, &base);
    crate::sessions::forget(&kind, &base);
    Ok(())
}
/// Subject and expiry of the first certificate in a PEM bundle. Returns null fields when
/// they can't be read. Parsed here rather than by an `openssl` tool, which Windows lacks.
fn describe_certificate(pem: &str) -> Value {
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

/// Save (or, with no PEM, remove) the CA certificate a connection trusts. The token is
/// kept either way. Returns the certificate's subject and expiry.
#[tauri::command]
pub fn set_certificate(window: tauri::WebviewWindow, kind: String, address: String, pem: Option<String>) -> Result<Value, String> {
    if window.label() != "settings" {
        return Err("Open Settings to change credentials".into());
    }
    let base = endpoint_for(&kind, &address)?;
    if base.scheme() == "snmp" {
        return Err("SNMP connections don’t use a certificate.".into());
    }
    let pem = pem.map(|p| p.trim().to_string()).filter(|p| !p.is_empty());
    if let Some(pem) = &pem {
        if pem.len() > 64 * 1024 {
            return Err("The certificate file is larger than 64 KiB.".into());
        }
        validate_ca(pem.as_bytes()).map_err(|_| "That isn’t a PEM certificate. Paste the text that begins with -----BEGIN CERTIFICATE-----.")?;
    }
    let info = pem.as_deref().map(describe_certificate).unwrap_or(Value::Null);
    crate::vault::set_ca(&kind, &base, pem)?;
    crate::widget_host::invalidate(&kind, &base);
    Ok(info)
}

/// The saved CA certificate's subject and expiry, or null when there is none.
#[tauri::command]
pub fn certificate_info(window: tauri::WebviewWindow, kind: String, address: String) -> Result<Value, String> {
    if window.label() != "settings" {
        return Err("Open Settings to view credentials".into());
    }
    let base = endpoint_for(&kind, &address)?;
    Ok(crate::vault::get(&kind, &base)?.ca.as_deref().map(describe_certificate).unwrap_or(Value::Null))
}

/// Sent on every request to a connection: sign-ins, Test, plugin data, actions, images
/// and streams. Some servers refuse a request without a `name/version` User-Agent, and
/// reqwest sends none by default. CrowdSec's Local API refuses a machine sign-in unless
/// the header splits on `/` into exactly two parts.
pub(crate) const USER_AGENT: &str = concat!("Dashledge/", env!("CARGO_PKG_VERSION"));

fn http() -> &'static Client {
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
/// A connection with a saved CA certificate trusts it; others use the system roots.
pub(crate) fn service_client(kind: &str, base: &Url) -> Result<Client, String> {
    if crate::helpers::key(kind, base).is_some() {
        return Ok(http().clone());
    }
    let saved = crate::vault::get(kind, base)?;
    match (saved.pin, saved.ca) {
        (Some(pin), _) => crate::pairing::client(&pin),
        (None, Some(pem)) => ca_client(&pem),
        (None, None) => Ok(http().clone()),
    }
}

/// A client that trusts a connection's saved CA certificate, as well as the system roots.
fn ca_client(pem: &str) -> Result<Client, String> {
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

/// How a connection sends its credential: from its widget's manifest (and the
/// connection's type, when the widget has types), else a bearer token.
fn auth_for(kind: &str, source_type: Option<&str>) -> crate::package_manifest::Auth {
    crate::package_store::lookup(kind)
        .and_then(|(info, _)| info.manifest.sources.map(|s| s.auth_for(source_type)))
        .unwrap_or(crate::package_manifest::Auth::Bearer)
}

// Test reads a JSON route, so it asks for JSON, as a widget's declarative polls do
// (`package_connector`). Servers such as Plex answer XML to a request without it.
fn test_request(client: &Client, url: Url) -> reqwest::RequestBuilder {
    client.get(url).header(reqwest::header::ACCEPT, "application/json")
}

async fn get(kind: &str, source_type: Option<&str>, account: &Url, base: &Url, path: &str, secret: &crate::package_connector::Secret) -> Result<Value, String> {
    let client = service_client(kind, account)?;
    let mut url = base.clone();
    if !path.is_empty() {
        let (route, query) = path
            .split_once('?')
            .map_or((path, None), |(p, q)| (p, Some(q)));
        url.set_path(&format!("{}/{}", base.path().trim_end_matches('/'), route));
        url.set_query(query);
    }
    // The same credential the widget's connector, declarative routes and actions send:
    // for a sign-in form, a session Test signs in for (source_read forgets the old one).
    let credential = match auth_for(kind, source_type) {
        crate::package_manifest::Auth::Login(login) => {
            let target = crate::package_connector::Target { base: base.clone(), account: account.clone() };
            Some(crate::sessions::credential(kind, &target, &login, secret, &client, false).await?)
        }
        auth => crate::package_connector::Credential::for_auth(&auth, secret),
    };
    let headers = credential.as_ref().map(|c| c.apply(&mut url)).unwrap_or_default();
    let mut request = test_request(&client, url);
    for (name, value) in headers {
        request = request.header(name, value);
    }
    let mut res = request
        .send()
        .await
        .map_err(|_| "Server unreachable. Check the URL, network and certificate.".to_string())?;
    if !res.status().is_success() {
        return Err(format!("Server returned HTTP {}", res.status().as_u16()));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| "Connection interrupted")? {
        if bytes.len() + chunk.len() > 8 * 1024 * 1024 {
            return Err("Response exceeds 8 MiB".into());
        }
        bytes.extend_from_slice(&chunk)
    }
    serde_json::from_slice(&bytes).map_err(|_| "Expected a JSON response".into())
}
// One in-flight JSON request per endpoint for all dashboard and preview windows.
// Keep samples in process memory. The Test button uses an independent fresh read.
type Reading = std::sync::Arc<tauri::async_runtime::Mutex<Option<(std::time::Instant, Result<Value,String>)>>>;
static READINGS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String,Reading>>> =
    std::sync::LazyLock::new(Default::default);
pub(crate) fn invalidate_reading(kind:&str,base:&Url) {
    if kind=="json"{READINGS.lock().unwrap().remove(base.as_str());}
}
#[tauri::command]
pub async fn widget_source_read(kind:String,address:String)->Result<Value,String>{
    if kind!="json"{return Err("Choose a JSON connection for this widget".into());}
    let base=endpoint(&address)?;
    let cell=READINGS.lock().unwrap().entry(base.to_string()).or_default().clone();
    let mut sample=cell.lock().await;
    if let Some((at,value))=&*sample{
        if at.elapsed()<Duration::from_secs(5){return value.clone();}
    }
    let result=source_read(kind,address,None).await;
    *sample=Some((std::time::Instant::now(),result.clone()));
    result
}

/// Test a connection: read every route its widget's manifest declares for Test.
#[tauri::command]
pub async fn source_read(kind: String, address: String, source_type: Option<String>) -> Result<Value, String> {
    let base = endpoint_for(&kind, &address)?;
    if base.scheme() == "snmp" {
        return crate::snmp::host::test(&kind, &auth_for(&kind, source_type.as_deref()), &base, &base).await;
    }
    let key = secret(&kind, &base)?;
    let source_type = source_type.as_deref();
    // Test signs in afresh, so it checks the saved username and password.
    crate::sessions::forget(&kind, &base);
    if kind == "json" {
        return get(&kind, None, &base, &base, "", &key).await;
    }
    if crate::leap::uses_leap(&kind) {
        return crate::leap::test(&kind, &base).await;
    }
    let (info, _) = crate::package_store::lookup(&kind).ok_or("Unknown provider")?;
    // The same base the widget's collector or connector receives.
    let requests = resolve(&kind, &address)?;
    // A connection type brings its own Test routes.
    let routes = info.manifest.sources.map(|s| s.test_for(source_type)).unwrap_or_default();
    for route in &routes {
        get(&kind, source_type, &base, &requests, route, &key).await?;
    }
    if routes.is_empty() {
        get(&kind, source_type, &base, &requests, "", &key).await?;
    }
    Ok(json!({"ok": true, "routes": routes.len().max(1)}))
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
    fn test_asks_for_json() {
        let client = Client::new();
        let request = test_request(&client, Url::parse("http://plex.test:32400/identity").unwrap()).build().unwrap();
        assert_eq!(request.headers().get(reqwest::header::ACCEPT).unwrap(), "application/json");
        assert_eq!(request.method(), reqwest::Method::GET);
    }

    #[test]
    fn test_and_collectors_resolve_the_same_base() {
        use crate::package_manifest::AddressMode;
        let url = |raw: &str| Url::parse(raw).unwrap();
        assert_eq!(with_mode(url("http://proxy.local/omlx"), Some(AddressMode::Path)).as_str(), "http://proxy.local/omlx/");
        assert_eq!(with_mode(url("https://pve.local:8006/"), Some(AddressMode::Path)).as_str(), "https://pve.local:8006/");
        assert_eq!(with_mode(url("http://mac:8000/v1"), Some(AddressMode::Origin)).as_str(), "http://mac:8000/");
        assert_eq!(with_mode(url("http://x/status.json"), None).as_str(), "http://x/status.json");
        assert_eq!(resolve("json", "http://x/status.json").unwrap().as_str(), "http://x/status.json");
    }
    #[test]
    fn endpoints_keep_the_service_path_and_reject_embedded_credentials() {
        assert_eq!(
            endpoint("https://localhost:8080/api/v1/").unwrap().path(),
            "/api/v1/"
        );
        assert_eq!(endpoint("leap://192.168.1.170").unwrap().host_str(), Some("192.168.1.170"));
        assert_eq!(endpoint("leap://bridge.local:8081").unwrap().port(), Some(8081));
        for invalid in [
            "leap://u@bridge.local",
            "leap://bridge.local/zone",
            "leap://bridge.local?x=1",
            "file:///etc/hosts",
            "https://u:p@localhost",
            "http://localhost/?token=private",
        ] {
            assert!(endpoint(invalid).is_err());
        }
    }
    #[test]
    fn snmp_addresses_take_one_canonical_form() {
        for (typed, canonical) in [
            ("switch.local", "snmp://switch.local:161"),
            ("switch.local:1161", "snmp://switch.local:1161"),
            ("192.168.1.2", "snmp://192.168.1.2:161"),
            (" 192.168.1.2:161 ", "snmp://192.168.1.2:161"),
            ("snmp://pve.lan", "snmp://pve.lan:161"),
            ("snmp://pve.lan:161/", "snmp://pve.lan:161"),
            ("[fd00::2]:161", "snmp://[fd00::2]:161"),
            ("SWITCH.Local", "snmp://switch.local:161"),
        ] {
            assert_eq!(snmp_endpoint(typed).unwrap().as_str(), canonical, "{typed}");
            assert_eq!(endpoint(canonical).unwrap().as_str(), canonical, "a saved address reads back the same");
        }
        for bad in ["", "snmp://", "user@switch", "switch/path", "switch?x=1", "switch#f", "switch:0", "switch:65536", "http://switch", "a b"] {
            assert!(snmp_endpoint(bad).is_err(), "{bad}");
        }
        assert!(endpoint_for("json", "snmp://switch:161").is_err(), "an HTTP widget refuses an SNMP address");
        let base = snmp_endpoint("sw.local").unwrap();
        assert_eq!(account_ids("plugin.snmp", &base), ["plugin.snmp|snmp://sw.local:161"]);
    }
    #[test]
    fn a_retired_widgets_credential_keeps_its_key_for_the_plugin() {
        // The hand-off moves `omlx|<endpoint>` to `plugin.dashledge.omlx|<endpoint>`: both
        // kinds read the typed address to the same endpoint, prefix and all.
        for typed in ["http://localhost:8000", "http://studio.local:8000/", "https://proxy.local/omlx", "https://proxy.local/omlx/"] {
            let old = endpoint_for("omlx", typed).unwrap();
            assert_eq!(old, endpoint_for("plugin.dashledge.omlx", typed).unwrap(), "{typed}");
            assert_eq!(old, endpoint(typed).unwrap(), "{typed}");
        }
        // The Mac's legacy Keychain import still tries both spellings of a retired kind's
        // prefixed address, as it did while the widget was bundled.
        let base = endpoint("https://proxy.local/omlx/").unwrap();
        assert_eq!(account_ids("omlx", &base), ["omlx|https://proxy.local/omlx/", "omlx|https://proxy.local/omlx"]);
        assert_eq!(account_ids("omlx", &endpoint("http://localhost:8000").unwrap()), ["omlx|http://localhost:8000/"]);
        assert_eq!(account_ids("plugin.dashledge.omlx", &base), ["plugin.dashledge.omlx|https://proxy.local/omlx/"]);
    }
    #[test]
    fn auth_style_comes_from_the_widget_manifest() {
        use crate::package_manifest::Auth;
        assert_eq!(auth_for("json", None), Auth::Bearer);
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
