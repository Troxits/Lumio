#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod my_tab_state;
mod my_tab_ranker;
mod my_tab_commands;
mod my_tab_enricher;
mod plugins;

use my_tab_commands::{my_tab_get_or_enrich, my_tab_get_state, my_tab_rank_titles, my_tab_save_rules, my_tab_upsert_title, TabManager};
use plugins::{export_plugins_profile, import_plugins_profile, import_plugins_folder_command, install_plugg, list_plugins, plugin_fetch, plugin_open_url, plugin_open_window, plugin_read_entry, plugin_register_webview_helper, plugin_set_host_rules, return_to_Lumio, set_plugin_license, toggle_plugin, uninstall_plugg, PluginManager};
use std::path::PathBuf;
use tauri::Manager;

fn ensure_mobile_token(base_dir: &std::path::Path) {
    let token_path = base_dir.join("mobile_token.txt");
    if !token_path.exists() {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
        let token = format!("{:016x}{:08x}", nanos, std::process::id());
        let _ = std::fs::write(&token_path, token);
    }
}

fn main() {
    tauri::Builder::default()
        .on_page_load(|window, payload| {
            let url = payload.url().to_string();
            let app_handle = window.app_handle();
            let Some(app) = app_handle.try_state::<PluginManager>() else { return; };
            let registry = app.load_public();
            for (key, script) in registry.webview_helpers.iter() {
                let Some((plugin_id, domain)) = key.split_once(':') else { continue; };
                let active = registry.plugins.get(plugin_id).map(|p| p.enabled).unwrap_or(false);
                if active && url.contains(domain) {
                    let _ = window.eval(script);
                }
            }
        })
        .setup(|app| {
            let base_dir = app.path_resolver().app_data_dir().unwrap_or_else(|| PathBuf::from("."));
            std::fs::create_dir_all(&base_dir).ok();
            ensure_mobile_token(&base_dir);

            let mut state_path = base_dir.clone();
            state_path.push("my_tab_state.json");
            app.manage(TabManager::new(state_path));
            app.manage(PluginManager::new(base_dir).map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            my_tab_get_state, my_tab_save_rules, my_tab_upsert_title, my_tab_rank_titles, my_tab_get_or_enrich,
            install_plugg, list_plugins, toggle_plugin, uninstall_plugg, set_plugin_license,
            plugin_fetch, plugin_read_entry, plugin_register_webview_helper, plugin_set_host_rules, plugin_open_window, plugin_open_url, return_to_Lumio,
            export_plugins_profile, import_plugins_profile, import_plugins_folder_command,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

