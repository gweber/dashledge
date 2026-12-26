//! Where a package's requests may go. Only rules: which devices are found right now comes in
//! as a question the caller answers.
use crate::package_manifest::{DeviceScheme, Discover, Manifest};
use reqwest::Url;
use std::net::Ipv4Addr;

pub fn allowed_origins(connections: &[&Url], manifest: &Manifest) -> Vec<String> {
    // An SNMP connection has no HTTP origin (`snmp://` serializes as "null"); requests
    // reach it only through `dashledge.snmp`, never `fetch`.
    let mut origins: Vec<String> = connections.iter().filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| u.origin().ascii_serialization()).collect();
    if let Some(connector) = &manifest.connector {
        origins.extend(connector.hosts.iter().cloned());
    }
    origins
}

/// Check a URL a connector asked for. WebSocket URLs are checked as their HTTP origin.
pub fn check_url(raw: &str, origins: &[String]) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|_| format!("“{raw}” isn’t a full URL."))?;
    let http_scheme = match url.scheme() {
        "https" | "wss" => "https",
        "http" | "ws" => "http",
        _ => return Err(format!("“{raw}” must use http, https, ws or wss.")),
    };
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs can’t carry credentials.".into());
    }
    let mut origin_url = url.clone();
    origin_url.set_scheme(http_scheme).map_err(|_| "Invalid URL")?;
    let origin = origin_url.origin().ascii_serialization();
    if !origins.contains(&origin) {
        return Err(format!("{origin} isn’t a host this widget declared."));
    }
    Ok(url)
}

/// Whether a request goes to the connection itself, the only place its credential goes.
pub(super) fn same_origin(url: &Url, connection: Option<&Url>) -> bool {
    let scheme = |u: &Url| match u.scheme() { "wss" => "https".to_string(), "ws" => "http".to_string(), s => s.to_string() };
    connection.is_some_and(|c| {
        scheme(url) == scheme(c) && url.host_str() == c.host_str() && url.port_or_known_default() == c.port_or_known_default()
    })
}

/// A URL on a device found right now: its scheme declared, its host an address DNS-SD
/// resolved for the device (private or link-local), its port the declared one.
pub(super) fn on_device(url: &Url, discover: &Discover, found: impl Fn(Ipv4Addr) -> bool) -> bool {
    let scheme = match url.scheme() {
        "http" => DeviceScheme::Http,
        "ws" => DeviceScheme::Ws,
        _ => return false,
    };
    let Some(ip) = url.host_str().and_then(|h| h.parse::<Ipv4Addr>().ok()) else { return false };
    discover.schemes.contains(&scheme)
        && url.port_or_known_default() == Some(discover.port)
        && url.username().is_empty() && url.password().is_none()
        && crate::bonjour::local_address(ip)
        && found(ip)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::package_manifest::{self, Origin};
    use serde_json::json;

    fn manifest(more: serde_json::Value) -> Manifest {
        let mut raw = json!({"apiVersion": 2, "id": "plugin.test", "title": "Test", "icon": "i.png", "view": {"entry": "index.html"},
            "sources": {"min": 0, "max": 1, "auth": "none"}});
        raw.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        package_manifest::validate(&raw, Origin::Installed).unwrap()
    }

    #[test]
    fn requests_reach_only_the_connection_and_declared_hosts() {
        let connection = Url::parse("http://10.0.0.5:8123/api/").unwrap();
        let origins = allowed_origins(&[&connection], &manifest(json!({"connector": {"entry": "connector.js", "hosts": ["https://api.example.com"]}})));
        assert!(check_url("http://10.0.0.5:8123/api/states", &origins).is_ok());
        assert!(check_url("ws://10.0.0.5:8123/api/websocket", &origins).is_ok());
        assert!(check_url("https://api.example.com/v1/x?y=1", &origins).is_ok());
        for denied in ["http://10.0.0.5:9999/", "https://10.0.0.5:8123/", "https://evil.example.com/", "http://api.example.com/",
            "file:///etc/passwd", "https://user:pw@api.example.com/", "javascript:alert(1)"] {
            assert!(check_url(denied, &origins).is_err(), "{denied}");
        }
    }
    #[test]
    fn a_found_device_is_reached_on_its_port_and_no_other_address_is() {
        let discover: Discover = serde_json::from_value(json!({"bonjour": "_sonos._tcp", "port": 1400, "schemes": ["http"]})).unwrap();
        let reaches = |url: &str| on_device(&Url::parse(url).unwrap(), &discover, |ip| ip.octets()[3] == 7 || ip.octets()[0] == 8);
        assert!(reaches("http://192.168.1.7:1400/status"));
        for no in ["http://192.168.1.8:1400/", "http://192.168.1.7:1401/", "ws://192.168.1.7:1400/", "https://192.168.1.7:1400/",
            "http://u:p@192.168.1.7:1400/", "http://speaker.local:1400/", "http://8.8.8.7:1400/"] {
            assert!(!reaches(no), "{no}");
        }
    }
}
