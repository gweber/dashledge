//! Finding Lutron bridges on the network. Caseta Smart Bridges and RA3 processors
//! announce `_lutron._tcp` over Bonjour, with their system type in the TXT record. This
//! browses for it through `bonjour.rs` (DNS-SD on the Mac, multicast DNS elsewhere), so the
//! user picks their bridge instead of looking up its IP address. The bridge's `.local` name is what gets saved: it
//! keeps working when the router gives the bridge a new address.

use serde::Serialize;

use crate::bonjour::{browse_once, host_name, resolve, txt_value, BROWSE, LIMIT};

const SERVICE: &str = "_lutron._tcp";

/// What a bridge calls its system, in words.
fn system_label(systype: Option<&str>) -> String {
    match systype.unwrap_or("") {
        "SmartBridge" => "Caseta Smart Bridge".into(),
        s if s.starts_with("SmartBridge") => "Caseta Smart Bridge Pro".into(),
        s if s.contains("RadioRa3") || s.contains("RA3") => "RadioRA 3 processor".into(),
        s if s.contains("HWQS") => "HomeWorks processor".into(),
        "" => "Lutron bridge".into(),
        other => format!("Lutron {other}"),
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bridge {
    /// The `.local` name to save as the connection's address.
    pub host: String,
    pub label: String,
}

/// Browses for Lutron bridges for a few seconds. Blocking: run it off the main thread.
pub fn find() -> Result<Vec<Bridge>, String> {
    let found = browse_once(SERVICE, BROWSE).map_err(|_| "Couldn’t look for bridges on this network.".to_string())?;
    let mut bridges: Vec<Bridge> = Vec::new();
    for instance in found.iter().take(LIMIT) {
        let Some(out) = resolve(SERVICE, instance) else { continue };
        let Some(host) = out.host.as_deref().map(host_name) else { continue };
        // Each interface announces the same bridge; keep one.
        if bridges.iter().any(|b| b.host == host) {
            continue;
        }
        bridges.push(Bridge { label: system_label(txt_value(&out.txt, "SYSTYPE").as_deref()), host });
    }
    bridges.sort_by(|a, b| a.host.cmp(&b.host));
    Ok(bridges)
}

/// Looks for Lutron bridges, for the connection form's **Find bridge**. Settings only.
#[tauri::command]
pub async fn leap_discover(window: tauri::WebviewWindow) -> Result<Vec<Bridge>, String> {
    if window.label() != "settings" {
        return Err("Open Settings to look for a bridge.".into());
    }
    tauri::async_runtime::spawn_blocking(find).await.map_err(|_| "Couldn’t look for bridges.")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_names_read_as_the_form_shows_them() {
        assert_eq!(host_name("Lutron-01f32a29.local."), "lutron-01f32a29.local");
        assert_eq!(system_label(Some("SmartBridge")), "Caseta Smart Bridge");
        assert_eq!(system_label(None), "Lutron bridge");
    }

    /// Announces a bridge from this machine and finds it, the way a real bridge is found.
    #[test]
    fn a_bridge_announced_on_the_network_is_found_by_its_host() {
        let Some(_reg) = crate::bonjour::tests::announce("Campo-Deck Test Bridge", SERVICE, 22, &["SYSTYPE=SmartBridge"]) else { return };
        let found = find().unwrap();
        let me = crate::bonjour::tests::announced_host();
        assert!(found.iter().any(|b| b.host == me && b.label == "Caseta Smart Bridge"), "{me} in {found:?}");
    }
}


