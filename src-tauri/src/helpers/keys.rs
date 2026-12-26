//! The Tasten widget's helper: a page of keys, each of which opens an app, a link or a file,
//! runs a shortcut or a command, or presses a media key.
//!
//! What a key does is in `tasten.json`, which the user edits; the widget gets names and
//! looks, and can only say which key was pressed. The file is read again when it changes,
//! and a mistake in it keeps the last good keys and says where it is.
use super::http::{Answer, Message};
use super::{done, folder, not_found, run, save, Refused};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{mpsc, LazyLock, Mutex, MutexGuard};
use std::time::{Duration, SystemTime};

const ACTIONS: [&str; 8] = ["app", "url", "pfad", "kurzbefehl", "medien", "ton", "befehl", "ordner"];
/// Each media key's script for Spotify and for Music.
const MEDIA: [(&str, [&str; 2]); 3] = [
    ("play", ["tell application \"Spotify\" to playpause", "tell application \"Music\" to playpause"]),
    ("vor", ["tell application \"Spotify\" to next track", "tell application \"Music\" to next track"]),
    ("zurueck", ["tell application \"Spotify\" to previous track", "tell application \"Music\" to previous track"]),
];
const VOLUME: [(&str, &str); 3] = [
    ("lauter", "set volume output volume ((output volume of (get volume settings)) + 6)"),
    ("leiser", "set volume output volume ((output volume of (get volume settings)) - 6)"),
    ("stumm", "set volume output muted (not (output muted of (get volume settings)))"),
];
/// The keys a new user starts with.
const FIRST: &str = include_str!("keys.json");
/// A longer shortcut keeps running; the key just stops waiting for it.
const PATIENCE: Duration = Duration::from_secs(4);
/// Draws the icon macOS shows for an app into a 256 px PNG.
const ICON: &str = "
ObjC.import('AppKit');
function run([app, out]) {
  const ws = $.NSWorkspace.sharedWorkspace;
  let path = app;
  if (!app.startsWith('/')) {
    const found = ws.fullPathForApplication($(app));
    if (found.isNil()) throw new Error('App nicht gefunden');
    path = found.js;
  }
  const rep = $.NSBitmapImageRep.alloc.initWithBitmapDataPlanesPixelsWidePixelsHighBitsPerSampleSamplesPerPixelHasAlphaIsPlanarColorSpaceNameBytesPerRowBitsPerPixel(
    null, 256, 256, 8, 4, true, false, $.NSDeviceRGBColorSpace, 0, 0);
  $.NSGraphicsContext.saveGraphicsState;
  $.NSGraphicsContext.setCurrentContext($.NSGraphicsContext.graphicsContextWithBitmapImageRep(rep));
  ws.iconForFile($(path)).drawInRectFromRectOperationFraction($.NSMakeRect(0, 0, 256, 256), $.NSZeroRect, 2, 1);
  $.NSGraphicsContext.restoreGraphicsState;
  if (!rep.representationUsingTypeProperties(4, $.NSDictionary.dictionary).writeToFileAtomically($(out), true)) throw new Error('PNG');
}
";

pub fn answer(request: &Message) -> Answer {
    match (request.method(), request.path()) {
        ("GET", "/v1/keys") => {
            let (keys, rev, error) = lock(&LAYOUT).read();
            Answer::json(200, &json!({"rev": rev, "keys": public(&keys), "error": error}))
        }
        ("GET", path) => match path.strip_prefix("/v1/icon/").and_then(|p| p.strip_suffix(".png")).and_then(icon) {
            Some(png) => Answer::png(png),
            None => not_found(),
        },
        ("POST", "/v1/press") => match request.json() {
            Some(body) => done(press(&body)),
            None => Answer::json(400, &json!({"error": "Ungültige Anfrage"})),
        },
        _ => not_found(),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
fn hash(data: &[u8], digits: usize) -> String {
    let mut text: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    text.truncate(digits);
    text
}

/// `tasten.json`, read again whenever it changes.
#[derive(Default)]
struct Layout {
    file: PathBuf,
    stamp: Option<SystemTime>,
    keys: Vec<Value>,
    rev: String,
    error: String,
}
static LAYOUT: LazyLock<Mutex<Layout>> = LazyLock::new(|| Mutex::new(Layout { file: folder("edge-tasten").join("tasten.json"), ..Layout::default() }));

impl Layout {
    fn read(&mut self) -> (Vec<Value>, String, String) {
        if !self.file.exists() {
            let _ = save(&self.file, FIRST.as_bytes());
        }
        match std::fs::metadata(&self.file).and_then(|m| m.modified()) {
            Ok(stamp) if self.stamp == Some(stamp) => {}
            Ok(stamp) => {
                self.stamp = Some(stamp);
                match std::fs::read_to_string(&self.file).map_err(|_| "nicht lesbar".to_owned()).and_then(|raw| Ok((parse(&raw)?, raw))) {
                    Ok((keys, raw)) => {
                        self.keys = keys;
                        self.rev = hash(raw.as_bytes(), 12);
                        self.error.clear();
                    }
                    Err(error) => self.error = error,
                }
            }
            Err(_) => {
                self.stamp = None;
                self.error = "nicht lesbar".into();
            }
        }
        (self.keys.clone(), self.rev.clone(), self.error.clone())
    }
}
fn parse(raw: &str) -> Result<Vec<Value>, Refused> {
    let data: Value = serde_json::from_str(raw).map_err(|e| format!("Schreibfehler in Zeile {}", e.line()))?;
    let keys = data.get("tasten").ok_or("tasten fehlt")?;
    check(keys, "")?;
    Ok(keys.as_array().cloned().unwrap_or_default())
}
fn check(keys: &Value, place: &str) -> Result<(), Refused> {
    let Some(keys) = keys.as_array() else { return Err(format!("{} muss eine Liste sein", if place.is_empty() { "tasten" } else { place })) };
    for (n, key) in keys.iter().enumerate() {
        let spot = format!("{place}{}. Taste", n + 1);
        let name = key["name"].as_str().filter(|name| !name.trim().is_empty()).ok_or_else(|| format!("{spot}: name fehlt"))?;
        let spot = format!("{spot} ({name})");
        let used: Vec<_> = ACTIONS.iter().filter(|a| key.get(**a).is_some()).collect();
        let [&kind] = used[..] else { return Err(format!("{spot}: genau eins von {} angeben", ACTIONS.join(", "))) };
        let value = &key[kind];
        let text = value.as_str().filter(|v| !v.is_empty() && !v.starts_with('-'));
        match (kind, text) {
            ("ordner", _) => check(value, &format!("{name}, "))?,
            ("befehl", _) => {
                if !value.as_array().is_some_and(|v| !v.is_empty() && v.iter().all(Value::is_string)) {
                    return Err(format!("{spot}: befehl ist eine Liste aus Texten"));
                }
            }
            (_, None) => return Err(format!("{spot}: {kind} ist ungültig")),
            ("url", Some(url)) => {
                let scheme = url.split_once(':').map_or("", |(s, _)| s);
                if !scheme.starts_with(|c: char| c.is_ascii_alphabetic()) || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c)) {
                    return Err(format!("{spot}: url braucht einen Anfang wie https://"));
                }
            }
            ("medien", Some(v)) if of(&MEDIA, v).is_none() => return Err(format!("{spot}: {kind} kennt {v} nicht")),
            ("ton", Some(v)) if of(&VOLUME, v).is_none() => return Err(format!("{spot}: {kind} kennt {v} nicht")),
            _ => {}
        }
        let color = |c: &str| c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit());
        if key.get("farbe").is_some_and(|c| !c.as_str().is_some_and(color)) {
            return Err(format!("{spot}: farbe wie #f1bf83 angeben"));
        }
    }
    Ok(())
}
fn of<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table.iter().find(|(n, _)| *n == name).map(|(_, script)| *script)
}
fn inside(key: &Value) -> &[Value] {
    key["ordner"].as_array().map_or(&[], Vec::as_slice)
}

/// What the widget may see: names, looks and folders, not the actions.
fn public(keys: &[Value]) -> Vec<Value> {
    keys.iter().map(|key| {
        let mut item = Map::from_iter([("name".to_owned(), key["name"].clone())]);
        for (theirs, ours) in [("symbol", "symbol"), ("farbe", "color")] {
            if key[theirs].is_string() {
                item.insert(ours.into(), key[theirs].clone());
            }
        }
        if key["ordner"].is_array() {
            item.insert("keys".into(), public(inside(key)).into());
        } else if let (Some(app), true) = (key["app"].as_str(), key.get("symbol").is_none()) {
            item.insert("icon".into(), hash(app.as_bytes(), 16).into());
        }
        Value::Object(item)
    }).collect()
}

fn app_with_icon(keys: &[Value], name: &str) -> Option<String> {
    keys.iter().find_map(|key| match key["app"].as_str() {
        Some(app) => (hash(app.as_bytes(), 16) == name).then(|| app.to_owned()),
        None => app_with_icon(inside(key), name),
    })
}
fn icon(name: &str) -> Option<Vec<u8>> {
    static DRAWING: Mutex<()> = Mutex::new(());
    let app = app_with_icon(&lock(&LAYOUT).read().0, name)?;
    let file = folder("edge-tasten").join("icons").join(format!("{name}.png"));
    let _one = lock(&DRAWING);
    if !file.is_file() {
        std::fs::create_dir_all(file.parent()?).ok()?;
        run("/usr/bin/osascript", &["-l", "JavaScript", "-e", ICON, &app, file.to_str()?], Duration::from_secs(10))?;
    }
    std::fs::read(file).ok()
}

fn home(path: &str) -> String {
    match (path.strip_prefix('~'), dirs::home_dir()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => format!("{}{rest}", home.display()),
        _ => path.to_owned(),
    }
}
/// The program and arguments a checked key stands for.
fn command(key: &Value, running: impl Fn(&str) -> bool) -> Result<Vec<String>, Refused> {
    let text = |name: &str| key[name].as_str();
    let own = |parts: &[&str]| Ok(parts.iter().map(|p| (*p).to_owned()).collect());
    if let Some(app) = text("app") {
        return own(&["/usr/bin/open", "-a", app]);
    }
    if let Some(url) = text("url") {
        return own(&["/usr/bin/open", url]);
    }
    if let Some(path) = text("pfad") {
        return own(&["/usr/bin/open", &home(path)]);
    }
    if let Some(name) = text("kurzbefehl") {
        return own(&["/usr/bin/shortcuts", "run", name]);
    }
    if let Some(script) = text("ton").and_then(|t| of(&VOLUME, t)) {
        return own(&["/usr/bin/osascript", "-e", script]);
    }
    if let Some(parts) = key["befehl"].as_array() {
        return Ok(parts.iter().filter_map(Value::as_str).map(home).collect());
    }
    let [spotify, music] = text("medien").and_then(|m| of(&MEDIA, m)).ok_or("Unbekannte Taste")?;
    let script = if running("Spotify") { spotify } else if running("Music") { music } else { return Err("Weder Spotify noch Musik läuft".into()) };
    own(&["/usr/bin/osascript", "-e", script])
}

/// The key at a place such as `9.2`: the third key in the tenth, a folder.
fn key_at<'a>(keys: &'a [Value], spot: &str) -> Option<&'a Value> {
    let mut level = keys;
    let mut found = None;
    for part in spot.split('.') {
        if part.is_empty() || part.len() > 3 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let key = level.get(part.parse::<usize>().ok()?)?;
        level = inside(key);
        found = Some(key);
    }
    found.filter(|key| key.get("ordner").is_none())
}
fn press(body: &Value) -> Result<(), Refused> {
    let (keys, rev, _) = lock(&LAYOUT).read();
    if body["rev"].as_str() != Some(&rev) {
        return Err("Tasten wurden gerade geändert, bitte noch einmal".into());
    }
    let spot = body["id"].as_str().unwrap_or_default();
    let key = key_at(&keys, spot).ok_or("Unbekannte Taste")?;
    let runs = |app: &str| run("/usr/bin/pgrep", &["-x", app], Duration::from_secs(3)).is_some_and(|o| o.status.success());
    start(command(key, runs)?, format!("{rev} {spot}"), PATIENCE)
}
/// Runs a key's program, once at a time, and waits a little to hear whether it failed.
fn start(command: Vec<String>, id: String, patience: Duration) -> Result<(), Refused> {
    static RUNNING: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    if !lock(&RUNNING).insert(id.clone()) {
        return Err("läuft noch".into());
    }
    let (tell, told) = mpsc::sync_channel(1);
    std::thread::spawn(move || {
        let ran = std::process::Command::new(&command[0]).args(&command[1..])
            .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).output();
        let result = match ran {
            Ok(out) if out.status.success() => Ok(()),
            Ok(out) => Err(match String::from_utf8_lossy(&out.stderr).trim().lines().last() {
                Some(line) => line.chars().take(160).collect(),
                None => format!("Fehler {}", out.status.code().unwrap_or(-1)),
            }),
            Err(_) => Err("nicht ausführbar".to_owned()),
        };
        lock(&RUNNING).remove(&id);
        let _ = tell.send(result);
    });
    told.recv_timeout(patience).unwrap_or(Ok(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn the_supplied_keys_are_valid_and_their_actions_stay_here() {
        let keys = parse(FIRST).unwrap();
        let shown = Value::from(public(&keys)).to_string();
        assert!(shown.contains("Kalender") && shown.contains("\"icon\""));
        assert!(["pmset", "https://", "~/", "Calendar"].iter().all(|secret| !shown.contains(secret)), "{shown}");
    }

    #[test]
    fn a_mistake_says_where_it_is() {
        let wrong = |keys: &str| parse(&format!("{{\"tasten\":{keys}}}")).unwrap_err();
        assert_eq!(parse("{\n\"tasten\": [\n}").unwrap_err(), "Schreibfehler in Zeile 3");
        assert_eq!(parse("{}").unwrap_err(), "tasten fehlt");
        assert_eq!(wrong("1"), "tasten muss eine Liste sein");
        assert_eq!(wrong(r#"[{"app":"A"}]"#), "1. Taste: name fehlt");
        assert!(wrong(r#"[{"name":"X"}]"#).starts_with("1. Taste (X): genau eins von app, url"));
        assert_eq!(wrong(r#"[{"name":"O","ordner":[{"name":"X","app":"-g"}]}]"#), "O, 1. Taste (X): app ist ungültig");
        assert_eq!(wrong(r#"[{"name":"X","url":"github.com"}]"#), "1. Taste (X): url braucht einen Anfang wie https://");
        assert_eq!(wrong(r#"[{"name":"X","ton":"laut"}]"#), "1. Taste (X): ton kennt laut nicht");
        assert_eq!(wrong(r#"[{"name":"X","befehl":["a",1]}]"#), "1. Taste (X): befehl ist eine Liste aus Texten");
        assert_eq!(wrong(r#"[{"name":"X","app":"A","farbe":"rot"}]"#), "1. Taste (X): farbe wie #f1bf83 angeben");
    }

    #[test]
    fn a_broken_edit_keeps_the_last_good_keys() {
        let dir = tempfile::tempdir().unwrap();
        let mut layout = Layout { file: dir.path().join("sub/tasten.json"), ..Layout::default() };
        let (keys, rev, error) = layout.read();
        assert_eq!((keys.is_empty(), error.as_str()), (false, ""), "a new user gets keys");
        std::fs::write(&layout.file, "{").unwrap();
        layout.stamp = None;
        let (kept, same, error) = layout.read();
        assert_eq!((kept, same, error.as_str()), (keys, rev, "Schreibfehler in Zeile 1"));
    }

    #[test]
    fn a_press_finds_its_key_and_only_that() {
        let keys = parse(r#"{"tasten":[{"name":"A","app":"Mail"},{"name":"O","ordner":[{"name":"P","medien":"play"},{"name":"Q","pfad":"~/x"}]}]}"#).unwrap();
        let find = |spot: &str| key_at(&keys, spot);
        assert_eq!(command(find("0").unwrap(), |_| true).unwrap(), ["/usr/bin/open", "-a", "Mail"]);
        assert_eq!(command(find("1.0").unwrap(), |app| app == "Music").unwrap()[2], "tell application \"Music\" to playpause");
        assert_eq!(command(find("1.0").unwrap(), |_| false), Err("Weder Spotify noch Musik läuft".into()));
        assert_eq!(command(find("1.1").unwrap(), |_| true).unwrap()[1], format!("{}/x", dirs::home_dir().unwrap().display()));
        for spot in ["1", "2", "1.9", "0.0", "", "1.", "-1", "+0", "0000", "x"] {
            assert!(find(spot).is_none(), "{spot}");
        }
    }

    #[test]
    fn a_key_reports_a_failure_and_doesnt_run_twice() {
        let sh = |script: &str| ["/bin/sh", "-c", script].map(String::from).to_vec();
        let wait = Duration::from_secs(5);
        assert_eq!(start(sh("true"), "a".into(), wait), Ok(()));
        assert_eq!(start(sh("echo one >&2; echo two >&2; exit 3"), "b".into(), wait), Err("two".into()));
        assert_eq!(start(sh("exit 3"), "c".into(), wait), Err("Fehler 3".into()));
        assert_eq!(start(vec!["/no/such".into()], "d".into(), wait), Err("nicht ausführbar".into()));
        assert_eq!(start(sh("sleep 1"), "e".into(), Duration::from_millis(50)), Ok(()), "still running");
        assert_eq!(start(sh("true"), "e".into(), wait), Err("läuft noch".into()));
    }

    #[test]
    fn a_path_only_grows_the_users_own_home() {
        assert_eq!(home("/a/~"), "/a/~");
        assert_eq!(home("~other/x"), "~other/x");
        assert!(Path::new(&home("~")).is_absolute());
    }
}
