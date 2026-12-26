//! The Philips Hue widget's helper: a short list of rooms and scenes from a Hue bridge, and
//! changes to them.
//!
//! A bridge's certificate never names its address, so the usual check refuses it. The
//! bridge's certificate is remembered at pairing and only that one is accepted afterwards,
//! before the key is sent. `bridge.json` is the separate helper's, so its pairing stays.
use super::http::{self, Answer, Message};
use super::{done, not_found, save, Refused};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::{BufReader, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

/// Room and scene names are kept this long; light states are always fresh.
const NAMES_FOR: Duration = Duration::from_secs(60);
const LONGEST: usize = 16 * 1024 * 1024;

pub fn answer(request: &Message) -> Answer {
    match (request.method(), request.path()) {
        ("GET", "/v1/rooms") => match with_bridge(state) {
            Ok(rooms) => Answer::json(200, &rooms),
            Err(error) => Answer::json(502, &json!({"error": error})),
        },
        ("POST", path @ ("/v1/set" | "/v1/scene")) => match request.json() {
            Some(body) => done(with_bridge(|bridge| change(bridge, path, &body))),
            None => Answer::json(400, &json!({"error": "Ungültige Anfrage"})),
        },
        _ => not_found(),
    }
}

/// A bridge's address, the key it gave us and its certificate's SHA-256.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Paired {
    ip: String,
    key: String,
    cert: Option<String>,
}

/// Accepts one certificate, or on pairing whichever comes first, and notes what it saw.
#[derive(Debug)]
struct Pinned {
    accept: Option<String>,
    seen: Mutex<Option<String>>,
    provider: Arc<CryptoProvider>,
}
impl ServerCertVerifier for Pinned {
    fn verify_server_cert(&self, cert: &CertificateDer<'_>, _: &[CertificateDer<'_>], _: &ServerName<'_>, _: &[u8], _: UnixTime) -> Result<ServerCertVerified, rustls::Error> {
        let seen: String = Sha256::digest(cert).iter().map(|b| format!("{b:02x}")).collect();
        let known = self.accept.as_ref().is_none_or(|a| *a == seen);
        *lock(&self.seen) = Some(seen);
        if known { Ok(ServerCertVerified::assertion()) } else { Err(rustls::Error::General("another certificate".into())) }
    }
    // The handshake proves that the bridge holds the certificate's key.
    fn verify_tls12_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(&self, message: &[u8], cert: &CertificateDer<'_>, dss: &DigitallySignedStruct) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

/// Where the bridge's answers come from: the network, or a test.
trait Wire: Send {
    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Refused>;
}

/// One kept-open connection, because a TLS handshake is slow on the bridge.
struct Line {
    paired: Paired,
    open: Option<BufReader<StreamOwned<ClientConnection, TcpStream>>>,
}
enum Trouble {
    Silent,
    Certificate,
}
impl Line {
    fn new(paired: Paired) -> Self {
        Line { paired, open: None }
    }
    fn connect(&mut self) -> Result<(), Trouble> {
        let silent = |_| Trouble::Silent;
        let (host, port) = match self.paired.ip.split_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| Trouble::Silent)?),
            None => (self.paired.ip.as_str(), 443),
        };
        let address = (host, port).to_socket_addrs().map_err(silent)?.next().ok_or(Trouble::Silent)?;
        let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(4)).map_err(silent)?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).map_err(silent)?;
        stream.set_write_timeout(Some(Duration::from_secs(5))).map_err(silent)?;
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let pin = Arc::new(Pinned { accept: self.paired.cert.clone(), seen: Mutex::default(), provider: provider.clone() });
        let config = ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions().map_err(|_| Trouble::Silent)?
            .dangerous().with_custom_certificate_verifier(pin.clone()).with_no_client_auth();
        let name = ServerName::try_from(host.to_owned()).map_err(|_| Trouble::Silent)?;
        let mut tls = ClientConnection::new(Arc::new(config), name).map_err(|_| Trouble::Silent)?;
        // The handshake ends here, so the key is sent only once the certificate is known.
        while tls.is_handshaking() {
            if tls.complete_io(&mut stream).is_err() {
                let other = lock(&pin.seen).as_ref().is_some_and(|seen| self.paired.cert.as_ref().is_some_and(|c| c != seen));
                return Err(if other { Trouble::Certificate } else { Trouble::Silent });
            }
        }
        if self.paired.cert.is_none() {
            self.paired.cert = lock(&pin.seen).clone();
        }
        self.open = Some(BufReader::new(StreamOwned::new(tls, stream)));
        Ok(())
    }
    fn exchange(&mut self, request: &[u8]) -> Result<Message, Trouble> {
        if self.open.is_none() {
            self.connect()?;
        }
        let line = self.open.as_mut().ok_or(Trouble::Silent)?;
        line.get_mut().write_all(request).and_then(|()| line.get_mut().flush()).map_err(|_| Trouble::Silent)?;
        let answer = http::read(line, LONGEST).map_err(|_| Trouble::Silent)?;
        if answer.header("connection").eq_ignore_ascii_case("close") {
            self.open = None;
        }
        Ok(answer)
    }
}
impl Wire for Line {
    fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Refused> {
        let body = body.map(Value::to_string).unwrap_or_default();
        let mut head = format!("{method} {path} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", self.paired.ip, body.len());
        if !self.paired.key.is_empty() {
            if self.paired.key.chars().any(char::is_control) {
                return Err("Die Bridge lehnt den Schlüssel ab. Bitte neu koppeln".into());
            }
            head += &format!("hue-application-key: {}\r\n", self.paired.key);
        }
        let request = format!("{head}\r\n{body}");
        // The bridge closes a connection it hasn't heard from: the second try opens a new one.
        let mut kept = self.open.is_some();
        let answer = loop {
            match self.exchange(request.as_bytes()) {
                Ok(answer) => break answer,
                Err(Trouble::Certificate) => return Err("Das Zertifikat der Bridge ist neu. Bitte neu koppeln".into()),
                Err(Trouble::Silent) => {
                    self.open = None;
                    if !std::mem::take(&mut kept) {
                        return Err("Die Bridge antwortet nicht".into());
                    }
                }
            }
        };
        let status: u16 = answer.path().parse().unwrap_or(0);
        match status {
            401 | 403 => return Err("Die Bridge lehnt den Schlüssel ab. Bitte neu koppeln".into()),
            429 => return Err("Die Bridge ist gerade ausgelastet".into()),
            _ => {}
        }
        let value = serde_json::from_slice::<Value>(&answer.body);
        if (200..400).contains(&status) {
            if let Ok(value) = value {
                return Ok(value);
            }
        } else if let Some(text) = value.ok().as_ref().and_then(|v| v["errors"][0]["description"].as_str()).filter(|t| !t.is_empty()) {
            return Err(text.chars().take(120).collect());
        }
        Err(format!("Die Bridge meldet HTTP {status}"))
    }
}

struct Bridge {
    wire: Box<dyn Wire>,
    names: HashMap<&'static str, Vec<Value>>,
    named_at: Option<Instant>,
}
impl Bridge {
    fn new(wire: Box<dyn Wire>) -> Self {
        Bridge { wire, names: HashMap::new(), named_at: None }
    }
    fn read(&mut self, kind: &str) -> Result<Vec<Value>, Refused> {
        match self.wire.call("GET", &format!("/clip/v2/resource/{kind}"), None)? {
            Value::Object(mut answer) => match answer.remove("data") {
                Some(Value::Array(data)) => Ok(data),
                _ => Err("Die Bridge antwortet nicht".into()),
            },
            _ => Err("Die Bridge antwortet nicht".into()),
        }
    }
    fn name_things(&mut self) -> Result<(), Refused> {
        if self.named_at.is_none_or(|at| at.elapsed() > NAMES_FOR) {
            for kind in ["room", "zone", "scene", "device"] {
                let list = self.read(kind)?;
                self.names.insert(kind, list);
            }
            self.named_at = Some(Instant::now());
        }
        Ok(())
    }
}

type Rgb = [f64; 3];

/// A light's color for the screen, at full brightness. Without color it is a warm white.
fn rgb(light: &Value) -> Rgb {
    if let Some(mirek) = light["color_temperature"]["mirek"].as_f64().filter(|m| *m > 0.) {
        // The lamp is in white mode; from warm (500) to cool (153).
        let t = ((mirek - 153.) / 347.).clamp(0., 1.);
        return std::array::from_fn(|i| { let (a, b) = ([214., 230., 255.][i], [255., 176., 92.][i]); (a + (b - a) * t as f64).round() });
    }
    let xy = &light["color"]["xy"];
    let (Some(x), Some(y)) = (xy["x"].as_f64(), xy["y"].as_f64().filter(|y| *y > 0.)) else { return [255., 196., 120.] };
    let (cx, cy, cz) = (x / y, 1., (1. - x - y) / y);
    let linear = [3.2406 * cx - 1.5372 * cy - 0.4986 * cz, -0.9689 * cx + 1.8758 * cy + 0.0415 * cz, 0.0557 * cx - 0.2040 * cy + 1.0570 * cz].map(|v: f64| v.max(0.));
    let top = linear.iter().copied().fold(0., f64::max);
    linear.map(|v| {
        let v = if top > 0. { v / top } else { v };
        (255. * if v <= 0.0031308 { 12.92 * v } else { 1.055 * v.powf(1. / 2.4) - 0.055 }).round()
    })
}
fn hue_of([r, g, b]: Rgb) -> f64 {
    let (high, low) = (r.max(g).max(b), r.min(g).min(b));
    if high == low {
        return 0.;
    }
    let part = |v: f64| (high - v) / (high - low);
    let h = if r == high { part(b) - part(g) } else if g == high { 2. + part(r) - part(b) } else { 4. + part(g) - part(r) };
    (h / 6.).rem_euclid(1.)
}
/// The colors a scene gives its lamps, darker for dim ones, at most six and in the order of
/// the rainbow.
fn scene_colors(scene: &Value) -> Vec<Rgb> {
    let mut found: Vec<Rgb> = Vec::new();
    for action in list(&scene["actions"]).iter().map(|a| &a["action"]) {
        if action["on"]["on"] == false {
            continue;
        }
        let dim = action["dimming"]["brightness"].as_f64().unwrap_or(100.) / 100.;
        let points = list(&action["gradient"]["points"]);
        let colors: Vec<Rgb> = if points.is_empty() { vec![rgb(action)] } else { points.iter().map(rgb).collect() };
        for color in colors {
            let color = color.map(|v| (v * (0.45 + 0.55 * dim)).round());
            // Nearly equal lamps count once.
            if found.iter().all(|other| (0..3).map(|i| (color[i] - other[i]).powi(2)).sum::<f64>().sqrt() > 24.) {
                found.push(color);
            }
        }
    }
    found.sort_by(|a, b| hue_of(*a).total_cmp(&hue_of(*b)));
    if found.len() > 6 {
        let last = (found.len() - 1) as f64;
        found = (0..6).map(|i| found[(f64::from(i) * last / 5.).round() as usize]).collect();
    }
    found
}
fn whole(color: Rgb) -> Value {
    json!(color.map(|v| v as i64))
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}
fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn state(bridge: &mut Bridge) -> Result<Value, Refused> {
    bridge.name_things()?;
    let groups = bridge.read("grouped_light")?;
    let lights = bridge.read("light")?;
    let lights: HashMap<&str, &Value> = lights.iter().map(|l| (text(&l["id"]), l)).collect();
    let named = |kind: &str| bridge.names.get(kind).map_or(&[][..], Vec::as_slice);
    let services = |of: &Value, kind: &str| -> Vec<String> {
        list(&of["services"]).iter().filter(|s| s["rtype"] == kind).map(|s| text(&s["rid"]).to_owned()).collect()
    };
    let devices: HashMap<&str, Vec<String>> = named("device").iter().map(|d| (text(&d["id"]), services(d, "light"))).collect();
    let mut rooms = Vec::new();
    for place in named("room").iter().chain(named("zone")) {
        let Some(group) = services(place, "grouped_light").first().and_then(|id| groups.iter().find(|g| g["id"] == id.as_str())) else { continue };
        let mine: Vec<&Value> = list(&place["children"]).iter().flat_map(|child| {
            let id = text(&child["rid"]);
            if child["rtype"] == "device" { devices.get(id).cloned().unwrap_or_default() } else { vec![id.to_owned()] }
        }).filter_map(|id| lights.get(id.as_str()).copied()).collect();
        let lit: Vec<Rgb> = mine.iter().filter(|l| l["on"]["on"] == true).map(|l| rgb(l)).collect();
        let on = group["on"]["on"] == true;
        let level = group["dimming"]["brightness"].as_f64();
        let mut scenes: Vec<Value> = named("scene").iter().filter(|s| s["group"]["rid"] == place["id"]).map(|s| json!({
            "id": s["id"], "name": s["metadata"]["name"], "colors": scene_colors(s).into_iter().map(whole).collect::<Vec<_>>(),
            "active": s["status"]["active"].as_str().is_some_and(|a| a != "inactive"),
        })).collect();
        scenes.sort_by_key(|s| text(&s["name"]).to_lowercase());
        let mixed = (!lit.is_empty()).then(|| whole(std::array::from_fn(|i| (lit.iter().map(|c| c[i].powi(2)).sum::<f64>() / lit.len() as f64).sqrt().round())));
        rooms.push(json!({
            "id": group["id"], "name": place["metadata"]["name"], "zone": place["type"] == "zone", "on": on,
            "level": level.filter(|_| on).map_or(0, |l| l.round().max(1.) as i64), "dims": level.is_some(),
            "lit": lit.len(), "lights": mine.len(), "color": mixed, "scenes": scenes,
        }));
    }
    rooms.sort_by_key(|r| (r["zone"] == true, text(&r["name"]).to_lowercase()));
    let home = groups.iter().find(|g| g["owner"]["rtype"] == "bridge_home").map(|g| g["id"].clone());
    Ok(json!({"rooms": rooms, "home": home}))
}

fn change(bridge: &mut Bridge, path: &str, body: &Value) -> Result<(), Refused> {
    let id = body["id"].as_str().filter(|id| id.len() == 36 && uuid::Uuid::parse_str(id).is_ok());
    let (route, wish) = if path == "/v1/scene" {
        (format!("scene/{}", id.ok_or("Unbekannte Szene")?), json!({"recall": {"action": "active"}}))
    } else {
        let (Some(id), Some(on)) = (id, body["on"].as_bool()) else { return Err("Unbekannter Raum".into()) };
        let mut wish = Map::from_iter([("on".to_owned(), json!({"on": on}))]);
        if let Some(level) = body["level"].as_f64().filter(|_| on) {
            wish.insert("dimming".into(), json!({"brightness": level.clamp(1., 100.)}));
        }
        (format!("grouped_light/{id}"), Value::Object(wish))
    };
    bridge.wire.call("PUT", &format!("/clip/v2/resource/{route}"), Some(&wish))?;
    bridge.named_at = None; // the scene's mark moved
    Ok(())
}

// --- the bridge in use, and pairing ---

struct Current {
    bridge: Option<Bridge>,
    /// When `bridge.json` was written, to notice a new pairing.
    stamp: Option<SystemTime>,
    pairing: Pairing,
}
#[derive(Default)]
struct Pairing {
    line: Option<Line>,
    looked: Option<Instant>,
    tried_openhue: bool,
}
static CURRENT: Mutex<Current> = Mutex::new(Current { bridge: None, stamp: None, pairing: Pairing { line: None, looked: None, tried_openhue: false } });

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}
fn file() -> PathBuf {
    super::folder("edge-hue").join("bridge.json")
}
fn with_bridge<T>(work: impl FnOnce(&mut Bridge) -> Result<T, Refused>) -> Result<T, Refused> {
    let mut current = lock(&CURRENT);
    let stamp = std::fs::metadata(file()).and_then(|m| m.modified()).ok();
    if stamp.is_none() {
        current.bridge = None;
        let paired = current.pairing.step()?;
        save(&file(), &serde_json::to_vec(&paired).unwrap_or_default()).map_err(|_| "Die Kopplung ließ sich nicht speichern")?;
        current.pairing = Pairing::default();
        current.bridge = Some(Bridge::new(Box::new(Line::new(paired))));
        current.stamp = std::fs::metadata(file()).and_then(|m| m.modified()).ok();
    } else if stamp != current.stamp || current.bridge.is_none() {
        let paired = std::fs::read(file()).ok().and_then(|raw| serde_json::from_slice::<Paired>(&raw).ok()).filter(|p| p.cert.is_some());
        // Without a certificate to compare, any device at that address would be trusted.
        current.bridge = Some(Bridge::new(Box::new(Line::new(paired.ok_or("bridge.json ist nicht lesbar. Bitte neu koppeln")?))));
        current.stamp = stamp;
    }
    work(current.bridge.as_mut().ok_or("Die Bridge antwortet nicht")?)
}

/// Address and key that the openhue command line tool already uses on this Mac.
fn openhue(config: &str) -> Option<(String, String)> {
    let value = |name: &str| config.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':')).map(|v| v.trim().trim_matches(['"', '\'']).to_owned()).filter(|v| !v.is_empty());
    Some((value("bridge")?, value("key")?))
}

impl Pairing {
    /// One step for each time the widget asks, which it does every few seconds: find the
    /// bridge, then ask it for a key until its button is pressed.
    fn step(&mut self) -> Result<Paired, Refused> {
        if !std::mem::replace(&mut self.tried_openhue, true) {
            let config = std::fs::read_to_string(dirs::home_dir().unwrap_or_default().join(".openhue/config.yaml")).unwrap_or_default();
            if let Some((ip, key)) = openhue(&config) {
                let mut line = Line::new(Paired { ip, key, cert: None });
                if line.call("GET", "/clip/v2/resource/bridge", None).is_ok() {
                    return Ok(line.paired);
                }
            }
        }
        if self.line.is_none() {
            if self.looked.is_some_and(|at| at.elapsed() < Duration::from_secs(300)) {
                return Err("Keine Hue-Bridge im Netzwerk gefunden".into());
            }
            self.looked = Some(Instant::now());
            let ip = discover().ok_or("Keine Hue-Bridge im Netzwerk gefunden")?;
            self.line = Some(Line::new(Paired { ip, key: String::new(), cert: None }));
        }
        let line = self.line.as_mut().ok_or("Keine Hue-Bridge im Netzwerk gefunden")?;
        match ask_for_key(line) {
            Ok(Some(key)) => Ok(Paired { key, ..line.paired.clone() }),
            Ok(None) => Err("Zum Koppeln jetzt den runden Knopf auf der Bridge drücken".into()),
            Err(error) => {
                self.line = None;
                Err(error)
            }
        }
    }
}
/// The key once the bridge's button is pressed, None until then.
fn ask_for_key(wire: &mut impl Wire) -> Result<Option<String>, Refused> {
    let answer = wire.call("POST", "/api", Some(&json!({"devicetype": "dashledge#mac", "generateclientkey": true})))?;
    Ok(answer[0]["success"]["username"].as_str().map(str::to_owned))
}
/// Signify's own finder: it tells a network's address the bridges that called from it.
fn discover() -> Option<String> {
    let found: Value = tauri::async_runtime::block_on(async {
        crate::connections::plain_client().get("https://discovery.meethue.com/").send().await.ok()?.json().await.ok()
    })?;
    found[0]["internalipaddress"].as_str().and_then(|ip| ip.parse::<std::net::Ipv4Addr>().ok()).map(|ip| ip.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    const ROOM: &str = "11111111-1111-1111-1111-111111111111";

    /// Answers from a small home and keeps what it was sent.
    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<Vec<(String, Option<Value>)>>>);
    impl Wire for Fake {
        fn call(&mut self, method: &str, path: &str, body: Option<&Value>) -> Result<Value, Refused> {
            self.0.lock().unwrap().push((format!("{method} {path}"), body.cloned()));
            Ok(json!({"data": match path.rsplit('/').next().unwrap() {
                "room" => json!([{"id": "r1", "type": "room", "metadata": {"name": "Wohnzimmer"}, "children": [{"rid": "d1", "rtype": "device"}],
                    "services": [{"rid": ROOM, "rtype": "grouped_light"}]}, {"id": "r2", "metadata": {"name": "Ohne Licht"}}]),
                "zone" => json!([{"id": "z1", "type": "zone", "metadata": {"name": "Alles"}, "children": [{"rid": "l2", "rtype": "light"}, {"rid": "gone", "rtype": "light"}],
                    "services": [{"rid": "g2", "rtype": "grouped_light"}]}]),
                "device" => json!([{"id": "d1", "services": [{"rid": "l1", "rtype": "light"}, {"rid": "x", "rtype": "button"}]}]),
                "scene" => json!([{"id": "s1", "metadata": {"name": "Abend"}, "group": {"rid": "r1"}, "status": {"active": "static"}, "actions": [
                    {"action": {"on": {"on": true}, "dimming": {"brightness": 50}, "color": {"xy": {"x": 0.675, "y": 0.322}}}},
                    {"action": {"on": {"on": false}, "color": {"xy": {"x": 0.15, "y": 0.06}}}}]}]),
                "grouped_light" => json!([{"id": ROOM, "on": {"on": true}, "dimming": {"brightness": 0.4}}, {"id": "g2", "on": {"on": false}}, {"id": "home", "owner": {"rtype": "bridge_home"}}]),
                "light" => json!([{"id": "l1", "on": {"on": true}, "color_temperature": {"mirek": 500}}, {"id": "l2", "on": {"on": false}}]),
                _ => json!([]),
            }}))
        }
    }

    #[test]
    fn rooms_and_scenes_are_summed_up_for_the_widget() {
        let mut bridge = Bridge::new(Box::new(Fake::default()));
        let state = state(&mut bridge).unwrap();
        assert_eq!(state["home"], "home");
        let rooms = state["rooms"].as_array().unwrap();
        assert_eq!(rooms.iter().map(|r| text(&r["name"])).collect::<Vec<_>>(), ["Wohnzimmer", "Alles"], "zones last, and nothing without lights");
        let room = &rooms[0];
        assert_eq!((&room["on"], &room["level"], &room["lit"], &room["lights"], &room["color"]), (&json!(true), &json!(1), &json!(1), &json!(1), &json!([255, 176, 92])));
        assert_eq!((&room["scenes"][0]["active"], room["scenes"][0]["colors"].as_array().unwrap().len()), (&json!(true), 1), "a lamp the scene turns off has no color");
        assert_eq!((&rooms[1]["dims"], &rooms[1]["level"], &rooms[1]["color"], &rooms[1]["lights"]), (&json!(false), &json!(0), &Value::Null, &json!(1)));
    }

    #[test]
    fn colors_come_out_as_the_lamps_look() {
        let red = rgb(&json!({"color": {"xy": {"x": 0.675, "y": 0.322}}}));
        assert!(red[0] == 255. && red[1] < 90. && red[2] < 90., "{red:?}");
        assert_eq!(rgb(&json!({})), [255., 196., 120.]);
        assert_eq!([[255., 0., 0.], [0., 255., 0.], [0., 0., 255.], [9., 9., 9.]].map(|c| (hue_of(c) * 360.).round()), [0., 120., 240., 0.]);
        let many: Vec<Value> = (0..20).map(|i| json!({"action": {"color": {"xy": {"x": 0.15 + 0.027 * f64::from(i), "y": 0.3}}}})).collect();
        assert_eq!(scene_colors(&json!({"actions": many})).len(), 6);
    }

    #[test]
    fn a_change_names_a_real_room_and_keeps_to_the_scale() {
        let fake = Fake::default();
        let mut bridge = Bridge::new(Box::new(fake.clone()));
        change(&mut bridge, "/v1/set", &json!({"id": ROOM, "on": true, "level": 400})).unwrap();
        change(&mut bridge, "/v1/set", &json!({"id": ROOM, "on": false, "level": 40})).unwrap();
        change(&mut bridge, "/v1/scene", &json!({"id": ROOM})).unwrap();
        let sent = fake.0.lock().unwrap().clone();
        assert_eq!(sent[0], (format!("PUT /clip/v2/resource/grouped_light/{ROOM}"), Some(json!({"on": {"on": true}, "dimming": {"brightness": 100.0}}))));
        assert_eq!(sent[1].1, Some(json!({"on": {"on": false}})));
        assert_eq!(sent[2].0, format!("PUT /clip/v2/resource/scene/{ROOM}"));
        for bad in [json!({"id": "../light", "on": true}), json!({"id": ROOM, "on": 1}), json!({})] {
            assert_eq!(change(&mut bridge, "/v1/set", &bad), Err("Unbekannter Raum".into()));
        }
        assert_eq!(fake.0.lock().unwrap().len(), 3);
    }

    #[test]
    fn an_openhue_setup_is_found() {
        assert_eq!(openhue("bridge: 192.168.1.5\nkey: \"abc\"\n"), Some(("192.168.1.5".into(), "abc".into())));
        assert_eq!(openhue("bridge: 192.168.1.5\n"), None);
    }

    /// A bridge with a certificate that names nothing useful. Returns its address, the
    /// requests it got, and answers `answers` in turn, closing after each when `close`.
    fn bridge_server(answers: Vec<&'static str>, close: bool) -> (String, Arc<Mutex<Vec<String>>>) {
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = rcgen::CertificateParams::new(vec!["001788fffe000000".to_owned()]).unwrap().self_signed(&key).unwrap();
        let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().unwrap()
            .with_no_client_auth().with_single_cert(vec![cert.der().clone()], rustls::pki_types::PrivateKeyDer::try_from(key.serialize_der()).unwrap()).unwrap();
        let (listener, config) = (TcpListener::bind("127.0.0.1:0").unwrap(), Arc::new(config));
        let (address, heard) = (listener.local_addr().unwrap().to_string(), Arc::new(Mutex::new(Vec::new())));
        let log = heard.clone();
        std::thread::spawn(move || {
            let mut answers = answers.into_iter().peekable();
            while answers.peek().is_some() {
                let Ok((stream, _)) = listener.accept() else { return };
                let mut tls = BufReader::new(StreamOwned::new(rustls::ServerConnection::new(config.clone()).unwrap(), stream));
                while let Ok(request) = http::read(&mut tls, 4096) {
                    log.lock().unwrap().push(format!("{} key={}", request.first, request.header("hue-application-key")));
                    let Some(body) = answers.next() else { return };
                    let _ = write!(tls.get_mut(), "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}", body.len());
                    let _ = tls.get_mut().flush();
                    if close {
                        break;
                    }
                }
            }
        });
        (address, heard)
    }

    #[test]
    fn the_key_goes_only_to_the_bridge_that_was_paired() {
        let (ip, heard) = bridge_server(vec![r#"[{"error":{"type":101}}]"#, r#"[{"success":{"username":"k1"}}]"#, "{}", "{}"], false);
        let mut line = Line::new(Paired { ip: ip.clone(), key: String::new(), cert: None });
        assert_eq!(ask_for_key(&mut line), Ok(None), "the button isn't pressed yet");
        assert_eq!(ask_for_key(&mut line), Ok(Some("k1".into())));
        let paired = Paired { key: "k1".into(), ..line.paired.clone() };
        drop(line);
        Line::new(paired.clone()).call("GET", "/x", None).unwrap();
        let mut stranger = Line::new(Paired { cert: Some("00".repeat(32)), ..paired });
        assert_eq!(stranger.call("GET", "/y", None), Err("Das Zertifikat der Bridge ist neu. Bitte neu koppeln".into()));
        assert_eq!(*heard.lock().unwrap(), ["POST /api HTTP/1.1 key=", "POST /api HTTP/1.1 key=", "GET /x HTTP/1.1 key=k1"]);
    }

    #[test]
    fn a_connection_the_bridge_closed_is_opened_again() {
        let (ip, heard) = bridge_server(vec!["{}", "{}"], true);
        let mut line = Line::new(Paired { ip, key: "k".into(), cert: None });
        line.call("GET", "/1", None).unwrap();
        line.call("GET", "/2", None).unwrap();
        assert_eq!(heard.lock().unwrap().len(), 2);
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().to_string();
        assert_eq!(Line::new(Paired { ip: gone, key: String::new(), cert: None }).call("GET", "/", None), Err("Die Bridge antwortet nicht".into()));
    }
}
