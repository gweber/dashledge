//! Bundled widgets that became first-party plugins. When a bundled widget retires in
//! favour of a plugin from dashledge-official-plugins, Settings moves each saved
//! connection's credential to the plugin once the user has installed it from the Plugin
//! Directory (`ui/upgrade-handoff.js`). The credential never passes through JavaScript.
use tauri::Manager;

/// (retired bundled kind, the first-party plugin that replaced it). Keep in step with
/// `handoffs` in `ui/upgrade-handoff.js`; `tests/upgrade-handoff.test.mjs` checks they agree.
pub(crate) const HANDOFFS: &[(&str, &str)] = &[("proxmox", "plugin.dashledge.proxmox"), ("unraid", "plugin.dashledge.unraid"), ("weather", "plugin.dashledge.weather"), ("emby", "plugin.dashledge.emby"), ("omlx", "plugin.dashledge.omlx")];

/// Refuses any pair the table doesn't list, and any target that isn't the copy the Plugin
/// Directory installed: a package from a file or an unpacked folder with the same ID never
/// inherits the bundled widget's credential.
fn allowed(table: &[(&str, &str)], from: &str, to: &str, here: Option<(&str, &str)>, from_directory: Option<&str>) -> Result<(), String> {
    if !table.iter().any(|(f, t)| *f == from && *t == to) || !to.starts_with("plugin.dashledge.") {
        return Err("That widget has no plugin to hand over to.".into());
    }
    match (here, from_directory) {
        (Some(("installed", version)), Some(recorded)) if version == recorded => Ok(()),
        _ => Err("Install it from the Plugin Directory first.".into()),
    }
}

/// Move the credential saved for `from` at `address` to the plugin `to`. Returns whether
/// the plugin now holds one there. Running it again changes nothing.
#[tauri::command]
pub fn handoff_credential(window: tauri::WebviewWindow, app: tauri::AppHandle, from: String, to: String, address: String) -> Result<bool, String> {
    crate::package_store::settings_only(&window)?;
    let here = crate::package_store::lookup_any(&to).map(|(p, _)| (p.origin, p.manifest.version.unwrap_or_default()));
    let record = crate::marketplace::load(&app.path().app_local_data_dir().map_err(|e| e.to_string())?);
    allowed(HANDOFFS, &from, &to, here.as_ref().map(|(o, v)| (*o, v.as_str())), record.installed.get(&to).map(|i| i.version.as_str()))?;
    let base = crate::connections::endpoint_for(&to, &address)?;
    let held = crate::vault::hand_over(&from, &to, &base)?;
    crate::widget_host::invalidate(&to, &base);
    crate::sessions::forget(&to, &base);
    Ok(held)
}

#[cfg(test)]
mod tests {
    use super::*;
    const TABLE: &[(&str, &str)] = &[("proxmox", "plugin.dashledge.proxmox")];

    #[test]
    fn only_a_listed_pair_installed_from_the_plugin_directory_receives_a_credential() {
        let ok = |here, recorded| allowed(TABLE, "proxmox", "plugin.dashledge.proxmox", here, recorded);
        assert!(ok(Some(("installed", "1.0.0")), Some("1.0.0")).is_ok());
        // From a file: installed, but not the version the Plugin Directory recorded.
        assert!(ok(Some(("installed", "1.0.0")), None).is_err());
        assert!(ok(Some(("installed", "1.0.1")), Some("1.0.0")).is_err());
        // An author's unpacked folder with the same ID.
        assert!(ok(Some(("unpacked", "1.0.0")), Some("1.0.0")).is_err());
        assert!(ok(None, Some("1.0.0")).is_err());
        // Pairs the table doesn't list, or a target outside Dashledge's own plugins.
        assert!(allowed(TABLE, "emby", "plugin.dashledge.proxmox", Some(("installed", "1.0.0")), Some("1.0.0")).is_err());
        assert!(allowed(TABLE, "proxmox", "plugin.dashledge.emby", Some(("installed", "1.0.0")), Some("1.0.0")).is_err());
        assert!(allowed(&[("proxmox", "plugin.someone.proxmox")], "proxmox", "plugin.someone.proxmox", Some(("installed", "1.0.0")), Some("1.0.0")).is_err());
    }

    #[test]
    fn the_shipped_table_hands_proxmox_only_to_the_plugin_directory_copy() {
        let to = |here, recorded| allowed(HANDOFFS, "proxmox", "plugin.dashledge.proxmox", here, recorded);
        assert!(to(Some(("installed", "1.0.1")), Some("1.0.1")).is_ok());
        assert!(to(Some(("unpacked", "1.0.1")), Some("1.0.1")).is_err());
        assert!(to(Some(("installed", "1.0.1")), None).is_err());
        // Nothing else of the old kind's, and no other bundled widget, may move yet.
        assert!(allowed(HANDOFFS, "proxmox", "plugin.dashledge.emby", Some(("installed", "1.0.0")), Some("1.0.0")).is_err());
        assert!(allowed(HANDOFFS, "emby", "plugin.dashledge.proxmox", Some(("installed", "1.0.1")), Some("1.0.1")).is_err());
    }

    #[test]
    fn the_shipped_table_hands_unraid_only_to_the_plugin_directory_copy() {
        let to = |here, recorded| allowed(HANDOFFS, "unraid", "plugin.dashledge.unraid", here, recorded);
        assert!(to(Some(("installed", "1.0.0")), Some("1.0.0")).is_ok());
        assert!(to(Some(("unpacked", "1.0.0")), Some("1.0.0")).is_err());
        assert!(to(Some(("installed", "1.0.0")), None).is_err());
        assert!(allowed(HANDOFFS, "unraid", "plugin.dashledge.proxmox", Some(("installed", "1.0.1")), Some("1.0.1")).is_err());
        assert!(allowed(HANDOFFS, "proxmox", "plugin.dashledge.unraid", Some(("installed", "1.0.0")), Some("1.0.0")).is_err());
    }

    #[test]
    fn the_shipped_table_hands_weather_only_to_its_plugin() {
        // Weather has no credential to move, but its pair must still be listed for the JS table.
        assert!(allowed(HANDOFFS, "weather", "plugin.dashledge.weather", Some(("installed", "1.0.0")), Some("1.0.0")).is_ok());
        assert!(allowed(HANDOFFS, "weather", "plugin.dashledge.weather", Some(("unpacked", "1.0.0")), Some("1.0.0")).is_err());
        assert!(allowed(HANDOFFS, "weather", "plugin.dashledge.weather-example", Some(("installed", "1.0.0")), Some("1.0.0")).is_err());
    }

    #[test]
    fn the_shipped_table_hands_emby_only_to_the_plugin_directory_copy() {
        let to = |here, recorded| allowed(HANDOFFS, "emby", "plugin.dashledge.emby", here, recorded);
        assert!(to(Some(("installed", "1.0.0")), Some("1.0.0")).is_ok());
        assert!(to(Some(("unpacked", "1.0.0")), Some("1.0.0")).is_err());
        assert!(to(Some(("installed", "1.0.0")), None).is_err());
    }

    #[test]
    fn the_shipped_table_hands_omlx_only_to_the_plugin_directory_copy() {
        let to = |here, recorded| allowed(HANDOFFS, "omlx", "plugin.dashledge.omlx", here, recorded);
        assert!(to(Some(("installed", "1.0.0")), Some("1.0.0")).is_ok());
        assert!(to(Some(("unpacked", "1.0.0")), Some("1.0.0")).is_err());
        assert!(to(Some(("installed", "1.0.0")), None).is_err());
        assert!(allowed(HANDOFFS, "omlx", "plugin.dashledge.proxmox", Some(("installed", "1.0.1")), Some("1.0.1")).is_err());
    }
}
