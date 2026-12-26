//! Data for installed packages: tier 1 (declarative polls and actions) and tier 2
//! (a sandboxed connector, run by `connector_engine`).
//!
//! The view never talks to the network. The app makes every request: to the
//! placement's connection, with its stored credential added here, and, for a
//! connector, to the hosts its manifest declares. Connector code never sees the
//! credential, cannot reach any other host, and has no file or process access.
use crate::package_manifest::{self, Auth, Manifest, Method, Tier};
use reqwest::Url;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering},
        mpsc, Arc, LazyLock, Mutex,
    },
    time::{Duration, Instant},
};
use tauri::Manager;

const EMIT_LIMIT: usize = 1024 * 1024;
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const BODY_LIMIT: usize = 1024 * 1024;

/// The connection a placement chose: where requests go and how they authenticate.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Connection {
    pub name: String,
    pub address: String,
    /// The manifest's connection type this connection was made for, if it has types.
    #[serde(default, rename = "type")]
    pub source_type: Option<String>,
}

/// Where a placement's requests start and which saved credential they use. `base` is
/// the address resolved with the manifest's address mode (the same base Test reads);
/// `account` is the address as typed, which keys the vault. Both share one origin.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Target {
    pub base: Url,
    pub account: Url,
}

impl Target {
    pub fn new(kind: &str, address: &str) -> Result<Self, String> {
        Ok(Target { base: crate::connections::resolve(kind, address)?, account: crate::connections::endpoint_for(kind, address)? })
    }
    /// A target for a package whose manifest is in hand. An SNMP connection's base and
    /// account are its canonical `snmp://host:port`, the key Settings saved it under.
    fn of(kind: &str, manifest: &Manifest, address: &str) -> Result<Self, String> {
        let protocol = manifest.sources.as_ref().map(|s| s.protocol).unwrap_or_default();
        if protocol == crate::package_manifest::Protocol::Snmp {
            let account = crate::connections::endpoint_with(protocol, address)?;
            return Ok(Target { base: account.clone(), account });
        }
        Target::new(kind, address)
    }
}

/// The links a placement's connections become: where each is, and how it authenticates.
pub(crate) fn links_for(kind: &str, manifest: &Manifest, connections: &[Connection]) -> Result<Vec<Link>, String> {
    connections.iter().map(|c| Ok(Link {
        target: Target::of(kind, manifest, &c.address)?, name: c.name.clone(), source_type: c.source_type.clone(),
        auth: manifest.auth_for(c.source_type.as_deref()),
    })).collect()
}

/// One of a connector's connections: where it is, its name and type, and its auth.
#[derive(Clone, Debug)]
pub(crate) struct Link {
    pub target: Target,
    pub name: String,
    pub source_type: Option<String>,
    pub auth: Auth,
}

impl Link {
    fn json(&self) -> Value {
        json!({"address": self.target.base.as_str(), "name": self.name, "type": self.source_type})
    }
}

/// The connection a request is for: the one `index` names, else the connection whose
/// address the URL falls under (the longest base path wins, so two services behind one
/// reverse proxy keep their own keys), else none.
pub(crate) fn link_for<'a>(links: &'a [Link], url: &Url, index: Option<usize>) -> Result<Option<&'a Link>, String> {
    if let Some(index) = index {
        return links.get(index).map(Some).ok_or_else(|| format!("This widget has no connection {index}."));
    }
    Ok(links.iter()
        .filter(|l| same_origin(url, Some(&l.target.base)))
        .max_by_key(|l| if url.path().starts_with(l.target.base.path()) { l.target.base.path().len() } else { 0 }))
}

#[derive(Default)]
pub(crate) struct Output {
    rev: u64,
    data: Value,
    error: Option<String>,
}

#[cfg(test)]
impl Output {
    /// What the connector last emitted.
    pub(crate) fn data(&self) -> &Value {
        &self.data
    }
}

struct Feed {
    kind: String,
    /// The connector runtime's handle, for a connector-tier package.
    connector: Option<usize>,
    /// The placement's connections, the one it chose first.
    connections: Vec<Connection>,
    view: PathBuf,
    /// The manifest declares `ui`: views get `/package-ui.css`.
    ui: bool,
    /// The package's revision when this feed opened. An unpacked package that has
    /// changed since then reloads.
    revision: u64,
    viewers: HashMap<String, String>,
    last_attached: Instant,
    output: Arc<Mutex<Output>>,
    stop: Arc<AtomicBool>,
}
impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}
static FEEDS: LazyLock<Mutex<HashMap<String, Feed>>> = LazyLock::new(Default::default);
static NEXT_FEED: AtomicU64 = AtomicU64::new(1);

// ---------------------------------------------------------------- network ----

/// The origins a request may reach: the connections', then the manifest's hosts.
pub fn allowed_origins(connections: &[&Url], manifest: &Manifest) -> Vec<String> {
    // An SNMP connection has no HTTP origin (`snmp://` serializes as "null"); requests
    // reach it only through `dashledge.snmp`, never `fetch`.
    let mut origins: Vec<String> = connections.iter().filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| u.origin().ascii_serialization()).collect();
    if let Some(connector) = &manifest.connector {
        origins.extend(connector.hosts.iter().cloned());
    }
    origins
}

/// Check a URL a connector asked for. WebSocket URLs are checked as their HTTP origin.
pub fn check_url(raw: &str, origins: &[String]) -> Result<Url, String> {
    let url = Url::parse(raw).map_err(|_| format!("“{raw}” isn’t a full URL."))?;
    let http_scheme = match url.scheme() {
        "https" | "wss" => "https",
        "http" | "ws" => "http",
        _ => return Err(format!("“{raw}” must use http, https, ws or wss.")),
    };
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URLs can’t carry credentials.".into());
    }
    let mut origin_url = url.clone();
    origin_url.set_scheme(http_scheme).map_err(|_| "Invalid URL")?;
    let origin = origin_url.origin().ascii_serialization();
    if !origins.contains(&origin) {
        return Err(format!("{origin} isn’t a host this widget declared."));
    }
    Ok(url)
}

/// A discovering widget's devices: its manifest's `discover` and the browser for it.
pub(crate) struct Devices {
    pub discover: package_manifest::Discover,
    pub browser: Arc<crate::bonjour::Browser>,
}

impl Devices {
    pub(crate) fn for_manifest(manifest: &Manifest) -> Option<Devices> {
        let discover = manifest.discover.clone()?;
        let browser = crate::bonjour::Browser::get(&discover.bonjour);
        Some(Devices { discover, browser })
    }

    /// A URL on a device found right now: its scheme declared, its host an address
    /// DNS-SD resolved for the device (private or link-local), its port the declared one.
    pub(crate) fn allows(&self, url: &Url) -> bool {
        use package_manifest::DeviceScheme;
        let scheme = match url.scheme() {
            "http" => DeviceScheme::Http,
            "ws" => DeviceScheme::Ws,
            _ => return false,
        };
        let Some(ip) = url.host_str().and_then(|h| h.parse::<std::net::Ipv4Addr>().ok()) else { return false };
        self.discover.schemes.contains(&scheme)
            && url.port_or_known_default() == Some(self.discover.port)
            && url.username().is_empty() && url.password().is_none()
            && crate::bonjour::local_address(ip)
            && self.browser.knows(ip)
    }

    /// The devices as a connector sees them: `host` is the address to use with `port`.
    pub(crate) fn json(&self) -> (u64, Value) {
        let (generation, devices) = self.browser.devices();
        let list: Vec<Value> = devices.iter().map(|d| {
            let name = d.id.split_once('@').map_or(d.id.as_str(), |(_, n)| n);
            json!({"id": d.id, "name": name, "host": d.addresses[0].to_string(), "addresses": d.addresses, "port": self.discover.port,
                   "announcedPort": d.port, "household": self.discover.household.as_ref().and_then(|k| d.txt.get(k)), "txt": d.txt})
        }).collect();
        (generation, Value::Array(list))
    }

    /// Where a relative route goes when a widget has no connection: the first device found.
    #[cfg(test)]
    pub(crate) fn base(&self) -> Option<Url> {
        self.base_at(0)
    }

    /// The device base for the `turn`-th request: requests take turns across the devices
    /// found, so a view's images don't all wait on one device (a Sonos speaker reads album
    /// art off a network share one picture at a time).
    pub(crate) fn base_at(&self, turn: usize) -> Option<Url> {
        if !self.discover.schemes.contains(&package_manifest::DeviceScheme::Http) {
            return None;
        }
        // Only addresses a request may reach, as `allows` checks them (private, found now).
        let (_, devices) = self.browser.devices();
        let usable: Vec<Url> = devices.iter().filter_map(|d| d.addresses.first())
            .filter_map(|ip| Url::parse(&format!("http://{ip}:{}/", self.discover.port)).ok())
            .filter(|u| self.allows(u)).collect();
        usable.get(turn % usable.len().max(1)).cloned()
    }
}

/// Check a URL a connector asked for: a declared origin, else a discovered device.
fn check_reach(raw: &str, origins: &[String], devices: Option<&Devices>) -> Result<Url, String> {
    match check_url(raw, origins) {
        Ok(url) => Ok(url),
        Err(error) => {
            let url = Url::parse(raw).map_err(|_| error.clone())?;
            if devices.is_some_and(|d| d.allows(&url)) { Ok(url) } else { Err(error) }
        }
    }
}

fn same_origin(url: &Url, connection: Option<&Url>) -> bool {
    let scheme = |u: &Url| match u.scheme() { "wss" => "https".to_string(), "ws" => "http".to_string(), s => s.to_string() };
    connection.is_some_and(|c| {
        scheme(url) == scheme(c) && url.host_str() == c.host_str() && url.port_or_known_default() == c.port_or_known_default()
    })
}

/// A connection's saved credential, placed on a request to that connection only.
#[derive(Clone, Debug, PartialEq)]
pub enum Credential {
    Header(String, String),
    /// More than one header, such as a key ID and its secret.
    Headers(Vec<(String, String)>),
    /// A query parameter Rust sets on the URL, replacing any the package wrote.
    Query(String, String),
}

/// The saved username and key, as the manifest's auth sends them.
#[derive(Clone, Default)]
pub struct Secret {
    pub user: String,
    pub key: String,
}

impl Credential {
    pub fn for_auth(auth: &Auth, secret: &Secret) -> Option<Credential> {
        use base64::Engine;
        let (user, key) = (secret.user.as_str(), secret.key.as_str());
        let header = |name: &str, value: String| Some(Credential::Header(name.into(), value));
        match auth {
            // A sign-in session comes from `sessions`, not straight from the vault.
            Auth::None | Auth::Login(_) => None,
            // An SNMP community or SNMPv3 key goes only into SNMP messages Rust builds,
            // never onto an HTTP request, even one to the same host.
            Auth::SnmpCommunity | Auth::SnmpUsm => None,
            // A LEAP connection carries a client certificate, never a header or query key.
            Auth::LutronLeap => None,
            Auth::Headers(_) if user.is_empty() && key.is_empty() => None,
            Auth::Headers(headers) => Some(Credential::Headers(headers.iter().map(|(name, value)| (name.clone(), filled(value, user, key))).collect())),
            Auth::Basic if user.is_empty() && key.is_empty() => None,
            Auth::Basic => header("Authorization", format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(format!("{user}:{key}")))),
            _ if key.is_empty() => None,
            Auth::Pair(pair) => header(&pair.header, key.into()),
            Auth::Bearer | Auth::Mac(_) => header("Authorization", format!("Bearer {key}")),
            Auth::EmbyToken => header("X-Emby-Token", key.into()),
            Auth::PveToken => header("Authorization", format!("PVEAPIToken={key}")),
            Auth::Header { name, format } => header(name, format.as_deref().map_or_else(|| key.into(), |f| f.replace("{user}", user).replace("{key}", key))),
            Auth::Query { name } => Some(Credential::Query(name.clone(), key.into())),
        }
    }

    /// Put the credential on `url`. Returns the headers to send, if it goes in any.
    pub fn apply(&self, url: &mut Url) -> Vec<(String, String)> {
        match self {
            Credential::Header(name, value) => vec![(name.clone(), value.clone())],
            Credential::Headers(headers) => headers.clone(),
            Credential::Query(name, value) => {
                let kept: Vec<(String, String)> = url.query_pairs().filter(|(k, _)| k != name.as_str()).map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
                url.query_pairs_mut().clear().extend_pairs(kept).append_pair(name, value);
                Vec::new()
            }
        }
    }

    /// The secret texts to keep out of anything a package reads back.
    fn secrets(&self) -> Vec<&str> {
        match self {
            Credential::Header(_, value) | Credential::Query(_, value) => vec![value],
            Credential::Headers(headers) => headers.iter().map(|(_, value)| value.as_str()).collect(),
        }
    }
}

/// `format` with the saved username or key in its one placeholder.
fn filled(format: &str, user: &str, key: &str) -> String {
    if format.contains("{user}") { format.replace("{user}", user) } else { format.replace("{key}", key) }
}

/// Replace a credential the server echoed (in a redirect's Location, a body…) before a
/// package sees it. Short values aren't scrubbed: they would mangle ordinary text.
fn scrub(text: &str, credential: Option<&Credential>, key: &str) -> String {
    let mut out = text.to_string();
    for secret in credential.map(Credential::secrets).unwrap_or_default().into_iter().chain([key]) {
        if secret.len() >= 6 {
            // As `Credential::apply` writes it into a query string.
            let mut form = Url::parse("http://x/").unwrap();
            form.query_pairs_mut().append_pair("k", secret);
            let encoded = form.query().unwrap_or("k=")[2..].to_string();
            out = out.replace(secret, "[credential]").replace(&encoded, "[credential]");
        }
    }
    out
}

/// Open a WebSocket for `handle` (a connector runtime, or `STREAM_HANDLE` for view
/// streams). On the connection it carries the credential and trusts the saved CA, and
/// its frames are scrubbed of the credential (`websocket.rs`).
pub(crate) async fn open_socket(handle: usize, socket: i64, kind: &str, connection: Option<&Target>, auth: &Auth, url: Url) -> Result<(), String> {
    let (mut url, mut headers, mut ca) = (url, Vec::new(), None);
    let (mut credential, mut key) = (None, String::new());
    if let Some(t) = connection.filter(|t| *auth != Auth::None && same_origin(&url, Some(&t.base))) {
        if matches!(auth, Auth::Pair(_)) {
            return Err("A paired device is reached with fetch, not over a WebSocket.".into());
        }
        // The connection's saved CA is trusted for wss, as `send` trusts it for https.
        let (secret, saved_ca) = crate::connections::secret_and_ca(kind, &t.account)?;
        credential = match auth {
            Auth::Login(login) => {
                let client = crate::connections::service_client(kind, &t.account)?;
                Some(crate::sessions::credential(kind, t, login, &secret, &client, false).await?)
            }
            _ => Credential::for_auth(auth, &secret),
        };
        headers = credential.as_ref().map(|c| c.apply(&mut url)).unwrap_or_default();
        ca = saved_ca;
        key = secret.key;
    }
    let secrets = credential.iter().flat_map(Credential::secrets).map(str::to_string).chain([key.clone()]).collect();
    let scrubbing = credential;
    let setup = crate::websocket::Setup {
        url,
        headers,
        ca,
        scrub: Box::new(move |text| scrub(text, scrubbing.as_ref(), &key)),
        secrets,
    };
    // Held across the open, so a close that races it waits and then finds the socket.
    let mut opening = OPENING.lock().unwrap();
    if opening.remove(&socket) != Some(false) {
        return Err(CLOSED_BEFORE_OPEN.into());
    }
    crate::websocket::open(handle, socket, setup, socket_event);
    Ok(())
}

/// Sockets handed out but not yet opened natively, and whether they were closed meanwhile.
/// A close that comes first wins: `open_socket` then never opens the socket.
static OPENING: LazyLock<Mutex<HashMap<i64, bool>>> = LazyLock::new(Default::default);
pub(crate) const CLOSED_BEFORE_OPEN: &str = "The socket was closed before it opened.";

/// Register a socket before anything can close it. `open_socket` opens only a socket
/// registered here and not closed since.
pub(crate) fn begin_open(socket: i64) {
    OPENING.lock().unwrap().insert(socket, false);
}

/// Forget a registered socket that will never open, such as after a failed sign-in.
pub(crate) fn end_open(socket: i64) {
    OPENING.lock().unwrap().remove(&socket);
}

/// The socket handle view streams use; connector runtimes start at 1.
pub(crate) const STREAM_HANDLE: usize = 0;

pub(crate) fn next_socket() -> i64 {
    NEXT_SOCKET.fetch_add(1, Ordering::SeqCst)
}

pub(crate) fn socket_send_text(socket: i64, text: &str) -> Result<(), String> {
    crate::websocket::send_text(socket, text.to_string())
}

/// Close a socket, or, when it hasn't opened yet, make sure it never does.
pub(crate) fn socket_close(socket: i64) {
    let mut opening = OPENING.lock().unwrap();
    if let Some(closed) = opening.get_mut(&socket) {
        *closed = true;
        return;
    }
    drop(opening);
    crate::websocket::close(socket);
}

/// Headers a package may not set itself: credentials, the request's framing, and the
/// header its own credential uses. `Content-Type`, `Accept` and the like stay the package's.
/// Content codings are Rust's too: a compressed reply would carry an echoed credential
/// past `scrub` as bytes the package inflates itself.
fn forbidden_header(name: &str, auth: &Auth) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(lower.as_str(), "authorization" | "cookie" | "host" | "x-emby-token" | "proxy-authorization" | "content-length"
        | "accept-encoding" | "te" | "connection" | "keep-alive" | "transfer-encoding" | "upgrade")
        || matches!(auth, Auth::Header { name: own, .. } if own.eq_ignore_ascii_case(name))
        || matches!(auth, Auth::Pair(pair) if pair.header.eq_ignore_ascii_case(name))
        || matches!(auth, Auth::Headers(own) if own.keys().any(|own| own.eq_ignore_ascii_case(name)))
        || matches!(auth, Auth::Login(package_manifest::Login { session: package_manifest::LoginSession::Token { header, .. }, .. }) if header.eq_ignore_ascii_case(name))
}

#[derive(Clone)]
pub(crate) struct Request {
    pub url: Url,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// How long to wait for the reply; 15 seconds unless a connector asks for longer.
    pub timeout: Option<Duration>,
    /// A byte range Dashledge itself asks for, inclusive. Only `open_range` sets it: it
    /// widens the range so any echo of the credential lies whole inside what is read, masks
    /// that, and hands on only the bytes asked for. Range headers a package sets are still
    /// dropped when a credential goes with the request.
    pub range: Option<(u64, u64)>,
}

/// A response as packages may see it: `set-cookie` and `www-authenticate` removed and
/// an echoed credential scrubbed from the headers. `body` is raw.
pub(crate) struct Exchange {
    pub status: u16,
    pub headers: Map<String, Value>,
    pub body: Vec<u8>,
    credential: Option<Credential>,
    key: String,
}

async fn send(kind: &str, connection: Option<&Target>, auth: &Auth, request: Request) -> Result<Value, String> {
    Ok(exchange(kind, connection, auth, request).await?.into_json())
}

/// Make a request, with the connection's credential and CA when it goes to the connection.
pub(crate) async fn exchange(kind: &str, connection: Option<&Target>, auth: &Auth, request: Request) -> Result<Exchange, String> {
    open(kind, connection, auth, request).await?.read().await
}

/// Make a request as `exchange` does, but hand back the response before its body is read:
/// the `stream` capability relays a live body as it arrives. It is the same request path,
/// so the credential, the saved CA, signing in and the refusal of redirects are the same.
pub(crate) async fn open(kind: &str, connection: Option<&Target>, auth: &Auth, request: Request) -> Result<Reply, String> {
    // Only an authenticated connection has vault data (its key and any CA). Reading the
    // vault for one without auth could ask the user to unlock their connections.
    let connection = connection.filter(|t| *auth != Auth::None && same_origin(&request.url, Some(&t.base)));
    match connection {
        Some(t) => {
            let client = crate::connections::service_client(kind, &t.account)?;
            reply_from_connection(kind, t, auth, &client, &crate::connections::secret(kind, &t.account)?, request).await
        }
        None => dispatch(&crate::connections::plain_client(), None, auth, &Secret::default(), request).await,
    }
}

#[cfg(test)]
async fn to_connection(kind: &str, t: &Target, auth: &Auth, client: &reqwest::Client, secret: &Secret, request: Request) -> Result<Exchange, String> {
    reply_from_connection(kind, t, auth, client, secret, request).await?.read().await
}

/// A request to the connection with its saved credential, or its signed-in session:
/// when the server refuses the session, sign in again once.
async fn reply_from_connection(kind: &str, t: &Target, auth: &Auth, client: &reqwest::Client, secret: &Secret, request: Request) -> Result<Reply, String> {
    // Pairing saves a key only for https; never send one another way.
    if matches!(auth, Auth::Pair(_)) && (request.url.scheme() != "https" || secret.key.is_empty()) {
        return Err("This device isn’t paired yet. Pair it in Settings, under Connections.".into());
    }
    let Auth::Login(login) = auth else {
        return dispatch(client, Credential::for_auth(auth, secret), auth, secret, request).await;
    };
    let session = crate::sessions::credential(kind, t, login, secret, client, false).await?;
    let first = dispatch(client, Some(session), auth, secret, request.clone()).await?;
    // A fresh session that's refused means this request isn't allowed: don't sign in again.
    if !matches!(first.status, 401 | 403) || !crate::sessions::renewable(kind, &t.account) {
        return Ok(first);
    }
    let session = crate::sessions::credential(kind, t, login, secret, client, true).await?;
    dispatch(client, Some(session), auth, secret, request).await
}

impl Exchange {
    /// What a connector's `fetch` receives: text stays text (with any echoed credential
    /// scrubbed); other bodies go as base64, with any echo masked as a live body's is.
    fn into_json(self) -> Value {
        let (status, headers) = (self.status, self.headers);
        match String::from_utf8(self.body) {
            Ok(text) => json!({"status": status, "headers": headers, "body": scrub(&text, self.credential.as_ref(), &self.key)}),
            Err(bytes) => {
                use base64::Engine;
                let mut masker = Masker::new(self.credential.iter().flat_map(Credential::secrets).chain([self.key.as_str()]));
                let mut body = masker.push(bytes.as_bytes());
                body.extend(masker.finish());
                json!({"status": status, "headers": headers, "base64": base64::engine::general_purpose::STANDARD.encode(body)})
            }
        }
    }
}

/// A response whose body hasn't been read. Its headers are already as packages may see
/// them (see `Exchange`).
pub(crate) struct Reply {
    pub status: u16,
    pub headers: Map<String, Value>,
    response: reqwest::Response,
    credential: Option<Credential>,
    key: String,
}

impl Reply {
    /// Read the whole body, up to `RESPONSE_LIMIT`.
    async fn read(mut self) -> Result<Exchange, String> {
        let mut body = Vec::new();
        while let Some(chunk) = self.response.chunk().await.map_err(|_| "Connection interrupted")? {
            if body.len() + chunk.len() > RESPONSE_LIMIT {
                return Err("Response exceeds 8 MiB".into());
            }
            body.extend_from_slice(&chunk);
        }
        Ok(Exchange { status: self.status, headers: self.headers, body, credential: self.credential, key: self.key })
    }

    /// The next piece of the body as it arrives, `None` at its end. A live body has no
    /// size limit; it masks any echo of the credential (see `Masker`) before a view sees it.
    pub(crate) async fn chunk(&mut self) -> Result<Option<bytes::Bytes>, String> {
        self.response.chunk().await.map_err(|_| "Connection interrupted".to_string())
    }

    /// The secrets a live body must never carry to a view.
    pub(crate) fn masker(&self) -> Masker {
        Masker::new(self.credential.iter().flat_map(Credential::secrets).chain([self.key.as_str()]))
    }
}

/// Masks a credential in a binary body that arrives in pieces, as `scrub` does for text.
/// Each secret (and its query-string form) is overwritten with `*` of the same length, so
/// the body's framing is kept; the tail of each piece waits for the next in case a secret
/// spans the two.
pub(crate) struct Masker {
    secrets: Vec<Vec<u8>>,
    held: Vec<u8>,
}

impl Masker {
    pub(crate) fn new<'a>(secrets: impl Iterator<Item = &'a str>) -> Masker {
        let mut found: Vec<Vec<u8>> = Vec::new();
        for secret in secrets.filter(|s| s.len() >= 6) {
            let mut form = Url::parse("http://x/").unwrap();
            form.query_pairs_mut().append_pair("k", secret);
            let encoded = form.query().unwrap_or("k=")[2..].to_string();
            for candidate in [secret.as_bytes().to_vec(), encoded.into_bytes()] {
                if !found.contains(&candidate) {
                    found.push(candidate);
                }
            }
        }
        Masker { secrets: found, held: Vec::new() }
    }

    /// Mask `piece` and return what is safe to pass on.
    pub(crate) fn push(&mut self, piece: &[u8]) -> Vec<u8> {
        let Some(longest) = self.secrets.iter().map(Vec::len).max() else { return piece.to_vec() };
        self.held.extend_from_slice(piece);
        self.mask();
        let keep = (longest - 1).min(self.held.len());
        let rest = self.held.split_off(self.held.len() - keep);
        std::mem::replace(&mut self.held, rest)
    }

    /// What is held back, at the end of the body.
    pub(crate) fn finish(&mut self) -> Vec<u8> {
        self.mask();
        std::mem::take(&mut self.held)
    }

    /// The longest form of a secret this masker looks for (0 when there is none).
    pub(crate) fn longest(&self) -> usize {
        self.secrets.iter().map(Vec::len).max().unwrap_or(0)
    }

    fn mask(&mut self) {
        for secret in &self.secrets {
            let mut at = 0;
            while let Some(found) = self.held[at..].windows(secret.len()).position(|w| w == secret.as_slice()) {
                let start = at + found;
                self.held[start..start + secret.len()].fill(b'*');
                at = start + secret.len();
            }
        }
    }
}

/// Send a request with `credential`, which `exchange` gives only to the connection.
async fn dispatch(client: &reqwest::Client, credential: Option<Credential>, auth: &Auth, secret: &Secret, request: Request) -> Result<Reply, String> {
    let mut url = request.url.clone();
    let own = credential.as_ref().map(|c| c.apply(&mut url)).unwrap_or_default();
    let method = reqwest::Method::from_bytes(request.method.as_bytes()).map_err(|_| "Unsupported method")?;
    let mut builder = client.request(method, url).timeout(request.timeout.unwrap_or(Duration::from_secs(15)));
    for (name, value) in &request.headers {
        // With the credential on, a partial reply could split an echo of it between two
        // answers, and neither piece would match the scrubber.
        let partial = credential.is_some() && matches!(name.to_ascii_lowercase().as_str(), "range" | "if-range");
        if !forbidden_header(name, auth) && !partial {
            builder = builder.header(name.as_str(), value.as_str());
        }
    }
    for (name, value) in own {
        builder = builder.header(name, value);
    }
    if let Some((start, end)) = request.range {
        builder = builder.header("Range", format!("bytes={start}-{end}"));
    }
    if let Some(body) = request.body {
        builder = builder.body(body);
    }
    // Errors are fixed text: a reqwest error names the URL, which may carry a query key.
    let response = builder.send().await.map_err(|e| if matches!(auth, Auth::Pair(_)) { crate::pairing::failure(&e) } else { "Server unreachable" }.to_string())?;
    let status = response.status().as_u16();
    let headers: Map<String, Value> = response
        .headers()
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "set-cookie" | "www-authenticate"))
        .filter_map(|(name, value)| Some((name.as_str().to_string(), Value::String(scrub(value.to_str().ok()?, credential.as_ref(), &secret.key)))))
        .collect();
    Ok(Reply { status, headers, response, credential, key: secret.key.clone() })
}

/// How far `open_range` reads past each end of the range it was asked for, so an echo of
/// the credential that touches the range is read whole and masked. Masking keeps byte
/// lengths (`Masker` overwrites with `*`), so offsets stay exact. A credential whose
/// longest masked form is longer than this is refused rather than risked.
pub(crate) const RANGE_MARGIN: u64 = 16 * 1024;
/// The most `open_range` returns at once.
pub(crate) const RANGE_MAX: u64 = 4 * 1024 * 1024;

/// A piece of a file of `size` bytes: the bytes asked for, masked.
#[derive(Debug)]
pub(crate) struct Ranged {
    pub size: u64,
    pub bytes: Vec<u8>,
}

/// Which bytes to ask the server for to answer `start..=end` safely: the range widened by
/// `RANGE_MARGIN` on each side, clamped to the file when its size is known.
pub(crate) fn widen(start: u64, end: u64, size: Option<u64>) -> (u64, u64) {
    let from = start.saturating_sub(RANGE_MARGIN);
    let to = end.saturating_add(RANGE_MARGIN);
    (from, size.map_or(to, |s| to.min(s.saturating_sub(1))))
}

/// `Content-Range: bytes a-b/size` as (a, b, size); `*` for the size is None.
pub(crate) fn content_range(header: Option<&str>) -> Option<(u64, u64, Option<u64>)> {
    let spec = header?.trim().strip_prefix("bytes ")?;
    let (span, total) = spec.split_once('/')?;
    let (a, b) = span.split_once('-')?;
    let (a, b): (u64, u64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    let total = if total.trim() == "*" { None } else { Some(total.trim().parse().ok()?) };
    (a <= b && total.is_none_or(|t| b < t)).then_some((a, b, total))
}

/// Mask a body read from `from` and cut out `start..=end` (clamped to what was read).
/// `longest` is the longest secret form the masker looks for: it must fit in the margin
/// on each side that the read allowed, unless that side is the file's own edge.
pub(crate) fn mask_and_cut(mut masker: Masker, body: &[u8], from: u64, start: u64, end: u64, size: u64) -> Result<Vec<u8>, String> {
    let longest = masker.longest() as u64;
    let to = from + body.len() as u64; // exclusive
    let before = start - from;
    let after = to.saturating_sub(end + 1);
    let edge_before = from == 0;
    let edge_after = to >= size;
    if longest > 1 && ((!edge_before && before < longest - 1) || (!edge_after && after < longest - 1)) {
        return Err("The server’s answer didn’t leave room to check it for the credential.".into());
    }
    let mut masked = masker.push(body);
    masked.extend(masker.finish());
    let (a, b) = ((start - from) as usize, ((end + 1).min(to) - from) as usize);
    Ok(masked.get(a..b).map(<[u8]>::to_vec).unwrap_or_default())
}

/// Read bytes `start..=end` (at most `RANGE_MAX`) of a file on the connection or a
/// connector host, with the connection's credential and CA. The request asks for a wider
/// range (`widen`) and masks any echo of the credential in it before cutting, so ranged
/// answers can't carry a credential split across two of them. A server that ignores the
/// range and answers the whole file is refused once it passes what was asked for, rather
/// than read through.
pub(crate) async fn open_range(kind: &str, connection: Option<&Target>, auth: &Auth, url: Url, start: u64, end: u64, size: Option<u64>,
    accept: &str, timeout: Duration) -> Result<Ranged, String> {
    let end = end.min(start.saturating_add(RANGE_MAX - 1));
    if size.is_some_and(|s| start >= s) {
        return Err("Past the end of the file.".into());
    }
    let (from, to) = widen(start, end, size);
    let request = Request { url, method: "GET".into(), headers: vec![("Accept".into(), accept.into())], body: None, timeout: Some(timeout),
        range: Some((from, to)) };
    let mut reply = open(kind, connection, auth, request).await?;
    if (300..400).contains(&reply.status) {
        return Err("The server redirected the file; Campo-Deck doesn’t follow redirects.".into());
    }
    let (got_from, total) = match reply.status {
        206 => {
            let (a, _, total) = content_range(reply.headers.get("content-range").and_then(Value::as_str)).ok_or("The server’s range answer was malformed.")?;
            (a, total.or(size))
        }
        // The whole file from byte 0: fine for the start of a file, refused further in.
        200 => {
            let length = reply.headers.get("content-length").and_then(Value::as_str).and_then(|l| l.parse::<u64>().ok());
            (0, length.or(size))
        }
        status => return Err(format!("Server returned HTTP {status}")),
    };
    if got_from > from || (reply.status == 200 && start > RANGE_MAX) {
        return Err("The server doesn’t answer byte ranges, so Campo-Deck can’t stream this file.".into());
    }
    let size = total.ok_or("The server didn’t say how long the file is.")?;
    if start >= size {
        return Err("Past the end of the file.".into());
    }
    // Read only as far as needed: up to the widened end.
    let want = to.min(size.saturating_sub(1)) + 1 - got_from;
    let masker = reply.masker();
    let mut body = Vec::with_capacity(want.min(RANGE_MAX + 2 * RANGE_MARGIN) as usize);
    while (body.len() as u64) < want {
        let Some(piece) = reply.chunk().await? else { break };
        body.extend_from_slice(&piece);
    }
    body.truncate(want as usize);
    let end = end.min(size - 1);
    let bytes = mask_and_cut(masker, &body, got_from, start, end, size)?;
    if bytes.is_empty() {
        return Err("The server sent nothing for that range.".into());
    }
    Ok(Ranged { size, bytes })
}

// ------------------------------------------------------- tier 1: declarative --

/// Fill `{name}` placeholders. Values may only use URL-safe characters.
pub fn fill(template: &str, args: &Map<String, Value>) -> Result<String, String> {
    let names = package_manifest::placeholder_names(template).ok_or("Invalid action route")?;
    let mut out = template.to_string();
    for name in names {
        let value = args.get(&name).and_then(Value::as_str).ok_or(format!("Missing “{name}”"))?;
        if value.is_empty() || value.len() > 128 || !value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:-".contains(&b)) {
            return Err(format!("“{name}” must be 1–128 letters, digits, . _ : or -."));
        }
        // `.` and `..` are path steps: the URL would resolve them and leave the route.
        if value.bytes().all(|b| b == b'.') {
            return Err(format!("“{name}” can’t be only dots."));
        }
        out = out.replace(&format!("{{{name}}}"), value);
    }
    Ok(out)
}

fn fill_body(value: &Value, args: &Map<String, Value>) -> Result<Value, String> {
    Ok(match value {
        // Only a string that is exactly one `{name}` placeholder is filled.
        Value::String(s) if s.starts_with('{') && s.ends_with('}')
            && package_manifest::placeholder_names(s).is_some_and(|n| n.len() == 1)
            && s.matches('{').count() == 1 => Value::String(fill(s, args)?),
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| Ok((k.clone(), fill_body(v, args)?))).collect::<Result<_, String>>()?),
        Value::Array(items) => Value::Array(items.iter().map(|v| fill_body(v, args)).collect::<Result<_, _>>()?),
        other => other.clone(),
    })
}

pub(crate) fn route_url(base: &Url, route: &str) -> Url {
    let mut url = base.clone();
    let (path, query) = route.split_once('?').map_or((route, None), |(p, q)| (p, Some(q)));
    url.set_path(&format!("{}/{}", base.path().trim_end_matches('/'), path));
    url.set_query(query);
    url
}

fn run_declarative(kind: String, manifest: Manifest, target: Target, auth: Auth, output: Arc<Mutex<Output>>, stop: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        let mut due: HashMap<String, Instant> = HashMap::new();
        while !stop.load(Ordering::SeqCst) {
            for poll in &manifest.data {
                if due.get(&poll.id).is_some_and(|at| Instant::now() < *at) {
                    continue;
                }
                due.insert(poll.id.clone(), Instant::now() + Duration::from_secs(poll.every.into()));
                let request = Request { url: route_url(&target.base, &poll.path), method: "GET".into(), headers: vec![("Accept".into(), "application/json".into())], body: None, timeout: None, range: None };
                let result = tauri::async_runtime::block_on(send(&kind, Some(&target), &auth, request)).and_then(|r| {
                    let status = r["status"].as_u64().unwrap_or(0);
                    if !(200..300).contains(&status) {
                        return Err(format!("Server returned HTTP {status}"));
                    }
                    serde_json::from_str::<Value>(r["body"].as_str().unwrap_or("")).map_err(|_| "Expected a JSON response".into())
                });
                let mut out = output.lock().unwrap();
                if !out.data.is_object() {
                    out.data = json!({});
                }
                out.data[&poll.id] = match result {
                    Ok(value) => json!({"value": value, "at": chrono::Utc::now().timestamp_millis()}),
                    Err(error) => json!({"error": error, "at": chrono::Utc::now().timestamp_millis()}),
                };
                out.rev += 1;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    });
}

// ------------------------------------------------------- tier 2: connector ----

enum Event {
    Fetch { id: i64, result: Result<Value, String> },
    Socket { id: i64, kind: String, data: String },
    Command { id: i64, name: String, args: Value },
    Snmp { id: i64, result: Result<Value, String> },
    Music { id: i64, result: Result<Value, String> },
    /// A LEAP session's open, reply, event, error or close, as `{event, …}`.
    Leap { id: i64, data: Value },
    /// What the package's audio is doing (`package_audio`), for `dashledge.onAudio`.
    Audio { state: Value },
}

/// A connector's LEAP session: opening, or open.
enum LeapSlot {
    Opening { connection: usize },
    Open { connection: usize, session: Arc<crate::leap::Session> },
}
impl LeapSlot {
    fn connection(&self) -> usize {
        match self {
            LeapSlot::Opening { connection } | LeapSlot::Open { connection, .. } => *connection,
        }
    }
}
/// LEAP events a connector may have waiting before new ones are dropped.
const LEAP_QUEUE: usize = 256;

// What may wait for one connector. Every producer of an `Event` has a limit, so a server,
// a view or the connector itself can't grow the queue while the script is busy.
/// Fetches a connector may have running at once.
const FETCH_IN_FLIGHT: usize = 8;
/// Fetches a connector may have started and not yet heard back from, running or queued.
const FETCH_PENDING: usize = 128;
/// Socket events waiting across a connector's sockets, and their bytes. Past either, the
/// socket that sent the next message is closed instead of buffering more.
const SOCKET_EVENTS: usize = 1024;
const SOCKET_BYTES: usize = 32 * 1024 * 1024;
/// View commands waiting for a connector's answer.
const COMMANDS_PENDING: usize = 16;
/// Audio states waiting for a connector; later ones are dropped until it catches up.
const AUDIO_QUEUE: usize = 64;
pub(crate) const FETCH_BUSY: &str = "This widget already has 128 requests waiting.";
pub(crate) const COMMANDS_BUSY: &str = "This widget’s connector already has 16 commands waiting.";
pub(crate) const SOCKET_SLOW: &str = "The widget’s connector isn’t keeping up with this socket.";

/// A count of things waiting, with a limit checked when one is added.
#[derive(Default)]
struct Waiting(std::sync::atomic::AtomicUsize);
impl Waiting {
    /// Count one more unless `limit` already wait.
    fn take(&self, limit: usize) -> bool {
        if self.0.fetch_add(1, Ordering::SeqCst) >= limit {
            self.0.fetch_sub(1, Ordering::SeqCst);
            return false;
        }
        true
    }
    fn add(&self, n: usize) {
        self.0.fetch_add(n, Ordering::SeqCst);
    }
    fn done(&self, n: usize) {
        self.0.fetch_sub(n, Ordering::SeqCst);
    }
    fn get(&self) -> usize {
        self.0.load(Ordering::SeqCst)
    }
}

/// How long a view waits for a connector to answer a command.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(660);
static NEXT_COMMAND: AtomicI64 = AtomicI64::new(1);

struct Timer {
    id: i64,
    at: Instant,
    every: Option<Duration>,
}

struct Runtime {
    handle: usize,
    kind: String,
    links: Vec<Link>,
    origins: Vec<String>,
    tx: mpsc::Sender<Event>,
    output: Arc<Mutex<Output>>,
    timers: Mutex<Vec<Timer>>,
    storage: Arc<Mutex<Map<String, Value>>>,
    storage_file: Option<PathBuf>,
    storage_limit: usize,
    sockets: Mutex<HashMap<i64, i64>>, // global socket → connector's own id
    commands: Mutex<HashMap<i64, mpsc::Sender<Result<Value, String>>>>, // waiting views
    snmp: Arc<crate::snmp::host::State>,
    music: Arc<crate::smapi::State>,
    leap: Mutex<HashMap<i64, LeapSlot>>, // the connector's session id → session
    leap_queued: Arc<std::sync::atomic::AtomicUsize>,
    /// Fetches started and not yet handed back, and the gate on how many run at once.
    fetches: Waiting,
    fetch_gate: Arc<tokio::sync::Semaphore>,
    /// Socket events waiting, and their data's bytes.
    socket_events: Waiting,
    socket_bytes: Waiting,
    audio_queued: Waiting,
    /// A discovering widget's devices, and the list's generation last handed over.
    devices: Option<Devices>,
    devices_sent: AtomicU64,
}

impl Runtime {
    /// Queues a LEAP message for the connector unless too many already wait.
    fn leap_event(&self, id: i64, data: Value) {
        let queued = self.leap_queued.fetch_add(1, Ordering::SeqCst);
        if queued >= LEAP_QUEUE && data["event"] == "event" {
            self.leap_queued.fetch_sub(1, Ordering::SeqCst);
            return;
        }
        let _ = self.tx.send(Event::Leap { id, data });
    }
    fn leap_session(&self, id: i64) -> Result<Arc<crate::leap::Session>, String> {
        match self.leap.lock().unwrap().get(&id) {
            Some(LeapSlot::Open { session, .. }) => Ok(session.clone()),
            Some(LeapSlot::Opening { .. }) => Err("The LEAP session isn’t open yet.".into()),
            None => Err("The LEAP session is closed.".into()),
        }
    }
}

/// Opens a LEAP session for a connector in the background. A close that arrives first
/// wins: the session is closed as soon as it opens.
fn leap_open(rt: &Runtime, id: i64, connection: usize) -> Result<(), String> {
    let link = rt.links.get(connection).ok_or("That connection isn’t part of this placement.")?;
    if !link.auth.is_leap() {
        return Err("dashledge.leap() needs a connection with lutron-leap auth.".into());
    }
    {
        let mut slots = rt.leap.lock().unwrap();
        if slots.contains_key(&id) || slots.values().any(|s| s.connection() == connection) {
            return Err("A connector keeps one LEAP session per connection.".into());
        }
        slots.insert(id, LeapSlot::Opening { connection });
    }
    let (handle, kind, account) = (rt.handle, rt.kind.clone(), link.target.account.clone());
    tauri::async_runtime::spawn(async move {
        let sink: crate::leap::Sink = Arc::new(move |event| {
            let Some(rt) = runtime(handle) else { return };
            let data = match event {
                crate::leap::Event::Subscription { tag, message } => json!({"event": "event", "tag": tag, "message": message}),
                crate::leap::Event::Unsolicited(message) => json!({"event": "event", "message": message}),
                crate::leap::Event::Closed(reason) => {
                    if rt.leap.lock().unwrap().remove(&id).is_none() {
                        return;
                    }
                    json!({"event": "close", "reason": reason})
                }
            };
            rt.leap_event(id, data);
        });
        let opened = async {
            let identity = crate::leap::identity(&kind, &account)?;
            let (host, port) = crate::leap::host_port(&account)?;
            crate::leap::Session::open(&host, port, &identity, sink).await
        }
        .await;
        let Some(rt) = runtime(handle) else {
            if let Ok(session) = opened {
                session.close();
            }
            return;
        };
        // Never close a session while holding `rt.leap`: its sink takes that lock.
        let opened = {
            let mut slots = rt.leap.lock().unwrap();
            let wanted = matches!(slots.get(&id), Some(LeapSlot::Opening { .. }));
            match opened {
                Ok(session) if wanted => {
                    slots.insert(id, LeapSlot::Open { connection, session });
                    Ok(None)
                }
                // Closed while it opened: nobody is listening.
                Ok(session) => Ok(Some(session)),
                Err(error) => {
                    if wanted {
                        slots.remove(&id);
                    }
                    Err((error, wanted))
                }
            }
        };
        match opened {
            Ok(None) => rt.leap_event(id, json!({"event": "open"})),
            Ok(Some(unwanted)) => unwanted.close(),
            Err((error, true)) => {
                rt.leap_event(id, json!({"event": "error", "reason": error}));
                rt.leap_event(id, json!({"event": "close", "reason": error}));
            }
            Err(_) => {}
        }
    });
    Ok(())
}
static RUNTIMES: LazyLock<Mutex<HashMap<usize, Arc<Runtime>>>> = LazyLock::new(Default::default);
static NEXT_HANDLE: AtomicU64 = AtomicU64::new(1);
static NEXT_SOCKET: AtomicI64 = AtomicI64::new(1);

const PRELUDE: &str = include_str!("connector_prelude.js");

fn runtime(handle: usize) -> Option<Arc<Runtime>> {
    RUNTIMES.lock().unwrap().get(&handle).cloned()
}

fn host_op(rt: &Runtime, op: &str, args: Value) -> Result<Value, String> {
    match op {
        "fetch" => {
            let id = args["id"].as_i64().ok_or("Missing request ID")?;
            let url = check_reach(args["url"].as_str().unwrap_or(""), &rt.origins, rt.devices.as_ref())?;
            if !matches!(url.scheme(), "http" | "https") {
                return Err("Use WebSocket for ws URLs.".into());
            }
            let method = args["method"].as_str().unwrap_or("GET").to_ascii_uppercase();
            if !matches!(method.as_str(), "GET" | "POST" | "PUT" | "PATCH" | "DELETE" | "HEAD") {
                return Err(format!("{method} isn’t allowed."));
            }
            let body = match (args["body"].as_str(), args["bodyBase64"].as_str()) {
                (_, Some(encoded)) => {
                    use base64::Engine;
                    Some(base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|_| "Invalid binary body")?)
                }
                (Some(text), None) => Some(text.as_bytes().to_vec()),
                (None, None) => None,
            };
            if body.as_ref().is_some_and(|b| b.len() > BODY_LIMIT) {
                return Err("Request bodies are limited to 1 MiB.".into());
            }
            let headers = args["headers"].as_object().map(|h| {
                h.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string()))).take(32).collect()
            }).unwrap_or_default();
            // Up to 10 minutes for slow operations such as loading a model.
            let timeout = args["timeout"].as_f64().filter(|t| *t > 0.0).map(|t| Duration::from_secs_f64(t.min(600.0)));
            let index = args["connection"].as_u64().map(|i| i as usize);
            let link = link_for(&rt.links, &url, index)?.cloned();
            if !rt.fetches.take(FETCH_PENDING) {
                return Err(FETCH_BUSY.into());
            }
            let (kind, tx, gate) = (rt.kind.clone(), rt.tx.clone(), rt.fetch_gate.clone());
            tauri::async_runtime::spawn(async move {
                let Ok(_running) = gate.acquire_owned().await else { return };
                let (target, auth) = link.map_or((None, Auth::None), |l| (Some(l.target), l.auth));
                let result = send(&kind, target.as_ref(), &auth, Request { url, method, headers, body, timeout, range: None }).await;
                let _ = tx.send(Event::Fetch { id, result });
            });
            Ok(Value::Null)
        }
        "snmp" => {
            let id = args["id"].as_i64().ok_or("Missing request ID")?;
            let tx = rt.tx.clone();
            crate::snmp::host::start(&rt.kind, &rt.snmp, &rt.links, &args, move |result| {
                let _ = tx.send(Event::Snmp { id, result });
            })?;
            Ok(Value::Null)
        }
        "music" => {
            let id = args["id"].as_i64().ok_or("Missing request ID")?;
            let tx = rt.tx.clone();
            crate::smapi::start(&rt.kind, &rt.music, &args, move |result| {
                let _ = tx.send(Event::Music { id, result });
            })?;
            Ok(Value::Null)
        }
        "timer" => {
            let id = args["id"].as_i64().ok_or("Missing timer ID")?;
            let ms = args["ms"].as_u64().unwrap_or(0).clamp(0, 24 * 3600 * 1000);
            let every = args["repeat"].as_bool().unwrap_or(false).then(|| Duration::from_millis(ms.max(10)));
            let mut timers = rt.timers.lock().unwrap();
            if timers.len() >= 256 {
                return Err("Too many timers".into());
            }
            timers.push(Timer { id, at: Instant::now() + Duration::from_millis(ms), every });
            Ok(Value::Null)
        }
        "clearTimer" => {
            let id = args["id"].as_i64().unwrap_or(-1);
            rt.timers.lock().unwrap().retain(|t| t.id != id);
            Ok(Value::Null)
        }
        "emit" => {
            let data = args.get("data").cloned().unwrap_or(Value::Null);
            if data.to_string().len() > EMIT_LIMIT {
                return Err("emit() data is limited to 1 MiB.".into());
            }
            let mut out = rt.output.lock().unwrap();
            out.data = data;
            out.error = None;
            out.rev += 1;
            Ok(Value::Null)
        }
        "storageGet" => Ok(rt.storage.lock().unwrap().get(args["key"].as_str().unwrap_or("")).cloned().unwrap_or(Value::Null)),
        "storageSet" => {
            let key = args["key"].as_str().ok_or("Missing key")?.to_string();
            if key.is_empty() || key.len() > 128 {
                return Err("Storage keys are 1–128 characters.".into());
            }
            let mut storage = rt.storage.lock().unwrap();
            let mut next = storage.clone();
            match args.get("value") {
                None | Some(Value::Null) => { next.remove(&key); }
                Some(value) => { next.insert(key, value.clone()); }
            }
            let encoded = Value::Object(next.clone()).to_string();
            if encoded.len() > rt.storage_limit {
                return Err(format!("Storage is limited to {} bytes.", rt.storage_limit));
            }
            if let Some(file) = &rt.storage_file {
                crate::general::persist_json(file, &next)?;
            }
            *storage = next;
            Ok(Value::Null)
        }
        "commandReply" => {
            let id = args["id"].as_i64().ok_or("Missing command ID")?;
            let reply = match args["error"].as_str() {
                Some(error) => Err(error.chars().take(500).collect()),
                None => {
                    let value = args.get("value").cloned().unwrap_or(Value::Null);
                    if value.to_string().len() > EMIT_LIMIT {
                        Err("Command replies are limited to 1 MiB.".to_string())
                    } else {
                        Ok(value)
                    }
                }
            };
            if let Some(waiting) = rt.commands.lock().unwrap().remove(&id) {
                let _ = waiting.send(reply);
            }
            Ok(Value::Null)
        }
        "log" => {
            let level = match args["level"].as_str() {
                Some("warn") => "warn",
                Some("error") => "error",
                Some("info") => "info",
                Some("debug") => "debug",
                _ => "log",
            };
            log_line(&rt.kind, level, args["message"].as_str().unwrap_or(""));
            Ok(Value::Null)
        }
        "wsOpen" => {
            let local = args["id"].as_i64().ok_or("Missing socket ID")?;
            let url = check_reach(args["url"].as_str().unwrap_or(""), &rt.origins, rt.devices.as_ref())?;
            if !matches!(url.scheme(), "ws" | "wss") {
                return Err("WebSocket URLs use ws or wss.".into());
            }
            let mut sockets = rt.sockets.lock().unwrap();
            if sockets.len() >= 8 {
                return Err("A connector may keep at most 8 sockets open.".into());
            }
            let global = next_socket();
            begin_open(global);
            sockets.insert(global, local);
            drop(sockets);
            // The connector's thread isn't async: wait here for a sign-in, if any.
            let link = match link_for(&rt.links, &url, args["connection"].as_u64().map(|i| i as usize)) {
                Ok(link) => link,
                Err(error) => {
                    rt.sockets.lock().unwrap().remove(&global);
                    end_open(global);
                    return Err(error);
                }
            };
            let (target, auth) = link.map_or((None, Auth::None), |l| (Some(l.target.clone()), l.auth.clone()));
            // Open in the background, so a sign-in never holds up the connector's script.
            // A failure arrives as the socket's error and close events.
            let (handle, kind, tx) = (rt.handle, rt.kind.clone(), rt.tx.clone());
            tauri::async_runtime::spawn(async move {
                if let Err(error) = open_socket(handle, global, &kind, target.as_ref(), &auth, url).await {
                    // A failed sign-in leaves the socket registered: forget it.
                    end_open(global);
                    // Closed by the connector or its stop: there's no one to tell.
                    let tracked = runtime(handle).is_some_and(|rt| rt.sockets.lock().unwrap().remove(&global).is_some());
                    if !tracked {
                        return;
                    }
                    if let Some(rt) = runtime(handle) {
                        rt.socket_events.add(2);
                        rt.socket_bytes.add(error.len() + 4);
                    }
                    let _ = tx.send(Event::Socket { id: local, kind: "error".into(), data: error });
                    let _ = tx.send(Event::Socket { id: local, kind: "close".into(), data: "1006".into() });
                }
            });
            Ok(Value::Null)
        }
        "wsSend" | "wsClose" => {
            let local = args["id"].as_i64().unwrap_or(-1);
            let global = rt.sockets.lock().unwrap().iter().find(|(_, l)| **l == local).map(|(g, _)| *g);
            let Some(global) = global else { return Ok(Value::Null) };
            if op == "wsSend" {
                if let Some(encoded) = args["base64"].as_str() {
                    use base64::Engine;
                    let data = base64::engine::general_purpose::STANDARD.decode(encoded).map_err(|_| "Invalid binary message")?;
                    if data.len() > crate::websocket::MESSAGE_LIMIT {
                        return Err("Messages are limited to 4 MiB.".into());
                    }
                    crate::websocket::send_binary(global, data)?;
                    return Ok(Value::Null);
                }
                let text = args["text"].as_str().unwrap_or("");
                if text.len() > crate::websocket::MESSAGE_LIMIT {
                    return Err("Messages are limited to 4 MiB.".into());
                }
                crate::websocket::send_text(global, text.to_string())?;
            } else {
                rt.sockets.lock().unwrap().remove(&global);
                socket_close(global);
            }
            Ok(Value::Null)
        }
        "leapOpen" => {
            let id = args["id"].as_i64().ok_or("Missing session ID")?;
            leap_open(rt, id, args["connection"].as_u64().unwrap_or(0) as usize)?;
            Ok(Value::Null)
        }
        "leapRequest" | "leapSubscribe" => {
            let id = args["id"].as_i64().ok_or("Missing session ID")?;
            let request = args["request"].as_i64().ok_or("Missing request ID")?;
            let session = rt.leap_session(id)?;
            let url = args["url"].as_str().unwrap_or("").to_string();
            let body = args.get("body").filter(|b| !b.is_null()).cloned();
            let communique = args["type"].as_str().unwrap_or("ReadRequest").to_string();
            // A subscription's tag goes back at once, so the connector holds its
            // handler before any event on it can arrive.
            let tag = (op == "leapSubscribe").then(|| session.next_tag());
            let answer = tag.clone().map_or(Value::Null, |t| json!({"tag": t}));
            let handle = rt.handle;
            tauri::async_runtime::spawn(async move {
                let data = if let Some(tag) = tag {
                    match session.subscribe_tagged(&url, body, tag).await {
                        Ok((message, tag)) => json!({"event": "reply", "request": request, "message": message, "tag": tag}),
                        Err(error) => json!({"event": "reply", "request": request, "error": error}),
                    }
                } else {
                    match session.request(&communique, &url, body).await {
                        Ok(message) => json!({"event": "reply", "request": request, "message": message}),
                        Err(error) => json!({"event": "reply", "request": request, "error": error}),
                    }
                };
                if let Some(rt) = runtime(handle) {
                    rt.leap_event(id, data);
                }
            });
            Ok(answer)
        }
        "leapForget" => {
            let id = args["id"].as_i64().ok_or("Missing session ID")?;
            if let Ok(session) = rt.leap_session(id) {
                session.forget(args["tag"].as_str().unwrap_or(""));
            }
            Ok(Value::Null)
        }
        "leapClose" => {
            let id = args["id"].as_i64().ok_or("Missing session ID")?;
            let slot = rt.leap.lock().unwrap().remove(&id);
            if let Some(LeapSlot::Open { session, .. }) = slot {
                session.close();
            }
            Ok(Value::Null)
        }
        _ => Err(format!("Unknown connector operation {op}")),
    }
}

/// The connector's one host call (`__host` in the prelude): an operation and its
/// JSON arguments, answered `{ok}` or `{error}`.
fn host_call(handle: usize, op: &str, json: &str) -> String {
    let args: Value = serde_json::from_str(json).unwrap_or(Value::Null);
    let reply = match runtime(handle) {
        Some(rt) => match host_op(&rt, op, args) {
            Ok(value) => json!({"ok": value}),
            Err(error) => json!({"error": error}),
        },
        None => json!({"error": "Connector stopped"}),
    };
    reply.to_string()
}

/// A socket event from `websocket.rs`, for a view stream or a connector's socket.
pub(crate) fn socket_event(handle: usize, socket: i64, kind: &str, data: &str) {
    if handle == STREAM_HANDLE {
        crate::package_stream::event(socket, kind, data);
        return;
    }
    let Some(rt) = runtime(handle) else { return };
    let Some(local) = rt.sockets.lock().unwrap().get(&socket).copied() else { return };
    // A message past the limit closes its socket. Its error and close still go through:
    // there are at most two per socket, and sockets are limited.
    let message = matches!(kind, "message" | "binary");
    if message && (rt.socket_bytes.get() + data.len() > SOCKET_BYTES || !rt.socket_events.take(SOCKET_EVENTS)) {
        rt.sockets.lock().unwrap().remove(&socket);
        socket_close(socket);
        for (kind, data) in [("error", SOCKET_SLOW), ("close", "1008")] {
            rt.socket_events.add(1);
            rt.socket_bytes.add(data.len());
            let _ = rt.tx.send(Event::Socket { id: local, kind: kind.into(), data: data.into() });
        }
        return;
    }
    if !message {
        rt.socket_events.add(1);
    }
    rt.socket_bytes.add(data.len());
    let (kind, data) = (kind.to_string(), data.to_string());
    if kind == "close" {
        rt.sockets.lock().unwrap().remove(&socket);
    }
    let _ = rt.tx.send(Event::Socket { id: local, kind, data });
}

/// A connector's engine, with events handed over as JSON.
struct Context(crate::connector_engine::Engine);
impl Context {
    fn eval(&self, source: &str, url: &str) -> Result<(), String> {
        self.0.eval(source, url)
    }
    fn dispatch(&self, event: Value) -> Result<(), String> {
        self.0.dispatch(&event.to_string())
    }
}

pub(crate) struct ConnectorSetup {
    pub kind: String,
    pub package: String,
    pub source: String,
    /// The placement's connections, each with its own auth (its type may pick it).
    pub links: Vec<Link>,
    pub manifest: Manifest,
    pub storage_file: Option<PathBuf>,
}

/// The stored data of a package. Every running connector of the package shares it, since
/// they share its file: each saving its own copy would drop what the others stored.
fn shared_storage(file: &Path) -> Arc<Mutex<Map<String, Value>>> {
    type Storage = Mutex<Map<String, Value>>;
    static OPEN: LazyLock<Mutex<HashMap<PathBuf, std::sync::Weak<Storage>>>> = LazyLock::new(Default::default);
    let mut open = OPEN.lock().unwrap();
    if let Some(storage) = open.get(file).and_then(std::sync::Weak::upgrade) {
        return storage;
    }
    let saved = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let storage = Arc::new(Mutex::new(saved));
    open.retain(|_, s| s.strong_count() > 0);
    open.insert(file.to_path_buf(), Arc::downgrade(&storage));
    storage
}

/// Run a connector on its own thread until `stop` is set. Returns its handle, which
/// `package_command` uses to reach it.
pub(crate) fn run_connector(setup: ConnectorSetup, output: Arc<Mutex<Output>>, stop: Arc<AtomicBool>) -> usize {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::SeqCst) as usize;
    let failed = output.clone();
    let thread = std::thread::Builder::new().name(format!("connector {}", setup.kind)).stack_size(crate::connector_engine::THREAD_STACK);
    let spawned = thread.spawn(move || {
        // Every producer counts what it adds against a limit above, so the channel needn't.
        let (tx, rx) = mpsc::channel(); // rules-allow: unbounded-queue each Event source is capped: FETCH_PENDING, SOCKET_EVENTS/BYTES, COMMANDS_PENDING, AUDIO_QUEUE, LEAP_QUEUE, snmp and smapi QUEUED
        let storage = setup.storage_file.as_deref().map(shared_storage).unwrap_or_default();
        let bases: Vec<&Url> = setup.links.iter().map(|l| &l.target.base).collect();
        let rt = Arc::new(Runtime {
            handle,
            kind: setup.kind.clone(),
            origins: allowed_origins(&bases, &setup.manifest),
            links: setup.links.clone(),
            tx,
            output: output.clone(),
            timers: Mutex::new(Vec::new()),
            storage,
            storage_file: setup.storage_file.clone(),
            storage_limit: setup.manifest.connector.as_ref().map_or(64 * 1024, |c| c.storage as usize),
            sockets: Mutex::new(HashMap::new()),
            commands: Mutex::new(HashMap::new()),
            snmp: Arc::new(crate::snmp::host::State::new(&setup.manifest)),
            music: Arc::new(crate::smapi::State::new(&setup.manifest)),
            leap: Mutex::new(HashMap::new()),
            leap_queued: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
            fetches: Waiting::default(),
            fetch_gate: Arc::new(tokio::sync::Semaphore::new(FETCH_IN_FLIGHT)),
            socket_events: Waiting::default(),
            socket_bytes: Waiting::default(),
            audio_queued: Waiting::default(),
            devices: Devices::for_manifest(&setup.manifest),
            devices_sent: AtomicU64::new(u64::MAX),
        });
        RUNTIMES.lock().unwrap().insert(handle, rt.clone());
        let connections: Vec<Value> = setup.links.iter().map(Link::json).collect();
        let fail = |error: String| {
            // Stopping interrupts a running script; that isn't the connector's error.
            if stop.load(Ordering::SeqCst) {
                return;
            }
            log_line(&setup.kind, "error", &error);
            let mut out = output.lock().unwrap();
            out.error = Some(error);
            out.rev += 1;
        };
        let host: crate::connector_engine::Host = Box::new(move |op, json| Some(host_call(handle, op, json)));
        let context = match crate::connector_engine::Engine::new(host, crate::connector_engine::LIMITS, stop.clone()) {
            Ok(engine) => Context(engine),
            Err(error) => {
                fail(error);
                RUNTIMES.lock().unwrap().remove(&handle);
                return;
            }
        };
        let start = context.eval(PRELUDE, "dashledge://prelude")
            .and_then(|_| context.eval(&format!("__dashledge_start({})", json!({"connections": connections})), "dashledge://start"))
            .and_then(|_| context.eval(&setup.source, &format!("package://{}/connector.js", setup.package)));
        match start {
            Ok(()) => log_line(&setup.kind, "info", "Connector started."),
            Err(error) => fail(error),
        }
        while !stop.load(Ordering::SeqCst) {
            let next = rt.timers.lock().unwrap().iter().map(|t| t.at).min();
            let wait = next.map_or(Duration::from_millis(250), |at| at.saturating_duration_since(Instant::now()).min(Duration::from_millis(250)));
            // The device list, whenever the browser's changes.
            if let Some(devices) = rt.devices.as_ref().filter(|d| d.browser.generation() != rt.devices_sent.load(Ordering::SeqCst)) {
                let (generation, list) = devices.json();
                rt.devices_sent.store(generation, Ordering::SeqCst);
                if let Err(error) = context.dispatch(json!({"type": "devices", "devices": list})) {
                    fail(error);
                }
            }
            let result = match rx.recv_timeout(wait) {
                Ok(Event::Fetch { id, result }) => {
                    rt.fetches.done(1);
                    context.dispatch(match result {
                        Ok(response) => json!({"type": "fetch", "id": id, "response": response}),
                        Err(error) => json!({"type": "fetch", "id": id, "error": error}),
                    })
                }
                Ok(Event::Socket { id, kind, data }) => {
                    rt.socket_events.done(1);
                    rt.socket_bytes.done(data.len());
                    context.dispatch(json!({"type": "socket", "id": id, "event": kind, "data": data}))
                }
                Ok(Event::Command { id, name, args }) => context.dispatch(json!({"type": "command", "id": id, "name": name, "args": args})),
                Ok(Event::Audio { state }) => {
                    rt.audio_queued.done(1);
                    context.dispatch(json!({"type": "audio", "state": state}))
                }
                Ok(Event::Snmp { id, result }) => context.dispatch(match result {
                    Ok(values) => json!({"type": "snmp", "id": id, "values": values}),
                    Err(error) => json!({"type": "snmp", "id": id, "error": error}),
                }),
                Ok(Event::Music { id, result }) => context.dispatch(match result {
                    Ok(value) => json!({"type": "music", "id": id, "value": value}),
                    Err(error) => json!({"type": "music", "id": id, "error": error}),
                }),
                Ok(Event::Leap { id, mut data }) => {
                    rt.leap_queued.fetch_sub(1, Ordering::SeqCst);
                    data["type"] = json!("leap");
                    data["id"] = json!(id);
                    context.dispatch(data)
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    let now = Instant::now();
                    let fired: Vec<i64> = {
                        let mut timers = rt.timers.lock().unwrap();
                        let ids = timers.iter().filter(|t| t.at <= now).map(|t| t.id).collect::<Vec<_>>();
                        timers.retain_mut(|t| {
                            if t.at > now { return true; }
                            match t.every { Some(every) => { t.at = now + every; true } None => false }
                        });
                        ids
                    };
                    fired.into_iter().try_for_each(|id| context.dispatch(json!({"type": "timer", "id": id})))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            if let Err(error) = result {
                fail(error);
            }
        }
        for (global, _) in rt.sockets.lock().unwrap().drain() {
            socket_close(global);
        }
        rt.snmp.stop();
        rt.music.stop();
        RUNTIMES.lock().unwrap().remove(&handle);
        let sessions: Vec<_> = rt.leap.lock().unwrap().drain().collect();
        for (_, slot) in sessions {
            if let LeapSlot::Open { session, .. } = slot {
                session.close();
            }
        }
        drop(context);
    });
    if let Err(error) = spawned {
        let mut out = failed.lock().unwrap();
        out.error = Some(format!("Couldn’t start the connector: {error}"));
        out.rev += 1;
    }
    handle
}

// -------------------------------------------------------------------- logs ----

/// One line a connector wrote with `console`, or an error that stopped a script.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct LogLine {
    pub at: i64,
    pub level: &'static str,
    pub text: String,
}

const LOG_LINES: usize = 50;
/// The last lines from each package's connector, kept while the app runs.
static LOGS: Mutex<Option<HashMap<String, VecDeque<LogLine>>>> = Mutex::new(None);

pub fn log_line(kind: &str, level: &'static str, text: &str) {
    let mut logs = LOGS.lock().unwrap();
    let lines = logs.get_or_insert_with(HashMap::new).entry(kind.to_string()).or_default();
    lines.push_back(LogLine { at: chrono::Utc::now().timestamp_millis(), level, text: text.chars().take(500).collect() });
    while lines.len() > LOG_LINES {
        lines.pop_front();
    }
}

pub fn logs_for(kind: &str) -> Vec<LogLine> {
    LOGS.lock().unwrap().as_ref().and_then(|l| l.get(kind)).map(|l| l.iter().cloned().collect()).unwrap_or_default()
}

/// A package's recent connector output, for its widget page in Settings.
#[tauri::command]
pub fn package_logs(window: tauri::WebviewWindow, id: String) -> Result<Vec<LogLine>, String> {
    if window.label() != "settings" {
        return Err("Open Settings.".into());
    }
    Ok(logs_for(&id))
}

// ---------------------------------------------------------------- commands ----

fn installed_package(kind: &str) -> Result<(Manifest, PathBuf), String> {
    let (info, dir) = crate::package_store::lookup(kind).ok_or("This widget package isn’t installed.")?;
    if info.manifest.collector.is_some() {
        return Err("Bundled widgets use their own collector.".into());
    }
    Ok((info.manifest, dir))
}

pub fn reap_idle(app: tauri::AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(15));
        let windows = app.webview_windows();
        FEEDS.lock().unwrap().retain(|id, feed| {
            feed.viewers.retain(|_, label| windows.contains_key(label));
            // A package whose audio plays keeps its connector, to save progress with no view open.
            if !feed.viewers.is_empty() || crate::package_audio::holds(id) {
                feed.last_attached = Instant::now();
            }
            feed.last_attached.elapsed() < Duration::from_secs(90)
        });
        // Streams end with their viewer's window, and with their feed.
        let feeds = FEEDS.lock().unwrap();
        crate::package_stream::retain(|feed, viewer| feeds.get(feed).is_some_and(|f| f.viewers.contains_key(viewer)));
    });
}

pub fn shutdown() {
    FEEDS.lock().unwrap().clear();
}

/// The view folder of a running package feed, for the widget host to serve.
/// An installed package feed's view folder, and whether its views get the UI kit.
pub fn view_root(id: &str) -> Option<(PathBuf, bool)> {
    FEEDS.lock().unwrap().get(id).map(|f| (f.view.clone(), f.ui))
}

/// The capabilities a package's view may use, as the dashboard's bridge enforces them.
fn permission_names(manifest: &crate::package_manifest::Manifest) -> Value {
    serde_json::to_value(&manifest.permissions).unwrap_or_else(|_| json!([]))
}

#[tauri::command]
pub fn package_open(window: tauri::WebviewWindow, app: tauri::AppHandle, kind: String, connection: Option<Connection>,
    connections: Option<Vec<Connection>>, viewer: String) -> Result<Value, String> {
    if viewer.is_empty() || viewer.len() > 80 {
        return Err("Invalid viewer".into());
    }
    let (manifest, dir) = installed_package(&kind)?;
    let entry = std::path::Path::new(&manifest.view.entry).file_name().and_then(|n| n.to_str()).unwrap_or("index.html").to_string();
    let needs = manifest.sources.as_ref().is_some_and(|s| s.min > 0);
    // The placement's connections, the chosen one first, up to the manifest's count.
    let mut connections = connections.unwrap_or_else(|| connection.into_iter().collect());
    connections.truncate(manifest.sources.as_ref().map_or(0, |s| s.max as usize));
    if needs && connections.is_empty() {
        return Err("Choose a connection for this widget in Settings › Widgets.".into());
    }
    let revision = crate::package_store::revision(&kind);
    let mut feeds = FEEDS.lock().unwrap();
    if let Some((id, feed)) = feeds.iter_mut().find(|(_, f)| f.kind == kind && f.connections == connections && f.revision == revision) {
        feed.viewers.insert(viewer, window.label().into());
        feed.last_attached = Instant::now();
        return Ok(json!({"id": id, "entry": entry, "permissions": permission_names(&manifest), "commands": command_names(&manifest), "touchCommands": touch_command_names(&manifest)}));
    }
    let links = links_for(&kind, &manifest, &connections)?;
    let output = Arc::new(Mutex::new(Output::default()));
    let stop = Arc::new(AtomicBool::new(false));
    let mut connector = None;
    match manifest.tier() {
        Tier::Connector => {
            let entry = &manifest.connector.as_ref().unwrap().entry;
            let source = std::fs::read_to_string(dir.join(entry)).map_err(|_| "The connector script is missing.")?;
            let storage_file = app.path().app_local_data_dir().ok().map(|d| d.join("package-data").join(format!("{kind}.json")));
            connector = Some(run_connector(ConnectorSetup {
                kind: kind.clone(), package: kind.clone(), source,
                links: links.clone(),
                manifest: manifest.clone(), storage_file,
            }, output.clone(), stop.clone()));
        }
        // Declarative polls read the placement's first connection.
        Tier::Declarative => {
            let first = links.first().cloned().ok_or("Choose a connection")?;
            run_declarative(kind.clone(), manifest.clone(), first.target, first.auth, output.clone(), stop.clone())
        }
        Tier::View | Tier::Collector => {}
    }
    let view = dir.join(std::path::Path::new(&manifest.view.entry).parent().unwrap_or(std::path::Path::new("")));
    let id = format!("pkg-{}", NEXT_FEED.fetch_add(1, Ordering::SeqCst));
    let mut viewers = HashMap::new();
    viewers.insert(viewer, window.label().to_string());
    let ui = manifest.permissions.contains(&crate::package_manifest::Permission::Ui);
    feeds.insert(id.clone(), Feed { kind, connector, connections, view, ui, revision, viewers, last_attached: Instant::now(), output, stop });
    Ok(json!({"id": id, "entry": entry, "permissions": permission_names(&manifest), "commands": command_names(&manifest), "touchCommands": touch_command_names(&manifest)}))
}

#[tauri::command]
pub fn package_read(id: String, viewer: String, since: u64) -> Result<Value, String> {
    let feeds = FEEDS.lock().unwrap();
    let feed = feeds.get(&id).filter(|f| f.viewers.contains_key(&viewer)).ok_or("Widget disconnected")?;
    // An unpacked package's files changed: the view reopens with a fresh connector.
    if crate::package_store::revision(&feed.kind) != feed.revision {
        return Ok(json!({"reload": true}));
    }
    let out = feed.output.lock().unwrap();
    if out.rev == since {
        return Ok(Value::Null);
    }
    Ok(json!({"rev": out.rev, "data": out.data, "error": out.error}))
}

#[tauri::command]
pub fn package_ping(id: String, viewer: String) -> bool {
    FEEDS.lock().unwrap().get(&id).is_some_and(|f| f.viewers.contains_key(&viewer))
}

#[tauri::command]
pub fn package_close(id: String, viewer: String) {
    if let Some(feed) = FEEDS.lock().unwrap().get_mut(&id) {
        feed.viewers.remove(&viewer);
        feed.last_attached = Instant::now();
    }
    crate::package_stream::close_for(&id, Some(&viewer));
    crate::package_playback::close_for(&id, Some(&viewer));
    if let Some(app) = crate::APP.get() {
        crate::web_view::close(app, &id, &viewer);
    }
}

/// Whether the package a feed and viewer belong to declares `webview`, for `web_view.rs`.
pub(crate) fn webview_granted(id: &str, viewer: &str) -> Result<(), String> {
    let kind = {
        let feeds = FEEDS.lock().unwrap();
        feeds.get(id).filter(|f| f.viewers.contains_key(viewer)).map(|f| f.kind.clone()).ok_or("Widget disconnected")?
    };
    let manifest = installed_manifest(&kind)?;
    if !manifest.permissions.contains(&package_manifest::Permission::Webview) {
        return Err("This widget didn’t declare the webview permission.".into());
    }
    Ok(())
}

/// The connector commands a package declares, for the bridge.
fn command_names(manifest: &Manifest) -> Value {
    json!(manifest.connector.as_ref().map(|c| c.commands.clone()).unwrap_or_default())
}

/// The connector commands that also need the frame on screen and a fresh touch, for the bridge.
fn touch_command_names(manifest: &Manifest) -> Value {
    json!(manifest.connector.as_ref().map(|c| c.touch_commands.clone()).unwrap_or_default())
}

/// Send a declared command to the feed's connector and wait for its answer.
#[tauri::command]
pub async fn package_command(id: String, viewer: String, name: String, args: Option<Value>) -> Result<Value, String> {
    let (kind, handle) = {
        let feeds = FEEDS.lock().unwrap();
        let feed = feeds.get(&id).filter(|f| f.viewers.contains_key(&viewer)).ok_or("Widget disconnected")?;
        (feed.kind.clone(), feed.connector)
    };
    let manifest = installed_manifest(&kind)?;
    if !manifest.connector.as_ref().is_some_and(|c| c.commands.contains(&name)) {
        return Err("This widget didn’t declare that command.".into());
    }
    let args = args.unwrap_or(Value::Null);
    if args.to_string().len() > BODY_LIMIT {
        return Err("Command arguments are limited to 1 MiB.".into());
    }
    ask_connector(handle.ok_or("The widget’s connector isn’t running.")?, name, args).await
}

/// Tell a feed's connector what its package's audio is doing (`dashledge.onAudio`). A
/// feed without a running connector just doesn't hear it.
pub(crate) fn notify_audio(feed: &str, state: Value) {
    let handle = FEEDS.lock().unwrap().get(feed).and_then(|f| f.connector);
    if let Some(rt) = handle.and_then(runtime) {
        if rt.audio_queued.take(AUDIO_QUEUE) {
            let _ = rt.tx.send(Event::Audio { state });
        }
    }
}

/// Hand a command to a running connector and wait for its handler's answer.
async fn ask_connector(handle: usize, name: String, args: Value) -> Result<Value, String> {
    let rt = runtime(handle).ok_or("The widget’s connector isn’t running.")?;
    let command = NEXT_COMMAND.fetch_add(1, Ordering::SeqCst);
    let (reply, answer) = mpsc::channel();
    {
        let mut waiting = rt.commands.lock().unwrap();
        if waiting.len() >= COMMANDS_PENDING {
            return Err(COMMANDS_BUSY.into());
        }
        waiting.insert(command, reply);
    }
    rt.tx.send(Event::Command { id: command, name, args }).map_err(|_| "The widget’s connector stopped.")?;
    let result = tauri::async_runtime::spawn_blocking(move || answer.recv_timeout(COMMAND_TIMEOUT)).await.map_err(|e| e.to_string())?;
    rt.commands.lock().unwrap().remove(&command);
    result.map_err(|_| "The widget’s connector didn’t answer.".to_string())?
}

/// A running feed's package kind and one of its connections (`index`, else the first),
/// for a viewer attached to it.
pub(crate) fn feed_connection(id: &str, viewer: &str, index: Option<usize>) -> Result<(String, Option<Connection>), String> {
    let feeds = FEEDS.lock().unwrap();
    let feed = feeds.get(id).filter(|f| f.viewers.contains_key(viewer)).ok_or("Widget disconnected")?;
    let connection = match index {
        Some(i) => Some(feed.connections.get(i).cloned().ok_or_else(|| format!("This widget has no connection {i}."))?),
        None => feed.connections.first().cloned(),
    };
    Ok((feed.kind.clone(), connection))
}

/// When each package last opened a link, so a view can't open a stream of pages.
static LAST_LINK: LazyLock<Mutex<HashMap<String, std::time::Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Open a page a package view asked for in the user's browser (`links` permission). The
/// bridge lets it through only on screen and after a tap in the view; here the URL must
/// match the manifest's `links` (`link_allowed`), and a package opens at most one page a
/// second.
#[tauri::command]
pub fn package_open_link(id: String, viewer: String, url: String) -> Result<(), String> {
    let (kind, connections) = {
        let feeds = FEEDS.lock().unwrap();
        let feed = feeds.get(&id).filter(|f| f.viewers.contains_key(&viewer)).ok_or("Widget disconnected")?;
        (feed.kind.clone(), feed.connections.clone())
    };
    let manifest = installed_manifest(&kind)?;
    if !manifest.permissions.contains(&package_manifest::Permission::Links) {
        return Err("This widget didn’t declare the links permission.".into());
    }
    let origins: Vec<String> = connections.iter()
        .filter_map(|c| Url::parse(&c.address).ok()).map(|u| u.origin().ascii_serialization()).collect();
    if !package_manifest::link_allowed(&manifest.links, &origins, &url) {
        return Err("This widget may not open that page.".into());
    }
    {
        let mut last = LAST_LINK.lock().unwrap();
        let now = std::time::Instant::now();
        if last.get(&kind).is_some_and(|at| now.duration_since(*at) < Duration::from_secs(1)) {
            return Err("Wait a moment before opening another page.".into());
        }
        last.insert(kind, now);
    }
    crate::open_link::open(&url)
}

/// The manifest of an installed package, never a bundled one.
pub(crate) fn installed_manifest(kind: &str) -> Result<Manifest, String> {
    Ok(installed_package(kind)?.0)
}

/// Run a manifest-declared action against the placement's connection.
#[tauri::command]
pub async fn package_action(id: String, viewer: String, action: String, args: Map<String, Value>, connection: Option<usize>) -> Result<Value, String> {
    let (kind, connection) = feed_connection(&id, &viewer, connection)?;
    let (manifest, _) = installed_package(&kind)?;
    let declared = manifest.actions.iter().find(|a| a.id == action).ok_or("This widget didn’t declare that action.")?;
    let connection = connection.ok_or("Choose a connection")?;
    let target = Target::new(&kind, &connection.address)?;
    let path = fill(&declared.path, &args)?;
    let body = declared.body.as_ref().map(|b| fill_body(b, &args)).transpose()?.map(|b| b.to_string().into_bytes());
    let method = match declared.method { Method::Post => "POST", Method::Put => "PUT", Method::Delete => "DELETE" };
    let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
    if body.is_some() {
        headers.push(("Content-Type".into(), "application/json".into()));
    }
    let auth = manifest.auth_for(connection.source_type.as_deref());
    let response = send(&kind, Some(&target), &auth, Request { url: route_url(&target.base, &path), method: method.into(), headers, body, timeout: None, range: None }).await?;
    let status = response["status"].as_u64().unwrap_or(0);
    if !(200..300).contains(&status) {
        return Err(format!("Server returned HTTP {status}"));
    }
    Ok(json!({"status": status}))
}

#[cfg(test)]
mod tests {

    #[test]
    fn connectors_of_one_package_share_its_stored_data() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("package-data").join("plugin.test.json");
        let run = |key: &str| {
            let output = Arc::new(Mutex::new(Output::default()));
            let stop = Arc::new(AtomicBool::new(false));
            let source = format!("dashledge.onCommand('keep', async () => {{ await dashledge.storage.set('{key}', 1); return 'kept'; }}); dashledge.emit({{ready: true}});");
            let handle = run_connector(ConnectorSetup {
                kind: "plugin.test".into(), package: "plugin.test".into(), source,
                links: vec![], manifest: manifest(&[]), storage_file: Some(file.clone()),
            }, output.clone(), stop.clone());
            assert!(wait_for(&output, |o| o.data.get("ready").is_some()), "{:?}", output.lock().unwrap().error);
            (handle, stop)
        };
        // Both are running before either stores anything.
        let (a, b) = (run("a"), run("b"));
        for handle in [a.0, b.0] {
            assert_eq!(tauri::async_runtime::block_on(ask_connector(handle, "keep".into(), Value::Null)).unwrap(), json!("kept"));
        }
        let saved: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        assert_eq!(saved, json!({"a": 1, "b": 1}));
        a.1.store(true, Ordering::SeqCst);
        b.1.store(true, Ordering::SeqCst);
    }

    #[test]
    fn ranged_reads_widen_by_the_margin_and_stay_in_the_file() {
        assert_eq!(widen(0, 99, Some(1_000_000)), (0, 99 + RANGE_MARGIN));
        assert_eq!(widen(100_000, 199_999, Some(1_000_000)), (100_000 - RANGE_MARGIN, 199_999 + RANGE_MARGIN));
        assert_eq!(widen(999_000, 999_999, Some(1_000_000)), (999_000 - RANGE_MARGIN, 999_999), "clamped to the file");
        assert_eq!(content_range(Some("bytes 0-99/1000")), Some((0, 99, Some(1000))));
        assert_eq!(content_range(Some("bytes 10-19/*")), Some((10, 19, None)));
        for bad in ["bytes 20-10/100", "bytes 0-100/100", "0-9/10", "bytes x-9/10", ""] {
            assert_eq!(content_range(Some(bad)), None, "{bad}");
        }
    }

    #[test]
    fn an_echo_split_across_ranges_is_masked_in_both_and_nothing_else_changes() {
        let secret = "eyJhbGciOiJIUzI1NiJ9.dashledge-test-key";
        let size = 200_000u64;
        let mut file: Vec<u8> = (0..size).map(|i| (i % 251) as u8).collect();
        // An echo straddling byte 100 000, where one range ends and the next begins.
        let at = 100_000 - 10;
        file[at..at + secret.len()].copy_from_slice(secret.as_bytes());
        let read = |start: u64, end: u64| {
            let (from, to) = widen(start, end, Some(size));
            let body = &file[from as usize..=to as usize];
            mask_and_cut(Masker::new([secret].into_iter()), body, from, start, end, size).unwrap()
        };
        let first = read(0, 99_999);
        let second = read(100_000, size - 1);
        let mut joined = first.clone();
        joined.extend(&second);
        assert_eq!(joined.len() as u64, size, "offsets stay exact");
        assert!(!joined.windows(10).any(|w| secret.as_bytes().windows(10).any(|s| s == w)), "no piece of the echo survives");
        assert!(joined[at..at + secret.len()].iter().all(|&b| b == b'*'));
        for (i, b) in joined.iter().enumerate() {
            if i < at || i >= at + secret.len() { assert_eq!(*b, file[i], "byte {i} unchanged"); }
        }
    }

    /// A server for `requests` requests that answers byte ranges of `file` (or, with
    /// `ranges` false, the whole file every time, as some servers do).
    fn file_server(file: Vec<u8>, ranges: bool, requests: usize) -> Url {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/api/items/1/file/2", listener.local_addr().unwrap())).unwrap();
        std::thread::spawn(move || {
            for _ in 0..requests {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let head = String::from_utf8_lossy(&buf[..n]).to_lowercase();
                let range = head.lines().find_map(|l| l.strip_prefix("range: bytes=")).map(str::to_string);
                let size = file.len();
                let (status, from, to) = match range.filter(|_| ranges) {
                    Some(r) => {
                        let (a, b) = r.trim().split_once('-').unwrap();
                        let a: usize = a.parse().unwrap();
                        let b: usize = b.parse::<usize>().map_or(size - 1, |b| b.min(size - 1));
                        ("206 Partial Content", a, b)
                    }
                    None => ("200 OK", 0, size - 1),
                };
                let mut reply = format!("HTTP/1.1 {status}\r\nContent-Type: audio/mpeg\r\nContent-Length: {}\r\nConnection: close\r\n", to - from + 1);
                if status.starts_with("206") { reply += &format!("Content-Range: bytes {from}-{to}/{size}\r\n"); }
                reply += "\r\n";
                let _ = stream.write_all(reply.as_bytes());
                let _ = stream.write_all(&file[from..=to]);
            }
        });
        url
    }

    #[test]
    fn ranged_reads_get_exactly_the_bytes_asked_for() {
        let file: Vec<u8> = (0..3_000_000u32).map(|i| (i % 253) as u8).collect();
        let url = file_server(file.clone(), true, 3);
        let read = |start, end, size| tauri::async_runtime::block_on(open_range("plugin.x", None, &Auth::None, url.clone(), start, end, size, "audio/*", Duration::from_secs(5)));
        let first = read(0, 63, None).unwrap();
        assert_eq!((first.size, first.bytes.as_slice()), (3_000_000, &file[..64]), "the size comes from Content-Range");
        let middle = read(1_048_576, 2_097_151, Some(3_000_000)).unwrap();
        assert_eq!(middle.bytes, file[1_048_576..2_097_152]);
        let tail = read(2_999_990, 3_100_000, Some(3_000_000)).unwrap();
        assert_eq!(tail.bytes, file[2_999_990..], "clamped to the file");
    }

    #[test]
    fn a_server_that_ignores_ranges_is_refused_past_the_start() {
        let file: Vec<u8> = vec![9u8; 9 * 1024 * 1024];
        let url = file_server(file.clone(), false, 2);
        let read = |start, end| tauri::async_runtime::block_on(open_range("plugin.x", None, &Auth::None, url.clone(), start, end, None, "audio/*", Duration::from_secs(5)));
        assert_eq!(read(0, 99).unwrap().bytes.len(), 100, "the start of a file still plays");
        assert!(read(6 * 1024 * 1024, 6 * 1024 * 1024 + 99).unwrap_err().contains("byte ranges"), "never read through a whole file to reach a point in it");
    }

    #[test]
    fn a_ranged_read_never_follows_a_redirect() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = Url::parse(&format!("http://{}/a.mp3", listener.local_addr().unwrap())).unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0u8; 2048]);
            let _ = stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://elsewhere.example/a.mp3\r\nContent-Length: 0\r\n\r\n");
        });
        let result = tauri::async_runtime::block_on(open_range("plugin.x", None, &Auth::None, url, 0, 9, None, "audio/*", Duration::from_secs(5)));
        assert!(result.unwrap_err().contains("redirect"));
    }

    #[test]
    fn a_read_without_margin_is_refused_rather_than_risked() {
        let secret = "a-long-enough-secret";
        let body = vec![7u8; 100];
        // Asked for 50..=60 but the read started at 50, mid-file: no room before it.
        assert!(mask_and_cut(Masker::new([secret].into_iter()), &body, 50, 50, 60, 10_000).is_err());
        // At the file's own start there is nothing before to check.
        assert_eq!(mask_and_cut(Masker::new([secret].into_iter()), &body, 0, 0, 9, 100).unwrap(), vec![7u8; 10]);
    }
    use super::*;
    use std::io::{Read, Write};

    fn manifest(hosts: &[&str]) -> Manifest {
        let raw = json!({"apiVersion": 2, "id": "plugin.test", "title": "Test", "icon": "i.png", "view": {"entry": "index.html"},
            "sources": {"min": 0, "max": 1, "auth": "none"},
            "connector": {"entry": "connector.js", "hosts": hosts}});
        package_manifest::validate(&raw, package_manifest::Origin::Installed).unwrap()
    }

    /// A listener that reports whether a WebSocket handshake reached it within `wait`.
    fn handshake_listener(wait: Duration) -> (Url, std::thread::JoinHandle<bool>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = Url::parse(&format!("ws://{}/socket", listener.local_addr().unwrap())).unwrap();
        let seen = std::thread::spawn(move || {
            let until = Instant::now() + wait;
            while Instant::now() < until {
                if let Ok((mut stream, _)) = listener.accept() {
                    stream.set_nonblocking(false).unwrap();
                    stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    let mut buffer = [0u8; 2048];
                    let read = stream.read(&mut buffer).unwrap_or(0);
                    return String::from_utf8_lossy(&buffer[..read]).to_ascii_lowercase().contains("upgrade: websocket");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        });
        (url, seen)
    }

    #[test]
    fn a_socket_closed_before_it_opens_never_opens() {
        // Closed in the same tick it was opened, as `wsOpen` then `close()` does.
        let (url, seen) = handshake_listener(Duration::from_millis(800));
        let socket = next_socket();
        begin_open(socket);
        socket_close(socket);
        let opened = tauri::async_runtime::block_on(open_socket(STREAM_HANDLE, socket, "plugin.ws-test", None, &Auth::None, url));
        assert_eq!(opened, Err(CLOSED_BEFORE_OPEN.to_string()));
        assert!(!seen.join().unwrap(), "the native socket must not open");
        assert!(!OPENING.lock().unwrap().contains_key(&socket), "the closed socket is forgotten");

        // A socket nobody registered isn't opened either.
        let (url, seen) = handshake_listener(Duration::from_millis(500));
        let stray = next_socket();
        assert!(tauri::async_runtime::block_on(open_socket(STREAM_HANDLE, stray, "plugin.ws-test", None, &Auth::None, url)).is_err());
        assert!(!seen.join().unwrap());
    }

    #[test]
    fn a_socket_left_open_opens_and_a_later_close_reaches_it() {
        let (url, seen) = handshake_listener(Duration::from_secs(5));
        let socket = next_socket();
        begin_open(socket);
        tauri::async_runtime::block_on(open_socket(STREAM_HANDLE, socket, "plugin.ws-test", None, &Auth::None, url)).unwrap();
        assert!(seen.join().unwrap(), "the handshake reaches the server");
        assert!(!OPENING.lock().unwrap().contains_key(&socket));
        socket_close(socket); // Now a native close, not a mark.
        assert!(!OPENING.lock().unwrap().contains_key(&socket));
    }

    #[test]
    fn a_failed_open_is_forgotten() {
        let socket = next_socket();
        begin_open(socket);
        end_open(socket);
        assert!(!OPENING.lock().unwrap().contains_key(&socket));
    }

    #[test]
    fn requests_reach_only_the_connection_and_declared_hosts() {
        let connection = Url::parse("http://10.0.0.5:8123/api/").unwrap();
        let origins = allowed_origins(&[&connection], &manifest(&["https://api.example.com"]));
        assert!(check_url("http://10.0.0.5:8123/api/states", &origins).is_ok());
        assert!(check_url("ws://10.0.0.5:8123/api/websocket", &origins).is_ok());
        assert!(check_url("https://api.example.com/v1/x?y=1", &origins).is_ok());
        for denied in ["http://10.0.0.5:9999/", "https://10.0.0.5:8123/", "https://evil.example.com/", "http://api.example.com/",
            "file:///etc/passwd", "https://user:pw@api.example.com/", "javascript:alert(1)"] {
            assert!(check_url(denied, &origins).is_err(), "{denied}");
        }
    }

    #[test]
    fn credentials_go_only_to_the_connection_and_packages_cannot_set_them() {
        let connection = Url::parse("https://ha.local:8123/").unwrap();
        assert!(same_origin(&Url::parse("https://ha.local:8123/api").unwrap(), Some(&connection)));
        assert!(same_origin(&Url::parse("wss://ha.local:8123/ws").unwrap(), Some(&connection)));
        assert!(!same_origin(&Url::parse("https://api.example.com/").unwrap(), Some(&connection)));
        let key = |key: &str| Secret { user: String::new(), key: key.into() };
        let header = |auth: &Auth, secret: &Secret| Credential::for_auth(auth, secret).and_then(|c| c.apply(&mut connection.clone()).pop());
        assert_eq!(header(&Auth::Bearer, &key("k")).unwrap(), ("Authorization".into(), "Bearer k".into()));
        assert_eq!(header(&Auth::EmbyToken, &key("k")).unwrap().0, "X-Emby-Token");
        assert!(Credential::for_auth(&Auth::Bearer, &key("")).is_none() && Credential::for_auth(&Auth::None, &key("k")).is_none());
        let usm = Secret { user: "monitor".into(), key: "auth-passphrase".into() };
        assert!(Credential::for_auth(&Auth::SnmpCommunity, &key("public-community")).is_none(), "a community never rides an HTTP request");
        assert!(Credential::for_auth(&Auth::SnmpUsm, &usm).is_none(), "nor an SNMPv3 key");
        for name in ["Authorization", "cookie", "X-Emby-Token", "Host", "Content-Length", "Accept-Encoding", "TE", "Connection", "Transfer-Encoding"] {
            assert!(forbidden_header(name, &Auth::Bearer), "{name}");
        }
        for name in ["Accept", "X-Api-Key", "Content-Type", "content-type"] {
            assert!(!forbidden_header(name, &Auth::Bearer), "a connector sets its own {name}");
        }
        assert!(forbidden_header("x-api-key", &Auth::Header { name: "X-Api-Key".into(), format: None }), "a package can't replace its own credential header");
    }

    #[test]
    fn several_headers_go_together_and_none_is_read_back() {
        let auth: Auth = serde_json::from_value(json!({"headers": {"X-Key-Id": "{user}", "X-Secret": "{key}"}})).unwrap();
        let secret = Secret { user: "{key}-id".into(), key: "s3cret-key".into() };
        let credential = Credential::for_auth(&auth, &secret).unwrap();
        let sent = credential.apply(&mut Url::parse("https://h/").unwrap());
        assert_eq!(sent, [("X-Key-Id".to_string(), "{key}-id".to_string()), ("X-Secret".to_string(), "s3cret-key".to_string())], "a saved value isn't a format");
        assert_eq!(scrub("a {key}-id b s3cret-key", Some(&credential), ""), "a [credential] b [credential]");
        assert!(forbidden_header("x-key-id", &auth) && forbidden_header("X-SECRET", &auth));
    }

    /// A paired device's key goes out only to that device, and nothing goes unpaired.
    #[test]
    fn a_paired_device_takes_requests_only_with_its_key_over_tls() {
        let auth: Auth = serde_json::from_value(json!({"pair": {"path": "api", "body": {}, "key": "/k", "header": "X-Device-Key", "prompt": "Press"}})).unwrap();
        let (base, heard) = crate::pairing::tests::device(vec![r#"{"echo":"one-long-key"}"#]);
        let ask = |base: &Url, key: &str, client: &reqwest::Client| {
            let (target, secret) = (Target { base: base.clone(), account: base.clone() }, Secret { user: String::new(), key: key.into() });
            let request = Request { url: base.join("state").unwrap(), method: "GET".into(), headers: vec![("x-device-key".into(), "forged".into())], body: None, timeout: None, range: None };
            tauri::async_runtime::block_on(to_connection("plugin.pair-test", &target, &auth, client, &secret, request))
        };
        let client = crate::pairing::first_seen().unwrap();
        assert_eq!(ask(&base, "one-long-key", &client).unwrap().into_json()["body"], r#"{"echo":"[credential]"}"#);
        assert_eq!(*heard.lock().unwrap(), ["GET /state key=one-long-key"]);
        assert!(ask(&base, "", &client).err().unwrap().contains("isn’t paired"));
        assert!(ask(&Url::parse("http://127.0.0.1:9/").unwrap(), "k", &client).err().unwrap().contains("isn’t paired"));
    }

    #[test]
    fn header_query_and_basic_credentials_take_their_place() {
        let secret = Secret { user: "admin".into(), key: "s3cret-key".into() };
        let mut url = Url::parse("http://sab.local:8080/api?mode=queue&apikey=forged&output=json").unwrap();
        let query = Credential::for_auth(&Auth::Query { name: "apikey".into() }, &secret).unwrap();
        assert!(query.apply(&mut url).is_empty(), "a query key isn't a header");
        assert_eq!(url.query(), Some("mode=queue&output=json&apikey=s3cret-key"), "the package's own apikey is replaced");
        // A pinned image route keeps its command, and an escaped path stays one value the server
        // decodes back to the path (Tautulli's pms_image_proxy&img=/library/metadata/…).
        let mut image = Url::parse("http://t.local:8181/api/v2?cmd=pms_image_proxy&img=%2Flibrary%2Fmetadata%2F1%2Fthumb%2F2&width=300").unwrap();
        query.apply(&mut image);
        assert_eq!(image.query(), Some("cmd=pms_image_proxy&img=%2Flibrary%2Fmetadata%2F1%2Fthumb%2F2&width=300&apikey=s3cret-key"));
        let mut plain = Url::parse("http://h/").unwrap();
        let header = |auth: Auth| Credential::for_auth(&auth, &secret).unwrap().apply(&mut plain.clone()).remove(0);
        assert_eq!(header(Auth::Header { name: "X-Api-Key".into(), format: None }), ("X-Api-Key".into(), "s3cret-key".into()));
        assert_eq!(header(Auth::Header { name: "Authorization".into(), format: Some("MediaBrowser Token=\"{key}\"".into()) }).1, "MediaBrowser Token=\"s3cret-key\"");
        assert_eq!(header(Auth::Basic), ("Authorization".into(), "Basic YWRtaW46czNjcmV0LWtleQ==".into()));
        assert!(Credential::for_auth(&Auth::Basic, &Secret::default()).is_none());
        assert!(plain.query().is_none());
        plain.set_path("/x");
    }

    #[test]
    fn a_live_body_masks_the_credential_even_across_pieces() {
        let mut masker = Masker::new(["s3cret-key/+", "short"].into_iter());
        let body = b"..s3cret-key/+..s3cret-key%2F%2B..short..".to_vec();
        // Split everywhere, including inside each secret.
        for cut in 0..body.len() {
            let mut out = masker.push(&body[..cut]);
            out.extend(masker.push(&body[cut..]));
            out.extend(masker.finish());
            assert_eq!(out.len(), body.len(), "the body keeps its length and framing");
            let text = String::from_utf8(out).unwrap();
            assert_eq!(text, "..************..****************..short..", "cut at {cut}");
        }
        let mut none = Masker::new(std::iter::empty());
        assert_eq!(none.push(b"abc"), b"abc", "nothing is held back without a secret");
    }

    #[test]
    fn an_expired_session_signs_in_again_once_and_the_session_stays_hidden() {
        // An old session (SID=one) is refused, Dashledge signs in again (SID=two), the retry succeeds.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let replies = [
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nSet-Cookie: SID=two-session\r\nContent-Length: 3\r\nConnection: close\r\n\r\nOk.",
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 26\r\nConnection: close\r\n\r\n{\"echo\":\"SID=two-session\"}",
            ];
            let mut requests = Vec::new();
            for (reply, stream) in replies.iter().zip(listener.incoming()) {
                let mut stream = stream.unwrap();
                let mut buffer = [0u8; 4096];
                let n = stream.read(&mut buffer).unwrap();
                requests.push(String::from_utf8_lossy(&buffer[..n]).into_owned());
                stream.write_all(reply.as_bytes()).unwrap();
            }
            requests
        });
        let base = Url::parse(&address).unwrap();
        let target = Target { base: base.clone(), account: base.clone() };
        let auth: Auth = serde_json::from_value(json!({"login": {"path": "api/v2/auth/login", "fields": {"username": "{user}", "password": "{key}"}, "session": "cookie"}})).unwrap();
        let secret = Secret { user: "admin".into(), key: "pw-secret".into() };
        let request = Request { url: base.join("api/v2/torrents/info").unwrap(), method: "GET".into(),
            headers: vec![("Cookie".into(), "SID=forged".into())], body: None, timeout: None, range: None };
        crate::sessions::seed("plugin.retry-test", &base, Credential::Header("Cookie".into(), "SID=one-session".into()), crate::sessions::RENEW_AFTER);
        let result = tauri::async_runtime::block_on(to_connection("plugin.retry-test", &target, &auth, &crate::connections::plain_client(), &secret, request)).unwrap();
        assert_eq!(result.status, 200);
        let json = result.into_json();
        assert!(!json.to_string().contains("two-session"), "an echoed session is scrubbed: {json}");
        let requests = server.join().unwrap();
        assert!(requests[0].contains("cookie: SID=one-session") && !requests[0].contains("forged"), "{}", requests[0]);
        assert!(requests[1].starts_with("POST /api/v2/auth/login "), "a refused old session signs in again");
        assert!(requests[2].contains("cookie: SID=two-session"));
        crate::sessions::forget("plugin.retry-test", &base);
    }

    #[test]
    fn a_fresh_session_that_is_refused_does_not_sign_in_again() {
        // A permission 403 right after signing in must not post the form on every poll.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}/", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let replies = [
                "HTTP/1.1 200 OK\r\nSet-Cookie: SID=fresh\r\nContent-Length: 3\r\nConnection: close\r\n\r\nOk.",
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            ];
            let mut requests = Vec::new();
            for (reply, stream) in replies.iter().zip(listener.incoming()) {
                let mut stream = stream.unwrap();
                let mut buffer = [0u8; 4096];
                let n = stream.read(&mut buffer).unwrap();
                requests.push(String::from_utf8_lossy(&buffer[..n]).into_owned());
                stream.write_all(reply.as_bytes()).unwrap();
            }
            requests
        });
        let base = Url::parse(&address).unwrap();
        let target = Target { base: base.clone(), account: base.clone() };
        let auth: Auth = serde_json::from_value(json!({"login": {"path": "login", "fields": {"password": "{key}"}, "session": "cookie"}})).unwrap();
        let secret = Secret { user: String::new(), key: "pw".into() };
        let get = || Request { url: base.join("admin").unwrap(), method: "GET".into(), headers: vec![], body: None, timeout: None, range: None };
        let client = crate::connections::plain_client();
        for _ in 0..2 {
            let result = tauri::async_runtime::block_on(to_connection("plugin.forbidden-test", &target, &auth, &client, &secret, get())).unwrap();
            assert_eq!(result.status, 403);
        }
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("POST /login "));
        assert!(requests[1].starts_with("GET /admin ") && requests[2].starts_with("GET /admin "), "one sign-in, then the refusals come straight back");
        crate::sessions::forget("plugin.forbidden-test", &base);
    }

    #[test]
    fn an_echoed_credential_is_scrubbed_before_a_package_reads_it() {
        let credential = Credential::Query("apikey".into(), "abc/123+key".into());
        let location = "https://sab.local/api?mode=queue&apikey=abc%2F123%2Bkey";
        assert_eq!(scrub(location, Some(&credential), "abc/123+key"), "https://sab.local/api?mode=queue&apikey=[credential]");
        assert_eq!(scrub("{\"apikey\": \"abc/123+key\"}", Some(&credential), "abc/123+key"), "{\"apikey\": \"[credential]\"}");
        assert_eq!(scrub("a 1 b", Some(&Credential::Query("k".into(), "1".into())), "1"), "a 1 b", "short values are left alone");
    }

    #[test]
    fn a_query_key_reaches_the_server_but_not_the_connector() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let n = stream.read(&mut request).unwrap();
            let body = "{\"apikey\":\"sab-test-key\"}";
            write!(stream, "HTTP/1.1 302 Found\r\nLocation: https://x/api?apikey=sab-test-key\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });
        let base = Url::parse(&format!("{address}/")).unwrap();
        let auth = Auth::Query { name: "apikey".into() };
        let secret = Secret { user: String::new(), key: "sab-test-key".into() };
        let result = tauri::async_runtime::block_on(async {
            dispatch(&crate::connections::plain_client(), Credential::for_auth(&auth, &secret), &auth, &secret,
                Request { url: base.join("api?mode=queue").unwrap(), method: "GET".into(), headers: vec![], body: None, timeout: None, range: None },
            ).await?.read().await
        }).unwrap().into_json();
        assert!(server.join().unwrap().starts_with("GET /api?mode=queue&apikey=sab-test-key "));
        assert!(!result.to_string().contains("sab-test-key"), "{result}");
        assert_eq!(result["status"], 302);
    }

    #[test]
    fn a_binary_echo_is_masked_and_a_package_cant_ask_for_codings_or_ranges() {
        use base64::Engine;
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let n = stream.read(&mut request).unwrap();
            // A reply that isn't UTF-8 and echoes the token, as a compressed echo would.
            let mut body = vec![0xff, 0xfe, 0x00];
            body.extend_from_slice(b"Bearer echo-token-123");
            body.push(0xff);
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            stream.write_all(&body).unwrap();
            String::from_utf8_lossy(&request[..n]).to_ascii_lowercase()
        });
        let base = Url::parse(&format!("{address}/")).unwrap();
        let secret = Secret { user: String::new(), key: "echo-token-123".into() };
        let headers = [("Accept-Encoding", "gzip"), ("Range", "bytes=0-9"), ("If-Range", "x"), ("TE", "gzip"), ("Accept", "*/*")]
            .map(|(n, v)| (n.to_string(), v.to_string())).to_vec();
        let result = tauri::async_runtime::block_on(async {
            dispatch(&crate::connections::plain_client(), Credential::for_auth(&Auth::Bearer, &secret), &Auth::Bearer, &secret,
                Request { url: base.join("whoami").unwrap(), method: "GET".into(), headers, body: None, timeout: None, range: None },
            ).await?.read().await
        }).unwrap().into_json();
        let sent = server.join().unwrap();
        for header in ["accept-encoding: gzip", "range:", "if-range:", "te: gzip"] {
            assert!(!sent.contains(header), "{header} reached the server: {sent}");
        }
        assert!(sent.contains("accept: */*"), "ordinary headers still go: {sent}");
        let body = base64::engine::general_purpose::STANDARD.decode(result["base64"].as_str().unwrap()).unwrap();
        assert!(!body.windows(14).any(|w| w == b"echo-token-123"), "the echo is masked");
        assert_eq!(body.len(), 25, "masking keeps the body's length");
    }

    #[test]
    fn dot_segments_cant_climb_out_of_a_route() {
        for value in [".", "..", "...", "...."] {
            let args = json!({"id": value}).as_object().unwrap().clone();
            assert!(fill("api/items/{id}/favorite", &args).is_err(), "{value}");
        }
        let args = json!({"id": "v1.2", "file": ".hidden"}).as_object().unwrap().clone();
        assert_eq!(fill("api/{id}/{file}", &args).unwrap(), "api/v1.2/.hidden", "dots inside a value are fine");
        // What the refusal prevents: the URL resolves dot segments in a filled route.
        let base = Url::parse("https://proxy.lan/jellyfin/").unwrap();
        assert_eq!(route_url(&base, "api/items/../favorite").path(), "/jellyfin/api/favorite");
    }

    #[test]
    fn action_placeholders_take_only_safe_values() {
        let args = json!({"entity": "light.desk", "state": "on"}).as_object().unwrap().clone();
        assert_eq!(fill("api/{entity}/{state}", &args).unwrap(), "api/light.desk/on");
        let bad = json!({"entity": "../admin"}).as_object().unwrap().clone();
        assert!(fill("api/{entity}", &bad).is_err());
        assert!(fill("api/{missing}", &args).is_err());
        let body = fill_body(&json!({"entity_id": "{entity}", "n": 1, "note": "{not a placeholder"}), &args).unwrap();
        assert_eq!(body, json!({"entity_id": "light.desk", "n": 1, "note": "{not a placeholder"}));
    }

    /// One HTTP response from a local server, for end-to-end connector tests.
    fn serve_once(body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0u8; 4096];
            let n = stream.read(&mut request).unwrap();
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            String::from_utf8_lossy(&request[..n]).into_owned()
        });
        (address, handle)
    }

    fn snmp_manifest() -> Manifest {
        let raw = json!({"apiVersion": 2, "id": "plugin.snmp-test", "title": "SNMP", "icon": "i.png", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 3, "protocol": "snmp", "auth": "snmp-community"},
            "snmp": {"oids": ["1.3.6.1.2.1.1"]}, "connector": {"entry": "connector.js"}, "permissions": ["snmp"]});
        package_manifest::validate(&raw, package_manifest::Origin::Installed).unwrap()
    }

    /// A v2c agent on localhost that answers every Get with sysName "edge-sw" and a
    /// sysContact that echoes the community.
    fn snmp_agent() -> u16 {
        use crate::snmp::pdu::{CommunityMessage, Kind, Value as V, VarBind};
        let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        socket.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        std::thread::spawn(move || {
            let mut buf = vec![0u8; 65_535];
            while let Ok((n, from)) = socket.recv_from(&mut buf) {
                let Ok(mut m) = CommunityMessage::decode(&buf[..n]) else { continue };
                // A request for sysLocation waits, so tests can stop a connector mid-request.
                if m.pdu.varbinds.iter().any(|v| v.oid.ends_with(&[6, 0])) { continue; }
                let community = String::from_utf8_lossy(&m.community).to_string();
                m.pdu.kind = Kind::Response;
                m.pdu.varbinds = m.pdu.varbinds.iter().map(|v| VarBind { oid: v.oid.clone(), value: match v.oid.as_slice() {
                    [.., 5, 0] => V::String(b"edge-sw".to_vec()),
                    _ => V::String(format!("noc, community {community}").into_bytes()),
                } }).collect();
                let _ = socket.send_to(&m.encode(), from);
            }
        });
        port
    }

    #[test]
    fn a_connector_reads_snmp_through_the_host_and_never_sees_the_community() {
        *crate::snmp::host::TEST_LOADER.lock().unwrap() = Some(|_, _| Ok((Secret { user: String::new(), key: "s3cret-community".into() }, None)));
        let port = snmp_agent();
        let device = Url::parse(&format!("snmp://127.0.0.1:{port}")).unwrap();
        let http = Url::parse("http://127.0.0.1:9/").unwrap();
        let snmp_link = Link { target: Target { base: device.clone(), account: device }, name: "Switch".into(), source_type: None, auth: Auth::SnmpCommunity };
        let http_link = Link { target: Target { base: http.clone(), account: http }, name: "Web".into(), source_type: None, auth: Auth::None };
        let source = r#"
            const refusal = p => p.then(() => 'allowed', e => e.message);
            (async () => {
                const got = await dashledge.snmp.get(['1.3.6.1.2.1.1.5.0', '1.3.6.1.2.1.1.4.0'], {timeout: 1000});
                dashledge.emit({
                    got,
                    outside: await refusal(dashledge.snmp.get('1.3.6.1.4.1.9.9.0')),
                    http: await refusal(dashledge.snmp.get('1.3.6.1.2.1.1.5.0', {connection: 1})),
                    missing: await refusal(dashledge.snmp.get('1.3.6.1.2.1.1.5.0', {connection: 7})),
                    set: await refusal(new Promise((ok, no) => { try { ok(dashledge.snmp.set()); } catch (e) { no(e); } })),
                    connections: dashledge.connections.map(c => c.address),
                });
            })().catch(e => dashledge.emit({failed: String(e)}));
        "#;
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        run_connector(ConnectorSetup {
            kind: "plugin.snmp-test".into(), package: "plugin.snmp-test".into(), source: source.into(),
            links: vec![snmp_link, http_link], manifest: snmp_manifest(), storage_file: None,
        }, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("got").is_some() || o.data.get("failed").is_some()), "{:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        stop.store(true, Ordering::SeqCst);
        assert_eq!(data["got"][0], json!({"oid": "1.3.6.1.2.1.1.5.0", "type": "string", "value": "edge-sw", "hex": "656467652d7377"}), "{data}");
        assert_eq!(data["got"][1]["value"], "noc, community ****************", "an echoed community is masked");
        assert!(!data.to_string().contains("s3cret"), "the community appears nowhere");
        assert!(data["outside"].as_str().unwrap().contains("outside the OIDs"));
        assert!(data["http"].as_str().unwrap().contains("isn’t an SNMP device"));
        assert!(data["missing"].as_str().unwrap().contains("isn’t an SNMP device"));
        assert!(data["set"].as_str().unwrap().contains("not a function"), "there is no snmp.set");
        assert_eq!(data["connections"][0], json!(format!("snmp://127.0.0.1:{port}")));
    }

    #[test]
    fn a_connector_searches_a_music_service_and_never_sees_the_sign_in() {
        let _one = crate::smapi::TEST_SERIAL.blocking_lock();
        crate::smapi::tests::signed_in();
        *crate::smapi::TEST_POST.lock().unwrap() = Some(|_, envelope| {
            assert!(envelope.contains("<token>tok-SECRET-0001</token>") && envelope.contains("<term>jazz</term>"));
            (200, "<searchResponse><title>Kind of Blue</title><echo>tok-SECRET-0001/key-SECRET-0002</echo></searchResponse>".into())
        });
        let manifest = crate::package_manifest::validate(&json!({"apiVersion": 2, "id": "plugin.sonos", "title": "Sonos", "icon": "i.svg",
            "view": {"entry": "index.html"}, "connector": {"entry": "connector.js"}, "permissions": ["music.services"],
            "musicServices": [{"id": 12, "name": "Spotify", "endpoint": "https://spotify-v5.ws.sonos.com/smapi", "link": "appLink"}]}),
            crate::package_manifest::Origin::Installed).unwrap();
        let source = r#"
            const refusal = p => p.then(() => 'allowed', e => e.message);
            (async () => {
                const found = await dashledge.musicService(12, 'search', {id: 'tracks', term: 'jazz', count: 5}, {household: 'Sonos_TEST.H'});
                dashledge.emit({
                    found,
                    write: await refusal(dashledge.musicService(12, 'deleteItem', {id: 'x'}, {household: 'Sonos_TEST.H'})),
                    other: await refusal(dashledge.musicService(204, 'search', {}, {household: 'Sonos_TEST.H'})),
                    unlinked: await refusal(dashledge.musicService(12, 'search', {}, {household: 'Sonos_ELSEWHERE'})),
                    header: await refusal(dashledge.musicService(12, 'search', {loginToken: 'x'}, {household: 'Sonos_TEST.H'})),
                });
            })().catch(e => dashledge.emit({failed: String(e)}));
        "#;
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        run_connector(ConnectorSetup {
            kind: "plugin.sonos".into(), package: "plugin.sonos".into(), source: source.into(),
            links: vec![], manifest, storage_file: None,
        }, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("found").is_some() || o.data.get("failed").is_some()), "{:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        stop.store(true, Ordering::SeqCst);
        assert!(data["found"]["xml"].as_str().unwrap().contains("<title>Kind of Blue</title>"), "{data}");
        assert!(!data.to_string().contains("SECRET"), "the sign-in appears nowhere: {data}");
        assert!(data["write"].as_str().unwrap().contains("isn’t a call Campo-Deck sends"));
        assert!(data["other"].as_str().unwrap().contains("isn’t one this widget declares"));
        assert_eq!(data["unlinked"], "Sign in to Spotify first.");
        assert!(data["header"].as_str().unwrap().contains("takes no"));
    }

    #[test]
    fn layout_connections_become_snmp_links_keyed_like_settings_saved_them() {
        let mut manifest = snmp_manifest();
        let sources = manifest.sources.as_mut().unwrap();
        sources.types = serde_json::from_value(json!([{"id": "v2c", "label": "v2c"}, {"id": "v3", "label": "v3", "auth": "snmp-usm"}])).unwrap();
        // As ui/editor.js stores them: the canonical address, the type, maybe no name.
        let layout: Vec<Connection> = serde_json::from_value(json!([
            {"name": "", "address": "snmp://core-sw.lan:161", "type": "v3"},
            {"name": "UPS", "address": "ups.lan:1161", "type": "v2c"},
        ])).unwrap();
        let links = links_for("plugin.snmp-test", &manifest, &layout).unwrap();
        assert_eq!(links[0].target.account.as_str(), "snmp://core-sw.lan:161");
        assert_eq!(links[0].target.account, crate::connections::snmp_endpoint("core-sw.lan").unwrap(), "the vault key set_secret used");
        assert_eq!(links[0].auth, Auth::SnmpUsm);
        assert_eq!((links[1].target.base.as_str(), &links[1].auth), ("snmp://ups.lan:1161", &Auth::SnmpCommunity));
        let bad: Vec<Connection> = serde_json::from_value(json!([{"name": "", "address": "https://sw.lan/", "type": "v2c"}])).unwrap();
        assert!(links_for("plugin.snmp-test", &manifest, &bad).is_err(), "an HTTP address can't become an SNMP link");
    }

    #[test]
    fn test_reads_the_devices_system_group_and_its_name() {
        *crate::snmp::host::TEST_LOADER.lock().unwrap() = Some(|_, _| Ok((Secret { user: String::new(), key: "s3cret-community".into() }, None)));
        let port = snmp_agent();
        let device = Url::parse(&format!("snmp://127.0.0.1:{port}")).unwrap();
        let reply = tauri::async_runtime::block_on(crate::snmp::host::test("plugin.snmp-test", &Auth::SnmpCommunity, &device, &device)).unwrap();
        assert_eq!(reply["ok"], true);
        assert_eq!(reply["sysName"], "edge-sw");
        assert_eq!(reply["sysDescr"], "noc, community ****************", "Test masks an echo too");
        let silent = Url::parse("snmp://127.0.0.1:9").unwrap();
        let err = tauri::async_runtime::block_on(crate::snmp::host::test("plugin.snmp-test", &Auth::SnmpUsm, &silent, &silent)).unwrap_err();
        assert!(err.contains("SNMPv3 settings"), "a v3 connection without its settings says so: {err}");
    }

    #[test]
    fn snmp_needs_the_permission_and_stopping_aborts_pending_requests() {
        let mut no_permission = snmp_manifest();
        no_permission.permissions.clear();
        let state = crate::snmp::host::State::new(&no_permission);
        let device = Url::parse("snmp://127.0.0.1:161").unwrap();
        let links = vec![Link { target: Target { base: device.clone(), account: device }, name: "S".into(), source_type: None, auth: Auth::SnmpCommunity }];
        let refused = crate::snmp::host::start("plugin.snmp-test", &Arc::new(state), &links, &json!({"op": "get", "oids": ["1.3.6.1.2.1.1.5.0"]}), |_| {});
        assert!(refused.unwrap_err().contains("snmp permission"));

        // The loader is shared by tests running at once, so both set the same one.
        *crate::snmp::host::TEST_LOADER.lock().unwrap() = Some(|_, _| Ok((Secret { user: String::new(), key: "s3cret-community".into() }, None)));
        let port = snmp_agent();
        let device = Url::parse(&format!("snmp://127.0.0.1:{port}")).unwrap();
        let links = vec![Link { target: Target { base: device.clone(), account: device }, name: "S".into(), source_type: None, auth: Auth::SnmpCommunity }];
        let state = Arc::new(crate::snmp::host::State::new(&snmp_manifest()));
        let answered = Arc::new(AtomicBool::new(false));
        let mut busy = None;
        // sysLocation never answers, so these all wait (4 in flight, the rest queued).
        for _ in 0..(crate::snmp::host::IN_FLIGHT + crate::snmp::host::QUEUED + 1) {
            let flag = answered.clone();
            let args = json!({"op": "get", "oids": ["1.3.6.1.2.1.1.6.0"], "timeout": 10_000, "retries": 0});
            if let Err(e) = crate::snmp::host::start("plugin.snmp-test", &state, &links, &args, move |_| flag.store(true, Ordering::SeqCst)) {
                busy = Some(e);
            }
        }
        assert!(busy.unwrap().contains("SNMP is busy"), "past the queue the request is refused");
        std::thread::sleep(Duration::from_millis(200));
        state.stop();
        std::thread::sleep(Duration::from_millis(300));
        assert!(!answered.load(Ordering::SeqCst), "stopped requests never answer");
    }

    fn wait_for(output: &Arc<Mutex<Output>>, pred: impl Fn(&Output) -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(8) {
            if pred(&output.lock().unwrap()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    }

    fn link(url: Url, source_type: Option<&str>) -> Link {
        Link { target: Target { base: url.clone(), account: url }, name: "Test".into(), source_type: source_type.map(str::to_string), auth: Auth::None }
    }

    #[test]
    fn a_request_goes_to_the_connection_it_falls_under() {
        let radarr = link(Url::parse("http://media.local/radarr/").unwrap(), Some("radarr"));
        let sonarr = link(Url::parse("http://media.local/sonarr/").unwrap(), Some("sonarr"));
        let sab = link(Url::parse("http://sab.local:8080/").unwrap(), None);
        let links = vec![radarr, sonarr, sab];
        let pick = |url: &str, index| link_for(&links, &Url::parse(url).unwrap(), index).unwrap().map(|l| l.source_type.clone());
        assert_eq!(pick("http://media.local/sonarr/api/v3/queue", None), Some(Some("sonarr".into())), "two services behind one proxy keep their own keys");
        assert_eq!(pick("http://media.local/radarr/api/v3/movie", None), Some(Some("radarr".into())));
        assert_eq!(pick("http://sab.local:8080/api?mode=queue", None), Some(None));
        assert_eq!(pick("https://api.example.com/x", None), None, "a declared host is no connection");
        assert_eq!(pick("http://media.local/sonarr/api", Some(0)), Some(Some("radarr".into())), "an explicit index wins");
        assert!(link_for(&links, &Url::parse("http://sab.local:8080/").unwrap(), Some(9)).is_err());
    }

    #[test]
    fn snmp_connections_stay_out_of_http_routing() {
        let switch = Url::parse("snmp://switch.local:161").unwrap();
        let ups = Url::parse("snmp://ups.local:161").unwrap();
        let api = Url::parse("http://switch.local/api/").unwrap();
        let links = vec![link(switch.clone(), Some("v2c")), link(ups.clone(), Some("v3")), link(api.clone(), None)];
        let manifest: Manifest = serde_json::from_value(json!({"apiVersion": 2, "id": "plugin.snmp", "title": "S", "icon": "i.svg", "view": {"entry": "index.html"},
            "connector": {"entry": "c.js", "hosts": ["https://logos.example.com"]}})).unwrap();
        let origins = allowed_origins(&[&switch, &ups, &api], &manifest);
        assert_eq!(origins, ["http://switch.local", "https://logos.example.com"], "no \"null\" origin for SNMP");
        assert!(check_url("http://switch.local:161/", &origins).is_err(), "fetch can't aim at the agent's port by host alone");
        let pick = |url: &str| link_for(&links, &Url::parse(url).unwrap(), None).unwrap().map(|l| l.target.base.clone());
        assert_eq!(pick("http://switch.local/api/ports"), Some(api), "the HTTP connection on the same host gets the request");
        assert_eq!(pick("http://ups.local/"), None, "an SNMP connection never receives an HTTP request");
        assert!(!same_origin(&Url::parse("http://switch.local:161/").unwrap(), Some(&switch)));
    }

    #[test]
    fn a_view_command_reaches_the_connectors_handler_and_its_answer_returns() {
        let source = r#"
            dashledge.onCommand('pause', args => ({paused: true, minutes: args.minutes}));
            dashledge.onCommand('slow', async () => { await new Promise(r => setTimeout(r, 30)); return 'done'; });
            dashledge.onCommand('broken', () => { throw new Error('queue is locked'); });
            dashledge.emit({ready: true});
        "#;
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = run_connector(ConnectorSetup {
            kind: "plugin.test".into(), package: "plugin.test".into(), source: source.into(),
            links: vec![], manifest: manifest(&[]), storage_file: None,
        }, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("ready").is_some()), "{:?}", output.lock().unwrap().error);
        let ask = |name: &str, args: Value| tauri::async_runtime::block_on(ask_connector(handle, name.into(), args));
        assert_eq!(ask("pause", json!({"minutes": 30})).unwrap(), json!({"paused": true, "minutes": 30}));
        assert_eq!(ask("slow", Value::Null).unwrap(), json!("done"), "a handler may answer with a promise");
        assert_eq!(ask("broken", Value::Null).unwrap_err(), "queue is locked");
        assert!(ask("missing", Value::Null).unwrap_err().contains("doesn’t handle"));
        stop.store(true, Ordering::SeqCst);
    }

    fn start_with(source: &str, links: Vec<Link>) -> (usize, Arc<Mutex<Output>>, Arc<AtomicBool>) {
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = run_connector(ConnectorSetup {
            kind: "plugin.test".into(), package: "plugin.test".into(), source: source.into(),
            links, manifest: manifest(&[]), storage_file: None,
        }, output.clone(), stop.clone());
        (handle, output, stop)
    }

    #[test]
    fn fetches_run_eight_at_a_time_and_past_128_waiting_are_refused() {
        // A server that accepts and never answers, counting connections.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicU64::new(0));
        let count = accepted.clone();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                count.fetch_add(1, Ordering::SeqCst);
                held.push(stream);
            }
        });
        let source = format!(r#"
            const refused = [];
            for (let i = 0; i < 130; i++) fetch('http://127.0.0.1:{port}/slow/' + i).catch(e => {{ refused.push(String(e.message || e)); dashledge.emit({{refused}}); }});
        "#);
        let (_, output, stop) = start_with(&source, vec![link(Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap(), None)]);
        assert!(wait_for(&output, |o| o.data["refused"].as_array().is_some_and(|r| r.len() == 2)), "{:?}", output.lock().unwrap().data);
        assert_eq!(output.lock().unwrap().data["refused"], json!([FETCH_BUSY, FETCH_BUSY]), "the 129th and 130th are refused");
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(accepted.load(Ordering::SeqCst), FETCH_IN_FLIGHT as u64, "the rest wait their turn");
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_socket_a_busy_connector_cant_keep_up_with_is_closed() {
        let port = crate::websocket::tests::server(|stream| async move {
            use futures_util::SinkExt;
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            for i in 0..(SOCKET_EVENTS + 500) {
                if ws.send(tokio_tungstenite::tungstenite::Message::text(format!("m{i}"))).await.is_err() {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        });
        // The open handler keeps the connector busy while the server sends.
        let source = format!(r#"
            let messages = 0, error = null;
            const ws = new WebSocket('ws://127.0.0.1:{port}/');
            ws.onopen = () => {{ const end = Date.now() + 1500; while (Date.now() < end) {{}} }};
            ws.onmessage = () => {{ messages++; }};
            ws.onerror = e => {{ error = e.message; }};
            ws.onclose = e => dashledge.emit({{messages, error, code: e.code}});
        "#);
        let (handle, output, stop) = start_with(&source, vec![link(Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap(), None)]);
        assert!(wait_for(&output, |o| o.data.get("code").is_some()), "{:?} {:?}", output.lock().unwrap().data, output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        assert_eq!((data["error"].as_str(), data["code"].as_i64()), (Some(SOCKET_SLOW), Some(1008)), "{data}");
        assert!(data["messages"].as_u64().unwrap() <= SOCKET_EVENTS as u64, "{data}");
        let rt = runtime(handle).unwrap();
        assert_eq!((rt.socket_events.get(), rt.socket_bytes.get()), (0, 0), "everything queued was handed over");
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn commands_past_sixteen_waiting_are_refused() {
        let (handle, output, stop) = start_with(r#"
            dashledge.onCommand('hang', () => new Promise(() => {}));
            dashledge.onCommand('quick', () => 'ok');
            dashledge.emit({ready: true});
        "#, vec![]);
        assert!(wait_for(&output, |o| o.data.get("ready").is_some()));
        for _ in 0..COMMANDS_PENDING {
            tauri::async_runtime::spawn(ask_connector(handle, "hang".into(), Value::Null));
        }
        let rt = runtime(handle).unwrap();
        let start = Instant::now();
        while rt.commands.lock().unwrap().len() < COMMANDS_PENDING && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(10));
        }
        let ask = |name: &str| tauri::async_runtime::block_on(ask_connector(handle, name.into(), Value::Null));
        assert_eq!(ask("quick").unwrap_err(), COMMANDS_BUSY);
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn waiting_counts_refuse_past_their_limit_and_come_back_down() {
        let waiting = Waiting::default();
        assert!(waiting.take(2) && waiting.take(2));
        assert!(!waiting.take(2), "a third is refused");
        assert_eq!(waiting.get(), 2, "and isn't counted");
        waiting.done(1);
        assert!(waiting.take(2));
        waiting.add(3);
        waiting.done(5);
        assert_eq!(waiting.get(), 0);
    }

    #[test]
    fn a_connector_hears_its_audio_and_a_bad_handler_stops_nothing() {
        let source = r#"
            let heard = [];
            dashledge.onAudio(state => { heard.push(state.status + '@' + state.position + ':' + state.key); dashledge.emit({heard}); if (state.status === 'paused') throw new Error('oops'); });
            dashledge.emit({ready: true});
        "#;
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let handle = run_connector(ConnectorSetup {
            kind: "plugin.test".into(), package: "plugin.test".into(), source: source.into(),
            links: vec![], manifest: manifest(&[]), storage_file: None,
        }, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("ready").is_some()));
        let rt = runtime(handle).unwrap();
        for (status, position) in [("paused", 10), ("playing", 42)] {
            rt.tx.send(Event::Audio { state: json!({"status": status, "position": position, "key": "play_1"}) }).unwrap();
        }
        assert!(wait_for(&output, |o| o.data["heard"].as_array().is_some_and(|h| h.len() == 2)), "{:?}", output.lock().unwrap().data);
        assert_eq!(output.lock().unwrap().data["heard"], json!(["paused@10:play_1", "playing@42:play_1"]), "a throwing handler doesn't stop the next call");
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_connector_sees_every_connection_of_its_placement() {
        let source = r#"dashledge.emit({count: dashledge.connections.length, first: dashledge.connection.name, frozen: Object.isFrozen(dashledge.connections),
            types: dashledge.connections.map(c => c.type)});"#;
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        run_connector(ConnectorSetup {
            kind: "plugin.test".into(), package: "plugin.test".into(), source: source.into(),
            links: vec![link(Url::parse("http://a.local/").unwrap(), Some("radarr")), link(Url::parse("http://b.local/").unwrap(), Some("sonarr"))],
            manifest: manifest(&[]), storage_file: None,
        }, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("count").is_some()), "{:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        assert_eq!(data, json!({"count": 2, "first": "Test", "frozen": true, "types": ["radarr", "sonarr"]}));
        stop.store(true, Ordering::SeqCst);
    }

    /// The device tests share the global browser for `_sonos._tcp`; one runs at a time.
    static DEVICE_TESTS: Mutex<()> = Mutex::new(());

    fn speaker(id: &str, ip: &str, household: &str) -> crate::bonjour::Device {
        crate::bonjour::Device { id: id.into(), host: "sonos-test.local".into(), addresses: vec![ip.parse().unwrap()], port: 1443,
            txt: [("hhid".to_string(), household.to_string())].into_iter().collect() }
    }

    fn discovering(schemes: serde_json::Value) -> Manifest {
        package_manifest::validate(&json!({"apiVersion": 2, "id": "plugin.discover-test", "title": "Sonos", "icon": "i.svg", "view": {"entry": "index.html"},
            "discover": {"bonjour": "_sonos._tcp", "port": 1400, "schemes": schemes, "household": "hhid"},
            "connector": {"entry": "connector.js", "hosts": ["https://lrclib.net"]}}), package_manifest::Origin::Installed).unwrap()
    }

    /// Every check a request to a discovered device passes, and each one refused.
    #[test]
    fn connectors_reach_found_devices_on_the_declared_port_only() {
        let _one = DEVICE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        let browser = crate::bonjour::Browser::fake("_sonos._tcp", vec![
            speaker("RINCON_A@Office", "192.168.1.225", "Sonos_H1"),
            speaker("RINCON_B@Kitchen", "192.168.1.97", "Sonos_H1"),
            // A device announcing a public address is never reachable, even though found.
            speaker("RINCON_EVIL@Evil", "8.8.8.8", "Sonos_H1"),
        ]);
        let devices = Devices::for_manifest(&discovering(json!(["http", "ws"]))).unwrap();
        assert!(Arc::ptr_eq(&devices.browser, &browser));
        let origins = allowed_origins(&[], &discovering(json!(["http", "ws"])));
        let reach = |u: &str| check_reach(u, &origins, Some(&devices));
        assert!(reach("http://192.168.1.225:1400/xml/device_description.xml").is_ok());
        assert!(reach("ws://192.168.1.225:1400/websocket/api?key=x").is_ok());
        assert!(reach("https://lrclib.net/api/get?x=1").is_ok(), "declared hosts still work");
        for refused in [
            "http://192.168.1.225:1443/api",            // not the declared port
            "http://192.168.1.225/xml",                 // port 80
            "https://192.168.1.225:1400/xml",           // TLS isn't a declared scheme
            "wss://192.168.1.225:1400/websocket/api",
            "http://192.168.1.226:1400/xml",            // not a device found
            "http://8.8.8.8:1400/xml",                  // announced, but public
            "http://user:pw@192.168.1.225:1400/xml",    // credentials in the URL
            "http://sonos-test.local:1400/xml",         // names aren't addresses DNS-SD resolved here
            "http://192.168.1.1:1400/admin",            // the router
        ] {
            assert!(reach(refused).is_err(), "{refused}");
        }
        // No connection, so no credential: nothing links a device URL to a saved secret.
        let url = Url::parse("http://192.168.1.225:1400/xml").unwrap();
        assert!(link_for(&[], &url, None).unwrap().is_none());
        // Images take turns across the devices a request may reach: never the public one.
        let bases: Vec<_> = (0..4).map(|turn| devices.base_at(turn).unwrap().host_str().unwrap().to_string()).collect();
        assert_eq!(bases.iter().filter(|h| *h == "192.168.1.225").count(), 2, "{bases:?}");
        assert_eq!(bases.iter().filter(|h| *h == "192.168.1.97").count(), 2, "{bases:?}");
        // A device that says goodbye is refused at once.
        browser.forget("RINCON_A@Office");
        assert!(reach("http://192.168.1.225:1400/xml").is_err());
        // Without ws declared, sockets to devices are refused.
        let fake = crate::bonjour::Browser::fake("_sonos._tcp", vec![speaker("RINCON_A@Office", "192.168.1.225", "Sonos_H1")]);
        let http_only = Devices::for_manifest(&discovering(json!(["http"]))).unwrap();
        assert!(Arc::ptr_eq(&http_only.browser, &fake));
        assert!(check_reach("ws://192.168.1.225:1400/websocket/api", &[], Some(&http_only)).is_err());
        assert!(check_reach("http://192.168.1.225:1400/x", &[], Some(&http_only)).is_ok());
        assert_eq!(http_only.base().unwrap().as_str(), "http://192.168.1.225:1400/");
        // A widget that doesn't discover reaches no device.
        assert!(check_reach("http://192.168.1.225:1400/x", &[], None).is_err());
    }

    /// The connector hears the device list, with each device's household and the declared
    /// port, and a request to an address that isn't a found device is refused.
    #[test]
    fn a_connector_hears_its_devices_and_cant_reach_past_them() {
        let _one = DEVICE_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        crate::bonjour::Browser::fake("_sonos._tcp", vec![speaker("RINCON_B@Kitchen", "192.168.1.97", "Sonos_H2")]);
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let source = r#"
            dashledge.onDevices(async list => {
                const d = list[0];
                let refused = '';
                try { await fetch('http://192.168.1.1:1400/admin'); } catch (e) { refused = String(e.message || e); }
                let port = '';
                try { await fetch(`http://${d.host}:22/`); } catch (e) { port = String(e.message || e); }
                dashledge.emit({count: list.length, name: d.name, host: d.host, port: d.port, household: d.household, same: dashledge.devices() === list, refused, wrongPort: port});
            });
        "#;
        let setup = ConnectorSetup { kind: "plugin.discover-test".into(), package: "plugin.discover-test".into(), source: source.into(),
            links: vec![], manifest: discovering(json!(["http", "ws"])), storage_file: None };
        run_connector(setup, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("count").is_some()), "{:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        stop.store(true, Ordering::SeqCst);
        assert_eq!(data["count"], 1);
        assert_eq!(data["name"], "Kitchen");
        assert_eq!(data["host"], "192.168.1.97");
        assert_eq!(data["port"], 1400, "the declared port, not the announced one");
        assert_eq!(data["household"], "Sonos_H2");
        assert_eq!(data["same"], true);
        assert!(data["refused"].as_str().unwrap().contains("isn’t a host this widget declared"), "{data}");
        assert!(data["wrongPort"].as_str().unwrap().contains("isn’t a host this widget declared"), "{data}");
    }

    fn start(source: &str, connection: Option<Url>, hosts: &[&str]) -> (Arc<Mutex<Output>>, Arc<AtomicBool>) {
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let setup = ConnectorSetup {
            kind: "plugin.test".into(), package: "plugin.test".into(), source: source.into(),
            links: connection.map(|u| link(u, None)).into_iter().collect(), manifest: manifest(hosts), storage_file: None,
        };
        run_connector(setup, output.clone(), stop.clone());
        (output, stop)
    }

    /// Starts a connector whose one connection is a mock LEAP bridge on `port`.
    fn start_leap(source: &str, port: u16, identity: &crate::leap::Identity) -> (Arc<Mutex<Output>>, Arc<AtomicBool>) {
        let account = Url::parse(&format!("leap://127.0.0.1:{port}")).unwrap();
        crate::leap::TEST_IDENTITIES.lock().unwrap().insert(format!("plugin.leap-test|{account}"), identity.clone());
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        let link = Link { target: Target { base: account.clone(), account }, name: "Bridge".into(), source_type: None, auth: Auth::LutronLeap };
        let setup = ConnectorSetup {
            kind: "plugin.leap-test".into(), package: "plugin.leap-test".into(), source: source.into(),
            links: vec![link], manifest: manifest(&[]), storage_file: None,
        };
        run_connector(setup, output.clone(), stop.clone());
        (output, stop)
    }

    #[test]
    fn a_connector_talks_leap_subscribes_and_keeps_one_session_per_connection() {
        use crate::leap::tests::{bridge, pki, reply};
        let pki = pki();
        let (port, push) = bridge(&pki, |r| match r["Header"]["Url"].as_str().unwrap() {
            "/server/1/status/ping" => vec![reply(&r, json!({"PingResponse": {"LEAPVersion": 1.115}}))],
            "/zone/status" => vec![reply(&r, json!({"ZoneStatuses": []}))],
            _ => vec![],
        });
        let source = r#"
            const bridge = dashledge.leap();
            let second = 'allowed';
            try { dashledge.leap(); } catch (e) { second = e.message; }
            bridge.onevent = message => dashledge.emit({...state, unsolicited: message.Header.Url});
            const state = {};
            (async () => {
              const ping = await bridge.request('ReadRequest', '/server/1/status/ping');
              state.version = ping.Body.PingResponse.LEAPVersion;
              state.tagHidden = ping.Header.ClientTag === undefined;
              let refused = 'sent';
              try { await bridge.request('Execute', '/pair'); } catch (e) { refused = e.message; }
              state.refused = refused;
              state.second = second;
              const first = await bridge.subscribe('/zone/status', message => {
                state.level = message.Body.ZoneStatus.Level;
                dashledge.emit(state);
              });
              state.subscribed = first.Header.StatusCode;
              state.tag = first.tag;
              dashledge.emit(state);
            })().catch(e => dashledge.emit({failed: e.message}));
        "#;
        let (output, stop) = start_leap(source, port, &pki.client);
        assert!(wait_for(&output, |o| o.data.get("subscribed").is_some() || o.data.get("failed").is_some()), "error: {:?} logs: {:?}", output.lock().unwrap().error, logs_for("plugin.leap-test"));
        let data = output.lock().unwrap().data.clone();
        assert_eq!(data["version"], json!(1.115), "{data}");
        assert_eq!(data["tagHidden"], json!(true));
        assert!(data["refused"].as_str().unwrap().starts_with("LEAP requests are"), "{data}");
        assert_eq!(data["second"], "A connector keeps one LEAP session per connection.");
        assert_eq!(data["subscribed"], "200 OK");
        let tag = data["tag"].as_str().unwrap().to_string();
        push.send(json!({"CommuniqueType": "ReadResponse", "Header": {"ClientTag": tag, "Url": "/zone/3/status"}, "Body": {"ZoneStatus": {"Level": 75}}}).to_string()).unwrap();
        assert!(wait_for(&output, |o| o.data["level"] == json!(75)), "subscription event: {}", output.lock().unwrap().data);
        push.send(json!({"CommuniqueType": "UpdateResponse", "Header": {"Url": "/system/away/1/status"}}).to_string()).unwrap();
        assert!(wait_for(&output, |o| o.data["unsolicited"] == json!("/system/away/1/status")));
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn leap_needs_a_lutron_leap_connection_and_a_close_before_open_wins() {
        let source = r#"
            let refused = 'opened';
            try { dashledge.leap(); } catch (e) { refused = e.message; }
            dashledge.emit({refused});
        "#;
        let (output, stop) = start(source, Some(Url::parse("http://127.0.0.1:9/").unwrap()), &[]);
        assert!(wait_for(&output, |o| o.data.get("refused").is_some()));
        assert_eq!(output.lock().unwrap().data["refused"], "dashledge.leap() needs a connection with lutron-leap auth.");
        stop.store(true, Ordering::SeqCst);

        use crate::leap::tests::{bridge, pki, reply};
        let pki = pki();
        let (port, _) = bridge(&pki, |r| vec![reply(&r, json!({}))]);
        let source = r#"
            const bridge = dashledge.leap();
            let opened = false;
            bridge.onopen = () => { opened = true; };
            bridge.close();
            bridge.request('ReadRequest', '/server/1/status/ping').then(() => 'answered', e => e.message).then(result => {
              setTimeout(() => dashledge.emit({state: bridge.state, opened, result, again: (() => { try { dashledge.leap(); return 'reopened'; } catch (e) { return e.message; } })()}), 400);
            });
        "#;
        let (output, stop) = start_leap(source, port, &pki.client);
        assert!(wait_for(&output, |o| o.data.get("state").is_some()), "error: {:?} logs: {:?}", output.lock().unwrap().error, logs_for("plugin.leap-test"));
        let data = output.lock().unwrap().data.clone();
        assert_eq!(data, json!({"state": "closed", "opened": false, "result": "The session closed.", "again": "reopened"}), "logs: {:?}", logs_for("plugin.leap-test"));
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_connector_fetches_its_connection_keeps_state_and_emits_to_the_view() {
        let (address, server) = serve_once("{\"temperature\": 21.5}");
        let source = r#"
            let readings = [];
            async function poll() {
              const response = await fetch(dashledge.connection.address + 'sensor');
              const body = await response.json();
              readings.push(body.temperature);
              let denied = 'allowed';
              try { await fetch('https://evil.example.com/'); } catch (e) { denied = String(e.message); }
              setTimeout(() => dashledge.emit({readings, denied, globals: [typeof require, typeof process, typeof XMLHttpRequest]}), 10);
            }
            poll();
        "#;
        let (output, stop) = start(source, Some(Url::parse(&format!("{address}/")).unwrap()), &[]);
        assert!(wait_for(&output, |o| o.data.get("readings").is_some()), "error: {:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        assert_eq!(data["readings"], json!([21.5]));
        assert!(data["denied"].as_str().unwrap().contains("isn’t a host this widget declared"));
        assert_eq!(data["globals"], json!(["undefined", "undefined", "undefined"]));
        let request = server.join().unwrap();
        assert!(request.starts_with("GET /sensor "));
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn a_connection_keeps_the_typed_account_and_refuses_a_secret_in_its_address() {
        // The vault keeps the typed address. How `address: path` joins beneath a prefix is
        // `connections::tests::test_and_collectors_resolve_the_same_base`.
        let target = Target::new("plugin.unlisted", "https://proxy.local/omlx").unwrap();
        assert_eq!(target.account.as_str(), "https://proxy.local/omlx");
        assert_eq!(target.base.as_str(), "https://proxy.local/omlx", "no manifest, no address mode");
        assert!(Target::new("plugin.unlisted", "https://proxy.local/?token=x").is_err());
    }

    #[test]
    fn a_connector_sees_the_resolved_base_and_requests_go_beneath_it() {
        let (address, server) = serve_once("{\"ok\": true}");
        let source = r#"
            fetch(dashledge.connection.address + 'status').then(r => r.json())
              .then(body => dashledge.emit({address: dashledge.connection.address, type: dashledge.connection.type, ok: body.ok}));
        "#;
        let base = Url::parse(&format!("{address}/api/")).unwrap();
        let account = Url::parse(&format!("{address}/api")).unwrap();
        let output = Arc::new(Mutex::new(Output::default()));
        let stop = Arc::new(AtomicBool::new(false));
        run_connector(ConnectorSetup {
            kind: "plugin.test".into(), package: "plugin.test".into(), source: source.into(),
            links: vec![Link { target: Target { base: base.clone(), account }, name: "Test".into(), source_type: Some("sab".into()), auth: Auth::None }],
            manifest: manifest(&[]), storage_file: None,
        }, output.clone(), stop.clone());
        assert!(wait_for(&output, |o| o.data.get("ok").is_some()), "error: {:?}", output.lock().unwrap().error);
        assert_eq!(output.lock().unwrap().data["address"], base.as_str());
        assert_eq!(output.lock().unwrap().data["type"], "sab", "the connector sees its connection's type");
        assert!(server.join().unwrap().starts_with("GET /api/status "));
        stop.store(true, Ordering::SeqCst);
    }

    /// Answer one request with raw bytes; returns the request's bytes.
    fn serve_bytes(content_type: &'static str, body: Vec<u8>) -> (String, std::thread::JoinHandle<Vec<u8>>) {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream.set_read_timeout(Some(Duration::from_millis(300))).unwrap();
            let mut request = Vec::new();
            let mut chunk = [0u8; 4096];
            while let Ok(n) = stream.read(&mut chunk) {
                if n == 0 { break; }
                request.extend_from_slice(&chunk[..n]);
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len()).unwrap();
            stream.write_all(&body).unwrap();
            request
        });
        (address, handle)
    }

    #[test]
    fn binary_bodies_reach_a_connector_intact_and_text_decodes_as_utf8() {
        // A PNG signature plus bytes that aren't valid UTF-8.
        let image = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0xff, 0x00, 0xfe, 0x80];
        let (address, server) = serve_bytes("image/png", image.clone());
        let source = r#"
            fetch(dashledge.connection.address + 'poster.png').then(r => r.arrayBuffer())
              .then(buffer => dashledge.emit({bytes: Array.from(new Uint8Array(buffer))}))
              .catch(e => dashledge.emit({failed: String(e)}));
        "#;
        let (output, stop) = start(source, Some(Url::parse(&format!("{address}/")).unwrap()), &[]);
        assert!(wait_for(&output, |o| o.data.get("bytes").is_some() || o.data.get("failed").is_some()), "{:?}", output.lock().unwrap().error);
        assert_eq!(output.lock().unwrap().data["bytes"], json!(image));
        server.join().unwrap();
        stop.store(true, Ordering::SeqCst);

        let text = "héllo ✓ 😀";
        let (address, server) = serve_bytes("text/plain; charset=utf-8", text.as_bytes().to_vec());
        let source = r#"
            fetch(dashledge.connection.address + 'note', {method: 'POST', body: new Uint8Array([0, 255, 1, 128])}).then(async r => {
              const bytes = new Uint8Array(await r.arrayBuffer());
              dashledge.emit({text: await r.text(), length: bytes.length});
            }).catch(e => dashledge.emit({failed: String(e)}));
        "#;
        let (output, stop) = start(source, Some(Url::parse(&format!("{address}/")).unwrap()), &[]);
        assert!(wait_for(&output, |o| o.data.get("text").is_some() || o.data.get("failed").is_some()), "{:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        assert_eq!(data["text"], text, "{data}");
        assert_eq!(data["length"], text.len());
        let request = server.join().unwrap();
        assert!(request.ends_with(&[0, 255, 1, 128]), "the binary request body arrives as sent");
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn the_example_connector_runs_and_reports_a_refused_host_to_its_view() {
        // Without its declared host the example can't reach Open-Meteo; it must say so.
        let (output, stop) = start(include_str!("../../widgets/example/connector.js"), None, &[]);
        assert!(wait_for(&output, |o| o.data.get("status").is_some() || o.error.is_some()), "{:?}", output.lock().unwrap().error);
        let data = output.lock().unwrap().data.clone();
        assert_eq!(data["status"], "error");
        assert!(data["error"].as_str().unwrap().contains("isn’t a host this widget declared"));
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn the_watchdog_stops_a_runaway_connector_and_reports_it() {
        let (output, stop) = start("while (true) {}", None, &[]);
        assert!(wait_for(&output, |o| o.error.is_some()));
        assert!(output.lock().unwrap().error.as_deref().unwrap().contains("more than 2 seconds"));
        stop.store(true, Ordering::SeqCst);
    }

    #[test]
    fn stopping_a_busy_connector_ends_it_without_an_error() {
        let (output, stop) = start("for (;;) {}", None, &[]);
        std::thread::sleep(Duration::from_millis(100));
        stop.store(true, Ordering::SeqCst);
        // Past the 2-second watchdog: the stop ended the script first, and quietly.
        std::thread::sleep(Duration::from_millis(2300));
        assert_eq!(output.lock().unwrap().error, None);
    }

    #[test]
    fn names_sort_as_safaris_engine_sorted_them() {
        use crate::connector_engine::{Engine, LIMITS};
        let engine = Engine::new(Box::new(|_, _| Some(r#"{"ok":null}"#.into())), LIMITS, Arc::new(AtomicBool::new(false))).unwrap();
        engine.eval(PRELUDE, "dashledge://prelude").unwrap();
        // JavaScriptCore's order for the same list.
        engine.eval(r#"
            const got = ['banana','Apple','apple','Éclair','eclair','Zed','zebra','10','9'].sort((a, b) => a.localeCompare(b)).join();
            if (got !== '10,9,apple,Apple,banana,eclair,Éclair,zebra,Zed') throw new Error(got);
            if ('a'.localeCompare('a') !== 0 || 'b'.localeCompare('a') !== 1) throw new Error('compare');
        "#, "check.js").unwrap();
    }

    /// Loads every `*/connector.js` under `DASHLEDGE_CONNECTORS` (such as a checkout of
    /// dashledge-official-plugins/plugins) in the connector engine with the real prelude,
    /// fires its timers and fails its requests, and reports any connector that throws.
    /// `DASHLEDGE_CONNECTORS=… cargo test --lib every_connector_loads -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn every_connector_loads_and_survives_offline_servers() {
        use crate::connector_engine::{Engine, Host, LIMITS};
        use std::{cell::RefCell, rc::Rc};
        let root = std::env::var("DASHLEDGE_CONNECTORS").expect("Set DASHLEDGE_CONNECTORS to a folder of plugins.");
        let mut failures = Vec::new();
        let mut dirs: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.path()).filter(|p| p.join("connector.js").exists()).collect();
        dirs.sort();
        assert!(!dirs.is_empty(), "no connectors under {root}");
        for dir in dirs {
            let name = dir.file_name().unwrap().to_string_lossy().into_owned();
            let source = std::fs::read_to_string(dir.join("connector.js")).unwrap();
            let timers = Rc::new(RefCell::new(Vec::<i64>::new()));
            let fetches = Rc::new(RefCell::new(Vec::<i64>::new()));
            let errors = Rc::new(RefCell::new(Vec::<String>::new()));
            let (t, f, e) = (timers.clone(), fetches.clone(), errors.clone());
            let host: Host = Box::new(move |op, json| {
                let args: Value = serde_json::from_str(json).unwrap_or(Value::Null);
                match op {
                    "timer" => t.borrow_mut().push(args["id"].as_i64().unwrap_or(0)),
                    "fetch" => f.borrow_mut().push(args["id"].as_i64().unwrap_or(0)),
                    "log" if args["level"] == "error" => e.borrow_mut().push(args["message"].as_str().unwrap_or("").to_string()),
                    _ => {}
                }
                Some(json!({"ok": Value::Null}).to_string())
            });
            let engine = Engine::new(host, LIMITS, Arc::new(AtomicBool::new(false))).unwrap();
            let connection = json!({"name": "Test", "address": "http://192.0.2.1:8080/", "kind": "plugin.test", "type": null, "account": "test"});
            let mut run = engine.eval(PRELUDE, "dashledge://prelude")
                .and_then(|_| engine.eval(&format!("__dashledge_start({})", json!({"connections": [connection]})), "dashledge://start"))
                .and_then(|_| engine.eval(&source, &format!("package://{name}/connector.js")));
            // Two rounds: fire every timer, fail every request.
            for _ in 0..2 {
                let fired = std::mem::take(&mut *timers.borrow_mut());
                for id in fired {
                    run = run.and_then(|_| engine.dispatch(&json!({"type": "timer", "id": id}).to_string()));
                }
                let sent = std::mem::take(&mut *fetches.borrow_mut());
                for id in sent {
                    run = run.and_then(|_| engine.dispatch(&json!({"type": "fetch", "id": id, "error": "Couldn’t reach the server."}).to_string()));
                }
            }
            let memory = engine.memory_used() / 1024;
            match run {
                Ok(()) => println!("ok    {name:<20} {memory:>6} KiB  {} error logs", errors.borrow().len()),
                Err(error) => {
                    println!("FAIL  {name:<20} {error}");
                    failures.push(name);
                }
            }
        }
        assert!(failures.is_empty(), "connectors that threw: {failures:?}");
    }

    #[test]
    fn connector_logs_are_kept_per_package_and_capped() {
        for n in 0..60 {
            log_line("plugin.log-a", "log", &format!("line {n}"));
        }
        log_line("plugin.log-b", "error", "b only");
        let a = logs_for("plugin.log-a");
        assert_eq!(a.len(), 50);
        assert_eq!(a.first().unwrap().text, "line 10");
        assert!(a.iter().all(|line| line.text != "b only"));
        assert_eq!(logs_for("plugin.log-b"), vec![LogLine { at: logs_for("plugin.log-b")[0].at, level: "error", text: "b only".into() }]);
        assert!(logs_for("plugin.log-none").is_empty());
        log_line("plugin.log-a", "log", &"x".repeat(900));
        assert_eq!(logs_for("plugin.log-a").last().unwrap().text.len(), 500);
    }
}
