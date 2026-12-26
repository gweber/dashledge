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
//! Four of this fork's own widgets came with a separate helper before that. Their older
//! versions name no part, so a connection to their helper's old port counts too (`HELPERS`).

mod focus;
mod http;
mod keys;
mod mixer;
mod scenes;

use http::{Answer, Message};
use crate::package_manifest::{Auth, MacPart};
use reqwest::Url;
use serde_json::json;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// A message for the person at the display, in German: the widgets translate it.
type Refused = String;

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
    Helper { part: MacPart::Keys, widget: "tasten", port: 4721, run: Run::Here(keys::answer) },
    Helper { part: MacPart::Focus, widget: "tempelhof", port: 4725, run: Run::Here(focus::answer) },
    Helper { part: MacPart::Sensors, widget: "szenen", port: 4724, run: Run::Here(scenes::answer) },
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
        Run::Mixer => mixer::start(helper.port, new_key()),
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
    focus::resume();
}
/// Before Dashledge quits.
pub(crate) fn stop() {
    focus::stop();
    mixer::stop();
}

/// `~/.config/<name>`, where the separate helpers keep their settings too.
fn folder(name: &str) -> std::path::PathBuf {
    dirs::home_dir().unwrap_or_default().join(".config").join(name)
}
/// Writes a file only this user can read, in one rename.
fn save(file: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let dir = file.parent().ok_or(std::io::ErrorKind::NotFound)?;
    std::fs::create_dir_all(dir)?;
    let mut part = tempfile::NamedTempFile::new_in(dir)?;
    part.write_all(data)?;
    part.persist(file)?;
    Ok(())
}

/// What a program printed and whether it worked, or None when it can't run or takes longer.
fn run(program: &str, args: &[&str], within: std::time::Duration) -> Option<std::process::Output> {
    use std::process::{Command, Stdio};
    let mut child = Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().ok()?;
    let end = std::time::Instant::now() + within;
    // Its output is read meanwhile, so a long one can't block it.
    let read = |pipe: Option<Box<dyn std::io::Read + Send>>| std::thread::spawn(move || {
        let mut out = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = std::io::Read::read_to_end(&mut pipe, &mut out);
        }
        out
    });
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as _));
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if std::time::Instant::now() < end => std::thread::sleep(std::time::Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    Some(std::process::Output { status, stdout: stdout.join().ok()?, stderr: stderr.join().ok()? })
}

fn not_found() -> Answer {
    Answer::json(404, &json!({"error": "Nicht gefunden"}))
}
/// A change's answer: the widgets show `error` when it didn't work.
fn done(result: Result<(), Refused>) -> Answer {
    Answer::json(200, &match result {
        Ok(()) => json!({"ok": true}),
        Err(error) => json!({"ok": false, "error": error}),
    })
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

    #[test]
    fn a_program_that_hangs_is_stopped() {
        let wait = std::time::Duration::from_millis(200);
        assert!(run("/bin/sleep", &["5"], wait).is_none());
        assert_eq!(run("/bin/echo", &["hi"], std::time::Duration::from_secs(5)).unwrap().stdout, b"hi\n");
        assert!(run("/no/such/program", &[], wait).is_none());
    }
}
