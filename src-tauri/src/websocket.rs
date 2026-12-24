//! WebSockets for package connectors and view streams (`package_connector.rs`,
//! `package_stream.rs`). They run on tokio-tungstenite over native-tls, the TLS stack
//! the connections' https requests use, so a socket trusts the same roots: the
//! system's, plus a connection's saved CA.
//!
//! A socket is registered before it opens and reports `open`, `message`, `binary`
//! (base64), `error` and `close` (the code) to its owner. A socket closed here reports
//! nothing more. Every frame is scrubbed of the connection's credential before it is
//! reported, as replies to its requests are.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use reqwest::Url;
use tokio::sync::{mpsc, Notify};
use tokio_tungstenite::tungstenite::{
    self,
    client::IntoClientRequest,
    http::{HeaderName, HeaderValue},
    protocol::WebSocketConfig,
    Message,
};
use tokio_tungstenite::Connector;

/// The largest message a socket sends or accepts.
pub(crate) const MESSAGE_LIMIT: usize = 4 * 1024 * 1024;
/// How long the server has to accept the connection.
/// How often a socket is pinged, and how long it may stay silent after that. A peer that
/// lost power or a network that changed during sleep never says goodbye.
const KEEPALIVE: Duration = if cfg!(test) { Duration::from_secs(2) } else { Duration::from_secs(30) };
const HANDSHAKE_TIMEOUT: Duration = if cfg!(test) { Duration::from_secs(2) } else { Duration::from_secs(15) };
/// Messages a socket holds for sending before it refuses more.
const QUEUE: usize = 256;
/// Bytes a socket holds for sending before it refuses more. Messages are copied out of
/// the connector's engine, so its memory limit doesn't cover them.
const QUEUED_BYTES: usize = 16 * 1024 * 1024;
/// How long a closing socket waits for the server to take its close frame.
const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

pub(crate) const BUSY: &str = "Too many messages are waiting to send on this socket.";

/// Where a socket's events go: (owner handle, socket, kind, data).
pub(crate) type Deliver = fn(usize, i64, &str, &str);

/// What a socket needs to open.
pub(crate) struct Setup {
    pub url: Url,
    /// The connection's credential, when it goes in a header.
    pub header: Option<(String, String)>,
    /// The connection's saved CA certificates (PEM), trusted alongside the system's.
    pub ca: Option<String>,
    /// Masks the connection's credential in a text frame.
    pub scrub: Box<dyn Fn(&str) -> String + Send + Sync>,
    /// The secrets to mask in a binary frame (see `package_connector::Masker`).
    pub secrets: Vec<String>,
}

enum Out {
    Text(String),
    Binary(Vec<u8>),
}

impl Out {
    fn len(&self) -> usize {
        match self {
            Out::Text(text) => text.len(),
            Out::Binary(data) => data.len(),
        }
    }
}

struct Socket {
    tx: mpsc::Sender<Out>,
    closed: Arc<Notify>,
    /// Bytes queued and not yet written.
    queued: Arc<AtomicUsize>,
}

static SOCKETS: LazyLock<Mutex<HashMap<i64, Socket>>> = LazyLock::new(Default::default);

/// Register `socket` and open it in the background. Its events go to `deliver`.
pub(crate) fn open(handle: usize, socket: i64, setup: Setup, deliver: Deliver) {
    let (tx, rx) = mpsc::channel(QUEUE); // rules-allow: unbounded-queue tokio's channel is bounded at QUEUE and fed only by try_send
    let closed = Arc::new(Notify::new());
    let queued = Arc::new(AtomicUsize::new(0));
    SOCKETS.lock().unwrap().insert(socket, Socket { tx, closed: closed.clone(), queued: queued.clone() });
    tauri::async_runtime::spawn(run(handle, socket, setup, rx, closed, queued, deliver));
}

/// Queue a text message. Messages sent before the socket opens wait for it.
pub(crate) fn send_text(socket: i64, text: String) -> Result<(), String> {
    queue(socket, Out::Text(text))
}

/// Queue a binary message.
pub(crate) fn send_binary(socket: i64, data: Vec<u8>) -> Result<(), String> {
    queue(socket, Out::Binary(data))
}

fn queue(socket: i64, out: Out) -> Result<(), String> {
    let sockets = SOCKETS.lock().unwrap();
    // A socket that already closed drops the message, as one closing does.
    let Some(open) = sockets.get(&socket) else { return Ok(()) };
    let size = out.len();
    if open.queued.load(Ordering::SeqCst) + size > QUEUED_BYTES {
        return Err(BUSY.into());
    }
    match open.tx.try_send(out) {
        Ok(()) => {
            open.queued.fetch_add(size, Ordering::SeqCst);
            Ok(())
        }
        Err(mpsc::error::TrySendError::Full(_)) => Err(BUSY.into()),
        // Closed: the socket is ending, and its close event is on the way.
        Err(mpsc::error::TrySendError::Closed(_)) => Ok(()),
    }
}

/// Close a socket with a normal close. It reports nothing more.
pub(crate) fn close(socket: i64) {
    if let Some(open) = SOCKETS.lock().unwrap().remove(&socket) {
        open.closed.notify_one();
    }
}

/// Report an event while the socket is still ours; `close` ends it.
fn report(handle: usize, socket: i64, deliver: Deliver, kind: &str, data: &str) {
    let mut sockets = SOCKETS.lock().unwrap();
    if !sockets.contains_key(&socket) {
        return;
    }
    if kind == "close" {
        sockets.remove(&socket);
    }
    drop(sockets);
    deliver(handle, socket, kind, data);
}

/// Send a close frame, but don't wait on a server that stopped reading.
async fn shut(ws: &mut Stream) {
    let _ = tokio::time::timeout(CLOSE_TIMEOUT, ws.close(None)).await;
}

/// Sockets whose task has ended, for tests.
#[cfg(test)]
static ENDED: LazyLock<Mutex<std::collections::HashSet<i64>>> = LazyLock::new(Default::default);

async fn run(handle: usize, socket: i64, setup: Setup, mut rx: mpsc::Receiver<Out>, closed: Arc<Notify>, queued: Arc<AtomicUsize>, deliver: Deliver) {
    #[cfg(test)]
    struct Ended(i64);
    #[cfg(test)]
    impl Drop for Ended {
        fn drop(&mut self) {
            ENDED.lock().unwrap().insert(self.0);
        }
    }
    #[cfg(test)]
    let _ended = Ended(socket);
    let fail = |error: &str| {
        report(handle, socket, deliver, "error", error);
        report(handle, socket, deliver, "close", "1006");
    };
    let connecting = tokio::time::timeout(HANDSHAKE_TIMEOUT, connect(&setup));
    let (mut ws, protocol) = tokio::select! {
        // A close while connecting wins: the socket never reports opening.
        _ = closed.notified() => return,
        result = connecting => match result {
            Ok(Ok(opened)) => opened,
            Ok(Err(error)) => return fail(&error),
            Err(_) => return fail("The WebSocket server didn't answer in time."),
        },
    };
    report(handle, socket, deliver, "open", &protocol);
    let mut beat = tokio::time::interval_at(tokio::time::Instant::now() + KEEPALIVE, KEEPALIVE);
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut heard = true;
    loop {
        tokio::select! {
            biased;
            _ = closed.notified() => return shut(&mut ws).await,
            incoming = ws.next() => { heard = true; match incoming {
                Some(Ok(Message::Text(text))) => report(handle, socket, deliver, "message", &(setup.scrub)(text.as_str())),
                Some(Ok(Message::Binary(data))) => {
                    use base64::Engine;
                    let mut masker = crate::package_connector::Masker::new(setup.secrets.iter().map(String::as_str));
                    let mut masked = masker.push(&data);
                    masked.extend(masker.finish());
                    report(handle, socket, deliver, "binary", &base64::engine::general_purpose::STANDARD.encode(masked));
                }
                Some(Ok(Message::Close(frame))) => {
                    // 1005: the server closed without a code.
                    let code = frame.map_or(1005, |f| u16::from(f.code));
                    report(handle, socket, deliver, "close", &code.to_string());
                    return shut(&mut ws).await;
                }
                // Pings are answered by tungstenite itself.
                Some(Ok(_)) => {}
                Some(Err(error)) => return fail(failure(&error)),
                None => return report(handle, socket, deliver, "close", "1006"),
            } },
            _ = beat.tick() => {
                if !std::mem::replace(&mut heard, false) {
                    return fail("The WebSocket server stopped answering.");
                }
                let sent = tokio::select! {
                    biased;
                    _ = closed.notified() => return shut(&mut ws).await,
                    sent = tokio::time::timeout(KEEPALIVE, ws.send(Message::Ping(Default::default()))) => sent,
                };
                match sent {
                    Ok(Ok(())) => {}
                    Ok(Err(error)) => return fail(failure(&error)),
                    Err(_) => return fail("The WebSocket server stopped answering."),
                }
            }
            Some(out) = rx.recv() => {
                let size = out.len();
                let message = match out {
                    Out::Text(text) => Message::text(text),
                    Out::Binary(data) => Message::binary(data),
                };
                // A server that stops reading can hold a send forever: a close still wins.
                let sent = tokio::select! {
                    biased;
                    _ = closed.notified() => return shut(&mut ws).await,
                    sent = ws.send(message) => sent,
                };
                queued.fetch_sub(size, Ordering::SeqCst);
                if let Err(error) = sent {
                    return fail(failure(&error));
                }
            }
        }
    }
}

type Stream = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Connect and return the stream and the protocol the server chose.
async fn connect(setup: &Setup) -> Result<(Stream, String), String> {
    let mut request = setup.url.as_str().into_client_request().map_err(|_| "Invalid WebSocket address.")?;
    if let Some((name, value)) = &setup.header {
        let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| "Invalid credential header.")?;
        let value = HeaderValue::from_str(value).map_err(|_| "Invalid credential header.")?;
        request.headers_mut().insert(name, value);
    }
    let connector = match setup.url.scheme() {
        "wss" => Some(Connector::NativeTls(tls(setup.ca.as_deref())?)),
        _ => Some(Connector::Plain),
    };
    let config = WebSocketConfig::default().max_message_size(Some(MESSAGE_LIMIT)).max_frame_size(Some(MESSAGE_LIMIT));
    // tungstenite never follows a redirect: a 3xx reply fails the handshake.
    let (ws, response) = tokio_tungstenite::connect_async_tls_with_config(request, Some(config), false, connector)
        .await
        .map_err(|e| failure(&e).to_string())?;
    let protocol = response.headers().get("sec-websocket-protocol").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    Ok((ws, protocol))
}

/// The TLS settings for a wss socket: the system roots, plus the saved CA if there is one.
fn tls(ca: Option<&str>) -> Result<native_tls::TlsConnector, String> {
    let mut builder = native_tls::TlsConnector::builder();
    for pem in ca.map(certificates).unwrap_or_default() {
        let certificate = native_tls::Certificate::from_pem(pem.as_bytes()).map_err(|_| "Could not load the CA certificate")?;
        builder.add_root_certificate(certificate);
    }
    builder.build().map_err(|_| "Could not set up TLS for the WebSocket.".into())
}

/// Each certificate in a PEM bundle.
fn certificates(bundle: &str) -> Vec<String> {
    const END: &str = "-----END CERTIFICATE-----";
    bundle
        .split_inclusive(END)
        .filter_map(|part| part.find("-----BEGIN CERTIFICATE-----").map(|at| part[at..].to_string()))
        .filter(|pem| pem.ends_with(END))
        .collect()
}

/// Fixed text for a failure, never the URL, which may carry a key.
fn failure(error: &tungstenite::Error) -> &'static str {
    use tungstenite::Error;
    match error {
        Error::Http(response) if response.status().is_redirection() => "The WebSocket server answered with a redirect, which isn't followed.",
        Error::Http(response) if matches!(response.status().as_u16(), 401 | 403) => "The WebSocket server refused the credential.",
        Error::Http(_) => "The WebSocket server refused the connection.",
        Error::Tls(_) => "The WebSocket server's certificate isn't trusted.",
        Error::Capacity(_) => "A WebSocket message was larger than 4 MiB.",
        Error::Url(_) => "Invalid WebSocket address.",
        Error::Io(_) => "Couldn't reach the WebSocket server.",
        _ => "The WebSocket connection failed.",
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI64, Ordering};
    use std::time::Instant;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    const SECRET: &str = "s3cret-token-value";

    /// Events by socket, as `deliver` reports them.
    static EVENTS: LazyLock<Mutex<HashMap<i64, Vec<(String, String)>>>> = LazyLock::new(Default::default);
    static NEXT: AtomicI64 = AtomicI64::new(900_000);

    fn record(_handle: usize, socket: i64, kind: &str, data: &str) {
        EVENTS.lock().unwrap().entry(socket).or_default().push((kind.to_string(), data.to_string()));
    }
    fn events(socket: i64) -> Vec<(String, String)> {
        EVENTS.lock().unwrap().get(&socket).cloned().unwrap_or_default()
    }
    /// Wait until `socket` has reported `kind`, or fail after five seconds.
    fn wait_for(socket: i64, kind: &str) -> Vec<(String, String)> {
        let start = Instant::now();
        loop {
            let seen = events(socket);
            if seen.iter().any(|(k, _)| k == kind) {
                return seen;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "no {kind} event: {seen:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn setup(url: &str) -> Setup {
        Setup {
            url: Url::parse(url).unwrap(),
            header: None,
            ca: None,
            scrub: Box::new(|text| text.replace(SECRET, "[credential]")),
            secrets: vec![SECRET.to_string()],
        }
    }
    fn start(setup: Setup) -> i64 {
        let socket = NEXT.fetch_add(1, Ordering::SeqCst);
        open(1, socket, setup, record);
        socket
    }

    /// A WebSocket server that runs `serve` on each connection.
    /// A WebSocket test server on 127.0.0.1 that runs `serve` for each connection.
    pub(crate) fn server<F, Fut>(serve: F) -> u16
    where
        F: Fn(tokio::net::TcpStream) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = ()> + Send + 'static,
    {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let port = listener.local_addr().unwrap().port();
        let serve = Arc::new(serve);
        tauri::async_runtime::spawn(async move {
            let listener = tokio::net::TcpListener::from_std(listener).unwrap();
            while let Ok((stream, _)) = listener.accept().await {
                tauri::async_runtime::spawn(serve(stream));
            }
        });
        port
    }

    /// Echoes text and binary, and closes with 4000 when told "bye".
    async fn echo(stream: tokio::net::TcpStream) {
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        while let Some(Ok(message)) = ws.next().await {
            match message {
                Message::Text(text) if text.as_str() == "bye" => {
                    let frame = tungstenite::protocol::CloseFrame { code: 4000.into(), reason: "".into() };
                    let _ = ws.close(Some(frame)).await;
                    while ws.next().await.is_some() {}
                    return;
                }
                Message::Text(_) | Message::Binary(_) => ws.send(message).await.unwrap(),
                _ => {}
            }
        }
    }

    #[test]
    fn text_and_binary_round_trip_and_the_servers_close_code_is_reported() {
        let port = server(echo);
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        // Sent before the socket opens: it waits for the open.
        send_text(socket, "early".into()).unwrap();
        wait_for(socket, "open");
        send_binary(socket, vec![1, 2, 3]).unwrap();
        let seen = wait_for(socket, "binary");
        assert!(seen.contains(&("message".into(), "early".into())), "{seen:?}");
        assert!(seen.contains(&("binary".into(), "AQID".into())), "{seen:?}");
        send_text(socket, "bye".into()).unwrap();
        let seen = wait_for(socket, "close");
        assert_eq!(seen.last().unwrap(), &("close".to_string(), "4000".to_string()));
        assert_eq!(seen.iter().filter(|(k, _)| k == "close").count(), 1, "one close: {seen:?}");
        assert!(!SOCKETS.lock().unwrap().contains_key(&socket), "a closed socket is forgotten");
    }

    #[test]
    fn an_echoed_credential_is_masked_in_text_and_binary_frames() {
        let port = server(echo);
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        wait_for(socket, "open");
        send_text(socket, format!("token={SECRET}")).unwrap();
        send_binary(socket, format!("<{SECRET}>").into_bytes()).unwrap();
        let seen = wait_for(socket, "binary");
        assert!(seen.contains(&("message".into(), "token=[credential]".into())), "{seen:?}");
        use base64::Engine;
        let binary = seen.iter().find(|(k, _)| k == "binary").unwrap();
        let bytes = base64::engine::general_purpose::STANDARD.decode(&binary.1).unwrap();
        assert_eq!(bytes, format!("<{}>", "*".repeat(SECRET.len())).into_bytes());
        close(socket);
    }

    #[test]
    fn the_credential_header_reaches_the_server() {
        let (tx, rx) = std::sync::mpsc::channel(); // rules-allow: unbounded-queue test server only
        let tx = Arc::new(Mutex::new(tx));
        let port = server(move |stream| {
            let tx = tx.clone();
            async move {
                let callback = |request: &tungstenite::handshake::server::Request, response| {
                    let header = request.headers().get("x-api-key").map(|v| v.to_str().unwrap().to_string());
                    tx.lock().unwrap().send(header).unwrap();
                    Ok(response)
                };
                let _ws = tokio_tungstenite::accept_hdr_async(stream, callback).await.unwrap();
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        let mut with_header = setup(&format!("ws://127.0.0.1:{port}/"));
        with_header.header = Some(("X-Api-Key".into(), SECRET.into()));
        let socket = start(with_header);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap().as_deref(), Some(SECRET));
        wait_for(socket, "open");
        close(socket);
    }

    /// A server that answers the handshake with `reply` instead of upgrading.
    fn answers(reply: &'static str) -> u16 {
        server(move |mut stream| async move {
            let mut buffer = [0; 4096];
            let _ = stream.read(&mut buffer).await;
            let _ = stream.write_all(reply.as_bytes()).await;
        })
    }

    #[test]
    fn a_redirect_is_refused_and_errors_never_carry_the_address() {
        let port = answers("HTTP/1.1 302 Found\r\nLocation: ws://example.invalid/\r\nContent-Length: 0\r\n\r\n");
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/api?key={SECRET}")));
        let seen = wait_for(socket, "close");
        assert_eq!(seen, vec![
            ("error".to_string(), "The WebSocket server answered with a redirect, which isn't followed.".to_string()),
            ("close".to_string(), "1006".to_string()),
        ]);
        let port = answers("HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/api?key={SECRET}")));
        let seen = wait_for(socket, "close");
        assert_eq!(seen[0].1, "The WebSocket server refused the credential.");
        assert!(seen.iter().all(|(_, d)| !d.contains(SECRET) && !d.contains("127.0.0.1")), "{seen:?}");
    }

    #[test]
    fn a_server_that_never_answers_times_out_unless_the_socket_closes_first() {
        let silent = || server(|stream| async move {
            tokio::time::sleep(Duration::from_secs(10)).await;
            drop(stream);
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{}/", silent())));
        let seen = wait_for(socket, "close");
        assert_eq!(seen[0].1, "The WebSocket server didn't answer in time.");

        let socket = start(setup(&format!("ws://127.0.0.1:{}/", silent())));
        std::thread::sleep(Duration::from_millis(100));
        close(socket);
        std::thread::sleep(Duration::from_millis(2500));
        assert!(events(socket).is_empty(), "a socket closed while opening reports nothing: {:?}", events(socket));
    }

    #[test]
    fn a_socket_closed_here_sends_a_close_frame_and_reports_nothing_more() {
        let (tx, rx) = std::sync::mpsc::channel(); // rules-allow: unbounded-queue test server only
        let tx = Arc::new(Mutex::new(tx));
        let port = server(move |stream| {
            let tx = tx.clone();
            async move {
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                let _ = ws.send(Message::text("hello")).await;
                while let Some(Ok(message)) = ws.next().await {
                    if let Message::Close(frame) = message {
                        tx.lock().unwrap().send(frame.map(|f| u16::from(f.code))).unwrap();
                    }
                }
            }
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        wait_for(socket, "message");
        close(socket);
        assert!(rx.recv_timeout(Duration::from_secs(5)).is_ok(), "the server got a close frame");
        std::thread::sleep(Duration::from_millis(100));
        assert!(events(socket).iter().all(|(k, _)| k != "close"), "{:?}", events(socket));
        assert_eq!(send_text(socket, "late".into()), Ok(()), "sending on a closed socket is dropped quietly");
    }

    #[test]
    fn a_message_over_4_mib_ends_the_socket() {
        let port = server(|stream| async move {
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.send(Message::binary(vec![0u8; MESSAGE_LIMIT + 1])).await;
            tokio::time::sleep(Duration::from_secs(1)).await;
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        let seen = wait_for(socket, "close");
        assert!(seen.contains(&("error".into(), "A WebSocket message was larger than 4 MiB.".into())), "{seen:?}");
        assert!(seen.iter().all(|(k, _)| k != "binary"));
    }

    #[test]
    fn queued_bytes_are_capped_even_below_the_message_count() {
        let port = server(|stream| async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            drop(stream);
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        let big = vec![0u8; MESSAGE_LIMIT];
        for _ in 0..QUEUED_BYTES / MESSAGE_LIMIT {
            send_binary(socket, big.clone()).unwrap();
        }
        assert_eq!(send_binary(socket, vec![0u8; 1]), Err(BUSY.to_string()));
        close(socket);
    }

    #[test]
    fn a_close_wins_over_a_send_the_server_never_reads() {
        // The server takes the handshake and never reads again, so the sends stall.
        let port = server(|stream| async move {
            let _ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        wait_for(socket, "open");
        for _ in 0..3 {
            send_binary(socket, vec![7u8; MESSAGE_LIMIT]).unwrap();
        }
        std::thread::sleep(Duration::from_millis(500));
        assert!(!ENDED.lock().unwrap().contains(&socket), "still sending");
        let closing = Instant::now();
        close(socket);
        while !ENDED.lock().unwrap().contains(&socket) {
            assert!(closing.elapsed() < CLOSE_TIMEOUT + Duration::from_secs(2), "the socket's task outlived its close");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_silent_server_is_noticed_and_an_idle_one_that_answers_stays_open() {
        // Takes the handshake, then neither reads nor closes, as after a power cut.
        let gone = server(|stream| async move {
            let _ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            tokio::time::sleep(Duration::from_secs(20)).await;
        });
        let port = server(echo);
        let (lost, idle) = (start(setup(&format!("ws://127.0.0.1:{gone}/"))), start(setup(&format!("ws://127.0.0.1:{port}/"))));
        wait_for(idle, "open");
        let seen = wait_for(lost, "close");
        assert!(seen.contains(&("error".into(), "The WebSocket server stopped answering.".into())), "{seen:?}");
        assert!(!events(idle).iter().any(|(kind, _)| kind == "close"));
        close(idle);
    }

    #[test]
    fn an_idle_socket_answers_the_servers_ping() {
        let (tx, rx) = std::sync::mpsc::channel(); // rules-allow: unbounded-queue test server only
        let tx = Arc::new(Mutex::new(tx));
        let port = server(move |stream| {
            let tx = tx.clone();
            async move {
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                tokio::time::sleep(Duration::from_millis(300)).await;
                ws.send(Message::Ping(b"are you there".to_vec().into())).await.unwrap();
                let answer = tokio::time::timeout(Duration::from_secs(1), async {
                    while let Some(Ok(message)) = ws.next().await {
                        if let Message::Pong(data) = message {
                            return Some(data.to_vec());
                        }
                    }
                    None
                }).await;
                tx.lock().unwrap().send(answer.ok().flatten()).unwrap();
            }
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        wait_for(socket, "open");
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), Some(b"are you there".to_vec()));
        close(socket);
    }

    #[test]
    fn a_full_send_queue_refuses_more() {
        // Nothing answers, so the socket stays opening and its queue fills.
        let port = server(|stream| async move {
            tokio::time::sleep(Duration::from_secs(3)).await;
            drop(stream);
        });
        let socket = start(setup(&format!("ws://127.0.0.1:{port}/")));
        for _ in 0..QUEUE {
            send_text(socket, "x".into()).unwrap();
        }
        assert_eq!(send_text(socket, "x".into()), Err(BUSY.to_string()));
        close(socket);
    }

    /// A wss server whose certificate is from a test CA.
    fn tls_server() -> (u16, String) {
        use rcgen::{BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair, SanType};
        use rustls::pki_types::{CertificateDer, PrivateKeyDer};
        let ca_key = KeyPair::generate().unwrap();
        let mut ca_params = CertificateParams::new(Vec::<String>::new()).unwrap();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.distinguished_name.push(DnType::CommonName, "Dashledge test CA");
        let ca = ca_params.self_signed(&ca_key).unwrap();
        let key = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        params.subject_alt_names.push(SanType::IpAddress("127.0.0.1".parse().unwrap()));
        params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
        let cert = params.signed_by(&key, &ca, &ca_key).unwrap();
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![CertificateDer::from(cert.der().to_vec())], PrivateKeyDer::try_from(key.serialize_der()).unwrap())
            .unwrap();
        let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
        let port = server(move |stream| {
            let acceptor = acceptor.clone();
            async move {
                let Ok(tls) = acceptor.accept(stream).await else { return };
                let Ok(mut ws) = tokio_tungstenite::accept_async(tls).await else { return };
                let _ = ws.send(Message::text("secure")).await;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
        (port, ca.pem())
    }

    #[test]
    fn wss_trusts_the_connections_saved_ca_and_nothing_else() {
        let (port, ca) = tls_server();
        let mut trusted = setup(&format!("wss://127.0.0.1:{port}/"));
        trusted.ca = Some(format!("junk before\n{ca}"));
        let socket = start(trusted);
        let seen = wait_for(socket, "message");
        assert!(seen.contains(&("message".into(), "secure".into())), "{seen:?}");
        close(socket);

        let socket = start(setup(&format!("wss://127.0.0.1:{port}/")));
        let seen = wait_for(socket, "close");
        assert_eq!(seen[0], ("error".to_string(), "The WebSocket server's certificate isn't trusted.".to_string()));
    }

    /// Opens each URL in `DASHLEDGE_WS_PROBE` (space-separated), sends `DASHLEDGE_WS_SEND`
    /// if set, and prints the events, cut short. Run by hand against real servers.
    #[test]
    #[ignore]
    fn probe_real_servers() {
        let urls = std::env::var("DASHLEDGE_WS_PROBE").unwrap_or_default();
        for url in urls.split_whitespace() {
            let socket = start(setup(url));
            if let Ok(text) = std::env::var("DASHLEDGE_WS_SEND") {
                send_text(socket, text).unwrap();
            }
            let start = Instant::now();
            while start.elapsed() < Duration::from_secs(4) && !events(socket).iter().any(|(k, _)| k == "message" || k == "close") {
                std::thread::sleep(Duration::from_millis(20));
            }
            close(socket);
            let seen: Vec<String> = events(socket).iter().map(|(k, d)| format!("{k}: {}", d.chars().take(90).collect::<String>())).collect();
            println!("{url}\n  {}", seen.join("\n  "));
        }
    }

    /// Opens `DASHLEDGE_WS_STREAM`, sends `DASHLEDGE_WS_SEND`, and counts binary frames
    /// for 30 seconds, with the CPU time this process spent. Run by hand against go2rtc.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn probe_live_stream() {
        let url = std::env::var("DASHLEDGE_WS_STREAM").unwrap();
        let cpu = || {
            let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
            unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) };
            let t = |v: libc::timeval| v.tv_sec as f64 + v.tv_usec as f64 / 1e6;
            t(usage.ru_utime) + t(usage.ru_stime)
        };
        let socket = start(setup(&url));
        send_text(socket, std::env::var("DASHLEDGE_WS_SEND").unwrap()).unwrap();
        let (began, cpu0) = (Instant::now(), cpu());
        std::thread::sleep(Duration::from_secs(30));
        close(socket);
        let seen = events(socket);
        let binary: Vec<&String> = seen.iter().filter(|(k, _)| k == "binary").map(|(_, d)| d).collect();
        let bytes: usize = binary.iter().map(|d| d.len() * 3 / 4).sum();
        println!("{} binary frames, {:.1} MB in {:.0} s; CPU {:.2} s; other events: {:?}",
            binary.len(), bytes as f64 / 1e6, began.elapsed().as_secs_f64(), cpu() - cpu0,
            seen.iter().filter(|(k, _)| k != "binary").map(|(k, d)| format!("{k}: {}", d.chars().take(80).collect::<String>())).collect::<Vec<_>>());
        assert!(binary.len() > 100);
    }

    #[test]
    fn a_pem_bundle_splits_into_its_certificates() {
        let bundle = "x\n-----BEGIN CERTIFICATE-----\nAAA\n-----END CERTIFICATE-----\n\n-----BEGIN CERTIFICATE-----\nBBB\n-----END CERTIFICATE-----\ntrailing";
        assert_eq!(certificates(bundle), vec![
            "-----BEGIN CERTIFICATE-----\nAAA\n-----END CERTIFICATE-----".to_string(),
            "-----BEGIN CERTIFICATE-----\nBBB\n-----END CERTIFICATE-----".to_string(),
        ]);
        assert!(certificates("no certificates").is_empty());
    }
}
