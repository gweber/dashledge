//! What pairing decides: when a reply holds a key, when to ask again, and which devices of a
//! search to offer. It reaches the device and the network only through `Button` and `Search`.
use crate::package_manifest::{Pair, PAIRABLE};
use reqwest::Url;
use serde::Serialize;
use serde_json::Value;
use std::future::Future;

/// How many devices of a search are looked up.
const LIMIT: usize = 64;

/// A device that hands out a key once its button is pressed.
pub trait Button {
    /// Asks once. The answer is whatever JSON the device sent, or why there is none.
    fn ask(&self) -> impl Future<Output = Result<Value, Refusal>> + Send;
    /// The fingerprint of the certificate the device showed.
    fn certificate(&self) -> Option<String>;
    /// Waits until the device may be asked again.
    fn pause(&self) -> impl Future<Output = ()> + Send;
}
/// Why a device gave no JSON.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refusal {
    Unreachable,
    Interrupted,
    /// It answered with something else, or far too much.
    Stranger,
}
impl Refusal {
    fn text(self) -> &'static str {
        match self {
            Refusal::Unreachable => "The device doesn’t answer. Check its address and that it’s on the same network.",
            Refusal::Interrupted => "Connection interrupted",
            Refusal::Stranger => "That isn’t the device this widget pairs with.",
        }
    }
}

/// A key and the fingerprint of the only certificate it goes to.
#[derive(Clone, Debug, PartialEq)]
pub struct Paired {
    pub key: String,
    pub pin: String,
}

/// Asks the device until its button is pressed. The caller ends it when it takes too long.
pub async fn ask(device: &impl Button, pair: &Pair) -> Result<Paired, String> {
    loop {
        let reply = device.ask().await.map_err(Refusal::text)?;
        if let Some(key) = key_in(&reply, pair) {
            let pin = device.certificate().ok_or("The device showed no certificate.")?;
            return Ok(Paired { key, pin });
        }
        device.pause().await;
    }
}
fn key_in(reply: &Value, pair: &Pair) -> Option<String> {
    let key = reply.pointer(&pair.key)?.as_str()?;
    (!key.is_empty() && key.len() <= 1024 && !key.chars().any(char::is_control)).then(|| key.to_owned())
}

/// The address to pair with. A key never travels without TLS.
pub fn secure(address: Url) -> Result<Url, String> {
    if address.scheme() == "https" { Ok(address) } else { Err("A paired device is reached over https.".into()) }
}

/// A device found on the network, for the form to offer.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    /// The `.local` name to save as the connection's address. It outlives the address the
    /// router gives the device.
    pub host: String,
    pub label: String,
}
/// Looks for devices on the network.
pub(super) trait Search {
    /// What announces this service: the names, as the devices give them.
    type Name;
    fn names(&self, service: &str) -> Result<Vec<Self::Name>, String>;
    /// Where a named one is, or none when it no longer answers.
    fn locate(&self, service: &str, name: &Self::Name) -> Option<Found>;
}
/// The service a widget may search for, when its manifest names an allowed one.
pub fn searchable(pair: Pair) -> Result<String, String> {
    pair.find.filter(|f| PAIRABLE.contains(&f.as_str())).ok_or_else(|| "Type the device’s address.".into())
}
/// The devices of this kind, by name, each once.
pub(super) fn find(network: &impl Search, service: &str) -> Result<Vec<Found>, String> {
    let mut found: Vec<Found> = Vec::new();
    for one in network.names(service)?.iter().take(LIMIT).filter_map(|name| network.locate(service, name)) {
        // Each interface announces the same device; keep one.
        if found.iter().all(|f| f.host != one.host) {
            found.push(one);
        }
    }
    found.sort_by(|a, b| a.label.cmp(&b.label));
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    /// Gives its answers in turn and counts the pauses between them.
    struct Script {
        answers: Mutex<Vec<Result<Value, Refusal>>>,
        shows: Option<&'static str>,
        pauses: Mutex<usize>,
    }
    impl Button for Script {
        async fn ask(&self) -> Result<Value, Refusal> {
            self.answers.lock().unwrap().remove(0)
        }
        fn certificate(&self) -> Option<String> {
            self.shows.map(Into::into)
        }
        async fn pause(&self) {
            *self.pauses.lock().unwrap() += 1;
        }
    }
    fn pair(find: Option<&str>) -> Pair {
        serde_json::from_value(json!({"path": "api", "body": {}, "key": "/0/success/username", "header": "x-key", "prompt": "Press it", "find": find})).unwrap()
    }
    fn asked(answers: Vec<Result<Value, Refusal>>, shows: Option<&'static str>) -> (Result<Paired, String>, usize) {
        let device = Script { answers: Mutex::new(answers), shows, pauses: Mutex::new(0) };
        let result = tauri::async_runtime::block_on(ask(&device, &pair(None)));
        let pauses = *device.pauses.lock().unwrap();
        (result, pauses)
    }
    fn hands(key: &str) -> Result<Value, Refusal> {
        Ok(json!([{"success": {"username": key}}]))
    }

    #[test]
    fn it_asks_until_there_is_a_usable_key() {
        let (result, pauses) = asked(vec![Ok(json!([{"error": {"type": 101}}])), hands(""), hands("a\nb"), hands("one")], Some("pin"));
        assert_eq!((result, pauses), (Ok(Paired { key: "one".into(), pin: "pin".into() }), 3));
    }
    #[test]
    fn a_failed_answer_ends_it_and_so_does_a_missing_certificate() {
        for (refusal, begins) in [(Refusal::Unreachable, "The device doesn’t answer"), (Refusal::Interrupted, "Connection"), (Refusal::Stranger, "That isn’t the device")] {
            assert!(asked(vec![Err(refusal)], Some("pin")).0.unwrap_err().starts_with(begins));
        }
        assert_eq!(asked(vec![hands("one")], None).0.unwrap_err(), "The device showed no certificate.");
    }
    #[test]
    fn only_https_addresses_pair() {
        let url = |raw: &str| Url::parse(raw).unwrap();
        assert!(secure(url("https://001788fffe123456.local/")).is_ok());
        assert!(secure(url("http://192.168.1.20/")).is_err());
    }
    #[test]
    fn a_search_lists_each_device_once_and_only_for_allowed_services() {
        struct Network;
        impl Search for Network {
            type Name = (&'static str, Option<&'static str>);
            fn names(&self, _: &str) -> Result<Vec<Self::Name>, String> {
                Ok(vec![("Upstairs", Some("b.local")), ("Den", Some("a.local")), ("Gone", None), ("Upstairs", Some("b.local"))])
            }
            fn locate(&self, _: &str, (label, host): &Self::Name) -> Option<Found> {
                host.map(|h| Found { host: h.into(), label: (*label).into() })
            }
        }
        let hosts: Vec<String> = find(&Network, "_hue._tcp").unwrap().into_iter().map(|f| f.host).collect();
        assert_eq!(hosts, ["a.local", "b.local"]);
        assert_eq!(searchable(pair(Some("_hue._tcp"))).unwrap(), "_hue._tcp");
        assert!(searchable(pair(Some("_ssh._tcp"))).is_err() && searchable(pair(None)).is_err());
    }
}
