//! Pages and widgets pinned to the Mac desktop, per Space.
//!
//! A pin names a layout page, and optionally one section on it, and the Spaces it shows
//! on: every Space, or a list of Space keys from `spaces.rs`. Each Space keeps its own
//! frame, so moving a pin on one Desktop leaves it where it was on the others. Pins live
//! in `desktop-pins.json`, apart from `general.json`, so a window move doesn't rewrite
//! every preference. A file that doesn't parse or validate loads as empty and is kept
//! beside it as `desktop-pins.json.bad`; it never stops the app from launching.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use tauri::{Manager, WebviewWindow};

pub const MAX_PINS: usize = 24;
pub const MAX_SPACES: usize = 16;
const MAX_ID: usize = 64;
/// Key of an Every Space pin's one frame.
pub const EVERY: &str = "every";
const MIN_SIZE: f64 = 120.;
const MAX_SIZE: f64 = 8192.;
const MAX_COORD: f64 = 32768.;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnSpaces {
    Every,
    Only(Vec<String>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Layer {
    #[default]
    Behind,
    Above,
}

/// Where a pin's window sits on one Space, in macOS points, and on which display.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(default)]
    pub display: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    pub id: String,
    pub page: String,
    #[serde(default)]
    pub slot: Option<String>,
    pub spaces: OnSpaces,
    #[serde(default)]
    pub layer: Layer,
    /// The size a new window starts at, before the user resizes it.
    pub size: [f64; 2],
    /// Per Space key (or `every`).
    #[serde(default)]
    pub frames: BTreeMap<String, Frame>,
    /// The page or section is gone from the layout; Settings offers Unpin.
    #[serde(default)]
    pub orphaned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Store {
    pub pins: Vec<Pin>,
}

/// What Settings sends to add or change a pin. Frames stay Rust's: they follow the windows.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PinEdit {
    #[serde(default)]
    pub id: Option<String>,
    pub page: String,
    #[serde(default)]
    pub slot: Option<String>,
    pub spaces: OnSpaces,
    #[serde(default)]
    pub layer: Layer,
    pub size: [f64; 2],
}

fn plain_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_ID && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
/// Pin ids are Dashledge's own: hex, so a window label `desktop-<pin>-<n>` splits cleanly.
fn pin_id(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit())
}
fn space_key(s: &str) -> bool {
    !s.is_empty() && s.len() <= MAX_ID && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"-:_".contains(&b))
}
fn size_ok(w: f64, h: f64) -> bool {
    (MIN_SIZE..=MAX_SIZE).contains(&w) && (MIN_SIZE..=MAX_SIZE).contains(&h)
}

impl Frame {
    fn valid(&self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.x.abs() <= MAX_COORD && self.y.abs() <= MAX_COORD
            && size_ok(self.w, self.h) && self.display.len() <= MAX_ID
    }
}

impl Pin {
    fn validate(&self) -> Result<(), String> {
        let spaces_ok = match &self.spaces {
            OnSpaces::Every => true,
            // Empty only after its Spaces were deleted; Settings then asks for new ones.
            OnSpaces::Only(list) => list.len() <= MAX_SPACES && list.iter().all(|k| space_key(k))
                && list.iter().collect::<std::collections::BTreeSet<_>>().len() == list.len(),
        };
        if !pin_id(&self.id) || !plain_id(&self.page) || !self.slot.as_deref().is_none_or(plain_id) || !spaces_ok
            || !size_ok(self.size[0], self.size[1]) || self.frames.len() > MAX_SPACES + 1
            || !self.frames.iter().all(|(k, f)| (k == EVERY || space_key(k)) && f.valid())
        {
            return Err("Invalid desktop pin".into());
        }
        Ok(())
    }
    /// Whether this pin shows on the Space with `key`.
    pub fn on(&self, key: &str) -> bool {
        match &self.spaces {
            OnSpaces::Every => true,
            OnSpaces::Only(list) => list.iter().any(|k| k == key),
        }
    }
    /// The frame key for a Space: the Space itself, or `every`.
    pub fn frame_key<'a>(&self, space: &'a str) -> &'a str {
        if self.spaces == OnSpaces::Every { EVERY } else { space }
    }
}

impl Store {
    fn validate(&self) -> Result<(), String> {
        if self.pins.len() > MAX_PINS {
            return Err(format!("Pin up to {MAX_PINS} pages and widgets"));
        }
        let ids: std::collections::BTreeSet<_> = self.pins.iter().map(|p| &p.id).collect();
        if ids.len() != self.pins.len() {
            return Err("Invalid desktop pin".into());
        }
        self.pins.iter().try_for_each(Pin::validate)
    }

    /// Adds or changes a pin, keeping the frames of the Spaces it still shows on.
    /// Returns the pin's id.
    pub fn apply(&mut self, edit: PinEdit, new_id: impl FnOnce() -> String) -> Result<String, String> {
        if edit.spaces == OnSpaces::Only(vec![]) {
            return Err("Choose at least one Space".into());
        }
        let existing = edit.id.as_deref().and_then(|id| self.pins.iter().position(|p| p.id == id));
        if edit.id.is_some() && existing.is_none() {
            return Err("That pin was removed. Reopen Settings.".into());
        }
        let mut pin = Pin {
            id: edit.id.unwrap_or_else(new_id),
            page: edit.page,
            slot: edit.slot,
            spaces: edit.spaces,
            layer: edit.layer,
            size: edit.size,
            frames: BTreeMap::new(),
            orphaned: false,
        };
        if let Some(i) = existing {
            let old = &self.pins[i];
            // Keep frames only where they still mean something: moving between Every Space
            // and a list of Spaces starts the new windows fresh.
            if (old.spaces == OnSpaces::Every) == (pin.spaces == OnSpaces::Every) {
                pin.frames = old.frames.iter().filter(|(k, _)| k.as_str() == EVERY || pin.on(k))
                    .map(|(k, f)| (k.clone(), f.clone())).collect();
            }
        }
        let mut next = self.clone();
        match existing {
            Some(i) => next.pins[i] = pin.clone(),
            None => next.pins.push(pin.clone()),
        }
        next.validate()?;
        *self = next;
        Ok(pin.id)
    }

    /// Unpins from one Space, or everywhere when `space` is `None` or it was the last one.
    pub fn remove(&mut self, id: &str, space: Option<&str>) {
        let Some(i) = self.pins.iter().position(|p| p.id == id) else { return };
        if let (Some(key), OnSpaces::Only(list)) = (space, &mut self.pins[i].spaces) {
            list.retain(|k| k != key);
            if !list.is_empty() {
                self.pins[i].frames.remove(key);
                return;
            }
        }
        self.pins.remove(i);
    }

    /// Forgets where a pin's windows were, so they open at its starting size again.
    pub fn reset_frames(&mut self, id: &str) -> bool {
        self.pins.iter_mut().find(|p| p.id == id).is_some_and(|p| !std::mem::take(&mut p.frames).is_empty())
    }

    /// Records where the user put a pin's window on one Space. Out-of-range frames are ignored.
    pub fn set_frame(&mut self, id: &str, space: &str, frame: Frame) -> bool {
        let Some(pin) = self.pins.iter_mut().find(|p| p.id == id) else { return false };
        let key = pin.frame_key(space).to_string();
        if !frame.valid() || !(key == EVERY || pin.on(&key)) || pin.frames.get(&key) == Some(&frame) {
            return false;
        }
        pin.frames.insert(key, frame);
        true
    }

    /// Forgets placements on Spaces that no longer exist. The pin stays, listed with the
    /// Spaces it still has; one left with none shows in Settings until the user picks again.
    pub fn forget_spaces(&mut self, alive: &[String]) -> bool {
        let mut changed = false;
        for pin in &mut self.pins {
            if let OnSpaces::Only(list) = &mut pin.spaces {
                let before = list.len();
                list.retain(|k| alive.contains(k));
                changed |= list.len() != before;
            }
            let before = pin.frames.len();
            pin.frames.retain(|k, _| k == EVERY || alive.contains(k));
            changed |= pin.frames.len() != before;
        }
        changed
    }
}

/// Reads the file, or empty when it's missing, unreadable or invalid. An invalid file is
/// kept as `.bad` so nothing is lost silently.
pub fn load_from(file: &Path) -> Store {
    let data = match std::fs::read(file) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Store::default(),
        Err(e) => {
            crate::log(&format!("desktop pins: could not read the file: {e}"));
            return Store::default();
        }
    };
    match serde_json::from_slice::<Store>(&data).map_err(|e| e.to_string()).and_then(|s| s.validate().map(|_| s)) {
        Ok(s) => s,
        Err(e) => {
            crate::log(&format!("desktop pins: ignoring an invalid file: {e}"));
            let _ = std::fs::rename(file, file.with_extension("json.bad"));
            Store::default()
        }
    }
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Default::default);
static FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

pub fn init(app: &tauri::AppHandle) {
    let Ok(dir) = app.path().app_local_data_dir() else { return };
    let file = dir.join("desktop-pins.json");
    *STORE.lock().unwrap() = load_from(&file);
    let _ = FILE.set(file);
}
pub fn pins() -> Vec<Pin> {
    STORE.lock().unwrap().pins.clone()
}
/// Changes the store and writes it. The change is dropped when the write fails.
pub fn update<T>(change: impl FnOnce(&mut Store) -> Result<T, String>) -> Result<T, String> {
    let mut store = STORE.lock().unwrap();
    let mut next = store.clone();
    let out = change(&mut next)?;
    if next != *store {
        let file = FILE.get().ok_or("Desktop pins aren't ready yet")?;
        crate::general::persist_json(file, &next)?;
        *store = next;
    }
    Ok(out)
}

fn new_id() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 8];
    ring::rand::SystemRandom::new().fill(&mut bytes).expect("system randomness");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn settings_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to change desktop pins".into());
    }
    Ok(())
}
/// The pin id in a desktop window's label, `desktop-<pin>-<n>`.
pub fn pin_of(label: &str) -> Option<&str> {
    let id = label.strip_prefix("desktop-")?.split('-').next()?;
    pin_id(id).then_some(id)
}

/// The pins and the Mac's Desktops, for Settings. `spaces` is null when this macOS
/// doesn't let Dashledge read them, and only Every Space can be offered; off the Mac it's
/// always null. `abilities` says what this system lets a pin's window do.
#[tauri::command]
pub fn desktop_pins() -> serde_json::Value {
    serde_json::json!({"pins": pins(), "spaces": crate::spaces::read(), "abilities": crate::desktop_layer::abilities()})
}
// Async because it can build a window: a sync command runs on the main thread inside
// WebView2's message handler, where building one deadlocks on Windows.
#[tauri::command]
pub async fn desktop_pin_save(window: WebviewWindow, pin: PinEdit) -> Result<String, String> {
    settings_only(&window)?;
    let id = update(|s| s.apply(pin, new_id))?;
    sync();
    Ok(id)
}
// Async because it can build a window: a sync command runs on the main thread inside
// WebView2's message handler, where building one deadlocks on Windows.
#[tauri::command]
pub async fn desktop_pin_remove(window: WebviewWindow, id: String, space: Option<String>) -> Result<(), String> {
    settings_only(&window)?;
    update(|s| Ok(s.remove(&id, space.as_deref())))?;
    sync();
    Ok(())
}
/// Settings › ⋯ › Reset position: the pin's windows go back to its starting size and spot.
#[tauri::command]
pub fn desktop_pin_reset(window: WebviewWindow, id: String) -> Result<(), String> {
    settings_only(&window)?;
    update(|s| Ok(s.reset_frames(&id)))?;
    reset_windows(&id);
    Ok(())
}
/// Where a pin lands when Settings moves it to (x, y): its size kept, its display the one
/// under its centre.
fn moved_frame(base: &Frame, x: f64, y: f64, monitors: &[Monitor]) -> Frame {
    let (x, y) = (x.round(), y.round());
    Frame { x, y, w: base.w, h: base.h, display: display_at(monitors, x + base.w / 2., y + base.h / 2.) }
}
/// Settings › Desktop: a pin's box dragged in a Desktop's preview. While dragging (`done`
/// false) the open window follows; on release the spot is saved, so a window not yet made
/// (its Space not visited since launch) opens there.
#[tauri::command]
pub fn desktop_pin_move(window: WebviewWindow, id: String, space: String, x: f64, y: f64, done: bool) -> Result<(), String> {
    settings_only(&window)?;
    if !x.is_finite() || !y.is_finite() || x.abs() > MAX_COORD || y.abs() > MAX_COORD {
        return Err("Invalid position".into());
    }
    let pin = pins().into_iter().find(|p| p.id == id).ok_or("That pin was removed. Reopen Settings.")?;
    let key = pin.frame_key(&space).to_string();
    if !(key == EVERY || pin.on(&key)) {
        return Err("That widget isn't on this Desktop".into());
    }
    let monitors = monitors();
    let base = pin.frames.get(&key).cloned().unwrap_or_else(|| start_frame(&pin, &key, &monitors, 0));
    let frame = moved_frame(&base, x, y, &monitors);
    if let Some(win) = crate::APP.get().and_then(|a| a.get_webview_window(&label(&id, &key))) {
        crate::desktop_layer::move_to(&win, frame.x, frame.y);
    }
    if done {
        update(|s| Ok(s.set_frame(&id, &key, frame)))?;
    }
    Ok(())
}
/// Whether a canvas a desktop window reports is a shape worth locking to.
fn aspect_ok(w: f64, h: f64) -> bool {
    (1.0..=10000.0).contains(&w) && (1.0..=10000.0).contains(&h) && (w / h).clamp(0.05, 20.0) == w / h
}
/// From a desktop window: the canvas its page or section draws at. The window keeps that
/// shape from now on, so resizing it scales the widget with no bars.
#[tauri::command]
pub fn desktop_window_aspect(window: WebviewWindow, w: f64, h: f64) -> Result<(), String> {
    pin_of(window.label()).ok_or("Only a desktop window can report this")?;
    if !aspect_ok(w, h) {
        return Err("Invalid size".into());
    }
    crate::spaces::lock_aspect(&window, w, h)
}
/// From a desktop window's move grip, off the Mac: the system's own move loop, which
/// works on Wayland too. The Mac moves pins with ⌥ Option-drag instead.
#[tauri::command]
pub fn desktop_window_drag(window: WebviewWindow) -> Result<(), String> {
    pin_of(window.label()).ok_or("Only a desktop window can be moved this way")?;
    window.start_dragging().map_err(|e| e.to_string())
}
/// From a desktop window: what its page does itself. A Wayland layer surface can't use
/// the system's move or resize loops, so its page moves and resizes it.
#[tauri::command]
pub fn desktop_window_abilities(window: WebviewWindow) -> Result<crate::desktop_layer::Abilities, String> {
    pin_of(window.label()).ok_or("Only a desktop window can ask this")?;
    Ok(crate::desktop_layer::window_abilities(window.label()))
}
/// From a layer surface's grip: moves the window by `dx`, `dy`, saving the spot once the
/// drag is `done`.
#[tauri::command]
pub fn desktop_window_nudge(window: WebviewWindow, dx: f64, dy: f64, done: bool) -> Result<(), String> {
    pin_of(window.label()).ok_or("Only a desktop window can be moved this way")?;
    if !dx.is_finite() || !dy.is_finite() || dx.abs() > MAX_COORD || dy.abs() > MAX_COORD {
        return Err("Invalid position".into());
    }
    crate::desktop_layer::nudge(&window, dx, dy)?;
    if done {
        save_frame(window.label());
    }
    Ok(())
}
/// From a layer surface's resize corner: sizes the window, then snaps it to its widget's
/// shape and saves it once the drag is `done`.
#[tauri::command]
pub fn desktop_window_resize(window: WebviewWindow, w: f64, h: f64, done: bool) -> Result<(), String> {
    pin_of(window.label()).ok_or("Only a desktop window can be resized this way")?;
    if crate::desktop_layer::position(window.label()).is_none() {
        return Err("This window resizes from its edges".into());
    }
    if !size_ok(w, h) {
        return Err("Invalid size".into());
    }
    crate::desktop_layer::set_size(&window, w.round(), h.round())?;
    if done {
        save_frame(window.label());
    }
    Ok(())
}
/// From a desktop window whose page or section is gone from the layout.
#[tauri::command]
pub fn desktop_pin_orphaned(window: WebviewWindow) -> Result<(), String> {
    let id = pin_of(window.label()).ok_or("Only a desktop window can report this")?.to_string();
    update(|s| {
        if let Some(p) = s.pins.iter_mut().find(|p| p.id == id) {
            p.orphaned = true;
        }
        Ok(())
    })
}

// ---- Windows -------------------------------------------------------------------------
//
// One window per (pin, Space), labelled `desktop-<pin>-<hash of the Space key>`. A window
// that doesn't join all Spaces stays on the Space where it first appears, so a pin's
// window for a Space is created the first time that Space is in front. Every Space pins
// get one window that joins all Spaces. Closed windows release their widget feeds
// through the reapers in `widget_host.rs` and `package_connector.rs`.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{WebviewUrl, WebviewWindowBuilder};

/// An open desktop window: which pin, which Space key (or `every`), and how it was made.
#[derive(Clone, Debug, PartialEq)]
struct Open {
    pin: String,
    space: String,
    every: bool,
    layer: Layer,
    url: String,
}
static OPEN: LazyLock<Mutex<HashMap<String, Open>>> = LazyLock::new(Default::default);
/// Space key → display, for every Space seen this run: a Space is forgotten only when its
/// display is still there and it isn't, so unplugging a display keeps its placements.
static SEEN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
/// Menu bar › Desktop widgets › Hide all. Not saved: the next launch shows them again.
static HIDDEN: AtomicBool = AtomicBool::new(false);
static PENDING: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(Default::default);
/// Windows `sync` closed to make again (a new layer, Every Space or page). The label stays
/// taken until the window is gone, so the new one is made when it reports Destroyed.
static REMAKE: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
const SAVE_AFTER: Duration = Duration::from_millis(500);

fn fnv(s: &str) -> String {
    let mut h: u32 = 0x811c9dc5;
    for b in s.bytes() {
        h = (h ^ b as u32).wrapping_mul(0x01000193);
    }
    format!("{h:08x}")
}
pub fn label(pin: &str, space: &str) -> String {
    format!("desktop-{pin}-{}", fnv(space))
}
fn url(pin: &Pin) -> String {
    match &pin.slot {
        Some(slot) => format!("desktop.html?host=desktop&page={}&slot={slot}", pin.page),
        None => format!("desktop.html?host=desktop&page={}", pin.page),
    }
}

/// What should be open: (label, Open) for each pin on the Space in front, plus every
/// window already open whose pin still shows on its Space.
fn wanted(pins: &[Pin], active: Option<&str>, open: &HashMap<String, Open>) -> HashMap<String, Open> {
    let mut out = HashMap::new();
    for pin in pins {
        let every = pin.spaces == OnSpaces::Every;
        let mut keys: Vec<String> = Vec::new();
        if every {
            keys.push(EVERY.into());
        } else {
            keys.extend(active.filter(|k| pin.on(k)).map(str::to_string));
            keys.extend(open.values().filter(|o| o.pin == pin.id && !o.every && pin.on(&o.space)).map(|o| o.space.clone()));
        }
        for space in keys {
            out.insert(label(&pin.id, &space), Open { pin: pin.id.clone(), space, every, layer: pin.layer, url: url(pin) });
        }
    }
    out
}

struct Monitor {
    id: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    main: bool,
}
fn monitors() -> Vec<Monitor> {
    crate::touch::monitors().into_iter().filter_map(|m| Some(Monitor {
        id: m["id"].as_str()?.to_string(),
        x: m["x"].as_f64()?,
        y: m["y"].as_f64()?,
        w: m["width"].as_f64()?,
        h: m["height"].as_f64()?,
        main: m["main"].as_bool().unwrap_or(false),
    })).collect()
}
/// The displays' arrangement, to notice a change: a new scale or resolution changes a
/// display's size, which a layer surface needs to know to stay inside it.
fn layout(monitors: &[Monitor]) -> String {
    monitors.iter().map(|m| format!("{}@{},{} {}x{};", m.id, m.x, m.y, m.w, m.h)).collect()
}
fn display_at(monitors: &[Monitor], x: f64, y: f64) -> String {
    monitors.iter().find(|m| x >= m.x && x < m.x + m.w && y >= m.y && y < m.y + m.h)
        .map(|m| m.id.clone()).unwrap_or_default()
}
/// Where a new window opens: its Space's saved frame, else the pin's frame on another
/// Space, else the bottom left of the main display, stepped so new pins don't stack.
fn start_frame(pin: &Pin, key: &str, monitors: &[Monitor], step: usize) -> Frame {
    if let Some(f) = pin.frames.get(key).or_else(|| pin.frames.values().next()) {
        return f.clone();
    }
    let main = monitors.iter().find(|m| m.main).or(monitors.first());
    let (x, y, display) = main.map_or((80., 120., String::new()), |m| (m.x + 60., m.y + m.h - pin.size[1] - 140., m.id.clone()));
    let offset = 32. * step as f64;
    Frame { x: x + offset, y: y - offset, w: pin.size[0], h: pin.size[1], display }
}

fn on_window_event(label: String, event: &tauri::WindowEvent) {
    match event {
        tauri::WindowEvent::Moved(_) | tauri::WindowEvent::Resized(_) => {
            PENDING.lock().unwrap().insert(label.clone(), Instant::now());
            std::thread::spawn(move || {
                std::thread::sleep(SAVE_AFTER);
                let due = PENDING.lock().unwrap().get(&label).is_some_and(|t| t.elapsed() >= SAVE_AFTER);
                if due {
                    PENDING.lock().unwrap().remove(&label);
                    save_frame(&label);
                }
            });
        }
        tauri::WindowEvent::Destroyed => {
            OPEN.lock().unwrap().remove(&label);
            crate::desktop_layer::forget(&label);
            if REMAKE.lock().unwrap().remove(&label) {
                sync();
            }
        }
        _ => {}
    }
}
fn save_frame(label: &str) {
    let Some(app) = crate::APP.get() else { return };
    let (Some(win), Some(open)) = (app.get_webview_window(label), OPEN.lock().unwrap().get(label).cloned()) else { return };
    if !win.is_visible().unwrap_or(false) {
        return;
    }
    let scale = win.scale_factor().unwrap_or(1.0);
    // Off the Mac the size saved and settled is the inner size: the one `open_window` and
    // `set_size` set and the widget's shape is measured on. A Windows window keeps its
    // invisible resize borders without decorations, so its outer size is larger; snapping
    // that and setting it as the inner size grew the window on every pass, without end.
    // GTK's frame extents for a layer surface are wrong too (552x170 for a 282x397 pin on Sway).
    let size = if cfg!(target_os = "macos") { win.outer_size() } else { win.inner_size() };
    let (Ok(p), Ok(s)) = (win.outer_position(), size) else { return };
    let (mut p, s) = (p.to_logical::<f64>(scale), s.to_logical::<f64>(scale));
    // A layer surface reports no position; Dashledge keeps it.
    if let Some((x, y)) = crate::desktop_layer::position(label) {
        (p.x, p.y) = (x, y);
    }
    let saved = pins().into_iter().find(|pin| pin.id == open.pin).and_then(|pin| pin.frames.get(pin.frame_key(&open.space)).cloned());
    // Off the Mac a resize ends here, so the window snaps to its widget's shape; the
    // Resized that follows saves it.
    if let Some((w, h)) = crate::desktop_layer::settle(label, saved.as_ref().map(|f| (f.w, f.h)), (s.width, s.height)) {
        let _ = crate::desktop_layer::set_size(&win, w, h);
        return;
    }
    let frame = placed(saved.as_ref(), (p.x, p.y, s.width, s.height), crate::desktop_layer::placed_here(label), &monitors());
    let _ = update(|store| Ok(store.set_frame(&open.pin, &open.space, frame)));
}

/// The frame to save for a window at `now` (x, y, w, h). Where the system doesn't let
/// Dashledge place windows (Wayland), the position it reports means nothing, so the saved
/// spot stays.
fn placed(saved: Option<&Frame>, now: (f64, f64, f64, f64), positioned: bool, monitors: &[Monitor]) -> Frame {
    let (x, y, w, h) = now;
    let (x, y, display) = match saved {
        Some(f) if !positioned => (f.x, f.y, f.display.clone()),
        _ => (x.round(), y.round(), display_at(monitors, x + w / 2., y + h / 2.)),
    };
    Frame { x, y, w: w.round(), h: h.round(), display }
}

fn open_window(app: &tauri::AppHandle, label: &str, open: &Open, frame: &Frame, show: bool) -> Result<(), String> {
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App(open.url.clone().into()));
    // Off the Mac the window's layer is set before it exists, so it never shows on the
    // wrong one; the Mac's native code sets its level once it's built.
    #[cfg(not(target_os = "macos"))]
    let builder = builder
        .always_on_top(open.layer == Layer::Above)
        .always_on_bottom(open.layer == Layer::Behind)
        .visible_on_all_workspaces(open.every);
    // Out of the taskbar and Alt+Tab on Windows, as long as the window lives.
    #[cfg(windows)]
    let builder = match crate::desktop_layer::owner() {
        Some(owner) => builder.owner_raw(owner),
        None => builder,
    };
    let win = builder
        .on_web_resource_request(crate::widget_host::serve)
        .title("Campo-Deck")
        .decorations(false)
        .resizable(true)
        .skip_taskbar(true)
        .visible(false)
        .focused(false)
        .background_color(tauri::window::Color(0, 0, 0, 255))
        .inner_size(frame.w, frame.h)
        .position(frame.x, frame.y)
        .build()
        .map_err(|e| e.to_string())?;
    let name = label.to_string();
    win.on_window_event(move |event| on_window_event(name.clone(), event));
    // Wayland, before the window shows: a layer surface, which can stay behind windows
    // and sit where it was left.
    crate::desktop_layer::make_layer(&win, open.layer == Layer::Above, (frame.x, frame.y, frame.w, frame.h));
    crate::spaces::place_window(&win, open.every, open.layer == Layer::Above)?;
    if show {
        win.show().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Puts every open window of one pin back at its starting size and spot. The windows
/// stay open, each on its own Space; closing and remaking one would race its teardown.
fn reset_windows(id: &str) {
    let Some(app) = crate::APP.get().cloned() else { return };
    let id = id.to_string();
    let _ = app.clone().run_on_main_thread(move || {
        let Some(pin) = pins().into_iter().find(|p| p.id == id) else { return };
        let monitors = monitors();
        let open: Vec<(String, Open)> = OPEN.lock().unwrap().iter().filter(|(_, o)| o.pin == id).map(|(l, o)| (l.clone(), o.clone())).collect();
        for (label, o) in open {
            let Some(win) = app.get_webview_window(&label) else { continue };
            let f = start_frame(&pin, pin.frame_key(&o.space), &monitors, 0);
            let _ = crate::desktop_layer::set_size(&win, f.w, f.h);
            crate::desktop_layer::move_to(&win, f.x, f.y);
        }
    });
}

/// Brings the windows in line with the pins, the Space in front and the displays.
pub fn sync() {
    let Some(app) = crate::APP.get().cloned() else { return };
    // Window work happens on the main thread, one sync at a time.
    let _ = app.clone().run_on_main_thread(move || sync_now(&app));
}
fn sync_now(app: &tauri::AppHandle) {
    let spaces = crate::spaces::read();
    if let Some(s) = &spaces {
        forget_deleted(s);
    }
    let active = spaces.as_ref().and_then(|s| s.active.clone());
    let pins = pins();
    let monitors = monitors();
    // Decide under the lock, act after it: closing a window reports Destroyed, which
    // takes the same lock.
    let (stale, want) = {
        let open = OPEN.lock().unwrap();
        let want = wanted(&pins, active.as_deref(), &open);
        let stale: Vec<String> = open.iter().filter(|(l, o)| want.get(*l) != Some(o)).map(|(l, _)| l.clone()).collect();
        (stale, want)
    };
    // Close what no longer belongs, or was made differently (layer, Every Space, page).
    for label in &stale {
        OPEN.lock().unwrap().remove(label);
        if let Some(win) = app.get_webview_window(label) {
            if want.contains_key(label) {
                REMAKE.lock().unwrap().insert(label.clone());
            }
            let _ = win.destroy();
        }
    }
    let hidden = HIDDEN.load(Ordering::Relaxed);
    for (step, (label, o)) in want.into_iter().enumerate() {
        let Some(pin) = pins.iter().find(|p| p.id == o.pin) else { continue };
        let frame = start_frame(pin, pin.frame_key(&o.space), &monitors, step);
        let connected = frame.display.is_empty() || monitors.iter().any(|m| m.id == frame.display);
        let show = connected && !hidden && !(o.layer == Layer::Above && crate::desktop_layer::full_screen());
        match app.get_webview_window(&label) {
            // Closing; its Destroyed makes the new one.
            Some(_) if REMAKE.lock().unwrap().contains(&label) => {}
            Some(win) => {
                let _ = if show { win.show() } else { win.hide() };
                if show && crate::desktop_layer::refit(&win) {
                    save_frame(&label);
                }
            }
            // A window for a Space is only made while that Space is in front.
            None if o.every || active.as_deref() == Some(o.space.as_str()) => {
                OPEN.lock().unwrap().insert(label.clone(), o.clone());
                if let Err(e) = open_window(app, &label, &o, &frame, show) {
                    OPEN.lock().unwrap().remove(&label);
                    crate::log(&format!("desktop pins: could not open a window: {e}"));
                }
            }
            None => {}
        }
    }
}

fn forget_deleted(spaces: &crate::spaces::Spaces) {
    let mut seen = SEEN.lock().unwrap();
    for s in &spaces.spaces {
        seen.insert(s.key.clone(), s.display.clone());
    }
    let displays: HashSet<&str> = spaces.spaces.iter().map(|s| s.display.as_str()).collect();
    let now: HashSet<&str> = spaces.spaces.iter().map(|s| s.key.as_str()).collect();
    let gone: Vec<String> = seen.iter().filter(|(k, d)| displays.contains(d.as_str()) && !now.contains(k.as_str())).map(|(k, _)| k.clone()).collect();
    if gone.is_empty() {
        return;
    }
    for k in &gone {
        seen.remove(k);
    }
    let alive: Vec<String> = seen.keys().cloned().collect();
    let _ = update(|store| Ok(store.forget_spaces(&alive)));
}

/// Starts the windows at launch and keeps them in line with Spaces and displays.
pub fn start() {
    crate::desktop_layer::init();
    crate::spaces::watch(sync);
    crate::desktop_layer::refresh_full_screen();
    sync();
    // Windows: Above windows pins step aside while a full-screen app or presentation is in
    // front, and come back when it's gone.
    #[cfg(windows)]
    std::thread::spawn(|| loop {
        std::thread::sleep(Duration::from_secs(1));
        if crate::desktop_layer::refresh_full_screen() {
            sync();
        }
    });
    std::thread::spawn(|| {
        let mut last = String::new();
        loop {
            std::thread::sleep(Duration::from_secs(3));
            let now = layout(&monitors());
            if now != last {
                last = now;
                sync();
            }
        }
    });
}
/// Menu bar: show or hide every desktop window for this run.
pub fn set_hidden(hidden: bool) {
    HIDDEN.store(hidden, Ordering::Relaxed);
    sync();
}
pub fn hidden() -> bool {
    HIDDEN.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "22222222-BBBB-4000-8000-000000000005";
    const B: &str = "desktop1:Main";
    fn edit(spaces: OnSpaces) -> PinEdit {
        PinEdit { id: None, page: "page-1".into(), slot: Some("slot-1".into()), spaces, layer: Layer::Behind, size: [480., 270.] }
    }
    fn frame(x: f64) -> Frame {
        Frame { x, y: 40., w: 480., h: 270., display: "Main".into() }
    }
    fn ids() -> impl FnMut() -> String {
        let mut n = 0u64;
        move || { n += 1; format!("{n:016x}") }
    }

    #[test]
    fn a_bad_file_loads_empty_and_is_kept_aside() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("desktop-pins.json");
        std::fs::write(&file, b"{not json").unwrap();
        assert_eq!(load_from(&file), Store::default());
        assert!(dir.path().join("desktop-pins.json.bad").exists());
        assert_eq!(load_from(&dir.path().join("missing.json")), Store::default());
    }

    #[test]
    fn a_file_over_the_limits_loads_empty() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("desktop-pins.json");
        let mut s = Store::default();
        let mut next = ids();
        for _ in 0..MAX_PINS { s.apply(edit(OnSpaces::Every), &mut next).unwrap(); }
        s.pins.push(Pin { id: "ffffffffffffffff".into(), ..s.pins[0].clone() });
        std::fs::write(&file, serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(load_from(&file), Store::default());
    }

    #[test]
    fn refuses_what_breaks_the_limits() {
        let mut s = Store::default();
        let mut next = ids();
        assert!(s.apply(PinEdit { size: [10., 10.], ..edit(OnSpaces::Every) }, &mut next).is_err());
        assert!(s.apply(PinEdit { page: "../x".into(), ..edit(OnSpaces::Every) }, &mut next).is_err());
        assert!(s.apply(edit(OnSpaces::Only(vec![])), &mut next).is_err());
        assert!(s.apply(edit(OnSpaces::Only(vec![A.into(), A.into()])), &mut next).is_err());
        assert!(s.apply(edit(OnSpaces::Only((0..=MAX_SPACES).map(|i| format!("s{i}")).collect())), &mut next).is_err());
        assert!(s.apply(PinEdit { id: Some("0000000000000099".into()), ..edit(OnSpaces::Every) }, &mut next).is_err());
        for _ in 0..MAX_PINS { s.apply(edit(OnSpaces::Every), &mut next).unwrap(); }
        assert!(s.apply(edit(OnSpaces::Every), &mut next).is_err());
        assert_eq!(s.pins.len(), MAX_PINS);
    }

    #[test]
    fn moving_on_one_space_leaves_the_others() {
        let mut s = Store::default();
        let id = s.apply(edit(OnSpaces::Only(vec![A.into(), B.into()])), ids()).unwrap();
        assert!(s.set_frame(&id, A, frame(10.)));
        assert!(s.set_frame(&id, B, frame(900.)));
        assert!(s.set_frame(&id, A, frame(50.)));
        assert_eq!(s.pins[0].frames[A].x, 50.);
        assert_eq!(s.pins[0].frames[B].x, 900.);
        // A Space the pin isn't on, or an impossible frame, changes nothing.
        assert!(!s.set_frame(&id, "elsewhere", frame(1.)));
        assert!(!s.set_frame(&id, A, Frame { w: f64::NAN, ..frame(1.) }));
    }

    #[test]
    fn reset_forgets_every_frame_of_one_pin() {
        let mut s = Store::default();
        let mut next = ids();
        let a = s.apply(edit(OnSpaces::Only(vec![A.into(), B.into()])), &mut next).unwrap();
        let b = s.apply(edit(OnSpaces::Every), &mut next).unwrap();
        s.set_frame(&a, A, frame(10.));
        s.set_frame(&a, B, frame(20.));
        s.set_frame(&b, A, frame(30.));
        assert!(s.reset_frames(&a));
        assert!(s.pins[0].frames.is_empty());
        assert_eq!(s.pins[1].frames.len(), 1);
        assert!(!s.reset_frames(&a));
    }

    #[test]
    fn every_space_keeps_one_frame() {
        let mut s = Store::default();
        let id = s.apply(edit(OnSpaces::Every), ids()).unwrap();
        assert!(s.set_frame(&id, A, frame(10.)));
        assert!(!s.set_frame(&id, B, frame(10.)));
        assert_eq!(s.pins[0].frames.keys().collect::<Vec<_>>(), vec![EVERY]);
    }

    #[test]
    fn editing_keeps_frames_of_spaces_still_chosen() {
        let mut s = Store::default();
        let id = s.apply(edit(OnSpaces::Only(vec![A.into(), B.into()])), ids()).unwrap();
        s.set_frame(&id, A, frame(10.));
        s.set_frame(&id, B, frame(20.));
        s.apply(PinEdit { id: Some(id.clone()), ..edit(OnSpaces::Only(vec![B.into()])) }, ids()).unwrap();
        assert_eq!(s.pins[0].frames.keys().collect::<Vec<_>>(), vec![B]);
        s.apply(PinEdit { id: Some(id), ..edit(OnSpaces::Every) }, ids()).unwrap();
        assert!(s.pins[0].frames.is_empty());
    }

    #[test]
    fn unpinning_from_one_space_then_the_last() {
        let mut s = Store::default();
        let id = s.apply(edit(OnSpaces::Only(vec![A.into(), B.into()])), ids()).unwrap();
        s.set_frame(&id, A, frame(10.));
        s.remove(&id, Some(A));
        assert_eq!(s.pins[0].spaces, OnSpaces::Only(vec![B.into()]));
        assert!(s.pins[0].frames.is_empty());
        s.remove(&id, Some(B));
        assert!(s.pins.is_empty());
    }

    #[test]
    fn a_removed_space_keeps_the_pin() {
        let mut s = Store::default();
        let id = s.apply(edit(OnSpaces::Only(vec![A.into(), B.into()])), ids()).unwrap();
        s.set_frame(&id, A, frame(10.));
        assert!(s.forget_spaces(&[B.into()]));
        assert_eq!(s.pins[0].spaces, OnSpaces::Only(vec![B.into()]));
        assert!(s.pins[0].frames.is_empty());
        assert!(!s.forget_spaces(&[B.into()]));
        assert!(s.forget_spaces(&[]));
        assert_eq!(s.pins.len(), 1);
        assert_eq!(s.pins[0].spaces, OnSpaces::Only(vec![]));
        assert!(s.validate().is_ok());
    }

    #[test]
    fn window_labels_name_their_pin() {
        assert_eq!(pin_of("desktop-00000000000000ab-3"), Some("00000000000000ab"));
        assert_eq!(pin_of("desktop-nothex-3"), None);
        assert_eq!(pin_of("settings"), None);
    }
    fn pin(id: &str, spaces: OnSpaces) -> Pin {
        Pin { id: id.into(), page: "p".into(), slot: None, spaces, layer: Layer::Behind, size: [480., 270.], frames: BTreeMap::new(), orphaned: false }
    }

    #[test]
    fn opens_windows_only_for_the_space_in_front() {
        let pins = vec![pin("00000000000000a1", OnSpaces::Only(vec![A.into(), B.into()])), pin("00000000000000a2", OnSpaces::Every)];
        let none = HashMap::new();
        let on_a = wanted(&pins, Some(A), &none);
        assert!(on_a.contains_key(&label("00000000000000a1", A)));
        assert!(!on_a.contains_key(&label("00000000000000a1", B)));
        assert!(on_a.contains_key(&label("00000000000000a2", EVERY)));
        // A full-screen app in front: only Every Space pins.
        assert_eq!(wanted(&pins, None, &none).len(), 1);
        // Switching to B keeps A's window (it lives on A) and adds B's.
        let on_b = wanted(&pins, Some(B), &on_a);
        assert!(on_b.contains_key(&label("00000000000000a1", A)) && on_b.contains_key(&label("00000000000000a1", B)));
    }

    #[test]
    fn unpinning_a_space_drops_its_window() {
        let before = vec![pin("00000000000000a1", OnSpaces::Only(vec![A.into(), B.into()]))];
        let open = wanted(&before, Some(A), &HashMap::new());
        let after = vec![pin("00000000000000a1", OnSpaces::Only(vec![B.into()]))];
        assert!(wanted(&after, Some(A), &open).is_empty());
    }

    #[test]
    fn a_layer_change_remakes_the_window() {
        let mut p = pin("00000000000000a1", OnSpaces::Every);
        let open = wanted(&[p.clone()], None, &HashMap::new());
        p.layer = Layer::Above;
        assert_ne!(wanted(&[p], None, &open), open);
    }

    #[test]
    fn new_windows_start_from_a_saved_frame_or_the_main_display() {
        let monitors = vec![Monitor { id: "M".into(), x: 0., y: 0., w: 2560., h: 1440., main: true }];
        let mut p = pin("00000000000000a1", OnSpaces::Only(vec![A.into(), B.into()]));
        let f = start_frame(&p, A, &monitors, 0);
        assert_eq!((f.x, f.y, f.w, f.display.as_str()), (60., 1440. - 270. - 140., 480., "M"));
        p.frames.insert(B.into(), frame(700.));
        assert_eq!(start_frame(&p, A, &monitors, 0).x, 700.);
        assert_eq!(display_at(&monitors, 10., 10.), "M");
        assert_eq!(display_at(&monitors, -10., 10.), "");
    }

    #[test]
    fn a_new_scale_or_resolution_counts_as_a_display_change() {
        let at = |w: f64, h: f64| vec![Monitor { id: "M".into(), x: 0., y: 0., w, h, main: true }];
        assert_eq!(layout(&at(1920., 1080.)), layout(&at(1920., 1080.)));
        // 1920 x 1080 at 150 % is 1280 x 720 to windows.
        assert_ne!(layout(&at(1920., 1080.)), layout(&at(1280., 720.)));
    }

    #[test]
    fn a_moved_pin_keeps_its_size_and_finds_its_display() {
        let monitors = vec![
            Monitor { id: "M".into(), x: 0., y: 0., w: 2560., h: 1440., main: true },
            Monitor { id: "R".into(), x: 2560., y: 0., w: 1920., h: 1080., main: false },
        ];
        let base = Frame { x: 10., y: 10., w: 400., h: 225., display: "M".into() };
        let f = moved_frame(&base, 2700.4, 99.6, &monitors);
        assert_eq!((f.x, f.y, f.w, f.h, f.display.as_str()), (2700., 100., 400., 225., "R"));
        assert_eq!(moved_frame(&base, 100., 100., &monitors).display, "M");
    }

    #[test]
    fn a_saved_spot_stays_where_windows_cant_be_placed() {
        let monitors = vec![Monitor { id: "M".into(), x: 0., y: 0., w: 2560., h: 1440., main: true }];
        let saved = Frame { x: 300., y: 400., w: 480., h: 270., display: "M".into() };
        // Wayland reports 0,0 for every window: only the new size is kept.
        let f = placed(Some(&saved), (0., 0., 640.4, 360.), false, &monitors);
        assert_eq!((f.x, f.y, f.w, f.h, f.display.as_str()), (300., 400., 640., 360., "M"));
        // Elsewhere the window's own spot and display are saved.
        let f = placed(Some(&saved), (100.4, 99.6, 480., 270.), true, &monitors);
        assert_eq!((f.x, f.y, f.display.as_str()), (100., 100., "M"));
        assert_eq!(placed(None, (10., 10., 480., 270.), false, &monitors).x, 10.);
    }

    #[test]
    fn only_sane_shapes_lock_a_window() {
        assert!(aspect_ok(1920., 540.));
        assert!(aspect_ok(480., 540.));
        assert!(!aspect_ok(0., 540.));
        assert!(!aspect_ok(f64::NAN, 540.));
        assert!(!aspect_ok(5000., 10.));
        assert!(!aspect_ok(1e6, 1e6));
    }

    #[test]
    fn labels_are_stable_and_name_their_pin() {
        let l = label("00000000000000ab", A);
        assert_eq!(l, label("00000000000000ab", A));
        assert_ne!(l, label("00000000000000ab", B));
        assert_eq!(pin_of(&l), Some("00000000000000ab"));
        assert!(url(&Pin { slot: Some("s1".into()), ..pin("00000000000000ab", OnSpaces::Every) }).ends_with("page=p&slot=s1"));
    }
}
