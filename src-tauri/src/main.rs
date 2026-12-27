#![cfg_attr(all(not(debug_assertions), target_os = "windows"), windows_subsystem = "windows")]

mod plugins;
mod discord;
mod portal;

use plugins::{
    import_plugins_folder_command, install_plugg, install_catalog_plugin, load_plugin_catalog, list_plugins, plugin_fetch, plugin_open_url,
    confirm_plugin_install, rollback_plugin_install,
    plugin_read_entry, toggle_plugin, uninstall_plugg, PluginManager,
};

fn main() {
    tauri::Builder::default()
        .manage(discord::DiscordPresence::new())
        .setup(|app| {
            let base_dir = app.path_resolver().app_data_dir().ok_or_else(|| {
                std::io::Error::new(std::io::ErrorKind::NotFound, "Lumio app data directory not found")
            })?;
            let manager = PluginManager::new(base_dir)
                .map_err(|error| std::io::Error::new(std::io::ErrorKind::Other, error))?;
            use tauri::Manager;
            app.manage(manager);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            import_plugins_folder_command,
            install_plugg,
            load_plugin_catalog,
            install_catalog_plugin,
            confirm_plugin_install,
            rollback_plugin_install,
            discord::discord_presence,
            list_plugins,
            plugin_fetch,
            plugin_open_url,
            portal::open_plugin_portal,
            portal::resize_plugin_portal,
            portal::close_plugin_portal,
            portal::navigate_plugin_portal,
            plugin_read_entry,
            toggle_plugin,
            uninstall_plugg,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
