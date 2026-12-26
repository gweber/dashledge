//! Page wallpapers: an image the user picks for a page in Pages & layouts.
//!
//! The layout stores only the image's ID, so it stays small in WebKit's storage. The image
//! itself is copied into `<app_data>/wallpapers/<id>.<ext>`, named by its content, and the
//! dashboard loads it from `/page-wallpaper/<id>` (see `widget_host::serve`).
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, SystemTime},
};
use tauri::{AppHandle, Manager};

/// The largest image a page takes. A bigger photo decodes to more memory than a page needs.
const MAX_BYTES: u64 = 25 * 1024 * 1024;
/// A file no page names is kept this long after it was last shown, so Undo, another
/// build of Dashledge with its own layout, or a page restored later still finds it.
const GRACE: Duration = Duration::from_secs(30 * 24 * 60 * 60);
const FORMATS: [(&str, &str); 3] = [("png", "image/png"), ("jpg", "image/jpeg"), ("webp", "image/webp")];
static PRUNED: AtomicBool = AtomicBool::new(false);

/// The image's format, by its first bytes: PNG, JPEG or WebP, which every webview shows.
fn format(head: &[u8]) -> Option<(&'static str, &'static str)> {
    if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(FORMATS[0])
    } else if head.starts_with(b"\xff\xd8\xff") {
        Some(FORMATS[1])
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some(FORMATS[2])
    } else {
        None
    }
}

/// An ID is 32 lowercase hex digits and nothing else, so it can never name a path step.
pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn folder(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(app.path().app_local_data_dir().map_err(|e| e.to_string())?.join("wallpapers"))
}

/// The saved file for an ID, with its content type.
fn find(dir: &Path, id: &str) -> Option<(PathBuf, &'static str)> {
    if !valid_id(id) {
        return None;
    }
    FORMATS.iter().map(|(ext, mime)| (dir.join(format!("{id}.{ext}")), *mime)).find(|(path, _)| path.is_file())
}

/// Copy an image into `dir`, named by its content, and return its ID.
fn store(source: &Path, dir: &Path) -> Result<String, String> {
    let size = fs::metadata(source).map_err(|_| "Campo-Deck couldn’t read that file.".to_string())?.len();
    if size > MAX_BYTES {
        return Err("Choose an image smaller than 25 MB.".into());
    }
    let bytes = fs::read(source).map_err(|_| "Campo-Deck couldn’t read that file.".to_string())?;
    let (ext, _) = format(&bytes).ok_or("Choose a PNG, JPEG or WebP image.")?;
    let digest = Sha256::digest(&bytes);
    let id: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join(format!("{id}.{ext}"));
    if !path.is_file() {
        let mut temp = tempfile::NamedTempFile::new_in(dir).map_err(|e| e.to_string())?;
        io::Write::write_all(&mut temp, &bytes).map_err(|e| e.to_string())?;
        temp.persist(&path).map_err(|e| e.to_string())?;
    }
    Ok(id)
}

/// Remove wallpapers that no page in `keep` names and that weren't shown within `GRACE`.
/// Only files this module wrote are considered.
fn prune(dir: &Path, keep: &[String], now: SystemTime) -> usize {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        let (Some(stem), Some(ext)) = (path.file_stem().and_then(|s| s.to_str()), path.extension().and_then(|s| s.to_str())) else {
            continue;
        };
        if !valid_id(stem) || !FORMATS.iter().any(|(e, _)| *e == ext) || keep.iter().any(|k| k == stem) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        let recent = meta.modified().ok().and_then(|m| now.duration_since(m).ok()).is_none_or(|age| age < GRACE);
        if meta.is_file() && !recent && fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    removed
}

/// The file picker's filter. The image is checked by its bytes, not its name, so this only
/// decides what the picker lists. GTK matches patterns case-sensitively and cameras name files
/// `IMG_0001.JPG`, so Linux lists each extension in capitals too.
fn picker_extensions() -> Vec<String> {
    let names = ["png", "jpg", "jpeg", "webp"];
    let mut out: Vec<String> = names.iter().map(|e| e.to_string()).collect();
    if cfg!(target_os = "linux") {
        out.extend(names.iter().map(|e| e.to_uppercase()));
    }
    out
}

/// Choose an image for a page. `None` when the user cancels.
#[tauri::command]
pub async fn wallpaper_import(app: AppHandle) -> Result<Option<String>, String> {
    let Some(handle) = rfd::AsyncFileDialog::new()
        .set_title("Choose a wallpaper for this page")
        .add_filter("Images", &picker_extensions())
        .pick_file()
        .await
    else {
        return Ok(None);
    };
    let source = handle.path().to_owned();
    let dir = folder(&app)?;
    tauri::async_runtime::spawn_blocking(move || store(&source, &dir).map(Some))
        .await
        .map_err(|e| e.to_string())?
}

/// Forget wallpapers no page uses, once per launch. `keep` is every ID the layout names.
#[tauri::command]
pub fn wallpaper_prune(app: AppHandle, keep: Vec<String>) -> Result<usize, String> {
    if PRUNED.swap(true, Ordering::SeqCst) {
        return Ok(0);
    }
    Ok(prune(&folder(&app)?, &keep, SystemTime::now()))
}

/// `/page-wallpaper/<id>`: the image bytes and their type, or `None` for an unknown ID.
pub(crate) fn serve(id: &str) -> Option<(Vec<u8>, &'static str)> {
    let dir = folder(crate::APP.get()?).ok()?;
    let (path, mime) = find(&dir, id)?;
    let bytes = fs::read(&path).ok()?;
    // Showing a wallpaper keeps it from being pruned.
    if let Ok(file) = fs::File::options().append(true).open(&path) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some((bytes, mime))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";

    #[test]
    fn only_png_jpeg_and_webp_are_taken() {
        assert_eq!(format(PNG).unwrap().1, "image/png");
        assert_eq!(format(b"\xff\xd8\xff\xe0\0\x10JFIF").unwrap().1, "image/jpeg");
        assert_eq!(format(b"RIFF\x24\0\0\0WEBPVP8 ").unwrap().1, "image/webp");
        for other in [&b"GIF89a"[..], b"<svg xmlns=", b"ftypheic", b"RIFF\0\0\0\0WAVE", b""] {
            assert!(format(other).is_none(), "{other:?}");
        }
    }

    #[test]
    fn the_picker_lists_every_image_on_this_platform() {
        let list = picker_extensions();
        for ext in ["png", "jpg", "jpeg", "webp"] {
            assert!(list.iter().any(|e| e == ext), "{ext}");
        }
        assert_eq!(list.iter().any(|e| e == "JPG"), cfg!(target_os = "linux"));
    }

    #[test]
    fn ids_refuse_path_steps() {
        assert!(valid_id("0123456789abcdef0123456789abcdef"));
        for bad in ["..", "../0123456789abcdef0123456789abcd", "%2e%2e", "0123456789abcdef0123456789abcde/",
            "0123456789ABCDEF0123456789ABCDEF", "0123456789abcdef0123456789abcdef0", "", "0123456789abcdef0123456789abcde\\"] {
            assert!(!valid_id(bad), "{bad}");
            assert!(find(Path::new("/"), bad).is_none());
        }
    }

    #[test]
    fn an_image_is_stored_by_its_content() {
        let source = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let file = source.path().join("photo.PNG");
        fs::write(&file, PNG).unwrap();
        let id = store(&file, dir.path()).unwrap();
        assert!(valid_id(&id));
        assert_eq!(store(&file, dir.path()).unwrap(), id, "the same image keeps its ID");
        let (path, mime) = find(dir.path(), &id).unwrap();
        assert_eq!((fs::read(path).unwrap(), mime), (PNG.to_vec(), "image/png"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1, "no temporary file is left");
    }

    #[test]
    fn other_files_and_big_ones_are_refused() {
        let source = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let svg = source.path().join("art.png");
        fs::write(&svg, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        assert_eq!(store(&svg, dir.path()).unwrap_err(), "Choose a PNG, JPEG or WebP image.");
        let big = source.path().join("big.png");
        let file = fs::File::create(&big).unwrap();
        file.set_len(MAX_BYTES + 1).unwrap();
        assert_eq!(store(&big, dir.path()).unwrap_err(), "Choose an image smaller than 25 MB.");
    }

    #[test]
    fn prune_removes_only_old_unused_wallpapers() {
        let dir = tempfile::tempdir().unwrap();
        let [kept, recent, old] = ["a", "b", "c"].map(|c| c.repeat(32));
        for id in [&kept, &recent, &old] {
            fs::write(dir.path().join(format!("{id}.png")), PNG).unwrap();
        }
        fs::write(dir.path().join("notes.txt"), "mine").unwrap();
        fs::write(dir.path().join(format!("{}.gif", "d".repeat(32))), "gif").unwrap();
        let later = SystemTime::now() + GRACE + Duration::from_secs(60);
        // `recent` was shown just now, as far as the check is concerned.
        fs::File::options().append(true).open(dir.path().join(format!("{recent}.png"))).unwrap()
            .set_modified(later - Duration::from_secs(60)).unwrap();
        assert_eq!(prune(dir.path(), &[kept.clone()], later), 1);
        assert!(find(dir.path(), &kept).is_some());
        assert!(find(dir.path(), &recent).is_some());
        assert!(find(dir.path(), &old).is_none());
        assert!(dir.path().join("notes.txt").exists());
    }
}
