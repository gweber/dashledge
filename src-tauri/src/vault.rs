//! One encryption key, kept in the system's credential store (`keystore.rs`), for
//! all Dashledge connections. Concurrent processes lock the same file before
//! initialization and vault updates.
use ring::{
    aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM},
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

const SERVICE: &str = "Edge Workbench Connections";
const ACCOUNT: &str = "Local vault";
const HEADER: &[u8] = b"EWCV1";
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
const LOCKED: &str =
    "Keychain access was declined or is unavailable. Use Unlock connections in Settings to retry.";
#[cfg(target_os = "windows")]
const LOCKED: &str = "Windows Credential Manager declined access or is unavailable. Use Unlock connections in Settings to retry.";
#[cfg(target_os = "linux")]
const LOCKED: &str = "The system keyring declined access or isn't running. Start GNOME Keyring or KWallet, then use Unlock connections in Settings to retry.";
const UNSUPPORTED: &str = "Saved connections aren't available on this system yet.";
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
const MISSING_KEY: &str = "The Keychain key for the existing Campo-Deck vault is missing.";
#[cfg(target_os = "windows")]
const MISSING_KEY: &str = "The Credential Manager key for the existing Campo-Deck vault is missing.";
#[cfg(target_os = "linux")]
const MISSING_KEY: &str = "The keyring key for the existing Campo-Deck vault is missing.";
#[cfg(target_os = "macos")]
const LEGACY_SECRET: &str = "dev.edgeworkbench.connections";
#[cfg(target_os = "macos")]
const LEGACY_CA: &str = "dev.edgeworkbench.proxmox-ca";

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Credential {
    pub key: Option<String>,
    pub ca: Option<String>,
    /// The username sent with the key, for Basic auth and sign-in forms. Vaults saved
    /// before it existed load with none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    /// An SNMPv3 connection's security level, protocols and privacy passphrase. The
    /// username is `user` and the authentication passphrase is `key`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snmp: Option<SnmpUsm>,
    /// SHA-256 of the one certificate a paired device may show (`pairing.rs`), in hex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// A music service's sign-in (`smapi.rs`), under `smapi://<service id>/<household>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub music: Option<crate::smapi::SignIn>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnmpUsm {
    /// `noAuthNoPriv`, `authNoPriv` or `authPriv`.
    pub level: String,
    /// Such as `SHA-256`; empty at noAuthNoPriv.
    #[serde(default)]
    pub auth_protocol: String,
    /// Such as `AES-128`; empty below authPriv.
    #[serde(default)]
    pub priv_protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priv_key: Option<String>,
}
type Entries = BTreeMap<String, Credential>;
enum Session {
    New,
    Open(LessSafeKey),
    Denied,
}
impl Session {
    fn unlock(
        &mut self,
        load: impl FnOnce() -> Result<LessSafeKey, String>,
    ) -> Result<&LessSafeKey, String> {
        if matches!(self, Self::New) {
            match load() {
                Ok(key) => *self = Self::Open(key),
                Err(error) => {
                    if error == LOCKED {
                        *self = Self::Denied
                    }
                    return Err(error);
                }
            }
        }
        match self {
            Self::Open(key) => Ok(key),
            _ => Err(LOCKED.into()),
        }
    }
}
static SESSION: Mutex<Session> = Mutex::new(Session::New);

/// The app's local data folder: `~/Library/Application Support/dev.edgeworkbench.desktop` on
/// the Mac, `~/.local/share/…` on Linux and `%LOCALAPPDATA%\…` on Windows. Local, not
/// roaming, because the key stays on this computer (`keystore.rs`): a vault that roamed to
/// another PC would arrive without its key.
fn directory() -> Result<PathBuf, String> {
    dirs::data_local_dir()
        .map(|d| d.join("dev.edgeworkbench.desktop"))
        .ok_or("Home folder unavailable".into())
}
fn session_key(existing: bool) -> Result<LessSafeKey, String> {
    use crate::keystore::{self, Error};
    let bytes = match keystore::read(SERVICE, ACCOUNT) {
        Ok(data) => data,
        Err(Error::NotFound) if !existing => {
            let mut data = vec![0; 32];
            SystemRandom::new()
                .fill(&mut data)
                .map_err(|_| "Cannot generate a vault key")?;
            keystore::write(SERVICE, ACCOUNT, &data).map_err(|e| match e {
                Error::Unsupported => UNSUPPORTED,
                _ => LOCKED,
            })?;
            data
        }
        Err(Error::NotFound) => {
            return Err(MISSING_KEY.into())
        }
        Err(Error::Locked) => return Err(LOCKED.into()),
        Err(Error::Unsupported) => return Err(UNSUPPORTED.into()),
    };
    UnboundKey::new(&AES_256_GCM, &bytes)
        .map(LessSafeKey::new)
        .map_err(|_| "Invalid Campo-Deck vault key".into())
}
fn decode(key: &LessSafeKey, raw: &[u8]) -> Result<Entries, String> {
    let payload = raw
        .strip_prefix(HEADER)
        .ok_or("Unrecognized connection vault")?;
    let (nonce, ciphertext) = payload
        .split_at_checked(12)
        .ok_or("Incomplete connection vault")?;
    let mut buffer = ciphertext.to_vec();
    let data = key
        .open_in_place(
            Nonce::try_assume_unique_for_key(nonce).map_err(|_| "Invalid vault nonce")?,
            Aad::from(HEADER),
            &mut buffer,
        )
        .map_err(|_| "Cannot authenticate the connection vault")?;
    serde_json::from_slice(data).map_err(|_| "Invalid connection vault".into())
}
fn save(path: &Path, key: &LessSafeKey, entries: &Entries) -> Result<(), String> {
    let mut nonce = [0; 12];
    SystemRandom::new()
        .fill(&mut nonce)
        .map_err(|_| "Cannot generate a vault nonce")?;
    let mut data = serde_json::to_vec(entries).map_err(|_| "Cannot encode credentials")?;
    key.seal_in_place_append_tag(
        Nonce::assume_unique_for_key(nonce),
        Aad::from(HEADER),
        &mut data,
    )
    .map_err(|_| "Cannot protect credentials")?;
    let mut file = tempfile::NamedTempFile::new_in(path.parent().ok_or("Missing vault directory")?)
        .map_err(|e| e.to_string())?;
    file.write_all(HEADER)
        .and_then(|_| file.write_all(&nonce))
        .and_then(|_| file.write_all(&data))
        .and_then(|_| file.as_file().sync_all())
        .map_err(|e| e.to_string())?;
    file.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
fn transaction<T>(operation: impl FnOnce(&mut Entries) -> Result<T, String>) -> Result<T, String> {
    let mut session = SESSION.lock().unwrap();
    if matches!(*session, Session::Denied) {
        return Err(LOCKED.into());
    }
    let dir = directory()?;
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let lock = options
        .open(dir.join("connections.lock"))
        .map_err(|e| e.to_string())?;
    lock.lock().map_err(|e| e.to_string())?;
    let path = dir.join("connections.vault");
    let raw = match fs::read(&path) {
        Ok(raw) => Some(raw),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.to_string()),
    };
    let key = session.unlock(|| session_key(raw.is_some()))?;
    let mut entries = match raw {
        Some(raw) => decode(key, &raw)?,
        None => Entries::new(),
    };
    let before = entries.clone();
    let result = operation(&mut entries)?;
    if entries != before {
        save(&path, key, &entries)?;
    }
    Ok(result)
}

fn id(kind: &str, base: &reqwest::Url) -> String {
    let address = if kind == "json" {
        base.as_str()
    } else {
        base.as_str().trim_end_matches('/')
    };
    format!("{kind}|{address}")
}
// Older Dashledge versions stored tokens and certificates separately in Keychain.
// They only ever ran on the Mac, so elsewhere there's nothing to bring over.
#[cfg(not(target_os = "macos"))]
fn legacy(_kind: &str, _base: &reqwest::Url, _interactive: bool) -> Result<Credential, String> {
    Ok(Credential::default())
}
#[cfg(target_os = "macos")]
fn legacy(
    kind: &str,
    base: &reqwest::Url,
    interactive: bool,
) -> Result<Credential, String> {
    use security_framework::{
        os::macos::keychain::SecKeychain, passwords::get_generic_password,
    };
    let _quiet = if interactive {
        None
    } else {
        Some(
            SecKeychain::disable_user_interaction()
                .map_err(|_| "Cannot check previous credentials silently")?,
        )
    };
    let read = |service: &str, account: &str| -> Result<Option<String>, String> {
        match get_generic_password(service,account){
            Ok(bytes)=>String::from_utf8(bytes).map(Some).map_err(|_|"Invalid saved credential".into()),
            Err(e) if e.code()==-25300=>Ok(None),
            Err(_)=>Err("The previous credential needs approval. Choose Recover previous credential in widget settings.".into()),
        }
    };
    let mut key = None;
    for account in crate::connections::account_ids(kind, base) {
        match read(LEGACY_SECRET, &account) {
            Ok(Some(value)) => {
                key = Some(value);
                break;
            }
            Ok(None) => {}
            Err(error) => return Err(error),
        }
    }
    let ca = if kind == "proxmox" {
        read(LEGACY_CA, base.as_str())?
    } else {
        None
    };
    Ok(Credential { key, ca, user: None, snmp: None, pin: None, music: None })
}

pub fn get(kind: &str, base: &reqwest::Url) -> Result<Credential, String> {
    transaction(|entries| {
        let account = id(kind, base);
        if let Some(value) = entries.get(&account) {
            return Ok(value.clone());
        }
        let credential = legacy(kind, base, false)?;
        entries.insert(account, credential.clone());
        Ok(credential)
    })
}
/// Replace a connection's token. A new token keeps the saved CA certificate; an empty
/// one forgets the whole credential, as when the connection is removed.
fn apply_secret(value: &mut Credential, secret: String) {
    if secret.is_empty() {
        *value = Credential::default()
    } else {
        value.key = Some(secret)
    }
}
/// Save or remove a connection's CA certificate, keeping its token.
fn apply_ca(value: &mut Credential, ca: Option<String>) {
    value.ca = ca;
}
/// Save or remove a connection's SNMPv3 settings, keeping its username and key.
fn apply_snmp(value: &mut Credential, snmp: Option<SnmpUsm>) {
    value.snmp = snmp;
}
/// Save or remove a connection's username, keeping its token and certificate.
fn apply_user(value: &mut Credential, user: Option<String>) {
    value.user = user.filter(|u| !u.is_empty());
}
pub fn set(kind: &str, base: &reqwest::Url, secret: String) -> Result<(), String> {
    if !secret.is_empty() {
        // Migrate any legacy entry first, so a new token keeps its CA.
        get(kind, base)?;
    }
    transaction(|entries| {
        apply_secret(entries.entry(id(kind, base)).or_default(), secret);
        Ok(())
    })
}
pub fn set_user(kind: &str, base: &reqwest::Url, user: Option<String>) -> Result<(), String> {
    get(kind, base)?;
    transaction(|entries| {
        apply_user(entries.entry(id(kind, base)).or_default(), user);
        Ok(())
    })
}
pub fn set_snmp(kind: &str, base: &reqwest::Url, snmp: Option<SnmpUsm>) -> Result<(), String> {
    get(kind, base)?;
    transaction(|entries| {
        apply_snmp(entries.entry(id(kind, base)).or_default(), snmp);
        Ok(())
    })
}
pub fn set_ca(kind: &str, base: &reqwest::Url, ca: Option<String>) -> Result<(), String> {
    get(kind, base)?;
    transaction(|entries| {
        apply_ca(entries.entry(id(kind, base)).or_default(), ca);
        Ok(())
    })
}
/// Save what pairing with a device gave: its key and its certificate's fingerprint.
pub fn set_paired(kind: &str, base: &reqwest::Url, key: String, pin: String) -> Result<(), String> {
    transaction(|entries| {
        entries.insert(id(kind, base), Credential { key: Some(key), pin: Some(pin), ..Credential::default() });
        Ok(())
    })
}
/// Move a retired bundled widget's saved credential to the plugin that replaced it, at the
/// same address: token, username, certificate and SNMP settings together. An entry the
/// plugin already has wins and the old one goes. Returns whether the plugin now holds a
/// credential there. Only `handoff.rs` calls it, after checking the pair and the package.
pub(crate) fn hand_over(from: &str, to: &str, base: &reqwest::Url) -> Result<bool, String> {
    // Bring any legacy Keychain entry of the old kind into the vault first.
    get(from, base)?;
    transaction(|entries| Ok(move_entry(entries, &id(from, base), &id(to, base))))
}
fn move_entry(entries: &mut Entries, from: &str, to: &str) -> bool {
    let old = entries.remove(from);
    let held = |c: &Credential| c.key.is_some() || c.snmp.is_some();
    if entries.get(to).is_some_and(held) {
        return true;
    }
    match old.filter(held) {
        Some(credential) => {
            entries.insert(to.to_owned(), credential);
            true
        }
        None => false,
    }
}
/// Where a package's sign-in to a music service is kept: one entry per service and household.
fn music_base(id: u32, household: &str) -> Result<reqwest::Url, String> {
    if !crate::smapi::household_ok(household) {
        return Err("Name the household the sign-in is for.".into());
    }
    reqwest::Url::parse(&format!("smapi://{id}/{household}")).map_err(|_| "Name the household the sign-in is for.".to_string())
}
pub fn music_get(kind: &str, id: u32, household: &str) -> Result<Option<crate::smapi::SignIn>, String> {
    let base = music_base(id, household)?;
    transaction(|entries| Ok(entries.get(&self::id(kind, &base)).and_then(|c| c.music.clone())))
}
/// Keep a sign-in, or forget it with `None`.
pub fn music_put(kind: &str, id: u32, household: &str, sign_in: Option<crate::smapi::SignIn>) -> Result<(), String> {
    let base = music_base(id, household)?;
    transaction(|entries| {
        let account = self::id(kind, &base);
        match sign_in {
            Some(s) => entries.entry(account).or_default().music = Some(s),
            None => { entries.remove(&account); }
        }
        Ok(())
    })
}
/// A package's music-service sign-ins, as (service id, household), for Settings.
pub fn music_list(kind: &str) -> Result<Vec<(u32, String)>, String> {
    transaction(|entries| Ok(music_of(entries, kind)))
}
fn music_of(entries: &Entries, kind: &str) -> Vec<(u32, String)> {
    let prefix = format!("{kind}|smapi://");
    entries.iter()
        .filter(|(account, value)| account.starts_with(&prefix) && value.music.is_some())
        .filter_map(|(account, _)| {
            let (id, household) = account[prefix.len()..].split_once('/')?;
            Some((id.parse().ok()?, household.to_string()))
        })
        .collect()
}
/// Forget every music-service sign-in a package holds, as when it's uninstalled.
pub fn music_forget_all(kind: &str) -> Result<(), String> {
    let prefix = format!("{kind}|smapi://");
    transaction(|entries| {
        entries.retain(|account, _| !account.starts_with(&prefix));
        Ok(())
    })
}
pub fn music_set(kind: &str, id: u32, household: &str, sign_in: &crate::smapi::SignIn) -> Result<(), String> {
    music_put(kind, id, household, Some(sign_in.clone()))
}
#[tauri::command]
pub async fn unlock_connections() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        {
            let mut session = SESSION.lock().unwrap();
            if matches!(*session, Session::Denied) {
                *session = Session::New;
            }
        }
        transaction(|_| Ok(()))
    })
    .await
    .map_err(|_| "Unlock interrupted".to_string())?
}
#[tauri::command]
pub async fn recover_credential(
    window: tauri::WebviewWindow,
    kind: String,
    address: String,
) -> Result<(), String> {
    if window.label() != "settings" {
        return Err("Open Settings to recover a credential".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let base = crate::connections::endpoint(&address)?;
        transaction(|entries| {
            let value = legacy(&kind, &base, true)?;
            if value == Credential::default() {
                return Err("No previous credential found for this connection".into());
            }
            let item = entries.entry(id(&kind, &base)).or_default();
            if value.key.is_some() {
                item.key = value.key
            }
            if value.ca.is_some() {
                item.ca = value.ca
            }
            Ok(())
        })?;
        crate::widget_host::invalidate(&kind, &base);
        Ok(())
    })
    .await
    .map_err(|_| "Recovery interrupted".to_string())?
}
/// Opens a copy of this Mac's real vault with the key from the Keychain, read-only,
/// and prints only how many entries it holds. Run by hand after changing how the key
/// is read: `cargo test --lib real_vault -- --ignored --nocapture`.
#[cfg(all(test, target_os = "macos"))]
mod real_vault {
    use super::*;
    #[test]
    #[ignore]
    fn the_real_vault_opens_with_the_key_the_keystore_reads() {
        let copy = tempfile::tempdir().unwrap();
        let path = copy.path().join("connections.vault");
        fs::copy(directory().unwrap().join("connections.vault"), &path).unwrap();
        let key = session_key(true).expect("the vault key");
        let entries = decode(&key, &fs::read(&path).unwrap()).expect("the vault decrypts");
        println!("The vault opened: {} entries.", entries.len());
        assert!(!entries.is_empty());
    }
}

#[cfg(test)]
mod music_tests {
    use super::*;

    #[test]
    fn a_packages_music_sign_ins_are_listed_by_service_and_household_and_no_others() {
        let mut entries = Entries::default();
        let signed = |household: &str| Credential { music: Some(crate::smapi::SignIn { token: "t".into(), key: "k".into(), device_id: "d".into(), household: household.into() }), ..Default::default() };
        entries.insert(id("plugin.sonos", &music_base(12, "Sonos_A.1").unwrap()), signed("Sonos_A.1"));
        entries.insert(id("plugin.sonos", &music_base(204, "Sonos_B").unwrap()), signed("Sonos_B"));
        entries.insert(id("plugin.other", &music_base(12, "Sonos_A.1").unwrap()), signed("Sonos_A.1"));
        entries.insert("plugin.sonos|https://example".into(), Credential { key: Some("x".into()), ..Default::default() });
        let mut found = music_of(&entries, "plugin.sonos");
        found.sort();
        assert_eq!(found, vec![(12, "Sonos_A.1".to_string()), (204, "Sonos_B".to_string())]);
        assert!(music_base(12, "Sonos <x>").is_err());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(target_os = "macos")]
    #[test]
    fn the_vault_stays_in_the_same_folder_on_the_mac() {
        let home = dirs::home_dir().unwrap();
        assert_eq!(
            directory().unwrap(),
            home.join("Library/Application Support/dev.edgeworkbench.desktop")
        );
    }
    #[test]
    fn widgets_share_one_unlock_and_denial_suppresses_background_prompts() {
        let mut session = Session::New;
        session
            .unlock(|| {
                Ok(LessSafeKey::new(
                    UnboundKey::new(&AES_256_GCM, &[9; 32]).unwrap(),
                ))
            })
            .unwrap();
        for _ in 0..10 {
            assert!(session.unlock(|| panic!("duplicate Keychain read")).is_ok());
        }
        let mut session = Session::New;
        assert!(session.unlock(|| Err(LOCKED.into())).is_err());
        assert!(session.unlock(|| panic!("unexpected retry")).is_err());
    }
    #[test]
    fn a_locked_vault_names_the_system_s_own_credential_store() {
        let store = if cfg!(target_os = "windows") {
            "Credential Manager"
        } else if cfg!(target_os = "linux") {
            "keyring"
        } else {
            "Keychain"
        };
        assert!(LOCKED.contains(store), "{LOCKED}");
        assert!(MISSING_KEY.contains(store), "{MISSING_KEY}");
    }
    #[test]
    fn vault_roundtrip_keeps_certificates_and_detects_tampering() {
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &[17; 32]).unwrap());
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault");
        let mut entries = Entries::default();
        entries.insert(
            "proxmox|https://example".into(),
            Credential {
                key: Some("fixture-private".into()),
                ca: Some("fixture-ca".into()),
                user: Some("fixture-user".into()),
                pin: None, snmp: None,
                music: None,
            },
        );
        save(&path, &key, &entries).unwrap();
        let mut bytes = fs::read(path).unwrap();
        assert!(!bytes.windows(15).any(|w| w == b"fixture-private"));
        assert!(decode(&key, &bytes).unwrap() == entries);
        *bytes.last_mut().unwrap() ^= 1;
        assert!(decode(&key, &bytes).is_err());
    }
    #[test]
    fn a_hand_over_moves_the_whole_credential_once_and_never_overwrites_the_plugin_s_own() {
        let full = Credential { key: Some("tok".into()), ca: Some("pem".into()), user: Some("me".into()), snmp: None, pin: None, music: None };
        let mut entries = Entries::default();
        entries.insert("proxmox|https://pve.local:8006".into(), full.clone());
        assert!(move_entry(&mut entries, "proxmox|https://pve.local:8006", "plugin.dashledge.proxmox|https://pve.local:8006"));
        assert!(entries.get("plugin.dashledge.proxmox|https://pve.local:8006") == Some(&full));
        assert!(!entries.contains_key("proxmox|https://pve.local:8006"));
        // Running again changes nothing and still reports the plugin's credential.
        let after = entries.clone();
        assert!(move_entry(&mut entries, "proxmox|https://pve.local:8006", "plugin.dashledge.proxmox|https://pve.local:8006"));
        assert!(entries == after);
        // A credential the user already saved for the plugin is kept; the old one goes.
        let mine = Credential { key: Some("new".into()), ..Default::default() };
        entries.insert("plugin.dashledge.proxmox|https://b".into(), mine.clone());
        entries.insert("proxmox|https://b".into(), full);
        assert!(move_entry(&mut entries, "proxmox|https://b", "plugin.dashledge.proxmox|https://b"));
        assert!(entries.get("plugin.dashledge.proxmox|https://b") == Some(&mine));
        assert!(!entries.contains_key("proxmox|https://b"));
        // Nothing saved: nothing to move, and no empty entry appears.
        assert!(!move_entry(&mut entries, "proxmox|https://c", "plugin.dashledge.proxmox|https://c"));
        assert!(!entries.contains_key("plugin.dashledge.proxmox|https://c"));
    }
    #[test]
    fn a_new_token_keeps_the_certificate_and_only_remove_clears_it() {
        let mut value = Credential { key: Some("old".into()), ca: Some("pem".into()), user: None, snmp: None, pin: None, music: None };
        apply_secret(&mut value, "new".into());
        assert!(value == Credential { key: Some("new".into()), ca: Some("pem".into()), user: None, snmp: None, pin: None, music: None });
        apply_ca(&mut value, Some("pem-2".into()));
        assert!(value == Credential { key: Some("new".into()), ca: Some("pem-2".into()), user: None, snmp: None, pin: None, music: None });
        apply_ca(&mut value, None);
        assert!(value == Credential { key: Some("new".into()), ca: None, user: None, snmp: None, pin: None, music: None });
        apply_secret(&mut value, String::new());
        assert!(value == Credential::default());
    }
    #[test]
    fn a_username_is_kept_beside_the_token_and_old_vaults_still_load() {
        let mut value = Credential { key: Some("pass".into()), ca: None, user: None, snmp: None, pin: None, music: None };
        apply_user(&mut value, Some("admin".into()));
        assert!(value.user.as_deref() == Some("admin") && value.key.as_deref() == Some("pass"));
        apply_secret(&mut value, "new-pass".into());
        assert!(value.user.as_deref() == Some("admin"));
        apply_user(&mut value, Some(String::new()));
        assert!(value.user.is_none());
        // A vault written before usernames existed has no `user` field.
        let old: Entries = serde_json::from_str(r#"{"plugin.x|http://h":{"key":"k","ca":null}}"#).unwrap();
        assert!(old["plugin.x|http://h"].user.is_none());
        // And one without a username doesn't write the field.
        assert!(!serde_json::to_string(&old).unwrap().contains("user"));
        apply_user(&mut value, Some("admin".into()));
        apply_secret(&mut value, String::new());
        assert!(value == Credential::default());
    }
}

#[cfg(test)]
mod snmp_tests {
    use super::*;

    #[test]
    fn snmpv3_settings_sit_beside_the_key_and_old_vaults_still_load() {
        let usm = SnmpUsm { level: "authPriv".into(), auth_protocol: "SHA-256".into(), priv_protocol: "AES-128".into(), priv_key: Some("privacy-pass".into()) };
        let mut value = Credential { key: Some("auth-pass".into()), ca: None, user: Some("monitor".into()), snmp: None, pin: None, music: None };
        apply_snmp(&mut value, Some(usm.clone()));
        apply_secret(&mut value, "new-auth-pass".into());
        assert!(value.snmp.as_ref() == Some(&usm) && value.user.as_deref() == Some("monitor"), "a new key keeps the SNMPv3 settings");
        let saved = serde_json::to_string(&BTreeMap::from([("plugin.snmp|snmp://sw:161".to_string(), value.clone())])).unwrap();
        assert!(saved.contains("\"privProtocol\":\"AES-128\""));
        let back: Entries = serde_json::from_str(&saved).unwrap();
        assert!(back["plugin.snmp|snmp://sw:161"] == value);
        apply_snmp(&mut value, None);
        assert!(value.snmp.is_none() && value.key.as_deref() == Some("new-auth-pass"), "switching to v2c drops only the SNMPv3 block");
        let old: Entries = serde_json::from_str(r#"{"plugin.x|http://h":{"key":"k","ca":null,"user":"u"}}"#).unwrap();
        assert!(old["plugin.x|http://h"].snmp.is_none());
        assert!(!serde_json::to_string(&old).unwrap().contains("snmp"));
        apply_snmp(&mut value, Some(usm));
        apply_secret(&mut value, String::new());
        assert!(value == Credential::default(), "removing the connection forgets everything");
    }
}
