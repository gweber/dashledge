//! `dashledge.musicService` for connectors: read-only calls to the music services a
//! package's `musicServices` declare, over Sonos's music-service protocol (SMAPI).
//!
//! The user signs in once per service and household. Dashledge keeps the sign-in (the
//! service's token and key, and the device and household it was made for) in the vault,
//! under the package, and never hands it to the connector:
//! - Rust builds the whole SOAP envelope, credentials header included, from a method on
//!   `METHODS` and its typed arguments. The connector sends no XML.
//! - Requests go only to the manifest's https endpoint, with TLS checked, no redirects, a
//!   timeout and a reply cap.
//! - Every reply is masked for the token and key before the connector sees it, and a fault
//!   reaches it only as fixed text.
//! - A service that asks for a new token gets it here, and the call is sent once more.
//!
//! Limits per connector: `IN_FLIGHT` calls at once, `QUEUED` more waiting, then a busy
//! error. Stopping the connector aborts what is pending.

use crate::package_connector::Masker;
use crate::package_manifest::{Manifest, MusicService, Permission};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as Json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::LazyLock;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const IN_FLIGHT: usize = 2;
pub const QUEUED: usize = 16;
const TIMEOUT: Duration = Duration::from_secs(15);
/// The largest reply a connector is handed.
pub const REPLY_MAX: usize = 2 * 1024 * 1024;
const NS: &str = "http://www.sonos.com/Services/1.1";

/// The calls a connector may make, each with its arguments in the order SMAPI's schema
/// lists them. Only reads: nothing that rates, adds to or deletes from the user's library,
/// and not `getMediaURI`, whose stream URLs can carry the service's own credential.
const METHODS: &[(&str, &[Arg])] = &[
    ("getMetadata", &[Arg::Text("id"), Arg::Number("index"), Arg::Number("count"), Arg::Flag("recursive")]),
    ("search", &[Arg::Text("id"), Arg::Text("term"), Arg::Number("index"), Arg::Number("count")]),
    ("getMediaMetadata", &[Arg::Text("id")]),
    ("getExtendedMetadata", &[Arg::Text("id")]),
    ("getLastUpdate", &[]),
];
#[derive(Clone, Copy)]
enum Arg {
    Text(&'static str),
    Number(&'static str),
    Flag(&'static str),
}

/// A service sign-in, as the vault keeps it.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SignIn {
    pub token: String,
    pub key: String,
    /// The speaker serial and household the sign-in was made for; every request names them.
    pub device_id: String,
    pub household: String,
}

type Loader = fn(&str, u32, &str) -> Result<Option<SignIn>, String>;
type Saver = fn(&str, u32, &str, &SignIn) -> Result<(), String>;

#[cfg(test)]
pub static TEST_VAULT: Mutex<Option<(Loader, Saver)>> = Mutex::new(None);
/// Tests that set the hooks above run one at a time, here and in `package_connector`.
#[cfg(test)]
pub static TEST_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Replies for tests, by method: (HTTP status, body).
#[cfg(test)]
pub static TEST_POST: Mutex<Option<fn(&str, &str) -> (u16, String)>> = Mutex::new(None);

fn vault() -> (Loader, Saver) {
    #[cfg(test)]
    if let Some(hooks) = *TEST_VAULT.lock().unwrap() {
        return hooks;
    }
    (crate::vault::music_get, crate::vault::music_set)
}

/// One connector's music-service state.
pub struct State {
    /// The manifest's `musicServices`; empty without the `music.services` permission.
    services: Vec<MusicService>,
    gate: Arc<tokio::sync::Semaphore>,
    pending: AtomicUsize,
    tasks: Mutex<Vec<tauri::async_runtime::JoinHandle<()>>>,
}

impl State {
    pub fn new(manifest: &Manifest) -> State {
        let services = if manifest.permissions.contains(&Permission::MusicServices) { manifest.music_services.clone() } else { Vec::new() };
        State { services, gate: Arc::new(tokio::sync::Semaphore::new(IN_FLIGHT)), pending: AtomicUsize::new(0), tasks: Mutex::new(Vec::new()) }
    }

    /// Aborts every pending call, as when the connector stops.
    pub fn stop(&self) {
        for task in self.tasks.lock().unwrap().drain(..) {
            task.abort();
        }
    }
}

pub(crate) fn xml_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            // Control characters other than tab and newlines aren't allowed in XML.
            c if c.is_control() && !matches!(c, '\t' | '\n' | '\r') => {}
            c => out.push(c),
        }
    }
    out
}

/// A household ID as Sonos writes them (`Sonos_…`): letters, digits, `_`, `.` and `-`.
pub fn household_ok(household: &str) -> bool {
    (1..=80).contains(&household.len()) && household.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
}

/// The method and its arguments as the body's XML, checked against `METHODS`.
fn body(method: &str, args: &Json) -> Result<String, String> {
    let (name, params) = METHODS.iter().find(|(m, _)| *m == method).ok_or_else(|| {
        format!("“{}” isn’t a call Campo-Deck sends: only {}.", method.chars().take(40).collect::<String>(), METHODS.iter().map(|(m, _)| *m).collect::<Vec<_>>().join(", "))
    })?;
    let given = args.as_object().cloned().unwrap_or_default();
    if let Some(extra) = given.keys().find(|k| !params.iter().any(|p| matches!(p, Arg::Text(n) | Arg::Number(n) | Arg::Flag(n) if n == k))) {
        return Err(format!("{name} takes no “{}”.", extra.chars().take(40).collect::<String>()));
    }
    let mut xml = String::new();
    for param in *params {
        let (field, value) = match param {
            Arg::Text(n) => (n, given.get(*n).map(|v| {
                let text = v.as_str().ok_or(format!("{n} is text."))?;
                if text.chars().count() > 512 { return Err(format!("{n} is at most 512 characters.")); }
                Ok(xml_text(text))
            }).transpose()?),
            Arg::Number(n) => (n, given.get(*n).map(|v| {
                let number = v.as_u64().filter(|x| *x <= 100_000).ok_or(format!("{n} is a whole number up to 100000."))?;
                Ok::<_, String>(if *n == "count" { number.clamp(1, 100) } else { number }.to_string())
            }).transpose()?),
            Arg::Flag(n) => (n, given.get(*n).map(|v| v.as_bool().map(|b| b.to_string()).ok_or(format!("{n} is true or false."))).transpose()?),
        };
        if let Some(value) = value {
            xml.push_str(&format!("<{field}>{value}</{field}>"));
        }
    }
    Ok(format!("<{name} xmlns=\"{NS}\">{xml}</{name}>"))
}

fn envelope(sign_in: &SignIn, body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Header>\
<credentials xmlns=\"{NS}\"><deviceId>{}</deviceId><deviceProvider>Sonos</deviceProvider><loginToken><token>{}</token><key>{}</key><householdId>{}</householdId></loginToken></credentials>\
</s:Header><s:Body>{body}</s:Body></s:Envelope>",
        xml_text(&sign_in.device_id), xml_text(&sign_in.token), xml_text(&sign_in.key), xml_text(&sign_in.household))
}

/// The text of the first element named `name`, with any namespace prefix, up to its
/// closing tag.
pub(crate) fn element<'a>(xml: &'a str, name: &str) -> Option<&'a str> {
    let mut at = 0;
    while let Some(i) = xml[at..].find('<') {
        let start = at + i + 1;
        let end = start + xml[start..].find('>')?;
        let tag = &xml[start..end];
        at = end;
        if tag.starts_with(['/', '?', '!']) || tag.ends_with('/') {
            continue;
        }
        let qname = tag.split_whitespace().next().unwrap_or("");
        if qname.rsplit(':').next() != Some(name) {
            continue;
        }
        let stop = end + 1 + xml[end + 1..].find(&format!("</{qname}>"))?;
        return Some(&xml[end + 1..stop]);
    }
    None
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Ok(String),
    /// The service sent a new token and key with its refusal.
    Refreshed { token: String, key: String },
    /// The token ran out; `refreshAuthToken` gets a new one.
    Expired,
    SignInAgain,
    Refused,
    NoAnswer,
}

/// What a reply means. Faults are classified by their code; their text isn't passed on.
fn outcome(status: u16, body: &str) -> Outcome {
    let fault = element(body, "Fault");
    let Some(fault) = fault else {
        return if (200..300).contains(&status) { Outcome::Ok(body.to_string()) } else { Outcome::NoAnswer };
    };
    let code = element(fault, "faultcode").or_else(|| element(fault, "Value")).unwrap_or("");
    let text = element(fault, "faultstring").or_else(|| element(fault, "Text")).unwrap_or("");
    let said = format!("{code} {text}");
    if said.contains("TokenRefreshRequired") {
        if let Some(result) = element(fault, "refreshAuthTokenResult") {
            let token = element(result, "authToken").map(unescape).unwrap_or_default();
            let key = element(result, "privateKey").map(unescape).unwrap_or_default();
            if !token.is_empty() {
                return Outcome::Refreshed { token, key };
            }
        }
        return Outcome::Expired;
    }
    if said.contains("AuthTokenExpired") {
        return Outcome::Expired;
    }
    if ["LoginUnauthorized", "LoginInvalid", "LoginUnsupported", "NOT_LINKED", "SessionIdInvalid"].iter().any(|c| said.contains(c)) {
        return Outcome::SignInAgain;
    }
    Outcome::Refused
}

async fn post(service: &MusicService, method: &str, envelope: String) -> Result<(u16, Vec<u8>), String> {
    #[cfg(test)]
    if let Some(reply) = *TEST_POST.lock().unwrap() {
        let (status, body) = reply(method, &envelope);
        return Ok((status, body.into_bytes()));
    }
    let url = dashledge_package_core::manifest::music_endpoint(&service.endpoint)?;
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .https_only(true)
        .timeout(TIMEOUT)
        .user_agent(concat!("Dashledge/", env!("CARGO_PKG_VERSION")))
        .build()
        .map_err(|_| format!("{} didn’t answer.", service.name))?;
    let mut response = client.post(url)
        .header("Content-Type", "text/xml; charset=\"utf-8\"")
        .header("SOAPACTION", format!("\"{NS}#{method}\""))
        .body(envelope)
        .send().await
        .map_err(|_| format!("{} didn’t answer.", service.name))?;
    let status = response.status().as_u16();
    let mut body = Vec::new();
    while let Some(piece) = response.chunk().await.map_err(|_| format!("{} didn’t answer.", service.name))? {
        if body.len() + piece.len() > REPLY_MAX {
            return Err(format!("{}’s reply is larger than {} MiB.", service.name, REPLY_MAX / 1024 / 1024));
        }
        body.extend_from_slice(&piece);
    }
    Ok((status, body))
}

/// A reply's text with the sign-in's token and key masked out.
fn masked(sign_in: &SignIn, body: &[u8]) -> String {
    let mut masker = Masker::new([sign_in.token.as_str(), sign_in.key.as_str()].into_iter());
    let mut out = masker.push(body);
    out.extend(masker.finish());
    String::from_utf8_lossy(&out).into_owned()
}

/// One call, with one retry after the service hands out a new token.
async fn call(kind: &str, service: &MusicService, household: &str, method: &str, body: &str) -> Result<String, String> {
    let (load, save) = vault();
    let name = &service.name;
    let mut sign_in = load(kind, service.id, household)?.ok_or_else(|| format!("Sign in to {name} first."))?;
    for attempt in 0..2 {
        let (status, reply) = post(service, method, envelope(&sign_in, body)).await?;
        let text = String::from_utf8_lossy(&reply).into_owned();
        let fresh = match outcome(status, &text) {
            Outcome::Ok(_) => return Ok(masked(&sign_in, &reply)),
            Outcome::Refreshed { token, key } => Some((token, key)),
            Outcome::Expired if attempt == 0 => {
                let (status, reply) = post(service, "refreshAuthToken", envelope(&sign_in, &format!("<refreshAuthToken xmlns=\"{NS}\"/>"))).await?;
                let text = String::from_utf8_lossy(&reply).into_owned();
                match (status, element(&text, "refreshAuthTokenResult")) {
                    (200..=299, Some(result)) => {
                        let token = element(result, "authToken").map(unescape).unwrap_or_default();
                        let key = element(result, "privateKey").map(unescape).unwrap_or_default();
                        (!token.is_empty()).then_some((token, key))
                    }
                    _ => None,
                }
            }
            Outcome::Expired | Outcome::SignInAgain => return Err(format!("Sign in to {name} again.")),
            Outcome::Refused => return Err(format!("{name} refused that request.")),
            Outcome::NoAnswer => return Err(format!("{name} didn’t answer.")),
        };
        let Some((token, key)) = fresh.filter(|_| attempt == 0) else { return Err(format!("Sign in to {name} again.")) };
        sign_in = SignIn { token, key: if key.is_empty() { sign_in.key.clone() } else { key }, ..sign_in };
        save(kind, service.id, household, &sign_in)?;
    }
    Err(format!("Sign in to {name} again."))
}

/// Checks a connector's call and starts it; `done` gets `{xml}` or fixed text.
pub fn start(kind: &str, state: &Arc<State>, args: &Json, done: impl FnOnce(Result<Json, String>) + Send + 'static) -> Result<(), String> {
    if state.services.is_empty() {
        return Err("This widget doesn’t declare the music.services permission.".into());
    }
    let id = args["service"].as_u64().ok_or("Name the music service by its id.")?;
    let service = state.services.iter().find(|s| u64::from(s.id) == id).cloned().ok_or_else(|| format!("Music service {id} isn’t one this widget declares."))?;
    let household = args["household"].as_str().filter(|h| household_ok(h)).ok_or("Name the household the sign-in is for.")?.to_string();
    let method = args["method"].as_str().unwrap_or("").to_string();
    let body = body(&method, &args["args"])?;
    if state.pending.fetch_add(1, Ordering::SeqCst) >= IN_FLIGHT + QUEUED {
        state.pending.fetch_sub(1, Ordering::SeqCst);
        return Err(format!("{} is busy: this widget already has {} calls waiting.", service.name, IN_FLIGHT + QUEUED));
    }
    let (kind, task_state) = (kind.to_string(), state.clone());
    let task = tauri::async_runtime::spawn(async move {
        let result = async {
            let _permit = task_state.gate.clone().acquire_owned().await.map_err(|_| "Music services stopped.".to_string())?;
            call(&kind, &service, &household, &method, &body).await.map(|xml| json!({"xml": xml}))
        }
        .await;
        task_state.pending.fetch_sub(1, Ordering::SeqCst);
        done(result);
    });
    let mut tasks = state.tasks.lock().unwrap();
    tasks.retain(|t| !t.inner().is_finished());
    tasks.push(task);
    Ok(())
}

// ------------------------------------------------------------------- sign-in ----

/// How long a sign-in waits for the user to finish on the service's page.
const LINK_WAIT: Duration = Duration::from_secs(300);
const LINK_POLL: Duration = Duration::from_secs(5);

/// Sign-ins in progress, by package, service and household; a new one ends the old.
static LINKING: LazyLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// A speaker's serial as the view passes it, such as `00-00-5E-00-53-00:1`.
pub fn device_ok(device: &str) -> bool {
    (1..=64).contains(&device.len()) && device.bytes().all(|b| b.is_ascii_alphanumeric() || b"-:_.".contains(&b))
}

/// The header for calls made before there's a sign-in: the device alone.
fn anonymous(device: &str, body: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"utf-8\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\"><s:Header>\
<credentials xmlns=\"{NS}\"><deviceId>{}</deviceId><deviceProvider>Sonos</deviceProvider></credentials></s:Header><s:Body>{body}</s:Body></s:Envelope>", xml_text(device))
}

/// The page the service sends the user to, if it's https on the endpoint's own domain (the
/// last two labels of its host, as `ws.sonos.com` and `sonos.com` share `sonos.com`).
fn sign_in_page(service: &MusicService, page: &str) -> Option<String> {
    let endpoint = dashledge_package_core::manifest::music_endpoint(&service.endpoint).ok()?;
    let url = reqwest::Url::parse(page).ok()?;
    let domain = |host: &str| host.rsplit('.').take(2).collect::<Vec<_>>().join(".");
    let host = url.domain()?.to_ascii_lowercase();
    (url.scheme() == "https" && url.username().is_empty() && url.password().is_none() && url.port().is_none()
        && domain(&host) == domain(endpoint.host_str()?) && page.len() <= 2048).then(|| url.to_string())
}

#[derive(Debug, PartialEq)]
struct LinkCode {
    page: String,
    code: String,
    device: String,
}

/// The link code from `getAppLink` or `getDeviceLinkCode`.
fn link_code(service: &MusicService, reply: &str) -> Result<LinkCode, String> {
    let name = &service.name;
    let link = element(reply, "deviceLink").unwrap_or(reply);
    let (page, code) = (element(link, "regUrl").map(unescape), element(link, "linkCode").map(unescape));
    let (Some(page), Some(code)) = (page, code) else {
        return Err(format!("{name} signs in only from the Sonos app."));
    };
    if element(link, "showLinkCode") == Some("true") {
        return Err(format!("{name} asks for a code to type in, which Campo-Deck can’t show yet. Sign in from the Sonos app."));
    }
    let page = sign_in_page(service, &page).ok_or_else(|| format!("{name} sent a sign-in page Campo-Deck won’t open."))?;
    Ok(LinkCode { page, code, device: element(link, "linkDeviceId").map(unescape).unwrap_or_default() })
}

/// What a poll of `getDeviceAuthToken` says: a sign-in, wait, or give up.
fn link_poll(reply_status: u16, reply: &str) -> Result<Option<(String, String)>, ()> {
    if let Some(result) = element(reply, "getDeviceAuthTokenResult") {
        let token = element(result, "authToken").map(unescape).unwrap_or_default();
        let key = element(result, "privateKey").map(unescape).unwrap_or_default();
        return if token.is_empty() { Err(()) } else { Ok(Some((token, key))) };
    }
    match element(reply, "Fault") {
        Some(fault) if fault.contains("NOT_LINKED_RETRY") => Ok(None),
        _ if !(200..300).contains(&reply_status) => Err(()),
        _ => Err(()),
    }
}

/// Signs the user in to a music service for a household: opens the service's page in the
/// browser and waits, at most `LINK_WAIT`, for the sign-in to finish there. The bridge lets
/// a view start it only on screen and after a tap, as it does a link.
#[tauri::command]
pub async fn package_music_link(id: String, viewer: String, service: u32, household: String, device: String) -> Result<bool, String> {
    let (kind, _) = crate::package_connector::feed_connection(&id, &viewer, None)?;
    let manifest = crate::package_connector::installed_manifest(&kind)?;
    let state = State::new(&manifest);
    let service = state.services.iter().find(|s| s.id == service).cloned().ok_or("This widget doesn’t declare that music service.")?;
    if !household_ok(&household) || !device_ok(&device) {
        return Err("Name the household and speaker the sign-in is for.".into());
    }
    let name = service.name.clone();
    let ask = match service.link {
        crate::package_manifest::MusicLink::AppLink => ("getAppLink", format!("<getAppLink xmlns=\"{NS}\"><householdId>{}</householdId><hardware>Dashledge</hardware><osVersion>macOS</osVersion><sonosAppName>Dashledge</sonosAppName><callbackPath></callbackPath></getAppLink>", xml_text(&household))),
        crate::package_manifest::MusicLink::DeviceLink => ("getDeviceLinkCode", format!("<getDeviceLinkCode xmlns=\"{NS}\"><householdId>{}</householdId></getDeviceLinkCode>", xml_text(&household))),
    };
    let (_, reply) = post(&service, ask.0, anonymous(&device, &ask.1)).await?;
    let link = link_code(&service, &String::from_utf8_lossy(&reply))?;
    let flow = format!("{kind}|{}|{household}", service.id);
    let cancel = Arc::new(AtomicBool::new(false));
    if let Some(old) = LINKING.lock().unwrap().insert(flow.clone(), cancel.clone()) {
        old.store(true, Ordering::SeqCst);
    }
    open_page(&link.page)?;
    let poll = format!("<getDeviceAuthToken xmlns=\"{NS}\"><householdId>{}</householdId><linkCode>{}</linkCode><linkDeviceId>{}</linkDeviceId></getDeviceAuthToken>",
        xml_text(&household), xml_text(&link.code), xml_text(&link.device));
    let started = std::time::Instant::now();
    let result = loop {
        tokio::time::sleep(link_pause()).await;
        // Ended by a newer sign-in, by the widget closing, or by the wait running out.
        if cancel.load(Ordering::SeqCst) || crate::package_connector::feed_connection(&id, &viewer, None).is_err() {
            break Err(format!("The {name} sign-in stopped."));
        }
        if started.elapsed() > LINK_WAIT {
            break Err(format!("The {name} sign-in timed out. Try again."));
        }
        let Ok((status, reply)) = post(&service, "getDeviceAuthToken", anonymous(&device, &poll)).await else { continue };
        match link_poll(status, &String::from_utf8_lossy(&reply)) {
            Ok(None) => continue,
            Ok(Some((token, key))) => {
                let sign_in = SignIn { token, key, device_id: device.clone(), household: household.clone() };
                break vault().1(&kind, service.id, &household, &sign_in).map(|_| true);
            }
            Err(()) => break Err(format!("{name} didn’t finish the sign-in. Try again.")),
        }
    };
    let mut linking = LINKING.lock().unwrap();
    if linking.get(&flow).is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
        linking.remove(&flow);
    }
    result
}

fn link_pause() -> Duration {
    #[cfg(test)]
    return Duration::from_millis(5);
    #[allow(unreachable_code)]
    LINK_POLL
}

#[cfg(test)]
pub static TEST_OPENED: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn open_page(page: &str) -> Result<(), String> {
    #[cfg(test)]
    {
        TEST_OPENED.lock().unwrap().push(page.to_string());
        return Ok(());
    }
    #[allow(unreachable_code)]
    crate::open_link::open(page)
}

/// Whether the user is signed in to a music service for a household.
#[tauri::command]
pub fn package_music_linked(id: String, viewer: String, service: u32, household: String) -> Result<bool, String> {
    let (kind, _) = crate::package_connector::feed_connection(&id, &viewer, None)?;
    if !household_ok(&household) {
        return Ok(false);
    }
    Ok(vault().0(&kind, service, &household)?.is_some())
}

// --------------------------------------------------------------- Settings ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Listed {
    pub service: u32,
    pub household: String,
}

/// A package's music-service sign-ins, for Settings → Connections. Settings only.
#[tauri::command]
pub fn music_sign_ins(window: tauri::WebviewWindow, kind: String) -> Result<Vec<Listed>, String> {
    crate::package_store::settings_only(&window)?;
    Ok(crate::vault::music_list(&kind)?.into_iter().map(|(service, household)| Listed { service, household }).collect())
}

/// Forget one sign-in, from Settings → Connections.
#[tauri::command]
pub fn music_sign_out(window: tauri::WebviewWindow, kind: String, service: u32, household: String) -> Result<(), String> {
    crate::package_store::settings_only(&window)?;
    crate::vault::music_put(&kind, service, &household, None)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::HashMap;

    static SAVED: Mutex<Option<HashMap<String, SignIn>>> = Mutex::new(None);

    fn spotify() -> MusicService {
        serde_json::from_value(json!({"id": 12, "name": "Spotify", "endpoint": "https://spotify-v5.ws.sonos.com/smapi", "link": "appLink"})).unwrap()
    }
    fn sign_in() -> SignIn {
        SignIn { token: "tok-SECRET-0001".into(), key: "key-SECRET-0002".into(), device_id: "00-00-5E-00-53-00:1".into(), household: "Sonos_TEST.H".into() }
    }
    pub(crate) fn load(kind: &str, id: u32, household: &str) -> Result<Option<SignIn>, String> {
        Ok(SAVED.lock().unwrap().get_or_insert_with(HashMap::new).get(&format!("{kind}|{id}|{household}")).cloned())
    }
    pub(crate) fn save(kind: &str, id: u32, household: &str, s: &SignIn) -> Result<(), String> {
        SAVED.lock().unwrap().get_or_insert_with(HashMap::new).insert(format!("{kind}|{id}|{household}"), s.clone());
        Ok(())
    }
    pub(crate) fn signed_in() {
        *SAVED.lock().unwrap() = Some(HashMap::new());
        save("plugin.sonos", 12, "Sonos_TEST.H", &sign_in()).unwrap();
        *TEST_VAULT.lock().unwrap() = Some((load, save));
    }

    #[test]
    fn only_read_calls_with_their_own_arguments_are_built() {
        let b = body("search", &json!({"id": "tracks", "term": "<b>&", "index": 0, "count": 500})).unwrap();
        assert_eq!(b, format!("<search xmlns=\"{NS}\"><id>tracks</id><term>&lt;b&gt;&amp;</term><index>0</index><count>100</count></search>"));
        for write in ["createContainer", "deleteItem", "rateItem", "getMediaURI", "reportPlaySeconds", "refreshAuthToken", "getDeviceAuthToken"] {
            assert!(body(write, &json!({})).unwrap_err().contains("isn’t a call Campo-Deck sends"), "{write}");
        }
        assert!(body("search", &json!({"id": "x", "loginToken": "x"})).unwrap_err().contains("takes no"));
        assert!(body("search", &json!({"term": 5})).unwrap_err().contains("is text"));
        assert!(body("getMetadata", &json!({"index": -1})).unwrap_err().contains("whole number"));
        assert!(body("getMetadata", &json!({"id": "x".repeat(513)})).unwrap_err().contains("512"));
        assert!(household_ok("Sonos_abcDEF123.xyz-9") && !household_ok("Sonos<x>") && !household_ok(""));
    }


    #[test]
    fn the_sign_in_page_must_be_https_on_the_services_own_domain() {
        let s = spotify();
        assert_eq!(sign_in_page(&s, "https://spotify-v5.ws.sonos.com/deviceLink/home?linkCode=abc").as_deref(), Some("https://spotify-v5.ws.sonos.com/deviceLink/home?linkCode=abc"));
        assert!(sign_in_page(&s, "https://accounts.sonos.com/link").is_some(), "the same domain");
        for bad in ["http://spotify-v5.ws.sonos.com/x", "https://evil.example.com/x", "https://sonos.com.evil.io/x", "https://u:p@ws.sonos.com/x", "https://ws.sonos.com:8443/x", "file:///etc/passwd", "https://192.168.1.2/x"] {
            assert!(sign_in_page(&s, bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn a_link_code_is_read_and_typed_codes_are_refused_for_now() {
        let reply = "<ns2:getAppLinkResult><ns2:authorizeAccount><ns2:deviceLink><ns2:regUrl>https://spotify-v5.ws.sonos.com/deviceLink/home?linkCode=L1&amp;x=1</ns2:regUrl><ns2:linkCode>L1</ns2:linkCode><ns2:showLinkCode>false</ns2:showLinkCode></ns2:deviceLink></ns2:authorizeAccount></ns2:getAppLinkResult>";
        assert_eq!(link_code(&spotify(), reply).unwrap(), LinkCode { page: "https://spotify-v5.ws.sonos.com/deviceLink/home?linkCode=L1&x=1".into(), code: "L1".into(), device: String::new() });
        assert!(link_code(&spotify(), &reply.replace(">false<", ">true<")).unwrap_err().contains("code to type"));
        assert!(link_code(&spotify(), &reply.replace("spotify-v5.ws.sonos.com", "evil.example.com")).unwrap_err().contains("won’t open"));
        assert!(link_code(&spotify(), "<getAppLinkResult><appUrl>x</appUrl></getAppLinkResult>").unwrap_err().contains("only from the Sonos app"));
    }

    #[test]
    fn polling_waits_on_retry_and_stops_on_anything_else() {
        assert_eq!(link_poll(500, "<Fault><faultcode>Client.NOT_LINKED_RETRY</faultcode></Fault>"), Ok(None));
        assert_eq!(link_poll(500, "<Fault><faultcode>Client.NOT_LINKED_FAILURE</faultcode></Fault>"), Err(()));
        assert_eq!(link_poll(200, "<getDeviceAuthTokenResult><authToken>t</authToken><privateKey>k</privateKey></getDeviceAuthTokenResult>"), Ok(Some(("t".into(), "k".into()))));
        assert!(device_ok("00-00-5E-00-53-00:1") && !device_ok("x y") && !device_ok(""));
    }

    #[test]
    fn the_envelope_carries_the_sign_in_escaped() {
        let e = envelope(&SignIn { token: "a<b".into(), ..sign_in() }, "<getLastUpdate/>");
        assert!(e.contains("<token>a&lt;b</token>") && e.contains("<householdId>Sonos_TEST.H</householdId>") && e.contains("<deviceId>00-00-5E-00-53-00:1</deviceId>"));
    }

    #[test]
    fn faults_are_classified_and_their_text_never_passed_on() {
        let fault = |code: &str, detail: &str| format!("<s:Envelope><s:Body><s:Fault><faultcode>{code}</faultcode><faultstring>secret detail</faultstring><detail>{detail}</detail></s:Fault></s:Body></s:Envelope>");
        assert_eq!(outcome(500, &fault("Client.TokenRefreshRequired", "<refreshAuthTokenResult><authToken>new&amp;t</authToken><privateKey>new-k</privateKey></refreshAuthTokenResult>")),
            Outcome::Refreshed { token: "new&t".into(), key: "new-k".into() });
        assert_eq!(outcome(500, &fault("Client.AuthTokenExpired", "")), Outcome::Expired);
        assert_eq!(outcome(500, &fault("Client.LoginUnauthorized", "")), Outcome::SignInAgain);
        assert_eq!(outcome(500, &fault("Server.ServiceUnknownError", "")), Outcome::Refused);
        assert_eq!(outcome(502, "<html>bad gateway</html>"), Outcome::NoAnswer);
        assert!(matches!(outcome(200, "<searchResponse/>"), Outcome::Ok(_)));
    }

    #[tokio::test]
    async fn an_echoed_token_or_key_comes_back_masked() {
        let _one = TEST_SERIAL.lock().await;
        signed_in();
        *TEST_POST.lock().unwrap() = Some(|_, envelope| {
            assert!(envelope.contains("tok-SECRET-0001"));
            (200, "<searchResponse><echo>tok-SECRET-0001 key-SECRET-0002</echo><title>Jazz</title></searchResponse>".into())
        });
        let xml = call("plugin.sonos", &spotify(), "Sonos_TEST.H", "search", "<search/>").await.unwrap();
        assert!(!xml.contains("SECRET") && xml.contains("<title>Jazz</title>"), "{xml}");
        assert!(xml.contains("***************"));
    }

    #[tokio::test]
    async fn a_new_token_from_a_fault_is_kept_and_the_call_sent_once_more() {
        let _one = TEST_SERIAL.lock().await;
        signed_in();
        *TEST_POST.lock().unwrap() = Some(|_, envelope| {
            if envelope.contains("tok-SECRET-0001") {
                (500, "<Fault><faultcode>Client.TokenRefreshRequired</faultcode><detail><refreshAuthTokenResult><authToken>tok-FRESH-0003</authToken><privateKey>key-FRESH-0004</privateKey></refreshAuthTokenResult></detail></Fault>".into())
            } else {
                (200, format!("<ok>{}</ok>", if envelope.contains("tok-FRESH-0003") { "fresh tok-FRESH-0003" } else { "stale" }))
            }
        });
        let xml = call("plugin.sonos", &spotify(), "Sonos_TEST.H", "getMetadata", "<getMetadata/>").await.unwrap();
        assert!(xml.starts_with("<ok>fresh ") && !xml.contains("tok-FRESH"), "{xml}");
        let kept = load("plugin.sonos", 12, "Sonos_TEST.H").unwrap().unwrap();
        assert_eq!((kept.token.as_str(), kept.key.as_str(), kept.device_id.as_str()), ("tok-FRESH-0003", "key-FRESH-0004", "00-00-5E-00-53-00:1"));
    }

    #[tokio::test]
    async fn an_expired_token_is_refreshed_inside_rust_and_a_refusal_is_fixed_text() {
        let _one = TEST_SERIAL.lock().await;
        signed_in();
        *TEST_POST.lock().unwrap() = Some(|method, envelope| match method {
            "refreshAuthToken" => (200, "<refreshAuthTokenResponse><refreshAuthTokenResult><authToken>tok-NEXT-0005</authToken><privateKey>key-NEXT-0006</privateKey></refreshAuthTokenResult></refreshAuthTokenResponse>".into()),
            _ if envelope.contains("tok-NEXT-0005") => (200, "<searchResponse/>".into()),
            _ => (500, "<Fault><faultcode>Client.AuthTokenExpired</faultcode><faultstring>token tok-SECRET-0001 expired</faultstring></Fault>".into()),
        });
        assert!(call("plugin.sonos", &spotify(), "Sonos_TEST.H", "search", "<search/>").await.is_ok());
        assert_eq!(load("plugin.sonos", 12, "Sonos_TEST.H").unwrap().unwrap().token, "tok-NEXT-0005");
        *TEST_POST.lock().unwrap() = Some(|_, _| (500, "<Fault><faultcode>Server.Error</faultcode><faultstring>tok-NEXT-0005 internal</faultstring></Fault>".into()));
        assert_eq!(call("plugin.sonos", &spotify(), "Sonos_TEST.H", "search", "<search/>").await.unwrap_err(), "Spotify refused that request.");
        *TEST_POST.lock().unwrap() = Some(|_, _| (500, "<Fault><faultcode>Client.LoginUnauthorized</faultcode></Fault>".into()));
        assert_eq!(call("plugin.sonos", &spotify(), "Sonos_TEST.H", "search", "<search/>").await.unwrap_err(), "Sign in to Spotify again.");
    }

    #[tokio::test]
    async fn without_a_sign_in_or_from_another_package_nothing_is_sent() {
        let _one = TEST_SERIAL.lock().await;
        signed_in();
        *TEST_POST.lock().unwrap() = Some(|_, _| panic!("nothing may be sent"));
        assert_eq!(call("plugin.other", &spotify(), "Sonos_TEST.H", "search", "<search/>").await.unwrap_err(), "Sign in to Spotify first.");
        assert_eq!(call("plugin.sonos", &spotify(), "Sonos_OTHER", "search", "<search/>").await.unwrap_err(), "Sign in to Spotify first.");
    }

    #[test]
    fn undeclared_services_and_missing_permission_are_refused() {
        let manifest = |permissions: Json| crate::package_manifest::validate(&json!({"apiVersion": 2, "id": "plugin.sonos", "title": "Sonos", "icon": "i.svg",
            "view": {"entry": "index.html"}, "connector": {"entry": "connector.js"}, "permissions": permissions,
            "musicServices": [{"id": 12, "name": "Spotify", "endpoint": "https://spotify-v5.ws.sonos.com/smapi", "link": "appLink"}]}), crate::package_manifest::Origin::Installed);
        let state = Arc::new(State::new(&manifest(json!(["music.services"])).unwrap()));
        let call = |args: Json| start("plugin.sonos", &state, &args, |_| {});
        assert!(call(json!({"service": 204, "household": "Sonos_H", "method": "search"})).unwrap_err().contains("isn’t one this widget declares"));
        assert!(call(json!({"service": 12, "household": "Sonos <H>", "method": "search"})).unwrap_err().contains("household"));
        assert!(call(json!({"service": 12, "household": "Sonos_H", "method": "deleteItem"})).unwrap_err().contains("isn’t a call"));
        let mut bare = manifest(json!(["music.services"])).unwrap();
        bare.permissions.clear();
        let none = Arc::new(State::new(&bare));
        assert!(start("plugin.sonos", &none, &json!({"service": 12}), |_| {}).unwrap_err().contains("doesn’t declare"));
    }
}
