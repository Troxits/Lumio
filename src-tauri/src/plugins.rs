use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State, WindowBuilder, WindowUrl};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    pub nsfw: bool,
    pub sha256: String,
    pub allowed_domains: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct PluginRegistry {
    pub plugins: HashMap<String, PluginInfo>,
    pub webview_helpers: HashMap<String, String>,
    pub host_rules: Vec<String>,
}


pub struct PluginManager {
    pub plugins_dir: PathBuf,
    pub registry_path: PathBuf,
}

impl PluginManager {
    pub fn new(base_dir: PathBuf) -> Result<Self, String> {
        let plugins_dir = base_dir.join("plugins");
        fs::create_dir_all(&plugins_dir).map_err(|e| e.to_string())?;
        let registry_path = base_dir.join("plugins.json");
        Ok(Self { plugins_dir, registry_path })
    }
    pub fn load_public(&self) -> PluginRegistry {
        fs::read_to_string(&self.registry_path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }
    fn load(&self) -> PluginRegistry {
        self.load_public()
    }
    fn save(&self, registry: &PluginRegistry) -> Result<(), String> {
        fs::write(&self.registry_path, serde_json::to_string_pretty(registry).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    Ok(format!("{:x}", Sha256::digest(fs::read(path).map_err(|e| e.to_string())?)))
}

fn install_file(manager: &PluginManager, source: &Path) -> Result<PluginInfo, String> {
    let sha = sha256_file(source)?;
    let file = fs::File::open(source).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("Invalid plugg archive: {e}"))?;
    let mut manifest = String::new();
    zip.by_name("manifest.json").map_err(|_| "manifest.json is required")?.read_to_string(&mut manifest).map_err(|e| e.to_string())?;
    let manifest_value: serde_json::Value = serde_json::from_str(&manifest).map_err(|e| e.to_string())?;
    let id = manifest_value["id"].as_str().ok_or("manifest id is required")?.to_string();
    if id.is_empty() || id.contains('/') || id.contains('\\') { return Err("Invalid plugin id".into()); }
    let name = manifest_value["name"].as_str().unwrap_or(&id).to_string();
    let version = manifest_value["version"].as_str().unwrap_or("1.0.0").to_string();
    let nsfw = manifest_value["nsfw"].as_bool().unwrap_or(false);
    let allowed_domains = manifest_value["allowedDomains"].as_array()
        .map(|a| a.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();

    let destination = manager.plugins_dir.join(format!("{id}.plugg"));
    fs::copy(source, &destination).map_err(|e| e.to_string())?;
    let info = PluginInfo { id: id.clone(), name, version, enabled: true, nsfw, sha256: sha, allowed_domains };
    let mut registry = manager.load(); registry.plugins.insert(id, info.clone()); manager.save(&registry)?;
    Ok(info)
}

#[tauri::command]
pub fn install_plugg(state: State<'_, PluginManager>, path: String) -> Result<PluginInfo, String> {
    install_file(&state, Path::new(&path))
}




pub fn import_plugins_folder(manager: &PluginManager, folder: &Path) -> Result<Vec<PluginInfo>, String> {
    let mut installed = Vec::new();
    for entry in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("plugg")).unwrap_or(false) {
            if let Ok(info) = install_file(manager, &path) { installed.push(info); }
        }
    }
    Ok(installed)
}

#[tauri::command]
pub fn import_plugins_folder_command(state: State<'_, PluginManager>, path: String) -> Result<Vec<PluginInfo>, String> {
    import_plugins_folder(&state, Path::new(&path))
}

#[tauri::command]
pub fn list_plugins(state: State<'_, PluginManager>) -> Result<Vec<PluginInfo>, String> {
    let mut items: Vec<_> = state.load().plugins.into_values().collect();
    items.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(items)
}


#[tauri::command]
pub fn toggle_plugin(state: State<'_, PluginManager>, plugin_id: String, enabled: bool) -> Result<(), String> {
    let mut registry = state.load();
    if let Some(plugin) = registry.plugins.get_mut(&plugin_id) { plugin.enabled = enabled; }
    state.save(&registry)
}

#[tauri::command]
pub fn uninstall_plugg(state: State<'_, PluginManager>, plugin_id: String) -> Result<(), String> {
    let mut registry = state.load();
    registry.plugins.remove(&plugin_id);
    registry.webview_helpers.retain(|key, _| !key.starts_with(&format!("{plugin_id}:")));
    state.save(&registry)?;
    let _ = fs::remove_file(state.plugins_dir.join(format!("{plugin_id}.plugg")));
    Ok(())
}

#[tauri::command]
pub fn set_plugin_license(_state: State<'_, PluginManager>, _plugin_id: String, _license: Option<String>) -> Result<(), String> { Ok(()) }

fn host_allowed(registry: &PluginRegistry, plugin_id: &str, host: &str) -> bool {
    registry.plugins.get(plugin_id).map(|plugin| plugin.enabled && plugin.allowed_domains.iter().any(|domain| host == domain || host.ends_with(&format!(".{domain}")))).unwrap_or(false)
}

#[tauri::command]
pub async fn plugin_fetch(
    state: State<'_, PluginManager>,
    plugin_id: String,
    url: String,
    method: Option<String>,
    headers: Option<HashMap<String, String>>,
    body: Option<String>,
) -> Result<String, String> {
    let registry = state.load();
    let url = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
    if url.scheme() != "https" { return Err("Only HTTPS URLs are allowed".into()); }
    let host = url.host_str().ok_or("Invalid URL")?;
    if !host_allowed(&registry, &plugin_id, host) { return Err("Domain is not allowed by plugin manifest".into()); }
    let method = reqwest::Method::from_bytes(method.unwrap_or_else(|| "GET".into()).as_bytes()).map_err(|e| e.to_string())?;
    let mut request = reqwest::Client::new().request(method, url);
    if let Some(headers) = headers { for (key, value) in headers { request = request.header(key, value); } }
    if let Some(body) = body { request = request.body(body); }
    let response = request.send().await.map_err(|e| e.to_string())?;
    let status = response.status();
    let text = response.text().await.map_err(|e| e.to_string())?;
    if !status.is_success() { return Err(format!("HTTP {}: {}", status.as_u16(), text)); }
    Ok(text)
}

#[tauri::command]
pub fn plugin_register_webview_helper(state: State<'_, PluginManager>, plugin_id: String, domain: String, script: String) -> Result<(), String> {
    let mut registry = state.load();
    registry.webview_helpers.insert(format!("{plugin_id}:{domain}"), script);
    state.save(&registry)
}

#[tauri::command]
pub fn plugin_set_host_rules(state: State<'_, PluginManager>, plugin_id: String, rules: Vec<String>) -> Result<(), String> {
    let mut registry = state.load();
    registry.host_rules.retain(|rule| !rule.starts_with(&format!("{plugin_id}:")));
    registry.host_rules.extend(rules.into_iter().map(|rule| format!("{plugin_id}:{rule}")));
    state.save(&registry)
}


#[tauri::command]
pub fn plugin_open_url(app: AppHandle, state: State<'_, PluginManager>, url: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
    if parsed.scheme() != "https" { return Err("Only HTTPS portals are allowed".into()); }
    let host = parsed.host_str().ok_or("Invalid portal URL")?.to_lowercase();
    let registry = state.load();
    let allowed = registry.plugins.values().any(|plugin| plugin.enabled && plugin.allowed_domains.iter().any(|domain| {
        let domain = domain.trim().trim_start_matches('*').trim_start_matches('.').to_lowercase();
        host == domain || host.ends_with(&format!(".{domain}"))
    }));
    if !allowed { return Err("Portal domain is not allowed by active plugins".into()); }
    let window = app.get_window("main").ok_or("Main window not found")?;
    let escaped = url.replace('\\', "\\\\").replace('"', "\\\"");
    window.eval(&format!("window.location.href=\"{escaped}\";")).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn return_to_Lumio(app: AppHandle) -> Result<(), String> {
    let window = app.get_window("main").ok_or("Main window not found")?;
    window.eval("window.location.href='tauri://localhost/';").map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn plugin_open_window(app: AppHandle, win_id: String, url: String, title: String) -> Result<(), String> {
    let parsed = reqwest::Url::parse(&url).map_err(|e| e.to_string())?;
    if parsed.scheme() != "https" { return Err("Only HTTPS windows are allowed".into()); }
    if let Some(window) = app.get_window(&win_id) { window.set_focus().map_err(|e| e.to_string())?; return Ok(()); }
    WindowBuilder::new(&app, win_id, WindowUrl::External(parsed)).title(title).inner_size(1100.0, 700.0).build().map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(Debug, Serialize)]
pub struct PluginEntryFiles {
    pub manifest: Option<String>,
    pub index: Option<String>,
    pub style: Option<String>,
}

#[tauri::command]
pub fn plugin_read_entry(state: State<'_, PluginManager>, plugin_id: String) -> Result<PluginEntryFiles, String> {
    let path = state.plugins_dir.join(format!("{plugin_id}.plugg"));
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;

    fn read_optional(zip: &mut zip::ZipArchive<fs::File>, name: &str) -> Option<String> {
        let mut entry = zip.by_name(name).ok()?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    Ok(PluginEntryFiles {
        manifest: read_optional(&mut zip, "manifest.json"),
        index: read_optional(&mut zip, "index.js"),
        style: read_optional(&mut zip, "style.css"),
    })
}

#[tauri::command]
pub fn export_plugins_profile(state: State<'_, PluginManager>, path: String) -> Result<(), String> {
    fs::copy(&state.registry_path, Path::new(&path)).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn import_plugins_profile(state: State<'_, PluginManager>, path: String) -> Result<Vec<PluginInfo>, String> {
    let registry: PluginRegistry = serde_json::from_str(&fs::read_to_string(Path::new(&path)).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    state.save(&registry)?;
    Ok(registry.plugins.into_values().collect())
}

