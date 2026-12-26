//! A page of keys, each of which opens an app, a link or a file, runs a shortcut or a
//! command, or presses a media key.
//!
//! What a key does is in `tasten.json`, which the user edits; a widget gets names and looks,
//! and can only say which key was pressed. A mistake in the file keeps the last good keys and
//! says where it is.
use super::Refused;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::time::SystemTime;

/// What a widget can ask of the keys.
pub trait Keys {
    fn layout(&self) -> Layout;
    fn press(&self, body: &Value) -> Result<(), Refused>;
    fn icon(&self, name: &str) -> Option<Vec<u8>>;
}
/// The file with the user's keys. A new user gets it filled with the first ones.
pub trait File {
    fn changed(&self) -> Option<SystemTime>;
    fn read(&self) -> Option<String>;
}
/// What pressing a key needs of the Mac.
pub trait Desk {
    fn running(&self, app: &str) -> bool;
    /// The user's folder, for paths that begin with `~`.
    fn home(&self) -> Option<String>;
    /// Runs a program, once at a time for each `id`.
    fn start(&self, command: Vec<String>, id: String) -> Result<(), Refused>;
}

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
fn hash(data: &[u8], digits: usize) -> String {
    let mut text: String = Sha256::digest(data).iter().map(|b| format!("{b:02x}")).collect();
    text.truncate(digits);
    text
}

/// The keys, read again whenever their file changes.
#[derive(Clone, Default)]
pub struct Layout {
    stamp: Option<SystemTime>,
    pub keys: Vec<Value>,
    pub rev: String,
    pub error: String,
}
impl Layout {
    pub fn refresh(&mut self, file: &impl File) {
        let now = file.changed();
        if now.is_some() && now == self.stamp {
            return;
        }
        self.stamp = now;
        match now.and_then(|_| file.read()).ok_or_else(|| "nicht lesbar".to_owned()).and_then(|raw| Ok((parse(&raw)?, raw))) {
            Ok((keys, raw)) => {
                self.keys = keys;
                self.rev = hash(raw.as_bytes(), 12);
                self.error.clear();
            }
            Err(error) => self.error = error,
        }
    }
    /// What a widget may see: names, looks and folders, not the actions.
    pub fn shown(&self) -> Vec<Value> {
        public(&self.keys)
    }
    /// The app whose icon a widget asks for by the name `shown` gave it.
    pub fn app(&self, icon: &str) -> Option<String> {
        app_with_icon(&self.keys, icon)
    }
}
/// Presses the key at `spot` in the layout `rev` names.
pub fn press(layout: &Layout, body: &Value, desk: &impl Desk) -> Result<(), Refused> {
    if body["rev"].as_str() != Some(&layout.rev) {
        return Err("Tasten wurden gerade geändert, bitte noch einmal".into());
    }
    let spot = body["id"].as_str().unwrap_or_default();
    let key = key_at(&layout.keys, spot).ok_or("Unbekannte Taste")?;
    desk.start(command(key, desk)?, format!("{} {spot}", layout.rev))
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
fn home(path: &str, desk: &impl Desk) -> String {
    match (path.strip_prefix('~'), desk.home()) {
        (Some(rest), Some(home)) if rest.is_empty() || rest.starts_with('/') => format!("{home}{rest}"),
        _ => path.to_owned(),
    }
}
/// The program and arguments a checked key stands for.
fn command(key: &Value, desk: &impl Desk) -> Result<Vec<String>, Refused> {
    let text = |name: &str| key[name].as_str();
    let own = |parts: &[&str]| Ok(parts.iter().map(|p| (*p).to_owned()).collect());
    if let Some(app) = text("app") {
        return own(&["/usr/bin/open", "-a", app]);
    }
    if let Some(url) = text("url") {
        return own(&["/usr/bin/open", url]);
    }
    if let Some(path) = text("pfad") {
        return own(&["/usr/bin/open", &home(path, desk)]);
    }
    if let Some(name) = text("kurzbefehl") {
        return own(&["/usr/bin/shortcuts", "run", name]);
    }
    if let Some(script) = text("ton").and_then(|t| of(&VOLUME, t)) {
        return own(&["/usr/bin/osascript", "-e", script]);
    }
    if let Some(parts) = key["befehl"].as_array() {
        return Ok(parts.iter().filter_map(Value::as_str).map(|p| home(p, desk)).collect());
    }
    let [spotify, music] = text("medien").and_then(|m| of(&MEDIA, m)).ok_or("Unbekannte Taste")?;
    let script = if desk.running("Spotify") { spotify } else if desk.running("Music") { music } else { return Err("Weder Spotify noch Musik läuft".into()) };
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
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::time::Duration;

    const FIRST: &str = include_str!("../keys.json");

    /// A Mac where one app runs, which notes what it was to start.
    struct Fake(&'static str, RefCell<Vec<String>>);
    fn with(app: &'static str) -> Fake {
        Fake(app, RefCell::default())
    }
    impl Desk for Fake {
        fn running(&self, app: &str) -> bool { self.0 == app }
        fn home(&self) -> Option<String> { Some("/Users/me".into()) }
        fn start(&self, command: Vec<String>, id: String) -> Result<(), Refused> { self.1.borrow_mut().push(format!("{id}: {}", command.join(" "))); Ok(()) }
    }
    struct Text(&'static str, Cell<u64>);
    impl File for Text {
        fn changed(&self) -> Option<SystemTime> { Some(SystemTime::UNIX_EPOCH + Duration::from_secs(self.1.get())).filter(|_| self.1.get() > 0) }
        fn read(&self) -> Option<String> { Some(self.0.into()) }
    }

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
        let mut layout = Layout::default();
        layout.refresh(&Text(FIRST, Cell::new(1)));
        let (keys, rev) = (layout.keys.clone(), layout.rev.clone());
        assert_eq!((keys.is_empty(), layout.error.as_str()), (false, ""));
        layout.refresh(&Text("{", Cell::new(1)));
        assert_eq!(layout.error, "", "not read again until it changes");
        layout.refresh(&Text("{", Cell::new(2)));
        assert_eq!((&layout.keys, &layout.rev, layout.error.as_str()), (&keys, &rev, "Schreibfehler in Zeile 1"));
        layout.refresh(&Text(FIRST, Cell::new(0)));
        assert_eq!(layout.error, "nicht lesbar", "the file is gone");
        layout.refresh(&Text(FIRST, Cell::new(2)));
        assert_eq!(layout.error, "");
    }

    #[test]
    fn a_press_starts_its_key_in_the_layout_the_widget_saw() {
        let (mut layout, desk) = (Layout::default(), with(""));
        layout.refresh(&Text(r#"{"tasten":[{"name":"A","app":"Mail"}]}"#, Cell::new(1)));
        let rev = layout.rev.clone();
        press(&layout, &serde_json::json!({"rev": rev, "id": "0"}), &desk).unwrap();
        assert_eq!(*desk.1.borrow(), [format!("{rev} 0: /usr/bin/open -a Mail")]);
        assert!(press(&layout, &serde_json::json!({"rev": "old", "id": "0"}), &desk).unwrap_err().contains("gerade geändert"));
        assert_eq!(press(&layout, &serde_json::json!({"rev": rev, "id": "7"}), &desk), Err("Unbekannte Taste".into()));
    }

    #[test]
    fn a_press_finds_its_key_and_only_that() {
        let keys = parse(r#"{"tasten":[{"name":"A","app":"Mail"},{"name":"O","ordner":[{"name":"P","medien":"play"},{"name":"Q","pfad":"~/x"}]}]}"#).unwrap();
        let find = |spot: &str| key_at(&keys, spot);
        assert_eq!(command(find("0").unwrap(), &with("")).unwrap(), ["/usr/bin/open", "-a", "Mail"]);
        assert_eq!(command(find("1.0").unwrap(), &with("Music")).unwrap()[2], "tell application \"Music\" to playpause");
        assert_eq!(command(find("1.0").unwrap(), &with("")), Err("Weder Spotify noch Musik läuft".into()));
        assert_eq!(command(find("1.1").unwrap(), &with("")).unwrap()[1], "/Users/me/x");
        for spot in ["1", "2", "1.9", "0.0", "", "1.", "-1", "+0", "0000", "x"] {
            assert!(find(spot).is_none(), "{spot}");
        }
    }

    #[test]
    fn a_path_only_grows_the_users_own_home() {
        for (path, full) in [("/a/~", "/a/~"), ("~other/x", "~other/x"), ("~", "/Users/me"), ("~/x", "/Users/me/x")] {
            assert_eq!(home(path, &with("")), full);
        }
    }
}
