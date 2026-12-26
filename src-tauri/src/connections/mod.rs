//! A widget's connections: their addresses, saved credentials and clients.
//!
//! `address.rs` and `credentials.rs` decide what is accepted; `client.rs` reaches the server.
//! This file has the commands of Settings, asks the widget's manifest and the vault, and puts
//! them together.
mod address;
mod client;
mod credentials;

use self::address::{beneath, with_mode};
use self::client::{ca_client, describe_certificate, http};
use self::credentials::UsmForm;
use reqwest::{Client, Url};
use serde_json::{json, Value};
use std::time::Duration;

pub(crate) use self::address::{endpoint, endpoint_with};
#[cfg(test)]
pub(crate) use self::address::snmp_endpoint;
pub(crate) use self::client::{validate_ca, USER_AGENT};

fn protocol_of(kind: &str) -> crate::package_manifest::Protocol {
    crate::package_store::lookup(kind).and_then(|(info, _)| info.manifest.sources.map(|s| s.protocol)).unwrap_or_default()
}

/// A connection's address for its widget: an SNMP widget takes an agent address, any
/// other an HTTP(S) URL. Either way it refuses the other kind.
pub(crate) fn endpoint_for(kind: &str, raw: &str) -> Result<Url, String> {
    endpoint_with(protocol_of(kind), raw)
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
    if window.label() != "settings" {
        return Err("Open Settings to change credentials".into());
    }
    let base = endpoint_for(&kind, &address)?;
    if base.scheme() != "snmp" {
        return Err("Only SNMP connections have SNMPv3 settings.".into());
    }
    let form = level.map(|level| UsmForm { level, auth: auth_protocol.unwrap_or_default(), privacy: priv_protocol.unwrap_or_default(), passphrase: priv_passphrase });
    let usm = match form {
        None => None,
        Some(form) => {
            let saved = crate::vault::get(&kind, &base)?.snmp.and_then(|s| s.priv_key);
            Some(form.settings(saved)?)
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
            credentials::check_user(&user)?;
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
    let mut url = beneath(base, path);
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

    #[test]
    fn test_asks_for_json() {
        let client = Client::new();
        let request = test_request(&client, Url::parse("http://plex.test:32400/identity").unwrap()).build().unwrap();
        assert_eq!(request.headers().get(reqwest::header::ACCEPT).unwrap(), "application/json");
        assert_eq!(request.method(), reqwest::Method::GET);
    }

    #[test]
    fn a_widget_gets_its_own_kind_of_address() {
        assert!(endpoint_for("json", "snmp://switch:161").is_err());
        let base = snmp_endpoint("sw.local").unwrap();
        assert_eq!(account_ids("plugin.snmp", &base), ["plugin.snmp|snmp://sw.local:161"]);
        assert_eq!(resolve("json", "http://x/status.json").unwrap().as_str(), "http://x/status.json");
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

}
