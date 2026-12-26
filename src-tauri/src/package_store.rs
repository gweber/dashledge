//! Widget packages on disk.
//!
//! Bundled packages ship with the app under `widgets/packages/<id>/`. Installed API
//! version 2 packages are extracted to `<app_data>/packages/<id>/`. Both are described
//! by a `widget.json` that `package_manifest` validates; installed packages may not
//! declare a collector.
//!
//! For package authors, Studio can also load an unpacked folder. It is checked
//! like an installed package but served from where it is, and a watcher reloads its
//! views and connector when its files change.
use crate::package_manifest::{self, Manifest, Origin, Tier};
use serde::Serialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    collections::HashMap,
    hash::{Hash, Hasher},
    sync::{Mutex, OnceLock},
    time::Duration,
};
use tauri::Manager;

pub use dashledge_package_core::archive::{check, extract, icon_data, read_folder, Files, MAX_PACKAGE};
use dashledge_package_core::grants;
use dashledge_package_core::languages::{self, Languages};
use dashledge_package_core::setup::Form;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackageInfo {
    #[serde(flatten)]
    pub manifest: Manifest,
    pub origin: &'static str,
    pub tier: Tier,
    pub icon_data: Option<String>,
    /// The folder an unpacked package is loaded from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Why this installed version doesn't run: the Marketplace pulled it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disabled: Option<String>,
    /// The connection form for each connection type, as Settings draws it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub connection_forms: Vec<Form>,
    /// The manifest's texts in other languages (`languages.json`), for the UI to pick from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub languages: Option<Languages>,
}

fn forms(manifest: &Manifest) -> Vec<Form> {
    manifest.sources.as_ref().map(|s| s.forms()).unwrap_or_default()
}

/// `check`, plus the package's `platforms` and `minAppVersion` against this build. Listing
/// what is already installed skips the version, so an app downgrade never hides a package
/// silently; it leaves out a package for another system (see `listing`).
pub fn check_for_this_app(raw: &Value, files: &Files) -> Result<Manifest, String> {
    let manifest = check(raw, files)?;
    manifest.runs_on(env!("CARGO_PKG_VERSION"), std::env::consts::OS)?;
    Ok(manifest)
}

fn info(manifest: Manifest, origin: Origin, dir: &Path) -> PackageInfo {
    let icon_data = fs::read(dir.join(&manifest.icon)).ok().and_then(|b| icon_data(&manifest.icon, &b));
    PackageInfo {
        tier: manifest.tier(),
        origin: if origin == Origin::Bundled { "bundled" } else { "installed" },
        icon_data,
        connection_forms: forms(&manifest),
        languages: fs::read(dir.join(languages::FILE)).ok().and_then(|b| languages::read(&b).ok().flatten()),
        manifest,
        path: None,
        disabled: None,
    }
}

/// Check an unpacked folder and describe it as a package served from that folder.
pub fn unpacked_info(dir: &Path) -> Result<PackageInfo, String> {
    let (raw, files) = read_folder(dir)?;
    let manifest = check_for_this_app(&raw, &files)?;
    let mut package = info(manifest, Origin::Installed, dir);
    package.origin = "unpacked";
    package.path = Some(dir.to_string_lossy().into_owned());
    Ok(package)
}

/// Write a checked package to `root/<id>`, replacing any earlier version in one rename.
pub fn install_files(root: &Path, manifest: &Manifest, files: &Files) -> Result<(), String> {
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let staging = tempfile::Builder::new().prefix(".staging-").tempdir_in(root).map_err(|e| e.to_string())?;
    for (relative, data) in files {
        let path = staging.path().join(relative);
        fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::write(&path, data).map_err(|e| e.to_string())?;
    }
    let target = root.join(&manifest.id);
    let previous = root.join(format!(".old-{}", manifest.id));
    let _ = fs::remove_dir_all(&previous);
    if target.exists() {
        fs::rename(&target, &previous).map_err(|e| e.to_string())?;
    }
    let staged = staging.keep();
    if let Err(e) = fs::rename(&staged, &target) {
        let _ = fs::remove_dir_all(&staged);
        if previous.exists() {
            let _ = fs::rename(&previous, &target);
        }
        return Err(e.to_string());
    }
    let _ = fs::remove_dir_all(&previous);
    Ok(())
}

/// Every valid package under `root`. Invalid folders are skipped, so one broken
/// package can't hide the others.
pub fn read_root(root: &Path, origin: Origin) -> Vec<PackageInfo> {
    let Ok(entries) = fs::read_dir(root) else { return Vec::new() };
    let mut out: Vec<_> = entries
        .flatten()
        .filter(|e| !e.file_name().to_string_lossy().starts_with(['.', '_']))
        .filter_map(|entry| {
            let dir = entry.path();
            let raw: Value = serde_json::from_slice(&fs::read(dir.join("widget.json")).ok()?).ok()?;
            let manifest = package_manifest::validate(&raw, origin).ok()?;
            (dir.file_name()?.to_str()? == manifest.id).then(|| info(manifest, origin, &dir))
        })
        .collect();
    out.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id));
    out
}

pub fn installed_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("packages"))
}

pub fn bundled_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let resources = app.path().resource_dir().map_err(|e| e.to_string())?.join("widgets/packages");
    if resources.is_dir() {
        return Ok(resources);
    }
    #[cfg(debug_assertions)]
    return Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/packages"));
    #[cfg(not(debug_assertions))]
    Ok(resources)
}

static ROOTS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
static CACHE: Mutex<Option<Vec<(PackageInfo, PathBuf)>>> = Mutex::new(None);
/// Folders loaded as unpacked packages, kept in `<app_data>/packages-unpacked.json`.
static UNPACKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static UNPACKED_FILE: OnceLock<PathBuf> = OnceLock::new();
/// Bumped when an unpacked package's files change, so open views and connectors reload.
static REVISIONS: Mutex<Option<HashMap<String, u64>>> = Mutex::new(None);

/// Remember where packages live. Called once at startup.
pub fn init(app: &tauri::AppHandle) -> Result<(), String> {
    let _ = ROOTS.set((bundled_root(app)?, installed_root(app)?));
    let file = app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("packages-unpacked.json");
    let saved: Vec<PathBuf> = fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    *UNPACKED.lock().unwrap() = saved;
    let _ = UNPACKED_FILE.set(file);
    refresh();
    std::thread::spawn(watch_unpacked);
    Ok(())
}

fn save_unpacked(paths: &[PathBuf]) -> Result<(), String> {
    write_unpacked(UNPACKED_FILE.get().ok_or("Packages aren’t ready yet.")?, paths)
}

fn write_unpacked(file: &Path, paths: &[PathBuf]) -> Result<(), String> {
    fs::write(file, serde_json::to_vec_pretty(paths).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
}

/// The ID a folder's widget.json declares, whether or not the rest of it checks out.
fn declared_id(dir: &Path) -> Option<String> {
    fs::read(dir.join("widget.json")).ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|raw| raw["id"].as_str().map(str::to_owned))
}

/// How many times an unpacked package has changed since launch; 0 for other packages.
pub fn revision(id: &str) -> u64 {
    REVISIONS.lock().unwrap().as_ref().and_then(|r| r.get(id).copied()).unwrap_or(0)
}

fn bump(id: &str) {
    *REVISIONS.lock().unwrap().get_or_insert_with(HashMap::new).entry(id.to_string()).or_insert(0) += 1;
}

/// A cheap summary of a folder's files: names, sizes and modification times.
fn fingerprint(dir: &Path) -> u64 {
    fn walk(dir: &Path, hasher: &mut std::collections::hash_map::DefaultHasher, depth: usize) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') || name == "node_modules" {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(entry.path()) else { continue };
            name.hash(hasher);
            if meta.is_dir() && depth < 8 {
                walk(&entry.path(), hasher, depth + 1);
            } else {
                meta.len().hash(hasher);
                meta.modified().ok().hash(hasher);
            }
        }
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    walk(dir, &mut hasher, 0);
    hasher.finish()
}

/// Poll unpacked folders once a second. A change refreshes the package listing and
/// bumps the package's revision; the dashboard then reopens its views and connector.
fn watch_unpacked() {
    let mut seen: HashMap<PathBuf, u64> = HashMap::new();
    loop {
        std::thread::sleep(Duration::from_secs(1));
        let paths = UNPACKED.lock().unwrap().clone();
        seen.retain(|path, _| paths.contains(path));
        for path in paths {
            let now = fingerprint(&path);
            if seen.insert(path.clone(), now).is_some_and(|before| before != now) {
                refresh();
                if let Some(id) = declared_id(&path) {
                    bump(&id);
                }
            }
        }
    }
}

/// Forget the cached listing after an install or removal.
pub fn refresh() {
    *CACHE.lock().unwrap() = None;
}

/// Every package with its folder: bundled first, then installed ones whose ID no
/// bundled package uses, so an installed package can never replace a built-in widget.
pub fn all() -> Vec<(PackageInfo, PathBuf)> {
    let mut cache = CACHE.lock().unwrap();
    if let Some(list) = &*cache {
        return list.clone();
    }
    let Some((bundled, installed)) = roots() else { return Vec::new() };
    let unpacked = UNPACKED.lock().unwrap().clone();
    let list = listing(&bundled, &unpacked, installed.as_deref());
    *cache = Some(list.clone());
    list
}

/// Where bundled and installed packages live.
fn roots() -> Option<(PathBuf, Option<PathBuf>)> {
    match ROOTS.get() {
        Some((b, i)) => Some((b.clone(), Some(i.clone()))),
        // Tests and other code running without the app read the project's packages.
        #[cfg(debug_assertions)]
        None => Some((Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/packages"), None)),
        #[cfg(not(debug_assertions))]
        None => None,
    }
}

/// The packages in these places, in the order that decides which one an ID means.
///
/// Bundled and installed packages whose `platforms` leave out this system aren't listed,
/// so a Mac-only widget never reaches the catalog elsewhere. Unpacked folders go through
/// `check_for_this_app`, which tells the author why.
fn listing(bundled: &Path, unpacked: &[PathBuf], installed: Option<&Path>) -> Vec<(PackageInfo, PathBuf)> {
    listing_on(bundled, unpacked, installed, std::env::consts::OS)
}

fn listing_on(bundled: &Path, unpacked: &[PathBuf], installed: Option<&Path>, os: &str) -> Vec<(PackageInfo, PathBuf)> {
    let mut list: Vec<_> = read_root(bundled, Origin::Bundled)
        .into_iter()
        .filter(|p| p.manifest.supports(os))
        .map(|p| { let dir = bundled.join(&p.manifest.id); (p, dir) })
        .collect();
    // An unpacked folder takes the place of an installed package with the same ID,
    // so an author can work on a new version of a widget that's already in use.
    for dir in unpacked {
        if let Ok(package) = unpacked_info(dir) {
            if !list.iter().any(|(p, _)| p.manifest.id == package.manifest.id) {
                list.push((package, dir.clone()));
            }
        }
    }
    if let Some(installed) = installed {
        let disabled = read_disabled(installed);
        for mut package in read_root(installed, Origin::Installed).into_iter().filter(|p| p.manifest.supports(os)) {
            if !list.iter().any(|(p, _)| p.manifest.id == package.manifest.id) {
                let dir = installed.join(&package.manifest.id);
                package.disabled = disabled_reason(&disabled, &package.manifest);
                list.push((package, dir));
            }
        }
    }
    list
}

/// An installed version the Marketplace pulled, kept in `<packages>/.disabled.json` by ID.
#[derive(Clone, Debug, Default, serde::Deserialize, Serialize, PartialEq)]
pub struct Disabled {
    pub version: String,
    pub reason: String,
}

pub fn disabled_path(root: &Path) -> PathBuf {
    root.join(".disabled.json")
}

pub fn read_disabled(root: &Path) -> BTreeMap<String, Disabled> {
    fs::read(disabled_path(root)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Record which installed versions are pulled, and reload the packages whose state changed.
pub fn write_disabled(root: &Path, disabled: &BTreeMap<String, Disabled>) -> Result<(), String> {
    let before = read_disabled(root);
    if &before == disabled {
        return Ok(());
    }
    fs::create_dir_all(root).map_err(|e| e.to_string())?;
    let tmp = root.join(".disabled.json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(disabled).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, disabled_path(root)).map_err(|e| e.to_string())?;
    refresh();
    for id in before.keys().chain(disabled.keys()) {
        if before.get(id) != disabled.get(id) {
            bump(id);
        }
    }
    Ok(())
}

/// A pulled entry applies only to the version it names; an update lifts it.
pub fn disabled_reason(disabled: &BTreeMap<String, Disabled>, manifest: &Manifest) -> Option<String> {
    disabled.get(&manifest.id).filter(|d| manifest.version.as_deref() == Some(d.version.as_str())).map(|d| d.reason.clone())
}

/// A package that may run: bundled, unpacked or installed, and not pulled.
pub fn lookup(id: &str) -> Option<(PackageInfo, PathBuf)> {
    lookup_any(id).filter(|(p, _)| p.disabled.is_none())
}

/// Any listed package with this ID, including a pulled one.
pub fn lookup_any(id: &str) -> Option<(PackageInfo, PathBuf)> {
    all().into_iter().find(|(p, _)| p.manifest.id == id)
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub fn is_bundled(id: &str) -> bool {
    lookup(id).is_some_and(|(p, _)| p.origin == "bundled")
}

/// Opens the help page a package's connection form links to. The page names only the
/// package and connection type; the URL comes from the validated manifest.
#[tauri::command]
pub fn open_setup_link(window: tauri::WebviewWindow, id: String, source_type: Option<String>) -> Result<(), String> {
    settings_only(&window)?;
    let (info, _) = lookup(&id).ok_or("That widget isn't installed.")?;
    let url = info.manifest.sources.as_ref().and_then(|s| s.setup_link(source_type.as_deref())).ok_or("This widget has no setup link.")?;
    if !url.starts_with("https://") {
        return Err("Setup links are https.".into());
    }
    crate::open_link::open(url)
}

pub(crate) fn settings_only(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings.".into());
    }
    Ok(())
}

fn raw_body<'a>(request: &'a tauri::ipc::Request<'_>) -> Result<&'a [u8], String> {
    match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => Ok(bytes),
        _ => Err("Send the package file’s bytes.".into()),
    }
}

/// Read a package ZIP without installing it. API version 1 packages return their
/// legacy manifest; version 2 packages return the checked manifest for the install sheet.
#[tauri::command]
pub fn inspect_widget_package(window: tauri::WebviewWindow, request: tauri::ipc::Request<'_>) -> Result<Value, String> {
    settings_only(&window)?;
    let bytes = raw_body(&request)?;
    let (raw, files) = extract(bytes)?;
    if raw.get("apiVersion").and_then(Value::as_u64) != Some(package_manifest::API_VERSION) {
        return crate::widget_package::unpack(bytes.to_vec());
    }
    let manifest = check_for_this_app(&raw, &files)?;
    sheet_info(manifest, &files, lookup_installed)
}

/// The installed or unpacked package with this ID, if any.
pub(crate) fn lookup_installed(id: &str) -> Option<Manifest> {
    lookup_any(id).filter(|(p, _)| p.origin != "bundled").map(|(p, _)| p.manifest)
}

/// What the install sheet shows for a checked package: its info, and `added`, the grants
/// it declares that the installed version with the same ID doesn't.
pub fn sheet_info(manifest: Manifest, files: &Files, installed: impl Fn(&str) -> Option<Manifest>) -> Result<Value, String> {
    let icon = icon_data(&manifest.icon, &files[&manifest.icon]).ok_or("The icon must be a PNG or SVG up to 256 KiB.")?;
    let added = installed(&manifest.id).map(|old| grants::added_grants(&old, &manifest));
    let mut value = serde_json::to_value(PackageInfo { tier: manifest.tier(), origin: "installed", icon_data: Some(icon), connection_forms: forms(&manifest), languages: files.get(languages::FILE).and_then(|b| languages::read(b).ok().flatten()), manifest, path: None, disabled: None })
        .map_err(|e| e.to_string())?;
    if let Some(added) = added {
        value["added"] = serde_json::to_value(added).map_err(|e| e.to_string())?;
    }
    Ok(value)
}

#[tauri::command]
pub fn install_widget_package(
    window: tauri::WebviewWindow,
    app: tauri::AppHandle,
    request: tauri::ipc::Request<'_>,
) -> Result<PackageInfo, String> {
    settings_only(&window)?;
    let info = install_bytes(&installed_root(&app)?, raw_body(&request)?)?;
    // A package installed from a file is no longer the Marketplace's version.
    crate::marketplace::forget(&app.path().app_local_data_dir().map_err(|e| e.to_string())?, &info.manifest.id)?;
    Ok(info)
}

/// Check a package ZIP and install it under `root`, replacing an earlier version.
/// Running views and connectors of that package reload. The Marketplace installs its
/// verified downloads through this too.
pub fn install_bytes(root: &Path, bytes: &[u8]) -> Result<PackageInfo, String> {
    let (raw, files) = extract(bytes)?;
    let manifest = check_for_this_app(&raw, &files)?;
    install_files(root, &manifest, &files)?;
    refresh();
    bump(&manifest.id);
    let dir = root.join(&manifest.id);
    Ok(info(manifest, Origin::Installed, &dir))
}

#[tauri::command]
pub fn list_packages() -> Vec<PackageInfo> {
    all().into_iter().map(|(p, _)| p).collect()
}

/// Load an unpacked package folder the author chooses. Studio never passes a
/// path itself: the folder comes from the system's folder picker.
#[tauri::command]
pub async fn choose_unpacked_package(window: tauri::WebviewWindow) -> Result<Option<PackageInfo>, String> {
    settings_only(&window)?;
    let Some(folder) = rfd::AsyncFileDialog::new().set_title("Choose a widget package folder").pick_folder().await else {
        return Ok(None);
    };
    let dir = folder.path().canonicalize().map_err(|e| e.to_string())?;
    let package = unpacked_info(&dir)?;
    if all().iter().any(|(p, _)| p.origin == "bundled" && p.manifest.id == package.manifest.id) {
        return Err("A built-in widget already uses this ID.".into());
    }
    let mut paths = UNPACKED.lock().unwrap().clone();
    paths.retain(|path| path != &dir && unpacked_info(path).map_or(true, |p| p.manifest.id != package.manifest.id));
    paths.push(dir);
    save_unpacked(&paths)?;
    *UNPACKED.lock().unwrap() = paths;
    refresh();
    bump(&package.manifest.id);
    Ok(Some(package))
}

/// Check an unpacked package again, for example after editing widget.json, and reload
/// its open views. Returns the error that keeps it from loading, if any.
#[tauri::command]
pub fn reload_unpacked_package(window: tauri::WebviewWindow, id: String) -> Result<PackageInfo, String> {
    settings_only(&window)?;
    let dir = unpacked_dir(&id).ok_or("This package isn’t loaded from a folder.")?;
    let package = unpacked_info(&dir)?;
    refresh();
    bump(&id);
    Ok(package)
}

/// The folder an unpacked package with this ID was loaded from. A folder whose
/// widget.json no longer validates still matches by the ID it declares.
fn unpacked_dir(id: &str) -> Option<PathBuf> {
    UNPACKED.lock().unwrap().iter().find(|dir| declared_id(dir).as_deref() == Some(id)).cloned()
}

/// A folder Studio loads from, and why it isn't running, if it isn't.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnpackedFolder {
    pub path: String,
    /// The ID its widget.json declares, if it can be read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Why Dashledge refused the folder. An installed copy with the same ID runs instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// An installed copy has the same ID, so it runs if this folder is removed.
    pub installed: bool,
}

/// Describe each saved folder: what it is and, when it's refused, why.
fn describe_unpacked(paths: &[PathBuf], bundled: &[String], installed: &[String]) -> Vec<UnpackedFolder> {
    paths.iter().map(|dir| {
        let path = dir.to_string_lossy().into_owned();
        let (id, title, error) = match unpacked_info(dir) {
            Ok(p) if bundled.contains(&p.manifest.id) => (Some(p.manifest.id), Some(p.manifest.title), Some("A built-in widget already uses this ID.".to_string())),
            Ok(p) => (Some(p.manifest.id), Some(p.manifest.title), None),
            Err(error) => (declared_id(dir), None, Some(error)),
        };
        let installed = id.as_ref().is_some_and(|id| installed.contains(id));
        UnpackedFolder { path, id, title, error, installed }
    }).collect()
}

/// The folders Studio loads packages from, with the reason any of them is refused, so a
/// folder that fails its checks says so instead of the installed copy showing silently.
#[tauri::command]
pub fn list_unpacked_packages(window: tauri::WebviewWindow) -> Result<Vec<UnpackedFolder>, String> {
    settings_only(&window)?;
    let bundled: Vec<String> = all().into_iter().filter(|(p, _)| p.origin == "bundled").map(|(p, _)| p.manifest.id).collect();
    let installed: Vec<String> = ROOTS.get().map(|(_, root)| read_root(root, Origin::Installed)).unwrap_or_default()
        .into_iter().map(|p| p.manifest.id).collect();
    let paths = UNPACKED.lock().unwrap().clone();
    Ok(describe_unpacked(&paths, &bundled, &installed))
}

/// The saved folders without `dir`. Only a folder already on the list can be removed.
fn without_unpacked(paths: &[PathBuf], dir: &Path) -> Result<Vec<PathBuf>, String> {
    if !paths.iter().any(|path| path == dir) {
        return Err("That folder isn’t loaded in Studio.".into());
    }
    Ok(paths.iter().filter(|path| path.as_path() != dir).cloned().collect())
}

/// What Studio needs after removing a folder: the ID it declared, and the package that
/// now answers to that ID, such as the installed copy, if there is one.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnpackedRemoval {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active: Option<PackageInfo>,
}

/// Stop loading a package from a folder Studio loaded. The folder on disk stays as it
/// is. The watcher stops on its next pass, and an installed copy with the same ID, if
/// any, runs again. Takes the folder's path from `list_unpacked_packages`, so a folder
/// whose widget.json no longer reads, or that's gone, can still be removed.
#[tauri::command]
pub fn remove_unpacked_package(window: tauri::WebviewWindow, path: String) -> Result<UnpackedRemoval, String> {
    settings_only(&window)?;
    let file = UNPACKED_FILE.get().ok_or("Packages aren’t ready yet.")?;
    let (bundled, installed) = roots().ok_or("Packages aren’t ready yet.")?;
    let removal = unlink_unpacked(file, &mut UNPACKED.lock().unwrap(), &PathBuf::from(path), &bundled, installed.as_deref())?;
    refresh();
    if let Some(id) = &removal.id {
        bump(id);
    }
    Ok(removal)
}

/// `remove_unpacked_package` without the app: drop `dir` from the saved folders and
/// `file`, then find the installed package that now answers to its ID. A bundled widget
/// never does, since a folder using a built-in ID was never loaded.
fn unlink_unpacked(file: &Path, saved: &mut Vec<PathBuf>, dir: &Path, bundled: &Path, installed: Option<&Path>) -> Result<UnpackedRemoval, String> {
    let paths = without_unpacked(saved, dir)?;
    let id = declared_id(dir);
    write_unpacked(file, &paths)?;
    *saved = paths;
    let active = id.as_deref().and_then(|id| {
        listing(bundled, saved, installed).into_iter().map(|(p, _)| p).find(|p| p.manifest.id == id && p.origin != "bundled")
    });
    Ok(UnpackedRemoval { id, active })
}

#[tauri::command]
pub fn remove_widget_package(window: tauri::WebviewWindow, app: tauri::AppHandle, id: String) -> Result<(), String> {
    settings_only(&window)?;
    // An unpacked package is only unlinked; its folder stays as it is. A refused folder
    // with this ID isn't what runs, so removing the installed copy removes that.
    if let Some(dir) = unpacked_dir(&id).filter(|_| lookup_any(&id).is_some_and(|(p, _)| p.origin == "unpacked")) {
        let mut paths = UNPACKED.lock().unwrap().clone();
        paths.retain(|path| path != &dir);
        save_unpacked(&paths)?;
        *UNPACKED.lock().unwrap() = paths;
        refresh();
        bump(&id);
        return Ok(());
    }
    let rest = id.strip_prefix("plugin.").unwrap_or("");
    if rest.is_empty() || !rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b)) || rest.contains("..") {
        return Err("Unknown package".into());
    }
    let result = match fs::remove_dir_all(installed_root(&app)?.join(&id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    };
    refresh();
    bump(&id);
    crate::package_media::forget(&app, &id);
    // Its music-service sign-ins go with it; a locked vault keeps them until it's opened.
    let _ = crate::vault::music_forget_all(&id);
    crate::package_playback::forget(&app, &id);
    crate::package_audio::forget(&app, &id);
    crate::marketplace::forget(&app.path().app_local_data_dir().map_err(|e| e.to_string())?, &id)?;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::{write::FileOptions, ZipWriter};

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x10\0\0\0\x10";

    fn manifest(extra: Value) -> String {
        let mut m = serde_json::json!({"apiVersion": 2, "id": "plugin.status", "title": "Status",
            "icon": "icon.png", "view": {"entry": "view/index.html"}});
        m.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
        m.to_string()
    }
    fn zip_of(entries: &[(&str, &[u8])], symlink: Option<&str>) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, bytes) in entries {
            zip.start_file(*name, FileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        if let Some(name) = symlink {
            zip.add_symlink(name, "/etc/passwd", FileOptions::default()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }
    fn good(prefix: &str) -> Vec<u8> {
        let m = manifest(serde_json::json!({}));
        zip_of(&[
            (&format!("{prefix}widget.json"), m.as_bytes()),
            (&format!("{prefix}icon.png"), PNG),
            (&format!("{prefix}view/index.html"), b"<!doctype html>"),
            (&format!("{prefix}LICENSE"), b"MIT"),
        ], None)
    }

    #[test]
    fn extracts_a_package_from_the_folder_holding_widget_json() {
        for prefix in ["", "status/"] {
            let (raw, files) = extract(&good(prefix)).unwrap();
            let manifest = check(&raw, &files).unwrap();
            assert_eq!(manifest.id, "plugin.status");
            assert_eq!(files.keys().collect::<Vec<_>>(), ["LICENSE", "icon.png", "view/index.html", "widget.json"]);
        }
    }

    #[test]
    fn refuses_traversal_links_strays_and_unexpected_files() {
        let m = manifest(serde_json::json!({}));
        let cases: Vec<(Vec<u8>, &str)> = vec![
            (zip_of(&[("widget.json", m.as_bytes()), ("../evil.js", b"x")], None), "outside"),
            (zip_of(&[("widget.json", m.as_bytes()), ("/etc/evil.js", b"x")], None), "outside"),
            (zip_of(&[("pkg/widget.json", m.as_bytes()), ("pkg/view/../../x.js", b"x")], None), "relative path"),
            (zip_of(&[("pkg/widget.json", m.as_bytes()), ("other/x.js", b"x")], None), "outside the folder"),
            (zip_of(&[("widget.json", m.as_bytes()), ("run.sh", b"x")], None), "file type"),
            (zip_of(&[("widget.json", m.as_bytes()), (".env", b"x")], None), "relative path"),
            (zip_of(&[("widget.json", m.as_bytes())], Some("view/link.js")), "link"),
            (zip_of(&[("a/widget.json", m.as_bytes()), ("b/widget.json", m.as_bytes())], None), "one widget.json"),
        ];
        for (bytes, expected) in cases {
            let error = extract(&bytes).unwrap_err();
            assert!(error.contains(expected), "{error} should mention {expected}");
        }
        assert!(extract(&vec![0; MAX_PACKAGE + 1]).unwrap_err().contains("8 MiB"));
    }

    #[test]
    fn checks_named_files_exist_and_installed_packages_have_no_collector() {
        let m = manifest(serde_json::json!({"connector": {"entry": "connector.js"}}));
        let bytes = zip_of(&[("widget.json", m.as_bytes()), ("icon.png", PNG), ("view/index.html", b"")], None);
        let (raw, files) = extract(&bytes).unwrap();
        assert!(check(&raw, &files).unwrap_err().contains("connector.js"));
        let m = manifest(serde_json::json!({"collector": {"entry": "c.mjs", "outputs": ["snapshot.js"]}}));
        let bytes = zip_of(&[("widget.json", m.as_bytes()), ("icon.png", PNG), ("view/index.html", b""), ("c.mjs", b"")], None);
        let (raw, files) = extract(&bytes).unwrap();
        assert!(check(&raw, &files).unwrap_err().contains("collector"));
    }

    #[test]
    fn install_replaces_the_previous_version_and_lists_it() {
        let root = tempfile::tempdir().unwrap();
        let (raw, mut files) = extract(&good("")).unwrap();
        let manifest = check(&raw, &files).unwrap();
        files.insert("old-only.js".into(), b"stale".to_vec());
        install_files(root.path(), &manifest, &files).unwrap();
        files.remove("old-only.js");
        install_files(root.path(), &manifest, &files).unwrap();
        let dir = root.path().join("plugin.status");
        assert!(dir.join("view/index.html").is_file());
        assert!(!dir.join("old-only.js").exists(), "an update replaces the whole folder");
        let listed = read_root(root.path(), Origin::Installed);
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].tier, Tier::View);
        assert!(listed[0].icon_data.as_deref().unwrap().starts_with("data:image/png;base64,"));
        let names: Vec<_> = fs::read_dir(root.path()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["plugin.status"], "no staging or previous folders are left behind");
    }

    #[test]
    fn the_install_sheet_lists_grants_an_update_adds() {
        let (raw, files) = extract(&good("")).unwrap();
        let old = check(&raw, &files).unwrap();
        let fresh = sheet_info(old.clone(), &files, |_| None).unwrap();
        assert!(fresh.get("added").is_none(), "a first install has nothing to compare");
        let mut newer = old.clone();
        newer.images = vec!["https://api.example.com/*.png".into()];
        let sheet = sheet_info(newer, &files, |id| (id == "plugin.status").then(|| old.clone())).unwrap();
        assert_eq!(sheet["added"], serde_json::json!([{"kind": "image", "value": "https://api.example.com/*.png"}]));
        let same = sheet_info(old.clone(), &files, |_| Some(old.clone())).unwrap();
        assert_eq!(same["added"], serde_json::json!([]));
    }

    #[test]
    fn installing_reloads_running_views_and_connectors() {
        let root = tempfile::tempdir().unwrap();
        let before = revision("plugin.status");
        let installed = install_bytes(root.path(), &good("")).unwrap();
        assert_eq!(installed.manifest.id, "plugin.status");
        assert!(root.path().join("plugin.status/widget.json").is_file());
        assert!(revision("plugin.status") > before, "an install raises the revision views and connectors watch");
        let again = revision("plugin.status");
        install_bytes(root.path(), &good("")).unwrap();
        assert!(revision("plugin.status") > again, "an update reloads them again");
    }

    #[test]
    fn listing_skips_folders_whose_name_or_manifest_is_wrong() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("plugin.renamed");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("widget.json"), manifest(serde_json::json!({}))).unwrap();
        let broken = root.path().join("plugin.broken");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("widget.json"), "{").unwrap();
        assert!(read_root(root.path(), Origin::Installed).is_empty());
    }

    #[test]
    fn every_bundled_package_is_valid_and_its_files_exist() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/packages");
        let listed = read_root(&root, Origin::Bundled);
        let ids: Vec<_> = listed.iter().map(|p| p.manifest.id.as_str()).collect();
        assert_eq!(ids, ["parallels", "plans", "reminders"]);
        for package in &listed {
            let dir = root.join(&package.manifest.id);
            // Reminders is view-only: it reads EventKit through the bridge, with no collector.
            assert_eq!(package.manifest.collector.is_none(), package.manifest.id == "reminders", "{}", package.manifest.id);
            let collector = package.manifest.collector.as_ref().map(|c| &c.entry);
            for file in [&package.manifest.view.entry, &package.manifest.icon].into_iter().chain(collector) {
                assert!(dir.join(file).is_file(), "{} is missing {file}", package.manifest.id);
            }
            assert!(package.icon_data.is_some(), "{} icon", package.manifest.id);
        }
        // Reminders lists only macOS, so other systems bundle nothing now.
        assert_eq!(is_bundled("reminders"), cfg!(target_os = "macos"));
        assert!(!is_bundled("plugin.reminders") && !is_bundled("markets"));
        for retired in ["comfy", "emby", "omlx", "proxmox", "unraid", "weather"] {
            assert!(!is_bundled(retired), "{retired} is a plugin now");
        }
        // Widgets that need the Mac itself list only macOS, so other systems leave them out.
        // AI Plan Monitor's SDKs are prepared only by the Mac's build so far.
        for id in ["reminders", "parallels", "plans"] {
            assert_eq!(is_bundled(id), cfg!(target_os = "macos"), "{id}");
        }
    }

    #[test]
    fn svg_icons_are_accepted_as_data_uris_and_other_files_are_not() {
        assert!(icon_data("icon.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap().starts_with("data:image/svg+xml;base64,"));
        assert!(icon_data("icon.svg", b"not an image").is_none());
        assert!(icon_data("icon.png", b"GIF89a").is_none());
    }

    #[test]
    fn unpacked_folders_are_checked_like_installs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("view")).unwrap();
        fs::create_dir_all(root.join(".git")).unwrap();
        fs::create_dir_all(root.join("node_modules/x")).unwrap();
        fs::write(root.join("widget.json"), manifest(serde_json::json!({}))).unwrap();
        fs::write(root.join("icon.png"), PNG).unwrap();
        fs::write(root.join("view/index.html"), "<!doctype html>").unwrap();
        fs::write(root.join("view/app.ts"), "export {}").unwrap();
        fs::write(root.join("design.psd"), "skip").unwrap();
        fs::write(root.join(".git/HEAD"), "ref").unwrap();
        fs::write(root.join("node_modules/x/index.js"), "skip").unwrap();
        let (_, files) = read_folder(root).unwrap();
        assert_eq!(files.keys().map(String::as_str).collect::<Vec<_>>(), ["icon.png", "view/app.ts", "view/index.html", "widget.json"]);
        let package = unpacked_info(root).unwrap();
        assert_eq!(package.origin, "unpacked");
        assert_eq!(package.path.as_deref(), Some(root.to_string_lossy().as_ref()));

        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("passwd"), "secret").unwrap();
        if crate::test_links::link(&outside.path().join("passwd"), &root.join("view/passwd.txt")) {
            assert!(read_folder(root).unwrap_err().contains("link"));
            fs::remove_file(root.join("view/passwd.txt")).unwrap();
        }

        fs::write(root.join("widget.json"), manifest(serde_json::json!({"collector": {"entry": "c.mjs", "outputs": ["a.json"]}}))).unwrap();
        assert!(unpacked_info(root).unwrap_err().contains("collector"));
        fs::remove_file(root.join("widget.json")).unwrap();
        assert!(unpacked_info(root).unwrap_err().contains("widget.json"));
    }

    fn package_folder(dir: &Path, title: &str) {
        fs::create_dir_all(dir.join("view")).unwrap();
        fs::write(dir.join("widget.json"), manifest(serde_json::json!({"title": title}))).unwrap();
        fs::write(dir.join("icon.png"), PNG).unwrap();
        fs::write(dir.join("view/index.html"), "<!doctype html>").unwrap();
    }

    fn origin_of(list: &[(PackageInfo, PathBuf)], id: &str) -> Option<(&'static str, String)> {
        list.iter().find(|(p, _)| p.manifest.id == id).map(|(p, _)| (p.origin, p.manifest.title.clone()))
    }

    #[test]
    fn packages_for_another_system_are_left_out() {
        let tmp = tempfile::tempdir().unwrap();
        let (bundled, installed, folder) = (tmp.path().join("bundled"), tmp.path().join("installed"), tmp.path().join("work"));
        package_folder(&bundled.join("status"), "Mac only");
        fs::write(bundled.join("status/widget.json"), manifest(serde_json::json!({"id": "status", "title": "Mac only", "platforms": ["macos"]}))).unwrap();
        package_folder(&installed.join("plugin.status"), "Anywhere");
        let titles = |os| listing_on(&bundled, &[], Some(&installed), os).into_iter().map(|(p, _)| p.manifest.title).collect::<Vec<_>>();
        assert_eq!(titles("macos"), ["Mac only", "Anywhere"]);
        assert_eq!(titles("linux"), ["Anywhere"], "a bundled widget for another system isn't listed");

        fs::write(installed.join("plugin.status/widget.json"), manifest(serde_json::json!({"title": "Anywhere", "platforms": ["windows"]}))).unwrap();
        assert!(titles("linux").is_empty(), "nor is an installed one");
        assert_eq!(titles("windows"), ["Anywhere"], "the windows-only copy runs on Windows");

        // An unpacked folder for another system is refused with the reason.
        package_folder(&folder, "Elsewhere");
        let other = if std::env::consts::OS == "windows" { "linux" } else { "windows" };
        fs::write(folder.join("widget.json"), manifest(serde_json::json!({"platforms": [other]}))).unwrap();
        assert!(unpacked_info(&folder).unwrap_err().starts_with("This widget runs only on"));
    }

    #[test]
    fn removing_an_unpacked_folder_lets_the_installed_copy_run_again() {
        let tmp = tempfile::tempdir().unwrap();
        let (bundled, installed, folder) = (tmp.path().join("bundled"), tmp.path().join("installed"), tmp.path().join("work"));
        fs::create_dir_all(&bundled).unwrap();
        package_folder(&installed.join("plugin.status"), "Installed");
        package_folder(&folder, "Working copy");
        let saved = vec![folder.clone()];
        // While the folder is loaded it takes the installed copy's place.
        assert_eq!(origin_of(&listing(&bundled, &saved, Some(&installed)), "plugin.status"), Some(("unpacked", "Working copy".into())));

        let file = tmp.path().join("packages-unpacked.json");
        write_unpacked(&file, &saved).unwrap();
        let mut rest = saved.clone();
        let removal = unlink_unpacked(&file, &mut rest, &folder, &bundled, Some(&installed)).unwrap();
        assert_eq!(removal.id.as_deref(), Some("plugin.status"));
        let active = removal.active.unwrap();
        assert_eq!((active.origin, active.manifest.title.as_str()), ("installed", "Installed"));
        // The saved list no longer has the folder, so the watcher drops it on its next pass.
        assert!(rest.is_empty());
        assert_eq!(serde_json::from_slice::<Vec<PathBuf>>(&fs::read(&file).unwrap()).unwrap(), Vec::<PathBuf>::new());
        assert_eq!(origin_of(&listing(&bundled, &rest, Some(&installed)), "plugin.status"), Some(("installed", "Installed".into())));
        // The folder on disk is left alone.
        assert!(folder.join("widget.json").is_file());
    }

    #[test]
    fn removing_the_only_copy_leaves_no_package_with_that_id() {
        let tmp = tempfile::tempdir().unwrap();
        let (bundled, installed, folder) = (tmp.path().join("bundled"), tmp.path().join("installed"), tmp.path().join("work"));
        fs::create_dir_all(&bundled).unwrap();
        package_folder(&folder, "Working copy");
        let saved = vec![folder.clone()];
        assert!(origin_of(&listing(&bundled, &saved, Some(&installed)), "plugin.status").is_some());
        let (file, mut rest) = (tmp.path().join("packages-unpacked.json"), saved.clone());
        let removal = unlink_unpacked(&file, &mut rest, &folder, &bundled, Some(&installed)).unwrap();
        assert_eq!((removal.id.as_deref(), removal.active.is_none()), (Some("plugin.status"), true));
        assert!(origin_of(&listing(&bundled, &rest, Some(&installed)), "plugin.status").is_none());
        // A folder that's no longer on the list can't be removed twice.
        assert!(unlink_unpacked(&file, &mut rest, &folder, &bundled, Some(&installed)).is_err());
    }

    #[test]
    fn a_refused_or_missing_folder_says_why_and_can_still_be_removed() {
        let tmp = tempfile::tempdir().unwrap();
        let (good, refused, gone) = (tmp.path().join("good"), tmp.path().join("refused"), tmp.path().join("gone"));
        package_folder(&good, "Good");
        package_folder(&refused, "Refused");
        fs::write(refused.join("widget.json"), manifest(serde_json::json!({"collector": {"entry": "c.mjs", "outputs": ["a.json"]}}))).unwrap();
        let saved = vec![good.clone(), refused.clone(), gone.clone()];
        let folders = describe_unpacked(&saved, &[], &["plugin.status".into()]);
        assert_eq!(folders[0], UnpackedFolder { path: good.to_string_lossy().into(), id: Some("plugin.status".into()), title: Some("Good".into()), error: None, installed: true });
        assert_eq!(folders[1].id.as_deref(), Some("plugin.status"));
        assert!(folders[1].error.as_deref().unwrap().contains("collector"));
        assert_eq!((folders[2].id.as_deref(), folders[2].error.is_some(), folders[2].installed), (None, true, false));
        // A folder that uses a built-in widget's ID is refused too.
        assert_eq!(describe_unpacked(&saved[..1], &["plugin.status".into()], &[])[0].error.as_deref(), Some("A built-in widget already uses this ID."));

        assert_eq!(without_unpacked(&saved, &refused).unwrap(), vec![good.clone(), gone.clone()]);
        assert_eq!(without_unpacked(&saved, &gone).unwrap(), vec![good.clone(), refused.clone()]);
        // Only a folder on the list can be removed.
        assert!(without_unpacked(&saved, &tmp.path().join("elsewhere")).is_err());
    }

    #[test]
    fn the_example_folder_loads_unpacked() {
        let example = Path::new(env!("CARGO_MANIFEST_DIR")).join("../widgets/example");
        let package = unpacked_info(&example).unwrap();
        assert_eq!(package.manifest.id, "plugin.weather-example");
        assert!(package.icon_data.is_some());
    }

    #[test]
    fn a_changed_file_changes_the_fingerprint() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("index.html"), "one").unwrap();
        let before = fingerprint(dir.path());
        assert_eq!(before, fingerprint(dir.path()));
        fs::write(dir.path().join("index.html"), "two!").unwrap();
        assert_ne!(before, fingerprint(dir.path()));
        let after = fingerprint(dir.path());
        fs::write(dir.path().join(".DS_Store"), "x").unwrap();
        assert_eq!(after, fingerprint(dir.path()), "hidden files don't reload the package");
        bump("plugin.fingerprint-test");
        assert_eq!(revision("plugin.fingerprint-test"), 1);
        assert_eq!(revision("plugin.other"), 0);
    }
}
