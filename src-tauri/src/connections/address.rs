//! What a connection's address may be, and the URL its requests start from. Only rules: it
//! takes what the widget's manifest says as a value and looks nothing up.
use crate::package_manifest::{AddressMode, Protocol};
use reqwest::Url;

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

/// A connection's address for a widget that speaks `protocol`. It refuses the other kind.
pub(crate) fn endpoint_with(protocol: Protocol, raw: &str) -> Result<Url, String> {
    match protocol {
        Protocol::Snmp => snmp_endpoint(raw),
        Protocol::Http if raw.trim_start().starts_with("snmp://") => Err("This widget connects to an HTTP(S) server, not an SNMP device.".into()),
        Protocol::Http => endpoint(raw),
    }
}

/// `address: origin` keeps only the scheme, host and port; `path` keeps the path as a
/// directory, so routes join beneath a reverse-proxy prefix.
pub(super) fn with_mode(mut url: Url, mode: Option<AddressMode>) -> Url {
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
/// A route of the manifest, beneath the connection's address.
pub(super) fn beneath(base: &Url, path: &str) -> Url {
    let mut url = base.clone();
    if !path.is_empty() {
        let (route, query) = path.split_once('?').map_or((path, None), |(p, q)| (p, Some(q)));
        url.set_path(&format!("{}/{}", base.path().trim_end_matches('/'), route));
        url.set_query(query);
    }
    url
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(endpoint_with(Protocol::Http, "snmp://switch:161").is_err(), "an HTTP widget refuses an SNMP address");
    }
    #[test]
    fn test_and_collectors_resolve_the_same_base() {
        let url = |raw: &str| Url::parse(raw).unwrap();
        assert_eq!(with_mode(url("http://proxy.local/omlx"), Some(AddressMode::Path)).as_str(), "http://proxy.local/omlx/");
        assert_eq!(with_mode(url("https://pve.local:8006/"), Some(AddressMode::Path)).as_str(), "https://pve.local:8006/");
        assert_eq!(with_mode(url("http://mac:8000/v1"), Some(AddressMode::Origin)).as_str(), "http://mac:8000/");
        assert_eq!(with_mode(url("http://x/status.json"), None).as_str(), "http://x/status.json");
    }
    #[test]
    fn a_route_goes_beneath_the_address_with_its_query() {
        let base = Url::parse("http://proxy.local/omlx/").unwrap();
        assert_eq!(beneath(&base, "v1/models?all=1").as_str(), "http://proxy.local/omlx/v1/models?all=1");
        assert_eq!(beneath(&base, ""), base);
    }
}
