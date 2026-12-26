//! Widget package manifest, API version 2.
//!
//! One manifest describes a widget's view and where its data comes from, in one of
//! three trust tiers:
//! 1. `data` and `actions`: declarative HTTP calls the app makes with the stored credential.
//! 2. `connector`: package JavaScript run in an isolated QuickJS runtime whose
//!    network reaches only the connection address and the hosts declared here.
//! 3. `collector`: a Node program with full access. Only packages bundled with the app
//!    may declare one.
//!
//! Every package view runs in a sandboxed frame. Rust is the single validator: the
//! settings UI receives the normalized manifest from the commands that read packages.

use crate::setup::Setup;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

pub const API_VERSION: u64 = 2;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Manifest {
    pub api_version: u64,
    pub id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// The oldest Dashledge version that can run this package, as `major.minor.patch`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_app_version: Option<String>,
    /// The operating systems the package runs on. Leave it out for a package that runs
    /// wherever Dashledge does; list `macos` alone for one that needs this Mac itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub platforms: Option<Vec<Platform>>,
    /// The package's https home page, shown on the install sheet and in the Marketplace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    /// The package's license, for example an SPDX identifier such as `MIT`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    pub icon: String,
    pub view: View,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sources: Option<Sources>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<DisplayName>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub data: Vec<DataPoll>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<Action>,
    /// Image routes a view may load with the `images` permission: paths under the
    /// connection's address, or full URLs on a connector host. `*` matches any run of
    /// characters within one path segment.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<String>,
    /// Video and audio files a view may play with the `media` permission, matched like
    /// `images`: paths under the connection's address, or full URLs on a connector host.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub media: Vec<String>,
    /// WebSocket routes on the connection a view may open with the `stream` permission.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub streams: Vec<StreamRoute>,
    /// The SNMP subtrees a connector may read with the `snmp` permission, on connections
    /// whose `sources.protocol` is `snmp`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snmp: Option<Snmp>,
    /// Devices a connector finds on the network instead of a connection the user types,
    /// such as a household of Sonos speakers. Dashledge browses Bonjour for the service and
    /// lets the connector reach each device's own private address on the declared port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub discover: Option<Discover>,
    /// Music services a connector may search through Sonos's music-service protocol (SMAPI)
    /// with the `music.services` permission and `dashledge.musicService()`. Dashledge signs
    /// the user in, keeps the token, builds every request and sends only read-only calls.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub music_services: Vec<MusicService>,
    /// Pages a view may open in the browser with the `links` permission: https origins
    /// (`https://github.com`), every subdomain of a domain (`https://*.atlassian.net`), or
    /// `connection` for the origins of the placement's own connections.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<String>,
    /// The web page a view shows with the `webview` permission. Dashledge lays its own
    /// native web view over the view's frame on the Edge and loads the address the user
    /// typed in the named text setting; the view never picks or reads the page.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub webview: Option<Webview>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connector: Option<Connector>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collector: Option<Collector>,
    /// Dashledge capabilities the view may use, shown at install.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<Permission>,
    /// Per-placement settings, edited in Pages & layouts or from the view's own gear.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Setting>,
    /// Bundled widgets only: `false` keeps a fresh layout from getting a full-screen
    /// page for this widget. Layouts that already have one keep it.
    #[serde(default = "yes", skip_serializing_if = "Clone::clone")]
    pub page: bool,
}
fn yes() -> bool {
    true
}

/// An operating system Dashledge runs on, spelled as Rust's `std::env::consts::OS` spells it.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Macos,
    Windows,
    Linux,
}

impl Platform {
    /// The name `std::env::consts::OS` gives this system.
    pub fn os(self) -> &'static str {
        match self {
            Platform::Macos => "macos",
            Platform::Windows => "windows",
            Platform::Linux => "linux",
        }
    }

    /// The name people know the system by.
    pub fn name(self) -> &'static str {
        match self {
            Platform::Macos => "macOS",
            Platform::Windows => "Windows",
            Platform::Linux => "Linux",
        }
    }
}

/// Whether a `platforms` list includes this system. No list means every system.
pub fn supports(platforms: Option<&[Platform]>, os: &str) -> bool {
    platforms.map_or(true, |list| list.iter().any(|p| p.os() == os))
}

/// "macOS", "macOS and Linux", "macOS, Windows and Linux".
pub fn platform_names(platforms: &[Platform]) -> String {
    let names: Vec<&str> = platforms.iter().map(|p| p.name()).collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => names.join(""),
    }
}

/// A Dashledge capability a package view asks for. The dashboard's package bridge
/// refuses every capability the manifest does not declare.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
pub enum Permission {
    /// Per-placement settings delivered in `Dashledge.subscribe` state.
    #[serde(rename = "settings")]
    Settings,
    /// The shared touch keyboard, opened by `Dashledge.keyboard.open()`.
    #[serde(rename = "keyboard")]
    Keyboard,
    /// Dashledge's tokens and reading, list and status styles (`/package-ui.css`).
    #[serde(rename = "ui")]
    Ui,
    /// This Mac's CPU, GPU, memory and network readings.
    #[serde(rename = "mac.metrics")]
    MacMetrics,
    /// Options the view finds at run time, such as accounts on this Mac, for its
    /// `dynamic` settings. The view offers them with `Dashledge.settings.offer()`.
    #[serde(rename = "settings.choices")]
    SettingsChoices,
    /// Read, check off and add Apple Reminders through EventKit. Bundled widgets only:
    /// an installed view could pass reminder text to its connection in an action.
    #[serde(rename = "reminders")]
    Reminders,
    /// Images the manifest's `images` patterns allow, fetched by Dashledge and handed to
    /// the view as `blob:` URLs by `Dashledge.image()`.
    #[serde(rename = "images")]
    Images,
    /// Live WebSocket streams the manifest's `streams` declare, relayed to the view by
    /// `Dashledge.stream.open()`: camera video (MSE fMP4), event feeds.
    #[serde(rename = "stream")]
    Stream,
    /// Say a line aloud in the user's Dashledge voice, with `Dashledge.speech.say()`.
    /// Mute, quiet hours and a once-a-second limit apply; only while on screen.
    #[serde(rename = "speech")]
    Speech,
    /// Video and audio files the manifest's `media` patterns allow, downloaded by
    /// Dashledge and served to the view's own `<video>` or `<audio>` from Dashledge's origin
    /// by `Dashledge.media.open()`: highlight clips, recordings.
    #[serde(rename = "media")]
    Media,
    /// Long-form audio from the manifest's `media` routes (audiobooks, podcasts), played
    /// by Dashledge itself with `Dashledge.audio`: streamed in byte ranges, never
    /// downloaded whole, and kept playing across page changes until the user stops it.
    #[serde(rename = "audio")]
    Audio,
    /// Read the OID subtrees the manifest's `snmp.oids` declare from the placement's SNMP
    /// connections, with `dashledge.snmp` in the connector. Read-only: Dashledge never
    /// sends a SET.
    #[serde(rename = "snmp")]
    Snmp,
    /// Open a page the manifest's `links` allow in the user's browser, with
    /// `Dashledge.openLink()`: only on screen, and once per tap in the view.
    #[serde(rename = "links")]
    Links,
    /// Search the music services the manifest's `musicServices` declare, signed in by
    /// Dashledge, with `dashledge.musicService()` in the connector. Read-only.
    #[serde(rename = "music.services")]
    MusicServices,
    /// Show the web page the user typed in the setting `webview.address` names, in a
    /// native web view Dashledge lays over the view's frame on the Edge. Dashledge owns the
    /// page: the view places and controls it with `Dashledge.webview`, but never chooses
    /// the address or reads the page, and the page never reaches Dashledge.
    #[serde(rename = "webview")]
    Webview,
}

/// Which of a package's settings holds the page its web view shows (`webview` permission).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Webview {
    /// The ID of a `text` setting. Its value, checked by `page_address`, is the page.
    pub address: String,
}

/// What a package may read over SNMP. Dashledge makes every request, adds the community
/// or the SNMPv3 user's keys, and hands the connector only the values.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Snmp {
    /// Dotted OID subtrees, such as `1.3.6.1.2.1.1` (system) or `1.3.6.1.2.1.31.1.1`
    /// (ifXTable). Requests for any other OID are refused.
    pub oids: Vec<String>,
}

/// Bonjour service types a package may discover. Each is listed in the app's
/// `NSBonjourServices`, which macOS requires before Dashledge may browse for it.
pub const DISCOVERABLE: &[&str] = &["_sonos._tcp"];

/// Devices found over Bonjour that a connector may reach. Dashledge resolves each device's
/// address itself (never from TXT records or replies), keeps only private and link-local
/// IPv4 addresses, and allows requests to those addresses on `port` with `schemes` only.
/// No credential ever goes to a discovered device.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Discover {
    /// The Bonjour service type, such as `_sonos._tcp`. Must be in `DISCOVERABLE`.
    pub bonjour: String,
    /// The port requests use, which may differ from the one the service announces.
    pub port: u16,
    /// `http`, `ws` or both. Discovered devices have no saved CA, so TLS isn't offered.
    #[serde(default = "http_only")]
    pub schemes: Vec<DeviceScheme>,
    /// A TXT key whose value groups devices into systems, such as Sonos's `hhid`. The
    /// connector sees it as each device's `household`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub household: Option<String>,
}
fn http_only() -> Vec<DeviceScheme> {
    vec![DeviceScheme::Http]
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum DeviceScheme {
    Http,
    Ws,
}

/// A music service on Sonos's music-service protocol (SMAPI). The user signs in once with
/// the service's own page; Dashledge keeps the token and adds it to each request.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct MusicService {
    /// The service's Sonos ID, such as 12 for Spotify.
    pub id: u32,
    /// The name the sign-in and the Connections list show, such as `Spotify`.
    pub name: String,
    /// The service's SMAPI endpoint: an https URL on a public host name.
    pub endpoint: String,
    /// How the user signs in: `appLink` or `deviceLink`, as Sonos lists the service.
    pub link: MusicLink,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MusicLink {
    AppLink,
    DeviceLink,
}

/// The most music services one package may declare.
pub const MUSIC_SERVICES_MAX: usize = 8;

/// A music service's endpoint, checked: https, a DNS name that isn't local, no user name,
/// password, query or fragment, at most 200 characters.
pub fn music_endpoint(endpoint: &str) -> Result<url::Url, String> {
    let invalid = || format!("Music service endpoint “{endpoint}” must be an https URL on a public host, such as https://api.example.com/smapi.");
    if endpoint.len() > 200 {
        return Err(invalid());
    }
    let url = url::Url::parse(endpoint).map_err(|_| invalid())?;
    let host = match url.host() {
        Some(url::Host::Domain(h)) => h.to_ascii_lowercase(),
        _ => return Err(invalid()),
    };
    let local = host == "localhost" || [".local", ".localhost", ".internal", ".lan", ".home.arpa"].iter().any(|t| host.ends_with(t)) || !host.contains('.');
    if url.scheme() != "https" || local || !url.username().is_empty() || url.password().is_some()
        || url.query().is_some() || url.fragment().is_some() || url.port().is_some() {
        return Err(invalid());
    }
    Ok(url)
}

fn check_music_services(manifest: &Manifest, granted: &HashSet<Permission>) -> Result<(), String> {
    let list = &manifest.music_services;
    if granted.contains(&Permission::MusicServices) != !list.is_empty() {
        return fail("Declare the music.services permission together with at least one music service.");
    }
    if list.is_empty() {
        return Ok(());
    }
    if manifest.connector.is_none() {
        return fail("Music services are searched by a connector: declare one.");
    }
    if list.len() > MUSIC_SERVICES_MAX {
        return fail(format!("Declare at most {MUSIC_SERVICES_MAX} music services."));
    }
    let mut ids = std::collections::BTreeSet::new();
    for service in list {
        if service.id == 0 || service.id > 65_535 {
            return fail(format!("Music service “{}” needs an id of 1–65535.", service.name));
        }
        if !ids.insert(service.id) {
            return fail(format!("Music service id {} is declared twice.", service.id));
        }
        let name = service.name.trim();
        if name.is_empty() || name.chars().count() > 40 || name != service.name || name.chars().any(char::is_control) {
            return fail("A music service's name must be 1–40 characters of plain text.");
        }
        music_endpoint(&service.endpoint)?;
    }
    Ok(())
}

fn check_discover(manifest: &Manifest) -> Result<(), String> {
    let Some(discover) = &manifest.discover else { return Ok(()) };
    if manifest.connector.is_none() {
        return fail("Discovered devices are reached by a connector: declare one.");
    }
    if manifest.sources.is_some() {
        return fail("A widget that discovers its devices has no connection: leave sources out.");
    }
    if !manifest.data.is_empty() || !manifest.actions.is_empty() || !manifest.streams.is_empty() {
        return fail("Data, actions and streams need a connection; a discovering widget's connector fetches everything.");
    }
    if !DISCOVERABLE.contains(&discover.bonjour.as_str()) {
        return fail(format!("discover.bonjour must be one of: {}.", DISCOVERABLE.join(", ")));
    }
    if discover.port == 0 {
        return fail("discover.port must be 1–65535.");
    }
    if discover.schemes.is_empty() {
        return fail("discover.schemes must name http, ws or both.");
    }
    let mut seen = discover.schemes.clone();
    seen.sort();
    seen.dedup();
    if seen.len() != discover.schemes.len() {
        return fail("discover.schemes lists a scheme twice.");
    }
    if let Some(key) = &discover.household {
        if key.is_empty() || key.len() > 32 || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)) {
            return fail("discover.household must be a TXT key of 1–32 letters, digits, _ or -.");
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum SettingKind {
    Text,
    Number,
    Toggle,
    Choice,
    /// Several options. The value is a list; `["*"]` means every option, including
    /// ones offered later.
    Multi,
    /// The user's own name for each option of the `choice` or `multi` setting named
    /// by `for`. The value maps option values to names.
    Names,
    /// Named, ordered groups of the options a view offers (always `dynamic`). The value
    /// is a list of `{"name", "items"}`, each `items` a list of offered values in order.
    Groups,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setting {
    pub id: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: SettingKind,
    /// Filled in by the validator when the manifest leaves it out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<SettingOption>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<u32>,
    /// A `choice` or `multi` setting whose options the view offers at run time
    /// (`settings.choices` permission) instead of listing them here.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dynamic: bool,
    /// For a `names` setting: the `choice` or `multi` setting whose options it names.
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    pub for_setting: Option<String>,
    /// For a `multi` setting: the order of the chosen options matters, so the editor
    /// lets the user arrange them. The value lists them in that order.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ordered: bool,
}

/// The most values a multi or names setting holds. A view may offer more options than
/// this for one dynamic setting (512, `MAX_OFFERED` in ui/package-choices.js) to pick from.
pub const MAX_CHOICES: usize = 64;

/// The most groups a groups setting holds; each holds at most `MAX_CHOICES` items.
pub const MAX_GROUPS: usize = 16;

/// The most hosts a connector may declare. Each is a grant the user approves, so a
/// plugin that watches many public services, such as status pages, can list them all.
pub const MAX_CONNECTOR_HOSTS: usize = 48;

/// A value a view may offer for a dynamic setting, and a `names` key: 1–128 ASCII
/// letters, digits, `.`, `_`, `:`, `@`, `/` or `-`, so `front_door` and `user@host` fit.
/// `*` is reserved for "every option" in a multi value.
pub fn choice_value(value: &str) -> bool {
    (1..=128).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"._:@/-".contains(&b))
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SettingOption {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Viewport {
    /// Rendered at the display's real size when the widget fills the page.
    #[default]
    Native,
    /// Rendered on the 1920 × 540 reference canvas and scaled.
    Reference,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct View {
    pub entry: String,
    #[serde(default)]
    pub viewport: Viewport,
    /// Which of Dashledge's colours the view follows (the SDK theme), so each placement
    /// may override them. `true` is both, `false` (the default) neither, or a list drawn
    /// from `"accent"` and `"text"`.
    #[serde(default, skip_serializing_if = "Theme::is_none")]
    pub theme: Theme,
}

/// One of the two colours a view can follow: the highlight or the text.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum ThemeColor {
    Accent,
    Text,
}

/// The colours a view follows, sorted and without repeats. In widget.json it is `true`
/// (both), `false` (neither) or a list such as `["accent"]`; it is written back the same
/// way, with both colours as `true`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(try_from = "Value", into = "RawTheme")]
pub struct Theme(Vec<ThemeColor>);

#[derive(Serialize)]
#[serde(untagged)]
enum RawTheme {
    All(bool),
    Some(Vec<ThemeColor>),
}

impl Theme {
    pub fn both() -> Self {
        Theme(vec![ThemeColor::Accent, ThemeColor::Text])
    }
    pub fn is_none(&self) -> bool {
        self.0.is_empty()
    }
    pub fn has(&self, color: ThemeColor) -> bool {
        self.0.contains(&color)
    }
    pub fn colors(&self) -> &[ThemeColor] {
        &self.0
    }
}

impl TryFrom<Value> for Theme {
    type Error = String;
    fn try_from(raw: Value) -> Result<Self, String> {
        const SHAPE: &str = "view.theme must be true, false, or a list drawn from \"accent\" and \"text\".";
        let list = match raw {
            Value::Bool(true) => return Ok(Theme::both()),
            Value::Bool(false) => return Ok(Theme::default()),
            Value::Array(list) => list,
            _ => return Err(SHAPE.into()),
        };
        if list.is_empty() {
            return Err("view.theme lists no colours; use false for a view that follows neither.".into());
        }
        let mut colors = Vec::with_capacity(list.len());
        for item in list {
            let color = match item.as_str() {
                Some("accent") => ThemeColor::Accent,
                Some("text") => ThemeColor::Text,
                _ => return Err(SHAPE.into()),
            };
            if colors.contains(&color) {
                return Err("view.theme names a colour twice.".into());
            }
            colors.push(color);
        }
        colors.sort();
        Ok(Theme(colors))
    }
}

impl From<Theme> for RawTheme {
    fn from(theme: Theme) -> Self {
        match theme.0.len() {
            0 => RawTheme::All(false),
            2 => RawTheme::All(true),
            _ => RawTheme::Some(theme.0),
        }
    }
}

/// How a connection's saved credential goes on each request. Dashledge adds it; package
/// code never sees it. In widget.json: `"bearer"`, `"emby-token"`, `"pve-token"`,
/// `"basic"` (the saved username and key), `"none"`, `{"header": "X-Api-Key"}` with an
/// optional `"format": "MediaBrowser Token=\"{key}\""`, `{"query": "apikey"}`, or
/// `{"login": {…}}` to sign in with the saved username and key and keep the session.
/// SNMP connections use `"snmp-community"` (SNMP v2c, the key is the community) or
/// `"snmp-usm"` (SNMPv3: the username is the security name, the key the authentication
/// passphrase; the level, protocols and privacy passphrase are saved beside them).
/// `"lutron-leap"` pairs with a Lutron bridge: Dashledge keeps the client certificate the
/// bridge signs and opens LEAP sessions for the connector (`dashledge.leap`).
/// `{"headers": {…}}` sends the saved username and key in up to four headers, `{"pair": {…}}`
/// gets the key from a device whose button the user presses (`Pair`), and `{"mac": "keys"}`
/// connects to a part of Dashledge on the Mac (`MacPart`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Auth {
    Bearer,
    EmbyToken,
    PveToken,
    Basic,
    None,
    Header { name: String, format: Option<String> },
    Query { name: String },
    Login(Login),
    /// Header names and what each carries: text with `{user}` or `{key}`.
    Headers(std::collections::BTreeMap<String, String>),
    Pair(Pair),
    Mac(MacPart),
    SnmpCommunity,
    SnmpUsm,
    LutronLeap,
}

impl Auth {
    /// Whether this auth belongs to an SNMP connection rather than an HTTP one.
    pub fn is_snmp(&self) -> bool {
        matches!(self, Auth::SnmpCommunity | Auth::SnmpUsm)
    }

    /// A connection reached over LEAP rather than HTTP.
    pub fn is_leap(&self) -> bool {
        matches!(self, Auth::LutronLeap)
    }
}

/// A device that hands out its key once the user presses its button, over HTTPS with a
/// certificate of its own that no authority signed. Dashledge posts `body` to `path` until
/// the reply holds a key, keeps it with the certificate it saw, and from then on sends the
/// key only to a device that proves it holds that same certificate.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Pair {
    /// Relative route that hands out keys, such as `api`.
    pub path: String,
    /// The JSON object posted to it.
    pub body: std::collections::BTreeMap<String, serde_json::Value>,
    /// JSON pointer to the key in the reply.
    pub key: String,
    /// The header that carries the key afterwards.
    pub header: String,
    /// What the user does at the device, such as “Press the round button on the bridge.”
    pub prompt: String,
    /// The Bonjour service it announces, one of `PAIRABLE`. The form then lists the devices
    /// found and saves the chosen one by its network name, which outlives its address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub find: Option<String>,
}

/// Bonjour services a `pair` connection may look for. Each is in the app's
/// `NSBonjourServices`.
pub const PAIRABLE: &[&str] = &["_hue._tcp"];

/// A part of Dashledge that works on the Mac for a widget. It is one connection, made when the
/// widget is installed, with no address or key to enter. The routes of each are in
/// docs/widget-packages.md.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum MacPart {
    /// The keys the user lists in `~/.config/edge-tasten/tasten.json`.
    Keys,
    /// The user's shortcuts “Fokus an” and “Fokus aus”.
    Focus,
    /// Disk space, chip temperature, fan speed and the number of open apps.
    Sensors,
    /// The microphone, the output and each app's volume.
    Mixer,
}

/// A sign-in form Dashledge posts with the saved username and key. The session it
/// returns (cookies, or a token from the JSON reply) goes on later requests to the
/// connection; a 401 or 403 signs in again once.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Login {
    /// Relative route of the sign-in form, such as `api/v2/auth/login`.
    pub path: String,
    #[serde(default)]
    pub body: LoginBody,
    /// Form or JSON fields. `{user}` and `{key}` are replaced by the saved values.
    pub fields: std::collections::BTreeMap<String, String>,
    pub session: LoginSession,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LoginBody {
    #[default]
    Form,
    Json,
}

/// What the sign-in returns: `"cookie"` (its Set-Cookie values) or a token at a JSON
/// pointer, sent as `header` with an optional `format` holding `{token}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginSession {
    Cookie,
    Token { pointer: String, header: String, format: Option<String> },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct TokenSession {
    token: String,
    #[serde(default = "authorization")]
    header: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format: Option<String>,
}
fn authorization() -> String {
    "Authorization".into()
}
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum SessionForm {
    Named(String),
    Token(TokenSession),
}
impl Serialize for LoginSession {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            LoginSession::Cookie => SessionForm::Named("cookie".into()),
            LoginSession::Token { pointer, header, format } => SessionForm::Token(TokenSession { token: pointer.clone(), header: header.clone(), format: format.clone() }),
        }
        .serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for LoginSession {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        match SessionForm::deserialize(deserializer).map_err(|_| D::Error::custom("session must be \"cookie\" or {\"token\": \"/json/pointer\"}"))? {
            SessionForm::Named(name) if name == "cookie" => Ok(LoginSession::Cookie),
            SessionForm::Named(other) => Err(D::Error::custom(format!("unknown session “{other}”"))),
            SessionForm::Token(t) => Ok(LoginSession::Token { pointer: t.token, header: t.header, format: t.format }),
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HeaderAuth {
    header: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    format: Option<String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct QueryAuth {
    query: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct LoginAuth {
    login: Login,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct HeadersAuth {
    headers: std::collections::BTreeMap<String, String>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct PairAuth {
    pair: Pair,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct MacAuth {
    mac: MacPart,
}
#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum AuthForm {
    Named(String),
    Header(HeaderAuth),
    Query(QueryAuth),
    Login(LoginAuth),
    Headers(HeadersAuth),
    Pair(PairAuth),
    Mac(MacAuth),
}

impl Serialize for Auth {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let named = |n: &str| AuthForm::Named(n.into());
        match self {
            Auth::Bearer => named("bearer"),
            Auth::EmbyToken => named("emby-token"),
            Auth::PveToken => named("pve-token"),
            Auth::Basic => named("basic"),
            Auth::None => named("none"),
            Auth::SnmpCommunity => named("snmp-community"),
            Auth::SnmpUsm => named("snmp-usm"),
            Auth::Header { name, format } => AuthForm::Header(HeaderAuth { header: name.clone(), format: format.clone() }),
            Auth::Query { name } => AuthForm::Query(QueryAuth { query: name.clone() }),
            Auth::Login(login) => AuthForm::Login(LoginAuth { login: login.clone() }),
            Auth::Headers(headers) => AuthForm::Headers(HeadersAuth { headers: headers.clone() }),
            Auth::Pair(pair) => AuthForm::Pair(PairAuth { pair: pair.clone() }),
            Auth::Mac(mac) => AuthForm::Mac(MacAuth { mac: *mac }),
            Auth::LutronLeap => named("lutron-leap"),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Auth {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let form = AuthForm::deserialize(deserializer)
            .map_err(|_| D::Error::custom("auth must be bearer, emby-token, pve-token, basic, none, snmp-community, snmp-usm, lutron-leap, {\"header\": …}, {\"query\": …}, {\"headers\": …}, {\"login\": …}, {\"pair\": …} or {\"mac\": …}"))?;
        Ok(match form {
            AuthForm::Named(name) => match name.as_str() {
                "bearer" => Auth::Bearer,
                "emby-token" => Auth::EmbyToken,
                "pve-token" => Auth::PveToken,
                "basic" => Auth::Basic,
                "none" => Auth::None,
                "snmp-community" => Auth::SnmpCommunity,
                "snmp-usm" => Auth::SnmpUsm,
                "lutron-leap" => Auth::LutronLeap,
                other => return Err(D::Error::custom(format!("unknown auth “{other}”"))),
            },
            AuthForm::Header(h) => Auth::Header { name: h.header, format: h.format },
            AuthForm::Query(q) => Auth::Query { name: q.query },
            AuthForm::Login(l) => Auth::Login(l.login),
            AuthForm::Headers(h) => Auth::Headers(h.headers),
            AuthForm::Pair(p) => Auth::Pair(p.pair),
            AuthForm::Mac(m) => Auth::Mac(m.mac),
        })
    }
}

/// A LEAP connection has no HTTP origin, so only its connector reaches it: no declarative
/// polls, actions, Test routes, images, media or streams. Every connection type uses it,
/// or none does, because the address form differs.
fn check_leap(manifest: &Manifest) -> Result<(), String> {
    let Some(sources) = &manifest.sources else { return Ok(()) };
    let auths: Vec<&Auth> = std::iter::once(&sources.auth).chain(sources.types.iter().filter_map(|t| t.auth.as_ref())).collect();
    let leap = auths.iter().filter(|a| a.is_leap()).count();
    if leap == 0 {
        return Ok(());
    }
    if leap != auths.len() {
        return fail("lutron-leap auth applies to every connection type or none.");
    }
    if manifest.connector.is_none() {
        return fail("lutron-leap auth needs a connector, which opens the LEAP session.");
    }
    if !sources.test.is_empty() || sources.types.iter().any(|t| !t.test.is_empty()) {
        return fail("A lutron-leap connection’s Test pings the bridge, so it takes no Test routes.");
    }
    let http = [
        (!manifest.data.is_empty(), "data"),
        (!manifest.actions.is_empty(), "actions"),
        (!manifest.images.is_empty(), "images"),
        (!manifest.media.is_empty(), "media"),
        (!manifest.streams.is_empty(), "streams"),
    ];
    if let Some((_, what)) = http.iter().find(|(used, _)| *used) {
        return fail(format!("A lutron-leap connection has no HTTP routes, so it can’t declare {what}. Use the connector."));
    }
    Ok(())
}

/// A full `http(s)://host[:port]/path` pattern split into its origin and path.
pub fn split_origin(pattern: &str) -> Option<(&str, &str)> {
    let rest = pattern.strip_prefix("https://").or_else(|| pattern.strip_prefix("http://"))?;
    let end = pattern.len() - rest.len() + rest.find('/').unwrap_or(rest.len());
    Some((&pattern[..end], pattern[end..].trim_start_matches('/')))
}

/// An image route or pattern: relative segments of URL-safe characters (`*` in a pattern).
/// A requested path may also carry percent-escapes, such as `TA%26M` for a team named
/// `TA&M`, but never one that decodes to a separator, a dot, a percent sign or a control
/// character, so a server that decodes the path can't see a different route than the
/// one the pattern matched.
fn image_path(path: &str, pattern: bool) -> Result<(), String> {
    let ok = !path.is_empty() && path.len() <= 200 && !path.starts_with('/')
        && path.split('/').all(|s| !s.is_empty() && s != "." && s != ".." && image_segment(s, pattern));
    if ok { Ok(()) } else { fail(format!("Image route “{path}” must be a relative path of letters, digits and - _ . ~")) }
}

/// A declared image or media pattern: its route, and the query pairs it pins, if any.
fn image_pattern(pattern: &str) -> Result<(), String> {
    let (route, pins) = split_pins(pattern);
    image_path(route, true)?;
    pins.map_or(Ok(()), pins_valid)
}

fn image_segment(segment: &str, pattern: bool) -> bool {
    let bytes = segment.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'%' && !pattern {
            let byte = bytes.get(i + 1..i + 3)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .filter(|hex| hex.bytes().all(|h| h.is_ascii_hexdigit()))
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            match byte {
                Some(d) if d >= 0x20 && d != 0x7f && !b"/\\.%".contains(&d) => decoded.push(d),
                _ => return false,
            }
            i += 3;
        } else if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) || (pattern && b == b'*') {
            decoded.push(b);
            i += 1;
        } else {
            return false;
        }
    }
    // Escapes must spell valid UTF-8: overlong forms such as `%C0%AF` (a `/` to lax
    // decoders) and cut-off sequences are refused.
    std::str::from_utf8(&decoded).is_ok()
}

/// Whether a requested image path (no query) fits a pattern, segment by segment.
pub fn image_matches(pattern: &str, path: &str) -> bool {
    fn glob(pattern: &[u8], text: &[u8]) -> bool {
        match pattern.split_first() {
            None => text.is_empty(),
            Some((b'*', rest)) => (0..=text.len()).any(|i| glob(rest, &text[i..])),
            Some((c, rest)) => text.first() == Some(c) && glob(rest, &text[1..]),
        }
    }
    image_path(path, false).is_ok() && {
        let (p, t): (Vec<_>, Vec<_>) = (pattern.split('/').collect(), path.split('/').collect());
        p.len() == t.len() && p.iter().zip(&t).all(|(p, t)| glob(p.as_bytes(), t.as_bytes()))
    }
}

/// A pattern's route and the query pairs it pins, if any: `api/v2?cmd=pms_image_proxy`.
pub fn split_pins(pattern: &str) -> (&str, Option<&str>) {
    pattern.split_once('?').map_or((pattern, None), |(route, pins)| (route, Some(pins)))
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"-_.~".contains(&b)
}

/// A pattern's pinned query: 1–4 `name=value` pairs of letters, digits and - _ . ~, each
/// name once. No `*` or escapes: a pin is exact.
fn pins_valid(pins: &str) -> Result<(), String> {
    let pairs: Vec<_> = pins.split('&').collect();
    let ok = pairs.len() <= 4 && pairs.iter().all(|pair| pair.split_once('=')
        .is_some_and(|(n, v)| !n.is_empty() && !v.is_empty() && n.len() <= 40 && v.len() <= 80 && n.bytes().all(plain) && v.bytes().all(plain)))
        && pairs.iter().enumerate().all(|(i, a)| pairs[..i].iter().all(|b| a.split('=').next() != b.split('=').next()));
    if ok { Ok(()) } else { fail(format!("An image route's query “{pins}” pins 1–4 name=value pairs of letters, digits and - _ . ~, each name once.")) }
}

/// Whether a requested query carries every pair the pattern pins, and each of those names
/// only once. Every name in a pinned request is plain, so an escaped or `+` name can't stand
/// in for a pinned one once the server decodes it. A pattern without pins allows any query.
pub fn pins_hold(pins: Option<&str>, query: Option<&str>) -> bool {
    let Some(pins) = pins else { return true };
    let pairs: Vec<(&str, &str)> = query.unwrap_or("").split('&').filter(|p| !p.is_empty())
        .map(|p| p.split_once('=').unwrap_or((p, ""))).collect();
    if pairs.iter().any(|(n, _)| n.is_empty() || !n.bytes().all(plain)) {
        return false;
    }
    pins.split('&').filter_map(|pin| pin.split_once('=')).all(|(name, value)| {
        let mut same = pairs.iter().filter(|(n, _)| *n == name);
        matches!((same.next(), same.next()), (Some((_, v)), None) if *v == value)
    })
}

/// Whether a requested route and query fit a pattern: the route segment by segment, and
/// every query pair the pattern pins.
pub fn image_allows(pattern: &str, route: &str, query: Option<&str>) -> bool {
    let (pattern, pins) = split_pins(pattern);
    image_matches(pattern, route) && pins_hold(pins, query)
}

/// A query string an image request may carry: values views commonly pass for sizing
/// and cache-busting, such as `h=360` or `lastWrite=638…`, or a whole escaped track URI,
/// as a Sonos speaker's `getaa?u=x-file-cifs%3a%2f%2f…` art does (often 300–550 characters).
pub const IMAGE_QUERY_MAX: usize = 1024;
pub fn image_query(query: &str) -> bool {
    query.len() <= IMAGE_QUERY_MAX && query.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.~=&,:%+".contains(&b))
}

/// Request headers the app owns. A package's credential header may not be one of them.
pub const RESERVED_HEADERS: &[&str] = &["host", "cookie", "content-length", "content-type", "connection", "transfer-encoding", "origin", "proxy-authorization", "upgrade"];

fn credential_header_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.len() > 64 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return fail("An auth header name is 1–64 letters, digits or hyphens.");
    }
    if RESERVED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
        return fail(format!("“{name}” can’t carry the credential."));
    }
    Ok(())
}

fn check_auth(auth: &Auth) -> Result<(), String> {
    match auth {
        Auth::Login(login) => {
            route(&login.path, "Sign-in route", false, false)?;
            if login.fields.is_empty() || login.fields.len() > 8 {
                return fail("A sign-in form has 1–8 fields.");
            }
            for (field, value) in &login.fields {
                if field.is_empty() || field.len() > 40 || !field.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) {
                    return fail("Sign-in field names are 1–40 letters, digits, _ . or -.");
                }
                if value.len() > 120 || value.chars().any(char::is_control) {
                    return fail("Sign-in field values are up to 120 characters.");
                }
            }
            if !login.fields.values().any(|v| v.contains("{key}")) {
                return fail("A sign-in form must send the saved key as {key}.");
            }
            if let LoginSession::Token { pointer, header, format } = &login.session {
                if !pointer.starts_with('/') || pointer.len() > 100 {
                    return fail("A session token is a JSON pointer such as /access.");
                }
                credential_header_name(header)?;
                if format.as_ref().is_some_and(|f| f.matches("{token}").count() != 1 || f.len() > 120 || f.chars().any(char::is_control)) {
                    return fail("A session header format holds {token} once.");
                }
            }
        }
        Auth::Header { name, format } => {
            credential_header_name(name)?;
            if let Some(format) = format {
                text(format, "Auth header format", 120)?;
                if format.matches("{key}").count() != 1 || format.matches("{user}").count() > 1 {
                    return fail("An auth header format holds {key} once and {user} at most once.");
                }
            }
        }
        Auth::Headers(headers) => {
            if headers.is_empty() || headers.len() > 4 {
                return fail("auth.headers names 1–4 headers.");
            }
            for (name, value) in headers {
                credential_header_name(name)?;
                text(value, "Auth header value", 120)?;
                if value.matches("{key}").count() + value.matches("{user}").count() != 1 {
                    return fail("Each header in auth.headers carries {user} or {key}, once.");
                }
            }
            if headers.keys().enumerate().any(|(i, a)| headers.keys().skip(i + 1).any(|b| a.eq_ignore_ascii_case(b))) {
                return fail("auth.headers names a header twice.");
            }
            if !headers.values().any(|v| v.contains("{key}")) {
                return fail("auth.headers must send the saved key as {key}.");
            }
        }
        Auth::Pair(pair) => {
            route(&pair.path, "Pairing route", false, false)?;
            credential_header_name(&pair.header)?;
            text(&pair.prompt, "Pairing prompt", 200)?;
            if !pair.key.starts_with('/') || pair.key.len() > 100 {
                return fail("auth.pair.key is a JSON pointer such as /0/success/username.");
            }
            if serde_json::to_string(&pair.body).map_or(true, |b| b.len() > 1000) {
                return fail("A pairing body is up to 1000 characters.");
            }
            if let Some(find) = pair.find.as_ref().filter(|f| !PAIRABLE.contains(&f.as_str())) {
                return fail(format!("auth.pair.find “{find}” must be one of: {}.", PAIRABLE.join(", ")));
            }
        }
        Auth::Query { name } => {
            if name.is_empty() || name.len() > 40 || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)) {
                return fail("An auth query parameter is 1–40 letters, digits, _ . or -.");
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AddressMode {
    /// Requests are relative to the full address, path included.
    #[default]
    Path,
    /// Requests use only the address's origin.
    Origin,
}

/// What a connection speaks.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    /// An `http(s)://` server.
    #[default]
    Http,
    /// An SNMP agent at `host[:port]` (UDP, port 161 by default). Only a connector with
    /// the `snmp` permission reaches it; declarative data, actions, images, media and
    /// streams are HTTP and need an HTTP connection.
    Snmp,
}

impl Protocol {
    fn is_http(&self) -> bool {
        *self == Protocol::Http
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Sources {
    pub min: u8,
    pub max: u8,
    pub auth: Auth,
    #[serde(default, skip_serializing_if = "Protocol::is_http")]
    pub protocol: Protocol,
    #[serde(default)]
    pub address: AddressMode,
    /// Routes the Test button requests, relative to the address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub test: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_label: Option<String>,
    /// Shown above a username field beside the credential. Without it the form asks for
    /// the credential alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username_label: Option<String>,
    /// Products one widget can connect to, each with its own auth, Test routes and labels
    /// (SABnzbd, NZBGet or qBittorrent). A connection stores the type it was made for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<SourceType>,
    /// The connection form's instructions, help link and field texts (see `setup.rs`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<Setup>,
}

/// One kind of server a widget's connection may be. Fields it leaves out come from
/// `sources`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SourceType {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<Auth>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub test: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address_placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username_label: Option<String>,
    /// This type's setup texts, over the widget's one field at a time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup: Option<Setup>,
}

impl Sources {
    /// The type a connection was made for: the named one, else the first. None when the
    /// widget declares no types, or the named one no longer exists in a type list.
    pub fn type_of(&self, id: Option<&str>) -> Option<&SourceType> {
        match id {
            Some(id) => self.types.iter().find(|t| t.id == id).or(self.types.first()),
            None => self.types.first(),
        }
    }
    /// How a connection of that type sends its credential.
    pub fn auth_for(&self, id: Option<&str>) -> Auth {
        self.type_of(id).and_then(|t| t.auth.clone()).unwrap_or_else(|| self.auth.clone())
    }
    /// The routes Test reads for a connection of that type.
    pub fn test_for(&self, id: Option<&str>) -> Vec<String> {
        self.type_of(id).filter(|t| !t.test.is_empty()).map_or_else(|| self.test.clone(), |t| t.test.clone())
    }
}

impl Manifest {
    /// The auth a placement's connection uses; none without sources.
    pub fn auth_for(&self, source_type: Option<&str>) -> Auth {
        self.sources.as_ref().map_or(Auth::None, |s| s.auth_for(source_type))
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DisplayName {
    /// Dot path into the widget's data where the server reports its own name.
    pub server_field: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DataPoll {
    pub id: String,
    pub path: String,
    pub every: u32,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Method {
    Post,
    Put,
    Delete,
}

/// A live route on the connection. `{name}` placeholders in the path or query are filled
/// from the view's arguments, as for actions.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StreamRoute {
    pub id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Transport::is_websocket")]
    pub transport: Transport,
}

/// How a stream reaches the server.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Transport {
    /// A WebSocket, opened as ws/wss. Text and binary frames go both ways.
    #[default]
    Websocket,
    /// A long-running HTTP GET whose body is live audio or video, such as an MPEG-TS or
    /// fragmented MP4 channel. Its body reaches the view as binary chunks; it takes no messages.
    Http,
}

impl Transport {
    fn is_websocket(&self) -> bool {
        *self == Transport::Websocket
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Action {
    pub id: String,
    pub method: Method,
    /// Relative route. `{name}` placeholders are filled from the view's arguments.
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<Value>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Connector {
    pub entry: String,
    /// Origins the connector may reach besides the connection address.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hosts: Vec<String>,
    /// Bytes of key-value storage.
    #[serde(default = "default_storage")]
    pub storage: u32,
    /// Commands the view may send with `Dashledge.command(name, args)`; the connector
    /// answers them with `dashledge.onCommand(name, handler)`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    /// Commands that change what the server does, such as stopping a container. The bridge
    /// forwards them only while the frame is on screen, right after a touch in it or
    /// with keyboard focus in it. Each one must also be in `commands`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touch_commands: Vec<String>,
}
fn default_storage() -> u32 {
    64 * 1024
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Collector {
    pub entry: String,
    /// Files the collector writes that the view may load: `snapshot.js`, `art/*.jpg`.
    pub outputs: Vec<String>,
    /// stdin commands the view may send through the host.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    /// Commands that change what the Mac shows or does, such as starting a VM. The bridge
    /// forwards them only while the frame is on screen, right after a touch in it or
    /// with keyboard focus in it. Each one must also be in `commands`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub touch_commands: Vec<String>,
    /// The collector trusts each connection's saved CA certificate (its setup's `ca`),
    /// so the connection form offers one. Packages without a collector always do, since
    /// Rust makes their requests.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub certificate: bool,
}

/// Where a manifest came from decides what it may declare.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Bundled,
    Installed,
}

/// Highest tier a manifest uses, for the install sheet and the host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Tier {
    View,
    Declarative,
    Connector,
    Collector,
}

impl Manifest {
    /// Whether the package runs on this system, by its `platforms`.
    pub fn supports(&self, os: &str) -> bool {
        supports(self.platforms.as_deref(), os)
    }

    /// Refuses a package that doesn't list this system in `platforms`, or whose
    /// `minAppVersion` is newer than the running app.
    pub fn runs_on(&self, app_version: &str, os: &str) -> Result<(), String> {
        if let Some(platforms) = self.platforms.as_deref().filter(|_| !self.supports(os)) {
            return fail(format!("This widget runs only on {}.", platform_names(platforms)));
        }
        let Some(min) = &self.min_app_version else { return Ok(()) };
        match (semver::Version::parse(min), release_of(app_version)) {
            (Ok(min), Some(app)) if app < min => {
                fail(format!("This widget needs Campo-Deck {min} or later. Update Campo-Deck in About, then install it again."))
            }
            _ => Ok(()),
        }
    }

    pub fn tier(&self) -> Tier {
        if self.collector.is_some() {
            Tier::Collector
        } else if self.connector.is_some() {
            Tier::Connector
        } else if !self.data.is_empty() || !self.actions.is_empty() {
            Tier::Declarative
        } else {
            Tier::View
        }
    }
}

/// The Dashledge release a version is built on: `0.46.0` for a fork's own `0.46.0-name.1`.
/// Semver puts that before 0.46.0, but such a build has everything the release has.
pub fn release_of(version: &str) -> Option<semver::Version> {
    let mut version = semver::Version::parse(version).ok()?;
    version.pre = semver::Prerelease::EMPTY;
    Some(version)
}

fn fail<T>(message: impl Into<String>) -> Result<T, String> {
    Err(message.into())
}

fn text(value: &str, field: &str, max: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.chars().count() > max || value.chars().any(char::is_control) {
        return fail(format!("{field} must be 1–{max} characters."));
    }
    Ok(())
}

fn optional_text(value: &Option<String>, field: &str, max: usize) -> Result<(), String> {
    value.as_deref().map_or(Ok(()), |v| text(v, field, max))
}

fn name(value: &str, field: &str) -> Result<(), String> {
    let mut chars = value.chars();
    if !chars.next().is_some_and(|c| c.is_ascii_lowercase())
        || value.len() > 32
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return fail(format!("{field} “{value}” must start with a lowercase letter and use letters, digits, - or _."));
    }
    Ok(())
}

fn segment(part: &str, glob: bool) -> bool {
    let body = if glob { part.strip_prefix('*').unwrap_or(part) } else { part };
    !part.is_empty()
        && !part.starts_with('.')
        && !part.ends_with('.')
        && !windows_device(part)
        && body.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

/// A name Windows reads as a device, with or without an extension: `nul.js` is `NUL`
/// there. A trailing dot is refused beside it, since Windows drops it (`view.` is `view`).
fn windows_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or("").to_ascii_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || (stem.len() == 4 && (stem.starts_with("com") || stem.starts_with("lpt")) && stem.as_bytes()[3].is_ascii_digit())
}

/// A file inside the package: relative, no `..`, no hidden components.
pub fn package_path(path: &str, field: &str) -> Result<(), String> {
    let parts: Vec<_> = path.split('/').collect();
    if path.len() > 200 || parts.len() > 8 || !parts.iter().all(|p| segment(p, false)) {
        return fail(format!("{field} “{path}” must be a relative path inside the package."));
    }
    Ok(())
}

fn file_with(path: &str, field: &str, extensions: &[&str]) -> Result<(), String> {
    package_path(path, field)?;
    if !extensions.iter().any(|e| path.to_ascii_lowercase().ends_with(e)) {
        return fail(format!("{field} must be a {} file.", extensions.join(" or ")));
    }
    Ok(())
}

/// An output pattern: a package-style path whose last component may start with `*`.
fn output(pattern: &str) -> Result<(), String> {
    let parts: Vec<_> = pattern.split('/').collect();
    let (last, dirs) = parts.split_last().unwrap();
    if pattern.len() > 120
        || parts.len() > 3
        || !dirs.iter().all(|p| segment(p, false))
        || !segment(last, true)
        || last.matches('*').count() > 1
    {
        return fail(format!("Collector output “{pattern}” must be a file or `dir/*.ext` pattern."));
    }
    Ok(())
}

/// A request route relative to the connection address. `{name}` placeholders are
/// allowed only where `placeholders` is true; a query string only in data and Test routes.
fn route(route: &str, field: &str, placeholders: bool, query: bool) -> Result<(), String> {
    let (path, q) = route.split_once('?').unwrap_or((route, ""));
    let path_ok = !path.starts_with('/')
        && !path.contains("//")
        && path.split('/').all(|p| p != ".." && p != ".")
        && path.bytes().all(|b| {
            b.is_ascii_alphanumeric() || b"-_./~".contains(&b) || (placeholders && b"{}".contains(&b))
        });
    let query_ok = q.is_empty()
        || (query && q.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.=&,:%".contains(&b)));
    let braces_ok = !placeholders || placeholder_names(path).is_some();
    if route.len() > 200 || !path_ok || !query_ok || !braces_ok {
        return fail(format!("{field} “{route}” must be a route relative to the connection address."));
    }
    Ok(())
}

/// Names of the `{name}` placeholders in a route, or `None` if the braces are malformed.
pub fn placeholder_names(path: &str) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut rest = path;
    while let Some(open) = rest.find(['{', '}']) {
        if rest.as_bytes()[open] == b'}' {
            return None;
        }
        let after = &rest[open + 1..];
        let close = after.find('}')?;
        let inner = &after[..close];
        if inner.is_empty() || inner.contains('{') || name(inner, "Placeholder").is_err() {
            return None;
        }
        names.push(inner.to_string());
        rest = &after[close + 1..];
    }
    Some(names)
}

/// A host a connector may reach: `https://host[:port]` or `http://host[:port]`, nothing else.
pub fn host_origin(host: &str) -> Result<String, String> {
    let invalid = || format!("Connector host “{host}” must be an origin such as https://api.example.com.");
    let url = url::Url::parse(host).map_err(|_| invalid())?;
    if !matches!(url.scheme(), "https" | "http")
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || host.trim_end_matches('/').len() != url.origin().ascii_serialization().len()
    {
        return Err(invalid());
    }
    Ok(url.origin().ascii_serialization())
}

/// The `links` entry for the origins of the placement's own connections.
pub const LINK_CONNECTION: &str = "connection";
/// The longest URL a view may ask Dashledge to open.
pub const LINK_MAX: usize = 2048;

/// Check one `links` entry and return it normalized: `connection`, an https origin, or
/// `https://*.` and a domain of at least two labels, which allows its subdomains only.
pub fn link_pattern(pattern: &str) -> Result<String, String> {
    if pattern == LINK_CONNECTION {
        return Ok(pattern.into());
    }
    let invalid = || format!("Link “{pattern}” must be an https origin such as https://github.com, https://*.example.com or “connection”.");
    if let Some(domain) = pattern.strip_prefix("https://*.") {
        let domain = domain.trim_end_matches('/').to_ascii_lowercase();
        let labels: Vec<&str> = domain.split('.').collect();
        let label_ok = |l: &&str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
        // A whole top-level domain (`*.com`) or a bare IP-like run of digits is refused.
        if labels.len() < 2 || !labels.iter().all(label_ok) || labels.last().is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit())) {
            return Err(invalid());
        }
        return Ok(format!("https://*.{domain}"));
    }
    if !pattern.starts_with("https://") {
        return Err(invalid());
    }
    let origin = host_origin(pattern).map_err(|_| invalid())?;
    let host = origin.trim_start_matches("https://").rsplit_once(':').map_or(&origin["https://".len()..], |(h, _)| h);
    if !host.bytes().all(|b| b.is_ascii_alphanumeric() || b"-.[]:".contains(&b)) {
        return Err(invalid());
    }
    Ok(origin)
}

/// The longest page address a web view opens: a text setting holds at most 1024 characters.
pub const PAGE_ADDRESS_MAX: usize = 1024;

/// Whether `host` is one of the names the app itself answers on, such as `tauri.localhost`
/// (the app's own pages on Windows) or `ipc.localhost`. A web page never loads one, so it
/// can't reach Dashledge's own pages or IPC. Plain `localhost` is the user's own server.
fn app_host(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host.ends_with(".localhost")
}

/// Check the page a web view opens (`webview` permission): an http or https address of at
/// most `PAGE_ADDRESS_MAX` characters, with a host, no user name or password (a sign-in
/// belongs in the page), and not one of the app's own hosts. Returns it normalized.
pub fn page_address(address: &str) -> Result<String, &'static str> {
    let address = address.trim();
    if address.is_empty() {
        return Err("Type the address of the page to show.");
    }
    if address.len() > PAGE_ADDRESS_MAX || address.chars().any(|c| c.is_control() || c == ' ') {
        return Err("That address is too long or has spaces in it.");
    }
    // A bare host or host/path means the web, as a browser's address bar would read it.
    let full = if address.contains("://") { address.to_string() } else { format!("https://{address}") };
    let parsed = url::Url::parse(&full).map_err(|_| "That isn’t a web address.")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Only http and https pages can be shown.");
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err("Leave the user name and password out of the address, and sign in on the page instead.");
    }
    let Some(host) = parsed.host_str() else { return Err("That address has no host.") };
    if host.is_empty() || app_host(host) {
        return Err("That address can’t be shown.");
    }
    let normalized = parsed.to_string();
    if normalized.len() > PAGE_ADDRESS_MAX {
        return Err("That address is too long or has spaces in it.");
    }
    Ok(normalized)
}

/// Whether a web view may go to `url`, as the page navigates, follows a link or opens a
/// window: http and https pages (not the app's own hosts), and a page's own `about:blank`
/// and `blob:` documents. Files, `data:` pages and every other scheme are refused.
pub fn page_navigation_allowed(url: &str) -> bool {
    if url.len() > 8192 {
        return false;
    }
    let Ok(parsed) = url::Url::parse(url) else { return false };
    match parsed.scheme() {
        "http" | "https" => parsed.host_str().is_some_and(|host| !host.is_empty() && !app_host(host)),
        "about" => matches!(parsed.path(), "blank" | "srcdoc"),
        // A blob: URL carries the origin that made it: only a web page's own.
        "blob" => url::Url::parse(parsed.path()).is_ok_and(|inner| matches!(inner.scheme(), "http" | "https")
            && inner.host_str().is_some_and(|host| !app_host(host))),
        _ => false,
    }
}

/// Whether a view may open `url`: https (or a connection's own `http://` origin), no
/// user name or password, at most `LINK_MAX` long, and on an origin `patterns` allow.
/// `connections` are the origins of the placement's connections.
pub fn link_allowed(patterns: &[String], connections: &[String], url: &str) -> bool {
    if url.len() > LINK_MAX || url.bytes().any(|b| b.is_ascii_control() || b == b' ') {
        return false;
    }
    let Ok(parsed) = url::Url::parse(url) else { return false };
    if !matches!(parsed.scheme(), "https" | "http") || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    let Some(host) = parsed.host_str() else { return false };
    let origin = parsed.origin().ascii_serialization();
    patterns.iter().any(|pattern| {
        if pattern == LINK_CONNECTION {
            return connections.iter().any(|c| *c == origin);
        }
        if parsed.scheme() != "https" {
            return false;
        }
        match pattern.strip_prefix("https://*.") {
            Some(domain) => parsed.port().is_none() && host.len() > domain.len() + 1
                && host.ends_with(domain) && host.as_bytes()[host.len() - domain.len() - 1] == b'.',
            None => *pattern == origin,
        }
    })
}

fn unique_text(items: &[String], field: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for item in items {
        if !seen.insert(item) {
            return fail(format!("{field} “{item}” is declared twice."));
        }
    }
    Ok(())
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>, field: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for id in ids {
        name(id, field)?;
        if !seen.insert(id) {
            return fail(format!("{field} “{id}” is declared twice."));
        }
    }
    Ok(())
}

/// Parse and check a manifest. `Installed` packages may not declare a collector and
/// must use a `plugin.` ID; `Bundled` ones are the app's own widgets.
pub fn validate(raw: &Value, origin: Origin) -> Result<Manifest, String> {
    if raw.get("apiVersion").and_then(Value::as_u64) != Some(API_VERSION) {
        return fail("This widget.json is not an API version 2 package.");
    }
    let mut manifest: Manifest =
        serde_json::from_value(raw.clone()).map_err(|e| format!("Invalid widget.json: {e}"))?;

    match origin {
        Origin::Installed => {
            let rest = manifest.id.strip_prefix("plugin.").unwrap_or("");
            if rest.is_empty()
                || rest.len() > 72
                || !rest.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b))
            {
                return fail("A package ID must begin with plugin. and use lowercase letters, digits, - or .");
            }
            if manifest.collector.is_some() {
                return fail("Installed packages can’t run a collector. Use a connector, which runs sandboxed.");
            }
            if !manifest.page {
                return fail("Only bundled widgets get a page of their own, so `page` applies to them only.");
            }
            if manifest.permissions.contains(&Permission::Reminders) {
                return fail("Only bundled widgets can read Reminders.");
            }
        }
        Origin::Bundled => name(&manifest.id, "Bundled widget ID")?,
    }
    text(&manifest.title, "Title", 64)?;
    manifest.title = manifest.title.trim().to_string();
    optional_text(&manifest.description, "Description", 240)?;
    optional_text(&manifest.version, "Version", 32)?;
    optional_text(&manifest.category, "Category", 40)?;
    if let Some(min) = &manifest.min_app_version {
        if semver::Version::parse(min).is_err() {
            return fail("minAppVersion must be a version such as 0.9.0.");
        }
    }
    if let Some(platforms) = &manifest.platforms {
        let unique: HashSet<_> = platforms.iter().collect();
        if platforms.is_empty() || unique.len() != platforms.len() {
            return fail("platforms needs at least one of macos, windows and linux, each listed once.");
        }
    }
    if let Some(homepage) = &manifest.homepage {
        let ok = homepage.len() <= 200
            && url::Url::parse(homepage).is_ok_and(|u| u.scheme() == "https" && u.host_str().is_some() && u.username().is_empty() && u.password().is_none());
        if !ok {
            return fail("homepage must be an https URL of up to 200 characters.");
        }
    }
    optional_text(&manifest.license, "License", 64)?;
    file_with(&manifest.icon, "Icon", &[".png", ".svg"])?;
    file_with(&manifest.view.entry, "View entry", &[".html"])?;

    if let Some(sources) = &manifest.sources {
        if sources.min > sources.max || sources.max == 0 || sources.max > 20 {
            return fail("Sources need 0 ≤ min ≤ max and 1 ≤ max ≤ 20.");
        }
        if sources.test.len() > 8 {
            return fail("Declare at most 8 Test routes.");
        }
        check_auth(&sources.auth)?;
        for test in &sources.test {
            route(test, "Test route", false, true)?;
        }
        optional_text(&sources.address_label, "Address label", 40)?;
        optional_text(&sources.address_placeholder, "Address placeholder", 120)?;
        optional_text(&sources.credential_label, "Credential label", 40)?;
        optional_text(&sources.username_label, "Username label", 40)?;
        if sources.types.len() > 12 {
            return fail("Declare at most 12 connection types.");
        }
        unique(sources.types.iter().map(|t| t.id.as_str()), "Connection type ID")?;
        for kind in &sources.types {
            name(&kind.id, "Connection type ID")?;
            text(&kind.label, "Connection type label", 40)?;
            if let Some(auth) = &kind.auth {
                check_auth(auth)?;
            }
            if kind.test.len() > 8 {
                return fail("Declare at most 8 Test routes.");
            }
            for test in &kind.test {
                route(test, "Test route", false, true)?;
            }
            optional_text(&kind.address_label, "Address label", 40)?;
            optional_text(&kind.address_placeholder, "Address placeholder", 120)?;
            optional_text(&kind.credential_label, "Credential label", 40)?;
            optional_text(&kind.username_label, "Username label", 40)?;
        }
        crate::setup::check(sources)?;
        let auths: Vec<Auth> = std::iter::once(sources.auth.clone()).chain(sources.types.iter().filter_map(|t| t.auth.clone())).collect();
        let snmp = sources.protocol == Protocol::Snmp;
        if auths.iter().any(|a| a.is_snmp() != snmp) {
            return fail(if snmp {
                "SNMP connections use the snmp-community or snmp-usm auth."
            } else {
                "snmp-community and snmp-usm need \"protocol\": \"snmp\" in sources."
            });
        }
        if snmp && (!sources.test.is_empty() || sources.types.iter().any(|t| !t.test.is_empty())) {
            return fail("SNMP connections are tested by reading the device's system group; leave out test routes.");
        }
    }
    if let Some(display) = &manifest.display_name {
        let parts: Vec<_> = display.server_field.split('.').collect();
        if parts.len() > 6
            || !parts.iter().all(|p| {
                !p.is_empty() && p.len() <= 64 && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            })
        {
            return fail("displayName.serverField must be a dot path such as system.hostname.");
        }
    }

    check_leap(&manifest)?;
    let needs_connection = !manifest.data.is_empty() || !manifest.actions.is_empty();
    if needs_connection && manifest.sources.as_ref().is_none_or(|s| s.max == 0) {
        return fail("Data and actions need a connection: declare sources.");
    }
    if manifest.data.len() > 16 || manifest.actions.len() > 16 {
        return fail("Declare at most 16 data polls and 16 actions.");
    }
    unique(manifest.data.iter().map(|d| d.id.as_str()), "Data ID")?;
    for poll in &manifest.data {
        route(&poll.path, "Data route", false, true)?;
        if !(2..=3600).contains(&poll.every) {
            return fail(format!("Data “{}” must poll every 2–3600 seconds.", poll.id));
        }
    }
    unique(manifest.actions.iter().map(|a| a.id.as_str()), "Action ID")?;
    for action in &manifest.actions {
        route(&action.path, "Action route", true, false)?;
        if let Some(body) = &action.body {
            if !body.is_object() || body.to_string().len() > 4096 {
                return fail(format!("Action “{}” body must be a JSON object up to 4 KiB.", action.id));
            }
        }
    }

    if manifest.connector.is_some() && manifest.collector.is_some() {
        return fail("Declare a connector or a collector, not both.");
    }
    if let Some(connector) = &mut manifest.connector {
        file_with(&connector.entry, "Connector entry", &[".js"])?;
        if connector.hosts.len() > MAX_CONNECTOR_HOSTS {
            return fail(format!("A connector may declare at most {MAX_CONNECTOR_HOSTS} hosts."));
        }
        connector.hosts = connector.hosts.iter().map(|h| host_origin(h)).collect::<Result<_, _>>()?;
        let mut seen = HashSet::new();
        if let Some(host) = connector.hosts.iter().find(|h| !seen.insert(h.as_str())) {
            return fail(format!("Connector host “{host}” is declared twice."));
        }
        if connector.storage > 1024 * 1024 {
            return fail("Connector storage is limited to 1 MiB.");
        }
        if connector.commands.len() > 16 {
            return fail("A connector may declare at most 16 commands.");
        }
        unique(connector.commands.iter().map(String::as_str), "Connector command")?;
        for command in &connector.commands {
            name(command, "Connector command")?;
            // The bridge's own command names stay the bridge's.
            if ["action", "image", "model"].contains(&command.as_str()) {
                return fail(format!("“{command}” is reserved; choose another command name."));
            }
        }
        unique(connector.touch_commands.iter().map(String::as_str), "Connector touch command")?;
        if let Some(stray) = connector.touch_commands.iter().find(|c| !connector.commands.contains(c)) {
            return fail(format!("Connector touch command “{stray}” must also be in `commands`."));
        }
    }
    let mut granted = HashSet::new();
    for permission in &manifest.permissions {
        if !granted.insert(*permission) {
            return fail("A permission is declared twice.");
        }
    }
    if granted.contains(&Permission::Stream) != !manifest.streams.is_empty() {
        return fail("Declare the stream permission together with at least one stream.");
    }
    if manifest.streams.len() > 8 {
        return fail("Declare at most 8 streams.");
    }
    if !manifest.streams.is_empty() && manifest.sources.is_none() {
        return fail("Streams open on the connection, so they need sources.");
    }
    unique(manifest.streams.iter().map(|s| s.id.as_str()), "Stream ID")?;
    for stream in &manifest.streams {
        name(&stream.id, "Stream ID")?;
        let (path, query) = stream.path.split_once('?').unwrap_or((&stream.path, ""));
        route(path, "Stream route", true, false)?;
        if !query.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_.=&,:%{}".contains(&b)) || placeholder_names(query).is_none() {
            return fail(format!("Stream route “{}” has an invalid query.", stream.path));
        }
    }
    let snmp_sources = manifest.sources.as_ref().is_some_and(|s| s.protocol == Protocol::Snmp);
    if granted.contains(&Permission::Snmp) != manifest.snmp.is_some() {
        return fail("Declare the snmp permission together with snmp.oids.");
    }
    if let Some(snmp) = &manifest.snmp {
        if !snmp_sources {
            return fail("snmp.oids are read from SNMP connections: declare sources with \"protocol\": \"snmp\".");
        }
        if manifest.connector.is_none() {
            return fail("SNMP is read by a connector: declare one.");
        }
        crate::snmp::check_subtrees(&snmp.oids)?;
    }
    if snmp_sources {
        if !granted.contains(&Permission::Snmp) {
            return fail("SNMP connections need the snmp permission and snmp.oids.");
        }
        let under_connection = manifest.images.iter().chain(&manifest.media).any(|p| split_origin(p).is_none());
        if needs_connection || under_connection || !manifest.streams.is_empty() {
            return fail("Data, actions, streams and images or media under the connection are HTTP; an SNMP connection's values reach the view through the connector.");
        }
    }
    check_discover(&manifest)?;
    check_music_services(&manifest, &granted)?;
    let hosts = manifest.connector.as_ref().map(|c| c.hosts.clone()).unwrap_or_default();
    for (permission, list, what) in [(Permission::Images, &manifest.images, "image"), (Permission::Media, &manifest.media, "media")] {
        // Media routes serve both clips (`media`) and streamed long-form audio (`audio`).
        let wanted = granted.contains(&permission) || (permission == Permission::Media && granted.contains(&Permission::Audio));
        if wanted != !list.is_empty() {
            return fail(format!("Declare the {} permission together with at least one {what} route.", if what == "image" { "images" } else { "media (or audio)" }).replace("media (or audio) permission", "media permission (or audio)"));
        }
        if list.len() > 16 {
            return fail(format!("Declare at most 16 {what} routes."));
        }
        let title = if what == "image" { "Image" } else { "Media" };
        for pattern in list {
            match split_origin(pattern) {
                Some((origin, path)) => {
                    if !hosts.iter().any(|h| h == origin) {
                        return fail(format!("{title} route “{pattern}” must be on a host the connector declares."));
                    }
                    image_pattern(path)?;
                }
                // A discovering widget's relative routes are on its devices.
                None if manifest.sources.is_none() && manifest.discover.is_none() => return fail(format!("{title} routes under the connection need sources.")),
                None => image_pattern(pattern)?,
            }
        }
    }
    if granted.contains(&Permission::Links) != !manifest.links.is_empty() {
        return fail("Declare the links permission together with at least one link.");
    }
    if manifest.links.len() > 8 {
        return fail("Declare at most 8 links.");
    }
    manifest.links = manifest.links.iter().map(|l| link_pattern(l)).collect::<Result<_, _>>()?;
    unique_text(&manifest.links, "Link")?;
    if manifest.links.iter().any(|l| l == LINK_CONNECTION) && manifest.sources.is_none() {
        return fail("The connection link opens the placement's own server, so it needs sources.");
    }
    if granted.contains(&Permission::Webview) != manifest.webview.is_some() {
        return fail("Declare the webview permission together with webview.address.");
    }
    if let Some(webview) = &manifest.webview {
        let Some(setting) = manifest.settings.iter().find(|s| s.id == webview.address) else {
            return fail("webview.address must name one of the package’s settings.");
        };
        if setting.kind != SettingKind::Text || setting.dynamic {
            return fail("webview.address must name a text setting.");
        }
        if let Some(Value::String(default)) = &setting.default {
            if !default.trim().is_empty() && page_address(default).is_err() {
                return fail("The web page setting’s default must be an http or https address.");
            }
        }
    }
    if granted.contains(&Permission::Settings) != !manifest.settings.is_empty() {
        return fail("Declare the settings permission together with at least one setting.");
    }
    if granted.contains(&Permission::SettingsChoices) != manifest.settings.iter().any(|s| s.dynamic) {
        return fail("Declare the settings.choices permission together with at least one dynamic setting.");
    }
    if manifest.settings.len() > 16 {
        return fail("Declare at most 16 settings.");
    }
    unique(manifest.settings.iter().map(|s| s.id.as_str()), "Setting ID")?;
    for index in 0..manifest.settings.len() {
        let (before, rest) = manifest.settings.split_at_mut(index);
        let setting = &mut rest[0];
        if let Some(target) = &setting.for_setting {
            if !before.iter().any(|s| &s.id == target && matches!(s.kind, SettingKind::Choice | SettingKind::Multi)) {
                return fail(format!("Setting “{}” must name an earlier choice or multi setting in `for`.", setting.id));
            }
        }
        normalize_setting(setting)?;
    }
    if let Some(collector) = &manifest.collector {
        file_with(&collector.entry, "Collector entry", &[".mjs", ".js"])?;
        if collector.outputs.is_empty() || collector.outputs.len() > 12 {
            return fail("A collector must declare 1–12 outputs.");
        }
        for pattern in &collector.outputs {
            output(pattern)?;
        }
        unique(collector.commands.iter().map(String::as_str), "Collector command")?;
        // These names are the bridge's own messages, so a collector can't take them.
        if let Some(reserved) = collector.commands.iter().find(|c| c.as_str() == "action") {
            return fail(format!("Collector command “{reserved}” is reserved."));
        }
        unique(collector.touch_commands.iter().map(String::as_str), "Touch command")?;
        if let Some(stray) = collector.touch_commands.iter().find(|c| !collector.commands.contains(c)) {
            return fail(format!("Touch command “{stray}” must also be in `commands`."));
        }
    }
    Ok(manifest)
}

/// Check one setting against its type and fill in its default.
fn normalize_setting(setting: &mut Setting) -> Result<(), String> {
    let id = setting.id.clone();
    text(&setting.label, &format!("Setting “{id}” label"), 48)?;
    setting.label = setting.label.trim().to_string();
    optional_text(&setting.help, &format!("Setting “{id}” help"), 160)?;
    let numeric = setting.min.is_some() || setting.max.is_some() || setting.step.is_some();
    if setting.kind != SettingKind::Number && numeric {
        return fail(format!("Setting “{id}”: min, max and step apply to number settings."));
    }
    if !matches!(setting.kind, SettingKind::Text | SettingKind::Names | SettingKind::Groups) && setting.max_length.is_some() {
        return fail(format!("Setting “{id}”: maxLength applies to text, names and groups settings."));
    }
    let listed = matches!(setting.kind, SettingKind::Choice | SettingKind::Multi);
    if !listed && !setting.options.is_empty() {
        return fail(format!("Setting “{id}”: options apply to choice and multi settings."));
    }
    if (setting.kind == SettingKind::Groups) != (setting.dynamic && !listed) {
        return fail(format!("Setting “{id}”: only choice, multi and groups settings can be dynamic, and groups settings always are."));
    }
    if setting.dynamic && !setting.options.is_empty() {
        return fail(format!("Setting “{id}”: a dynamic setting gets its options from the view, not from options."));
    }
    if setting.ordered && setting.kind != SettingKind::Multi {
        return fail(format!("Setting “{id}”: only multi settings can be ordered."));
    }
    if (setting.kind == SettingKind::Names) != setting.for_setting.is_some() {
        return fail(format!("Setting “{id}”: names settings, and only they, declare `for`."));
    }
    let wrong = || fail(format!("Setting “{id}” has a default that doesn’t fit its type."));
    match setting.kind {
        SettingKind::Text => {
            let limit = setting.max_length.unwrap_or(256);
            if !(1..=1024).contains(&limit) {
                return fail(format!("Setting “{id}”: maxLength must be 1–1024."));
            }
            setting.max_length = Some(limit);
            match setting.default.get_or_insert(Value::String(String::new())) {
                Value::String(v) if v.chars().count() <= limit as usize && !v.chars().any(char::is_control) => {}
                _ => return wrong(),
            }
        }
        SettingKind::Number => {
            let finite = |v: Option<f64>| v.is_none_or(f64::is_finite);
            if !finite(setting.min) || !finite(setting.max) || !finite(setting.step) {
                return fail(format!("Setting “{id}”: min, max and step must be numbers."));
            }
            if setting.min.zip(setting.max).is_some_and(|(min, max)| min > max) || setting.step.is_some_and(|s| s <= 0.0) {
                return fail(format!("Setting “{id}” needs min ≤ max and a positive step."));
            }
            let fallback = setting.min.unwrap_or(0.0).max(f64::MIN).min(setting.max.unwrap_or(f64::MAX));
            let value = setting.default.get_or_insert(serde_json::json!(fallback)).as_f64();
            if !value.is_some_and(|v| setting.min.is_none_or(|m| v >= m) && setting.max.is_none_or(|m| v <= m)) {
                return wrong();
            }
        }
        SettingKind::Toggle => {
            if !setting.default.get_or_insert(Value::Bool(false)).is_boolean() {
                return wrong();
            }
        }
        SettingKind::Choice if setting.dynamic => {
            // Nothing chosen yet is "", and the view decides what that shows.
            match setting.default.get_or_insert(Value::String(String::new())) {
                Value::String(v) if v.is_empty() || choice_value(v) => {}
                _ => return wrong(),
            }
        }
        SettingKind::Choice => {
            let values = static_options(setting)?;
            let first = Value::String(setting.options[0].value.clone());
            if !setting.default.get_or_insert(first).as_str().is_some_and(|v| values.contains(v)) {
                return wrong();
            }
        }
        SettingKind::Multi => {
            let values = if setting.dynamic { HashSet::new() } else { static_options(setting)? };
            let dynamic = setting.dynamic;
            let Some(list) = setting.default.get_or_insert(serde_json::json!(["*"])).as_array() else { return wrong() };
            let mut seen = HashSet::new();
            let every = list.len() == 1 && list[0] == "*";
            if list.len() > MAX_CHOICES
                || (!every
                    && !list.iter().all(|v| {
                        v.as_str().is_some_and(|v| {
                            (if dynamic { choice_value(v) } else { values.contains(v) }) && seen.insert(v.to_string())
                        })
                    }))
            {
                return wrong();
            }
        }
        SettingKind::Names => {
            let limit = setting.max_length.unwrap_or(48);
            if !(1..=128).contains(&limit) {
                return fail(format!("Setting “{id}”: maxLength must be 1–128."));
            }
            setting.max_length = Some(limit);
            let Some(names) = setting.default.get_or_insert(serde_json::json!({})).as_object() else { return wrong() };
            if names.len() > MAX_CHOICES
                || !names.iter().all(|(k, v)| {
                    choice_value(k)
                        && v.as_str().is_some_and(|v| v.chars().count() <= limit as usize && !v.chars().any(char::is_control))
                })
            {
                return wrong();
            }
        }
        SettingKind::Groups => {
            let limit = setting.max_length.unwrap_or(48);
            if !(1..=128).contains(&limit) {
                return fail(format!("Setting “{id}”: maxLength must be 1–128."));
            }
            setting.max_length = Some(limit);
            let Some(groups) = setting.default.get_or_insert(serde_json::json!([])).as_array() else { return wrong() };
            if !groups_fit(groups, limit as usize) {
                return wrong();
            }
        }
    }
    Ok(())
}

/// A groups value: at most `MAX_GROUPS` objects with exactly a `name` (no control
/// characters, at most `limit` characters) and `items`, at most `MAX_CHOICES` distinct
/// choice values in order.
pub fn groups_fit(groups: &[Value], limit: usize) -> bool {
    groups.len() <= MAX_GROUPS
        && groups.iter().all(|group| {
            let Some(group) = group.as_object() else { return false };
            let name = group.get("name").and_then(Value::as_str);
            let items = group.get("items").and_then(Value::as_array);
            let mut seen = HashSet::new();
            group.len() == 2
                && name.is_some_and(|n| n.chars().count() <= limit && !n.chars().any(char::is_control))
                && items.is_some_and(|items| {
                    items.len() <= MAX_CHOICES
                        && items.iter().all(|v| v.as_str().is_some_and(|v| choice_value(v) && seen.insert(v.to_string())))
                })
        })
}

/// Check a choice or multi setting's listed options; returns their values.
fn static_options(setting: &mut Setting) -> Result<HashSet<String>, String> {
    let id = setting.id.clone();
    if !(2..=24).contains(&setting.options.len()) {
        return fail(format!("Setting “{id}” needs 2–24 options."));
    }
    let mut values = HashSet::new();
    for option in &mut setting.options {
        text(&option.value, &format!("Setting “{id}” option value"), 64)?;
        text(&option.label, &format!("Setting “{id}” option label"), 48)?;
        option.label = option.label.trim().to_string();
        if option.value == "*" || !values.insert(option.value.clone()) {
            return fail(format!("Setting “{id}” lists an option twice or uses the reserved value *."));
        }
    }
    Ok(values)
}

/// Does `file`, requested by a view, match one of a collector's output patterns?
pub fn matches_output(patterns: &[String], file: &str) -> bool {
    patterns.iter().any(|pattern| {
        let (p_dir, p_name) = pattern.rsplit_once('/').map_or(("", pattern.as_str()), |(d, n)| (d, n));
        let (f_dir, f_name) = file.rsplit_once('/').map_or(("", file), |(d, n)| (d, n));
        p_dir == f_dir
            && match p_name.strip_prefix('*') {
                Some(suffix) => {
                    f_name.len() > suffix.len() && f_name.ends_with(suffix) && segment(f_name, false)
                }
                None => p_name == f_name,
            }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn installed() -> Value {
        json!({
            "apiVersion": 2, "id": "plugin.home-status", "title": "Home status",
            "icon": "icon.png", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 1, "auth": "bearer", "test": ["api/status"]},
            "data": [{"id": "status", "path": "api/status?verbose=1", "every": 10}],
            "actions": [{"id": "toggle", "method": "POST", "path": "api/entities/{entity}/toggle", "body": {"source": "dashledge"}}],
            "connector": {"entry": "connector.js", "hosts": ["https://api.example.com"]}
        })
    }
    #[test]
    fn listing_fields_are_checked_and_min_app_version_is_enforced() {
        let mut raw = installed();
        raw["minAppVersion"] = json!("0.9.0");
        raw["homepage"] = json!("https://example.com/home-status");
        raw["license"] = json!("MIT");
        raw["version"] = json!("1.0");
        let manifest = validate(&raw, Origin::Installed).expect("a free-form version and listing fields are valid");
        assert!(manifest.runs_on("0.9.0", "macos").is_ok() && manifest.runs_on("1.2.3", "linux").is_ok());
        assert!(manifest.runs_on("0.8.1", "macos").unwrap_err().contains("0.9.0"));
        assert!(manifest.runs_on("0.9.0-fork.1", "macos").is_ok(), "a fork's own build of 0.9.0 has all of it");
        assert!(manifest.runs_on("0.8.1-fork.9", "macos").is_err());
        assert!(validate(&installed(), Origin::Installed).unwrap().runs_on("0.1.0", "windows").is_ok());
        for (field, value) in [
            ("minAppVersion", "0.9"),
            ("homepage", "http://example.com"),
            ("homepage", "https://user:pw@example.com"),
            ("homepage", "example.com"),
            ("license", ""),
        ] {
            let mut raw = installed();
            raw[field] = json!(value);
            assert!(validate(&raw, Origin::Installed).is_err(), "{field} = {value} must be refused");
        }
    }

    #[test]
    fn platforms_limit_where_a_package_runs() {
        let manifest = validate(&installed(), Origin::Installed).unwrap();
        assert!(manifest.platforms.is_none(), "no list means every system");
        assert!(["macos", "windows", "linux"].iter().all(|os| manifest.runs_on("1.0.0", os).is_ok()));

        let mut raw = installed();
        raw["platforms"] = json!(["macos"]);
        let mac = validate(&raw, Origin::Installed).unwrap();
        assert!(mac.supports("macos") && !mac.supports("linux") && !mac.supports("windows"));
        assert!(mac.runs_on("1.0.0", "macos").is_ok());
        assert_eq!(mac.runs_on("1.0.0", "linux").unwrap_err(), "This widget runs only on macOS.");
        assert!(!mac.supports("freebsd"), "a system Campo-Deck doesn't know isn't in any list");
        assert_eq!(serde_json::to_value(&mac).unwrap()["platforms"], json!(["macos"]));

        raw["platforms"] = json!(["macos", "linux"]);
        let two = validate(&raw, Origin::Installed).unwrap();
        assert_eq!(two.runs_on("1.0.0", "windows").unwrap_err(), "This widget runs only on macOS and Linux.");
        assert_eq!(platform_names(&[Platform::Macos, Platform::Windows, Platform::Linux]), "macOS, Windows and Linux");

        // Wrong platform wins over an old app: updating Dashledge wouldn't help.
        raw["minAppVersion"] = json!("9.0.0");
        let newer = validate(&raw, Origin::Installed).unwrap();
        assert!(newer.runs_on("1.0.0", "windows").unwrap_err().contains("only on"));
        assert!(newer.runs_on("1.0.0", "linux").unwrap_err().contains("9.0.0"));

        for bad in [json!([]), json!(["macos", "macos"]), json!(["darwin"]), json!(["MacOS"]), json!("macos")] {
            let mut raw = installed();
            raw["platforms"] = bad.clone();
            assert!(validate(&raw, Origin::Installed).is_err(), "platforms = {bad} must be refused");
        }
    }

    fn bundled() -> Value {
        json!({
            "apiVersion": 2, "id": "emby", "title": "Emby", "icon": "icon.svg",
            "view": {"entry": "view/index.html", "viewport": "native"},
            "sources": {"min": 1, "max": 1, "auth": "emby-token", "address": "path", "test": ["Sessions"]},
            "displayName": {"serverField": "info.ServerName"},
            "collector": {"entry": "collector/capture.mjs", "outputs": ["snapshot.js", "art/*.jpg"]}
        })
    }
    fn with(mut base: Value, pointer: &str, value: Value) -> Value {
        *base.pointer_mut(pointer).unwrap() = value;
        base
    }

    #[test]
    fn accepts_each_tier_and_reports_it() {
        let m = validate(&installed(), Origin::Installed).unwrap();
        assert_eq!(m.tier(), Tier::Connector);
        assert_eq!(m.connector.unwrap().storage, 64 * 1024);
        let b = validate(&bundled(), Origin::Bundled).unwrap();
        assert_eq!(b.tier(), Tier::Collector);
        // A collector says whether it trusts a connection's CA certificate; most don't.
        assert!(!b.collector.as_ref().unwrap().certificate);
        assert!(serde_json::to_value(&b).unwrap()["collector"].get("certificate").is_none());
        let trusting = |value: Value| {
            let mut m = bundled();
            m["collector"]["certificate"] = value;
            validate(&m, Origin::Bundled)
        };
        assert!(trusting(json!(true)).unwrap().collector.unwrap().certificate);
        assert!(trusting(json!("yes")).is_err());
        let mut declarative = installed();
        declarative.as_object_mut().unwrap().remove("connector");
        assert_eq!(validate(&declarative, Origin::Installed).unwrap().tier(), Tier::Declarative);
        let view_only = json!({"apiVersion": 2, "id": "plugin.clock", "title": "Clock", "icon": "i.svg", "view": {"entry": "index.html"}});
        assert_eq!(validate(&view_only, Origin::Installed).unwrap().tier(), Tier::View);
    }

    #[test]
    fn lutron_leap_needs_a_connector_and_refuses_http_routes() {
        let leap = |extra: Value| {
            let mut raw = json!({
                "apiVersion": 2, "id": "plugin.lights", "title": "Lights", "icon": "icon.png", "view": {"entry": "index.html"},
                "connector": {"entry": "connector.js", "commands": ["setLevel"]}, "sources": {"min": 1, "max": 1, "auth": "lutron-leap"}
            });
            for (k, v) in extra.as_object().unwrap() {
                if v.is_null() { raw.as_object_mut().unwrap().remove(k); } else { raw[k] = v.clone(); }
            }
            validate(&raw, Origin::Installed)
        };
        let m = leap(json!({})).unwrap();
        assert_eq!(m.sources.as_ref().unwrap().auth, Auth::LutronLeap);
        assert_eq!(serde_json::to_value(&Auth::LutronLeap).unwrap(), json!("lutron-leap"));
        assert!(leap(json!({"connector": null})).unwrap_err().contains("needs a connector"));
        assert!(leap(json!({"sources": {"min": 1, "max": 1, "auth": "lutron-leap", "test": ["ping"]}})).unwrap_err().contains("Test"));
        assert!(leap(json!({"sources": {"min": 1, "max": 1, "auth": "lutron-leap",
            "types": [{"id": "ra3", "label": "RA3", "test": ["ping"]}]}})).unwrap_err().contains("Test"));
        assert!(leap(json!({"sources": {"min": 1, "max": 1, "auth": "lutron-leap",
            "types": [{"id": "hue", "label": "Hue", "auth": "bearer"}]}})).unwrap_err().contains("every connection type"));
        for (field, value) in [
            ("data", json!([{"id": "s", "path": "status", "every": 10}])),
            ("actions", json!([{"id": "on", "method": "POST", "path": "on"}])),
            ("images", json!(["art/*.png"])),
            ("media", json!(["clips/*.mp4"])),
            ("streams", json!([{"id": "live", "path": "ws"}])),
        ] {
            let mut extra = json!({field: value});
            let permission = match field { "images" => Some("images"), "media" => Some("media"), "streams" => Some("stream"), _ => None };
            if let Some(p) = permission { extra["permissions"] = json!([p]); }
            let error = leap(extra).unwrap_err();
            assert!(error.contains("lutron-leap") && error.contains(field), "{field}: {error}");
        }
    }

    #[test]
    fn installed_packages_cannot_run_a_collector_or_take_a_bundled_id() {
        let mut p = bundled();
        p["id"] = json!("plugin.emby-clone");
        assert!(validate(&p, Origin::Installed).unwrap_err().contains("can’t run a collector"));
        assert!(validate(&bundled(), Origin::Installed).is_err());
        assert!(validate(&installed(), Origin::Bundled).is_err(), "bundled IDs have no plugin. prefix");
    }

    #[test]
    fn rejects_wrong_versions_unknown_fields_and_bad_text() {
        assert!(validate(&with(installed(), "/apiVersion", json!(1)), Origin::Installed).is_err());
        let mut extra = installed();
        extra["script"] = json!("alert(1)");
        assert!(validate(&extra, Origin::Installed).is_err());
        assert!(validate(&with(installed(), "/title", json!("  ")), Origin::Installed).is_err());
        assert!(validate(&with(installed(), "/title", json!("x".repeat(65))), Origin::Installed).is_err());
    }

    #[test]
    fn auth_takes_a_named_style_a_header_or_a_query_parameter() {
        let auth = |value: Value| validate(&with(installed(), "/sources/auth", value), Origin::Installed).map(|m| m.sources.unwrap().auth);
        assert_eq!(auth(json!("basic")).unwrap(), Auth::Basic);
        assert_eq!(auth(json!({"header": "X-Api-Key"})).unwrap(), Auth::Header { name: "X-Api-Key".into(), format: None });
        assert_eq!(auth(json!({"header": "Authorization", "format": "MediaBrowser Token=\"{key}\""})).unwrap(),
            Auth::Header { name: "Authorization".into(), format: Some("MediaBrowser Token=\"{key}\"".into()) });
        assert_eq!(auth(json!({"query": "apikey"})).unwrap(), Auth::Query { name: "apikey".into() });
        for bad in [json!("token"), json!({"header": "Cookie"}), json!({"header": "X Api"}), json!({"header": "X-Key", "format": "no key"}),
                    json!({"header": "X-Key", "format": "{key}{key}"}), json!({"query": "api key"}), json!({"query": "k", "header": "X"}), json!({"cookie": "sid"})] {
            assert!(auth(bad.clone()).is_err(), "{bad}");
        }
        // Serialized back the way widget.json spells it, for the settings window.
        assert_eq!(serde_json::to_value(Auth::Query { name: "apikey".into() }).unwrap(), json!({"query": "apikey"}));
        assert_eq!(serde_json::to_value(Auth::EmbyToken).unwrap(), json!("emby-token"));
    }

    fn web_page(extra: Value) -> Value {
        let mut raw = json!({
            "apiVersion": 2, "id": "plugin.dashledge.webpage", "title": "Web page", "icon": "icon.svg",
            "view": {"entry": "index.html"}, "permissions": ["settings", "webview"],
            "settings": [{"id": "url", "label": "Address", "type": "text", "maxLength": 1024}],
            "webview": {"address": "url"}
        });
        for (key, value) in extra.as_object().unwrap() {
            raw[key] = value.clone();
        }
        raw
    }

    #[test]
    fn a_web_view_names_a_text_setting_and_needs_the_permission() {
        let m = validate(&web_page(json!({})), Origin::Installed).unwrap();
        assert_eq!(m.webview, Some(Webview { address: "url".into() }));
        assert!(validate(&web_page(json!({"permissions": ["settings"]})), Origin::Installed).unwrap_err().contains("webview permission"));
        assert!(validate(&web_page(json!({"webview": null})), Origin::Installed).unwrap_err().contains("webview permission"));
        assert!(validate(&web_page(json!({"webview": {"address": "nope"}})), Origin::Installed).unwrap_err().contains("name one of"));
        let toggle = json!({"settings": [{"id": "url", "label": "Address", "type": "toggle"}]});
        assert!(validate(&web_page(toggle), Origin::Installed).unwrap_err().contains("text setting"));
        assert!(validate(&web_page(json!({"webview": {"address": "url", "page": "x"}})), Origin::Installed).is_err());
        let bad_default = json!({"settings": [{"id": "url", "label": "Address", "type": "text", "default": "file:///etc/passwd"}]});
        assert!(validate(&web_page(bad_default), Origin::Installed).unwrap_err().contains("default"));
        let good_default = json!({"settings": [{"id": "url", "label": "Address", "type": "text", "default": "https://example.com/d"}]});
        assert!(validate(&web_page(good_default), Origin::Installed).is_ok());
    }

    #[test]
    fn page_addresses_are_web_pages_without_credentials() {
        assert_eq!(page_address("https://grafana.lan/d/abc?kiosk&refresh=30s").unwrap(), "https://grafana.lan/d/abc?kiosk&refresh=30s");
        assert_eq!(page_address("  http://192.168.1.8:3000/  ").unwrap(), "http://192.168.1.8:3000/");
        assert_eq!(page_address("http://localhost:8123").unwrap(), "http://localhost:8123/");
        // A bare host means https, as an address bar reads it.
        assert_eq!(page_address("status.example.com/x").unwrap(), "https://status.example.com/x");
        for bad in ["", "   ", "file:///etc/passwd", "javascript:alert(1)", "data:text/html,hi", "tauri://localhost/index.html",
            "ftp://example.com", "https://user:pw@example.com", "https://user@example.com", "http://tauri.localhost/edge.html",
            "http://ipc.localhost/cmd", "http://TAURI.LOCALHOST./", "https://exa mple.com", "https://example.com/a\nb"] {
            assert!(page_address(bad).is_err(), "{bad} should be refused");
        }
        assert!(page_address(&format!("https://example.com/{}", "a".repeat(PAGE_ADDRESS_MAX))).is_err());
    }

    #[test]
    fn a_page_navigates_only_to_web_pages() {
        for ok in ["https://example.com/", "http://10.0.0.2:3000/x", "about:blank", "about:srcdoc", "blob:https://example.com/0b6c-11"] {
            assert!(page_navigation_allowed(ok), "{ok} should be allowed");
        }
        for bad in ["file:///Users", "tauri://localhost/", "ipc://localhost/x", "data:text/html,hi", "javascript:alert(1)",
            "http://tauri.localhost/", "https://asset.localhost/x", "about:config", "blob:tauri://localhost/1", "blob:null/1",
            "dashledge-audio://x", "x-apple-systempreferences:", "mailto:a@b.c", "not a url"] {
            assert!(!page_navigation_allowed(bad), "{bad} should be refused");
        }
    }

    #[test]
    fn links_need_the_permission_and_are_https_origins() {
        let mut p = installed();
        p["permissions"] = json!(["links"]);
        p["links"] = json!(["https://GitHub.com/", "https://*.Atlassian.net", "connection"]);
        let m = validate(&p, Origin::Installed).unwrap();
        assert_eq!(m.links, ["https://github.com", "https://*.atlassian.net", "connection"]);
        let mut missing = p.clone();
        missing["permissions"] = json!([]);
        assert!(validate(&missing, Origin::Installed).is_err(), "links without the permission");
        let mut empty = p.clone();
        empty["links"] = json!([]);
        assert!(validate(&empty, Origin::Installed).is_err(), "the permission without links");
        for bad in ["http://github.com", "javascript:alert(1)", "https://github.com/login", "https://u:p@github.com", "https://*.com",
                    "https://*.", "https://*.-x.com", "https://gi*thub.com", "https://*.10.0.0.1", "github.com", "file:///etc", "connections"] {
            let mut q = p.clone();
            q["links"] = json!([bad]);
            assert!(validate(&q, Origin::Installed).is_err(), "{bad}");
        }
        let mut twice = p.clone();
        twice["links"] = json!(["https://github.com", "https://github.com/"]);
        assert!(validate(&twice, Origin::Installed).is_err(), "a link declared twice");
        let mut many = p.clone();
        many["links"] = json!((0..9).map(|i| format!("https://h{i}.example.com")).collect::<Vec<_>>());
        assert!(validate(&many, Origin::Installed).is_err(), "more than 8 links");
        let mut sourceless = p.clone();
        sourceless.as_object_mut().unwrap().remove("sources");
        sourceless.as_object_mut().unwrap().remove("data");
        sourceless.as_object_mut().unwrap().remove("actions");
        sourceless["links"] = json!(["connection"]);
        assert!(validate(&sourceless, Origin::Installed).is_err(), "connection links need sources");
    }

    #[test]
    fn a_link_opens_only_on_an_allowed_origin() {
        let patterns = ["https://github.com".to_string(), "https://*.atlassian.net".into(), "connection".into()];
        let connections = ["http://192.168.1.7".to_string()];
        let ok = |url: &str| link_allowed(&patterns, &connections, url);
        assert!(ok("https://github.com/dgruhin-hrizn/dashledge/pull/1"));
        assert!(ok("https://GITHUB.com/a?b=c#d"));
        assert!(ok("https://team.atlassian.net/browse/ABC-1"));
        assert!(ok("https://a.b.atlassian.net/"));
        assert!(ok("http://192.168.1.7/admin/"), "a connection's own origin, even http");
        for bad in ["http://github.com/", "https://github.com.evil.com/", "https://evilgithub.com/", "https://atlassian.net/",
                    "https://evilatlassian.net/", "https://team.atlassian.net:8443/", "https://user:pw@github.com/", "https://github.com:444/",
                    "javascript:alert(1)", "file:///etc/passwd", "data:text/html,hi", "https://192.168.1.7/", "http://192.168.1.7:81/",
                    "https://github.com/a b", "https://github.com/\n", "github.com/x", ""] {
            assert!(!ok(bad), "{bad}");
        }
        assert!(!ok(&format!("https://github.com/{}", "a".repeat(LINK_MAX))), "too long");
        assert!(!link_allowed(&patterns[..2], &connections, "http://192.168.1.7/"), "no connection entry, no server link");
    }

    #[test]
    fn image_routes_need_the_permission_and_stay_on_declared_hosts() {
        let mut p = installed();
        p["permissions"] = json!(["images"]);
        p["images"] = json!(["api/v3/mediacover/*/poster-*.jpg", "https://api.example.com/t/p/*/*"]);
        let m = validate(&p, Origin::Installed).unwrap();
        assert_eq!(m.images.len(), 2);
        let mut missing = p.clone();
        missing["permissions"] = json!([]);
        assert!(validate(&missing, Origin::Installed).is_err(), "images need the permission");
        for bad in ["../secret.png", "/api/x.jpg", "api//x.jpg", "https://elsewhere.example/x.jpg", "api/{id}.jpg",
                    "api/x.jpg?", "api/x.jpg?h", "api/x.jpg?h=", "api/x.jpg?h=*", "api/x.jpg?h=%2F", "api/x.jpg?a=1&a=2",
                    "api/x.jpg?a=1&b=2&c=3&d=4&e=5", "api/x.jpg?c%6Dd=x"] {
            let mut q = p.clone();
            q["images"] = json!([bad]);
            assert!(validate(&q, Origin::Installed).is_err(), "{bad}");
        }
        assert!(image_matches("api/v3/mediacover/*/poster-*.jpg", "api/v3/mediacover/12/poster-250.jpg"));
        assert!(!image_matches("api/v3/mediacover/*/poster-*.jpg", "api/v3/mediacover/12/fanart.jpg"));
        assert!(!image_matches("api/*/latest.jpg", "api/a/b/latest.jpg"), "* stays within a segment");
        assert!(!image_matches("api/*/latest.jpg", "api/../latest.jpg"));
        // Percent-escapes in a requested path: names such as `TA&M`, `AVE M` or `José`.
        for ok in ["ncaaf/TA%26M/TEX/thumb.png", "ncaaf/AVE%20M/W%26m/thumb.png", "ncaam/Jos%C3%A9/a/thumb.png"] {
            assert!(image_matches("*/*/*/thumb.png", ok), "{ok}");
        }
        // Never an escape that decodes to a separator, dot, percent or control character,
        // or a broken one, so a decoding server can't route elsewhere.
        for bad in ["a/..%2Fsecret/b/thumb.png", "a/%2e%2e/b/thumb.png", "a/%2E/b/thumb.png", "a/x%5Cy/b/thumb.png",
                    "a/x%252F/b/thumb.png", "a/x%00/b/thumb.png", "a/x%0A/b/thumb.png", "a/x%7F/b/thumb.png",
                    "a/x%2/b/thumb.png", "a/x%G1/b/thumb.png", "a/x%/b/thumb.png", "a/x&y/b/thumb.png", "a/x y/b/thumb.png",
                    "a/x%C0%AF/b/thumb.png", "a/%C0%AE%C0%AE/b/thumb.png", "a/x%E0%80%AF/b/thumb.png", "a/x%C3/b/thumb.png"] {
            assert!(!image_matches("*/*/*/thumb.png", bad), "{bad}");
        }
        let mut escaped = p.clone();
        escaped["images"] = json!(["api/%26/*.jpg"]);
        assert!(validate(&escaped, Origin::Installed).is_err(), "patterns stay unescaped; * matches escapes");
        assert_eq!(split_origin("https://api.example.com/t/p/*"), Some(("https://api.example.com", "t/p/*")));
        assert!(image_query("h=360&bbox=1") && !image_query("x=<script>"));
        let art = format!("u={}&v=2175", "x-file-cifs%3a%2f%2fNAS%2fMusic%2f".repeat(20));
        assert!(art.len() > 600 && image_query(&art), "an escaped track URI fits");
        assert!(!image_query(&"a".repeat(IMAGE_QUERY_MAX + 1)));
        assert!(!image_query("u=Album%20(2007)"), "parentheses must be escaped");
    }

    #[test]
    fn image_patterns_may_pin_query_pairs() {
        // Tautulli serves posters only from its API, `api/v2?cmd=pms_image_proxy&…`: pinning
        // `cmd` keeps an image grant from reaching any other API command.
        let mut p = installed();
        p["permissions"] = json!(["images"]);
        p["images"] = json!(["api/v2?cmd=pms_image_proxy", "https://api.example.com/t/*?size=w500&lang=en"]);
        p["connector"] = json!({"entry": "connector.js", "hosts": ["https://api.example.com"]});
        assert!(validate(&p, Origin::Installed).is_ok());
        let pin = "api/v2?cmd=pms_image_proxy";
        assert!(image_allows(pin, "api/v2", Some("cmd=pms_image_proxy&rating_key=153037&width=300&height=450&fallback=poster")));
        assert!(image_allows(pin, "api/v2", Some("width=300&cmd=pms_image_proxy")), "pins in any order");
        for bad in [None, Some(""), Some("cmd=delete_history&row_ids=1"), Some("cmd=pms_image_proxy&cmd=restart"),
                    Some("cmd=restart&cmd=pms_image_proxy"), Some("c%6Dd=restart&cmd=pms_image_proxy"), Some("cmd+=restart&cmd=pms_image_proxy"),
                    Some("CMD=restart"), Some("cmd=pms_image_proxyX"), Some("=x&cmd=pms_image_proxy")] {
            assert!(!image_allows(pin, "api/v2", bad), "{bad:?}");
        }
        assert!(!image_allows(pin, "api/v3", Some("cmd=pms_image_proxy")), "the route still has to match");
        assert!(image_allows("api/*.jpg", "api/x.jpg", Some("c%6Dd=anything")), "a pattern without pins allows any query");
        let two = "t/*?size=w500&lang=en";
        assert!(image_allows(two, "t/a", Some("lang=en&size=w500&v=2")));
        assert!(!image_allows(two, "t/a", Some("size=w500")), "every pin");
        assert_eq!(split_pins(pin), ("api/v2", Some("cmd=pms_image_proxy")));
    }

    #[test]
    fn media_routes_need_the_permission_and_stay_on_declared_hosts() {
        let mut p = installed();
        p["permissions"] = json!(["media"]);
        p["media"] = json!(["api/clips/*.mp4", "https://api.example.com/v/*/*.mp4"]);
        let m = validate(&p, Origin::Installed).unwrap();
        assert_eq!(m.media.len(), 2);
        assert!(m.images.is_empty(), "media and images are separate lists");
        let mut missing = p.clone();
        missing["permissions"] = json!([]);
        assert!(validate(&missing, Origin::Installed).unwrap_err().contains("media permission"));
        let mut empty = p.clone();
        empty["media"] = json!([]);
        assert!(validate(&empty, Origin::Installed).is_err(), "the permission needs a route");
        for bad in ["../clip.mp4", "/api/x.mp4", "https://elsewhere.example/x.mp4", "api/{id}.mp4", "api/%26/*.mp4"] {
            let mut q = p.clone();
            q["media"] = json!([bad]);
            assert!(validate(&q, Origin::Installed).is_err(), "{bad}");
        }
        let keyless = json!({"apiVersion": 2, "id": "plugin.clips", "title": "Clips", "icon": "i.png", "view": {"entry": "index.html"},
            "permissions": ["media"], "connector": {"entry": "c.js", "hosts": ["https://cdn.example.com"]}});
        let mut ok = keyless.clone();
        ok["media"] = json!(["https://cdn.example.com/*/*.mp4"]);
        assert!(validate(&ok, Origin::Installed).is_ok(), "a plugin without a connection plays from its hosts");
        let mut no_sources = keyless.clone();
        no_sources["media"] = json!(["api/clips/*.mp4"]);
        assert!(validate(&no_sources, Origin::Installed).unwrap_err().contains("need sources"));
        let mut too_many = p.clone();
        too_many["media"] = json!((0..17).map(|i| format!("api/{i}/*.mp4")).collect::<Vec<_>>());
        assert!(validate(&too_many, Origin::Installed).is_err());
    }

    #[test]
    fn audio_streams_from_the_media_routes() {
        let mut p = installed();
        p["permissions"] = json!(["audio"]);
        p["media"] = json!(["api/items/*/file/*"]);
        let m = validate(&p, Origin::Installed).unwrap();
        assert_eq!(m.permissions, [Permission::Audio]);
        let mut both = p.clone();
        both["permissions"] = json!(["audio", "media"]);
        assert!(validate(&both, Origin::Installed).is_ok(), "clips and long-form audio share the routes");
        let mut no_routes = p.clone();
        no_routes["media"] = json!([]);
        assert!(validate(&no_routes, Origin::Installed).unwrap_err().contains("media route"), "audio needs somewhere to stream from");
        let mut elsewhere = p.clone();
        elsewhere["media"] = json!(["https://elsewhere.example/a.mp3"]);
        assert!(validate(&elsewhere, Origin::Installed).is_err(), "only the connection or a declared host");
    }

    #[test]
    fn streams_need_the_permission_a_connection_and_relative_routes() {
        let mut p = installed();
        p["permissions"] = json!(["stream"]);
        p["streams"] = json!([{"id": "live", "path": "live/mse/api/ws?src={camera}"}, {"id": "events", "path": "ws"}]);
        assert_eq!(validate(&p, Origin::Installed).unwrap().streams.len(), 2);
        let mut missing = p.clone();
        missing["permissions"] = json!([]);
        assert!(validate(&missing, Origin::Installed).is_err());
        for bad in [json!([{"id": "a", "path": "../ws"}]), json!([{"id": "a", "path": "wss://other/ws"}]), json!([{"id": "a", "path": "ws?src={x"}]),
                    json!([{"id": "Live", "path": "ws"}]), json!([{"id": "a", "path": "ws"}, {"id": "a", "path": "ws2"}])] {
            let mut q = p.clone();
            q["streams"] = bad.clone();
            assert!(validate(&q, Origin::Installed).is_err(), "{bad}");
        }
        let mut no_sources = p.clone();
        no_sources.as_object_mut().unwrap().remove("sources");
        no_sources.as_object_mut().unwrap().remove("data");
        no_sources.as_object_mut().unwrap().remove("actions");
        assert!(validate(&no_sources, Origin::Installed).is_err());
    }

    #[test]
    fn a_stream_may_be_a_live_http_body() {
        let mut p = installed();
        p["permissions"] = json!(["stream"]);
        p["streams"] = json!([{"id": "tv", "path": "proxy/ts/stream/{channel}?output_format=fmp4&skip_redirect=true", "transport": "http"},
                              {"id": "events", "path": "ws", "transport": "websocket"}, {"id": "camera", "path": "ws2"}]);
        let streams = validate(&p, Origin::Installed).unwrap().streams;
        assert_eq!(streams.iter().map(|s| s.transport).collect::<Vec<_>>(), [Transport::Http, Transport::Websocket, Transport::Websocket]);
        // WebSocket is the default, and stays out of a written manifest so older apps still read it.
        assert_eq!(serde_json::to_value(&streams[1]).unwrap(), json!({"id": "events", "path": "ws"}));
        assert_eq!(serde_json::to_value(&streams[0]).unwrap()["transport"], "http");
        p["streams"] = json!([{"id": "tv", "path": "live", "transport": "hls"}]);
        assert!(validate(&p, Origin::Installed).is_err(), "only websocket and http");
    }

    #[test]
    fn connection_types_bring_their_own_auth_and_test_routes() {
        let mut p = installed();
        p["sources"]["types"] = json!([
            {"id": "sabnzbd", "label": "SABnzbd", "auth": {"query": "apikey"}, "test": ["api?mode=queue&output=json&limit=1"]},
            {"id": "nzbget", "label": "NZBGet", "auth": "basic", "usernameLabel": "Username"},
            {"id": "plain", "label": "Plain"}
        ]);
        let m = validate(&p, Origin::Installed).unwrap();
        let s = m.sources.as_ref().unwrap();
        assert_eq!(s.auth_for(Some("sabnzbd")), Auth::Query { name: "apikey".into() });
        assert_eq!(s.auth_for(Some("nzbget")), Auth::Basic);
        assert_eq!(s.auth_for(Some("plain")), Auth::Bearer, "a type without auth uses the widget's");
        assert_eq!(s.auth_for(None), Auth::Query { name: "apikey".into() }, "no type means the first");
        assert_eq!(s.auth_for(Some("removed")), Auth::Query { name: "apikey".into() });
        assert_eq!(s.test_for(Some("sabnzbd")), vec!["api?mode=queue&output=json&limit=1"]);
        assert_eq!(s.test_for(Some("nzbget")), vec!["api/status"], "a type without Test routes uses the widget's");
        assert_eq!(m.auth_for(Some("nzbget")), Auth::Basic);
        for bad in [json!([{"id": "A", "label": "A"}]), json!([{"id": "a", "label": ""}]), json!([{"id": "a", "label": "A"}, {"id": "a", "label": "B"}]),
                    json!([{"id": "a", "label": "A", "auth": {"header": "Cookie"}}]), json!([{"id": "a", "label": "A", "extra": 1}])] {
            let mut q = p.clone();
            q["sources"]["types"] = bad.clone();
            assert!(validate(&q, Origin::Installed).is_err(), "{bad}");
        }
        assert_eq!(validate(&installed(), Origin::Installed).unwrap().auth_for(Some("x")), Auth::Bearer, "without types the widget's auth");
    }

    #[test]
    fn a_sign_in_form_posts_the_saved_values_and_keeps_its_session() {
        let auth = |value: Value| validate(&with(installed(), "/sources/auth", value), Origin::Installed).map(|m| m.sources.unwrap().auth);
        let qbit = json!({"login": {"path": "api/v2/auth/login", "fields": {"username": "{user}", "password": "{key}"}, "session": "cookie"}});
        let Auth::Login(login) = auth(qbit.clone()).unwrap() else { panic!("login") };
        assert_eq!((login.body, login.session), (LoginBody::Form, LoginSession::Cookie));
        let jwt = json!({"login": {"path": "api/accounts/token/", "body": "json", "fields": {"username": "{user}", "password": "{key}"},
            "session": {"token": "/access", "format": "Bearer {token}"}}});
        assert!(matches!(auth(jwt.clone()).unwrap(), Auth::Login(Login { session: LoginSession::Token { ref header, .. }, .. }) if header == "Authorization"));
        assert_eq!(serde_json::to_value(auth(jwt).unwrap()).unwrap()["login"]["session"]["token"], "/access");
        for bad in [
            json!({"login": {"path": "/login", "fields": {"p": "{key}"}, "session": "cookie"}}),
            json!({"login": {"path": "login", "fields": {"u": "{user}"}, "session": "cookie"}}),
            json!({"login": {"path": "login", "fields": {"p": "{key}"}, "session": "jar"}}),
            json!({"login": {"path": "login", "fields": {"p": "{key}"}, "session": {"token": "access"}}}),
            json!({"login": {"path": "login", "fields": {"p": "{key}"}, "session": {"token": "/a", "header": "Cookie"}}}),
            json!({"login": {"path": "login", "fields": {"p": "{key}"}, "session": "cookie", "extra": true}}),
        ] {
            assert!(auth(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn several_headers_a_pairing_and_a_part_of_the_mac_are_checked() {
        let auth = |value: Value| validate(&with(installed(), "/sources/auth", value), Origin::Installed).map(|m| m.sources.unwrap());
        let pair = json!({"pair": {"path": "api", "body": {"devicetype": "x", "generateclientkey": true}, "key": "/0/success/username", "header": "hue-application-key", "prompt": "Press it.", "find": "_hue._tcp"}});
        let two = json!({"headers": {"X-Key-Id": "{user}", "X-Secret": "Key {key}"}});
        for (good, pairing, asks) in [(pair.clone(), Some("button"), (false, false)), (two.clone(), None, (true, true)), (json!({"mac": "keys"}), None, (false, false))] {
            let sources = auth(good.clone()).unwrap();
            assert_eq!(serde_json::to_value(&sources.auth).unwrap(), good);
            let form = sources.form(None);
            assert_eq!((form.pairing.as_deref(), (form.username.is_some(), form.credential.is_some())), (pairing, asks), "{good}");
        }
        for (at, bad) in [("path", json!("/api")), ("path", json!("https://x/")), ("header", json!("Cookie")), ("key", json!("username")), ("find", json!("_ssh._tcp")), ("prompt", json!("")), ("extra", json!(1))] {
            let mut p = pair.clone();
            p["pair"][at] = bad.clone();
            assert!(auth(p).is_err(), "{at}: {bad}");
        }
        for bad in [json!({}), json!({"X-A": "{user}"}), json!({"X-A": "{key}{user}"}), json!({"X-A": "fixed", "X-B": "{key}"}), json!({"Host": "{key}"}), json!({"X-A": "{key}", "x-a": "{user}"})] {
            assert!(auth(json!({"headers": bad.clone()})).is_err(), "{bad}");
        }
        assert!(auth(json!({"mac": "files"})).is_err());
    }

    #[test]
    fn connector_commands_are_plain_names_and_not_the_bridges_own() {
        let commands = |list: Value| {
            let mut p = installed();
            p["connector"]["commands"] = list;
            validate(&p, Origin::Installed)
        };
        assert_eq!(commands(json!(["load-model", "pause"])).unwrap().connector.unwrap().commands, vec!["load-model", "pause"]);
        for bad in [json!(["image"]), json!(["Pause"]), json!(["a", "a"]), json!(["settings.open"])] {
            assert!(commands(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn connector_touch_commands_must_be_declared_commands() {
        let touch = |commands: Value, gated: Value| {
            let mut p = installed();
            p["connector"]["commands"] = commands;
            p["connector"]["touchCommands"] = gated;
            validate(&p, Origin::Installed)
        };
        let ok = touch(json!(["stop", "refresh"]), json!(["stop"])).unwrap();
        assert_eq!(ok.connector.unwrap().touch_commands, vec!["stop"]);
        assert!(touch(json!(["refresh"]), json!(["stop"])).is_err(), "a gated command the view can't send");
        assert!(touch(json!(["stop"]), json!(["stop", "stop"])).is_err(), "listed twice");
        // Serialized for the UI as `touchCommands`, and left out when empty.
        let shown = serde_json::to_value(touch(json!(["stop"]), json!(["stop"])).unwrap()).unwrap();
        assert_eq!(shown["connector"]["touchCommands"], json!(["stop"]));
        let plain = serde_json::to_value(touch(json!(["refresh"]), json!([])).unwrap()).unwrap();
        assert!(plain["connector"].get("touchCommands").is_none());
    }

    #[test]
    fn a_username_label_is_short_plain_text() {
        let labelled = |label: Value| {
            let mut p = installed();
            p["sources"]["usernameLabel"] = label;
            p
        };
        let m = validate(&labelled(json!("Username")), Origin::Installed).unwrap();
        assert_eq!(m.sources.unwrap().username_label.as_deref(), Some("Username"));
        for bad in [json!("x".repeat(41)), json!("User\nname"), json!(7)] {
            assert!(validate(&labelled(bad.clone()), Origin::Installed).is_err(), "{bad}");
        }
    }

    #[test]
    fn package_files_stay_inside_the_package() {
        for bad in ["../index.html", "/index.html", "view/../../x.html", ".hidden/index.html", "a//b.html", "view\\index.html"] {
            assert!(validate(&with(installed(), "/view/entry", json!(bad)), Origin::Installed).is_err(), "{bad}");
        }
        assert!(validate(&with(installed(), "/icon", json!("icon.gif")), Origin::Installed).is_err());
        assert!(validate(&with(bundled(), "/collector/outputs", json!(["../snapshot.js"])), Origin::Bundled).is_err());
        assert!(validate(&with(bundled(), "/collector/outputs", json!(["art/**.jpg"])), Origin::Bundled).is_err());
    }

    #[test]
    fn connector_hosts_must_be_bare_origins() {
        for bad in ["ftp://example.com", "https://user:pw@example.com", "https://example.com/api", "https://example.com?x=1", "example.com", "file:///etc"] {
            let p = with(installed(), "/connector/hosts", json!([bad]));
            assert!(validate(&p, Origin::Installed).is_err(), "{bad}");
        }
        let p = with(installed(), "/connector/hosts", json!(["https://API.example.com:8443/", "http://10.0.0.2"]));
        assert_eq!(validate(&p, Origin::Installed).unwrap().connector.unwrap().hosts,
            vec!["https://api.example.com:8443", "http://10.0.0.2"]);
    }

    #[test]
    fn connector_hosts_are_capped_and_unique() {
        let many: Vec<String> = (0..MAX_CONNECTOR_HOSTS).map(|i| format!("https://status{i}.example.com")).collect();
        assert!(validate(&with(installed(), "/connector/hosts", json!(many)), Origin::Installed).is_ok(), "48 hosts fit");
        let mut over = many.clone();
        over.push("https://one-more.example.com".into());
        let err = validate(&with(installed(), "/connector/hosts", json!(over)), Origin::Installed).unwrap_err();
        assert!(err.contains("at most 48 hosts"), "{err}");
        // The same origin twice, even spelled differently, is one grant listed twice.
        let twice = json!(["https://status.example.com", "https://STATUS.example.com/"]);
        assert!(validate(&with(installed(), "/connector/hosts", twice), Origin::Installed).is_err());
    }

    #[test]
    fn routes_are_relative_and_placeholders_only_in_actions() {
        for bad in ["/api/status", "https://evil.example/x", "api/../admin", "api//x"] {
            assert!(validate(&with(installed(), "/data/0/path", json!(bad)), Origin::Installed).is_err(), "{bad}");
        }
        assert!(validate(&with(installed(), "/data/0/path", json!("api/{entity}")), Origin::Installed).is_err());
        assert!(validate(&with(installed(), "/actions/0/path", json!("api/{entity")), Origin::Installed).is_err());
        assert!(validate(&with(installed(), "/actions/0/path", json!("api/x?y=1")), Origin::Installed).is_err());
        assert_eq!(placeholder_names("api/{entity}/x/{state}").unwrap(), ["entity", "state"]);
    }

    #[test]
    fn data_and_actions_need_a_connection_and_unique_ids() {
        let mut p = installed();
        p.as_object_mut().unwrap().remove("sources");
        assert!(validate(&p, Origin::Installed).unwrap_err().contains("need a connection"));
        let p = with(installed(), "/data", json!([{"id": "a", "path": "x", "every": 5}, {"id": "a", "path": "y", "every": 5}]));
        assert!(validate(&p, Origin::Installed).unwrap_err().contains("twice"));
        assert!(validate(&with(installed(), "/data/0/every", json!(1)), Origin::Installed).is_err());
        assert!(validate(&with(installed(), "/actions/0/body", json!([1])), Origin::Installed).is_err());
    }

    #[test]
    fn collector_outputs_match_files_and_patterns_only() {
        let outputs = vec!["snapshot.js".to_string(), "art/*.jpg".to_string()];
        assert!(matches_output(&outputs, "snapshot.js"));
        assert!(matches_output(&outputs, "art/123-abc.jpg"));
        for no in ["art/.jpg", "art/x.png", "previews/x.jpg", "art/sub/x.jpg", "model-actions.json", "art/../x.jpg"] {
            assert!(!matches_output(&outputs, no), "{no}");
        }
    }

    fn view_only(extra: Value) -> Value {
        let mut raw = json!({"apiVersion": 2, "id": "plugin.caps", "title": "Caps", "icon": "icon.svg", "view": {"entry": "index.html"}});
        for (key, value) in extra.as_object().unwrap() {
            raw[key] = value.clone();
        }
        raw
    }

    #[test]
    fn a_view_may_follow_the_dashledge_theme() {
        let themed = validate(&view_only(json!({"view": {"entry": "index.html", "theme": true}})), Origin::Installed).unwrap();
        assert_eq!(themed.view.theme, Theme::both());
        assert_eq!(serde_json::to_value(&themed).unwrap()["view"]["theme"], json!(true));
        let plain = validate(&view_only(json!({})), Origin::Installed).unwrap();
        assert!(plain.view.theme.is_none());
        assert!(serde_json::to_value(&plain).unwrap()["view"].get("theme").is_none());
        let off = validate(&view_only(json!({"view": {"entry": "index.html", "theme": false}})), Origin::Installed).unwrap();
        assert!(off.view.theme.is_none());
        assert!(serde_json::to_value(&off).unwrap()["view"].get("theme").is_none());
        assert!(validate(&view_only(json!({"view": {"entry": "index.html", "theme": "yes"}})), Origin::Installed).is_err());
    }

    #[test]
    fn a_view_may_follow_only_some_theme_colours() {
        let theme = |value: Value| validate(&view_only(json!({"view": {"entry": "index.html", "theme": value}})), Origin::Installed);
        let accent = theme(json!(["accent"])).unwrap();
        assert!(accent.view.theme.has(ThemeColor::Accent));
        assert!(!accent.view.theme.has(ThemeColor::Text));
        assert_eq!(serde_json::to_value(&accent).unwrap()["view"]["theme"], json!(["accent"]));
        let text = theme(json!(["text"])).unwrap();
        assert_eq!(text.view.theme.colors(), &[ThemeColor::Text]);
        let both = theme(json!(["text", "accent"])).unwrap();
        assert_eq!(both.view.theme, Theme::both());
        assert_eq!(serde_json::to_value(&both).unwrap()["view"]["theme"], json!(true), "both colours write back as true");
        for bad in [json!([]), json!(["accent", "accent"]), json!(["primary"]), json!(["Accent"]), json!([true]), json!({"accent": true}), json!(1)] {
            assert!(theme(bad.clone()).is_err(), "{bad}");
        }
    }

    #[test]
    fn capability_fixture_validates_with_defaults_filled() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/capabilities-package/widget.json");
        let raw: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let manifest = validate(&raw, Origin::Installed).unwrap();
        assert_eq!(manifest.permissions, [Permission::Settings, Permission::Keyboard, Permission::Ui, Permission::MacMetrics]);
        let metric = manifest.settings.iter().find(|s| s.id == "metric").unwrap();
        assert_eq!(metric.default, Some(json!("cpu")));
        let label = manifest.settings.iter().find(|s| s.id == "label").unwrap();
        assert_eq!(label.max_length, Some(40));
        let json = serde_json::to_value(&manifest).unwrap();
        assert_eq!(json["permissions"], json!(["settings", "keyboard", "ui", "mac.metrics"]));
    }

    #[test]
    fn installed_widgets_may_speak() {
        let manifest = validate(&view_only(json!({"permissions": ["speech"]})), Origin::Installed).unwrap();
        assert_eq!(manifest.permissions, [Permission::Speech]);
    }

    #[test]
    fn rejects_unknown_or_repeated_permissions() {
        assert!(validate(&view_only(json!({"permissions": ["camera"]})), Origin::Installed).is_err());
        assert!(validate(&view_only(json!({"permissions": ["keyboard", "keyboard"]})), Origin::Installed).is_err());
        assert!(validate(&view_only(json!({"permissions": ["keyboard", "ui"]})), Origin::Installed).is_ok());
    }

    #[test]
    fn only_bundled_widgets_read_reminders() {
        let raw = view_only(json!({"permissions": ["reminders"]}));
        assert!(validate(&raw, Origin::Installed).unwrap_err().contains("Only bundled widgets can read Reminders"));
        let mut bundled = raw.clone();
        bundled["id"] = json!("reminders");
        assert_eq!(validate(&bundled, Origin::Bundled).unwrap().permissions, [Permission::Reminders]);
    }

    #[test]
    fn settings_and_their_permission_come_together() {
        let setting = json!([{"id": "unit", "label": "Unit", "type": "toggle"}]);
        assert!(validate(&view_only(json!({"settings": setting})), Origin::Installed).is_err());
        assert!(validate(&view_only(json!({"permissions": ["settings"]})), Origin::Installed).is_err());
        let ok = validate(&view_only(json!({"permissions": ["settings"], "settings": setting})), Origin::Installed).unwrap();
        assert_eq!(ok.settings[0].default, Some(json!(false)));
    }

    #[test]
    fn setting_defaults_must_fit_their_type() {
        let check = |setting: Value| validate(&view_only(json!({"permissions": ["settings"], "settings": [setting]})), Origin::Installed);
        assert!(check(json!({"id": "n", "label": "N", "type": "number", "min": 1, "max": 5, "default": 9})).is_err());
        assert!(check(json!({"id": "n", "label": "N", "type": "number", "min": 5, "max": 1})).is_err());
        assert_eq!(check(json!({"id": "n", "label": "N", "type": "number", "min": 2})).unwrap().settings[0].default, Some(json!(2.0)));
        assert!(check(json!({"id": "c", "label": "C", "type": "choice", "options": [{"value": "a", "label": "A"}, {"value": "b", "label": "B"}], "default": "z"})).is_err());
        assert!(check(json!({"id": "c", "label": "C", "type": "choice", "options": [{"value": "a", "label": "A"}]})).is_err());
        assert!(check(json!({"id": "t", "label": "T", "type": "text", "maxLength": 3, "default": "long"})).is_err());
        assert!(check(json!({"id": "t", "label": "T", "type": "toggle", "options": [{"value": "a", "label": "A"}]})).is_err());
        assert!(check(json!({"id": "t", "label": "Bad\u{0007}label", "type": "toggle"})).is_err());
        assert!(check(json!({"id": "Bad", "label": "T", "type": "toggle"})).is_err());
    }

    fn dynamic(settings: Value) -> Result<Manifest, String> {
        validate(&view_only(json!({"permissions": ["settings", "settings.choices"], "settings": settings})), Origin::Installed)
    }

    #[test]
    fn dynamic_settings_need_their_permission_and_no_listed_options() {
        let accounts = json!([{"id": "accounts", "label": "Accounts", "type": "multi", "dynamic": true}]);
        let m = dynamic(accounts.clone()).unwrap();
        assert_eq!(m.settings[0].default, Some(json!(["*"])));
        assert_eq!(serde_json::to_value(&m).unwrap()["permissions"], json!(["settings", "settings.choices"]));
        // The permission and a dynamic setting come together.
        assert!(validate(&view_only(json!({"permissions": ["settings"], "settings": accounts})), Origin::Installed).is_err());
        let fixed = json!([{"id": "unit", "label": "Unit", "type": "toggle"}]);
        assert!(dynamic(fixed).unwrap_err().contains("settings.choices"));
        // Options come from the view, so listing them too is refused.
        assert!(dynamic(json!([{"id": "a", "label": "A", "type": "multi", "dynamic": true,
            "options": [{"value": "x", "label": "X"}, {"value": "y", "label": "Y"}]}])).is_err());
        assert!(dynamic(json!([{"id": "a", "label": "A", "type": "toggle", "dynamic": true}])).is_err());
        let pin = dynamic(json!([{"id": "pin", "label": "Pin", "type": "choice", "dynamic": true}])).unwrap();
        assert_eq!(pin.settings[0].default, Some(json!("")));
    }

    #[test]
    fn only_multi_settings_are_ordered() {
        let ordered = dynamic(json!([{"id": "a", "label": "A", "type": "multi", "dynamic": true, "ordered": true,
            "default": ["github", "page:status.example.com"]}])).unwrap();
        assert!(ordered.settings[0].ordered);
        assert_eq!(serde_json::to_value(&ordered).unwrap()["settings"][0]["ordered"], json!(true));
        let plain = dynamic(json!([{"id": "a", "label": "A", "type": "multi", "dynamic": true}])).unwrap();
        assert!(!plain.settings[0].ordered);
        assert!(serde_json::to_value(&plain).unwrap()["settings"][0].get("ordered").is_none(), "left out when false");
        for kind in ["choice", "text", "toggle"] {
            let mut setting = json!({"id": "a", "label": "A", "type": kind, "ordered": true});
            if kind == "choice" { setting["dynamic"] = json!(true); }
            let list = json!([{"id": "m", "label": "M", "type": "multi", "dynamic": true}, setting]);
            assert!(dynamic(list).unwrap_err().contains("only multi settings can be ordered"), "{kind}");
        }
    }

    #[test]
    fn groups_settings_are_dynamic_named_lists() {
        let groups = |extra: Value| {
            let mut setting = json!({"id": "favorites", "label": "Favorites", "type": "groups", "dynamic": true});
            for (k, v) in extra.as_object().unwrap() { setting[k] = v.clone(); }
            dynamic(json!([setting]))
        };
        let m = groups(json!({})).unwrap();
        assert_eq!(m.settings[0].default, Some(json!([])));
        assert_eq!(m.settings[0].max_length, Some(48));
        assert!(groups(json!({"default": [{"name": "Pinball", "items": ["switch.batman", "area:den"]}, {"name": "", "items": []}]})).is_ok());
        for bad in [json!({}), json!([{"name": "A"}]), json!([{"name": "A", "items": ["x", "x"]}]), json!([{"name": "A", "items": ["*"]}]),
            json!([{"name": "A", "items": [], "extra": 1}]), json!([{"name": "a\u{0007}", "items": []}]), json!([{"name": 3, "items": []}])] {
            assert!(groups(json!({"default": bad})).is_err(), "{bad}");
        }
        let many: Vec<Value> = (0..17).map(|i| json!({"name": format!("G{i}"), "items": []})).collect();
        assert!(groups(json!({"default": many})).is_err(), "at most 16 groups");
        let long: Vec<String> = (0..65).map(|i| format!("v{i}")).collect();
        assert!(groups(json!({"default": [{"name": "A", "items": long}]})).is_err(), "at most 64 items a group");
        assert!(groups(json!({"default": [{"name": "Long name", "items": []}], "maxLength": 4})).is_err());
        assert!(groups(json!({"options": [{"value": "a", "label": "A"}, {"value": "b", "label": "B"}]})).is_err());
        assert!(groups(json!({"ordered": true})).is_err());
        let fixed = json!([{"id": "g", "label": "G", "type": "groups"}]);
        assert!(validate(&view_only(json!({"permissions": ["settings"], "settings": fixed})), Origin::Installed)
            .unwrap_err().contains("groups settings always are"));
    }

    #[test]
    fn multi_and_names_defaults_fit_their_shape() {
        let multi = |default: Value| dynamic(json!([{"id": "a", "label": "A", "type": "multi", "dynamic": true, "default": default}]));
        assert!(multi(json!(["claude:main", "codex:work_2", "front_door"])).is_ok());
        for bad in [json!("claude:main"), json!(["a", "a"]), json!(["*", "a"]), json!(["has space"]), json!([""])] {
            assert!(multi(bad.clone()).is_err(), "{bad}");
        }
        let fixed = json!([{"id": "a", "label": "A", "type": "multi", "default": ["x"],
            "options": [{"value": "x", "label": "X"}, {"value": "y", "label": "Y"}]}]);
        assert!(validate(&view_only(json!({"permissions": ["settings"], "settings": fixed})), Origin::Installed).is_ok());
        let names = |extra: Value| {
            let mut n = json!({"id": "names", "label": "Names", "type": "names", "for": "a"});
            for (k, v) in extra.as_object().unwrap() { n[k] = v.clone(); }
            dynamic(json!([{"id": "a", "label": "A", "type": "multi", "dynamic": true}, n]))
        };
        let ok = names(json!({})).unwrap();
        assert_eq!(ok.settings[1].default, Some(json!({})));
        assert_eq!(ok.settings[1].max_length, Some(48));
        assert_eq!(serde_json::to_value(&ok).unwrap()["settings"][1]["for"], json!("a"));
        assert!(names(json!({"default": {"claude:main": "Work"}})).is_ok());
        assert!(names(json!({"default": {"front_door": "Front door"}})).is_ok());
        assert!(names(json!({"default": {"bad key": "Work"}})).is_err());
        assert!(names(json!({"maxLength": 4, "default": {"a": "Too long"}})).is_err());
        assert!(names(json!({"for": "missing"})).is_err());
        // `for` must point back at a listed setting declared before it.
        assert!(dynamic(json!([{"id": "names", "label": "Names", "type": "names", "for": "a"},
            {"id": "a", "label": "A", "type": "multi", "dynamic": true}])).is_err());
        assert!(dynamic(json!([{"id": "a", "label": "A", "type": "multi", "dynamic": true},
            {"id": "t", "label": "T", "type": "text", "for": "a"}])).is_err());
    }

    #[test]
    fn choice_values_are_plain_identifiers() {
        for ok in ["claude:main", "codex:work_2", "front_door", "_", "user@example.com", "a/b.c-d"] {
            assert!(choice_value(ok), "{ok}");
        }
        for bad in ["", "*", "has space", "line\nbreak", &"x".repeat(129)] {
            assert!(!choice_value(bad), "{bad}");
        }
    }

    #[test]
    fn page_is_on_by_default_and_only_bundled_widgets_turn_it_off() {
        let b = validate(&bundled(), Origin::Bundled).unwrap();
        assert!(b.page);
        assert!(serde_json::to_value(&b).unwrap().get("page").is_none(), "the default isn't written out");
        let mut off = bundled();
        off["page"] = json!(false);
        let m = validate(&off, Origin::Bundled).unwrap();
        assert!(!m.page);
        assert_eq!(serde_json::to_value(&m).unwrap()["page"], json!(false));
        off["page"] = json!("no");
        assert!(validate(&off, Origin::Bundled).is_err());
        let mut installed_off = installed();
        installed_off["page"] = json!(false);
        assert!(validate(&installed_off, Origin::Installed).unwrap_err().contains("bundled"));
        let mut installed_on = installed();
        installed_on["page"] = json!(true);
        assert!(validate(&installed_on, Origin::Installed).is_ok());
    }

    #[test]
    fn collector_commands_cannot_take_bridge_names() {
        let commands = |list: Value| { let mut p = bundled(); p["collector"]["commands"] = list; validate(&p, Origin::Bundled) };
        assert!(commands(json!(["action"])).is_err());
        assert!(commands(json!(["refresh"])).is_ok());
    }

    #[test]
    fn touch_commands_must_be_declared_commands() {
        let touch = |commands: Value, gated: Value| {
            let mut p = bundled();
            p["collector"]["commands"] = commands;
            p["collector"]["touchCommands"] = gated;
            validate(&p, Origin::Bundled)
        };
        let ok = touch(json!(["power", "refresh"]), json!(["power"])).unwrap();
        assert_eq!(ok.collector.unwrap().touch_commands, vec!["power"]);
        assert!(touch(json!(["refresh"]), json!(["power"])).is_err(), "a gated command the view can't send");
        assert!(touch(json!(["power"]), json!(["power", "power"])).is_err(), "listed twice");
        // Serialized for the UI as `touchCommands`, and left out when empty.
        let shown = serde_json::to_value(touch(json!(["power"]), json!(["power"])).unwrap()).unwrap();
        assert_eq!(shown["collector"]["touchCommands"], json!(["power"]));
        let plain = serde_json::to_value(touch(json!(["refresh"]), json!([])).unwrap()).unwrap();
        assert!(plain["collector"].get("touchCommands").is_none());
    }
}

#[cfg(test)]
mod snmp_tests {
    use super::*;
    use serde_json::json;

    fn snmp_plugin() -> Value {
        json!({
            "apiVersion": 2, "id": "plugin.snmp-test", "title": "SNMP", "icon": "icon.svg", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 4, "protocol": "snmp", "auth": "snmp-community",
                        "types": [{"id": "v2c", "label": "SNMP v2c"}, {"id": "v3", "label": "SNMP v3", "auth": "snmp-usm"}]},
            "snmp": {"oids": ["1.3.6.1.2.1.1", "1.3.6.1.2.1.31.1.1"]},
            "connector": {"entry": "connector.js"},
            "permissions": ["snmp"]
        })
    }
    fn refused(change: impl FnOnce(&mut Value)) -> String {
        let mut raw = snmp_plugin();
        change(&mut raw);
        validate(&raw, Origin::Installed).unwrap_err()
    }

    #[test]
    fn an_snmp_plugin_declares_its_protocol_auth_and_subtrees() {
        let m = validate(&snmp_plugin(), Origin::Installed).unwrap();
        let sources = m.sources.as_ref().unwrap();
        assert_eq!(sources.protocol, Protocol::Snmp);
        assert_eq!(sources.auth_for(Some("v3")), Auth::SnmpUsm);
        assert_eq!(sources.auth_for(Some("v2c")), Auth::SnmpCommunity);
        assert_eq!(m.snmp.as_ref().unwrap().oids, ["1.3.6.1.2.1.1", "1.3.6.1.2.1.31.1.1"]);
        let round = serde_json::to_value(&m).unwrap();
        assert_eq!(round["sources"]["protocol"], "snmp");
        assert_eq!(round["sources"]["types"][1]["auth"], "snmp-usm");
        assert_eq!(validate(&round, Origin::Installed).unwrap(), m, "the normalized manifest validates again");
        let http = validate(&json!({"apiVersion": 2, "id": "plugin.h", "title": "H", "icon": "i.svg", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 1, "auth": "bearer"}}), Origin::Installed).unwrap();
        assert!(serde_json::to_value(&http).unwrap()["sources"].get("protocol").is_none(), "http stays implicit");
    }

    #[test]
    fn snmp_auth_and_the_snmp_protocol_come_together() {
        assert!(refused(|m| m["sources"]["protocol"] = json!("http")).contains("protocol"));
        assert!(refused(|m| m["sources"]["types"][1]["auth"] = json!("bearer")).contains("snmp-community or snmp-usm"));
        assert!(refused(|m| m["sources"]["auth"] = json!("basic")).contains("snmp-community or snmp-usm"));
        assert!(refused(|m| m["sources"]["test"] = json!(["status"])).contains("test routes"));
        assert!(refused(|m| m["sources"]["protocol"] = json!("udp")).contains("Invalid widget.json"));
    }

    #[test]
    fn the_snmp_permission_needs_subtrees_sources_and_a_connector() {
        assert!(refused(|m| m["permissions"] = json!([])).contains("snmp permission"));
        assert!(refused(|m| { m.as_object_mut().unwrap().remove("snmp"); }).contains("snmp permission"));
        assert!(refused(|m| { m.as_object_mut().unwrap().remove("connector"); }).contains("connector"));
        assert!(refused(|m| m["snmp"]["oids"] = json!([])).contains("1–32"));
        assert!(refused(|m| m["snmp"]["oids"] = json!(["1.3.6.1"])).contains("too broad"));
        assert!(refused(|m| m["snmp"]["extra"] = json!(true)).contains("Invalid widget.json"));
        let mut http = snmp_plugin();
        http["sources"] = json!({"min": 1, "max": 1, "auth": "bearer"});
        assert!(validate(&http, Origin::Installed).unwrap_err().contains("protocol"), "SNMP needs SNMP connections");
    }

    #[test]
    fn http_capabilities_never_point_at_an_snmp_connection() {
        assert!(refused(|m| m["data"] = json!([{"id": "s", "path": "status", "every": 10}])).contains("HTTP"));
        assert!(refused(|m| m["actions"] = json!([{"id": "a", "method": "POST", "path": "x"}])).contains("HTTP"));
        assert!(refused(|m| { m["streams"] = json!([{"id": "s", "path": "ws"}]); m["permissions"] = json!(["snmp", "stream"]); }).contains("HTTP"));
        assert!(refused(|m| { m["images"] = json!(["logo/*.png"]); m["permissions"] = json!(["snmp", "images"]); }).contains("HTTP"));
        let mut logos = snmp_plugin();
        logos["connector"]["hosts"] = json!(["https://logos.example.com"]);
        logos["images"] = json!(["https://logos.example.com/vendor/*.png"]);
        logos["permissions"] = json!(["snmp", "images"]);
        assert!(validate(&logos, Origin::Installed).is_ok(), "images on a connector host are fine");
    }
}

#[cfg(test)]
mod discover_tests {
    use super::*;
    use serde_json::json;

    fn sonos() -> Value {
        json!({
            "apiVersion": 2, "id": "plugin.sonos-test", "title": "Sonos", "icon": "icon.svg", "view": {"entry": "index.html"},
            "discover": {"bonjour": "_sonos._tcp", "port": 1400, "schemes": ["http", "ws"], "household": "hhid"},
            "connector": {"entry": "connector.js"},
            "images": ["getaa"], "permissions": ["images"]
        })
    }
    fn refused(change: impl FnOnce(&mut Value), says: &str) {
        let mut raw = sonos();
        change(&mut raw);
        let error = validate(&raw, Origin::Installed).unwrap_err();
        assert!(error.contains(says), "{error}");
    }

    #[test]
    fn a_household_of_speakers_is_discovered_without_a_connection() {
        let m = validate(&sonos(), Origin::Installed).unwrap();
        let d = m.discover.unwrap();
        assert_eq!((d.bonjour.as_str(), d.port, d.schemes, d.household.as_deref()), ("_sonos._tcp", 1400, vec![DeviceScheme::Http, DeviceScheme::Ws], Some("hhid")));
        assert!(m.sources.is_none());
    }

    #[test]
    fn schemes_default_to_http() {
        let mut raw = sonos();
        raw["discover"] = json!({"bonjour": "_sonos._tcp", "port": 1400});
        assert_eq!(validate(&raw, Origin::Installed).unwrap().discover.unwrap().schemes, vec![DeviceScheme::Http]);
    }

    #[test]
    fn only_listed_services_are_browsed() {
        refused(|r| r["discover"]["bonjour"] = json!("_ssh._tcp"), "discover.bonjour must be one of");
        refused(|r| r["discover"]["bonjour"] = json!("_http._tcp"), "discover.bonjour must be one of");
    }

    #[test]
    fn tls_and_odd_ports_and_keys_are_refused() {
        refused(|r| r["discover"]["schemes"] = json!(["https"]), "Invalid widget.json");
        refused(|r| r["discover"]["schemes"] = json!(["wss"]), "Invalid widget.json");
        refused(|r| r["discover"]["schemes"] = json!([]), "discover.schemes must name");
        refused(|r| r["discover"]["schemes"] = json!(["ws", "ws"]), "lists a scheme twice");
        refused(|r| r["discover"]["port"] = json!(0), "discover.port");
        refused(|r| r["discover"]["port"] = json!(70000), "Invalid widget.json");
        refused(|r| r["discover"]["household"] = json!("hh id"), "discover.household");
        refused(|r| r["discover"]["household"] = json!(""), "discover.household");
        refused(|r| r["discover"]["extra"] = json!(true), "Invalid widget.json");
    }

    #[test]
    fn it_needs_a_connector_and_no_connection() {
        refused(|r| { r.as_object_mut().unwrap().remove("connector"); }, "reached by a connector");
        refused(|r| r["sources"] = json!({"min": 1, "max": 1, "auth": "none"}), "leave sources out");
        refused(|r| r["data"] = json!([{"id": "s", "path": "status", "every": 10}]), "need a connection");
        refused(|r| { r["streams"] = json!([{"id": "s", "path": "ws"}]); r["permissions"] = json!(["images", "stream"]); }, "need sources");
    }

    #[test]
    fn relative_image_routes_are_on_the_devices_only_when_discovering() {
        assert_eq!(validate(&sonos(), Origin::Installed).unwrap().images, ["getaa"]);
        let mut raw = sonos();
        raw.as_object_mut().unwrap().remove("discover");
        let error = validate(&raw, Origin::Installed).unwrap_err();
        assert!(error.contains("need sources"), "{error}");
    }
}

#[cfg(test)]
mod music_service_tests {
    use super::*;
    use serde_json::{json, Value};

    fn raw() -> Value {
        json!({"apiVersion": 2, "id": "plugin.sonos", "title": "Sonos", "icon": "i.svg", "view": {"entry": "index.html"},
            "permissions": ["music.services"], "connector": {"entry": "connector.js"},
            "musicServices": [{"id": 12, "name": "Spotify", "endpoint": "https://spotify-v5.ws.sonos.com/smapi", "link": "appLink"}]})
    }
    fn refused(change: impl FnOnce(&mut Value), message: &str) {
        let mut r = raw();
        change(&mut r);
        let err = validate(&r, Origin::Installed).unwrap_err();
        assert!(err.contains(message), "{err}");
    }

    #[test]
    fn a_music_service_is_declared_with_its_endpoint_and_sign_in() {
        let m = validate(&raw(), Origin::Installed).unwrap();
        assert_eq!(m.music_services[0].link, MusicLink::AppLink);
        let mut r = raw();
        r["musicServices"][0]["link"] = json!("deviceLink");
        r["musicServices"][0]["endpoint"] = json!("https://music.googleapis.com/v1:sendRequest");
        assert!(validate(&r, Origin::Installed).is_ok());
    }

    #[test]
    fn music_services_need_the_permission_a_connector_and_safe_endpoints() {
        refused(|r| r["permissions"] = json!([]), "music.services permission");
        refused(|r| { r["musicServices"] = json!([]); }, "music.services permission");
        refused(|r| { r.as_object_mut().unwrap().remove("connector"); }, "declare one");
        for bad in ["http://spotify-v5.ws.sonos.com/smapi", "https://192.168.1.5/smapi", "https://localhost/smapi", "https://nas.local/smapi",
            "https://router/smapi", "https://u:p@api.example.com/smapi", "https://api.example.com/smapi?x=1", "https://api.example.com:8443/smapi", "ftp://api.example.com"] {
            refused(|r| r["musicServices"][0]["endpoint"] = json!(bad), "must be an https URL on a public host");
        }
        refused(|r| r["musicServices"][0]["link"] = json!("anonymous"), "Invalid widget.json");
        refused(|r| r["musicServices"][0]["id"] = json!(0), "id of 1–65535");
        refused(|r| r["musicServices"][0]["name"] = json!(" Spotify"), "plain text");
        refused(|r| r["musicServices"][0]["name"] = json!(""), "plain text");
        refused(|r| r["musicServices"][0]["extra"] = json!(1), "Invalid widget.json");
        refused(|r| { let s = r["musicServices"][0].clone(); r["musicServices"] = json!([s.clone(), s]); }, "declared twice");
        refused(|r| r["musicServices"] = json!((1..=9).map(|i| json!({"id": i, "name": "S", "endpoint": "https://a.example.com/s", "link": "appLink"})).collect::<Vec<_>>()), "at most 8");
    }

    #[test]
    fn each_music_service_is_a_grant() {
        let m = validate(&raw(), Origin::Installed).unwrap();
        let grants: Vec<_> = crate::grants::grants(&m).into_iter().map(|g| format!("{}={}", g.kind, g.value)).collect();
        assert!(grants.contains(&"musicService=12 Spotify https://spotify-v5.ws.sonos.com/smapi".to_string()), "{grants:?}");
    }
}

