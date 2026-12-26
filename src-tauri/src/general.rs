//! Shared display preferences for the dashboard, Settings and previews.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    io::Write,
    path::Path,
    sync::{LazyLock, Mutex},
    time::Duration,
};
use tauri::{Manager, WebviewWindow};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct General {
    /// The theme's ID (`ui/themes.js`). `primary` and `accent` hold its colors, or the
    /// user's own on top of it.
    pub theme: String,
    /// When `night_theme` shows instead: `off`, `system` (the system's dark appearance) or
    /// `schedule` (from `night_from` to `night_to`, HH:MM in local time).
    pub night_mode: String,
    pub night_theme: String,
    pub night_from: String,
    pub night_to: String,
    /// Dims the Edge from `dim_from` and brightens it from `dim_to` (HH:MM in local time),
    /// between two brightnesses in percent. See `edge_power::follow_clock`.
    pub dim_evenings: bool,
    pub dim_from: String,
    pub dim_to: String,
    pub dim_level: u8,
    pub day_level: u8,
    /// The Edge's white in kelvin (`edge_color.rs`): by day or always, and in the evening.
    pub day_kelvin: u16,
    pub dim_kelvin: u16,
    pub primary: String,
    pub accent: String,
    pub vertical: bool,
    pub show_seconds: bool,
    pub focus_minutes: u16,
    pub direct_touch: bool,
    pub display: String,
    pub auto_updates: bool,
    /// Pages that aren't showing stop drawing (`ui/page-activity.js`). A page can differ.
    pub pause_hidden: bool,
    /// Keep the macOS Dock off the Edge (see `dock_lock.rs`).
    pub dock_lock: bool,
    /// USB vendor and product IDs of the touchscreen to take over; 0 means the
    /// Edge's own (see `touch::target_device`).
    pub touch_vendor: u16,
    pub touch_product: u16,
}
impl Default for General {
    fn default() -> Self {
        Self {
            theme: "dashledge".into(),
            night_mode: "off".into(),
            night_theme: "blackout".into(),
            night_from: "20:00".into(),
            night_to: "07:00".into(),
            dim_evenings: false,
            dim_from: "20:00".into(),
            dim_to: "07:00".into(),
            dim_level: 30,
            day_level: 95,
            day_kelvin: 6500,
            dim_kelvin: 6500,
            primary: "#edf0e6".into(),
            accent: "#f88d4f".into(),
            vertical: false,
            show_seconds: false,
            focus_minutes: 25,
            direct_touch: true,
            display: String::new(),
            auto_updates: true,
            pause_hidden: true,
            dock_lock: false,
            touch_vendor: 0,
            touch_product: 0,
        }
    }
}
fn color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}
/// An ID's shape. Which themes exist is the UI's business: it shows its default for one it
/// doesn't know, so preferences from a newer version still load.
fn theme_id(s: &str) -> bool {
    (1..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}
fn clock_time(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && [0, 1, 3, 4].iter().all(|&i| b[i].is_ascii_digit())
        && &s[..2] < "24"
        && &s[3..] < "60"
}
impl General {
    fn validate(&self) -> Result<(), String> {
        if !theme_id(&self.theme)
            || !theme_id(&self.night_theme)
            || !["off", "system", "schedule"].contains(&self.night_mode.as_str())
            || !clock_time(&self.night_from)
            || !clock_time(&self.night_to)
            || !clock_time(&self.dim_from)
            || !clock_time(&self.dim_to)
            || self.dim_level > 100
            || self.day_level > 100
            || ![self.day_kelvin, self.dim_kelvin].iter().all(|k| (2700..=6500).contains(k))
            || !color(&self.primary)
            || !color(&self.accent)
            || !(1..=240).contains(&self.focus_minutes)
            || self.display.len() > 64
        {
            return Err("Invalid General setting".into());
        }
        Ok(())
    }

}
static PREFS: LazyLock<Mutex<General>> = LazyLock::new(Default::default);
pub fn init(app: &tauri::AppHandle) -> Result<(), String> {
    let file = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("general.json");
    *PREFS.lock().unwrap() = load(&file)?;
    Ok(())
}
/// The saved preferences. A file that doesn't parse, or holds a value out of range, falls
/// back to the defaults: `init` runs in Tauri's setup, where an error stops the launch. The
/// unreadable file is kept beside it as `general.json.unreadable`.
fn load(file: &Path) -> Result<General, String> {
    match fs::read(file) {
        Ok(data) => match serde_json::from_slice::<General>(&data) {
            Ok(settings) if settings.validate().is_ok() => Ok(settings),
            _ => {
                crate::log("general: general.json is unreadable; using the default preferences");
                let _ = fs::copy(file, file.with_extension("json.unreadable"));
                Ok(General::default())
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let settings = General::default();
            persist(file, &settings)?;
            Ok(settings)
        }
        Err(e) => Err(e.to_string()),
    }
}
fn persist(file: &Path, p: &General) -> Result<(), String> {
    persist_json(file, p)
}
/// Writes JSON atomically: a temporary file beside it, then a rename.
pub(crate) fn persist_json<T: Serialize>(file: &Path, value: &T) -> Result<(), String> {
    let dir = file.parent().ok_or("Settings directory unavailable")?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut out = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
    serde_json::to_writer(&mut out, value).map_err(|e| e.to_string())?;
    out.flush().map_err(|e| e.to_string())?;
    out.persist(file).map_err(|e| e.to_string())?;
    Ok(())
}
#[tauri::command]
pub fn general_settings() -> General {
    PREFS.lock().unwrap().clone()
}
#[tauri::command]
pub fn save_general(
    window: WebviewWindow,
    app: tauri::AppHandle,
    settings: General,
) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to change preferences".into());
    }
    settings.validate()?;
    let mut p = PREFS.lock().unwrap();
    let file = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("general.json");
    persist(&file, &settings)?;
    let rotate = p.vertical != settings.vertical;
    let ask = settings.dock_lock && !p.dock_lock;
    let rebind = (p.touch_vendor, p.touch_product) != (settings.touch_vendor, settings.touch_product);
    *p = settings;
    let vertical = p.vertical;
    drop(p);
    crate::sync_touch(&app);
    if rebind {
        // Let go of the old touchscreen and look for the new one.
        crate::touch::retry();
    }
    crate::sync_dock_lock(ask);
    if rotate {
        if let Some(win) = app.get_webview_window("preview") {
            size_preview(&win, vertical)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
extern "C" {
    fn ew_preview_size(window: *mut std::ffi::c_void, vertical: bool);
}
/// Turns the floating preview 9:32 for a vertical Edge, or back to 32:9.
#[cfg(target_os = "macos")]
fn size_preview(win: &WebviewWindow, vertical: bool) -> Result<(), String> {
    let native = win.clone();
    win.run_on_main_thread(move || {
        if let Some(ptr) = crate::ns_window(&native) {
            unsafe { ew_preview_size(ptr, vertical) }
        }
    })
    .map_err(|e| e.to_string())
}
/// Off the Mac there's no NSWindow: Tauri sizes the window, by the Mac's rules
/// (`preview_frame`). The minimum size keeps it from being dragged to nothing; nothing
/// locks the aspect ratio, which Windows and Linux windows have no setting for. Wayland
/// ignores the move, so there the window keeps its place and only changes shape.
#[cfg(not(target_os = "macos"))]
fn size_preview(win: &WebviewWindow, vertical: bool) -> Result<(), String> {
    let err = |e: tauri::Error| e.to_string();
    let monitor = match win.current_monitor().map_err(err)? {
        Some(monitor) => Some(monitor),
        None => win.primary_monitor().map_err(err)?,
    };
    let area = monitor.map(|m| {
        let a = m.work_area();
        [a.position.x as f64, a.position.y as f64, a.size.width as f64, a.size.height as f64]
    });
    let at = win.outer_position().map_err(err)?;
    let outer = win.outer_size().map_err(err)?;
    let inner = win.inner_size().map_err(err)?;
    let [x, y, w, h] = preview_frame(
        vertical,
        [at.x as f64, at.y as f64, outer.width as f64, outer.height as f64],
        [inner.width as f64, inner.height as f64],
        area,
    );
    let (min_w, min_h) = if vertical { (90., 320.) } else { (320., 90.) };
    win.set_min_size(None::<tauri::Size>).map_err(err)?;
    win.set_size(tauri::PhysicalSize::new(w.round() as u32, h.round() as u32)).map_err(err)?;
    win.set_position(tauri::PhysicalPosition::new(x.round() as i32, y.round() as i32)).map_err(err)?;
    win.set_min_size(Some(tauri::LogicalSize::new(min_w, min_h))).map_err(err)
}
/// Where the preview goes when it turns 9:32 (`vertical`) or 32:9, as `ew_preview_size`
/// in native.m works it out on the Mac: its long side stays, the shape fits the work area
/// with the window's frame, and it stays centred where it was, inside the work area.
/// `frame` is the window's outer `[x, y, w, h]`, `content` its inner `[w, h]` and `area`
/// the display's work area `[x, y, w, h]`, all in the same pixels, y down. Gives the new
/// outer position and inner size, `[x, y, w, h]`. Without a work area nothing is clamped.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn preview_frame(vertical: bool, frame: [f64; 4], content: [f64; 2], area: Option<[f64; 4]>) -> [f64; 4] {
    let ratio = if vertical { 9.0 / 32.0 } else { 32.0 / 9.0 };
    let chrome = [frame[2] - content[0], frame[3] - content[1]];
    let span = content[0].max(content[1]);
    let mut w = if vertical { span * ratio } else { span };
    if let Some([_, _, area_w, area_h]) = area {
        w = w.min((area_h - chrome[1]) * ratio).min(area_w - chrome[0]);
    }
    let w = w.max(1.0);
    let h = w / ratio;
    let (outer_w, outer_h) = (w + chrome[0], h + chrome[1]);
    let mut x = frame[0] + frame[2] / 2.0 - outer_w / 2.0;
    let mut y = frame[1] + frame[3] / 2.0 - outer_h / 2.0;
    if let Some([ax, ay, aw, ah]) = area {
        x = x.min(ax + aw - outer_w).max(ax);
        y = y.min(ay + ah - outer_h).max(ay);
    }
    [x, y, w, h]
}
#[cfg(test)]
mod load_tests {
    use super::{load, General};

    #[test]
    fn an_unreadable_file_falls_back_to_the_defaults_and_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("general.json");
        assert_eq!(load(&file).unwrap(), General::default());
        for bad in ["", "{\"primary\":", "{\"primary\":\"red\"}", "{\"focusMinutes\":0}", "{\"focusMinutes\":\"x\"}"] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(load(&file).unwrap(), General::default(), "{bad}");
            assert_eq!(std::fs::read_to_string(dir.path().join("general.json.unreadable")).unwrap(), bad);
        }
        std::fs::write(&file, "{\"focusMinutes\":50}").unwrap();
        assert_eq!(load(&file).unwrap().focus_minutes, 50);
        assert_eq!(load(&file).unwrap().theme, "dashledge", "preferences from before themes");
        assert!(load(&file).unwrap().pause_hidden, "preferences from before pausing");
        std::fs::write(&file, "{\"theme\":\"midnight\"}").unwrap();
        assert_eq!(load(&file).unwrap().theme, "midnight");
        std::fs::write(&file, "{\"nightMode\":\"schedule\",\"nightFrom\":\"21:30\"}").unwrap();
        let night = load(&file).unwrap();
        assert_eq!((night.night_mode.as_str(), night.night_from.as_str(), night.night_to.as_str()), ("schedule", "21:30", "07:00"));
        assert!(!night.dim_evenings, "dimming is the user's choice");
        for bad in ["{\"dimFrom\":\"24:00\"}", "{\"dimLevel\":101}", "{\"dimKelvin\":1000}", "{\"nightFrom\":\"24:00\"}", "{\"nightTo\":\"7:00\"}", "{\"nightTo\":\"é7:0\"}", "{\"nightMode\":\"moon\"}"] {
            std::fs::write(&file, bad).unwrap();
            assert_eq!(load(&file).unwrap(), General::default(), "{bad}");
        }
        std::fs::write(&file, "{\"theme\":\"url(x)\"}").unwrap();
        assert_eq!(load(&file).unwrap(), General::default());
    }
}
#[cfg(test)]
mod preview_frame_tests {
    use super::preview_frame;

    const AREA: Option<[f64; 4]> = Some([0.0, 0.0, 1920.0, 1040.0]);

    #[test]
    fn turning_vertical_keeps_the_long_side_and_the_centre() {
        // 960x270 in the middle of the screen becomes 270x960 around the same centre.
        let [x, y, w, h] = preview_frame(true, [480.0, 385.0, 960.0, 270.0], [960.0, 270.0], AREA);
        assert_eq!([w, h], [270.0, 960.0]);
        assert_eq!([x + w / 2.0, y + h / 2.0], [960.0, 520.0]);
        // And back again.
        let [_, _, w, h] = preview_frame(false, [x, y, w, h], [w, h], AREA);
        assert_eq!([w, h], [960.0, 270.0]);
    }

    #[test]
    fn a_tall_preview_fits_the_work_area_with_its_frame() {
        // 1600 wide would be 5689 tall: it shrinks to the work area's height, less the frame.
        let [x, y, w, h] = preview_frame(true, [100.0, 100.0, 1602.0, 482.0], [1600.0, 450.0], AREA);
        assert!((h - (1040.0 - 32.0)).abs() < 1e-9, "{h}");
        assert!((w / h - 9.0 / 32.0).abs() < 1e-9);
        assert!(y >= 0.0 && y + h + 32.0 <= 1040.0 + 1e-9);
        assert!(x >= 0.0);
    }

    #[test]
    fn a_wide_preview_fits_the_work_area_and_stays_on_it() {
        // Near the right edge and wider than the screen: it narrows and moves back on.
        let [x, y, w, h] = preview_frame(false, [1800.0, 900.0, 3000.0, 400.0], [3000.0, 400.0], AREA);
        assert_eq!(w, 1920.0);
        assert!((h - 540.0).abs() < 1e-9);
        assert_eq!(x, 0.0);
        assert!(y + h <= 1040.0);
        // A work area that doesn't start at 0,0, as on a second display.
        let [x, y, ..] = preview_frame(false, [-50.0, -50.0, 640.0, 180.0], [640.0, 180.0], Some([1920.0, 0.0, 2560.0, 1400.0]));
        assert_eq!([x, y], [1920.0, 0.0]);
    }

    #[test]
    fn without_a_work_area_only_the_shape_changes() {
        let [x, y, w, h] = preview_frame(true, [0.0, 0.0, 960.0, 270.0], [960.0, 270.0], None);
        assert_eq!([w, h], [270.0, 960.0]);
        assert_eq!([x, y], [345.0, -345.0]);
    }
}
#[tauri::command]
pub async fn open_preview(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window("preview") {
        win.unminimize().map_err(|e| e.to_string())?;
        win.show().map_err(|e| e.to_string())?;
        return win.set_focus().map_err(|e| e.to_string());
    }
    let win = tauri::WebviewWindowBuilder::new(
        &app,
        "preview",
        tauri::WebviewUrl::App("preview.html".into()),
    )
    .on_web_resource_request(crate::widget_host::serve)
    .title("Campo-Deck Preview")
    .decorations(false)
    .always_on_top(true)
    .inner_size(960., 270.)
    .center()
    .visible(false)
    .build()
    .map_err(|e| e.to_string())?;
    size_preview(&win, general_settings().vertical)?;
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn preview_control(window: WebviewWindow, action: String) -> Result<(), String> {
    if window.label() != "preview" {
        return Err("Open the floating preview".into());
    }
    match action.as_str() {
        "move" => window.start_dragging(),
        "close" => window.close(),
        _ => return Err("Unknown preview action".into()),
    }
    .map_err(|e| e.to_string())
}
/// The version update checks compare against. A debug build can pretend to be older with
/// `DASHLEDGE_PRETEND_VERSION=0.1.0 npm run dev`, to try the update dialog; a release can't.
pub(crate) fn current_version() -> semver::Version {
    #[cfg(debug_assertions)]
    if let Some(version) = std::env::var("DASHLEDGE_PRETEND_VERSION")
        .ok()
        .and_then(|v| semver::Version::parse(&v).ok())
    {
        return version;
    }
    semver::Version::parse(env!("CARGO_PKG_VERSION")).unwrap()
}
/// The release assets that carry Dashledge for `os` and `arch`, best first. `os` is a
/// `std::env::consts::OS` name, or for Linux how this copy was installed
/// (`self_update::Install::system`): `linux` for the AppImage, `linux-deb` or `linux-rpm`.
/// The Mac's is the ZIP its updater helper installs; the others are what `self_update`
/// installs. Windows on Arm runs x64 apps by emulation, so it falls back to the x64
/// installer; an x64 package can't run on Arm Linux, so Linux has no fallback. A system with
/// none of its assets in the release is never offered an update.
pub(crate) fn release_asset(os: &str, arch: &str, tag: &str) -> Vec<String> {
    let arch = match arch {
        "aarch64" => "arm64",
        "x86_64" => "x64",
        _ => return Vec::new(),
    };
    match os {
        "macos" if arch == "arm64" => vec![format!("Dashledge-{tag}-macOS-arm64.zip")],
        "windows" if arch == "arm64" => vec![
            format!("Dashledge-{tag}-windows-arm64-setup.exe"),
            format!("Dashledge-{tag}-windows-x64-setup.exe"),
        ],
        "windows" => vec![format!("Dashledge-{tag}-windows-{arch}-setup.exe")],
        "linux" => vec![format!("Dashledge-{tag}-linux-{arch}.AppImage")],
        "linux-deb" => vec![format!("Dashledge-{tag}-linux-{arch}.deb")],
        "linux-rpm" => vec![format!("Dashledge-{tag}-linux-{arch}.rpm")],
        _ => Vec::new(),
    }
}

/// What the release check makes of GitHub's latest release for this system.
pub(crate) fn release_answer(release: &Value, current: &semver::Version, os: &str, arch: &str) -> Result<Value, String> {
    let tag = release["tag_name"]
        .as_str()
        .ok_or("Missing release version.")?;
    let latest = semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag))
        .map_err(|_| "Unrecognized release version.")?;
    // A fork's own build is never replaced by a release, which would undo its changes.
    if !current.pre.is_empty() {
        let mut base = current.clone();
        base.pre = semver::Prerelease::EMPTY;
        return Ok(if latest <= base {
            serde_json::json!({"message":format!("You’re up to date. {current} is your own build of Campo-Deck {base}, the latest version."),"current":true})
        } else {
            serde_json::json!({"message":format!("Dashledge {latest} is out. It isn’t installed here because {current} is your own build.")})
        });
    }
    if latest <= *current {
        return Ok(serde_json::json!({"message":format!("You’re up to date. Campo-Deck {current} is the latest version."),"current":true}));
    }
    // The asset's size lets the updater show how much of the download is done.
    let assets = release["assets"].as_array().map(Vec::as_slice).unwrap_or_default();
    let asset = release_asset(os, arch, tag)
        .into_iter()
        .find_map(|name| assets.iter().find(|a| a["name"] == name.as_str()).cloned());
    if asset.is_none() && os != "macos" {
        return Ok(serde_json::json!({"message":format!("Dashledge {latest} isn’t available for this system yet.")}));
    }
    let size = asset.as_ref().and_then(|a| a["size"].as_u64()).unwrap_or(0);
    let name = asset.as_ref().and_then(|a| a["name"].as_str()).unwrap_or_default();
    Ok(serde_json::json!({"message":format!("Version {latest} is available."),"available":true,"tag":tag,"size":size,"asset":name}))
}

pub async fn check_release() -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .user_agent("Dashledge")
        .build()
        .map_err(|e| e.to_string())?;
    let res = client
        .get("https://api.github.com/repos/dgruhin-hrizn/dashledge/releases/latest")
        .send()
        .await
        .map_err(|_| "Could not reach GitHub Releases.")?;
    if res.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(
            serde_json::json!({"message":"No public release is available for this repository."}),
        );
    }
    let release: Value = res
        .error_for_status()
        .map_err(|_| "GitHub could not complete the update check.")?
        .json()
        .await
        .map_err(|_| "Could not read the release details.")?;
    let system = crate::self_update::Install::detect().system();
    release_answer(&release, &current_version(), system, machine_arch())
}

/// This computer's own architecture, which picks the release asset. An x64 Dashledge on
/// Windows on Arm runs emulated, where `consts::ARCH` says x86_64; the native machine says
/// aarch64, so its next update is the Arm installer, which replaces it in place.
fn machine_arch() -> &'static str {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
        let (mut process, mut native) = (0u16, 0u16);
        // SAFETY: GetCurrentProcess is a pseudo-handle, and both out-pointers are valid.
        if unsafe { IsWow64Process2(GetCurrentProcess(), &mut process, &mut native) } != 0 {
            if let Some(arch) = native_arch(native) {
                return arch;
            }
        }
    }
    std::env::consts::ARCH
}

/// Maps IsWow64Process2's native machine to the names `release_asset` takes.
#[cfg_attr(not(windows), allow(dead_code))]
fn native_arch(machine: u16) -> Option<&'static str> {
    match machine {
        0xAA64 => Some("aarch64"), // IMAGE_FILE_MACHINE_ARM64
        0x8664 => Some("x86_64"),  // IMAGE_FILE_MACHINE_AMD64
        _ => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_general_preferences_survive_upgrades() {
        let saved = serde_json::json!({"vertical": true, "accent": "#123456", "focusMinutes": 40});
        let settings: General = serde_json::from_value(saved).unwrap();
        assert!(settings.validate().is_ok());
        assert!(settings.vertical);
        assert_eq!(settings.focus_minutes, 40);
        assert_eq!(settings.accent, "#123456");
    }

    fn release(tag: &str, assets: &[(&str, u64)]) -> Value {
        let assets: Vec<Value> = assets.iter().map(|(name, size)| serde_json::json!({"name": name, "size": size})).collect();
        serde_json::json!({"tag_name": tag, "assets": assets})
    }

    #[test]
    fn the_native_machine_names_the_architecture() {
        assert_eq!(native_arch(0xAA64), Some("aarch64"), "an emulated x64 copy on Arm moves to the Arm build");
        assert_eq!(native_arch(0x8664), Some("x86_64"));
        assert_eq!(native_arch(0), None, "an unknown machine falls back to the build's own architecture");
    }

    #[test]
    fn each_system_looks_for_its_own_asset() {
        assert_eq!(release_asset("macos", "aarch64", "v1.2.0"), ["Dashledge-v1.2.0-macOS-arm64.zip"]);
        assert_eq!(release_asset("windows", "x86_64", "v1.2.0"), ["Dashledge-v1.2.0-windows-x64-setup.exe"]);
        assert_eq!(
            release_asset("windows", "aarch64", "v1.2.0"),
            ["Dashledge-v1.2.0-windows-arm64-setup.exe", "Dashledge-v1.2.0-windows-x64-setup.exe"],
            "Windows on Arm runs the x64 installer when there is no Arm one"
        );
        assert_eq!(release_asset("linux", "x86_64", "v1.2.0"), ["Dashledge-v1.2.0-linux-x64.AppImage"]);
        assert_eq!(release_asset("linux", "aarch64", "v1.2.0"), ["Dashledge-v1.2.0-linux-arm64.AppImage"], "an x64 AppImage can't run on Arm");
        assert_eq!(release_asset("linux-deb", "x86_64", "v1.2.0"), ["Dashledge-v1.2.0-linux-x64.deb"]);
        assert_eq!(release_asset("linux-rpm", "x86_64", "v1.2.0"), ["Dashledge-v1.2.0-linux-x64.rpm"]);
        assert!(release_asset("macos", "x86_64", "v1.2.0").is_empty(), "no Intel Mac build");
        assert!(release_asset("freebsd", "x86_64", "v1.2.0").is_empty());
        assert!(release_asset("linux", "riscv64", "v1.2.0").is_empty());
    }

    #[test]
    fn windows_on_arm_falls_back_to_the_x64_installer() {
        let current = semver::Version::new(1, 1, 0);
        let x64_only = release("v1.2.0", &[("Dashledge-v1.2.0-macOS-arm64.zip", 42), ("Dashledge-v1.2.0-windows-x64-setup.exe", 7), ("Dashledge-v1.2.0-linux-x64.AppImage", 9)]);
        let arm = release_answer(&x64_only, &current, "windows", "aarch64").unwrap();
        assert_eq!((arm["available"].as_bool(), arm["size"].as_u64()), (Some(true), Some(7)));
        let both = release("v1.2.0", &[("Dashledge-v1.2.0-windows-x64-setup.exe", 7), ("Dashledge-v1.2.0-windows-arm64-setup.exe", 5)]);
        let arm = release_answer(&both, &current, "windows", "aarch64").unwrap();
        assert_eq!((arm["available"].as_bool(), arm["size"].as_u64()), (Some(true), Some(5)), "its own build first");
        let linux = release_answer(&x64_only, &current, "linux", "aarch64").unwrap();
        assert_eq!(linux["available"], Value::Null);
        assert_eq!(linux["message"], "Dashledge 1.2.0 isn’t available for this system yet.");
        let mac_only = release("v1.2.0", &[("Dashledge-v1.2.0-macOS-arm64.zip", 42)]);
        let arm = release_answer(&mac_only, &current, "windows", "aarch64").unwrap();
        assert_eq!(arm["available"], Value::Null);
    }

    #[test]
    fn an_update_is_offered_only_where_the_release_has_a_build() {
        let current = semver::Version::new(1, 1, 0);
        let mac_only = release("v1.2.0", &[("Dashledge-v1.2.0-macOS-arm64.zip", 42)]);
        let mac = release_answer(&mac_only, &current, "macos", "aarch64").unwrap();
        assert_eq!((mac["available"].as_bool(), mac["size"].as_u64()), (Some(true), Some(42)));
        for (os, arch) in [("windows", "x86_64"), ("linux", "x86_64"), ("freebsd", "x86_64")] {
            let answer = release_answer(&mac_only, &current, os, arch).unwrap();
            assert_eq!(answer["available"], Value::Null, "{os}");
            assert_eq!(answer["message"], "Dashledge 1.2.0 isn’t available for this system yet.");
        }
        let both = release("v1.2.0", &[("Dashledge-v1.2.0-macOS-arm64.zip", 42), ("Dashledge-v1.2.0-windows-x64-setup.exe", 7)]);
        let windows = release_answer(&both, &current, "windows", "x86_64").unwrap();
        assert_eq!((windows["available"].as_bool(), windows["size"].as_u64()), (Some(true), Some(7)));
        assert_eq!(windows["asset"], "Dashledge-v1.2.0-windows-x64-setup.exe");
        let linux = release("v1.2.0", &[("Dashledge-v1.2.0-linux-x64.AppImage", 9), ("Dashledge-v1.2.0-linux-x64.deb", 8)]);
        let deb = release_answer(&linux, &semver::Version::new(1, 1, 0), "linux-deb", "x86_64").unwrap();
        assert_eq!((deb["size"].as_u64(), deb["asset"].as_str()), (Some(8), Some("Dashledge-v1.2.0-linux-x64.deb")));
        let rpm = release_answer(&linux, &semver::Version::new(1, 1, 0), "linux-rpm", "x86_64").unwrap();
        assert_eq!(rpm["available"], Value::Null, "a release without the .rpm isn't offered to an .rpm install");
        let current = release_answer(&both, &semver::Version::new(1, 2, 0), "windows", "x86_64").unwrap();
        assert_eq!(current["current"], true);
        assert!(release_answer(&release("nightly", &[]), &semver::Version::new(1, 2, 0), "linux", "x86_64").is_err());
    }

    #[test]
    fn a_forks_own_build_is_never_offered_a_release() {
        let own = semver::Version::parse("1.2.0-fork.1").unwrap();
        let assets = [("Dashledge-v1.2.0-macOS-arm64.zip", 42), ("Dashledge-v1.3.0-macOS-arm64.zip", 43)];
        let same = release_answer(&release("v1.2.0", &assets), &own, "macos", "aarch64").unwrap();
        assert_eq!((&same["available"], &same["current"]), (&Value::Null, &Value::Bool(true)), "semver alone would call 1.2.0 newer");
        let next = release_answer(&release("v1.3.0", &assets), &own, "macos", "aarch64").unwrap();
        assert_eq!((&next["available"], &next["current"]), (&Value::Null, &Value::Null));
        assert_eq!(next["message"], "Dashledge 1.3.0 is out. It isn’t installed here because 1.2.0-fork.1 is your own build.");
    }
}
