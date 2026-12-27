use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use tauri::{State, Window};

const ARCHIVE_LIMIT: u64 = 4 * 1024 * 1024;
const ENTRY_LIMIT: u64 = 512 * 1024;
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;
const APPROVED_PLUGINS: &str = include_str!("trusted_plugins.json");
const LEGACY_PLUGINS: &str = include_str!("legacy_plugins.json");
const BUNDLES: [(&str, &str); 3] = [("catalog", "kodik-player"), ("series-catalog", "series-player"), ("theme-ui", "theme-ui-fade")];

fn current_hashes() -> Result<HashMap<String, String>, String> { serde_json::from_str(APPROVED_PLUGINS).map_err(message) }
fn legacy_hashes() -> Result<HashMap<String, Vec<String>>, String> { serde_json::from_str(LEGACY_PLUGINS).map_err(message) }

fn is_combined(info: &PluginInfo) -> bool {
    let major = info.version.split('.').next().and_then(|part| part.parse::<u32>().ok()).unwrap_or(0);
    match info.id.as_str() {
        "catalog" | "series-catalog" => major >= 2,
        "theme-ui" => major >= 3,
        _ => false,
    }
}

static TEMP_ID: AtomicU64 = AtomicU64::new(0);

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
struct PluginRegistry {
    plugins: HashMap<String, PluginInfo>,
    #[serde(default)]
    retired: HashSet<String>,
}

#[derive(Serialize, Deserialize)]
struct PendingInstall {
    previous: Option<PluginInfo>,
    had_file: bool,
    #[serde(default)]
    retirement: Option<(String, bool)>,
}

pub struct PluginManager {
    plugins_dir: PathBuf,
    registry_path: PathBuf,
    changes: Mutex<()>,
}

impl PluginManager {
    pub fn new(base_dir: PathBuf) -> Result<Self, String> {
        fs::create_dir_all(&base_dir).map_err(message)?;
        let base_dir = base_dir.canonicalize().map_err(message)?;
        let plugins_dir = base_dir.join("plugins");
        fs::create_dir_all(&plugins_dir).map_err(message)?;
        if plugins_dir.canonicalize().map_err(message)? != plugins_dir {
            return Err("Redirected plugin directory is not supported".into());
        }
        let manager = Self {
            plugins_dir,
            registry_path: base_dir.join("plugins.json"),
            changes: Mutex::new(()),
        };
        manager.recover_installations()?;
        Ok(manager)
    }

    fn load(&self) -> Result<PluginRegistry, String> {
        if !regular_file_or_missing(&self.registry_path)? {
            return Ok(PluginRegistry::default());
        }
        serde_json::from_slice(&read_limited(&self.registry_path, ARCHIVE_LIMIT)?).map_err(message)
    }

    fn save(&self, registry: &PluginRegistry) -> Result<(), String> {
        replace_file(&self.registry_path, &serde_json::to_vec_pretty(registry).map_err(message)?)
    }

    fn path(&self, id: &str) -> Result<PathBuf, String> {
        validate_id(id)?;
        if self.plugins_dir.canonicalize().map_err(message)? != self.plugins_dir {
            return Err("Redirected plugin directory is not supported".into());
        }
        let path = self.plugins_dir.join(format!("{id}.plugg"));
        regular_file_or_missing(&path)?;
        Ok(path)
    }

    fn pending_paths(&self, id: &str) -> Result<(PathBuf, PathBuf), String> {
        self.path(id)?;
        let journal = self.plugins_dir.join(format!("{id}.pending.json"));
        let backup = self.plugins_dir.join(format!("{id}.rollback"));
        regular_file_or_missing(&journal)?;
        regular_file_or_missing(&backup)?;
        Ok((journal, backup))
    }

    fn begin_install(&self, id: &str, previous: Option<PluginInfo>, bytes: Option<&[u8]>, retirement: Option<(String, bool)>) -> Result<(), String> {
        let (journal, backup) = self.pending_paths(id)?;
        if regular_file_or_missing(&journal)? { return Err("Не завершено предыдущее обновление.".into()); }
        if let Some(bytes) = bytes { replace_file(&backup, bytes)?; }
        let pending = PendingInstall { previous, had_file: bytes.is_some(), retirement };
        replace_file(&journal, &serde_json::to_vec(&pending).map_err(message)?)
    }

    fn finish_install(&self, id: &str) -> Result<(), String> {
        let (journal, backup) = self.pending_paths(id)?;
        if regular_file_or_missing(&journal)? { fs::remove_file(journal).map_err(message)?; }
        if regular_file_or_missing(&backup)? { let _ = fs::remove_file(backup); }
        Ok(())
    }

    fn rollback_install(&self, id: &str) -> Result<Option<PluginInfo>, String> {
        let (journal, backup) = self.pending_paths(id)?;
        let mut registry = self.load()?;
        if !regular_file_or_missing(&journal)? { return Ok(registry.plugins.get(id).cloned()); }
        let pending: PendingInstall = serde_json::from_slice(&read_limited(&journal, ENTRY_LIMIT)?).map_err(message)?;
        let path = self.path(id)?;
        if pending.had_file { replace_file(&path, &read_limited(&backup, ARCHIVE_LIMIT)?)?; }
        else if regular_file_or_missing(&path)? { fs::remove_file(path).map_err(message)?; }
        if let Some(previous) = &pending.previous { registry.plugins.insert(id.to_string(), previous.clone()); }
        else { registry.plugins.remove(id); }
        if let Some((legacy, was_retired)) = pending.retirement {
            if was_retired { registry.retired.insert(legacy); } else { registry.retired.remove(&legacy); }
        }
        self.save(&registry)?;
        self.finish_install(id)?;
        Ok(pending.previous)
    }

    fn recover_installations(&self) -> Result<(), String> {
        for entry in fs::read_dir(&self.plugins_dir).map_err(message)? {
            let entry = entry.map_err(message)?;
            let name = entry.file_name();
            if let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".pending.json")) {
                self.rollback_install(id)?;
            }
        }
        Ok(())
    }

    fn approved_entry(&self, id: &str) -> Result<(PluginInfo, PluginEntryFiles), String> {
        let path = self.path(id)?;
        let (info, entry) = read_approved(&read_limited(&path, ARCHIVE_LIMIT)?)?;
        if info.id != id {
            return Err("Plugin ID does not match the archive".into());
        }
        Ok((info, entry))
    }

    pub(crate) fn require_enabled_approved(&self, id: &str) -> Result<(), String> {
        self.enabled_plugin(id)?;
        self.approved_entry(id).map(|_| ())
    }

    fn superseded(&self, registry: &PluginRegistry, id: &str) -> bool {
        registry.retired.contains(id) || self.bundled_in(registry, id)
    }

    fn bundled_in(&self, registry: &PluginRegistry, id: &str) -> bool {
        BUNDLES.iter().any(|(bundle, old)| {
            if *old != id { return false; }
            let Some(installed) = registry.plugins.get(*bundle) else { return false; };
            self.approved_entry(bundle).is_ok_and(|(info, _)| info.sha256 == installed.sha256 && is_combined(&info))
        })
    }

    fn confirm_install(&self, id: &str) -> Result<(), String> {
        let (journal, _) = self.pending_paths(id)?;
        if !regular_file_or_missing(&journal)? { return Ok(()); }
        let mut registry = self.load()?;
        if let Some((_, legacy)) = BUNDLES.iter().find(|(bundle, _)| *bundle == id) {
            if self.bundled_in(&registry, legacy) {
                registry.retired.insert((*legacy).to_string());
                self.save(&registry)?;
            }
        }
        self.finish_install(id)
    }

    fn effective_plugins(&self) -> Result<Vec<PluginInfo>, String> {
        let registry = self.load()?;
        let current = current_hashes()?;
        let legacy = legacy_hashes()?;
        let mut entries: Vec<_> = registry.plugins.values()
            .filter(|plugin| (current.contains_key(&plugin.id) || legacy.contains_key(&plugin.id)) && !self.superseded(&registry, &plugin.id))
            .cloned().collect();
        entries.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(entries)
    }

    fn enabled_plugin(&self, id: &str) -> Result<(), String> {
        validate_id(id)?;
        let registry = self.load()?;
        if !self.superseded(&registry, id) && registry.plugins.get(id).is_some_and(|plugin| plugin.enabled) {
            Ok(())
        } else {
            Err("Plugin is not enabled".into())
        }
    }
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

pub(crate) fn require_main(window: &Window) -> Result<(), String> {
    if window.label() == "main" { Ok(()) } else { Err("Only the Lumio window can manage plugins".into()) }
}

fn validate_id(id: &str) -> Result<(), String> {
    let reserved = ["con", "prn", "aux", "nul"];
    let valid_start = id.bytes().next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit());
    let valid_chars = id.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-' || c == b'_');
    let numbered_device = id.len() == 4 && (id.starts_with("com") || id.starts_with("lpt")) && id.as_bytes()[3].is_ascii_digit();
    if id.len() <= 64 && valid_start && valid_chars && !reserved.contains(&id) && !numbered_device {
        Ok(())
    } else {
        Err("Invalid plugin ID".into())
    }
}

fn regular_file_or_missing(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if metadata.file_attributes() & 0x400 != 0 {
                    return Err("Plugin reparse points are not supported".into());
                }
            }
            if metadata.is_file() { Ok(true) } else { Err("Expected a regular file".into()) }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(message(error)),
    }
}

fn read_limited(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    File::open(path).map_err(message)?.take(limit + 1).read_to_end(&mut buffer).map_err(message)?;
    if buffer.len() as u64 > limit {
        return Err("File exceeds size limit".into());
    }
    Ok(buffer)
}

fn replace_file(path: &Path, content: &[u8]) -> Result<(), String> {
    regular_file_or_missing(path)?;
    let temp = path.with_extension(format!("tmp-{}-{}", std::process::id(), TEMP_ID.fetch_add(1, Ordering::Relaxed)));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temp).map_err(message)?;
    let result = file.write_all(content).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| fs::rename(&temp, path));
    if result.is_err() { let _ = fs::remove_file(temp); }
    result.map_err(message)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    nsfw: bool,
    #[serde(default)]
    allowed_domains: Vec<String>,
    #[serde(default)]
    portal_script: Option<String>,
}

#[derive(Serialize)]
pub struct PluginEntryFiles {
    index: String,
    style: Option<String>,
    #[serde(skip_serializing)]
    portal_script: Option<String>,
}

fn read_approved(bytes: &[u8]) -> Result<(PluginInfo, PluginEntryFiles), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(message)?;
    if !(2..=3).contains(&archive.len()) {
        return Err("Unexpected plugin archive members".into());
    }
    let has_style = archive.len() == 3;
    let mut read = |name| -> Result<String, String> {
        let mut text = String::new();
        archive.by_name(name).map_err(message)?.take(ENTRY_LIMIT + 1).read_to_string(&mut text).map_err(message)?;
        if text.len() as u64 > ENTRY_LIMIT {
            return Err("Plugin entry exceeds size limit".into());
        }
        Ok(text)
    };
    let manifest = read("manifest.json")?;
    let index = read("index.js")?;
    let style = if has_style { Some(read("style.css")?) } else { None };
    let info: Manifest = serde_json::from_str(&manifest).map_err(message)?;
    validate_id(&info.id)?;

    let mut digest = Sha256::new();
    for part in [&manifest[..], &index[..], style.as_deref().unwrap_or("")] {
        let normalized = part.replace("\r\n", "\n");
        digest.update((normalized.len() as u64).to_le_bytes());
        digest.update(normalized.as_bytes());
    }
    let digest = format!("{:x}", digest.finalize());
    let approved = current_hashes()?;
    let legacy = legacy_hashes()?;
    if approved.get(&info.id) != Some(&digest) && !legacy.get(&info.id).is_some_and(|hashes| hashes.contains(&digest)) {
        return Err("Пакет не входит в эту сборку Lumio. Установите .plugg из соответствующего комплекта.".into());
    }
    let plugin = PluginInfo {
        id: info.id, name: info.name, version: info.version, enabled: true, nsfw: info.nsfw,
        sha256: digest, allowed_domains: info.allowed_domains,
    };
    Ok((plugin, PluginEntryFiles { index, style, portal_script: info.portal_script }))
}

fn install_file(manager: &PluginManager, source: &Path) -> Result<PluginInfo, String> {
    install_bytes(manager, &read_limited(source, ARCHIVE_LIMIT)?, None)
}

fn install_bytes(manager: &PluginManager, bytes: &[u8], expected: Option<(&str, &str)>) -> Result<PluginInfo, String> {
    let (mut info, _) = read_approved(bytes)?;
    if let Some((id, version)) = expected {
        if info.id != id || info.version != version {
            return Err("ID или версия пакета не совпадает с каталогом.".into());
        }
    }
    let _guard = manager.changes.lock().map_err(message)?;
    let mut registry = manager.load()?;
    let path = manager.path(&info.id)?;
    let previous = if regular_file_or_missing(&path)? {
        Some(read_limited(&path, ARCHIVE_LIMIT)?)
    } else { None };
    let old = registry.plugins.get(&info.id).cloned();
    if let Some(old) = &old {
        if is_combined(old) && !is_combined(&info) {
            return Err("Установлен объединённый пакет. Сначала удалите его для установки прежней версии.".into());
        }
        info.enabled = old.enabled;
    }
    let mut retirement = None;
    if is_combined(&info) {
        if let Some((_, legacy_id)) = BUNDLES.iter().find(|(bundle, _)| *bundle == info.id) {
            let was_retired = registry.retired.contains(*legacy_id);
            retirement = Some(((*legacy_id).to_string(), was_retired));
            if !was_retired && registry.plugins.get(*legacy_id).is_some_and(|plugin| plugin.enabled) {
                info.enabled = true;
            }
        }
    }
    if BUNDLES.iter().any(|(_, legacy)| *legacy == info.id) {
        if manager.bundled_in(&registry, &info.id) { return Err("Плагин уже входит в объединённый пакет.".into()); }
        let was_retired = registry.retired.remove(&info.id);
        retirement = Some((info.id.clone(), was_retired));
    }
    manager.begin_install(&info.id, old, previous.as_deref(), retirement)?;
    let result = replace_file(&path, bytes).and_then(|_| {
        registry.plugins.insert(info.id.clone(), info.clone());
        manager.save(&registry)
    });
    if let Err(error) = result {
        manager.rollback_install(&info.id).map_err(|rollback| format!("{error}; rollback: {rollback}"))?;
        return Err(error);
    }
    Ok(info)
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogEntry {
    id: String,
    name: String,
    version: String,
    description: String,
    category: String,
    sha256: String,
    url: String,
    #[serde(default)]
    local_path: Option<String>,
    #[serde(default)]
    content_sha256: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    size_bytes: Option<u64>,
    #[serde(default)]
    long_description: Option<String>,
    #[serde(default)]
    allowed_domains: Option<Vec<String>>,
    #[serde(default)]
    capabilities: Option<Vec<String>>,
    #[serde(default)]
    store_category: Option<String>,
    #[serde(default)]
    nsfw: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RemoteCatalog {
    schema_version: u32,
    plugins: Vec<CatalogEntry>,
}

fn https_catalog_url(value: &str) -> Result<reqwest::Url, String> {
    let url = reqwest::Url::parse(value).map_err(message)?;
    if url.scheme() != "https" || url.host_str().is_none() || !url.username().is_empty() || url.password().is_some() {
        return Err("Для удалённого каталога требуется HTTPS.".into());
    }
    Ok(url)
}

async fn download_catalog_file(url: reqwest::Url, limit: u64) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 || https_catalog_url(attempt.url().as_str()).is_err() {
                attempt.error("Unsafe redirect")
            } else { attempt.follow() }
        })).build().map_err(message)?;
    let mut response = client.get(url).send().await.map_err(message)?.error_for_status().map_err(message)?;
    if response.content_length().is_some_and(|size| size > limit) { return Err("Файл слишком большой.".into()); }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(message)? {
        if bytes.len() as u64 + chunk.len() as u64 > limit { return Err("Файл слишком большой.".into()); }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

fn catalog_local_path(source: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(source);
    if !path.is_absolute() || source.starts_with("\\\\") || path.extension().and_then(|s| s.to_str()) != Some("json") ||
        !regular_file_or_missing(&path)? {
        return Err("Укажите абсолютный путь к локальному registry.json.".into());
    }
    path.canonicalize().map_err(message)
}

async fn read_catalog(source: &str) -> Result<Vec<CatalogEntry>, String> {
    let bytes = if source.starts_with("https://") {
        download_catalog_file(https_catalog_url(source)?, ENTRY_LIMIT).await?
    } else {
        read_limited(&catalog_local_path(source)?, ENTRY_LIMIT)?
    };
    let catalog: RemoteCatalog = serde_json::from_slice(&bytes).map_err(message)?;
    if catalog.schema_version != 1 || catalog.plugins.len() > 200 {
        return Err("Неподдерживаемый каталог плагинов.".into());
    }
    let mut ids = std::collections::HashSet::new();
    for entry in &catalog.plugins {
        validate_id(&entry.id)?;
        if !ids.insert(&entry.id) || entry.name.trim().is_empty() || entry.name.len() > 200 ||
            entry.version.is_empty() || entry.version.len() > 64 || entry.category.len() > 100 ||
            entry.description.len() > 2000 || entry.sha256.len() != 64 ||
            !entry.sha256.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Некорректная запись каталога.".into());
        }
        https_catalog_url(&entry.url)?;
    }
    Ok(catalog.plugins)
}

#[tauri::command]
pub async fn load_plugin_catalog(window: Window, source: String) -> Result<Vec<CatalogEntry>, String> {
    require_main(&window)?;
    read_catalog(&source).await
}

fn verify_catalog_hash(bytes: &[u8], expected: &str) -> Result<(), String> {
    if !format!("{:x}", Sha256::digest(bytes)).eq_ignore_ascii_case(expected) {
        return Err("SHA-256 скачанного пакета не совпадает с registry.json.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn install_catalog_plugin(window: Window, state: State<'_, PluginManager>, source: String, plugin_id: String, sha256: String) -> Result<PluginInfo, String> {
    require_main(&window)?;
    validate_id(&plugin_id)?;
    let entry = read_catalog(&source).await?.into_iter().find(|entry| entry.id == plugin_id)
        .ok_or("Плагин отсутствует в каталоге.")?;
    if !entry.sha256.eq_ignore_ascii_case(&sha256) { return Err("Каталог изменился. Обновите список.".into()); }
    let bytes = catalog_package(&source, &entry).await?;
    install_bytes(&state, &bytes, Some((&entry.id, &entry.version)))
}

async fn catalog_package(source: &str, entry: &CatalogEntry) -> Result<Vec<u8>, String> {
    let bytes = if !source.starts_with("https://") && entry.local_path.is_some() {
        let local = catalog_local_path(source)?;
        let base = local.parent().ok_or("Неверный путь каталога.")?;
        let relative = Path::new(entry.local_path.as_deref().unwrap_or(""));
        if relative.components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
            return Err("Недопустимый путь пакета.".into());
        }
        let path = base.join(relative).canonicalize().map_err(message)?;
        if !path.starts_with(base) || path.extension().and_then(|s| s.to_str()) != Some("plugg") || !regular_file_or_missing(&path)? {
            return Err("Недопустимый путь пакета.".into());
        }
        read_limited(&path, ARCHIVE_LIMIT)?
    } else {
        download_catalog_file(https_catalog_url(&entry.url)?, ARCHIVE_LIMIT).await?
    };
    verify_catalog_hash(&bytes, &entry.sha256)?;
    Ok(bytes)
}

#[tauri::command]
pub fn confirm_plugin_install(window: Window, state: State<'_, PluginManager>, plugin_id: String) -> Result<(), String> {
    require_main(&window)?;
    let _guard = state.changes.lock().map_err(message)?;
    state.confirm_install(&plugin_id)
}

#[tauri::command]
pub fn rollback_plugin_install(window: Window, state: State<'_, PluginManager>, plugin_id: String) -> Result<Option<PluginInfo>, String> {
    require_main(&window)?;
    let _guard = state.changes.lock().map_err(message)?;
    state.rollback_install(&plugin_id)
}

#[tauri::command]
pub fn install_plugg(window: Window, state: State<'_, PluginManager>, path: String) -> Result<PluginInfo, String> {
    require_main(&window)?;
    install_file(&state, Path::new(&path))
}

#[tauri::command]
pub fn import_plugins_folder_command(window: Window, state: State<'_, PluginManager>, path: String) -> Result<Vec<PluginInfo>, String> {
    require_main(&window)?;
    let mut installed = Vec::new();
    for entry in fs::read_dir(path).map_err(message)? {
        let entry = entry.map_err(message)?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()).is_some_and(|ext| ext.eq_ignore_ascii_case("plugg")) {
            match install_file(&state, &path) {
                Ok(plugin) => installed.push(plugin),
                Err(error) => {
                    let _guard = state.changes.lock().map_err(message)?;
                    for plugin in &installed { state.rollback_install(&plugin.id)?; }
                    return Err(error);
                }
            }
        }
    }
    Ok(installed)
}

#[tauri::command]
pub fn list_plugins(window: Window, state: State<'_, PluginManager>) -> Result<Vec<PluginInfo>, String> {
    require_main(&window)?;
    state.effective_plugins()
}

#[tauri::command]
pub fn toggle_plugin(window: Window, state: State<'_, PluginManager>, plugin_id: String, enabled: bool) -> Result<(), String> {
    require_main(&window)?;
    validate_id(&plugin_id)?;
    let _guard = state.changes.lock().map_err(message)?;
    let mut registry = state.load()?;
    if state.superseded(&registry, &plugin_id) { return Err("Плагин входит в объединённый пакет.".into()); }
    let plugin = registry.plugins.get_mut(&plugin_id).ok_or("Plugin not installed")?;
    if enabled { state.approved_entry(&plugin_id)?; }
    plugin.enabled = enabled;
    state.save(&registry)
}

#[tauri::command]
pub fn uninstall_plugg(window: Window, state: State<'_, PluginManager>, plugin_id: String) -> Result<(), String> {
    require_main(&window)?;
    let _guard = state.changes.lock().map_err(message)?;
    let path = state.path(&plugin_id)?;
    let mut registry = state.load()?;
    if regular_file_or_missing(&path)? { fs::remove_file(path).map_err(message)?; }
    registry.plugins.remove(&plugin_id);
    state.save(&registry)
}

pub(crate) fn permitted_url(url: &reqwest::Url, domains: &[String]) -> bool {
    url.scheme() == "https" && url.username().is_empty() && url.password().is_none() &&
        url.host_str().is_some_and(|host| domains.iter().any(|domain| {
            !domain.is_empty() && (host == domain || host.ends_with(&format!(".{domain}")))
        }))
}

#[tauri::command]
pub async fn plugin_fetch(
    window: Window, state: State<'_, PluginManager>, plugin_id: String, url: String,
    method: Option<String>, headers: Option<HashMap<String, String>>, body: Option<String>,
) -> Result<String, String> {
    require_main(&window)?;
    state.enabled_plugin(&plugin_id)?;
    let (info, _) = state.approved_entry(&plugin_id)?;
    let url = reqwest::Url::parse(&url).map_err(message)?;
    if !permitted_url(&url, &info.allowed_domains) { return Err("Plugin URL is not allowed".into()); }
    let method = reqwest::Method::from_bytes(method.as_deref().unwrap_or("GET").as_bytes()).map_err(message)?;
    let domains = info.allowed_domains;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 5 || !permitted_url(attempt.url(), &domains) {
                attempt.error("Plugin redirect not allowed")
            } else {
                attempt.follow()
            }
        })).build().map_err(message)?;
    let mut request = client.request(method, url);
    if let Some(headers) = headers {
        for (name, value) in headers { request = request.header(name, value); }
    }
    if let Some(body) = body { request = request.body(body); }
    let mut response = request.send().await.map_err(message)?.error_for_status().map_err(message)?;
    let mut text = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(message)? {
        if text.len() + chunk.len() > RESPONSE_LIMIT { return Err("Plugin response exceeds size limit".into()); }
        text.extend_from_slice(&chunk);
    }
    String::from_utf8(text).map_err(message)
}

pub(crate) fn portal_url(state: &PluginManager, plugin_id: &str, url: &str) -> Result<(reqwest::Url, Vec<String>, Option<String>), String> {
    state.enabled_plugin(plugin_id)?;
    let (info, entry) = state.approved_entry(plugin_id)?;
    let url = reqwest::Url::parse(url).map_err(message)?;
    if !permitted_url(&url, &info.allowed_domains) { return Err("Plugin URL is not allowed".into()); }
    Ok((url, info.allowed_domains, entry.portal_script))
}

#[tauri::command]
pub fn plugin_open_url(window: Window, state: State<'_, PluginManager>, plugin_id: String, url: String) -> Result<String, String> {
    require_main(&window)?;
    portal_url(&state, &plugin_id, &url).map(|(url, _, _)| url.to_string())
}

#[tauri::command]
pub fn plugin_read_entry(window: Window, state: State<'_, PluginManager>, plugin_id: String) -> Result<PluginEntryFiles, String> {
    require_main(&window)?;
    state.enabled_plugin(&plugin_id)?;
    state.approved_entry(&plugin_id).map(|(_, entry)| entry)
}

#[cfg(test)]
mod plugin_boundary {
    use super::*;

    #[test]
    fn rejects_ids_with_path_syntax_or_reserved_names() {
        for id in ["", "..", "theme/ui", "theme\\ui", "theme:ui", "CON", "nul", "com1", "theme.ui"] {
            assert!(validate_id(id).is_err(), "{id}");
        }
        assert!(validate_id("theme-ui-fade").is_ok());
    }

    #[test]
    fn restricts_requests_to_the_declared_https_host_and_its_subdomains() {
        let domains = vec!["example.org".to_string()];
        for address in ["https://example.org/", "https://api.example.org/"] {
            assert!(permitted_url(&reqwest::Url::parse(address).unwrap(), &domains));
        }
        for address in ["http://example.org/", "https://example.org.invalid/", "https://user@example.org/"] {
            assert!(!permitted_url(&reqwest::Url::parse(address).unwrap(), &domains));
        }
    }

    #[test]
    fn registry_sha256_rejects_modified_download() {
        let bytes = b"example package";
        let hash = format!("{:x}", Sha256::digest(bytes));
        assert!(verify_catalog_hash(bytes, &hash).is_ok());
        assert!(verify_catalog_hash(b"modified package", &hash).is_err());
    }

    #[tokio::test]
    async fn local_release_catalog_packages_match_trust_when_available() {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../_workspace/plugins/registry.json");
        // The local release is intentionally ignored by Git and may not exist on CI.
        if !source.is_file() { return; }
        let source = source.to_string_lossy().into_owned();
        let entries = read_catalog(&source).await.unwrap();
        assert!(!entries.is_empty());
        for entry in entries {
            let bytes = catalog_package(&source, &entry).await.unwrap();
            let (info, _) = read_approved(&bytes).unwrap();
            assert_eq!(info.id, entry.id);
            assert_eq!(info.version, entry.version);
            let mut modified = bytes.clone();
            modified.push(0);
            assert!(verify_catalog_hash(&modified, &entry.sha256).is_err());
        }
    }

    #[tokio::test]
    async fn rollback_restores_previous_install_and_recovers_interrupted_update() {
        let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../_workspace/plugins/registry.json");
        if !catalog.is_file() { return; }
        let source = catalog.to_string_lossy().into_owned();
        let entry = read_catalog(&source).await.unwrap().into_iter()
            .find(|entry| entry.id == "catalog").unwrap();
        let bytes = catalog_package(&source, &entry).await.unwrap();
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!(
            "plugin-rollback-test-{}-{}", std::process::id(), TEMP_ID.fetch_add(1, Ordering::Relaxed)));
        let manager = PluginManager::new(base.clone()).unwrap();
        install_bytes(&manager, &bytes, None).unwrap();
        assert!(manager.rollback_install(&entry.id).unwrap().is_none());
        assert!(!manager.path(&entry.id).unwrap().exists());
        let installed = install_bytes(&manager, &bytes, None).unwrap();
        manager.finish_install(&entry.id).unwrap();
        install_bytes(&manager, &bytes, None).unwrap();
        drop(manager);
        let reopened = PluginManager::new(base.clone()).unwrap();
        let restored = reopened.load().unwrap().plugins.remove(&entry.id).unwrap();
        assert_eq!(restored.sha256, installed.sha256);
        assert!(reopened.approved_entry(&entry.id).is_ok());
        assert!(!reopened.pending_paths(&entry.id).unwrap().0.exists());
        drop(reopened);
        fs::remove_dir_all(&base).unwrap();
    }

    #[tokio::test]
    async fn bundle_hides_legacy_player_without_removing_its_settings_or_archive() {
        let catalog = Path::new(env!("CARGO_MANIFEST_DIR")).join("../_workspace/plugins/registry.json");
        if !catalog.is_file() { return; }
        let source = catalog.to_string_lossy().into_owned();
        let entry = read_catalog(&source).await.unwrap().into_iter().find(|entry| entry.id == "catalog").unwrap();
        let bundle = catalog_package(&source, &entry).await.unwrap();
        let backups = Path::new(env!("CARGO_MANIFEST_DIR")).join("../_workspace/backups");
        if !backups.is_dir() { return; }
        let Some(old) = fs::read_dir(backups).unwrap().filter_map(Result::ok)
            .filter(|entry| entry.file_name().to_string_lossy().starts_with("retired-plugins-"))
            .find_map(|entry| fs::read(entry.path().join("kodik-player.plugg")).ok()
                .filter(|bytes| read_approved(bytes).is_ok())) else { return; };
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!(
            "plugin-bundle-test-{}-{}", std::process::id(), TEMP_ID.fetch_add(1, Ordering::Relaxed)));
        let manager = PluginManager::new(base.clone()).unwrap();
        let player = install_bytes(&manager, &old, None).unwrap();
        manager.finish_install(&player.id).unwrap();
        assert_eq!(manager.effective_plugins().unwrap().len(), 1);
        assert!(manager.enabled_plugin("kodik-player").is_ok());
        let installed = install_bytes(&manager, &bundle, None).unwrap();
        assert!(installed.enabled);
        let visible = manager.effective_plugins().unwrap();
        assert_eq!(visible.iter().map(|plugin| plugin.id.as_str()).collect::<Vec<_>>(), vec!["catalog"]);
        assert!(manager.enabled_plugin("kodik-player").is_err());
        assert_eq!(fs::read(manager.path("kodik-player").unwrap()).unwrap(), old);
        manager.rollback_install("catalog").unwrap();
        assert!(manager.enabled_plugin("kodik-player").is_ok());
        assert_eq!(manager.effective_plugins().unwrap()[0].id, "kodik-player");
        install_bytes(&manager, &bundle, None).unwrap();
        manager.confirm_install("catalog").unwrap();
        let mut registry = manager.load().unwrap();
        assert!(registry.retired.contains("kodik-player"));
        registry.plugins.remove("catalog");
        manager.save(&registry).unwrap();
        fs::remove_file(manager.path("catalog").unwrap()).unwrap();
        assert!(manager.effective_plugins().unwrap().is_empty());
        assert_eq!(fs::read(manager.path("kodik-player").unwrap()).unwrap(), old);
        install_bytes(&manager, &old, None).unwrap();
        manager.confirm_install("kodik-player").unwrap();
        assert!(manager.enabled_plugin("kodik-player").is_ok());
        drop(manager);
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn registry_requires_https_and_no_credentials() {
        assert!(https_catalog_url("https://example.org/registry.json").is_ok());
        for url in ["http://example.org/registry.json", "https://user:pass@example.org/registry.json", "file:///C:/registry.json"] {
            assert!(https_catalog_url(url).is_err(), "{url}");
        }
    }

    #[test]
    fn rejects_unapproved_content_even_with_known_plugin_id() {
        let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::FileOptions::default();
        archive.start_file("manifest.json", options).unwrap();
        archive.write_all(br#"{"id":"theme-ui","name":"Lumio UI","version":"2.0.1"}"#).unwrap();
        archive.start_file("index.js", options).unwrap();
        archive.write_all(b"/* unrelated test content */").unwrap();
        let data = archive.finish().unwrap().into_inner();
        assert!(read_approved(&data).is_err());
    }
}
