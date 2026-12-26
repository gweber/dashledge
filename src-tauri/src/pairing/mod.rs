//! Pairing with devices that hand out a key when their button is pressed and show a
//! certificate no authority signed, such as a Philips Hue bridge (`auth: {"pair": …}`).
//!
//! Whichever certificate the device shows while the user pairs is remembered beside its key
//! in the vault, and from then on only a device that proves it holds that certificate gets
//! the key. A device found over Bonjour is saved by its `.local` name, so it is found again
//! after the router gives it another address, and the certificate shows it's the same one.
//!
//! `core.rs` decides, `device.rs` speaks to the device, `network.rs` searches for it. This
//! file has the commands of Settings and puts them together.
mod core;
mod device;
mod network;

use self::core::{searchable, secure, Found, Paired};
use self::device::{lock, Unpaired};
use crate::package_manifest::{Auth, Pair};
use reqwest::Url;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

pub(crate) use self::device::{client, failure};
#[cfg(test)]
pub(crate) use self::device::{first_seen, tests::device};

/// How long the user has to press the button.
const PATIENCE: Duration = if cfg!(test) { Duration::from_millis(400) } else { Duration::from_secs(60) };

/// A widget's pairing, for the connection type the form shows.
fn pair_of(kind: &str, source_type: Option<&str>) -> Result<Pair, String> {
    match crate::package_store::lookup(kind).and_then(|(info, _)| info.manifest.sources).map(|s| s.auth_for(source_type)) {
        Some(Auth::Pair(pair)) => Ok(pair),
        _ => Err("This widget doesn’t pair with a device.".into()),
    }
}
fn settings_only(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "settings" { Ok(()) } else { Err("Open Settings to pair a device.".into()) }
}
fn address_of(address: &str) -> Result<Url, String> {
    secure(crate::connections::endpoint(address)?)
}

/// Pairs with a device, for as long as the user has to press its button.
async fn pair_with(base: &Url, pair: &Pair, cancel: &Notify) -> Result<Paired, String> {
    let device = Unpaired::at(base, pair)?;
    tokio::select! {
        result = tokio::time::timeout(PATIENCE, core::ask(&device, pair)) => result.map_err(|_| "The button wasn’t pressed in time. Try again.")?,
        _ = cancel.notified() => Err("Pairing was cancelled.".into()),
    }
}

/// Pairings that wait for a button, by `kind|address`, so Cancel reaches the right one.
static WAITING: LazyLock<Mutex<HashMap<String, Arc<Notify>>>> = LazyLock::new(Default::default);

/// Pairs with the device at `address` and saves its key and certificate. Settings only.
#[tauri::command]
pub async fn device_pair(window: tauri::WebviewWindow, kind: String, source_type: Option<String>, address: String) -> Result<(), String> {
    settings_only(&window)?;
    let (pair, base) = (pair_of(&kind, source_type.as_deref())?, address_of(&address)?);
    let (account, cancel) = (format!("{kind}|{base}"), Arc::new(Notify::new()));
    if let Some(earlier) = lock(&WAITING).insert(account.clone(), cancel.clone()) {
        earlier.notify_one();
    }
    let result = pair_with(&base, &pair, &cancel).await;
    let mut waiting = lock(&WAITING);
    if waiting.get(&account).is_some_and(|c| Arc::ptr_eq(c, &cancel)) {
        waiting.remove(&account);
    }
    drop(waiting);
    let Paired { key, pin } = result?;
    crate::vault::set_paired(&kind, &base, key, pin)?;
    crate::widget_host::invalidate(&kind, &base);
    Ok(())
}

/// Ends a pairing that waits for the button.
#[tauri::command]
pub fn device_pair_cancel(window: tauri::WebviewWindow, kind: String, address: String) -> Result<(), String> {
    settings_only(&window)?;
    if let Some(cancel) = lock(&WAITING).remove(&format!("{kind}|{}", address_of(&address)?)) {
        cancel.notify_one();
    }
    Ok(())
}

/// Whether the device at this address is already paired.
#[tauri::command]
pub fn device_paired(window: tauri::WebviewWindow, kind: String, address: String) -> Result<bool, String> {
    settings_only(&window)?;
    let saved = crate::vault::get(&kind, &address_of(&address)?)?;
    Ok(saved.pin.is_some() && saved.key.is_some())
}

/// Looks for devices this widget pairs with, for the form's **Find device**.
#[tauri::command]
pub async fn device_find(window: tauri::WebviewWindow, kind: String, source_type: Option<String>) -> Result<Vec<Found>, String> {
    settings_only(&window)?;
    let service = searchable(pair_of(&kind, source_type.as_deref())?)?;
    tauri::async_runtime::spawn_blocking(move || core::find(&network::Bonjour, &service)).await.map_err(|_| "Couldn’t look for devices.")?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::net::TcpListener;

    fn pair() -> Pair {
        serde_json::from_value(json!({"path": "api", "body": {"app": "d"}, "key": "/0/success/username", "header": "x-device-key", "prompt": "Press it"})).unwrap()
    }
    fn block<T>(work: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(work)
    }

    #[test]
    fn the_key_comes_with_the_button_and_goes_only_to_the_paired_device() {
        let (base, heard) = device(vec![r#"[{"error":{"type":101}}]"#, r#"[{"success":{"username":"key-one"}}]"#, "{}"]);
        let Paired { key, pin } = block(pair_with(&base, &pair(), &Notify::new())).unwrap();
        assert_eq!((key.as_str(), pin.len()), ("key-one", 64));
        let get = |pin: &str, to: &Url| block(async { client(pin).unwrap().get(to.clone()).header("x-device-key", &key).send().await }).is_ok();
        assert!(get(&pin, &base) && get(&pin, &base));
        let (stranger, asked) = device(vec!["{}"]);
        assert!(!get(&pin, &stranger), "the same address, another certificate");
        let refused = block(async { client(&pin).unwrap().get(stranger.clone()).send().await }).unwrap_err();
        assert!(failure(&refused).starts_with("Another device answers"), "{refused:?}");
        assert!(asked.lock().unwrap().is_empty(), "the key never left");
        assert_eq!(*heard.lock().unwrap(), ["POST /api {\"app\":\"d\"} key=", "POST /api {\"app\":\"d\"} key=", "GET / key=key-one", "GET / key=key-one"]);
        assert!(!get(&pin, &Url::parse(&base.as_str().replace("https", "http")).unwrap()), "never without TLS");
    }

    #[test]
    fn pairing_ends_without_a_button_or_when_cancelled_and_names_the_cause() {
        let (base, _) = device(vec!["[]"]);
        assert_eq!(block(pair_with(&base, &pair(), &Notify::new())).unwrap_err(), "The button wasn’t pressed in time. Try again.");
        let cancel = Notify::new();
        cancel.notify_one();
        assert_eq!(block(pair_with(&base, &pair(), &cancel)).unwrap_err(), "Pairing was cancelled.");
        let (other, _) = device(vec!["<html>"]);
        assert_eq!(block(pair_with(&other, &pair(), &Notify::new())).unwrap_err(), "That isn’t the device this widget pairs with.");
        let gone = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
        assert!(block(pair_with(&Url::parse(&format!("https://{gone}/")).unwrap(), &pair(), &Notify::new())).unwrap_err().starts_with("The device doesn’t answer"));
    }
}
