//! The parts of Dashledge that work on the Mac for a widget: keys, focus, sensors and the
//! mixer. A widget can't open an app or run a shortcut; one whose manifest says
//! `"auth": {"mac": "keys"}` gets the part it names, shown on its install sheet.
//!
//! Each part answers HTTP on a 127.0.0.1 port of its own, with a key made at launch, and a
//! connection of such a widget goes there whatever its address says:
//! `connections::resolve` and `connections::secret` ask here first. So a widget reaches its
//! own part and no other, with the same requests, images and streams as any connection, and
//! never sees the key. A part starts with the first connection that needs it.
//!
//! Inside, it's ports and adapters: `core/` decides, `routes.rs` and `http.rs` bring requests
//! to it, `macos/` does what it asks for, and this file puts them together.
//!
//! Four of this fork's own widgets came with a separate helper before that. Their older
//! versions name no part, so a connection to their helper's old port counts too (`HELPERS`).

mod core;
mod http;
mod macos;
mod routes;

use http::{Answer, Message};
use crate::package_manifest::{Auth, MacPart};
use reqwest::Url;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

struct Helper {
    part: MacPart,
    /// The widget that had a separate helper: its ID after `plugin.local.` or
    /// `plugin.gweber.`, and that helper's port.
    widget: &'static str,
    port: u16,
    run: Run,
}
enum Run {
    /// Answers one request.
    Here(fn(&Message) -> Answer),
    /// A program in the app that serves by itself.
    Mixer,
}
// The same list, for the connections themselves and the install sheet, is in ui/builtin-helpers.js.
const HELPERS: [Helper; 4] = [
    Helper { part: MacPart::Keys, widget: "tasten", port: 4721, run: Run::Here(|r| routes::keys(&macos::keys::Here, r)) },
    Helper { part: MacPart::Focus, widget: "tempelhof", port: 4725, run: Run::Here(|r| routes::focus(&macos::focus::Here, r)) },
    Helper { part: MacPart::Sensors, widget: "szenen", port: 4724, run: Run::Here(|r| routes::sensors(&macos::sensors::Here, r)) },
    Helper { part: MacPart::Mixer, widget: "mischpult", port: 4723, run: Run::Mixer },
];

/// The part a widget's manifest names.
fn declared(kind: &str) -> Option<MacPart> {
    match crate::package_store::lookup(kind)?.0.manifest.sources?.auth {
        Auth::Mac(part) => Some(part),
        _ => None,
    }
}
/// The helper a connection is for, or none when it's to anything else.
fn helper_for(kind: &str, address: &Url, declared: Option<MacPart>) -> Option<&'static Helper> {
    if let Some(part) = declared {
        return HELPERS.iter().find(|h| h.part == part);
    }
    let widget = ["plugin.local.", "plugin.gweber."].iter().find_map(|own| kind.strip_prefix(own))?;
    let here = address.scheme() == "http" && matches!(address.host_str(), Some("127.0.0.1" | "localhost"));
    HELPERS.iter().find(|h| here && h.widget == widget && address.port() == Some(h.port))
}

/// Where a helper listens and the key it takes.
#[derive(Clone, Debug)]
struct Served {
    port: u16,
    key: String,
}
static SERVED: LazyLock<Mutex<HashMap<&'static str, Served>>> = LazyLock::new(Default::default);

fn served(kind: &str, address: &Url) -> Option<Served> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let helper = helper_for(kind, address, declared(kind))?;
    let mut served = SERVED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = served.get(helper.widget) {
        return Some(found.clone());
    }
    let started = match helper.run {
        Run::Here(answer) => http::serve(new_key(), answer),
        Run::Mixer => macos::mixer::start(helper.port, new_key()),
    };
    match started {
        Ok(new) => {
            served.insert(helper.widget, new.clone());
            Some(new)
        }
        Err(why) => {
            crate::log(&format!("helper {}: {why}", helper.widget));
            None
        }
    }
}

/// Where a connection's requests go instead, if a helper in Dashledge serves it.
pub(crate) fn base(kind: &str, address: &Url) -> Option<Url> {
    Url::parse(&format!("http://127.0.0.1:{}/", served(kind, address)?.port)).ok()
}
/// The key for that helper, in place of a saved one.
pub(crate) fn key(kind: &str, address: &Url) -> Option<String> {
    Some(served(kind, address)?.key)
}

fn new_key() -> String {
    use base64::Engine;
    use ring::rand::SecureRandom;
    let mut bytes = [0; 32];
    ring::rand::SystemRandom::new().fill(&mut bytes).expect("random bytes");
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// At launch: a focus that a crash left on is switched off.
pub(crate) fn start() {
    macos::focus::resume();
}
/// Before Dashledge quits.
pub(crate) fn stop() {
    macos::focus::stop();
    macos::mixer::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_widget_gets_the_part_it_names_and_older_ones_their_helpers_port() {
        let find = |kind: &str, address: &str, part| helper_for(kind, &Url::parse(address).unwrap(), part).map(|h| h.part);
        assert_eq!(find("plugin.other.pad", "http://keys.mac.internal/", Some(MacPart::Keys)), Some(MacPart::Keys));
        assert_eq!(find("plugin.local.tasten", "http://127.0.0.1:4723/", Some(MacPart::Keys)), Some(MacPart::Keys), "the part, whatever the address");
        assert_eq!(find("plugin.gweber.tasten", "http://localhost:4721", None), Some(MacPart::Keys));
        assert_eq!(find("plugin.local.mischpult", "http://127.0.0.1:4721/", None), None, "another widget's helper");
        assert_eq!(find("plugin.other.tasten", "http://127.0.0.1:4721/", None), None);
        assert_eq!(find("plugin.local.tasten", "http://192.168.1.2:4721/", None), None, "a helper elsewhere");
        assert_eq!(find("plugin.local.tasten", "https://127.0.0.1:4721/", None), None);
    }
}
