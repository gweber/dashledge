//! A connection's credential: how it goes on a request, and how anything a package reads
//! back is kept free of it. Only rules, on values.
use crate::package_manifest::{Auth, Login, LoginSession};
use reqwest::Url;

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
    pub(super) fn secrets(&self) -> Vec<&str> {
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
pub(super) fn scrub(text: &str, credential: Option<&Credential>, key: &str) -> String {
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

/// Headers a package may not set itself: credentials, the request's framing, and the
/// header its own credential uses. `Content-Type`, `Accept` and the like stay the package's.
/// Content codings are Rust's too: a compressed reply would carry an echoed credential
/// past `scrub` as bytes the package inflates itself.
pub(super) fn forbidden_header(name: &str, auth: &Auth) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(lower.as_str(), "authorization" | "cookie" | "host" | "x-emby-token" | "proxy-authorization" | "content-length"
        | "accept-encoding" | "te" | "connection" | "keep-alive" | "transfer-encoding" | "upgrade")
        || matches!(auth, Auth::Header { name: own, .. } if own.eq_ignore_ascii_case(name))
        || matches!(auth, Auth::Pair(pair) if pair.header.eq_ignore_ascii_case(name))
        || matches!(auth, Auth::Headers(own) if own.keys().any(|own| own.eq_ignore_ascii_case(name)))
        || matches!(auth, Auth::Login(Login { session: LoginSession::Token { header, .. }, .. }) if header.eq_ignore_ascii_case(name))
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

#[cfg(test)]
mod tests {
    use super::super::reach::same_origin;
    use super::*;
    use serde_json::json;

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
    fn an_echoed_credential_is_scrubbed_before_a_package_reads_it() {
        let credential = Credential::Query("apikey".into(), "abc/123+key".into());
        let location = "https://sab.local/api?mode=queue&apikey=abc%2F123%2Bkey";
        assert_eq!(scrub(location, Some(&credential), "abc/123+key"), "https://sab.local/api?mode=queue&apikey=[credential]");
        assert_eq!(scrub("{\"apikey\": \"abc/123+key\"}", Some(&credential), "abc/123+key"), "{\"apikey\": \"[credential]\"}");
        assert_eq!(scrub("a 1 b", Some(&Credential::Query("k".into(), "1".into())), "1"), "a 1 b", "short values are left alone");
    }
}
