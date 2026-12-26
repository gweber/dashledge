//! The `stream` capability. A package view opens a live route its manifest's `streams`
//! declare, on the placement's connection, and Dashledge relays it to the dashboard over a
//! Tauri channel: binary data as raw bytes, everything else as JSON events. The bridge moves
//! them into the frame by transfer.
//!
//! - A WebSocket (the default) opens with the connection's credential and saved CA through
//!   the connectors' WebSocket client (`websocket.rs`), which masks any echo of the
//!   credential in its frames. Live camera video (go2rtc MSE) plays from it with
//!   `video.srcObject = mediaSource`.
//! - An `"transport": "http"` route is a long-running GET whose body is live audio or video,
//!   such as an IPTV channel as fragmented MP4 or MPEG-TS. It goes through the same request
//!   path as every plugin request (`package_connector::open`), and its body is relayed in
//!   pieces of about 64 KiB, with any echo of the credential masked.
use crate::package_connector::{self, Request, Target};
use crate::package_manifest::{Auth, Permission, Transport};
use serde_json::{json, Map, Value};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::{Duration, Instant},
};
use tauri::async_runtime::JoinHandle;
use tauri::ipc::{Channel, InvokeResponseBody};
use reqwest::Url;

/// Streams one viewer (a placement's frame) may keep open.
const PER_VIEWER: usize = 4;
/// Streams one feed may keep open across all its viewers: every placement that shares the
/// feed's kind, connections and revision, in every window (the Edge and the preview).
const PER_FEED: usize = 16;
/// Every limit error starts with this, so a view can fall back (to snapshots, say) on it.
const LIMIT_PREFIX: &str = "Stream limit:";
const MESSAGE_LIMIT: usize = 64 * 1024;

/// An HTTP stream's reply headers must arrive within this.
const HTTP_ANSWER: Duration = Duration::from_secs(15);
/// An HTTP stream that sends nothing for this long has stalled, and is closed.
const HTTP_STALL: Duration = Duration::from_secs(20);
/// The longest an HTTP stream stays open; a view that still wants it opens it again.
const HTTP_LIFETIME: Duration = Duration::from_secs(24 * 60 * 60);
/// An HTTP stream's body goes to the view in pieces of about this size…
const HTTP_PIECE: usize = 64 * 1024;
/// …or whatever has arrived after this long, so a slow stream isn't held back.
const HTTP_FLUSH: Duration = Duration::from_millis(80);

struct Stream {
    feed: String,
    viewer: String,
    channel: Channel<InvokeResponseBody>,
    transport: Transport,
    /// An HTTP stream's relay, aborted on close so its request ends with it.
    relay: Option<JoinHandle<()>>,
}
static STREAMS: LazyLock<Mutex<HashMap<i64, Stream>>> = LazyLock::new(Default::default);

/// Send a body on a stream's channel. A `close` forgets the stream. False when the stream
/// is gone, or the window that opened it is.
fn emit(socket: i64, body: InvokeResponseBody, closing: bool) -> bool {
    let channel = {
        let mut streams = STREAMS.lock().unwrap();
        let Some(stream) = streams.get(&socket) else { return false };
        let channel = stream.channel.clone();
        if closing {
            streams.remove(&socket);
        }
        channel
    };
    if channel.send(body).is_err() {
        close(socket);
        return false;
    }
    true
}

fn event_json(value: Value) -> InvokeResponseBody {
    InvokeResponseBody::Json(value.to_string())
}

/// A socket event from `websocket.rs` for a stream socket.
pub fn event(socket: i64, kind: &str, data: &str) {
    let body = match kind {
        "binary" => {
            use base64::Engine;
            match base64::engine::general_purpose::STANDARD.decode(data) {
                Ok(bytes) => InvokeResponseBody::Raw(bytes),
                Err(_) => return,
            }
        }
        "message" => InvokeResponseBody::Json(json!({"event": "message", "text": data}).to_string()),
        "open" => InvokeResponseBody::Json(json!({"event": "open"}).to_string()),
        "error" => InvokeResponseBody::Json(json!({"event": "error", "message": data}).to_string()),
        "close" => InvokeResponseBody::Json(json!({"event": "close", "code": data.parse::<u16>().unwrap_or(1006)}).to_string()),
        _ => return,
    };
    // When the window that opened it is gone, `emit` closes the socket: stop reading.
    emit(socket, body, kind == "close");
}

fn close(socket: i64) {
    let Some(stream) = STREAMS.lock().unwrap().remove(&socket) else { return };
    match stream.relay {
        // Dropping the relay's request closes its connection, so the server stops sending.
        Some(relay) => relay.abort(),
        None if stream.transport == Transport::Websocket => package_connector::socket_close(socket),
        None => {}
    }
}

/// Whether an HTTP stream's body may reach a view: live audio or video only. Anything else,
/// such as a JSON reply, goes through `fetch` or `data`, where it is scrubbed as text.
pub(crate) fn media(content_type: &str) -> bool {
    let kind = content_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    kind.starts_with("video/") || kind.starts_with("audio/") || kind == "application/octet-stream"
}

/// End an HTTP stream that failed: an error event, then a close.
fn fail(socket: i64, message: &str, status: Option<u16>) {
    let mut error = json!({"event": "error", "message": message});
    if let Some(status) = status {
        error["status"] = json!(status);
    }
    if emit(socket, event_json(error), false) {
        emit(socket, event_json(json!({"event": "close", "code": 1006})), true);
    }
}

/// Open an HTTP stream and relay its body until it ends, stalls or is closed.
async fn relay(socket: i64, kind: String, target: Target, auth: Auth, url: Url) {
    let request = Request { url, method: "GET".into(), headers: vec![("Accept".into(), "video/*, audio/*, */*;q=0.1".into())],
        body: None, timeout: Some(HTTP_LIFETIME), range: None };
    let mut reply = match tokio::time::timeout(HTTP_ANSWER, package_connector::open(&kind, Some(&target), &auth, request)).await {
        Err(_) => return fail(socket, "The server didn’t answer.", None),
        Ok(Err(error)) => return fail(socket, &error, None),
        Ok(Ok(reply)) => reply,
    };
    let status = reply.status;
    if !(200..300).contains(&status) {
        let message = if (300..400).contains(&status) {
            "The server redirected the stream; Campo-Deck doesn’t follow redirects.".to_string()
        } else {
            format!("Server returned HTTP {status}")
        };
        return fail(socket, &message, Some(status));
    }
    let content_type = reply.headers.get("content-type").and_then(Value::as_str).unwrap_or("").to_string();
    if !media(&content_type) {
        return fail(socket, &format!("This stream isn’t audio or video ({}).", if content_type.is_empty() { "no type" } else { &content_type }), Some(status));
    }
    if !emit(socket, event_json(json!({"event": "open", "status": status, "contentType": content_type})), false) {
        return;
    }
    let mut masker = reply.masker();
    let mut pending: Vec<u8> = Vec::with_capacity(HTTP_PIECE * 2);
    let mut flushed = Instant::now();
    loop {
        let piece = match tokio::time::timeout(HTTP_STALL, reply.chunk()).await {
            Err(_) => return fail(socket, "The stream stopped sending.", None),
            Ok(Err(error)) => return fail(socket, &error, None),
            Ok(Ok(piece)) => piece,
        };
        let Some(piece) = piece else {
            pending.extend(masker.finish());
            if !pending.is_empty() && !emit(socket, InvokeResponseBody::Raw(pending), false) {
                return;
            }
            emit(socket, event_json(json!({"event": "close", "code": 1000})), true);
            return;
        };
        pending.extend(masker.push(&piece));
        if pending.len() >= HTTP_PIECE || (!pending.is_empty() && flushed.elapsed() >= HTTP_FLUSH) {
            if !emit(socket, InvokeResponseBody::Raw(std::mem::replace(&mut pending, Vec::with_capacity(HTTP_PIECE * 2))), false) {
                return;
            }
            flushed = Instant::now();
        }
    }
}

/// Close a feed's streams, or one viewer's.
pub fn close_for(feed: &str, viewer: Option<&str>) {
    retain(|f, v| f != feed || viewer.is_some_and(|viewer| viewer != v));
}

/// Keep the streams whose feed and viewer pass `keep`; close the rest.
pub fn retain(keep: impl Fn(&str, &str) -> bool) {
    let closed: Vec<i64> = STREAMS.lock().unwrap().iter().filter(|(_, s)| !keep(&s.feed, &s.viewer)).map(|(id, _)| *id).collect();
    for socket in closed {
        close(socket);
    }
}

/// Count and register a stream under one lock, so two opens at once can't both pass.
fn admit(socket: i64, feed: &str, viewer: &str, transport: Transport, channel: Channel<InvokeResponseBody>) -> Result<(), String> {
    let mut streams = STREAMS.lock().unwrap();
    let on_feed = || streams.values().filter(|s| s.feed == feed);
    if on_feed().filter(|s| s.viewer == viewer).count() >= PER_VIEWER {
        return Err(format!("{LIMIT_PREFIX} this placement may keep at most {PER_VIEWER} streams open."));
    }
    if on_feed().count() >= PER_FEED {
        return Err(format!("{LIMIT_PREFIX} this widget may keep at most {PER_FEED} streams open across its placements."));
    }
    streams.insert(socket, Stream { feed: feed.into(), viewer: viewer.into(), channel, transport, relay: None });
    Ok(())
}

fn owned(id: &str, viewer: &str, stream: i64) -> Result<Transport, String> {
    let streams = STREAMS.lock().unwrap();
    streams.get(&stream).filter(|s| s.feed == id && s.viewer == viewer).map(|s| s.transport).ok_or_else(|| "That stream is closed.".to_string())
}

/// Open a declared stream. Returns its ID; frames arrive on `channel`.
#[tauri::command]
pub async fn package_stream_open(id: String, viewer: String, stream: String, params: Map<String, Value>, connection: Option<usize>,
    channel: Channel<InvokeResponseBody>) -> Result<i64, String> {
    let (kind, connection) = package_connector::feed_connection(&id, &viewer, connection)?;
    let manifest = package_connector::installed_manifest(&kind)?;
    if !manifest.permissions.contains(&Permission::Stream) {
        return Err("This widget didn’t declare the stream permission.".into());
    }
    let declared = manifest.streams.iter().find(|s| s.id == stream).ok_or("This widget didn’t declare that stream.")?;
    let connection = connection.ok_or("Choose a connection for this widget.")?;
    let target = Target::new(&kind, &connection.address)?;
    let mut url = package_connector::route_url(&target.base, &package_connector::fill(&declared.path, &params)?);
    let socket = package_connector::next_socket();
    let auth = manifest.auth_for(connection.source_type.as_deref());
    if declared.transport == Transport::Http {
        admit(socket, &id, &viewer, Transport::Http, channel)?;
        let handle = tauri::async_runtime::spawn(relay(socket, kind, target, auth, url));
        // When it's already over (it failed at once, or its viewer went), there's nothing to abort.
        if let Some(stream) = STREAMS.lock().unwrap().get_mut(&socket) {
            stream.relay = Some(handle);
        }
        return Ok(socket);
    }
    let scheme = if url.scheme() == "https" { "wss" } else { "ws" };
    url.set_scheme(scheme).map_err(|_| "Invalid stream address")?;
    // Registered first, so a close while it signs in (its viewer goes, say) keeps it shut.
    package_connector::begin_open(socket);
    if let Err(error) = admit(socket, &id, &viewer, Transport::Websocket, channel) {
        package_connector::end_open(socket);
        return Err(error);
    }
    if let Err(error) = package_connector::open_socket(package_connector::STREAM_HANDLE, socket, &kind, Some(&target), &auth, url).await {
        package_connector::end_open(socket);
        STREAMS.lock().unwrap().remove(&socket);
        return Err(error);
    }
    Ok(socket)
}

/// Send a text message on an open stream, such as go2rtc's codec handshake.
#[tauri::command]
pub fn package_stream_send(id: String, viewer: String, stream: i64, text: String) -> Result<(), String> {
    if owned(&id, &viewer, stream)? == Transport::Http {
        return Err("An HTTP stream takes no messages.".into());
    }
    if text.len() > MESSAGE_LIMIT {
        return Err("Stream messages are limited to 64 KiB.".into());
    }
    package_connector::socket_send_text(stream, &text)
}

#[tauri::command]
pub fn package_stream_close(id: String, viewer: String, stream: i64) -> Result<(), String> {
    owned(&id, &viewer, stream)?;
    close(stream);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn register(socket: i64, feed: &str, viewer: &str) -> Arc<Mutex<Vec<InvokeResponseBody>>> {
        let received = Arc::new(Mutex::new(Vec::new()));
        let sink = received.clone();
        let channel = Channel::new(move |body| { sink.lock().unwrap().push(body); Ok(()) });
        STREAMS.lock().unwrap().insert(socket, Stream { feed: feed.into(), viewer: viewer.into(), channel, transport: Transport::Websocket, relay: None });
        received
    }

    #[test]
    fn frames_reach_the_opening_viewer_and_streams_close_with_it() {
        // Sockets well above the ones real streams use, so tests don't collide.
        let received = register(-101, "pkg-1", "v1");
        register(-102, "pkg-1", "v2");
        register(-103, "pkg-2", "v1");
        event(-101, "open", "");
        event(-101, "binary", "AAEC/w==");
        event(-101, "message", "{\"type\":\"mse\",\"value\":\"video/mp4\"}");
        let bodies = received.lock().unwrap().clone();
        assert!(matches!(&bodies[0], InvokeResponseBody::Json(j) if j.contains("\"open\"")));
        assert!(matches!(&bodies[1], InvokeResponseBody::Raw(b) if b == &[0, 1, 2, 255]), "binary frames go as raw bytes");
        assert!(matches!(&bodies[2], InvokeResponseBody::Json(j) if j.contains("mse")));
        assert!(owned("pkg-1", "v1", -101).is_ok());
        assert!(owned("pkg-1", "v2", -101).is_err(), "another viewer can't use the stream");
        assert!(owned("pkg-2", "v1", -101).is_err(), "nor another feed");
        event(-101, "close", "1000");
        assert!(owned("pkg-1", "v1", -101).is_err(), "a closed stream is forgotten");
        STREAMS.lock().unwrap().retain(|id, _| ![-102, -103].contains(id));
    }

    #[test]
    fn a_stream_whose_viewer_goes_while_it_signs_in_never_opens() {
        // Its own ID: tests share STREAMS and run in parallel, and -301 is the cap test's.
        let socket = -501;
        package_connector::begin_open(socket);
        register(socket, "pkg-9", "gone");
        close_for("pkg-9", Some("gone")); // The viewer left before the socket opened.
        let url = Url::parse("ws://127.0.0.1:9/stream").unwrap();
        let opened = tauri::async_runtime::block_on(package_connector::open_socket(package_connector::STREAM_HANDLE, socket, "plugin.ws-test", None, &Auth::None, url));
        assert_eq!(opened, Err(package_connector::CLOSED_BEFORE_OPEN.to_string()));
    }

    #[test]
    fn closing_a_viewer_keeps_its_feeds_other_viewers() {
        register(-201, "pkg-7", "a");
        register(-202, "pkg-7", "b");
        register(-203, "pkg-8", "a");
        // These sockets were never opened; closing an unknown socket is a no-op in websocket.rs.
        close_for("pkg-7", Some("a"));
        assert!(owned("pkg-7", "a", -201).is_err());
        assert!(owned("pkg-7", "b", -202).is_ok() && owned("pkg-8", "a", -203).is_ok());
        close_for("pkg-7", None);
        assert!(owned("pkg-7", "b", -202).is_err(), "closing the feed closes every viewer's streams");
        assert!(owned("pkg-8", "a", -203).is_ok());
        close_for("pkg-8", None);
    }

    fn sink() -> Channel<InvokeResponseBody> {
        Channel::new(|_| Ok(()))
    }

    fn admit_ws(socket: i64, feed: &str, viewer: &str, channel: Channel<InvokeResponseBody>) -> Result<(), String> {
        admit(socket, feed, viewer, Transport::Websocket, channel)
    }

    /// A one-request HTTP server: it reads the request, then writes `head` and each piece
    /// of `body` as a chunk. Returns its address and the request it read.
    fn serve(head: &'static str, body: Vec<Vec<u8>>) -> (Url, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let n = stream.read(&mut buffer).unwrap();
            // The relay may hang up as soon as it has read the head, such as on a reply that
            // isn't media, so a write to a closed connection ends the reply instead of failing.
            let _ = (|| -> std::io::Result<()> {
                stream.write_all(head.as_bytes())?;
                for piece in body {
                    stream.write_all(format!("{:x}\r\n", piece.len()).as_bytes())?;
                    stream.write_all(&piece)?;
                    stream.write_all(b"\r\n")?;
                    stream.flush()?;
                }
                stream.write_all(b"0\r\n\r\n")
            })();
            String::from_utf8_lossy(&buffer[..n]).into_owned()
        });
        (url, server)
    }

    fn recorder() -> (Channel<InvokeResponseBody>, Arc<Mutex<Vec<InvokeResponseBody>>>) {
        let received = Arc::new(Mutex::new(Vec::new()));
        let sink = received.clone();
        (Channel::new(move |body| { sink.lock().unwrap().push(body); Ok(()) }), received)
    }

    fn events(bodies: &[InvokeResponseBody]) -> (Vec<Value>, Vec<u8>) {
        let mut json = Vec::new();
        let mut bytes = Vec::new();
        for body in bodies {
            match body {
                InvokeResponseBody::Json(text) => json.push(serde_json::from_str(text).unwrap()),
                InvokeResponseBody::Raw(raw) => bytes.extend_from_slice(raw),
            }
        }
        (json, bytes)
    }

    fn relay_to_end(socket: i64, url: Url) -> (Vec<Value>, Vec<u8>) {
        let (channel, received) = recorder();
        admit(socket, "pkg-http", "v", Transport::Http, channel).unwrap();
        let target = Target { base: url.clone(), account: url.clone() };
        tauri::async_runtime::block_on(relay(socket, "plugin.http-test".into(), target, Auth::None, url.join("proxy/ts/stream/abc").unwrap()));
        assert!(owned("pkg-http", "v", socket).is_err(), "a finished HTTP stream is forgotten");
        let bodies = received.lock().unwrap().clone();
        events(&bodies)
    }

    #[test]
    fn an_http_stream_relays_its_live_body_then_closes() {
        let pieces: Vec<Vec<u8>> = (0..40u8).map(|n| vec![n; 5000]).collect();
        let expected: Vec<u8> = pieces.concat();
        let (url, server) = serve("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nTransfer-Encoding: chunked\r\n\r\n", pieces);
        let (json, bytes) = relay_to_end(-401, url);
        assert!(server.join().unwrap().starts_with("GET /proxy/ts/stream/abc "));
        assert_eq!(json.first().unwrap(), &json!({"event": "open", "status": 200, "contentType": "video/mp4"}));
        assert_eq!(json.last().unwrap(), &json!({"event": "close", "code": 1000}), "the body's end closes it normally");
        assert_eq!(bytes, expected, "every byte arrives, in order");
    }

    #[test]
    fn an_http_stream_relays_media_only_and_never_a_redirect() {
        let (url, server) = serve("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n", vec![b"{\"key\":\"x\"}".to_vec()]);
        let (json, bytes) = relay_to_end(-402, url);
        server.join().unwrap();
        assert!(bytes.is_empty(), "a JSON body never reaches the view");
        assert_eq!(json[0]["event"], "error");
        assert!(json[0]["message"].as_str().unwrap().contains("isn’t audio or video (application/json)"), "{}", json[0]);
        assert_eq!(json[1], json!({"event": "close", "code": 1006}));

        let (url, server) = serve("HTTP/1.1 302 Found\r\nLocation: http://provider.example/live.ts\r\nTransfer-Encoding: chunked\r\n\r\n", vec![]);
        let (json, _) = relay_to_end(-403, url);
        server.join().unwrap();
        assert_eq!(json[0]["status"], 302);
        assert!(json[0]["message"].as_str().unwrap().contains("doesn’t follow redirects"));

        let (url, server) = serve("HTTP/1.1 429 Too Many Requests\r\nContent-Type: video/mp2t\r\nTransfer-Encoding: chunked\r\n\r\n", vec![]);
        let (json, _) = relay_to_end(-404, url);
        server.join().unwrap();
        assert_eq!(json[0], json!({"event": "error", "message": "Server returned HTTP 429", "status": 429}));
        assert!(media("video/MP2T; charset=binary") && media("audio/aac") && media("application/octet-stream") && !media("text/html"));
    }

    #[test]
    fn closing_an_http_stream_ends_its_request() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
        let (finished, done) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buffer = [0u8; 4096];
            let _ = stream.read(&mut buffer);
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: video/mp2t\r\nTransfer-Encoding: chunked\r\n\r\n").unwrap();
            let piece = [0x47u8; 1880];
            // A live channel never ends on its own; it stops when Dashledge hangs up.
            let started = Instant::now();
            while started.elapsed() < Duration::from_secs(10) {
                let sent = stream.write_all(format!("{:x}\r\n", piece.len()).as_bytes()).and_then(|_| stream.write_all(&piece)).and_then(|_| stream.write_all(b"\r\n"));
                if sent.is_err() {
                    let _ = finished.send(true);
                    return;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let _ = finished.send(false);
        });
        let (channel, received) = recorder();
        admit(-405, "pkg-http-close", "v", Transport::Http, channel).unwrap();
        let target = Target { base: url.clone(), account: url.clone() };
        let handle = tauri::async_runtime::spawn(relay(-405, "plugin.http-test".into(), target, Auth::None, url.join("live").unwrap()));
        STREAMS.lock().unwrap().get_mut(&-405).unwrap().relay = Some(handle);
        let started = Instant::now();
        while events(&received.lock().unwrap()).1.len() < 64 * 1024 && started.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(events(&received.lock().unwrap()).1.len() >= 64 * 1024, "the body is relayed while it's live");
        assert_eq!(package_stream_send("pkg-http-close".into(), "v".into(), -405, "hi".into()).unwrap_err(), "An HTTP stream takes no messages.");
        close_for("pkg-http-close", None);
        assert_eq!(done.recv_timeout(Duration::from_secs(8)), Ok(true), "the server sees the connection close");
    }

    #[test]
    fn a_placement_keeps_four_streams_and_a_widget_sixteen() {
        // Its own feed and sockets: tests share STREAMS and run in parallel.
        let feed = "pkg-cap";
        for n in 0..4 {
            assert!(admit_ws(-301 - n, feed, "v0", sink()).is_ok());
        }
        let placement = admit_ws(-305, feed, "v0", sink()).unwrap_err();
        assert!(placement.starts_with(LIMIT_PREFIX) && placement.contains("this placement may keep at most 4"), "{placement}");
        assert!(admit_ws(-306, feed, "v1", sink()).is_ok(), "another placement on the same feed has its own four");
        for (i, viewer) in ["v1", "v2", "v3"].iter().enumerate() {
            let first = if *viewer == "v1" { 1 } else { 0 };
            for n in first..4 {
                assert!(admit_ws(-310 - (i as i64) * 10 - n, feed, viewer, sink()).is_ok());
            }
        }
        assert_eq!(STREAMS.lock().unwrap().values().filter(|s| s.feed == feed).count(), 16);
        let widget = admit_ws(-350, feed, "v4", sink()).unwrap_err();
        assert!(widget.starts_with(LIMIT_PREFIX) && widget.contains("this widget may keep at most 16"), "{widget}");
        assert_ne!(placement, widget);
        assert!(admit_ws(-351, "pkg-cap-other", "v4", sink()).is_ok(), "other feeds have their own sixteen");
        // A closed stream frees its slot, for the feed and its viewer.
        event(-301, "close", "1000");
        assert!(admit_ws(-352, feed, "v4", sink()).is_ok());
        close(-352);
        assert!(admit_ws(-353, feed, "v0", sink()).is_ok());
        close_for(feed, None);
        close_for("pkg-cap-other", None);
    }
}
