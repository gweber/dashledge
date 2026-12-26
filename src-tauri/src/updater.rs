//! One update check per app launch, then daily while the menu bar app is running.
//! The automatic check never installs: it opens the update dialog (`ui/update.html`) with
//! what's new, and the user chooses to install now, later or skip that version.
//! "Check for updates" in Settings is already the user's choice, so it installs directly.
//! Settings and the dialog poll `update_status` to show how far a download has got.
use serde::{Deserialize, Serialize};
use serde_json::Value;
#[cfg(target_os = "macos")]
use std::{
    io::{BufRead, BufReader, Read},
    process::{Command, Stdio},
};
use std::{
    path::PathBuf,
    sync::{LazyLock, Mutex, OnceLock},
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

static RUNNING: Mutex<()> = Mutex::new(());
static STATUS: LazyLock<Mutex<Status>> = LazyLock::new(|| Mutex::new(Status::default()));
static OFFER: Mutex<Option<Offer>> = Mutex::new(None);
static APP: OnceLock<AppHandle> = OnceLock::new();
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const RETRY: Duration = Duration::from_secs(10 * 60);
const DIALOG: &str = "update";
/// What the dialog lists: at most this many releases, each note cut to this many characters.
const MAX_RELEASES: usize = 20;
const MAX_NOTES: usize = 6000;

/// `state` is one of idle, checking, current, available, off, downloading, verifying,
/// installing or failed. `progress` runs from 0 to 1 while the archive downloads.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    state: &'static str,
    message: String,
    progress: Option<f64>,
}

impl Default for Status {
    fn default() -> Self {
        Self::new("idle", "")
    }
}

impl Status {
    fn new(state: &'static str, message: &str) -> Self {
        Self {
            state,
            message: message.to_owned(),
            progress: None,
        }
    }
}

fn set(status: Status) {
    *STATUS.lock().unwrap() = status;
}

#[tauri::command]
pub fn update_status() -> Status {
    STATUS.lock().unwrap().clone()
}

fn megabytes(bytes: u64) -> String {
    format!("{:.0} MB", bytes as f64 / 1_000_000.0)
}

/// Turns one progress line into the status Settings shows. The Mac's updater helper prints
/// these lines; `self_update` reports the same ones on Windows and Linux.
fn helper_line(line: &str, version: &str, size: u64) -> Option<Status> {
    let mut words = line.split_whitespace();
    match (words.next()?, words.next()) {
        ("download", Some(bytes)) => {
            let bytes: u64 = bytes.parse().ok()?;
            let mut status = Status::new("downloading", &format!("Downloading Campo-Deck {version}…"));
            if size > 0 {
                let done = bytes.min(size);
                status.progress = Some(done as f64 / size as f64);
                status.message = format!(
                    "Downloading Campo-Deck {version}… {} of {}",
                    megabytes(done),
                    megabytes(size)
                );
            }
            Some(status)
        }
        ("verify", None) => Some(Status::new("verifying", &format!("Verifying Campo-Deck {version}…"))),
        ("install", None) => Some(Status::new(
            "installing",
            &format!("Installing Campo-Deck {version}. Campo-Deck will quit and reopen."),
        )),
        ("install-package", None) => Some(Status::new(
            "installing",
            &format!("Installing Campo-Deck {version}. Enter your password when your system asks, then Campo-Deck reopens."),
        )),
        _ => None,
    }
}

/// The update the dialog offers: the newest release, and the notes of every release since
/// the installed one, newest first.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Offer {
    current: String,
    version: String,
    size: u64,
    /// How the update installs: `replace`, `package` or `page` ([`method`]).
    method: &'static str,
    #[serde(skip)]
    asset: String,
    releases: Vec<Release>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Release {
    version: String,
    date: String,
    notes: String,
}

/// Turns GitHub's release list into the releases newer than `current`, up to `latest`.
/// Drafts, prereleases and unparseable tags are left out.
fn releases_between(list: &Value, current: &semver::Version, latest: &semver::Version) -> Vec<Release> {
    let mut found: Vec<(semver::Version, Release)> = list
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["draft"] != true && r["prerelease"] != true)
        .filter_map(|r| {
            let tag = r["tag_name"].as_str()?;
            let version = semver::Version::parse(tag.strip_prefix('v').unwrap_or(tag)).ok()?;
            if version <= *current || version > *latest {
                return None;
            }
            let notes: String = r["body"].as_str().unwrap_or("").chars().take(MAX_NOTES).collect();
            let date: String = r["published_at"].as_str().unwrap_or("").chars().take(10).collect();
            Some((version.clone(), Release { version: version.to_string(), date, notes }))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(MAX_RELEASES).map(|(_, r)| r).collect()
}

/// Release notes are a nicety: if GitHub won't give them, the dialog still offers the update.
async fn release_notes(latest: &semver::Version) -> Vec<Release> {
    let fetch = async {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .user_agent("Dashledge")
            .build()
            .ok()?;
        let list: Value = client
            .get(format!(
                "https://api.github.com/repos/dgruhin-hrizn/dashledge/releases?per_page={MAX_RELEASES}"
            ))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()?;
        Some(releases_between(&list, &crate::general::current_version(), latest))
    };
    fetch.await.unwrap_or_default()
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Choices {
    /// The version the user chose to skip. The dialog doesn't offer it again; a newer one, or
    /// "Check for updates" in Settings, still does.
    skipped: Option<String>,
}

fn choices_file() -> Option<PathBuf> {
    Some(APP.get()?.path().app_local_data_dir().ok()?.join("update.json"))
}

/// A missing or unreadable file means nothing is skipped.
fn skipped() -> Option<String> {
    let data = std::fs::read(choices_file()?).ok()?;
    serde_json::from_slice::<Choices>(&data).ok()?.skipped
}

fn skip(version: &str) -> Result<(), String> {
    let file = choices_file().ok_or("Could not find Campo-Deck's settings folder.")?;
    crate::general::persist_json(&file, &Choices { skipped: Some(version.to_owned()) })
}

/// Whether the automatic check should open the dialog for `version`.
fn should_offer(version: &str, skipped: Option<&str>) -> bool {
    skipped != Some(version)
}

/// Opens the dialog, or brings it forward if it is already open, centred on the Mac's main
/// display: never on the Edge.
fn open_dialog() {
    let Some(app) = APP.get().cloned() else {
        return;
    };
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let win = match handle.get_webview_window(DIALOG) {
            Some(win) => win,
            None => match WebviewWindowBuilder::new(&handle, DIALOG, WebviewUrl::App("update.html".into()))
                .title("Campo-Deck Update")
                .inner_size(560., 600.)
                .resizable(false)
                .minimizable(false)
                .maximizable(false)
                .visible(false)
                .build()
            {
                Ok(win) => {
                    if let (Ok(Some(screen)), Ok(size)) = (handle.primary_monitor(), win.outer_size()) {
                        let (origin, area) = (screen.position(), screen.size());
                        let _ = win.set_position(PhysicalPosition::new(
                            origin.x + (area.width as i32 - size.width as i32).max(0) / 2,
                            origin.y + (area.height as i32 - size.height as i32).max(0) / 3,
                        ));
                    }
                    win
                }
                Err(e) => {
                    crate::log(&format!("update: could not open the update dialog: {e}"));
                    return;
                }
            },
        };
        let _ = win.show();
        let _ = win.set_focus();
    });
}

/// How this copy installs an update: `replace` (the Mac, Windows and the AppImage put the
/// new version in place and reopen it), `package` (a .deb or .rpm, through the system's
/// package manager and the user's password) or `page` (the release page opens).
#[tauri::command]
pub fn update_method() -> &'static str {
    method()
}

fn method() -> &'static str {
    if cfg!(target_os = "macos") {
        return "replace";
    }
    static METHOD: OnceLock<&'static str> = OnceLock::new();
    METHOD.get_or_init(|| crate::self_update::Install::detect().method())
}

#[cfg_attr(target_os = "macos", allow(dead_code))]
pub(crate) fn app() -> Option<AppHandle> {
    APP.get().cloned()
}

/// Off the Mac, `self_update` downloads, verifies and installs `asset`, then reopens
/// Dashledge. A copy it can't update opens the release page instead.
#[cfg(not(target_os = "macos"))]
fn install(version: &str, asset: &str, size: u64) -> Result<(), String> {
    let version = semver::Version::parse(version).map_err(|_| "Unrecognized release version.")?;
    let tag = format!("v{version}");
    let kind = crate::self_update::Install::detect();
    if kind.method() == "page" || asset.is_empty() {
        crate::open_link::open(&format!("https://github.com/dgruhin-hrizn/dashledge/releases/tag/{tag}"))?;
        set(Status::new("available", &format!("Download Campo-Deck {version} from the page that opened, then install it.")));
        return Ok(());
    }
    let shown = version.to_string();
    let report = |line: &str| {
        if let Some(status) = helper_line(line, &shown, size) {
            set(status);
        }
    };
    crate::self_update::install(&kind, &tag, asset, size, &report)
}

/// Downloads, verifies and installs `version` with the updater helper, which quits Dashledge
/// and opens the new one. Call it holding `RUNNING`.
#[cfg(target_os = "macos")]
fn install(version: &str, _asset: &str, size: u64) -> Result<(), String> {
    let helper = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .ok_or("Missing app executable directory.")?
        .join("../Helpers/DashledgeUpdater");
    set(helper_line("download 0", version, size).unwrap());
    let mut child = Command::new(helper)
        .args(["--update", version])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Could not launch the updater: {e}"))?;
    let mut stderr = child.stderr.take().ok_or("Missing updater output.")?;
    let errors = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stderr.read_to_string(&mut text);
        text
    });
    let stdout = child.stdout.take().ok_or("Missing updater output.")?;
    for line in BufReader::new(stdout).lines().map_while(Result::ok) {
        if let Some(status) = helper_line(&line, version, size) {
            set(status);
        }
    }
    let exit = child.wait().map_err(|e| e.to_string())?;
    let errors = errors.join().unwrap_or_default();
    if !exit.success() {
        return Err(errors.trim().to_owned());
    }
    Ok(())
}

fn failed(error: String) -> String {
    crate::log(&format!("update: {error}"));
    set(Status::new("failed", &format!("Update failed. {error}")));
    error
}

/// `automatic` is the launch and daily check: it offers the update in the dialog.
/// Otherwise Settings asked, and the update installs right away.
/// Returns whether the check got an answer.
fn check(automatic: bool) -> bool {
    let Ok(_guard) = RUNNING.try_lock() else {
        return true;
    };
    set(Status::new("checking", "Checking for updates…"));
    let result = (|| -> Result<(), String> {
        let release = tauri::async_runtime::block_on(crate::general::check_release())?;
        let message = release["message"].as_str().unwrap_or("No update available.");
        if release["available"] != true {
            let state = if release["current"] == true { "current" } else { "idle" };
            set(Status::new(state, message));
            return Ok(());
        }
        let tag = release["tag"].as_str().ok_or("Missing release tag.")?;
        let version = tag
            .strip_prefix('v')
            .ok_or("Expected a versioned release tag.")?;
        let size = release["size"].as_u64().unwrap_or(0);
        let asset = release["asset"].as_str().unwrap_or_default().to_owned();
        if !automatic {
            return install(version, &asset, size);
        }
        set(Status::new("available", message));
        if !should_offer(version, skipped().as_deref()) {
            return Ok(());
        }
        let latest = semver::Version::parse(version).map_err(|_| "Unrecognized release version.")?;
        let mut releases = tauri::async_runtime::block_on(release_notes(&latest));
        if releases.is_empty() {
            releases.push(Release { version: version.to_owned(), date: String::new(), notes: String::new() });
        }
        *OFFER.lock().unwrap() = Some(Offer {
            current: crate::general::current_version().to_string(),
            version: version.to_owned(),
            size,
            method: method(),
            asset,
            releases,
        });
        open_dialog();
        Ok(())
    })();
    if let Err(error) = result {
        failed(error);
        return false;
    }
    true
}

/// What the dialog shows. Only the update dialog may ask.
#[tauri::command]
pub fn update_offer(window: WebviewWindow) -> Result<Option<Offer>, String> {
    if window.label() != DIALOG {
        return Err("Only the update dialog can ask for this.".into());
    }
    Ok(OFFER.lock().unwrap().clone())
}

/// The user's answer in the dialog: `install` now, `later` (the next daily check asks again),
/// or `skip` this version.
#[tauri::command]
pub async fn update_choice(window: WebviewWindow, choice: String) -> Result<(), String> {
    if window.label() != DIALOG {
        return Err("Only the update dialog can answer it.".into());
    }
    if choice == "later" {
        return window.close().map_err(|e| e.to_string());
    }
    let offer = OFFER.lock().unwrap().clone().ok_or("No update is waiting.")?;
    match choice.as_str() {
        "install" => {
            let installed = tauri::async_runtime::spawn_blocking(move || {
                let Ok(_guard) = RUNNING.try_lock() else {
                    return Err("Campo-Deck is already checking for or installing an update.".to_owned());
                };
                install(&offer.version, &offer.asset, offer.size).map_err(failed)
            })
            .await
            .map_err(|e| e.to_string())?;
            // Where the download page opened instead, the dialog has nothing left to do.
            if installed.is_ok() && offer.method == "page" {
                let _ = window.close();
            }
            installed
        }
        "skip" => {
            skip(&offer.version)?;
            window.close().map_err(|e| e.to_string())
        }
        _ => Err("Unknown update choice.".into()),
    }
}

#[tauri::command]
pub async fn check_and_install(window: WebviewWindow) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to install an update.".into());
    }
    tauri::async_runtime::spawn_blocking(|| check(false))
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// A day after a check that got an answer, sooner after one that didn't: at login the
/// network is often not up yet.
fn due(last: Option<(SystemTime, bool)>, now: SystemTime) -> bool {
    last.is_none_or(|(then, answered)| {
        now.duration_since(then)
            .map_or(true, |elapsed| elapsed >= if answered { DAY } else { RETRY })
    })
}

pub fn start(app: AppHandle) {
    let _ = APP.set(app);
    std::thread::spawn(move || {
        let mut last = None;
        loop {
            if crate::general::general_settings().auto_updates {
                let now = SystemTime::now();
                if due(last, now) {
                    last = Some((now, check(true)));
                }
            } else {
                last = None;
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> semver::Version {
        semver::Version::parse(text).unwrap()
    }

    #[test]
    fn lists_every_release_since_the_installed_one_newest_first() {
        let list = serde_json::json!([
            {"tag_name": "v0.27.0", "body": "* feat: newer than offered", "published_at": "2026-12-03T00:00:00Z"},
            {"tag_name": "v0.24.0", "body": "* fix: b", "published_at": "2026-12-01T01:23:50Z"},
            {"tag_name": "v0.26.0", "body": "* feat: a", "published_at": "2026-12-01T14:12:49Z"},
            {"tag_name": "v0.25.1", "body": "draft", "draft": true},
            {"tag_name": "v0.25.2-beta.1", "body": "pre", "prerelease": true},
            {"tag_name": "nightly", "body": "no version"},
            {"tag_name": "v0.23.0", "body": "installed"},
        ]);
        let found = releases_between(&list, &v("0.23.0"), &v("0.26.0"));
        let versions: Vec<_> = found.iter().map(|r| r.version.as_str()).collect();
        assert_eq!(versions, ["0.26.0", "0.24.0"]);
        assert_eq!(found[0].date, "2026-12-01");
        assert_eq!(found[0].notes, "* feat: a");
    }

    #[test]
    fn release_notes_have_limits() {
        let long: Vec<_> = (0..40)
            .map(|i| serde_json::json!({"tag_name": format!("v1.{i}.0"), "body": "é".repeat(MAX_NOTES * 2)}))
            .collect();
        let found = releases_between(&Value::Array(long), &v("0.1.0"), &v("9.0.0"));
        assert_eq!(found.len(), MAX_RELEASES);
        assert_eq!(found[0].version, "1.39.0");
        assert!(found.iter().all(|r| r.notes.chars().count() == MAX_NOTES));
        assert!(releases_between(&serde_json::json!({"message": "rate limited"}), &v("0.1.0"), &v("1.0.0")).is_empty());
    }

    #[test]
    fn a_skipped_version_is_not_offered_again_but_a_newer_one_is() {
        assert!(should_offer("0.27.0", None));
        assert!(!should_offer("0.27.0", Some("0.27.0")));
        assert!(should_offer("0.28.0", Some("0.27.0")));
        assert_eq!(serde_json::from_str::<Choices>("{}").unwrap().skipped, None, "an empty file skips nothing");
    }
    #[test]
    fn checks_on_launch_then_daily_and_after_a_missed_day() {
        let launch = SystemTime::UNIX_EPOCH + DAY;
        assert!(due(None, launch));
        assert!(!due(Some((launch, true)), launch + DAY - Duration::from_secs(1)));
        assert!(due(Some((launch, true)), launch + DAY));
        assert!(due(Some((launch, true)), launch + DAY * 3));
        // Without an answer, it asks again after ten minutes.
        assert!(!due(Some((launch, false)), launch + RETRY - Duration::from_secs(1)));
        assert!(due(Some((launch, false)), launch + RETRY));
    }

    #[test]
    fn helper_lines_become_download_progress_and_phases() {
        let half = helper_line("download 24000000", "1.2.3", 48_000_000).unwrap();
        assert_eq!(half.state, "downloading");
        assert_eq!(half.progress, Some(0.5));
        assert_eq!(half.message, "Downloading Campo-Deck 1.2.3… 24 MB of 48 MB");
        let over = helper_line("download 60000000", "1.2.3", 48_000_000).unwrap();
        assert_eq!(over.progress, Some(1.0), "a longer download than the release said never passes 100%");
        let unknown = helper_line("download 5", "1.2.3", 0).unwrap();
        assert_eq!(unknown.progress, None, "without a size the bar stays indeterminate");
        assert_eq!(helper_line("verify", "1.2.3", 1).unwrap().state, "verifying");
        assert_eq!(helper_line("install", "1.2.3", 1).unwrap().state, "installing");
        for odd in ["", "download", "download lots", "Installed and opened /Applications/Dashledge.app", "verify now"] {
            assert_eq!(helper_line(odd, "1.2.3", 1), None, "{odd:?} is ignored");
        }
    }
}
