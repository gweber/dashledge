//! `languages.json`, an optional file beside `widget.json`: the manifest's own texts (title,
//! description, settings, connection form) in other languages. It's a file of its own
//! because the manifest refuses fields it doesn't know, so a package with it still installs
//! in a Dashledge that can't read it, which shows the manifest's texts as they are.
//!
//! ```json
//! {"base": "en", "de": {"Refresh every": "Aktualisieren alle"}, "es": {"Refresh every": "Actualizar cada"}}
//! ```
//!
//! `base` is the language `widget.json` is written in. Each other key is a language, and its
//! table maps a text exactly as `widget.json` has it to its translation. `ui/package-languages.js`
//! picks the language and leaves a text without a translation as it is.
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

pub const FILE: &str = "languages.json";
const MAX_BYTES: usize = 256 * 1024;
const MAX_LANGUAGES: usize = 32;
const MAX_TEXTS: usize = 1000;
const MAX_TEXT: usize = 1000;

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Languages {
    pub base: String,
    #[serde(flatten)]
    pub tables: BTreeMap<String, BTreeMap<String, String>>,
}

/// `de`, `pt-br`: a language, and optionally a region or script, in lower case.
fn language(tag: &str) -> bool {
    let mut parts = tag.split('-');
    parts.next().is_some_and(|p| (2..=3).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase()))
        && parts.next().map_or(true, |p| (2..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        && parts.next().is_none()
}

/// Reads the file. `None` when it isn't Dashledge's: a package may keep a `languages.json` of
/// its own for its view, which has no `base`.
pub fn read(bytes: &[u8]) -> Result<Option<Languages>, String> {
    let Ok(Value::Object(mut raw)) = serde_json::from_slice(bytes) else { return Ok(None) };
    let Some(Value::String(base)) = raw.remove("base") else { return Ok(None) };
    if bytes.len() > MAX_BYTES {
        return Err(format!("{FILE} is larger than 256 KiB."));
    }
    if !language(&base) {
        return Err(format!("{FILE}: “base” is a language such as “en” or “pt-br”."));
    }
    if raw.len() > MAX_LANGUAGES {
        return Err(format!("{FILE} may hold at most {MAX_LANGUAGES} languages."));
    }
    let mut tables = BTreeMap::new();
    for (tag, table) in raw {
        if !language(&tag) || tag == base {
            return Err(format!("{FILE}: “{tag}” isn’t a language other than “base”, such as “de” or “pt-br”."));
        }
        let table: BTreeMap<String, String> =
            serde_json::from_value(table).map_err(|_| format!("{FILE}: “{tag}” maps each text to its translation."))?;
        if table.len() > MAX_TEXTS {
            return Err(format!("{FILE}: “{tag}” may hold at most {MAX_TEXTS} texts."));
        }
        for text in table.values() {
            if text.trim().is_empty() || text.chars().count() > MAX_TEXT || text.chars().any(char::is_control) {
                return Err(format!("{FILE}: every “{tag}” text is one line of 1–{MAX_TEXT} characters."));
            }
        }
        tables.insert(tag, table);
    }
    Ok(Some(Languages { base, tables }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_languages_file_reads_back_as_it_was_written() {
        let file = br#"{"base":"de","en":{"Sprache":"Language"},"pt-br":{"Sprache":"Idioma"}}"#;
        let languages = read(file).unwrap().unwrap();
        assert_eq!((languages.base.as_str(), languages.tables["en"]["Sprache"].as_str()), ("de", "Language"));
        assert_eq!(serde_json::to_value(&languages).unwrap(), serde_json::from_slice::<Value>(file).unwrap());
    }

    #[test]
    fn a_packages_own_file_of_that_name_is_left_alone() {
        for own in [r#"["en","de"]"#, r#"{"en":{"nested":{"a":"b"}}}"#, r#"{"base":["en"]}"#, "not json"] {
            assert_eq!(read(own.as_bytes()), Ok(None), "{own}");
        }
    }

    #[test]
    fn mistakes_are_named() {
        for bad in [
            r#"{"base":"German"}"#,
            r#"{"base":"de","EN":{}}"#,
            r#"{"base":"de","de":{}}"#,
            r#"{"base":"de","en":["Language"]}"#,
            r#"{"base":"de","en":{"Sprache":""}}"#,
            r#"{"base":"de","en":{"Sprache":"two\nlines"}}"#,
        ] {
            assert!(read(bad.as_bytes()).unwrap_err().starts_with(FILE), "{bad}");
        }
    }
}
