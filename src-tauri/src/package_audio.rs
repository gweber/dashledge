//! The `audio` capability: long-form audio (audiobooks, podcasts) that Dashledge itself
//! plays for a package, in a hidden `audio` window, so it keeps playing across page
//! changes, layout edits and closed previews until the user stops it.
//!
//! Nothing is downloaded whole. The player's `<audio>` asks `dashledge-audio://localhost/
//! <token>` for byte ranges; this module answers each from a 1 MiB block it reads from the
//! server with `package_connector::open_range` (the connection's credential and CA, an echo
//! of the credential masked), keeps a few blocks in memory, and reads the next one ahead.
//! Tokens are random, belong to the one session playing, and never reach a package view:
//! a view sees only the session's state.
//!
//! One session plays at a time, for the whole app, like a phone. A view starts one with
//! the tracks of a book (`package_audio_open`); later views of the same package control it
//! (`package_audio_control`). The player reports its state (`package_audio_report`), which
//! goes to every window's views of that package and, about every 15 seconds, to the
//! package's connector (`dashledge.onAudio`), so it can save progress with no view open.
use crate::package_connector::{self, Connection, Target};
use crate::package_manifest::{Auth, Permission};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{HashSet, VecDeque},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager};

pub const SCHEME: &str = "dashledge-audio";
/// Where the player's `<audio>` asks for a token. Tauri serves a custom scheme as
/// `dashledge-audio://localhost/` on the Mac and Linux, and as
/// `http://dashledge-audio.localhost/` in Windows' WebView2.
#[cfg(not(windows))]
pub const BASE: &str = "dashledge-audio://localhost/";
#[cfg(windows)]
pub const BASE: &str = "http://dashledge-audio.localhost/";
/// The window the player lives in, and the only one the scheme answers.
pub const WINDOW: &str = "audio";
/// Bytes per block read from the server and per answer to the player.
const BLOCK: u64 = 1024 * 1024;
/// Blocks kept in memory across the session (about 24 MiB).
const CACHE_BLOCKS: usize = 24;
/// Reads at once, ahead or asked for.
const READS: usize = 3;
const READ_TIMEOUT: Duration = Duration::from_secs(30);
const MAX_TRACKS: usize = 512;
const MAX_CHAPTERS: usize = 2000;
/// How often the connector hears about playback while it plays.
const NOTIFY_EVERY: Duration = Duration::from_secs(15);
/// Rates the player accepts.
const RATE: (f64, f64) = (0.5, 3.0);

#[derive(Clone)]
struct Track {
    token: String,
    url: reqwest::Url,
    /// Where it starts in the book, and how long it is, in seconds.
    start: f64,
    duration: f64,
    size: Option<u64>,
    mime: Option<String>,
    part: Part,
}

/// What a token answers: a file streamed in blocks, an HLS playlist (rewritten to this
/// scheme's tokens, kept whole), or one of that playlist's segments.
#[derive(Clone)]
enum Part {
    File,
    Playlist(Arc<String>),
    Segment,
}

struct Session {
    id: String,
    kind: String,
    feed: String,
    target: Option<Target>,
    auth: Auth,
    tracks: Vec<Track>,
    /// The package's own name for what plays, such as its server's session ID.
    key: String,
    meta: Value,
    /// The latest state the player reported, as views and the connector see it.
    state: Value,
    /// Seconds actually listened since the connector last heard.
    listened: f64,
    notified: Instant,
    notified_status: String,
    /// Stopped: kept for its state, but nothing plays and its tokens are dead.
    done: bool,
    /// Ended, stopped or failed: the feed no longer needs to stay open for it.
    idle: bool,
    /// Why the last read from the server failed, which the player's error reports.
    failure: Option<String>,
    /// The segments of an HLS track's playlist, by token.
    segments: Vec<Track>,
}

static SESSION: LazyLock<Mutex<Option<Session>>> = LazyLock::new(Default::default);
/// Blocks by (token, index), least recently used first.
static CACHE: LazyLock<Mutex<VecDeque<((String, u64), Arc<Vec<u8>>)>>> = LazyLock::new(Default::default);
static READING: LazyLock<Mutex<HashSet<(String, u64)>>> = LazyLock::new(Default::default);

fn random_id() -> String {
    use ring::rand::SecureRandom;
    let mut bytes = [0u8; 24];
    ring::rand::SystemRandom::new().fill(&mut bytes).expect("system randomness");
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn text(v: Option<&Value>, max: usize) -> String {
    v.and_then(Value::as_str).unwrap_or("").chars().filter(|c| !c.is_control()).take(max).collect()
}
fn seconds(v: Option<&Value>) -> f64 {
    v.and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0).unwrap_or(0.0)
}

/// What a view may say about what plays: a title, an artist, an album and chapters, as
/// plain text and numbers. Shown in the player and in macOS's Now Playing.
pub(crate) fn clean_meta(meta: &Value) -> Value {
    let chapters: Vec<Value> = meta.get("chapters").and_then(Value::as_array).map(|list| list.iter().take(MAX_CHAPTERS).filter_map(|c| {
        let (start, end) = (seconds(c.get("start")), seconds(c.get("end")));
        (end > start).then(|| json!({"start": start, "end": end, "title": text(c.get("title"), 160)}))
    }).collect()).unwrap_or_default();
    json!({"title": text(meta.get("title"), 200), "artist": text(meta.get("artist"), 200), "album": text(meta.get("album"), 200), "chapters": chapters})
}

/// Which track holds `position` seconds into the book, and how far into it.
pub(crate) fn locate(tracks: &[(f64, f64)], position: f64) -> Option<(usize, f64)> {
    if tracks.is_empty() { return None; }
    let i = tracks.iter().rposition(|(start, _)| *start <= position).unwrap_or(0);
    let (start, duration) = tracks[i];
    Some((i, (position - start).clamp(0.0, duration.max(0.0))))
}

/// The most one answer carries: enough for the index of a very long book.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;

/// Whether a Range header names its end (`bytes=a-b`), not "from here on" or a suffix.
pub(crate) fn closed_range(header: Option<&str>) -> bool {
    header.and_then(|h| h.trim().strip_prefix("bytes=")).and_then(|r| r.split_once('-'))
        .is_some_and(|(a, b)| !a.trim().is_empty() && !b.trim().is_empty() && !b.contains(','))
}

/// The block holding byte `at`, and the bytes of it an answer for `start..=end` carries.
pub(crate) fn plan(start: u64, end: u64) -> (u64, u64, u64) {
    let block = start / BLOCK;
    let block_end = (block + 1) * BLOCK - 1;
    (block, start, end.min(block_end))
}

fn feed_kind(id: &str, viewer: &str) -> Result<(String, Option<Connection>), String> {
    package_connector::feed_connection(id, viewer, None)
}

fn emit_command(app: &tauri::AppHandle, command: Value) -> Result<(), String> {
    ensure_window(app)?;
    app.emit_to(WINDOW, "package-audio-command", command).map_err(|e| e.to_string())
}

/// The hidden window the player lives in: made when audio first plays, never shown.
pub(crate) fn ensure_window(app: &tauri::AppHandle) -> Result<(), String> {
    if app.get_webview_window(WINDOW).is_none() {
        tauri::WebviewWindowBuilder::new(app, WINDOW, tauri::WebviewUrl::App("audio.html".into()))
            .title("Campo-Deck Audio").visible(false).focused(false).skip_taskbar(true)
            // A hidden window's web process is suspended between commands; the player's
            // timers (the sleep timer, reports) and its loads must keep running.
            .background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
            .build().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[derive(Deserialize)]
pub struct TrackArg {
    path: String,
    duration: f64,
}

/// Play a book: its tracks (paths the manifest's `media` routes allow, in order, each
/// with its length in seconds), where to start, how fast, what to call it, and the
/// package's own key for it. Replaces whatever played before.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn package_audio_open(app: tauri::AppHandle, id: String, viewer: String, tracks: Vec<TrackArg>, position: Option<f64>, rate: Option<f64>,
    meta: Option<Value>, key: Option<String>, connection: Option<usize>) -> Result<Value, String> {
    let (kind, _) = feed_kind(&id, &viewer)?;
    let connection = package_connector::feed_connection(&id, &viewer, connection)?.1;
    let manifest = package_connector::installed_manifest(&kind)?;
    if !manifest.permissions.contains(&Permission::Audio) {
        return Err("This widget didn’t declare the audio permission.".into());
    }
    if tracks.is_empty() || tracks.len() > MAX_TRACKS {
        return Err(format!("Give 1 to {MAX_TRACKS} tracks."));
    }
    let target = connection.as_ref().map(|c| Target::new(&kind, &c.address)).transpose()?;
    let auth = manifest.auth_for(connection.as_ref().and_then(|c| c.source_type.as_deref()));
    let mut list = Vec::with_capacity(tracks.len());
    let mut segments = Vec::new();
    let mut start = 0.0;
    for t in &tracks {
        if !t.duration.is_finite() || t.duration <= 0.0 || t.duration > 200.0 * 3600.0 {
            return Err("Each track needs its length in seconds.".into());
        }
        let url = crate::package_media::declared_url(&manifest, &manifest.media, "audio file", target.as_ref(), &t.path)?;
        let token = random_id();
        if url.path().ends_with(".m3u8") {
            // A server converting as it plays (HLS): the playlist is read now, its segments
            // checked against the manifest's `media` routes and given tokens of their own.
            let target = target.as_ref().ok_or("Choose a connection for this widget.")?;
            let text = read_playlist(&kind, target, &auth, url.clone()).await?;
            let (rewritten, parts) = rewrite_playlist(&text, &url, &target.base, |path| {
                crate::package_media::declared_url(&manifest, &manifest.media, "audio file", Some(target), path)
            })?;
            if segments.len() + parts.len() > MAX_SEGMENTS {
                return Err("That stream has too many segments.".into());
            }
            for (token, url) in parts {
                segments.push(Track { token, url, start: 0.0, duration: 0.0, size: None, mime: None, part: Part::Segment });
            }
            let size = rewritten.len() as u64;
            list.push(Track { token, url, start, duration: t.duration, size: Some(size), mime: Some(PLAYLIST.into()), part: Part::Playlist(Arc::new(rewritten)) });
        } else {
            list.push(Track { token, url, start, duration: t.duration, size: None, mime: None, part: Part::File });
        }
        start += t.duration;
    }
    let total = start;
    let rate = rate.filter(|r| r.is_finite()).unwrap_or(1.0).clamp(RATE.0, RATE.1);
    let position = position.filter(|p| p.is_finite()).unwrap_or(0.0).clamp(0.0, total);
    let meta = clean_meta(meta.as_ref().unwrap_or(&Value::Null));
    let key: String = key.unwrap_or_default().chars().filter(|c| !c.is_control()).take(200).collect();
    let session = random_id();
    // Check the first track it will play is audio before anything starts.
    let at = locate(&list.iter().map(|t| (t.start, t.duration)).collect::<Vec<_>>(), position).map_or(0, |(i, _)| i);
    if matches!(list[at].part, Part::File) {
        let probe = package_connector::open_range(&kind, target.as_ref(), &auth, list[at].url.clone(), 0, 63, None, "audio/*", READ_TIMEOUT).await?;
        let mime = audio_kind(&probe.bytes)?;
        list[at].size = Some(probe.size);
        list[at].mime = Some(audio_mime(mime).into());
    }
    let previous = {
        let mut slot = SESSION.lock().unwrap();
        let previous = slot.take().filter(|s| !s.done).map(|s| (s.feed, s.key, s.state));
        *slot = Some(Session { id: session.clone(), kind: kind.clone(), feed: id, target, auth, tracks: list.clone(), key: key.clone(), meta: meta.clone(),
            state: json!({"status": "loading", "position": position, "duration": total, "rate": rate}), listened: 0.0,
            notified: Instant::now(), notified_status: String::new(), done: false, idle: false, failure: None, segments });
        previous
    };
    CACHE.lock().unwrap().clear();
    // Whatever played before stops, and its package hears so.
    if let Some((feed, old_key, state)) = previous {
        let mut stopped = state;
        stopped["status"] = json!("stopped");
        notify_connector(&feed, &old_key, &stopped, 0.0);
    }
    let tracks: Vec<Value> = list.iter().map(|t| json!({"url": format!("{BASE}{}", t.token), "start": t.start, "duration": t.duration})).collect();
    emit_command(&app, json!({"op": "load", "session": session, "tracks": tracks, "position": position, "rate": rate, "meta": meta}))?;
    Ok(json!({"session": session, "duration": total}))
}

const PLAYLIST: &str = "application/vnd.apple.mpegurl";
const MAX_PLAYLIST: u64 = 2 * 1024 * 1024;
const MAX_SEGMENTS: usize = 20_000;

/// Read an HLS playlist with the connection's credential, masked like any reply.
async fn read_playlist(kind: &str, target: &Target, auth: &Auth, url: reqwest::Url) -> Result<String, String> {
    let request = package_connector::Request { url, method: "GET".into(), headers: vec![("Accept".into(), format!("{PLAYLIST}, audio/mpegurl"))],
        body: None, timeout: Some(READ_TIMEOUT), range: None };
    let mut reply = package_connector::open(kind, Some(target), auth, request).await?;
    if reply.status != 200 {
        return Err(format!("The server returned HTTP {} for the stream.", reply.status));
    }
    let mut masker = reply.masker();
    let mut body = Vec::new();
    while let Some(piece) = reply.chunk().await? {
        body.extend(masker.push(&piece));
        if body.len() as u64 > MAX_PLAYLIST { return Err("That stream’s playlist is too large.".into()); }
    }
    body.extend(masker.finish());
    String::from_utf8(body).map_err(|_| "That stream’s playlist isn’t text.".to_string())
}

/// Point an HLS media playlist's segments (and an fMP4 init section) at this scheme's
/// tokens. Each URI is resolved against the playlist and must lie under the connection's
/// address and match `declare` (the manifest's `media` routes). A master playlist, an
/// encrypted one, or a URI elsewhere is refused.
fn rewrite_playlist(text: &str, playlist: &reqwest::Url, base: &reqwest::Url,
    declare: impl Fn(&str) -> Result<reqwest::Url, String>) -> Result<(String, Vec<(String, reqwest::Url)>), String> {
    if !text.trim_start().starts_with("#EXTM3U") {
        return Err("That isn’t a stream playlist.".into());
    }
    let mut parts = Vec::new();
    let mut resolve = |uri: &str| -> Result<String, String> {
        let full = playlist.join(uri.trim()).map_err(|_| "A stream segment has an address Campo-Deck can’t read.".to_string())?;
        let path = full.as_str().strip_prefix(base.as_str()).filter(|_| full.origin() == base.origin())
            .ok_or("A stream segment is outside this connection.")?;
        let url = declare(path)?;
        let token = random_id();
        parts.push((token.clone(), url));
        Ok(format!("{BASE}{token}"))
    };
    let mut out = String::with_capacity(text.len() + 64);
    for line in text.lines() {
        let line = line.trim_end();
        if line.starts_with("#EXT-X-STREAM-INF") || line.starts_with("#EXT-X-I-FRAME-STREAM-INF") {
            return Err("Ask the server for one rendition, not a choice of them.".into());
        }
        if line.starts_with("#EXT-X-KEY") && !line.contains("METHOD=NONE") {
            return Err("That stream is encrypted.".into());
        }
        if let Some(rest) = line.strip_prefix("#EXT-X-MAP:") {
            let uri = rest.split("URI=\"").nth(1).and_then(|r| r.split('"').next()).ok_or("A stream's init section has no address.")?;
            out.push_str(&format!("#EXT-X-MAP:URI=\"{}\"", resolve(uri)?));
        } else if line.is_empty() || line.starts_with('#') {
            out.push_str(line);
        } else {
            out.push_str(&resolve(line)?);
        }
        out.push('\n');
    }
    Ok((out, parts))
}

/// What an HLS segment's first bytes say it is: MPEG-TS, fragmented MP4, or ADTS AAC.
fn segment_kind(head: &[u8]) -> Option<&'static str> {
    match head {
        [0x47, ..] => Some("video/mp2t"),
        [_, _, _, _, b's' | b'f' | b'm', b't' | b'y' | b'o', b'y' | b'o', b'p' | b'f', ..] => Some("audio/mp4"),
        [_, _, _, _, b's', b'i', b'd', b'x', ..] => Some("audio/mp4"),
        [0xff, 0xf1 | 0xf9, ..] => Some("audio/aac"),
        [b'I', b'D', b'3', ..] => Some("audio/aac"),
        _ => None,
    }
}

/// Why a Matroska track won't play, naming the computer as each system's Settings does.
#[cfg(target_os = "macos")]
const MATROSKA: &str = "This is a Matroska file (.mka or .mkv), which this Mac’s player can’t play. Convert it to M4B or MP3.";
#[cfg(not(target_os = "macos"))]
const MATROSKA: &str = "This is a Matroska file (.mka or .mkv), which this computer’s player can’t play. Convert it to M4B or MP3.";

/// What a track's first bytes say it is, for the player. Matroska (`.mka`, `.mkv`) shares
/// WebM's EBML header but not its codecs, and WebKit's WebM player fails on it, so its
/// DocType is read and Matroska refused with a reason, before anything plays.
fn audio_kind(head: &[u8]) -> Result<&'static str, String> {
    let kind = crate::package_playback::media_kind(head)
        .ok_or("That isn’t an audio file Campo-Deck plays (MP3, M4A/M4B, AAC, FLAC, Ogg or WAV).")?;
    if kind == "video/webm" && ebml_doctype(head).as_deref() != Some("webm") {
        return Err(MATROSKA.into());
    }
    Ok(kind)
}

/// An EBML header's DocType ("webm", "matroska"), if it's in these bytes.
fn ebml_doctype(head: &[u8]) -> Option<String> {
    let at = head.windows(2).position(|w| w == [0x42, 0x82])? + 2;
    let size = *head.get(at)?;
    if size & 0x80 == 0 { return None; } // only a one-byte size, as every muxer writes it
    let len = (size & 0x7f) as usize;
    let text = head.get(at + 1..at + 1 + len)?;
    std::str::from_utf8(text).ok().map(str::to_string)
}

/// The type the player is told: audio/* even for an MP4 container.
fn audio_mime(kind: &str) -> &str {
    if kind == "video/mp4" { "audio/mp4" } else { kind }
}

/// Control what plays: play, pause, seek (seconds into the book), skip (seconds, ±),
/// rate, sleep (minutes, or none) and stop. Only the package that started it may.
// Async because it can build the player's window; see `package_audio_open`.
#[tauri::command]
pub async fn package_audio_control(app: tauri::AppHandle, id: String, viewer: String, op: String, value: Option<Value>) -> Result<Value, String> {
    let (kind, _) = feed_kind(&id, &viewer)?;
    let session = {
        let slot = SESSION.lock().unwrap();
        let s = slot.as_ref().filter(|s| s.kind == kind && !s.done).ok_or("Nothing of this widget’s is playing.")?;
        s.id.clone()
    };
    let value = match op.as_str() {
        "play" | "pause" | "stop" => Value::Null,
        "seek" => json!(seconds(value.as_ref())),
        "skip" => json!(value.as_ref().and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(0.0).clamp(-3600.0, 3600.0)),
        "rate" => json!(value.as_ref().and_then(Value::as_f64).filter(|n| n.is_finite()).unwrap_or(1.0).clamp(RATE.0, RATE.1)),
        // Minutes from now, or none to cancel.
        "sleep" => value.as_ref().and_then(Value::as_f64).filter(|n| n.is_finite() && *n > 0.0).map_or(Value::Null, |m| json!(m.min(24.0 * 60.0))),
        _ => return Err("Unknown audio control.".into()),
    };
    emit_command(&app, json!({"op": op, "session": session, "value": value}))?;
    Ok(json!(true))
}

/// The state of what plays, for a view of the package that started it; null otherwise.
#[tauri::command]
pub fn package_audio_state(id: String, viewer: String) -> Result<Value, String> {
    let (kind, _) = feed_kind(&id, &viewer)?;
    Ok(SESSION.lock().unwrap().as_ref().filter(|s| s.kind == kind).map_or(Value::Null, public_state))
}

fn public_state(s: &Session) -> Value {
    let mut state = s.state.clone();
    state["key"] = json!(s.key);
    state["meta"] = s.meta.clone();
    state
}

/// The player's report: from the audio window only.
#[tauri::command]
pub fn package_audio_report(app: tauri::AppHandle, window: tauri::WebviewWindow, session: String, state: Value) -> Result<(), String> {
    if window.label() != WINDOW {
        return Err("Only the player reports.".into());
    }
    let status = text(state.get("status"), 16);
    if !["loading", "playing", "paused", "ended", "stopped", "error"].contains(&status.as_str()) {
        return Err("Unknown status.".into());
    }
    let mut clean = json!({
        "status": status,
        "position": seconds(state.get("position")),
        "duration": seconds(state.get("duration")),
        "rate": state.get("rate").and_then(Value::as_f64).filter(|r| r.is_finite()).unwrap_or(1.0).clamp(RATE.0, RATE.1),
        "sleep": state.get("sleep").and_then(Value::as_f64).filter(|n| n.is_finite() && *n >= 0.0),
        "error": text(state.get("error"), 200),
    });
    let listened = seconds(state.get("listened")).min(120.0);
    let (kind, feed, key, view_state, tell) = {
        let mut slot = SESSION.lock().unwrap();
        let Some(s) = slot.as_mut().filter(|s| s.id == session) else { return Ok(()) };
        // The player only knows its stream failed; Rust knows why.
        if status == "error" {
            if let Some(why) = &s.failure { clean["error"] = json!(why); }
        } else if status == "playing" {
            s.failure = None;
        }
        s.state = clean.clone();
        s.listened += listened;
        let finished = matches!(status.as_str(), "ended" | "stopped" | "error");
        s.idle = finished;
        let tell = status != s.notified_status || s.notified.elapsed() >= NOTIFY_EVERY || finished;
        let heard = if tell { std::mem::take(&mut s.listened) } else { 0.0 };
        if tell { s.notified = Instant::now(); s.notified_status = status.clone(); }
        if status == "stopped" { s.done = true; }
        (s.kind.clone(), s.feed.clone(), s.key.clone(), public_state(s), tell.then_some(heard))
    };
    if let Some(heard) = tell {
        notify_connector(&feed, &key, &clean, heard);
    }
    let _ = app.emit("package-audio-state", json!({"kind": kind, "state": view_state}));
    Ok(())
}

fn notify_connector(feed: &str, key: &str, state: &Value, listened: f64) {
    let mut event = state.clone();
    event["key"] = json!(key);
    event["listened"] = json!((listened * 1000.0).round() / 1000.0);
    package_connector::notify_audio(feed, event);
}

/// The feed whose package is playing keeps its connector running with no view open.
pub(crate) fn holds(feed: &str) -> bool {
    SESSION.lock().unwrap().as_ref().is_some_and(|s| s.feed == feed && !s.idle)
}

/// A package was removed: stop its audio.
pub(crate) fn forget(app: &tauri::AppHandle, kind: &str) {
    let id = {
        let mut slot = SESSION.lock().unwrap();
        let Some(s) = slot.as_ref().filter(|s| s.kind == kind) else { return };
        let id = s.id.clone();
        *slot = None;
        id
    };
    CACHE.lock().unwrap().clear();
    let _ = app.emit_to(WINDOW, "package-audio-command", json!({"op": "stop", "session": id, "value": null}));
}

// ------------------------------------------------------------ the scheme --

fn cached(key: &(String, u64)) -> Option<Arc<Vec<u8>>> {
    let mut cache = CACHE.lock().unwrap();
    let at = cache.iter().position(|(k, _)| k == key)?;
    let entry = cache.remove(at)?;
    let bytes = entry.1.clone();
    cache.push_back(entry);
    Some(bytes)
}
fn keep(key: (String, u64), bytes: Arc<Vec<u8>>) {
    let mut cache = CACHE.lock().unwrap();
    cache.retain(|(k, _)| *k != key);
    cache.push_back((key, bytes));
    while cache.len() > CACHE_BLOCKS { cache.pop_front(); }
}

struct Source {
    kind: String,
    target: Option<Target>,
    auth: Auth,
    track: Track,
}

fn source(token: &str) -> Option<Source> {
    let slot = SESSION.lock().unwrap();
    let s = slot.as_ref().filter(|s| !s.done)?;
    let track = s.tracks.iter().chain(s.segments.iter()).find(|t| t.token == token)?.clone();
    Some(Source { kind: s.kind.clone(), target: s.target.clone(), auth: s.auth.clone(), track })
}

fn learned(token: &str, size: u64, mime: Option<String>) {
    if let Some(s) = SESSION.lock().unwrap().as_mut() {
        if let Some(t) = s.tracks.iter_mut().chain(s.segments.iter_mut()).find(|t| t.token == token) {
            t.size = Some(size);
            if mime.is_some() { t.mime = mime; }
        }
    }
}

/// One block of a track, from memory or the server. Block 0 also proves the track is
/// audio: anything else is refused before a byte of it plays.
async fn block(src: &Source, index: u64) -> Result<(Arc<Vec<u8>>, u64, String), String> {
    let key = (src.track.token.clone(), index);
    let deadline = Instant::now() + READ_TIMEOUT;
    loop {
        if let Some(bytes) = cached(&key) {
            let t = source(&src.track.token).map(|s| s.track).unwrap_or_else(|| src.track.clone());
            return Ok((bytes, t.size.unwrap_or(0), t.mime.unwrap_or_else(|| "audio/mpeg".into())));
        }
        let claimed = {
            let mut reading = READING.lock().unwrap();
            if reading.contains(&key) { false } else if reading.len() >= READS { false } else { reading.insert(key.clone()); true }
        };
        if claimed { break; }
        if Instant::now() > deadline { return Err("The server is slow to answer.".into()); }
        tokio::time::sleep(Duration::from_millis(40)).await;
    }
    let result = async {
        if src.track.mime.is_none() && index > 0 {
            // A track first played from its middle: check its start first.
            Box::pin(block(src, 0)).await?;
        }
        let t = source(&src.track.token).map(|s| s.track).unwrap_or_else(|| src.track.clone());
        let ranged = package_connector::open_range(&src.kind, src.target.as_ref(), &src.auth, t.url.clone(), index * BLOCK, (index + 1) * BLOCK - 1,
            t.size, "audio/*", READ_TIMEOUT).await?;
        let mime = if index == 0 {
            if matches!(t.part, Part::Segment) {
                Some(segment_kind(&ranged.bytes).ok_or("A segment of that stream isn’t audio Campo-Deck plays.")?.to_string())
            } else {
                Some(audio_mime(audio_kind(&ranged.bytes)?).to_string())
            }
        } else { None };
        learned(&t.token, ranged.size, mime);
        let bytes = Arc::new(ranged.bytes);
        keep(key.clone(), bytes.clone());
        let t = source(&src.track.token).map(|s| s.track).unwrap_or(t);
        Ok((bytes, ranged.size, t.mime.unwrap_or_else(|| "audio/mpeg".into())))
    }.await;
    READING.lock().unwrap().remove(&key);
    result
}

/// A read for the player failed: keep the reason for the player's error, log it where the
/// widget's page in Settings shows it, and answer 502. Reasons are fixed text, never a URL.
fn failed(src: &Source, token: &str, reason: &str) -> (u16, Vec<(&'static str, String)>, Vec<u8>) {
    let reason: String = reason.chars().take(200).collect();
    if let Some(s) = SESSION.lock().unwrap().as_mut().filter(|s| s.tracks.iter().chain(s.segments.iter()).any(|t| t.token == token)) {
        s.failure = Some(reason.clone());
    }
    package_connector::log_line(&src.kind, "error", &format!("Audio: {reason}"));
    #[cfg(not(test))]
    crate::log(&format!("audio: {} couldn’t read a block: {reason}", src.kind));
    (502, vec![], vec![])
}

/// Answer the player's request for `/<token>` with the bytes it asked for, one block at a
/// time, and read the next block ahead.
pub async fn serve(path: &str, range_header: Option<String>) -> (u16, Vec<(&'static str, String)>, Vec<u8>) {
    let token = path.trim_start_matches('/');
    let Some(src) = source(token) else { return (404, vec![], vec![]) };
    if let Part::Playlist(text) = &src.track.part {
        return (200, vec![("Content-Type", PLAYLIST.into()), ("Cache-Control", "no-store".into()), ("Content-Length", text.len().to_string())],
            text.as_bytes().to_vec());
    }
    let size = match src.track.size {
        Some(size) => size,
        None => match block(&src, 0).await {
            Ok((_, size, _)) => size,
            Err(e) => return failed(&src, token, &e),
        },
    };
    let src = source(token).unwrap_or(src);
    let (start, end) = match crate::package_playback::range(range_header.as_deref(), size) {
        Some(r) => r,
        None if range_header.is_some() => return (416, vec![("Content-Range", format!("bytes */{size}"))], vec![]),
        None => (0, size.saturating_sub(1)),
    };
    // An open range ("from here on") gets the rest of one block: the player asks again as it
    // plays. A range with an end is answered whole, block by block: AVFoundation asks for an
    // MP4's index (several MiB in a long book) in one request, and gives the file up as
    // unplayable when the answer is shorter than what it asked for.
    let whole = closed_range(range_header.as_deref());
    let (index, start, block_end) = plan(start, end);
    let end = if whole { end.min(start + MAX_ANSWER - 1) } else { block_end };
    let mut body = Vec::with_capacity((end - start + 1) as usize);
    let (mut at, mut mime, mut index) = (start, String::new(), index);
    while at <= end {
        let (bytes, _, kind) = match block(&src, index).await {
            Ok(b) => b,
            Err(e) => return failed(&src, token, &e),
        };
        let offset = (at - index * BLOCK) as usize;
        let last = ((end.min((index + 1) * BLOCK - 1) - index * BLOCK) as usize).min(bytes.len().saturating_sub(1));
        if offset >= bytes.len() { break; }
        body.extend_from_slice(&bytes[offset..=last]);
        at = index * BLOCK + last as u64 + 1;
        if mime.is_empty() { mime = kind; }
        if bytes.len() < BLOCK as usize { break; }
        index += 1;
    }
    if body.is_empty() { return (416, vec![("Content-Range", format!("bytes */{size}"))], vec![]); }
    let index = (start + body.len() as u64 - 1) / BLOCK;
    let end = start + body.len() as u64 - 1;
    // Read ahead: the next block of this track, while the player plays this one.
    if (index + 1) * BLOCK < size && cached(&(token.to_string(), index + 1)).is_none() {
        let ahead = Source { kind: src.kind.clone(), target: src.target.clone(), auth: src.auth.clone(), track: src.track.clone() };
        tauri::async_runtime::spawn(async move { let _ = block(&ahead, index + 1).await; });
    }
    (206, vec![("Content-Type", mime), ("Accept-Ranges", "bytes".into()), ("Cache-Control", "no-store".into()),
        ("Content-Range", format!("bytes {start}-{end}/{size}")), ("Content-Length", body.len().to_string())], body)
}

/// The scheme handler: only the audio window may ask, and the answer comes off WebKit's thread.
pub fn handle<R: tauri::Runtime>(ctx: tauri::UriSchemeContext<'_, R>, request: tauri::http::Request<Vec<u8>>, responder: tauri::UriSchemeResponder) {
    let allowed = ctx.webview_label() == WINDOW;
    let path = request.uri().path().to_string();
    let range = request.headers().get("range").and_then(|v| v.to_str().ok()).map(str::to_string);
    tauri::async_runtime::spawn(async move {
        let (status, headers, body) = if allowed { serve(&path, range).await } else { (403, vec![], vec![]) };
        let mut builder = tauri::http::Response::builder().status(status).header("X-Content-Type-Options", "nosniff");
        for (name, value) in headers { builder = builder.header(name, value); }
        responder.respond(builder.body(body).unwrap());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_lands_in_its_track() {
        let tracks = [(0.0, 600.0), (600.0, 900.0), (1500.0, 300.0)];
        assert_eq!(locate(&tracks, 0.0), Some((0, 0.0)));
        assert_eq!(locate(&tracks, 650.5), Some((1, 50.5)));
        assert_eq!(locate(&tracks, 1500.0), Some((2, 0.0)));
        assert_eq!(locate(&tracks, 99_999.0), Some((2, 300.0)), "past the end: the last track's end");
        assert_eq!(locate(&[], 3.0), None);
    }

    #[test]
    fn answers_stay_inside_one_block() {
        assert_eq!(plan(0, 1), (0, 0, 1));
        assert_eq!(plan(0, u64::MAX), (0, 0, BLOCK - 1), "an open range gets one block");
        assert_eq!(plan(BLOCK + 5, 3 * BLOCK), (1, BLOCK + 5, 2 * BLOCK - 1));
    }

    #[test]
    fn what_a_view_says_about_a_book_is_plain_and_bounded() {
        let long = "x".repeat(500);
        let meta = json!({"title": format!("A\u{0007}{long}"), "artist": 5, "chapters": [
            {"start": 0, "end": 60, "title": "One"}, {"start": 60, "end": 30, "title": "backwards"}, {"start": -5, "end": 9, "title": "Neg"}]});
        let clean = clean_meta(&meta);
        assert_eq!(clean["title"].as_str().unwrap().chars().count(), 200);
        assert!(!clean["title"].as_str().unwrap().contains('\u{0007}'));
        assert_eq!(clean["artist"], "");
        assert_eq!(clean["chapters"].as_array().unwrap().len(), 2, "a chapter that ends before it starts is dropped");
        let many = json!({"chapters": (0..3000).map(|i| json!({"start": i, "end": i + 1, "title": ""})).collect::<Vec<_>>()});
        assert_eq!(clean_meta(&many)["chapters"].as_array().unwrap().len(), MAX_CHAPTERS);
    }

    #[test]
    fn the_block_cache_stays_bounded_and_keeps_the_latest() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        CACHE.lock().unwrap().clear();
        for i in 0..(CACHE_BLOCKS as u64 + 5) { keep(("t".into(), i), Arc::new(vec![i as u8])); }
        assert_eq!(CACHE.lock().unwrap().len(), CACHE_BLOCKS);
        assert!(cached(&("t".into(), 0)).is_none(), "oldest out first");
        assert!(cached(&("t".into(), CACHE_BLOCKS as u64 + 4)).is_some());
        CACHE.lock().unwrap().clear();
    }

    /// A file server that answers byte ranges and records the largest answer it sent.
    fn file_server(file: Vec<u8>, sent: Arc<Mutex<Vec<(u64, u64)>>>) -> reqwest::Url {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = reqwest::Url::parse(&format!("http://{}/api/items/1/file/2", listener.local_addr().unwrap())).unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { return };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let size = file.len() as u64;
                let (a, b) = head.lines().find_map(|l| l.strip_prefix("range: bytes=")).and_then(|r| {
                    let (a, b) = r.trim().split_once('-')?;
                    Some((a.parse::<u64>().ok()?, b.parse::<u64>().map_or(size - 1, |b| b.min(size - 1))))
                }).unwrap_or((0, size - 1));
                sent.lock().unwrap().push((a, b));
                let head = format!("HTTP/1.1 206 Partial Content\r\nContent-Type: audio/mp4\r\nContent-Range: bytes {a}-{b}/{size}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b - a + 1);
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&file[a as usize..=b as usize]);
            }
        });
        url
    }

    /// Tests that set the one global session take turns.
    static TURN: Mutex<()> = Mutex::new(());

    fn session_with(url: reqwest::Url, token: &str) {
        *SESSION.lock().unwrap() = Some(Session { id: "s".into(), kind: "plugin.x".into(), feed: "f".into(), target: None, auth: Auth::None,
            tracks: vec![Track { token: token.into(), url, start: 0.0, duration: 3600.0, size: None, mime: None, part: Part::File }], key: "k".into(), meta: json!({}),
            state: json!({}), listened: 0.0, notified: Instant::now(), notified_status: String::new(), done: false, idle: false, failure: None, segments: vec![] });
        CACHE.lock().unwrap().clear();
    }

    #[test]
    fn the_player_streams_a_long_book_a_block_at_a_time_and_never_the_whole_file() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        // A 6 MB "book": an MP4 (M4B) header, then bytes that say where they are.
        let mut file = b"\0\0\0\x1cftypM4B \0\0\x02\0M4B isommp42".to_vec();
        file.extend((file.len() as u32..6_000_000).map(|i| (i % 241) as u8));
        let sent = Arc::new(Mutex::new(Vec::new()));
        let url = file_server(file.clone(), sent.clone());
        session_with(url, "tok-stream");
        let serve = |range: &str| tauri::async_runtime::block_on(serve("/tok-stream", Some(range.into())));
        // WebKit's first ask, then a seek far into the book, as the spike played it.
        let (status, headers, body) = serve("bytes=0-1");
        assert_eq!((status, body.as_slice()), (206, &file[..2]));
        assert!(headers.contains(&("Content-Type", "audio/mp4".to_string())), "an M4B plays as audio");
        assert!(headers.contains(&("Content-Range", "bytes 0-1/6000000".to_string())));
        let (status, headers, body) = serve("bytes=4500000-");
        assert_eq!(status, 206);
        assert_eq!(body.len() as u64, BLOCK - (4_500_000 % BLOCK), "an open range gets the rest of one block");
        assert_eq!(body, file[4_500_000..4_500_000 + body.len()]);
        assert!(headers.contains(&("Content-Range", format!("bytes 4500000-{}/6000000", 4_500_000 + body.len() - 1))));
        std::thread::sleep(Duration::from_millis(300)); // let the read-ahead land
        let largest = sent.lock().unwrap().iter().map(|(a, b)| b - a + 1).max().unwrap();
        assert!(largest <= BLOCK + 2 * package_connector::RANGE_MARGIN, "no request reads more than a block and its margins ({largest})");
        // A range with an end is answered whole, across blocks: an MP4's index is asked for at once.
        let (status, headers, body) = serve("bytes=1000000-3500000");
        assert_eq!((status, body.len()), (206, 2_500_001));
        assert_eq!(body, file[1_000_000..=3_500_000]);
        assert!(headers.contains(&("Content-Range", "bytes 1000000-3500000/6000000".to_string())));
        let largest = sent.lock().unwrap().iter().map(|(a, b)| b - a + 1).max().unwrap();
        assert!(largest <= BLOCK + 2 * package_connector::RANGE_MARGIN, "still read from the server a block at a time ({largest})");
        std::thread::sleep(Duration::from_millis(300));
        let before = sent.lock().unwrap().len();
        let (_, _, next) = serve("bytes=5242880-5242889");
        assert_eq!(next, file[5_242_880..5_242_890]);
        assert_eq!(sent.lock().unwrap().len(), before, "the next block was already read ahead");
        *SESSION.lock().unwrap() = None;
    }

    #[test]
    fn a_track_first_played_from_its_middle_is_checked_and_a_web_page_is_refused() {
        let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
        let page = b"<!doctype html><html><body>Sign in</body></html>".repeat(40_000);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let url = file_server(page, sent.clone());
        session_with(url, "tok-page");
        let (status, _, body) = tauri::async_runtime::block_on(serve("/tok-page", Some("bytes=1500000-".into())));
        assert_eq!((status, body.len()), (502, 0), "nothing of a web page plays, even from its middle");
        assert!(sent.lock().unwrap().iter().any(|(a, _)| *a == 0), "the track's start was checked first");
        let failure = SESSION.lock().unwrap().as_ref().and_then(|s| s.failure.clone());
        assert!(failure.is_some_and(|f| f.starts_with("That isn’t an audio file Campo-Deck plays")), "the reason is kept for the player's error");
        assert!(package_connector::logs_for("plugin.x").iter().any(|l| l.level == "error" && l.text.contains("isn’t an audio file")),
            "and shown on the widget's page");
        *SESSION.lock().unwrap() = None;
    }

    #[test]
    fn matroska_is_refused_with_a_reason_and_webm_plays() {
        let header = |doc: &str| {
            let mut h = vec![0x1a, 0x45, 0xdf, 0xa3, 0x9f, 0x42, 0x86, 0x81, 0x01, 0x42, 0xf7, 0x81, 0x01, 0x42, 0x82, 0x80 | doc.len() as u8];
            h.extend_from_slice(doc.as_bytes());
            h.resize(64, 0);
            h
        };
        assert_eq!(audio_kind(&header("webm")), Ok("video/webm"));
        assert!(audio_kind(&header("matroska")).unwrap_err().contains("Matroska"));
        let computer = if cfg!(target_os = "macos") { "this Mac’s player" } else { "this computer’s player" };
        assert!(audio_kind(&header("matroska")).unwrap_err().contains(computer));
        assert!(audio_kind(&[0x1a, 0x45, 0xdf, 0xa3, 0x80]).is_err(), "no DocType to read: not played as WebM");
        assert_eq!(audio_kind(b"ID3\x03\0\0\0\0\0\0"), Ok("audio/mpeg"));
    }

    #[test]
    fn an_hls_playlist_points_its_segments_at_tokens_and_stays_on_the_connection() {
        let base = reqwest::Url::parse("http://abs.test/audiobookshelf/").unwrap();
        let list = base.join("hls/s1/output.m3u8").unwrap();
        let declare = |path: &str| if path.starts_with("hls/") { Ok(base.join(path).unwrap()) } else { Err(format!("not declared: {path}")) };
        let text = "#EXTM3U\n#EXT-X-VERSION:3\n#EXT-X-MAP:URI=\"init.mp4\"\n#EXTINF:6.0,\noutput-0.ts\n#EXTINF:6.0,\n/audiobookshelf/hls/s1/output-1.ts\n#EXT-X-ENDLIST\n";
        let (out, parts) = rewrite_playlist(text, &list, &base, declare).unwrap();
        let urls: Vec<String> = parts.iter().map(|(_, u)| u.to_string()).collect();
        assert_eq!(urls, ["http://abs.test/audiobookshelf/hls/s1/init.mp4", "http://abs.test/audiobookshelf/hls/s1/output-0.ts",
            "http://abs.test/audiobookshelf/hls/s1/output-1.ts"]);
        assert!(!out.contains("output-") && !out.contains("init.mp4"), "no server address reaches the player");
        assert_eq!(out.matches(BASE).count(), 3);
        assert!(out.contains("#EXTINF:6.0,") && out.contains("#EXT-X-ENDLIST"));
        for (bad, why) in [
            ("#EXTM3U\n#EXTINF:6,\nhttp://elsewhere.test/hls/s1/a.ts\n", "outside"),
            ("#EXTM3U\n#EXTINF:6,\n../../api/me\n", "not declared"),
            ("#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nlow.m3u8\n", "rendition"),
            ("#EXTM3U\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n", "encrypted"),
            ("<html>", "playlist"),
        ] {
            let error = rewrite_playlist(bad, &list, &base, declare).unwrap_err();
            assert!(error.contains(why), "{bad}: {error}");
        }
    }

    #[test]
    fn segments_must_look_like_audio_segments() {
        assert_eq!(segment_kind(&[0x47, 0x40, 0x11]), Some("video/mp2t"));
        assert_eq!(segment_kind(b"\0\0\0\x18stypmsdh"), Some("audio/mp4"));
        assert_eq!(segment_kind(b"\0\0\0\x18ftypiso5"), Some("audio/mp4"));
        assert_eq!(segment_kind(b"\0\0\0\x18moof"), Some("audio/mp4"));
        assert_eq!(segment_kind(b"<html>"), None);
    }

    #[test]
    fn unknown_tokens_get_nothing() {
        let (status, _, body) = tauri::async_runtime::block_on(serve("/nope", Some("bytes=0-1".into())));
        assert_eq!((status, body.len()), (404, 0));
    }
}
