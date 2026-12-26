//! What the connection form shows for a widget. A package's `sources.setup` (and each
//! connection type's) adds instructions, a help link and the texts of the fields. Which
//! fields appear follows the connection's auth, so a form never asks for a credential
//! the widget doesn't send.
//!
//! In widget.json:
//!
//! ```json
//! "setup": {
//!   "intro": "Shows your upcoming episodes and Sonarr's queue.",
//!   "steps": ["Copy the address you open Sonarr at.", "In Sonarr, open Settings → General and copy the API key."],
//!   "link": {"label": "Sonarr's settings guide", "url": "https://wiki.servarr.com/sonarr/settings"},
//!   "address": {"label": "Sonarr URL", "placeholder": "http://sonarr.local:8989/"},
//!   "credential": {"label": "API key", "hint": "32 letters and digits."},
//!   "name": false
//! }
//! ```
//!
//! `commands` adds up to four blocks the user copies into a terminal or a compose
//! editor to set the server side up, each with a **Copy** button:
//!
//! ```json
//! "commands": [{"label": "Docker Desktop", "text": "docker run -d … -e ALLOW={thisMac} …", "note": "Run it once on each host."}]
//! ```
//!
//! `{thisMac}` in `text` becomes this Mac's private IPv4 addresses as /32 CIDRs when the
//! form shows the block. Dashledge never runs a command.
//!
//! `"pairingCode": "dashledge-helper"` adds a **Pairing code** field for a widget that
//! reads Dashledge Host Helper: the one line `dashledge-helper pair` prints fills the
//! address, the token and the CA certificate. The form reads the code; nothing keeps it.

use crate::manifest::{Auth, Sources};
use serde::{Deserialize, Serialize};
use url::Url;

/// A widget's or a connection type's setup texts. A type's fields replace the widget's
/// one by one.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Setup {
    /// One or two sentences at the top of the form: what connecting gives the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    /// Numbered steps: where to find the address and the credential.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    /// A page with more help, opened in the browser. Dashledge opens only this URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<Link>,
    /// The connection's own name. `false` leaves it out of the form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<NameField>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<FieldText>,
    /// Only for an auth that sends a username: `basic`, or a header format or sign-in
    /// form that holds `{user}`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<FieldText>,
    /// Not for `"auth": "none"`, which sends no credential.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credential: Option<CredentialText>,
    /// Only for `"auth": "snmp-usm"`: the SNMPv3 privacy (encryption) passphrase.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub privacy: Option<FieldText>,
    /// 1–4 blocks of text the user copies to set the server side up. A type's list
    /// replaces the widget's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<SetupCommand>>,
    /// `"dashledge-helper"` adds a **Pairing code** field at the top of the form. Pasting
    /// the line `dashledge-helper pair` prints fills the address, the token and the CA
    /// certificate. Only for `"auth": "bearer"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing_code: Option<PairingCode>,
}

/// Whose pairing code the form reads. Dashledge Host Helper's is the only one.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
pub enum PairingCode {
    #[serde(rename = "dashledge-helper")]
    DashledgeHelper,
}

/// A command or file the connection form shows in full, with a Copy button. Dashledge
/// never runs it.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SetupCommand {
    /// What it is, for example "Docker Desktop" or "Compose file". The button reads
    /// "Copy <label>".
    pub label: String,
    /// The exact text copied, up to 4,000 characters, with line breaks and tabs.
    /// `{thisMac}` is the only placeholder.
    pub text: String,
    /// A line under the block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// The placeholder Dashledge fills with this Mac's private IPv4 addresses as /32 CIDRs.
pub const THIS_MAC: &str = "{thisMac}";

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    /// A line under the field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CredentialText {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placeholder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The server works without one. A new connection needs it otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Link {
    pub label: String,
    pub url: String,
}

/// `false` hides the name field, `true` or the field's texts show it.
#[derive(Clone, Debug, PartialEq)]
pub enum NameField {
    Hidden,
    Shown(FieldText),
}

#[derive(Deserialize, Serialize)]
#[serde(untagged)]
enum NameForm {
    Flag(bool),
    Text(FieldText),
}
impl Serialize for NameField {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            NameField::Hidden => NameForm::Flag(false),
            NameField::Shown(text) => NameForm::Text(text.clone()),
        }
        .serialize(serializer)
    }
}
impl<'de> Deserialize<'de> for NameField {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        Ok(match NameForm::deserialize(deserializer).map_err(|_| D::Error::custom("setup.name is false, true or {label, placeholder, hint}"))? {
            NameForm::Flag(false) => NameField::Hidden,
            NameForm::Flag(true) => NameField::Shown(FieldText::default()),
            NameForm::Text(text) => NameField::Shown(text),
        })
    }
}

impl Auth {
    /// Whether requests carry the saved credential.
    pub fn uses_key(&self) -> bool {
        !matches!(self, Auth::None | Auth::LutronLeap | Auth::Pair(_) | Auth::Mac(_))
    }
    /// Whether requests carry the saved username too.
    pub fn uses_username(&self) -> bool {
        match self {
            Auth::Basic | Auth::SnmpUsm => true,
            Auth::Header { format, .. } => format.as_deref().is_some_and(|f| f.contains("{user}")),
            Auth::Headers(headers) => headers.values().any(|v| v.contains("{user}")),
            Auth::Login(login) => login.fields.values().any(|v| v.contains("{user}")),
            _ => false,
        }
    }
    fn credential_label(&self) -> &'static str {
        match self {
            Auth::Basic | Auth::Login(_) => "Password",
            Auth::Bearer => "Access token",
            Auth::PveToken => "API token",
            Auth::SnmpCommunity => "Community",
            Auth::SnmpUsm => "Authentication passphrase",
            _ => "API key",
        }
    }
}

/// The connection form for one connection type, or for a widget without types, as
/// Settings draws it. Hidden fields are `None`.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Form {
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub type_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub intro: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub link: Option<FormLink>,
    /// Blocks to copy, with `{thisMac}` left for the form to fill.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<SetupCommand>,
    pub name: Option<FieldText>,
    pub address: FieldText,
    pub username: Option<FieldText>,
    pub credential: Option<CredentialText>,
    /// An SNMP connection's version and, for SNMPv3, the privacy field's texts. The form
    /// then asks for a `host[:port]` address, and for SNMPv3 also the security level and
    /// the authentication and privacy protocols.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snmp: Option<SnmpForm>,
    /// How the connection gets its credential instead of a typed key: `"lutron-leap"`
    /// shows **Pair with bridge**, `"button"` a device's own pairing (`Auth::Pair`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing: Option<String>,
    /// What the user does at that device while Dashledge asks it for a key.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing_prompt: Option<String>,
    /// Dashledge can look for that device on the network.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub pairing_finds: bool,
    /// A code that fills the address, the credential and the CA certificate at once:
    /// `"dashledge-helper"` for Dashledge Host Helper's `dlh1.` codes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing_code: Option<PairingCode>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SnmpForm {
    /// `v2c` (a community) or `v3`. Dashledge doesn't speak SNMPv1, which has no
    /// GetBulk or 64-bit counters.
    pub version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub privacy: Option<FieldText>,
}

/// The link as the form shows it: its label and the host it opens, never a URL the page
/// could change.
#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormLink {
    pub label: String,
    pub host: String,
}

/// One scope's texts: its `setup`, with the older flat labels where `setup` leaves a
/// field out.
struct Scope<'a> {
    setup: Option<&'a Setup>,
    address_label: &'a Option<String>,
    address_placeholder: &'a Option<String>,
    credential_label: &'a Option<String>,
    username_label: &'a Option<String>,
}

impl Scope<'_> {
    fn address(&self) -> FieldText {
        let mut text = self.setup.and_then(|s| s.address.clone()).unwrap_or_default();
        text.label = text.label.or_else(|| self.address_label.clone());
        text.placeholder = text.placeholder.or_else(|| self.address_placeholder.clone());
        text
    }
    fn username(&self) -> FieldText {
        let mut text = self.setup.and_then(|s| s.username.clone()).unwrap_or_default();
        text.label = text.label.or_else(|| self.username_label.clone());
        text
    }
    fn credential(&self) -> CredentialText {
        let mut text = self.setup.and_then(|s| s.credential.clone()).unwrap_or_default();
        text.label = text.label.or_else(|| self.credential_label.clone());
        text
    }
}

fn over(top: FieldText, base: FieldText) -> FieldText {
    FieldText { label: top.label.or(base.label), placeholder: top.placeholder.or(base.placeholder), hint: top.hint.or(base.hint) }
}

fn host(url: &str) -> String {
    Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_owned)).unwrap_or_default()
}

impl Sources {
    fn widget_scope(&self) -> Scope<'_> {
        Scope {
            setup: self.setup.as_ref(),
            address_label: &self.address_label,
            address_placeholder: &self.address_placeholder,
            credential_label: &self.credential_label,
            username_label: &self.username_label,
        }
    }

    /// The form for each connection type in order, or one form without types.
    pub fn forms(&self) -> Vec<Form> {
        if self.types.is_empty() {
            return vec![self.form(None)];
        }
        self.types.iter().map(|t| self.form(Some(t.id.as_str()))).collect()
    }

    /// The form for a connection of that type: the type's texts over the widget's, and
    /// the fields its auth needs.
    pub fn form(&self, type_id: Option<&str>) -> Form {
        let base = self.widget_scope();
        let kind = type_id.and(self.type_of(type_id));
        let top = kind.map(|t| Scope {
            setup: t.setup.as_ref(),
            address_label: &t.address_label,
            address_placeholder: &t.address_placeholder,
            credential_label: &t.credential_label,
            username_label: &t.username_label,
        });
        let pick = |f: fn(&Setup) -> Option<String>| top.as_ref().and_then(|t| t.setup.and_then(f)).or_else(|| base.setup.and_then(f));
        let auth = self.auth_for(kind.map(|t| t.id.as_str()));

        let steps = top.as_ref().and_then(|t| t.setup.filter(|s| !s.steps.is_empty())).or(base.setup).map(|s| s.steps.clone()).unwrap_or_default();
        let commands = top.as_ref().and_then(|t| t.setup.and_then(|s| s.commands.clone())).or_else(|| base.setup.and_then(|s| s.commands.clone())).unwrap_or_default();
        let link = top.as_ref().and_then(|t| t.setup.and_then(|s| s.link.as_ref())).or_else(|| base.setup.and_then(|s| s.link.as_ref()));
        let name = top.as_ref().and_then(|t| t.setup.and_then(|s| s.name.clone())).or_else(|| base.setup.and_then(|s| s.name.clone()));

        let mut address = over(top.as_ref().map(Scope::address).unwrap_or_default(), base.address());
        if auth.is_leap() {
            address.label.get_or_insert_with(|| "Bridge address".into());
            address.placeholder.get_or_insert_with(|| "192.168.1.20".into());
        }
        if let Auth::Pair(_) = auth {
            address.label.get_or_insert_with(|| "Device address".into());
            address.placeholder.get_or_insert_with(|| "192.168.1.20".into());
        }
        if auth.is_snmp() {
            address.label.get_or_insert_with(|| "Device address".into());
            address.placeholder.get_or_insert_with(|| "switch.local or 192.168.1.2:161".into());
        }
        address.label.get_or_insert_with(|| "Server URL".into());
        address.placeholder.get_or_insert_with(|| "http://server.local".into());
        let snmp = auth.is_snmp().then(|| SnmpForm {
            version: if auth == Auth::SnmpUsm { "v3" } else { "v2c" },
            privacy: (auth == Auth::SnmpUsm).then(|| {
                let field = |s: Option<&Setup>| s.and_then(|s| s.privacy.clone()).unwrap_or_default();
                let mut text = over(field(top.as_ref().and_then(|t| t.setup)), field(base.setup));
                text.label.get_or_insert_with(|| "Privacy passphrase".into());
                text
            }),
        });

        let username = auth.uses_username().then(|| {
            let mut text = over(top.as_ref().map(Scope::username).unwrap_or_default(), base.username());
            text.label.get_or_insert_with(|| "Username".into());
            text
        });
        let credential = auth.uses_key().then(|| {
            let (t, b) = (top.as_ref().map(Scope::credential).unwrap_or_default(), base.credential());
            CredentialText {
                label: t.label.or(b.label).or_else(|| Some(auth.credential_label().into())),
                placeholder: t.placeholder.or(b.placeholder),
                hint: t.hint.or(b.hint),
                optional: Some(t.optional.or(b.optional).unwrap_or(false)),
            }
        });

        Form {
            kind: kind.map(|t| t.id.clone()),
            type_label: kind.map(|t| t.label.clone()),
            intro: pick(|s| s.intro.clone()),
            steps,
            link: link.map(|l| FormLink { label: l.label.clone(), host: host(&l.url) }),
            commands,
            name: match name {
                Some(NameField::Hidden) => None,
                Some(NameField::Shown(text)) => Some(text),
                None => Some(FieldText::default()),
            },
            address,
            username,
            credential,
            snmp,
            pairing: match auth {
                Auth::LutronLeap => Some("lutron-leap".into()),
                Auth::Pair(_) => Some("button".into()),
                _ => None,
            },
            pairing_prompt: if let Auth::Pair(pair) = &auth { Some(pair.prompt.clone()) } else { None },
            pairing_finds: matches!(&auth, Auth::Pair(pair) if pair.find.is_some()),
            pairing_code: if auth == Auth::Bearer {
                top.as_ref().and_then(|t| t.setup.and_then(|s| s.pairing_code)).or_else(|| base.setup.and_then(|s| s.pairing_code))
            } else {
                None
            },
        }
    }

    /// The help link a connection of that type opens, if any.
    pub fn setup_link(&self, type_id: Option<&str>) -> Option<&str> {
        let own = type_id.and(self.type_of(type_id)).and_then(|t| t.setup.as_ref()?.link.as_ref());
        own.or_else(|| self.setup.as_ref()?.link.as_ref()).map(|l| l.url.as_str())
    }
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

fn optional(value: &Option<String>, field: &str, max: usize) -> Result<(), String> {
    value.as_deref().map_or(Ok(()), |v| text(v, field, max))
}

/// Unicode format characters (category Cf): zero-width spaces and joiners, the bidi
/// marks, embeddings, overrides and isolates, the byte order mark, tags and the like.
/// They show as nothing, or reorder what is shown, so the text copied would differ from
/// the text read. Generated from `\p{Cf}`.
const FORMAT: &[(u32, u32)] = &[
    (0xAD, 0xAD), (0x600, 0x605), (0x61C, 0x61C), (0x6DD, 0x6DD), (0x70F, 0x70F), (0x890, 0x891), (0x8E2, 0x8E2),
    (0x180E, 0x180E), (0x200B, 0x200F), (0x202A, 0x202E), (0x2060, 0x2064), (0x2066, 0x206F), (0xFEFF, 0xFEFF),
    (0xFFF9, 0xFFFB), (0x110BD, 0x110BD), (0x110CD, 0x110CD), (0x13430, 0x1343F), (0x1BCA0, 0x1BCA3), (0x1D173, 0x1D17A),
    (0xE0001, 0xE0001), (0xE0020, 0xE007F),
];

/// Whether a character shows as nothing or changes the direction of what follows: a
/// format character, a line or paragraph separator, a variation selector or a blank
/// Hangul filler.
pub fn invisible(c: char) -> bool {
    let n = c as u32;
    FORMAT.iter().any(|&(a, b)| (a..=b).contains(&n))
        || matches!(n, 0x2028 | 0x2029 | 0x115F | 0x1160 | 0x3164 | 0xFFA0 | 0x180B..=0x180D | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF)
}

/// Text shown exactly as it is copied: no control characters other than a line break
/// and a tab (when `multiline`), and nothing invisible or direction-changing.
pub fn check_visible(value: &str, field: &str, multiline: bool) -> Result<(), String> {
    if let Some(c) = value.chars().find(|&c| (c.is_control() && !(multiline && (c == '\n' || c == '\t'))) || invisible(c)) {
        return fail(format!("{field} holds U+{:04X}, which doesn't show as itself. Use plain visible text.", c as u32));
    }
    Ok(())
}

/// The `{name}` placeholders in a text. `${…}` (shell and compose variables) and
/// `{{…}}` (Go templates) aren't placeholders.
pub fn placeholders(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    for (i, &b) in bytes.iter().enumerate() {
        if b != b'{' || (i > 0 && matches!(bytes[i - 1], b'$' | b'{')) || !bytes.get(i + 1).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        let len = bytes[i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count();
        if bytes.get(i + 1 + len) == Some(&b'}') {
            found.push(&text[i..i + len + 2]);
        }
    }
    found
}

fn check_commands(commands: &[SetupCommand]) -> Result<(), String> {
    if commands.is_empty() || commands.len() > 4 {
        return fail("setup.commands holds 1–4 blocks.");
    }
    let mut labels = std::collections::HashSet::new();
    for c in commands {
        text(&c.label, "setup.commands[].label", 60)?;
        check_visible(&c.label, "setup.commands[].label", false)?;
        if !labels.insert(c.label.trim().to_lowercase()) {
            return fail(format!("setup.commands has two blocks labelled \"{}\".", c.label));
        }
        if c.text.trim().is_empty() || c.text.chars().count() > 4000 {
            return fail("setup.commands[].text must be 1–4000 characters.");
        }
        check_visible(&c.text, "setup.commands[].text", true)?;
        if let Some(other) = placeholders(&c.text).into_iter().find(|p| *p != THIS_MAC) {
            return fail(format!("setup.commands[].text uses {other}. The only placeholder is {THIS_MAC}."));
        }
        if let Some(note) = &c.note {
            text(note, "setup.commands[].note", 240)?;
            check_visible(note, "setup.commands[].note", false)?;
        }
    }
    Ok(())
}

fn field_text(t: &FieldText, field: &str) -> Result<(), String> {
    optional(&t.label, &format!("setup.{field}.label"), 40)?;
    optional(&t.placeholder, &format!("setup.{field}.placeholder"), 120)?;
    optional(&t.hint, &format!("setup.{field}.hint"), 240)
}

fn both(flat: &Option<String>, setup: Option<&String>, flat_name: &str, setup_name: &str) -> Result<(), String> {
    if flat.is_some() && setup.is_some() {
        return fail(format!("Set {setup_name} or {flat_name}, not both."));
    }
    Ok(())
}

/// Checks one scope's setup. `uses_key` and `uses_username` say whether any connection
/// this setup describes sends a credential or a username.
fn check_scope(scope: &Scope, uses_key: bool, uses_username: bool, uses_privacy: bool, uses_bearer: bool) -> Result<(), String> {
    let Some(setup) = scope.setup else { return Ok(()) };
    optional(&setup.intro, "setup.intro", 300)?;
    if setup.steps.len() > 6 {
        return fail("setup.steps holds at most 6 steps.");
    }
    for step in &setup.steps {
        text(step, "Each setup step", 240)?;
    }
    if let Some(link) = &setup.link {
        text(&link.label, "setup.link.label", 60)?;
        let ok = link.url.len() <= 500
            && Url::parse(&link.url).is_ok_and(|u| u.scheme() == "https" && u.username().is_empty() && u.password().is_none() && u.host_str().is_some());
        if !ok {
            return fail("setup.link.url must be an https URL without credentials, up to 500 characters.");
        }
    }
    if let Some(NameField::Shown(t)) = &setup.name {
        field_text(t, "name")?;
    }
    if let Some(t) = &setup.address {
        field_text(t, "address")?;
        both(scope.address_label, t.label.as_ref(), "addressLabel", "setup.address.label")?;
        both(scope.address_placeholder, t.placeholder.as_ref(), "addressPlaceholder", "setup.address.placeholder")?;
    }
    if let Some(t) = &setup.username {
        if !uses_username {
            return fail("setup.username is only for an auth that sends a username: basic, or {user} in a header format or sign-in form.");
        }
        field_text(t, "username")?;
        both(scope.username_label, t.label.as_ref(), "usernameLabel", "setup.username.label")?;
    }
    if let Some(t) = &setup.credential {
        if !uses_key {
            return fail("setup.credential is not for \"auth\": \"none\", which sends no credential.");
        }
        field_text(&FieldText { label: t.label.clone(), placeholder: t.placeholder.clone(), hint: t.hint.clone() }, "credential")?;
        both(scope.credential_label, t.label.as_ref(), "credentialLabel", "setup.credential.label")?;
    }
    if let Some(t) = &setup.privacy {
        if !uses_privacy {
            return fail("setup.privacy is only for \"auth\": \"snmp-usm\".");
        }
        field_text(t, "privacy")?;
    }
    if let Some(commands) = &setup.commands {
        check_commands(commands)?;
    }
    if setup.pairing_code.is_some() && !uses_bearer {
        return fail("setup.pairingCode is only for \"auth\": \"bearer\": Host Helper's token is a bearer token.");
    }
    Ok(())
}

/// Validates the widget's and every type's setup.
pub fn check(sources: &Sources) -> Result<(), String> {
    let auths: Vec<Auth> = if sources.types.is_empty() {
        vec![sources.auth.clone()]
    } else {
        sources.types.iter().map(|t| sources.auth_for(Some(&t.id))).collect()
    };
    let usm = |a: &Auth| *a == Auth::SnmpUsm;
    let bearer = |a: &Auth| *a == Auth::Bearer;
    check_scope(&sources.widget_scope(), auths.iter().any(Auth::uses_key), auths.iter().any(Auth::uses_username), auths.iter().any(usm), auths.iter().any(bearer))?;
    for t in &sources.types {
        let auth = sources.auth_for(Some(&t.id));
        let scope = Scope {
            setup: t.setup.as_ref(),
            address_label: &t.address_label,
            address_placeholder: &t.address_placeholder,
            credential_label: &t.credential_label,
            username_label: &t.username_label,
        };
        check_scope(&scope, auth.uses_key(), auth.uses_username(), usm(&auth), bearer(&auth))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::manifest::{validate, Origin};
    use serde_json::{json, Value};

    fn plugin(sources: Value) -> Value {
        json!({
            "apiVersion": 2, "id": "plugin.home-status", "title": "Home status",
            "icon": "icon.png", "view": {"entry": "index.html"}, "sources": sources
        })
    }
    fn forms(sources: Value) -> Result<Vec<Value>, String> {
        let m = validate(&plugin(sources), Origin::Installed)?;
        Ok(m.sources.unwrap().forms().into_iter().map(|f| serde_json::to_value(f).unwrap()).collect())
    }

    #[test]
    fn the_fields_follow_the_auth() {
        let none = &forms(json!({"min": 1, "max": 1, "auth": "none"})).unwrap()[0];
        assert!(none["credential"].is_null() && none["username"].is_null(), "no credential for auth none: {none}");
        assert_eq!(none["address"], json!({"label": "Server URL", "placeholder": "http://server.local"}));
        assert_eq!(none["name"], json!({}), "the name shows by default");

        let key = &forms(json!({"min": 1, "max": 1, "auth": {"header": "X-Api-Key"}})).unwrap()[0];
        assert_eq!(key["credential"], json!({"label": "API key", "optional": false}));
        assert!(key["username"].is_null());

        let basic = &forms(json!({"min": 1, "max": 1, "auth": "basic"})).unwrap()[0];
        assert_eq!((basic["username"]["label"].as_str(), basic["credential"]["label"].as_str()), (Some("Username"), Some("Password")));

        let login = json!({"login": {"path": "login", "fields": {"u": "{user}", "p": "{key}"}, "session": "cookie"}});
        assert!(!forms(json!({"min": 1, "max": 1, "auth": login})).unwrap()[0]["username"].is_null());
        let key_only = json!({"login": {"path": "login", "fields": {"p": "{key}"}, "session": "cookie"}});
        assert!(forms(json!({"min": 1, "max": 1, "auth": key_only})).unwrap()[0]["username"].is_null());
        let header = json!({"header": "X-Auth", "format": "{user}:{key}"});
        assert!(!forms(json!({"min": 1, "max": 1, "auth": header})).unwrap()[0]["username"].is_null());
    }

    #[test]
    fn a_lutron_bridge_pairs_instead_of_taking_a_key() {
        let raw = json!({
            "apiVersion": 2, "id": "plugin.lights", "title": "Lights", "icon": "icon.png", "view": {"entry": "index.html"},
            "connector": {"entry": "connector.js"}, "sources": {"min": 1, "max": 1, "auth": "lutron-leap"}
        });
        let m = validate(&raw, Origin::Installed).unwrap();
        let form = serde_json::to_value(&m.sources.unwrap().forms()[0]).unwrap();
        assert!(form["credential"].is_null() && form["username"].is_null(), "no key or username: {form}");
        assert_eq!(form["pairing"], json!("lutron-leap"));
        assert_eq!(form["address"], json!({"label": "Bridge address", "placeholder": "192.168.1.20"}));
        let none = &forms(json!({"min": 1, "max": 1, "auth": "none"})).unwrap()[0];
        assert!(none.get("pairing").is_none(), "other auths don't pair: {none}");
    }

    #[test]
    fn a_host_helper_code_fills_a_bearer_form() {
        let bearer = |setup: Value| json!({"min": 1, "max": 1, "auth": "bearer", "setup": setup});
        let form = &forms(bearer(json!({"pairingCode": "dashledge-helper"}))).unwrap()[0];
        assert_eq!(form["pairingCode"], json!("dashledge-helper"));
        assert!(forms(json!({"min": 1, "max": 1, "auth": "bearer"})).unwrap()[0].get("pairingCode").is_none(), "off unless asked for");

        let unknown = forms(bearer(json!({"pairingCode": "someone-else"}))).unwrap_err();
        assert!(unknown.contains("dashledge-helper"), "{unknown}");
        let key = forms(json!({"min": 1, "max": 1, "auth": {"header": "X-Api-Key"}, "setup": {"pairingCode": "dashledge-helper"}})).unwrap_err();
        assert!(key.contains("pairingCode"), "{key}");

        // A widget-wide code reaches only the types that send a bearer token.
        let typed = forms(json!({
            "min": 1, "max": 1, "auth": "bearer", "setup": {"pairingCode": "dashledge-helper"},
            "types": [{"id": "helper", "label": "Host Helper"}, {"id": "glances", "label": "Glances", "auth": "none"}]
        }))
        .unwrap();
        assert_eq!(typed[0]["pairingCode"], json!("dashledge-helper"));
        assert!(typed[1].get("pairingCode").is_none(), "{}", typed[1]);
        let on_type = json!({"min": 1, "max": 1, "auth": "none", "types": [{"id": "glances", "label": "Glances", "setup": {"pairingCode": "dashledge-helper"}}]});
        assert!(forms(on_type).is_err(), "a type without a bearer token can't take a code");
    }

    #[test]
    fn types_override_the_widget_field_by_field() {
        let list = forms(json!({
            "min": 1, "max": 4, "auth": "none",
            "setup": {"intro": "Shows your downloads.", "steps": ["Copy the address."], "name": {"hint": "Shown in the widget."},
                      "address": {"hint": "Include the port."}},
            "types": [
                {"id": "sab", "label": "SABnzbd", "auth": {"query": "apikey"}, "addressLabel": "SABnzbd URL",
                 "setup": {"steps": ["Open Config → General.", "Copy the API key."], "link": {"label": "SABnzbd API", "url": "https://sabnzbd.org/wiki/configuration/4.3/general"},
                           "credential": {"hint": "Not the NZB key."}}},
                {"id": "nzb", "label": "NZBGet", "auth": "basic", "setup": {"intro": "NZBGet's own login.", "username": {"placeholder": "nzbget"}}},
                {"id": "plain", "label": "Plain"}
            ]
        }))
        .unwrap();
        let (sab, nzb, plain) = (&list[0], &list[1], &list[2]);
        assert_eq!((sab["type"].as_str(), sab["typeLabel"].as_str()), (Some("sab"), Some("SABnzbd")));
        assert_eq!(sab["intro"], "Shows your downloads.", "a type without an intro uses the widget's");
        assert_eq!(sab["steps"], json!(["Open Config → General.", "Copy the API key."]));
        assert_eq!(sab["link"], json!({"label": "SABnzbd API", "host": "sabnzbd.org"}), "the form gets the host, not the URL");
        assert_eq!(sab["address"], json!({"label": "SABnzbd URL", "placeholder": "http://server.local", "hint": "Include the port."}));
        assert_eq!(sab["credential"], json!({"label": "API key", "hint": "Not the NZB key.", "optional": false}));
        assert!(sab["username"].is_null());
        assert_eq!(nzb["intro"], "NZBGet's own login.");
        assert_eq!(nzb["steps"], json!(["Copy the address."]));
        assert!(nzb["link"].is_null());
        assert_eq!(nzb["username"], json!({"label": "Username", "placeholder": "nzbget"}));
        assert!(plain["credential"].is_null(), "a type without auth uses the widget's none");
        assert_eq!(plain["name"], json!({"hint": "Shown in the widget."}));

        let m = validate(&plugin(json!({"min": 1, "max": 4, "auth": "none", "setup": {"link": {"label": "Help", "url": "https://example.com/help"}},
            "types": [{"id": "a", "label": "A", "setup": {"link": {"label": "A help", "url": "https://a.example/help"}}}, {"id": "b", "label": "B"}]})), Origin::Installed).unwrap();
        let s = m.sources.unwrap();
        assert_eq!(s.setup_link(Some("a")), Some("https://a.example/help"));
        assert_eq!(s.setup_link(Some("b")), Some("https://example.com/help"));
        assert_eq!(s.setup_link(Some("gone")), Some("https://a.example/help"), "an unknown type is the first, as for auth");
    }

    #[test]
    fn older_flat_labels_still_fill_the_form() {
        let f = &forms(json!({"min": 1, "max": 1, "auth": "bearer", "addressLabel": "Worker URL", "addressPlaceholder": "http://worker.local:8188",
            "credentialLabel": "Optional bearer token"}))
        .unwrap()[0];
        assert_eq!(f["address"], json!({"label": "Worker URL", "placeholder": "http://worker.local:8188"}));
        assert_eq!(f["credential"]["label"], "Optional bearer token");
    }

    #[test]
    fn a_credential_may_be_optional_and_the_name_hidden() {
        let f = &forms(json!({"min": 1, "max": 1, "auth": "bearer", "setup": {"credential": {"label": "Token", "optional": true}, "name": false}})).unwrap()[0];
        assert_eq!(f["credential"], json!({"label": "Token", "optional": true}));
        assert!(f["name"].is_null());
        assert!(!forms(json!({"min": 1, "max": 1, "auth": "bearer", "setup": {"name": true}})).unwrap()[0]["name"].is_null());
    }

    #[test]
    fn setup_is_short_plain_text_with_an_https_link() {
        let base = || json!({"min": 1, "max": 1, "auth": "bearer"});
        let bad = [
            json!({"intro": ""}),
            json!({"intro": "x".repeat(301)}),
            json!({"steps": ["a", "b", "c", "d", "e", "f", "g"]}),
            json!({"steps": ["line\nbreak"]}),
            json!({"link": {"label": "Help", "url": "http://example.com"}}),
            json!({"link": {"label": "Help", "url": "https://user:pw@example.com"}}),
            json!({"link": {"label": "Help", "url": "javascript:alert(1)"}}),
            json!({"link": {"label": "", "url": "https://example.com"}}),
            json!({"link": {"url": "https://example.com"}}),
            json!({"address": {"label": "x".repeat(41)}}),
            json!({"address": {"hint": "x".repeat(241)}}),
            json!({"credential": {"optional": "yes"}}),
            json!({"name": "hidden"}),
            json!({"username": {"label": "User"}}),
            json!({"extra": 1}),
        ];
        for setup in bad {
            let mut s = base();
            s["setup"] = setup.clone();
            assert!(forms(s).is_err(), "{setup}");
        }
        let mut none = base();
        none["auth"] = json!("none");
        none["setup"] = json!({"credential": {"label": "Key"}});
        assert!(forms(none).is_err(), "no credential text for auth none");
        let mut twice = base();
        twice["addressLabel"] = json!("URL");
        twice["setup"] = json!({"address": {"label": "Server URL"}});
        assert!(forms(twice).unwrap_err().contains("not both"));
        let mut typed = json!({"min": 1, "max": 2, "auth": "none", "types": [{"id": "a", "label": "A", "auth": "bearer", "setup": {"username": {"label": "User"}}}]});
        assert!(forms(typed.clone()).is_err(), "a bearer type sends no username");
        typed["types"][0]["auth"] = json!("basic");
        assert!(forms(typed.clone()).is_ok());
        typed["setup"] = json!({"username": {"placeholder": "admin"}});
        assert!(forms(typed).is_ok(), "the widget's username text is a default for the types that send one");
    }
}

#[cfg(test)]
mod snmp_form_tests {
    use crate::manifest::{validate, Origin};
    use serde_json::{json, Value};

    fn forms(sources: Value) -> Result<Vec<Value>, String> {
        let raw = json!({"apiVersion": 2, "id": "plugin.snmp-test", "title": "SNMP", "icon": "i.svg", "view": {"entry": "index.html"},
            "sources": sources, "snmp": {"oids": ["1.3.6.1.2.1.1"]}, "connector": {"entry": "connector.js"}, "permissions": ["snmp"]});
        let m = validate(&raw, Origin::Installed)?;
        Ok(m.sources.unwrap().forms().into_iter().map(|f| serde_json::to_value(f).unwrap()).collect())
    }

    #[test]
    fn snmp_forms_ask_for_a_device_and_the_version_s_fields() {
        let f = forms(json!({"min": 1, "max": 1, "protocol": "snmp", "auth": "snmp-community",
            "types": [{"id": "v2c", "label": "SNMP v2c"},
                      {"id": "v3", "label": "SNMP v3", "auth": "snmp-usm", "setup": {"privacy": {"hint": "Leave empty for authNoPriv."}}}]})).unwrap();
        assert_eq!(f[0]["address"]["label"], "Device address");
        assert_eq!(f[0]["snmp"], json!({"version": "v2c"}));
        assert_eq!(f[0]["credential"]["label"], "Community");
        assert!(f[0]["username"].is_null(), "a community has no username");
        assert_eq!(f[1]["snmp"]["version"], "v3");
        assert_eq!(f[1]["snmp"]["privacy"], json!({"label": "Privacy passphrase", "hint": "Leave empty for authNoPriv."}));
        assert_eq!(f[1]["username"]["label"], "Username");
        assert_eq!(f[1]["credential"]["label"], "Authentication passphrase");
        let http = super::tests_support::http_form();
        assert!(http.get("snmp").is_none(), "an HTTP form has no snmp block");
    }

    #[test]
    fn privacy_texts_are_only_for_snmpv3() {
        let err = forms(json!({"min": 1, "max": 1, "protocol": "snmp", "auth": "snmp-community", "setup": {"privacy": {"label": "Key"}}})).unwrap_err();
        assert!(err.contains("setup.privacy"), "{err}");
        assert!(forms(json!({"min": 1, "max": 1, "protocol": "snmp", "auth": "snmp-usm", "setup": {"privacy": {"label": "Encryption key"}}})).is_ok());
    }
}

#[cfg(test)]
mod tests_support {
    pub fn http_form() -> serde_json::Value {
        let raw = serde_json::json!({"apiVersion": 2, "id": "plugin.h", "title": "H", "icon": "i.svg", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 1, "auth": "bearer"}});
        let m = crate::manifest::validate(&raw, crate::manifest::Origin::Installed).unwrap();
        serde_json::to_value(m.sources.unwrap().form(None)).unwrap()
    }
}

#[cfg(test)]
mod command_tests {
    use super::{invisible, placeholders};
    use crate::manifest::{validate, Origin};
    use serde_json::{json, Value};

    fn forms(setup: Value) -> Result<Vec<Value>, String> {
        let raw = json!({"apiVersion": 2, "id": "plugin.docker-test", "title": "Docker", "icon": "i.svg", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 4, "auth": "none", "setup": setup}});
        let m = validate(&raw, Origin::Installed)?;
        Ok(m.sources.unwrap().forms().into_iter().map(|f| serde_json::to_value(f).unwrap()).collect())
    }
    fn block(text: &str) -> Value {
        json!({"commands": [{"label": "Compose file", "text": text}]})
    }

    const COMPOSE: &str = "services:\n  socket-proxy:\n    image: lscr.io/linuxserver/socket-proxy:latest\n    environment:\n\t- ALLOWED_IPS={thisMac}\n      - HEALTH=$$HOME ${PORT:-2375}\n    command: docker ps --format '{{.Names}}'\n";

    #[test]
    fn a_good_block_reaches_the_form_unchanged() {
        let f = &forms(json!({"commands": [
            {"label": "Docker Desktop", "text": "docker run -d -e ALLOW_FROM={thisMac},{thisMac} -p 2375:2375 proxy", "note": "Run it once on each host."},
            {"label": "Compose file", "text": COMPOSE}
        ]}))
        .unwrap()[0];
        assert_eq!(f["commands"][0], json!({"label": "Docker Desktop", "text": "docker run -d -e ALLOW_FROM={thisMac},{thisMac} -p 2375:2375 proxy", "note": "Run it once on each host."}));
        assert_eq!(f["commands"][1]["text"], COMPOSE, "$$, shell variables, Go templates, tabs and line breaks are kept as written");
        assert!(f["commands"][1].get("note").is_none());
        assert!(forms(json!({})).unwrap()[0].get("commands").is_none(), "no commands, no key");
    }

    #[test]
    fn a_type_s_commands_replace_the_widget_s() {
        let raw = json!({"apiVersion": 2, "id": "plugin.docker-test", "title": "Docker", "icon": "i.svg", "view": {"entry": "index.html"},
            "sources": {"min": 1, "max": 4, "auth": "none", "setup": {"commands": [{"label": "Widget", "text": "a"}]},
                "types": [{"id": "desktop", "label": "Docker Desktop", "setup": {"commands": [{"label": "Desktop", "text": "b"}, {"label": "Other", "text": "c"}]}},
                          {"id": "nas", "label": "NAS"}]}});
        let s = validate(&raw, Origin::Installed).unwrap().sources.unwrap();
        let list: Vec<Value> = s.forms().into_iter().map(|f| serde_json::to_value(f).unwrap()).collect();
        assert_eq!(list[0]["commands"], json!([{"label": "Desktop", "text": "b"}, {"label": "Other", "text": "c"}]));
        assert_eq!(list[1]["commands"], json!([{"label": "Widget", "text": "a"}]));
    }

    #[test]
    fn blocks_are_counted_measured_and_uniquely_labelled() {
        let one = |label: &str| json!({"label": label, "text": "x"});
        let bad = [
            json!({"commands": []}),
            json!({"commands": [one("a"), one("b"), one("c"), one("d"), one("e")]}),
            json!({"commands": [one("Compose"), one("compose ")]}),
            json!({"commands": [one("")]}),
            json!({"commands": [one(&"x".repeat(61))]}),
            json!({"commands": [{"label": "a", "text": "x".repeat(4001)}]}),
            json!({"commands": [{"label": "a", "text": "  \n"}]}),
            json!({"commands": [{"label": "a", "text": "x", "note": ""}]}),
            json!({"commands": [{"label": "a", "text": "x", "note": "n".repeat(241)}]}),
            json!({"commands": [{"label": "a"}]}),
            json!({"commands": [{"label": "a", "text": "x", "run": true}]}),
        ];
        for setup in bad {
            assert!(forms(setup.clone()).is_err(), "{setup}");
        }
        assert!(forms(json!({"commands": [one("a"), one("b"), one("c"), one("d")]})).is_ok());
        assert!(forms(block(&"x".repeat(4000))).is_ok());
    }

    #[test]
    fn only_visible_text_is_copied() {
        let hidden = [
            '\u{202E}', '\u{200B}', '\u{200C}', '\u{200D}', '\u{2060}', '\u{FEFF}', '\u{202A}', '\u{2066}', '\u{2069}', '\u{200E}', '\u{200F}', '\u{061C}', '\u{00AD}',
            '\u{E0041}', '\u{2028}',
        ];
        for c in hidden {
            let code = format!("U+{:04X}", c as u32);
            assert!(invisible(c), "{code}");
            assert!(forms(block(&format!("docker run{c} proxy"))).unwrap_err().contains(&code), "text with {code}");
            assert!(forms(json!({"commands": [{"label": format!("Copy{c}"), "text": "x"}]})).is_err(), "label with {code}");
            assert!(forms(json!({"commands": [{"label": "a", "text": "x", "note": format!("n{c}")}]})).is_err(), "note with {code}");
        }
        for c in ['\r', '\u{0}', '\u{1B}', '\u{7F}', '\u{85}'] {
            assert!(forms(block(&format!("a{c}b"))).is_err(), "text with control U+{:04X}", c as u32);
        }
        assert!(forms(block("one\r\ntwo")).is_err(), "CRLF line breaks are refused");
        assert!(forms(json!({"commands": [{"label": "a", "text": "x", "note": "two\nlines"}]})).is_err(), "a note is one line");
        assert!(forms(block("line\n\tindented — ünïcode ✓ 日本")).is_ok());
        assert!(!invisible(' ') && !invisible('é') && !invisible('—'));
    }

    #[test]
    fn this_mac_is_the_only_placeholder() {
        assert_eq!(placeholders("a {thisMac} ${HOME} $${X} {{.Names}} {x1_y} {1} { a } {"), vec!["{thisMac}", "{x1_y}"]);
        for typo in ["{thismac}", "{thisMAC}", "{mac}", "{this_mac}"] {
            let err = forms(block(&format!("ALLOW={typo}"))).unwrap_err();
            assert!(err.contains(typo) && err.contains("{thisMac}"), "{err}");
        }
        for fine in ["ALLOW={thisMac}", "echo ${HOME} $$PATH", "docker ps --format '{{.Names}}'", "json: {\"a\": 1}", "{ }"] {
            assert!(forms(block(fine)).is_ok(), "{fine}");
        }
    }
}
