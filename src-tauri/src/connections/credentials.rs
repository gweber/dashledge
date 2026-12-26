//! What Settings may save as a connection's credentials. Only rules: what is already saved
//! comes as a value.
use crate::snmp::usm::{AuthProtocol, Level, PrivProtocol, MAX_PASSPHRASE, MIN_PASSPHRASE};
use crate::vault::SnmpUsm;

pub(super) fn check_user(user: &str) -> Result<(), String> {
    if user.len() > 256 || user.chars().any(char::is_control) {
        return Err("Enter a username of up to 256 characters.".into());
    }
    Ok(())
}

/// The SNMPv3 part of a connection's form.
pub(super) struct UsmForm {
    pub level: String,
    pub auth: String,
    pub privacy: String,
    /// Empty or none keeps the saved one.
    pub passphrase: Option<String>,
}
impl UsmForm {
    /// What to save: only what the level uses, with the saved privacy passphrase when the
    /// form brings none.
    pub fn settings(self, saved: Option<String>) -> Result<SnmpUsm, String> {
        let level = Level::parse(&self.level)?;
        let (signs, hides) = (level != Level::NoAuthNoPriv, level == Level::AuthPriv);
        if signs {
            AuthProtocol::parse(&self.auth)?;
        }
        if hides {
            PrivProtocol::parse(&self.privacy)?;
        }
        let typed = self.passphrase.filter(|p| !p.is_empty());
        if typed.as_ref().is_some_and(|p| !(MIN_PASSPHRASE..=MAX_PASSPHRASE).contains(&p.len())) {
            return Err(format!("The SNMPv3 privacy passphrase must be {MIN_PASSPHRASE}–{MAX_PASSPHRASE} characters."));
        }
        let key = typed.or(saved);
        if hides && key.is_none() {
            return Err("Enter the SNMPv3 privacy passphrase.".into());
        }
        let keep = |on: bool, text: String| if on { text } else { String::new() };
        Ok(SnmpUsm { level: self.level, auth_protocol: keep(signs, self.auth), priv_protocol: keep(hides, self.privacy), priv_key: key.filter(|_| hides) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(level: &str, passphrase: Option<&str>) -> UsmForm {
        UsmForm { level: level.into(), auth: "SHA-256".into(), privacy: "AES-128".into(), passphrase: passphrase.map(Into::into) }
    }
    #[test]
    fn a_level_keeps_only_what_it_uses() {
        let parts = |level| form(level, Some("long enough")).settings(None).map(|u| (u.auth_protocol, u.priv_protocol, u.priv_key)).unwrap();
        assert_eq!(parts("noAuthNoPriv"), ("".into(), "".into(), None));
        assert_eq!(parts("authNoPriv"), ("SHA-256".into(), "".into(), None));
        assert_eq!(parts("authPriv"), ("SHA-256".into(), "AES-128".into(), Some("long enough".into())));
    }
    #[test]
    fn an_empty_passphrase_keeps_the_saved_one_and_privacy_needs_one() {
        let key = |typed, saved: Option<&str>| form("authPriv", typed).settings(saved.map(Into::into)).map(|u| u.priv_key.unwrap());
        assert_eq!(key(Some(""), Some("saved one")).unwrap(), "saved one");
        assert_eq!(key(Some("a new one"), Some("saved one")).unwrap(), "a new one");
        assert!(key(None, None).unwrap_err().starts_with("Enter the SNMPv3"));
        assert!(key(Some("short"), Some("saved one")).unwrap_err().contains("must be"));
        assert!(form("everything", None).settings(None).is_err());
    }
    #[test]
    fn a_username_is_short_and_plain() {
        assert!(check_user("").is_ok() && check_user(&"u".repeat(256)).is_ok());
        assert!(check_user(&"u".repeat(257)).is_err() && check_user("a\nb").is_err());
    }
}
