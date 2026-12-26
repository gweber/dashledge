//! Edge Starter: a minimal app for the Corsair XENEON Edge on macOS.
//!
//! What it does for you:
//! 1. Finds the Edge (the ~32:9 display) and pins a borderless window over it,
//!    even with a Retina main display at 2x and the Edge at 1x.
//! 2. Takes over the Edge's touchscreen so touches land in this window instead
//!    of clicking your main display (see touch.rs), and hands them to the page
//!    as `window.__edgeTouch("down" | "move" | "up", x, y)`.
//! 3. Puts the window back on the Edge if it's moved off it, and
//!    follows the Edge when it's unplugged and plugged back in.
//! 4. Lives in the menu bar (no Dock icon): waits for the Edge, shows itself on
//!    it, hides when it's unplugged, and can open at login (see tray.rs).
//!
//! Your UI lives in `ui/`. Start there.

mod access;
mod connections;
mod desktop_layer;
mod desktop_pins;
mod dock_lock;
mod edge_color;
mod edge_power;
mod rundmd;
mod instruments;
mod spotify_queue;
mod oauth_callback;
mod slack;
mod google_desk;
mod mac_shortcuts;
mod markets;
mod photos;
mod reminders;
mod voice;
mod kokoro;
mod speech_player;
mod pronounce;
mod general;
mod updater;
mod self_update;
mod touch;
mod tray;
mod widget_host;
mod widget_package;
mod wallpaper;
mod webkit_env;
/// The validator lives in the `package-core` crate so the registry's CLI runs the same rules.
mod package_manifest {
    pub use dashledge_package_core::manifest::*;
}
mod package_store;
mod this_mac;
mod marketplace;
mod handoff;
mod helpers;
mod marketplace_icons;
mod connector_engine;
mod package_connector;
mod package_media;
mod package_playback;
mod package_audio;
mod package_stream;
mod keystore;
mod vault;
#[cfg(not(target_os = "macos"))]
mod native_stubs;
mod websocket;
mod sessions;
mod pairing;
mod snmp;
mod smapi;
mod spaces;
mod leap;
mod bonjour;
mod open_link;
mod web_view;
#[cfg(test)]
mod test_links;

use std::{path::PathBuf, sync::OnceLock, time::Duration};
use tauri::{
    Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
};

/// The Edge is 2560x720 (32:9). Any display at least this wide-to-tall counts.
pub const EDGE_MIN_ASPECT: f64 = 3.0;

pub(crate) static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

/// The window's `NSWindow`, for the native code. Other systems have none.
pub(crate) fn ns_window(win: &WebviewWindow) -> Option<*mut std::ffi::c_void> {
    #[cfg(target_os = "macos")]
    return win.ns_window().ok();
    #[cfg(not(target_os = "macos"))]
    {
        let _ = win;
        None
    }
}

/// The log file: `~/Library/Logs/edge-workbench.log` on the Mac. Elsewhere it goes in the
/// app's `logs` folder in the local (not roaming) data folder, where Tauri's own
/// `app_log_dir` points: `%LOCALAPPDATA%\dev.edgeworkbench.desktop\logs` on Windows and
/// `~/.local/share/dev.edgeworkbench.desktop/logs` on Linux (`$XDG_DATA_HOME` when set).
fn log_path() -> PathBuf {
    #[cfg(target_os = "macos")]
    let dir = dirs::home_dir().unwrap_or_default().join("Library/Logs");
    #[cfg(not(target_os = "macos"))]
    let dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("dev.edgeworkbench.desktop")
        .join("logs");
    dir.join("edge-workbench.log")
}

/// Append a line to the log file (`log_path`) and stderr. Handy for checking touch
/// permissions on a built app, where stderr isn't visible. The folder is made on first
/// use: off the Mac it doesn't exist until Dashledge writes there.
pub(crate) fn log(msg: &str) {
    use std::io::Write;
    static PATH: OnceLock<PathBuf> = OnceLock::new();
    eprintln!("edge-workbench: {msg}");
    let path = PATH.get_or_init(|| {
        let path = log_path();
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        path
    });
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(
            f,
            "{} {msg}",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S")
        );
    }
}

/// Runs `f` on the main thread and waits for what it returns: at once when this is the
/// main thread, else for up to two seconds. GTK must be called from the main thread.
#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn on_main_thread<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let app = APP.get()?;
    // One reply, so one slot: the send never waits.
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(2)).ok()
}

/// Put the window over the Edge, edge to edge. Without the Edge, hide it: the
/// app waits in the menu bar until the Edge is plugged in.
///
/// This doesn't use macOS native fullscreen (its own Space): a menu bar app
/// can't hold it reliably, which leaves the window half-placed and touches
/// landing in the wrong spot. Instead the borderless window is pinned over
/// the Edge's exact bounds, above that display's menu bar, on every Space.
///
/// Positions use macOS point coordinates (`touch::edge_rect`). Physical
/// pixels go wrong with a 2x main display and the 1x Edge.
#[cfg(target_os = "macos")]
fn place(win: &WebviewWindow, edge: Option<touch::Rect>) {
    let _ = win.set_fullscreen(false);
    match edge {
        Some(r) => {
            pin_above_menu_bar(win);
            let _ = win.set_position(tauri::LogicalPosition::new(r.x, r.y));
            let _ = win.set_size(tauri::LogicalSize::new(r.w, r.h));
            let _ = win.show();
            log(&format!(
                "window: pinned over the Edge at {},{} {}x{}",
                r.x, r.y, r.w, r.h
            ));
        }
        None => {
            let _ = win.hide();
        }
    }
}

/// Off the Mac, the window goes full screen on the Edge's display, above the taskbar
/// or panel there. Windows and Linux have no window level above the taskbar to pin
/// a window at, and Wayland lets no window place itself, but each of them lets a
/// window fill a display it names.
#[cfg(not(target_os = "macos"))]
fn place(win: &WebviewWindow, edge: Option<touch::Rect>) {
    // The display itself, found by its ID: two can share a scaled position.
    let Some(d) = edge.and_then(|_| touch::other::edge()) else {
        let _ = win.hide();
        return;
    };
    let _ = win.unminimize();
    let _ = win.set_always_on_top(true);
    full_screen_on(win, &d);
    log(&format!("window: full screen on {} at {},{} {}x{}", d.name, d.x, d.y, d.w, d.h));
}
/// Windows fills the display the window is on, so it moves there first.
#[cfg(windows)]
fn full_screen_on(win: &WebviewWindow, d: &touch::Display) {
    let _ = win.set_fullscreen(false);
    let _ = win.set_position(tauri::PhysicalPosition::new(d.px, d.py));
    // Full screen takes the display the window overlaps most, so it fits this one first.
    let _ = win.set_size(tauri::PhysicalSize::new(d.pw, d.ph));
    let _ = win.show();
    let _ = win.set_fullscreen(true);
}
/// GTK's own call names the monitor, which Wayland honours too; it can't move a window.
/// Tauri's full screen is left alone: it queues GTK's plain `fullscreen`, which would
/// land after this and pick the monitor again.
#[cfg(target_os = "linux")]
fn full_screen_on(win: &WebviewWindow, d: &touch::Display) {
    use gtk::prelude::*;
    let _ = win.show();
    match win.gtk_window() {
        Ok(gtk_win) => {
            let screen = gtk::prelude::GtkWindowExt::screen(&gtk_win);
            match screen {
                Some(screen) => gtk_win.fullscreen_on_monitor(&screen, d.index as i32),
                None => gtk_win.fullscreen(),
            }
        }
        Err(_) => {
            let _ = win.set_fullscreen(true);
        }
    }
}
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
fn full_screen_on(win: &WebviewWindow, _d: &touch::Display) {
    let _ = win.show();
    let _ = win.set_fullscreen(true);
}

/// Whether the window fills the Edge, off the Mac: shown and not minimized (Windows'
/// Show desktop minimizes it), full screen, on its display.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn covers(shown: bool, full_screen: bool, monitor: Option<(i32, i32)>, edge: (i32, i32)) -> bool {
    shown && full_screen && monitor == Some(edge)
}
#[cfg(not(target_os = "macos"))]
fn on_edge(win: &WebviewWindow, _r: touch::Rect) -> bool {
    let Some(d) = touch::other::edge() else {
        return false;
    };
    let shown = win.is_visible().unwrap_or(false) && !win.is_minimized().unwrap_or(false);
    let monitor = win.current_monitor().ok().flatten().map(|m| (m.position().x, m.position().y));
    covers(shown, full_screen(win), monitor, (d.px, d.py))
}
/// GTK's own state: Tauri's reports what it last asked for, not what GTK did.
#[cfg(target_os = "linux")]
fn full_screen(win: &WebviewWindow) -> bool {
    use gtk::prelude::*;
    let win = win.clone();
    on_main_thread(move || {
        win.gtk_window().ok().and_then(|w| w.window()).is_some_and(|w| w.state().contains(gtk::gdk::WindowState::FULLSCREEN))
    })
    .unwrap_or(false)
}
#[cfg(all(not(target_os = "macos"), not(target_os = "linux")))]
fn full_screen(win: &WebviewWindow) -> bool {
    win.is_fullscreen().unwrap_or(false)
}

/// Is the window visible and covering exactly the Edge's bounds?
#[cfg(target_os = "macos")]
fn on_edge(win: &WebviewWindow, r: touch::Rect) -> bool {
    let sf = win.scale_factor().unwrap_or(1.0);
    let (Ok(p), Ok(sz)) = (win.outer_position(), win.outer_size()) else {
        return false;
    };
    let near = |a: f64, b: f64| (a - b).abs() < 2.0;
    win.is_visible().unwrap_or(false)
        && near(p.x as f64 / sf, r.x)
        && near(p.y as f64 / sf, r.y)
        && near(sz.width as f64 / sf, r.w)
        && near(sz.height as f64 / sf, r.h)
}

/// Window level above the menu bar (so it covers the Edge's own menu bar),
/// shown on every Space, left alone by Mission Control.
#[cfg(target_os = "macos")]
fn pin_above_menu_bar(win: &WebviewWindow) {
    if let Ok(ptr) = win.ns_window() {
        use objc2::msg_send;
        use objc2::runtime::AnyObject;
        // NSMainMenuWindowLevel is 24; one above it covers the menu bar.
        const LEVEL: isize = 25;
        // canJoinAllSpaces | stationary | fullScreenAuxiliary
        const BEHAVIOR: usize = (1 << 0) | (1 << 4) | (1 << 8);
        unsafe {
            let ns: &AnyObject = &*(ptr as *const AnyObject);
            let _: () = msg_send![ns, setLevel: LEVEL];
            let _: () = msg_send![ns, setCollectionBehavior: BEHAVIOR];
            let _: () = msg_send![ns, setHasShadow: false];
        }
    }
}

fn output_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("edge-output.enabled"))
}

#[tauri::command]
fn display_info(app: tauri::AppHandle) -> Result<serde_json::Value, String> {
    let rect = touch::edge_rect();
    Ok(serde_json::json!({
        "enabled": output_file(&app)?.exists(),
        "connected": rect.is_some(),
        // Off the Mac: "main" or "only" when Settings names a display Dashledge won't fill.
        "refused": touch::refused(),
        "size": rect.map(|r| format!("{} × {}", r.w, r.h)),
        // The display Dashledge shows on, by where macOS places it (matches a display's x, y).
        "edgeAt": rect.map(|r| [r.x, r.y]),
        "displays": touch::monitors(),
        "touchscreens": touch::touchscreens(),
        "touch": touch::status(),
        "dockLock": dock_lock::info()
    }))
}

// Async because it can build a window: a sync command runs on the main thread inside
// WebView2's message handler, where building one deadlocks on Windows.
#[tauri::command]
async fn set_edge_output(window: WebviewWindow, app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    edge_output(window, app, enabled)
}
fn edge_output(
    window: WebviewWindow,
    app: tauri::AppHandle,
    enabled: bool,
) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to change displays".into());
    }
    let path = output_file(&app)?;
    if enabled {
        std::fs::create_dir_all(path.parent().ok_or("Settings directory unavailable")?)
            .map_err(|e| e.to_string())?;
        std::fs::write(path, b"enabled").map_err(|e| e.to_string())?;
    } else if path.exists() {
        std::fs::remove_file(path).map_err(|e| e.to_string())?;
    }
    sync_touch(&app);
    if enabled {
        ensure_main(&app)?;
        show_on_edge(&app);
    } else if let Some(win)=app.get_webview_window("main"){win.close().map_err(|e|e.to_string())?;}
    tray::set_status(if !enabled {"Edge off"} else if touch::edge_rect().is_some(){"On the Edge"}else{"Waiting for the Edge"});
    Ok(())
}

/// Follows the "Keep the Dock off the Edge" setting. `ask` is true only when the
/// user has just turned it on, which is the one time macOS is asked for permission.
pub fn sync_dock_lock(ask:bool){
    dock_lock::set_enabled(general::general_settings().dock_lock,ask);
}
/// The System Settings panes the Dock lock's fixes point to. Only the Mac has them.
fn system_pane_url(pane:&str)->Result<&'static str,String>{
    if !cfg!(target_os="macos"){return Err("System Settings is on the Mac.".into())}
    match pane{
        "displays"=>Ok("x-apple.systempreferences:com.apple.Displays-Settings.extension"),
        "desktopDock"=>Ok("x-apple.systempreferences:com.apple.Desktop-Settings.extension"),
        _=>Err("Unknown System Settings pane".into()),
    }
}
/// Opens the System Settings panes the Dock lock's fixes point to.
#[tauri::command]
fn open_system_pane(window:WebviewWindow,pane:String)->Result<(),String>{
    package_store::settings_only(&window)?;
    std::process::Command::new("/usr/bin/open").arg(system_pane_url(&pane)?).status().map_err(|e|e.to_string()).map(|_|())
}
pub fn sync_touch(app:&tauri::AppHandle){
    touch::enable(output_file(app).is_ok_and(|p|p.exists()) && general::general_settings().direct_touch);
}
#[tauri::command]
fn retry_touch(app:tauri::AppHandle){sync_touch(&app);touch::retry();}
// Async for the same reason as `set_edge_output`.
#[tauri::command]
async fn move_to_display(app:tauri::AppHandle,window:WebviewWindow)->Result<(),String>{
    if touch::edge_rect().is_none(){
        return Err(match touch::refused(){
            Some(why)=>format!("Campo-Deck doesn’t fill your {why} display, so you can always get back to the desktop. Choose the Edge, or Automatic."),
            None=>"The selected display is disconnected.".into(),
        });
    }
    edge_output(window,app,true)
}
#[tauri::command]
fn open_project_link(url: String) -> Result<(), String> {
    match url.as_str() {
        "https://github.com/dgruhin-hrizn/dashledge" |
        "https://github.com/dgruhin-hrizn/dashledge-helper/releases" |
        "https://github.com/joshsorenson/edge-starter" => {
            open_link::open(&url)
        }
        _ => Err("Unknown project link".into()),
    }
}
fn ensure_main(app:&tauri::AppHandle)->Result<(),String>{
    if app.get_webview_window("main").is_none(){
        // Out of the taskbar, like the Mac's Dock (the Accessory policy): the Edge window
        // only ever fills the Edge and comes back from the tray's Show on Edge. Settings
        // and the preview are separate windows and stay in the taskbar.
        // On Windows a tap on the Edge would activate the window and take the keyboard from
        // the app the user is typing in, so the window never activates on its own; a tap on a
        // text field brings it forward (`focus_window`).
        let win=WebviewWindowBuilder::new(app,"main",WebviewUrl::App("edge.html".into()))
            .on_web_resource_request(widget_host::serve).title("Campo-Deck").decorations(false)
            .skip_taskbar(cfg!(not(target_os = "macos")))
            .focusable(!cfg!(windows))
            .background_color(tauri::window::Color(0,0,0,255)).visible(false).build().map_err(|e|e.to_string())?;
        #[cfg(windows)]
        watch_taps(&win);
        #[cfg(not(windows))]
        let _=win;
    }
    Ok(())
}

/// Windows: tell the page where each finger comes down on the Edge, so the package bridge
/// knows a real touch reached a view (`touchedRecently`), as the Mac and Linux paths say
/// with every touch they deliver. Once the user leaves a text field for another app, the
/// window goes back to not activating on a tap.
#[cfg(windows)]
fn watch_taps(win:&WebviewWindow){
    let Ok(hwnd)=win.hwnd() else{return};
    let (hwnd,page)=(hwnd.0 as isize,win.clone());
    let _=win.run_on_main_thread(move||touch::win::watch(hwnd,move|x,y|{
        let scale=page.scale_factor().unwrap_or(1.0);
        let _=page.eval(format!("window.__edgeTouched&&window.__edgeTouched({:.1},{:.1})",x/scale,y/scale));
    }));
    let back=win.clone();
    win.on_window_event(move|event|if let tauri::WindowEvent::Focused(false)=event{let _=back.set_focusable(false);});
}

/// "Show on Edge" in the menu bar: put the window back on the Edge.
pub(crate) fn show_on_edge(app: &tauri::AppHandle) {
    if !output_file(app).is_ok_and(|file| file.exists()) {
        let _ = show_settings(app.clone());
        return;
    }
    if let Some(win) = app.get_webview_window("main") {
        place(&win, touch::edge_rect());
    }
}

/// Bring this app forward with the calling window focused, so the keyboard types into
/// the text field the user tapped: the Edge, the preview or a pinned desktop window.
/// Called from ui/touch.js and the package bridge.
#[tauri::command]
fn focus_window(window: WebviewWindow) {
    // The Edge window on Windows never activates by itself: let it take the keyboard now.
    // Then WebView2 gets the keyboard too, which bringing the window forward doesn't give it.
    // Both run on the main thread, after the queued change to focusable.
    #[cfg(windows)]
    if window.label() == "main" {
        let _ = window.set_focusable(true);
        if let Ok(hwnd) = window.hwnd() {
            let (hwnd, webview) = (hwnd.0 as isize, AsRef::<tauri::Webview>::as_ref(&window).clone());
            let _ = window.run_on_main_thread(move || {
                touch::win::bring_forward(hwnd);
                let _ = webview.set_focus();
            });
            return;
        }
    }
    let _ = window.set_focus();
}

/// The Edge window is hidden on purpose, for Windows' touch setup, so nothing puts it back.
static STEPPED_ASIDE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Windows' own touchscreen setup, from Settings › Display & touch. The Edge window stays
/// above everything on its display, so it steps aside until the tool closes, or the tool's
/// "tap this screen" would be hidden behind it.
#[tauri::command]
fn open_touch_setup(window: WebviewWindow, app: tauri::AppHandle) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to set up touch".into());
    }
    #[cfg(windows)]
    {
        // The watcher below would put a hidden Edge window straight back.
        STEPPED_ASIDE.store(true, std::sync::atomic::Ordering::Relaxed);
        if let Some(main) = app.get_webview_window("main") {
            let _ = main.hide();
        }
        let back = move |app: &tauri::AppHandle| {
            STEPPED_ASIDE.store(false, std::sync::atomic::Ordering::Relaxed);
            show_on_edge(app);
        };
        let done = app.clone();
        return touch::win::open_setup(move || back(&done)).inspect_err(|_| back(&app));
    }
    #[cfg(not(windows))]
    {
        let _ = app;
        Err("Touch setup is Windows' own; other systems set touch up in Campo-Deck".into())
    }
}

/// "on", "needsPermission", "failed", … for showing touch status in the UI.
#[tauri::command]
fn touch_status() -> touch::TouchStatus {
    touch::status()
}

// Async because it can build a window: a sync command runs on the main thread inside
// WebView2's message handler, where building one deadlocks on Windows.
#[tauri::command]
async fn open_settings(app: tauri::AppHandle) -> Result<(), String> {
    show_settings(app)
}
pub(crate) fn show_settings(app: tauri::AppHandle) -> Result<(), String> {
    let win = match app.get_webview_window("settings") {
        Some(win) => win,
        None => WebviewWindowBuilder::new(&app, "settings", WebviewUrl::App("settings.html".into()))
            .on_web_resource_request(widget_host::serve)
            .title("Campo-Deck Settings")
            .inner_size(1377., 837.)
            .prevent_overflow()
            .build()
            .map_err(|e| e.to_string())?,
    };
    if win.is_minimized().map_err(|e| e.to_string())? {
        win.unminimize().map_err(|e| e.to_string())?;
    }
    win.show().map_err(|e| e.to_string())?;
    win.set_focus().map_err(|e| e.to_string())
}

/// Dashledge's windows are an app, not a browser. On Windows, WebView2's own shortcuts
/// would act in them: F5 and Ctrl+R reload Settings and drop a draft, Ctrl+P prints,
/// Ctrl+F opens a find bar. This turns them off in every webview as it's made; clipboard
/// and undo keys stay. Wry has the switch, but Tauri doesn't pass it through.
fn no_browser_keys<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri::plugin::Builder::new("no-browser-keys")
        .on_webview_ready(|webview| {
            #[cfg(windows)]
            let _ = webview.with_webview(|platform| unsafe {
                use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
                use windows::core::Interface;
                let settings = platform.controller().CoreWebView2().and_then(|core| core.Settings());
                if let Ok(settings) = settings.and_then(|settings| settings.cast::<ICoreWebView2Settings3>()) {
                    let _ = settings.SetAreBrowserAcceleratorKeysEnabled(false);
                }
            });
            #[cfg(not(windows))]
            let _ = webview;
        })
        .build()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Before any thread starts: WebKitGTK's GPU painting threads crash its web
    // processes on quit (Linux; see webkit_env.rs).
    webkit_env::apply();
    // A copy an update opened waits for the old one to quit (Windows and Linux).
    self_update::wait_for_previous();
    tauri::Builder::default()
        // One Dashledge at a time. Opening it again, from the Start menu, a launcher or
        // the app's icon, brings up Settings: the way back when the tray icon is hidden.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            log("opened again: showing Settings");
            let _ = show_settings(app.clone());
        }))
        .plugin(no_browser_keys())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        // Long-form audio a package plays (`package_audio`), streamed to the hidden player.
        .register_asynchronous_uri_scheme_protocol(package_audio::SCHEME, package_audio::handle)
        .invoke_handler(tauri::generate_handler![
            tray::open_at_login,
            tray::set_open_at_login,
            general::preview_control, general::open_preview, general::general_settings, general::save_general, updater::check_and_install, updater::update_status, updater::update_offer, updater::update_choice, updater::update_method,
            open_project_link, retry_touch, move_to_display,
            rundmd::rundmd_catalog, rundmd::rundmd_import, rundmd::rundmd_clip, rundmd::rundmd_has_default,
            wallpaper::wallpaper_import, wallpaper::wallpaper_prune,
            widget_package::save_widget_example,
            package_store::inspect_widget_package, package_store::install_widget_package,
            package_store::list_packages, package_store::remove_widget_package, package_store::open_setup_link, package_connector::package_open_link, web_view::web_views_sync, web_view::web_view_input, web_view::web_view_type, web_view::web_view_sign_in, smapi::package_music_link, smapi::package_music_linked, smapi::music_sign_ins, smapi::music_sign_out,
            this_mac::this_mac_addresses,
            marketplace::marketplace_catalog, marketplace::marketplace_image,
            marketplace::marketplace_inspect, marketplace::marketplace_install,
            marketplace::marketplace_check, marketplace::marketplace_auto_update, marketplace::marketplace_set_auto_update,
            marketplace::marketplace_installed, marketplace::marketplace_prepare_submission,
            marketplace::open_registry_page,
            package_store::choose_unpacked_package, package_store::reload_unpacked_package, package_store::list_unpacked_packages, package_store::remove_unpacked_package,
            package_connector::package_logs,
            package_connector::package_open, package_connector::package_read, package_connector::package_ping,
            package_connector::package_close, package_connector::package_action, package_connector::package_command, package_media::package_image, package_playback::package_media_open, package_playback::package_media_close,
            package_audio::package_audio_open, package_audio::package_audio_control, package_audio::package_audio_state, package_audio::package_audio_report,
            package_stream::package_stream_open, package_stream::package_stream_send, package_stream::package_stream_close,
            vault::unlock_connections,
            vault::recover_credential,
            widget_host::widget_open,
            widget_host::widget_ping,
            widget_host::widget_close,
            focus_window,
            open_touch_setup,
            touch_status,
            instruments::read_metrics,
            instruments::spotify,
            instruments::spotify_spectrum,
            instruments::apple_music,
            spotify_queue::spotify_play_playlist,
            spotify_queue::spotify_play_queue_track,
            spotify_queue::spotify_player,
            spotify_queue::spotify_panel,
            spotify_queue::spotify_detail,
            spotify_queue::spotify_catalog_link,
            slack::slack_connect,
            slack::slack_feed,
            slack::slack_control,
            slack::slack_open,
            google_desk::desk_spark_inbox,
            google_desk::desk_mail,
            google_desk::desk_calendar,
            reminders::reminders_read,
            reminders::reminders_complete,
            reminders::reminders_create,
            reminders::reminders_privacy,
            access::mac_access, access::open_privacy,
            reminders::reminders_changes,
            voice::voice_settings,
            voice::voice_update,
            voice::voice_test,
            voice::voice_install,
            voice::voice_remove,
            voice::speech_line,
            voice::speech_stop_all,
            google_desk::desk_open,
            widget_host::markets_watch,
            widget_host::widget_command,
            markets::markets_connect,
            markets::markets_status,
            photos::photos_read,
            photos::photos_set_favorite,
            mac_shortcuts::mac_shortcuts_list,
            mac_shortcuts::mac_shortcut_run,
            spotify_queue::spotify_connect,
            spotify_queue::spotify_queue,
            spotify_queue::spotify_playlists,
            connections::set_secret, connections::set_certificate, connections::certificate_info, connections::set_snmp_usm, connections::snmp_usm_info,
            connections::source_read,
            handoff::handoff_credential,
            leap::pairing::leap_pair, leap::pairing::leap_pair_cancel, leap::pairing::leap_paired, leap::discover::leap_discover,
            pairing::device_pair, pairing::device_pair_cancel, pairing::device_paired, pairing::device_find, bonjour::discovered_devices,
            connections::widget_source_read,
            open_settings,
            display_info,
            set_edge_output,
            open_system_pane,
            desktop_pins::desktop_pins, desktop_pins::desktop_pin_save, desktop_pins::desktop_pin_remove, desktop_pins::desktop_pin_reset, desktop_pins::desktop_pin_move, desktop_pins::desktop_pin_orphaned, desktop_pins::desktop_window_aspect, desktop_pins::desktop_window_drag,
            desktop_pins::desktop_window_abilities,
            desktop_pins::desktop_window_nudge,
            desktop_pins::desktop_window_resize,
        ])
        .setup(|app| {
            let _ = APP.set(app.handle().clone());
            general::init(app.handle())?;
            desktop_pins::init(app.handle());
            desktop_pins::start();
            package_store::init(app.handle())?;
            voice::init(app.handle())?;
            marketplace::start_checks(app.handle().clone());
            widget_host::reap_idle(app.handle().clone());
            package_connector::reap_idle(app.handle().clone());

            // Example: start sampling CPU / memory / network for system_snapshot.

            // Menu bar app: no Dock icon, waits for the Edge. Remove these
            // lines if you'd rather have a regular Dock app.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            if tray::OPEN_AT_LOGIN_BY_DEFAULT {
                tray::default_open_at_login(app.handle());
            }
            tray::build(app.handle())?;
            #[cfg(windows)]
            tray::show_beside_clock();
            updater::start(app.handle().clone());

            sync_touch(app.handle());
            sync_dock_lock(false);
            dock_lock::start();
            // Touches go straight into the page. The mouse never moves.
            let handle = app.handle().clone();
            touch::start(move |ev| {
                let Some(win) = handle.get_webview_window("main") else {
                    return;
                };
                let (kind, x, y) = match ev {
                    touch::TouchEvent::Down(x, y) => ("down", x, y),
                    touch::TouchEvent::Move(x, y) => ("move", x, y),
                    touch::TouchEvent::Up(x, y) => ("up", x, y),
                };
                let _ = win.eval(format!(
                    "window.__edgeTouch&&window.__edgeTouch('{kind}',{x:.1},{y:.1})"
                ));
            });

            let enabled=output_file(app.handle()).is_ok_and(|p|p.exists());
            let edge=touch::edge_rect();
            if enabled {
                ensure_main(app.handle())?;
                show_on_edge(app.handle());
            }
            if !enabled || edge.is_none(){show_settings(app.handle().clone())?;}
            tray::set_status(if !enabled {"Edge off"} else if edge.is_some() {"On the Edge"}else{"Waiting for the Edge"});

            edge_power::refresh();
            helpers::start();

            // Follow the Edge when it's plugged in, unplugged or rearranged, and
            // put the window back fullscreen if something knocked it out.
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                let mut last = edge;
                for tick in 1u64.. {
                    std::thread::sleep(Duration::from_secs(3));
                    edge_power::follow_clock(tick % 10 == 0);
                    if tick % 10 == 0 {
                        edge_power::refresh_if_dark();
                    }
                    let Some(win) = handle.get_webview_window("main") else {
                        last=None; continue;
                    };
                    let now = touch::edge_rect();
                    // Hidden on purpose while Windows' touch setup is open.
                    let aside = STEPPED_ASIDE.load(std::sync::atomic::Ordering::Relaxed);
                    let knocked_out = !aside && now.is_some_and(|r| !on_edge(&win, r));
                    if now != last || knocked_out {
                        if now != last {
                            log(if now.is_some() {
                                "window: Edge connected; showing"
                            } else {
                                "window: Edge unplugged; hiding"
                            });
                            tray::set_status(if now.is_some() {
                                "On the Edge"
                            } else {
                                "Waiting for the Edge"
                            });
                            edge_power::refresh();
                        }
                        let _ = handle.run_on_main_thread(move || place(&win, now));
                        last = now;
                    }
                }
            });
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building Campo-Deck")
        .run(|app, event| {
            // macOS: opening Dashledge again from Finder, Launchpad or Spotlight while it
            // runs, as the way back when its menu bar icon is hidden.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                let _ = show_settings(app.clone());
            }
            #[cfg(not(target_os = "macos"))]
            let _ = app;
            if matches!(event, tauri::RunEvent::Exit) {
                edge_power::restore();
                helpers::stop();
                widget_host::shutdown();
                package_connector::shutdown();
            }
        });
}

#[cfg(test)]
mod system_pane_tests {
    use super::{covers, system_pane_url};

    #[test]
    fn the_window_is_on_the_edge_only_when_shown_full_screen_there() {
        assert!(covers(true, true, Some((2560, 0)), (2560, 0)));
        assert!(!covers(true, true, Some((0, 0)), (2560, 0)), "full screen on another display");
        assert!(!covers(true, false, Some((2560, 0)), (2560, 0)), "knocked out of full screen");
        assert!(!covers(false, true, Some((2560, 0)), (2560, 0)), "hidden or minimized");
        assert!(!covers(true, true, None, (2560, 0)), "no display reported");
    }

    #[test]
    fn system_settings_panes_open_only_on_the_mac() {
        if cfg!(target_os = "macos") {
            assert!(system_pane_url("displays").unwrap().contains("Displays-Settings"));
            assert!(system_pane_url("../").is_err());
        } else {
            for pane in ["displays", "desktopDock", "../"] {
                assert_eq!(system_pane_url(pane).unwrap_err(), "System Settings is on the Mac.", "{pane}");
            }
        }
    }
}

#[cfg(test)]
mod log_path_tests {
    /// The Mac keeps its log in ~/Library/Logs; Windows and Linux use the app's own logs
    /// folder in the local data folder, never the roaming one or a Mac path.
    #[test]
    fn the_log_file_is_in_this_systems_place() {
        let path = super::log_path();
        assert!(path.ends_with("edge-workbench.log"));
        #[cfg(target_os = "macos")]
        assert_eq!(path, dirs::home_dir().unwrap().join("Library/Logs/edge-workbench.log"));
        #[cfg(not(target_os = "macos"))]
        {
            assert!(!path.to_string_lossy().contains("Library/Logs"));
            let local = dirs::data_local_dir().unwrap();
            assert_eq!(path, local.join("dev.edgeworkbench.desktop").join("logs").join("edge-workbench.log"));
        }
    }
}
