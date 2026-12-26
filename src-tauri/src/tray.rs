//! Menu bar icon. Dashledge lives here instead of the Dock: it waits for the
//! Edge, shows itself on it, and hides when the Edge is unplugged.
//!
//! On the Mac the icon is `icons/tray.png`, a black-on-transparent "template" image that
//! macOS tints for light and dark menu bars. Windows and Linux don't tint tray icons, so a
//! black glyph would vanish on a dark taskbar or panel; there the icon is the app's own
//! coloured icon, `icons/64x64.png`. Add your own menu items below.

use tauri::image::Image;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, Wry};
use tauri_plugin_autostart::ManagerExt;

/// The menu bar's template glyph on the Mac; the coloured app icon elsewhere, where
/// `icon_as_template` does nothing and the tray shows the image as it is.
#[cfg(target_os = "macos")]
const TRAY_ICON: &[u8] = include_bytes!("../icons/tray.png");
#[cfg(not(target_os = "macos"))]
const TRAY_ICON: &[u8] = include_bytes!("../icons/64x64.png");
const TRAY_ICON_IS_TEMPLATE: bool = cfg!(target_os = "macos");

/// The status line at the top of the menu ("Waiting for the Edge", …).
static STATUS: std::sync::OnceLock<MenuItem<Wry>> = std::sync::OnceLock::new();
/// Turns the Edge's panel off and on (edge_power.rs). Only in the Mac's menu.
static EDGE_POWER: std::sync::OnceLock<MenuItem<Wry>> = std::sync::OnceLock::new();
/// The menu's login check, which Settings' switch keeps in step.
static LOGIN: std::sync::OnceLock<CheckMenuItem<Wry>> = std::sync::OnceLock::new();

/// What each system calls opening an app when you sign in.
const LOGIN_LABEL: &str = if cfg!(target_os = "macos") {
    "Open at Login"
} else if cfg!(windows) {
    "Start with Windows"
} else {
    "Start at Login"
};

/// Whether Dashledge opens when the user signs in, for Settings.
#[tauri::command]
pub fn open_at_login(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// Turns opening at sign-in on or off from Settings, and ticks the menu to match.
#[tauri::command]
pub fn set_open_at_login(app: AppHandle, on: bool) -> Result<bool, String> {
    let auto = app.autolaunch();
    if on { auto.enable() } else { auto.disable() }.map_err(|_| "Campo-Deck couldn’t change how it starts.".to_string())?;
    let now = auto.is_enabled().unwrap_or(on);
    if let Some(item) = LOGIN.get() {
        let _ = item.set_checked(now);
    }
    crate::log(&format!("settings: open at login {}", if now { "on" } else { "off" }));
    Ok(now)
}

/// Update the status line, e.g. when the Edge is plugged in or out.
pub fn set_status(text: &str) {
    if let Some(item) = STATUS.get() {
        let _ = item.set_text(text);
    }
}

/// Names the power item for what a click does, and greys it out while there's no Edge that
/// can be turned off.
pub fn set_edge_power(off: bool, ready: bool) {
    if let Some(item) = EDGE_POWER.get() {
        let _ = item.set_text(if off { "Turn Edge On" } else { "Turn Edge Off" });
        let _ = item.set_enabled(ready);
    }
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Waiting for the Edge", false, None::<&str>)?;
    let show = MenuItem::with_id(app, "show", "Show on Edge", true, None::<&str>)?;
    let at_login = app.autolaunch().is_enabled().unwrap_or(false);
    let login =
        CheckMenuItem::with_id(app, "login", LOGIN_LABEL, true, at_login, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let preview=MenuItem::with_id(app,"preview","Show Window Preview",true,None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Campo-Deck", true, None::<&str>)?;
    // Pages and widgets pinned to the Mac desktop (desktop_pins.rs). Hiding lasts until
    // Dashledge quits; pins themselves are managed in Settings.
    let desktop_shown = CheckMenuItem::with_id(app, "desktop-shown", "Show on the Desktop", true, !crate::desktop_pins::hidden(), None::<&str>)?;
    let desktop_manage = MenuItem::with_id(app, "desktop-manage", "Manage Desktop Widgets…", true, None::<&str>)?;
    let desktop = Submenu::with_items(app, "Desktop Widgets", true, &[&desktop_shown, &desktop_manage])?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &PredefinedMenuItem::separator(app)?,
            &show,
            &preview,
            &desktop,
            &PredefinedMenuItem::separator(app)?,
            &settings,
            &login,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    if cfg!(target_os = "macos") {
        // Under "Show on Edge". Enabled once the Edge has answered.
        let power = MenuItem::with_id(app, "edge-power", "Turn Edge Off", false, None::<&str>)?;
        menu.insert(&power, 3)?;
        let _ = EDGE_POWER.set(power);
    }
    let _ = STATUS.set(status);
    let _ = LOGIN.set(login.clone());

    let login_item = login.clone();
    let desktop_item = desktop_shown.clone();
    TrayIconBuilder::with_id("edge-starter")
        .icon(Image::from_bytes(TRAY_ICON)?)
        .icon_as_template(TRAY_ICON_IS_TEMPLATE)
        .tooltip("Campo-Deck")
        .menu(&menu)
        .show_menu_on_left_click(true)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "show" => crate::show_on_edge(app),
            "edge-power" => crate::edge_power::toggle(),
            "login" => {
                let auto = app.autolaunch();
                let on = !auto.is_enabled().unwrap_or(false);
                let _ = if on { auto.enable() } else { auto.disable() };
                let _ = login_item.set_checked(auto.is_enabled().unwrap_or(on));
                crate::log(&format!(
                    "tray: open at login {}",
                    if on { "on" } else { "off" }
                ));
            }
            "settings" => {
                let _ = crate::show_settings(app.clone());
            }
            "preview" => {let handle=app.clone(); tauri::async_runtime::spawn(async move {let _=crate::general::open_preview(handle).await;});}
            "desktop-shown" => {
                let hide = !crate::desktop_pins::hidden();
                crate::desktop_pins::set_hidden(hide);
                let _ = desktop_item.set_checked(!hide);
            }
            "desktop-manage" => open_desktop_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    #[cfg(target_os = "macos")]
    if let Some(tray) = app.tray_by_id("edge-starter") {
        // Under "Turn Edge Off".
        let _ = tray.with_inner_tray_icon(|tray| {
            if let Some(item) = tray.ns_status_item() {
                crate::edge_power::add_slider(objc2::rc::Retained::as_ptr(&item) as *mut std::ffi::c_void, 4);
            }
        });
    }
    Ok(())
}

/// Windows 11 puts a new app's tray icon in the overflow behind the ^ by the clock, and
/// gives apps no call to pin it. It keeps each icon's choice under
/// `HKCU\Control Panel\NotifyIconSettings`: Explorer adds Dashledge's key the first time the
/// icon appears, and **Settings → Personalization → Taskbar → Other system tray icons**
/// writes `IsPromoted` when the user flips its switch. While `IsPromoted` is absent, the user
/// hasn't chosen, so Dashledge sets it once to show its icon beside the clock. A choice
/// the user made, either way, stays theirs.
#[cfg(windows)]
pub fn show_beside_clock() {
    std::thread::spawn(|| {
        // Explorer adds the key a moment after the icon appears.
        for _ in 0..40 {
            if let Some(promoted) = promote() {
                if promoted {
                    crate::log("tray: shown beside the clock");
                }
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
    });
}

/// `Some(true)` when Dashledge just showed its icon, `Some(false)` when the user had
/// already chosen, `None` while Explorer hasn't listed the icon yet.
#[cfg(windows)]
fn promote() -> Option<bool> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW, HKEY, HKEY_CURRENT_USER,
        KEY_READ, KEY_SET_VALUE, REG_DWORD, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };
    let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
    let mut key: HKEY = std::ptr::null_mut();
    let base = wide("Control Panel\\NotifyIconSettings");
    // SAFETY: every pointer is a live buffer of the size passed beside it, and `key` is
    // closed on every path once opened.
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, base.as_ptr(), 0, KEY_READ | KEY_SET_VALUE, &mut key) != 0 {
            return None;
        }
        let mut found = None;
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let r = RegEnumKeyExW(key, index, name.as_mut_ptr(), &mut len, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            if r != 0 {
                break;
            }
            let mut path = [0u16; 1024];
            let mut size = (path.len() * 2) as u32;
            let value = wide("ExecutablePath");
            if RegGetValueW(key, name.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), path.as_mut_ptr().cast(), &mut size) != 0 {
                continue;
            }
            let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
            if !is_dashledge(&String::from_utf16_lossy(&path[..end])) {
                continue;
            }
            let promoted = wide("IsPromoted");
            let mut current = 0u32;
            let mut size = 4u32;
            if RegGetValueW(key, name.as_ptr(), promoted.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&mut current as *mut u32).cast(), &mut size) == 0 {
                found = Some(false);
                break;
            }
            let on = 1u32;
            found = Some(RegSetKeyValueW(key, name.as_ptr(), promoted.as_ptr(), REG_DWORD, (&on as *const u32).cast(), 4) == 0);
            break;
        }
        RegCloseKey(key);
        found
    }
}

/// Whether a `NotifyIconSettings` entry is Dashledge's. Explorer may write the path with a
/// known folder's GUID in place of `%LOCALAPPDATA%`, so only the file name is compared.
#[cfg_attr(not(windows), allow(dead_code))]
fn is_dashledge(path: &str) -> bool {
    path.replace('/', "\\").to_ascii_lowercase().ends_with("\\edge-starter.exe")
}

/// Opens Settings at its Desktop tab. The
/// route goes through the Edge window's storage, which Settings shares and follows
/// (ui/settings-route.js); without that window, Settings opens where it was.
fn open_desktop_settings(app: &AppHandle) {
    if let Some(main) = app.get_webview_window("main") {
        let _ = main.eval("localStorage.setItem('edge.settings.route',JSON.stringify({tab:'Desktop',at:Date.now()}))");
    }
    let _ = crate::show_settings(app.clone());
}

/// Turn "Open at login" on the first time the app runs. Set to false if you'd
/// rather leave it off until the user ticks it in the menu.
pub const OPEN_AT_LOGIN_BY_DEFAULT: bool = false;

/// Turn on "Open at login" the first time Dashledge runs, so it's always
/// waiting for the Edge. After that, the menu checkbox is the user's call.
pub fn default_open_at_login(app: &AppHandle) {
    let Ok(dir) = app.path().app_local_data_dir() else {
        return;
    };
    let flag = dir.join("open-at-login-set");
    if flag.exists() {
        return;
    }
    let _ = std::fs::create_dir_all(&dir);
    if app.autolaunch().enable().is_ok() {
        crate::log("tray: turned on open at login (first run)");
    }
    let _ = std::fs::write(flag, b"1");
}

#[cfg(test)]
mod tests {
    use tauri::image::Image;

    /// Opaque, light pixels: what stays visible on a dark taskbar or panel.
    fn light_pixels(png: &[u8]) -> usize {
        let image = Image::from_bytes(png).unwrap();
        image.rgba().chunks(4).filter(|p| p[3] > 128 && u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) > 600).count()
    }

    /// Windows and Linux show the tray icon as it is, so off the Mac it can't be the black
    /// template glyph, which a dark taskbar hides.
    #[test]
    fn the_tray_icon_off_the_mac_shows_on_a_dark_taskbar() {
        assert_eq!(light_pixels(include_bytes!("../icons/tray.png")), 0, "the Mac's template is a black glyph");
        assert!(light_pixels(include_bytes!("../icons/64x64.png")) > 64 * 64 / 4);
        assert!(!super::TRAY_ICON.is_empty());
    }
}

#[cfg(test)]
mod windows_tray_tests {
    use super::is_dashledge;

    #[test]
    fn the_tray_entry_is_found_by_the_app_file_name() {
        assert!(is_dashledge(r"C:\Users\tester\AppData\Local\Dashledge\edge-starter.exe"));
        assert!(is_dashledge(r"{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}\Dashledge\EDGE-STARTER.EXE"), "a known folder GUID and any case");
        assert!(!is_dashledge(r"C:\Program Files\Other\edge-starter-helper.exe"));
        assert!(!is_dashledge("edge-starter.exe"), "a bare name isn't a path Explorer writes");
    }
}
