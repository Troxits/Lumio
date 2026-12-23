use crate::my_tab_ranker::{rank_and_filter_titles, RankedTitle};
use crate::my_tab_state::{RulesConfig, TabPersistentState, TitleRecord};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;
use crate::my_tab_enricher::{
    build_local_fallback_summary, get_cached_enrichment, store_spoiler_free_enrichment,
};
use crate::my_tab_state::EnrichmentEntry;

pub struct TabManager {
    pub state_path: PathBuf,
    pub state: Mutex<TabPersistentState>,
}

impl TabManager {
    pub fn new(state_path: PathBuf) -> Self {
        let loaded = TabPersistentState::load_from_file(&state_path).unwrap_or_default();
        Self {
            state_path,
            state: Mutex::new(loaded),
        }
    }

    fn persist(&self, guard: &TabPersistentState) -> Result<(), String> {
        guard.save_to_file(&self.state_path).map_err(|e| e.to_string())
    }
}

#[derive(Debug, Deserialize)]
pub struct RankRequest {
    /// Если передан список — ранжируем его; если `None` — берём сохранённые тайтлы.
    pub titles: Option<Vec<TitleRecord>>,
}

#[derive(Debug, Serialize)]
pub struct RankResponse {
    pub items: Vec<RankedTitle>,
}

#[tauri::command]
pub fn my_tab_get_state(manager: State<'_, TabManager>) -> Result<TabPersistentState, String> {
    let guard = manager.state.lock().map_err(|_| "lock poisoned".to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn my_tab_save_rules(
    manager: State<'_, TabManager>,
    rules: RulesConfig,
) -> Result<RulesConfig, String> {
    let mut guard = manager.state.lock().map_err(|_| "lock poisoned".to_string())?;
    guard.rules = rules;
    guard.scrub_cache_against_hard_bans();
    manager.persist(&guard)?;
    Ok(guard.rules.clone())
}

#[tauri::command]
pub fn my_tab_upsert_title(
    manager: State<'_, TabManager>,
    title: TitleRecord,
) -> Result<TitleRecord, String> {
    let mut guard = manager.state.lock().map_err(|_| "lock poisoned".to_string())?;
    guard.upsert_title(title.clone());
    manager.persist(&guard)?;
    let saved = guard.titles.get(&title.id).cloned().unwrap_or(title);
    Ok(saved)
}

#[tauri::command]
pub fn my_tab_rank_titles(
    manager: State<'_, TabManager>,
    request: Option<RankRequest>,
) -> Result<RankResponse, String> {
    let guard = manager.state.lock().map_err(|_| "lock poisoned".to_string())?;
    let items = match request.and_then(|r| r.titles) {
        Some(custom) => rank_and_filter_titles(custom.iter(), &guard.rules),
        None => rank_and_filter_titles(guard.titles.values(), &guard.rules),
    };
    Ok(RankResponse { items })
}
#[derive(Debug, Deserialize)]
pub struct EnrichRequest {
    pub title_id: String,
    pub title_name: String,
    pub tags: Vec<String>,
    /// Если внешний ИИ/API уже вернул текст — передаём его сюда; если `None` — используем кэш или локальный черновик.
    pub summary_override: Option<String>,
    pub trope_tags_override: Option<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct EnrichResponse {
    pub from_cache: bool,
    pub entry: EnrichmentEntry,
}

#[tauri::command]
pub fn my_tab_get_or_enrich(
    manager: State<'_, TabManager>,
    request: EnrichRequest,
) -> Result<EnrichResponse, String> {
    let mut guard = manager.state.lock().map_err(|_| "lock poisoned".to_string())?;

    if request.summary_override.is_none() && request.trope_tags_override.is_none() {
        if let Some(cached) = get_cached_enrichment(&guard, &request.title_id) {
            return Ok(EnrichResponse {
                from_cache: true,
                entry: cached,
            });
        }
    }

    let summary = request
        .summary_override
        .unwrap_or_else(|| build_local_fallback_summary(&request.title_name, &request.tags));
    let tropes = request
        .trope_tags_override
        .unwrap_or_else(|| request.tags.clone());

    let entry =
        store_spoiler_free_enrichment(&mut guard, &request.title_id, &summary, &tropes);
    manager.persist(&guard)?;

    Ok(EnrichResponse {
        from_cache: false,
        entry,
    })
}