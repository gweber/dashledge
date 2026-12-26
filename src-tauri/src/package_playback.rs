//! The `media` capability: video and audio files a view plays in its own `<video>` or
//! `<audio>`. A view can't reach the network (its CSP allows only Dashledge's origin), so
//! Dashledge downloads the file the manifest's `media` patterns allow, through the same
//! request path as every plugin request (credential, saved CA, no redirects), keeps it on
//! disk, and serves it from `tauri://localhost/widget-media/<token>` in byte ranges. WebKit
//! then plays and seeks it like any file. A token is random, bound to one feed and viewer,
//! and dropped when that view closes; it never reveals the file's real address.
//!
//! Live media (a camera, a TV channel) is the `stream` capability's job. This one is for
//! files with an end: highlight clips, recordings, voicemail.
use crate::package_connector::{self, Request, Target};
use crate::package_manifest::Permission;
use crate::package_media::now_ms;
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::Manager;

/// The largest file a view may play.
const FILE_LIMIT: u64 = 256 * 1024 * 1024;
/// Disk for kept files, per package.
const PACKAGE_LIMIT: u64 = 1024 * 1024 * 1024;
/// How long a file stays when the view names no `keepUntil`.
const DEFAULT_KEEP: Duration = Duration::from_secs(3600);
/// The most one range answer carries; WebKit asks again for the rest.
const RANGE_LIMIT: u64 = 4 * 1024 * 1024;
/// Downloads at once, per package; more wait their turn.
const PARALLEL: usize = 2;
const ANSWER: Duration = Duration::from_secs(20);
const DOWNLOAD: Duration = Duration::from_secs(180);
/// A token unused this long is dropped, even if its view never said goodbye.
const TOKEN_IDLE: Duration = Duration::from_secs(6 * 3600);

struct Token {
    kind: String,
    feed: String,
    viewer: String,
    file: PathBuf,
    mime: String,
    size: u64,
    used: Instant,
}
static TOKENS: LazyLock<Mutex<HashMap<String, Token>>> = LazyLock::new(Default::default);
/// Files being downloaded, by cache key, and how many each package has going.
static LOADING: LazyLock<Mutex<(HashSet<String>, HashMap<String, usize>)>> = LazyLock::new(Default::default);

fn root(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_local_data_dir().ok().map(|d| d.join("media-cache"))
}

fn hash(key: &str) -> String {
    ring::digest::digest(&ring::digest::SHA256, key.as_bytes()).as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn random_token() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 24];
    ring::rand::SystemRandom::new().fill(&mut bytes).expect("system randomness");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The file's kind by its first bytes: MP4/MOV/M4A (`ftyp`), WebM/Matroska, MP3, Ogg, WAV,
/// FLAC, AAC. Anything else is refused, whatever the server called it.
pub(crate) fn media_kind(head: &[u8]) -> Option<&'static str> {
    match head {
        [_, _, _, _, b'f', b't', b'y', b'p', b'M', b'4', b'A', ..] => Some("audio/mp4"),
        [_, _, _, _, b'f', b't', b'y', b'p', b'q', b't', ..] => Some("video/quicktime"),
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some("video/mp4"),
        [0x1a, 0x45, 0xdf, 0xa3, ..] => Some("video/webm"),
        [b'I', b'D', b'3', ..] | [0xff, 0xfb | 0xf3 | 0xf2, ..] => Some("audio/mpeg"),
        [b'O', b'g', b'g', b'S', ..] => Some("audio/ogg"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'A', b'V', b'E', ..] => Some("audio/wav"),
        [b'f', b'L', b'a', b'C', ..] => Some("audio/flac"),
        [0xff, 0xf1 | 0xf9, ..] => Some("audio/aac"),
        _ => None,
    }
}

/// A cached file and its sidecar: `<hash>.bin` and `<hash>.json` ({until, mime}).
struct Cached {
    bin: PathBuf,
    meta: PathBuf,
}
fn cached(dir: &Path, key: &str) -> Cached {
    let h = hash(key);
    Cached { bin: dir.join(format!("{h}.bin")), meta: dir.join(format!("{h}.json")) }
}
fn read_meta(path: &Path) -> Option<(u64, String)> {
    let v: Value = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    Some((v["until"].as_u64()?, v["mime"].as_str()?.to_string()))
}
fn write_meta(path: &Path, until: u64, mime: &str) {
    let _ = std::fs::write(path, json!({"until": until, "mime": mime}).to_string());
}

/// Trim a package's folder to its limit: expired files first, then those due soonest.
fn trim(dir: &Path, now: u64) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<(PathBuf, PathBuf, u64, u64)> = entries.flatten().filter_map(|e| {
        let meta = e.path();
        if meta.extension()? != "json" { return None; }
        let bin = meta.with_extension("bin");
        let size = std::fs::metadata(&bin).ok()?.len();
        let until = read_meta(&meta).map_or(0, |(u, _)| u);
        Some((bin, meta, until, size))
    }).collect();
    files.sort_by_key(|f| f.2);
    let mut total: u64 = files.iter().map(|f| f.3).sum();
    let open: HashSet<PathBuf> = TOKENS.lock().unwrap().values().map(|t| t.file.clone()).collect();
    for (bin, meta, until, size) in files {
        if until > now && total <= PACKAGE_LIMIT { break; }
        if open.contains(&bin) { continue; } // playing right now, even past its keep
        let _ = std::fs::remove_file(&bin);
        let _ = std::fs::remove_file(&meta);
        total = total.saturating_sub(size);
    }
}

/// Download `url` into `dest`, checking its type, size and first bytes. Returns its type.
async fn download(kind: &str, target: Option<&Target>, auth: &crate::package_manifest::Auth, url: reqwest::Url, dest: &Path) -> Result<String, String> {
    let request = Request { url, method: "GET".into(), headers: vec![("Accept".into(), "video/*, audio/*".into())], body: None, timeout: Some(DOWNLOAD), range: None };
    let mut reply = tokio::time::timeout(ANSWER, package_connector::open(kind, target, auth, request)).await
        .map_err(|_| "The server didn’t answer.".to_string())??;
    if (300..400).contains(&reply.status) {
        return Err("The server redirected the file; Campo-Deck doesn’t follow redirects.".into());
    }
    if !(200..300).contains(&reply.status) {
        return Err(format!("Server returned HTTP {}", reply.status));
    }
    let declared = reply.headers.get("content-type").and_then(Value::as_str).unwrap_or("").to_string();
    if !crate::package_stream::media(&declared) {
        return Err(format!("That isn’t audio or video ({}).", if declared.is_empty() { "no type" } else { &declared }));
    }
    if reply.headers.get("content-length").and_then(Value::as_str).and_then(|l| l.parse::<u64>().ok()).is_some_and(|l| l > FILE_LIMIT) {
        return Err("That file is larger than 256 MB.".into());
    }
    let partial = dest.with_extension("part");
    let mut file = std::fs::File::create(&partial).map_err(|e| e.to_string())?;
    let mut masker = reply.masker();
    let (mut written, mut head) = (0u64, Vec::new());
    let result = async {
        loop {
            let piece = tokio::time::timeout(ANSWER, reply.chunk()).await.map_err(|_| "The download stalled.".to_string())??;
            let Some(piece) = piece else { break };
            let safe = masker.push(&piece);
            if head.len() < 16 { head.extend(safe.iter().take(16 - head.len())); }
            written += safe.len() as u64;
            if written > FILE_LIMIT { return Err("That file is larger than 256 MB.".to_string()); }
            file.write_all(&safe).map_err(|e| e.to_string())?;
        }
        let rest = masker.finish();
        if head.len() < 16 { head.extend(rest.iter().take(16 - head.len())); }
        file.write_all(&rest).map_err(|e| e.to_string())?;
        file.flush().map_err(|e| e.to_string())?;
        media_kind(&head).map(str::to_string).ok_or_else(|| "That isn’t a video or audio file Campo-Deck plays (MP4, MOV, WebM, MP3, M4A, Ogg, WAV, FLAC or AAC).".to_string())
    }.await;
    match result {
        Ok(mime) => {
            std::fs::rename(&partial, dest).map_err(|e| e.to_string())?;
            Ok(mime)
        }
        Err(error) => {
            let _ = std::fs::remove_file(&partial);
            Err(error)
        }
    }
}

/// Wait for a turn: one download per file, and `PARALLEL` per package.
async fn claim(kind: &str, key: &str) -> bool {
    let deadline = Instant::now() + DOWNLOAD;
    loop {
        {
            let mut loading = LOADING.lock().unwrap();
            let (files, counts) = &mut *loading;
            if !files.contains(key) && counts.get(kind).copied().unwrap_or(0) < PARALLEL {
                files.insert(key.to_string());
                *counts.entry(kind.to_string()).or_default() += 1;
                return true;
            }
        }
        if Instant::now() > deadline { return false; }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}
fn release(kind: &str, key: &str) {
    let mut loading = LOADING.lock().unwrap();
    loading.0.remove(key);
    if let Some(n) = loading.1.get_mut(kind) { *n = n.saturating_sub(1); }
}

/// Make a declared file playable: download it once (or reuse the kept copy) and hand the
/// view a token URL on Dashledge's origin, with the file's type and size.
#[tauri::command]
pub async fn package_media_open(app: tauri::AppHandle, id: String, viewer: String, path: String, connection: Option<usize>,
    keep_until: Option<f64>) -> Result<Value, String> {
    let (kind, connection) = package_connector::feed_connection(&id, &viewer, connection)?;
    let manifest = package_connector::installed_manifest(&kind)?;
    if !manifest.permissions.contains(&Permission::Media) {
        return Err("This widget didn’t declare the media permission.".into());
    }
    let target = connection.as_ref().map(|c| Target::new(&kind, &c.address)).transpose()?;
    let url = crate::package_media::declared_url(&manifest, &manifest.media, "media file", target.as_ref(), &path)?;
    let now = now_ms();
    let until = crate::package_media::keep_until(keep_until, now).unwrap_or(now + DEFAULT_KEEP.as_millis() as u64);
    let dir = root(&app).ok_or("No app data folder")?.join(&kind);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let key = format!("{kind}|{url}");
    let files = cached(&dir, &key);
    if !claim(&kind, &key).await {
        return Err("Campo-Deck is busy with other downloads for this widget; try again.".into());
    }
    let result = async {
        if let (Some((kept, mime)), true) = (read_meta(&files.meta), files.bin.exists()) {
            if kept > now {
                write_meta(&files.meta, kept.max(until), &mime);
                return Ok(mime);
            }
        }
        let auth = manifest.auth_for(connection.as_ref().and_then(|c| c.source_type.as_deref()));
        let mime = download(&kind, target.as_ref(), &auth, url, &files.bin).await?;
        write_meta(&files.meta, until, &mime);
        Ok::<String, String>(mime)
    }.await;
    release(&kind, &key);
    let mime = result?;
    trim(&dir, now);
    let size = std::fs::metadata(&files.bin).map_err(|e| e.to_string())?.len();
    let token = random_token();
    let mut tokens = TOKENS.lock().unwrap();
    tokens.retain(|_, t| t.used.elapsed() < TOKEN_IDLE);
    tokens.insert(token.clone(), Token { kind, feed: id, viewer, file: files.bin, mime: mime.clone(), size, used: Instant::now() });
    Ok(json!({"url": format!("/widget-media/{token}"), "type": mime, "size": size}))
}

/// The view is done with a file: its URL stops working. The kept copy stays.
#[tauri::command]
pub fn package_media_close(id: String, viewer: String, url: String) {
    let token = url.rsplit('/').next().unwrap_or("");
    TOKENS.lock().unwrap().retain(|t, v| !(t == token && v.feed == id && v.viewer == viewer));
}

/// Drop every token of a view that closed (or of a whole feed).
pub(crate) fn close_for(feed: &str, viewer: Option<&str>) {
    TOKENS.lock().unwrap().retain(|_, t| !(t.feed == feed && viewer.is_none_or(|v| t.viewer == v)));
}

/// Forget a removed package's files and tokens.
pub(crate) fn forget(app: &tauri::AppHandle, kind: &str) {
    TOKENS.lock().unwrap().retain(|_, t| t.kind != kind);
    if let Some(dir) = root(app) {
        let _ = std::fs::remove_dir_all(dir.join(kind));
    }
}

/// Parse `bytes=start-end`, `bytes=start-` or `bytes=-suffix` against a file's size.
pub(crate) fn range(header: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let spec = header?.trim().strip_prefix("bytes=")?;
    if spec.contains(',') || size == 0 { return None; }
    let (a, b) = spec.split_once('-')?;
    let (start, end) = match (a.trim(), b.trim()) {
        ("", suffix) => { let n: u64 = suffix.parse().ok()?; (size.saturating_sub(n), size - 1) }
        (s, "") => (s.parse().ok()?, size - 1),
        (s, e) => (s.parse().ok()?, e.parse::<u64>().ok()?.min(size - 1)),
    };
    (start <= end && start < size).then_some((start, end))
}

/// Answer a `<video>`'s request for `/widget-media/<token>`: from disk, a range at a time.
/// This runs on WebKit's request path, so it only reads the file; never the network.
pub fn serve(token: &str, range_header: Option<&str>) -> (u16, Vec<(&'static str, String)>, Vec<u8>) {
    let found = {
        let mut tokens = TOKENS.lock().unwrap();
        tokens.get_mut(token).filter(|t| t.used.elapsed() < TOKEN_IDLE).map(|t| { t.used = Instant::now(); (t.file.clone(), t.mime.clone(), t.size) })
    };
    let Some((file, mime, size)) = found else { return (404, vec![], vec![]) };
    let base = vec![("Content-Type", mime), ("Accept-Ranges", "bytes".to_string()), ("Cache-Control", "no-store".to_string())];
    let read = |start: u64, len: u64| -> Option<Vec<u8>> {
        let mut f = std::fs::File::open(&file).ok()?;
        f.seek(SeekFrom::Start(start)).ok()?;
        let mut buf = vec![0u8; len as usize];
        f.read_exact(&mut buf).ok()?;
        Some(buf)
    };
    match range(range_header, size) {
        Some((start, end)) => {
            let end = end.min(start + RANGE_LIMIT - 1);
            let Some(body) = read(start, end - start + 1) else { return (404, vec![], vec![]) };
            let mut headers = base;
            headers.push(("Content-Range", format!("bytes {start}-{end}/{size}")));
            headers.push(("Content-Length", body.len().to_string()));
            (206, headers, body)
        }
        None if range_header.is_some() => (416, vec![("Content-Range", format!("bytes */{size}"))], vec![]),
        // No range: the first piece, as a range, so a whole file never sits in memory.
        None => {
            let end = (size.min(RANGE_LIMIT)).saturating_sub(1);
            let Some(body) = read(0, end + 1) else { return (404, vec![], vec![]) };
            let mut headers = base;
            if size > RANGE_LIMIT {
                headers.push(("Content-Range", format!("bytes 0-{end}/{size}")));
                headers.push(("Content-Length", body.len().to_string()));
                return (206, headers, body);
            }
            headers.push(("Content-Length", body.len().to_string()));
            (200, headers, body)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_audio_and_video_files_pass() {
        assert_eq!(media_kind(b"\0\0\0 ftypisom\0\0\x02\0"), Some("video/mp4"));
        assert_eq!(media_kind(b"\0\0\0\x1cftypM4A \0\0\0\0"), Some("audio/mp4"));
        assert_eq!(media_kind(b"\0\0\0\x14ftypqt  \0\0\0\0"), Some("video/quicktime"));
        assert_eq!(media_kind(&[0x1a, 0x45, 0xdf, 0xa3, 1, 2]), Some("video/webm"));
        assert_eq!(media_kind(b"ID3\x04\0\0"), Some("audio/mpeg"));
        assert_eq!(media_kind(b"RIFF\0\0\0\0WAVEfmt "), Some("audio/wav"));
        for bad in [&b"<html><body>"[..], b"{\"error\":1}", b"#EXTM3U\n", b"\x89PNG\r\n\x1a\n", b""] {
            assert_eq!(media_kind(bad), None, "{:?}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn ranges_follow_rfc_7233_within_the_file() {
        assert_eq!(range(Some("bytes=0-1"), 100), Some((0, 1)));
        assert_eq!(range(Some("bytes=10-"), 100), Some((10, 99)));
        assert_eq!(range(Some("bytes=-20"), 100), Some((80, 99)));
        assert_eq!(range(Some("bytes=90-500"), 100), Some((90, 99)), "an end past the file is clamped");
        for bad in ["bytes=100-", "bytes=5-2", "bytes=0-1,5-6", "items=0-1", "bytes=x-", "bytes=-"] {
            assert_eq!(range(Some(bad), 100), None, "{bad}");
        }
        assert_eq!(range(None, 100), None);
    }

    #[test]
    fn tokens_serve_their_file_in_ranges_and_stop_when_closed() {
        let dir = std::env::temp_dir().join(format!("dashledge-media-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("clip.bin");
        let body: Vec<u8> = (0..(RANGE_LIMIT + 100)).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &body).unwrap();
        let size = body.len() as u64;
        TOKENS.lock().unwrap().insert("t1".into(), Token { kind: "plugin.x".into(), feed: "f1".into(), viewer: "v1".into(), file: file.clone(),
            mime: "video/mp4".into(), size, used: Instant::now() });
        let (status, headers, got) = serve("t1", Some("bytes=10-19"));
        assert_eq!((status, got.as_slice()), (206, &body[10..20]));
        assert!(headers.contains(&("Content-Range", format!("bytes 10-19/{size}"))));
        for header in [("Content-Type", "video/mp4".to_string()), ("Accept-Ranges", "bytes".to_string()), ("Content-Length", "10".to_string())] {
            assert!(headers.contains(&header), "{header:?} missing from {headers:?}");
        }
        let (status, headers, got) = serve("t1", Some("bytes=0-"));
        assert_eq!((status, got.len() as u64), (206, RANGE_LIMIT), "each answer is capped");
        assert!(headers.contains(&("Content-Range", format!("bytes 0-{}/{size}", RANGE_LIMIT - 1))));
        assert_eq!(serve("t1", Some("bytes=999999999-")).0, 416);
        assert_eq!(serve("t1", None).0, 206, "no range still answers in pieces");
        assert_eq!(serve("nope", Some("bytes=0-1")).0, 404);
        package_media_close("f1".into(), "other".into(), "/widget-media/t1".into());
        assert_eq!(serve("t1", Some("bytes=0-1")).0, 206, "another viewer can't close it");
        close_for("f1", Some("v1"));
        assert_eq!(serve("t1", Some("bytes=0-1")).0, 404, "closing the view drops its token");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_folder_stays_bounded_and_expired_files_go_first() {
        let dir = std::env::temp_dir().join(format!("dashledge-media-trim-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let now = 1_000_000_000_000;
        for (name, until) in [("old", now - 1), ("playing", now - 1), ("soon", now + 10), ("late", now + 1000)] {
            let c = cached(&dir, name);
            std::fs::write(&c.bin, b"x").unwrap();
            write_meta(&c.meta, until, "video/mp4");
        }
        TOKENS.lock().unwrap().insert("trim-open".into(), Token { kind: "plugin.x".into(), feed: "f".into(), viewer: "v".into(),
            file: cached(&dir, "playing").bin, mime: "video/mp4".into(), size: 1, used: Instant::now() });
        trim(&dir, now);
        TOKENS.lock().unwrap().remove("trim-open");
        assert!(!cached(&dir, "old").bin.exists(), "expired goes");
        assert!(cached(&dir, "playing").bin.exists(), "a clip a view has open stays, even past its keep");
        assert!(cached(&dir, "soon").bin.exists() && cached(&dir, "late").bin.exists(), "under the limit, kept files stay");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A one-request HTTP server answering `head` then `body` as one chunk.
    fn answer(head: &'static str, body: Vec<u8>) -> reqwest::Url {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = reqwest::Url::parse(&format!("http://{}/clips/a.mp4", listener.local_addr().unwrap())).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = stream.write_all(head.as_bytes());
            if !body.is_empty() {
                let _ = stream.write_all(format!("{:x}\r\n", body.len()).as_bytes());
                let _ = stream.write_all(&body);
                let _ = stream.write_all(b"\r\n");
            }
            let _ = stream.write_all(b"0\r\n\r\n");
        });
        url
    }

    #[test]
    fn downloads_keep_only_real_clips_from_plain_answers() {
        let dir = std::env::temp_dir().join(format!("dashledge-media-dl-{}-{}", std::process::id(), now_ms()));
        std::fs::create_dir_all(&dir).unwrap();
        let chunked = |kind: &str| -> &'static str {
            Box::leak(format!("HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nTransfer-Encoding: chunked\r\n\r\n").into_boxed_str())
        };
        let get = |url, name: &str| {
            let dest = dir.join(name);
            let result = tauri::async_runtime::block_on(download("plugin.x", None, &crate::package_manifest::Auth::None, url, &dest));
            (result, dest)
        };
        let mut mp4 = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2".to_vec();
        mp4.extend(std::iter::repeat_n(7u8, 50_000));
        let (result, dest) = get(answer(chunked("video/mp4"), mp4.clone()), "ok.bin");
        assert_eq!(result.unwrap(), "video/mp4");
        assert_eq!(std::fs::read(&dest).unwrap(), mp4, "the file lands whole");
        assert!(!dest.with_extension("part").exists());

        let (result, dest) = get(answer("HTTP/1.1 302 Found\r\nLocation: https://elsewhere/\r\nContent-Length: 0\r\n\r\n", vec![]), "moved.bin");
        assert!(result.unwrap_err().contains("redirect"));
        assert!(!dest.exists());
        let (result, _) = get(answer(chunked("text/html"), b"<html>nope</html>".to_vec()), "page.bin");
        assert!(result.unwrap_err().contains("isn’t audio or video"));
        let (result, dest) = get(answer(chunked("video/mp4"), b"<!doctype html><html>error</html>".to_vec()), "lying.bin");
        assert!(result.unwrap_err().contains("isn’t a video or audio file"), "the bytes decide, not the type");
        assert!(!dest.exists() && !dest.with_extension("part").exists(), "a refused file leaves nothing behind");
        let (result, _) = get(answer(chunked("application/vnd.apple.mpegurl"), b"#EXTM3U\n".to_vec()), "hls.bin");
        assert!(result.is_err(), "HLS is refused");
        let (result, _) = get(answer("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: 300000000\r\n\r\n", vec![]), "big.bin");
        assert!(result.unwrap_err().contains("larger than 256"));
        let _ = std::fs::remove_dir_all(&dir);
    }

}
