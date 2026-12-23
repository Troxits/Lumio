use crate::shiki_kodik::{
    fetch_anime_meta_any, fetch_shiki_brief_status, http_client, resolve_fallback_poster, resolve_shiki_genre_id, shiki_catalog_with_genre,
    ShikiCard,
};
use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderValue};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::State;

const ALLOWED_TROPE_TAGS: &[&str] = &[
    "Ð‘ÐµÐ· Ð½Ñ‹Ñ‚Ð¸ÐºÐ°",
    "Ð‘ÐµÐ· Ñ‚Ñ€ÐµÑƒÐ³Ð¾Ð»ÑŒÐ½Ð¸ÐºÐ¾Ð²",
    "Ð“Ð“ Ð¸Ð¼Ð±Ð°",
    "Ð“Ð“ Ñ€Ð°ÑÑ‡Ñ‘Ñ‚Ð»Ð¸Ð²Ñ‹Ð¹",
    "Ð£Ð¼Ð½Ñ‹Ð¹ Ð“Ð“",
    "ÐÐ½Ñ‚Ð¸Ð³ÐµÑ€Ð¾Ð¹",
    "Ð’Ð·Ñ€Ð¾ÑÐ»Ñ‹Ðµ Ð³ÐµÑ€Ð¾Ð¸",
    "ÐœÐµÐ´Ð»ÐµÐ½Ð½Ñ‹Ð¹ Ñ€Ð°Ð·Ð³Ð¾Ð½",
    "Ð¡Ñ€Ð°Ð·Ñƒ Ðº Ð´ÐµÐ»Ñƒ",
    "Ð‘ÐµÐ· ÑÐ¾Ð¿Ð»ÐµÐ¹",
    "Ð¡Ð¸Ð»ÑŒÐ½Ð°Ñ Ð´Ñ€Ð°Ð¼Ð°Ñ‚ÑƒÑ€Ð³Ð¸Ñ",
    "Ð›Ð¾Ð¼Ð°ÐµÑ‚ ÑˆÐ°Ð±Ð»Ð¾Ð½Ñ‹",
    "Ð¡Ñ‚ÐµÐºÐ»Ð¾",
    "Ð–ÐµÑÑ‚ÑŒ",
    "ÐœÑ€Ð°Ñ‡Ð½Ð¾",
    "Ð§Ð¸Ð»Ð»",
    "Ð£Ð½Ð¸Ð²ÐµÑ€",
    "Ð’Ð·Ñ€Ð¾ÑÐ»Ð°Ñ Ð¶Ð¸Ð·Ð½ÑŒ",
    "ÐÐ½Ñ‚Ð¸ÑƒÑ‚Ð¾Ð¿Ð¸Ñ",
    "Ð¢Ñ‘Ð¼Ð½Ð¾Ðµ Ñ„ÑÐ½Ñ‚ÐµÐ·Ð¸",
    "ÐŸÐµÑ€ÐµÑ€Ð¾Ð¶Ð´ÐµÐ½Ð¸Ðµ",
    "Ð˜Ð³Ñ€Ñ‹ Ñ€Ð°Ð·ÑƒÐ¼Ð°",
    "Ð—Ð°Ð³Ð¾Ð²Ð¾Ñ€",
    "Ð’Ñ‹Ð¶Ð¸Ð²Ð°Ð½Ð¸Ðµ",
    "Ð¡Ð¼ÐµÑ€Ñ‚ÐµÐ»ÑŒÐ½Ð°Ñ Ð¸Ð³Ñ€Ð°",
    "ÐœÐµÑÑ‚ÑŒ",
    "Ð Ð¾Ð¼Ð°Ð½Ñ‚Ð¸ÐºÐ° Ð½Ð° Ð¿Ð°ÑƒÐ·Ðµ",
    "Ð“Ð°Ñ€ÐµÐ¼ Ð±ÐµÐ· Ð¿Ñ€Ð¾Ð³Ñ€ÐµÑÑÐ°",
    "Ð¤Ð°Ð½ÑÐµÑ€Ð²Ð¸Ñ",
];

pub const GROQ_API_KEY: &str = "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";
const GROQ_MODEL: &str = "qwen/qwen3.8-27b";

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct TagWeight {
    pub tag_name: String,
    pub positive_score: f64,
    pub negative_score: f64,
    pub is_banned: bool,
    pub is_favorite: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ComboBan {
    pub id: String,
    pub tag_a: String,
    pub tag_b: String,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct LibraryEntry {
    pub shikimori_id: String,
    pub title: String,
    pub poster_url: String,
    pub status: String, // watching, completed, dropped, skipped, planned
    pub user_rating: Option<f64>,
    pub tags: Vec<String>,
    pub ai_summary: String,
    #[serde(default)]
    pub watched_episodes: Vec<u32>,
    #[serde(default)]
    pub total_episodes: u32,
    #[serde(default)]
    pub episodes_aired: u32,
    #[serde(default)]
    pub status_shiki: String,
    #[serde(default)]
    pub next_episode_at: Option<String>,
    #[serde(default)]
    pub franchise: Option<String>,
    #[serde(default)]
    pub applied_delta: f64,
    pub updated_at: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AiCacheItem {
    pub summary: String,
    pub trope_tags: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct TasteStoreData {
    pub calibration_count: u32,
    pub tag_weights: HashMap<String, TagWeight>,
    pub combo_bans: Vec<ComboBan>,
    pub library: HashMap<String, LibraryEntry>,
    pub ai_cache: HashMap<String, AiCacheItem>,
}

pub struct TasteManager {
    pub path: PathBuf,
    pub data: Mutex<TasteStoreData>,
}

impl TasteManager {
    pub fn new(path: PathBuf) -> Self {
        let data = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str::<TasteStoreData>(&s).ok())
            .unwrap_or_default();
        Self {
            path,
            data: Mutex::new(data),
        }
    }

    pub fn save(&self, guard: &TasteStoreData) {
        if let Ok(json) = serde_json::to_string_pretty(guard) {
            let _ = std::fs::write(&self.path, json);
        }
    }
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct EnrichResult {
    pub shikimori_id: String,
    pub summary: String,
    pub trope_tags: Vec<String>,
    pub cached: bool,
}

async fn run_groq_enrichment(
    title: &str,
    description: &str,
    genres: &[String],
) -> Result<(String, Vec<String>), String> {
    let client = http_client()?;
    let system_prompt = format!(
        "Ð¢Ñ‹ Ð°Ð½Ð°Ð»Ð¸Ð·Ð¸Ñ€ÑƒÐµÑˆÑŒ Ð°Ð½Ð¸Ð¼Ðµ Ð¿Ð¾ Ð¾Ð¿Ð¸ÑÐ°Ð½Ð¸ÑŽ Ð¸ Ð¶Ð°Ð½Ñ€Ð°Ð¼. ÐžÑ‚Ð²ÐµÑ‡Ð°Ð¹ Ð¢ÐžÐ›Ð¬ÐšÐž Ð²Ð°Ð»Ð¸Ð´Ð½Ñ‹Ð¼ JSON Ð±ÐµÐ· markdown-Ð¾Ð³Ñ€Ð°Ð¶Ð´ÐµÐ½Ð¸Ð¹.\nÐ¤Ð¾Ñ€Ð¼Ð°Ñ‚:\n{{\"summary\": \"1-2 Ð¿Ñ€ÐµÐ´Ð»Ð¾Ð¶ÐµÐ½Ð¸Ñ Ð±ÐµÐ· ÑÐ¿Ð¾Ð¹Ð»ÐµÑ€Ð¾Ð² Ð¾ Ð·Ð°Ð²ÑÐ·ÐºÐµ Ð¸ Ñ‚Ð¾Ð½Ðµ\", \"trope_tags\": [\"Ñ‚ÐµÐ³1\", \"Ñ‚ÐµÐ³2\"]}}\nÐ’Ñ‹Ð±Ð¸Ñ€Ð°Ð¹ Ñ‚ÐµÐ³Ð¸ ÑÑ‚Ñ€Ð¾Ð³Ð¾ Ð¸Ð· ÑÐ¿Ð¸ÑÐºÐ°: {:?}. Ð”Ð¾Ð±Ð°Ð²Ð»ÑÐ¹ Ñ‚Ð¾Ð»ÑŒÐºÐ¾ Ñ‚Ðµ, Ñ‡Ñ‚Ð¾ Ñ€ÐµÐ°Ð»ÑŒÐ½Ð¾ Ð¿Ð¾Ð´Ñ…Ð¾Ð´ÑÑ‚ (Ð¾Ñ‚ 0 Ð´Ð¾ 4 Ñ‚ÐµÐ³Ð¾Ð²).",
        ALLOWED_TROPE_TAGS
    );
    let clean_desc: String = description.chars().take(1800).collect();
    let user_prompt = format!(
        "ÐÐ°Ð·Ð²Ð°Ð½Ð¸Ðµ: {}\nÐ–Ð°Ð½Ñ€Ñ‹/Ñ‚ÐµÐ³Ð¸: {}\nÐžÐ¿Ð¸ÑÐ°Ð½Ð¸Ðµ: {}",
        title,
        genres.join(", "),
        clean_desc
    );

    let body = serde_json::json!({
        "model": GROQ_MODEL,
        "temperature": 0.4,
        "response_format": { "type": "json_object" },
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ]
    });

    let resp = client
        .post("https://api.groq.com/openai/v1/chat/completions")
        .header(AUTHORIZATION, HeaderValue::from_str(&format!("Bearer {}", GROQ_API_KEY)).map_err(|e| e.to_string())?)
        .header(CONTENT_TYPE, HeaderValue::from_static("application/json"))
        .json(&body)
        .send()
        .await
        .map_err(|e| e.to_string())?;

    let json: serde_json::Value = resp.json().await.map_err(|e| e.to_string())?;
    let mut content = json["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or("{}")
        .trim()
        .to_string();

    if content.starts_with("```") {
        content = content
            .trim_start_matches("```json")
            .trim_start_matches("```")
            .trim_end_matches("```")
            .trim()
            .to_string();
    }

    let parsed: serde_json::Value = serde_json::from_str(&content).unwrap_or_else(|_| serde_json::json!({}));
    let summary = parsed["summary"].as_str().unwrap_or("").trim().to_string();
    let allowed_set: HashSet<&str> = ALLOWED_TROPE_TAGS.iter().copied().collect();
    let trope_tags: Vec<String> = parsed["trope_tags"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| allowed_set.contains(s.as_str()))
                .take(4)
                .collect()
        })
        .unwrap_or_default();

    Ok((summary, trope_tags))
}

#[tauri::command]
pub async fn taste_enrich_anime(
    state: State<'_, TasteManager>,
    shikimori_id: String,
    title: String,
    description: String,
    genres: Vec<String>,
) -> Result<EnrichResult, String> {
    {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        if let Some(cached) = guard.ai_cache.get(&shikimori_id) {
            return Ok(EnrichResult {
                shikimori_id,
                summary: cached.summary.clone(),
                trope_tags: cached.trope_tags.clone(),
                cached: true,
            });
        }
    }

    let (summary, trope_tags) = run_groq_enrichment(&title, &description, &genres).await?;

    {
        let mut guard = state.data.lock().map_err(|e| e.to_string())?;
        guard.ai_cache.insert(
            shikimori_id.clone(),
            AiCacheItem {
                summary: summary.clone(),
                trope_tags: trope_tags.clone(),
            },
        );
        if let Some(lib_item) = guard.library.get_mut(&shikimori_id) {
            lib_item.ai_summary = summary.clone();
            for t in &trope_tags {
                if !lib_item.tags.contains(t) {
                    lib_item.tags.push(t.clone());
                }
            }
        }
        state.save(&guard);
    }

    Ok(EnrichResult {
        shikimori_id,
        summary,
        trope_tags,
        cached: false,
    })
}

fn apply_tag_delta(weights: &mut HashMap<String, TagWeight>, tag: &str, delta: f64) {
    let max_score = 10000.0_f64;
    let entry = weights.entry(tag.to_string()).or_insert_with(|| TagWeight {
        tag_name: tag.to_string(),
        positive_score: 0.0,
        negative_score: 0.0,
        is_banned: false,
        is_favorite: false,
    });

    if delta > 0.0 {
        if entry.negative_score > 0.0 {
            let reduce = entry.negative_score.min(delta);
            entry.negative_score = (entry.negative_score - reduce).clamp(0.0, max_score);
            let rem = delta - reduce;
            if rem > 0.0 {
                entry.positive_score = (entry.positive_score + rem).clamp(0.0, max_score);
            }
        } else {
            entry.positive_score = (entry.positive_score + delta).clamp(0.0, max_score);
        }
    } else if delta < 0.0 {
        let abs_d = delta.abs();
        if entry.positive_score > 0.0 {
            let reduce = entry.positive_score.min(abs_d);
            entry.positive_score = (entry.positive_score - reduce).clamp(0.0, max_score);
            let rem = abs_d - reduce;
            if rem > 0.0 {
                entry.negative_score = (entry.negative_score + rem).clamp(0.0, max_score);
            }
        } else {
            entry.negative_score = (entry.negative_score + abs_d).clamp(0.0, max_score);
        }
    }
}

#[tauri::command]
pub async fn taste_react(
    state: State<'_, TasteManager>,
    shikimori_id: String,
    title: String,
    poster_url: String,
    tags: Vec<String>,
    action: String,
    explicit_rating: Option<f64>,
    ai_summary: Option<String>,
    total_episodes: Option<u32>,
    episodes_aired: Option<u32>,
    status_shiki: Option<String>,
    next_episode_at: Option<String>,
    franchise: Option<String>,
) -> Result<TasteStoreData, String> {
    taste_react_core(
        &state,
        shikimori_id,
        title,
        poster_url,
        tags,
        action,
        explicit_rating,
        ai_summary,
        total_episodes,
        episodes_aired,
        status_shiki,
        next_episode_at,
        franchise,
    )
    .await
}

pub async fn taste_react_core(
    state: &TasteManager,
    shikimori_id: String,
    title: String,
    poster_url: String,
    tags: Vec<String>,
    action: String, // like, dislike, watched, skip
    explicit_rating: Option<f64>,
    ai_summary: Option<String>,
    total_episodes: Option<u32>,
    episodes_aired: Option<u32>,
    status_shiki: Option<String>,
    next_episode_at: Option<String>,
    franchise: Option<String>,
) -> Result<TasteStoreData, String> {
    let mut incoming_tags: Vec<String> = tags
        .into_iter()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
        .collect();

    let cached_ai = {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        guard.ai_cache.get(&shikimori_id).cloned()
    };

    let mut resolved_ai_summary = ai_summary.unwrap_or_default();
    let mut new_ai_cache: Option<AiCacheItem> = None;

    if let Some(ref c) = cached_ai {
        if resolved_ai_summary.is_empty() {
            resolved_ai_summary = c.summary.clone();
        }
        for t in &c.trope_tags {
            if !incoming_tags.contains(t) {
                incoming_tags.push(t.clone());
            }
        }
    }

    // Ð•ÑÐ»Ð¸ Ñ€ÐµÐ°ÐºÑ†Ð¸Ñ Ñ‚Ñ€ÐµÐ±ÑƒÐµÑ‚ Ð¿ÐµÑ€ÐµÑÑ‡Ñ‘Ñ‚Ð° Ð²ÐµÑÐ¾Ð² (like/watched/dislike), Ð° Ñ‚ÐµÐ³Ð¾Ð² Ð¸Ð»Ð¸ Groq-Ñ‚Ñ€Ð¾Ð¿Ð¾Ð² ÐµÑ‰Ñ‘ Ð½ÐµÑ‚ â€” Ð´Ð¾Ð³Ñ€ÑƒÐ¶Ð°ÐµÐ¼ Ñ Shikimori + Groq
    if action != "skip" && !shikimori_id.starts_with("hub_") && (incoming_tags.is_empty() || cached_ai.is_none()) {
        if let Ok(client) = http_client() {
            if let Some(meta) = fetch_anime_meta_any(&client, &shikimori_id).await {
                for clean in meta.genres {
                    if !clean.is_empty() && !incoming_tags.iter().any(|x| x == &clean) {
                        incoming_tags.push(clean);
                    }
                }
                if cached_ai.is_none() {
                    if let Ok((sum, tropes)) = run_groq_enrichment(&title, &meta.description, &incoming_tags).await {
                        if resolved_ai_summary.is_empty() {
                            resolved_ai_summary = sum.clone();
                        }
                        for t in &tropes {
                            if !incoming_tags.contains(t) {
                                incoming_tags.push(t.clone());
                            }
                        }
                        new_ai_cache = Some(AiCacheItem {
                            summary: sum,
                            trope_tags: tropes,
                        });
                    }
                }
            }
        }
    }

    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    if let Some(ai_item) = new_ai_cache {
        guard.ai_cache.insert(shikimori_id.clone(), ai_item);
    }

    let is_first_time = !guard.library.contains_key(&shikimori_id);
    let multiplier = if guard.calibration_count < 20 { 2.5 } else { 1.0 };

    let (status, new_delta) = match action.as_str() {
        "like" => ("watching", 250.0 * multiplier),
        "dislike" => ("dropped", -300.0 * multiplier),
        "watched" => {
            let r = explicit_rating.unwrap_or(6.5);
            ("completed", (r - 4.0) * 120.0 * multiplier)
        }
        "skip" => ("skipped", 0.0),
        _ => ("planned", 0.0),
    };

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let prev_entry = guard.library.get(&shikimori_id).cloned();
    let prev_delta = prev_entry.as_ref().map(|e| e.applied_delta).unwrap_or(0.0);
    let prev_tags = prev_entry.as_ref().map(|e| e.tags.clone()).unwrap_or_default();
    let mut prev_watched = prev_entry.as_ref().map(|e| e.watched_episodes.clone()).unwrap_or_default();

    let resolved_total = total_episodes
        .filter(|&v| v > 0)
        .or_else(|| prev_entry.as_ref().map(|e| e.total_episodes).filter(|&v| v > 0))
        .unwrap_or(0);

    if status == "completed" && resolved_total > 0 && prev_watched.is_empty() {
        prev_watched = (1..=resolved_total).collect();
    }

    if prev_delta != 0.0 {
        for tag in &prev_tags {
            if !tag.trim().is_empty() {
                apply_tag_delta(&mut guard.tag_weights, tag.trim(), -prev_delta);
            }
        }
    }

    let mut merged_tags = prev_tags;
    for t in incoming_tags {
        if !merged_tags.contains(&t) {
            merged_tags.push(t);
        }
    }

    if new_delta != 0.0 {
        for tag in &merged_tags {
            if !tag.trim().is_empty() {
                apply_tag_delta(&mut guard.tag_weights, tag.trim(), new_delta);
            }
        }
    }

    let final_summary = if !resolved_ai_summary.is_empty() {
        resolved_ai_summary
    } else {
        prev_entry.as_ref().map(|e| e.ai_summary.clone()).unwrap_or_default()
    };

    guard.library.insert(
        shikimori_id.clone(),
        LibraryEntry {
            shikimori_id,
            title,
            poster_url,
            status: status.to_string(),
            user_rating: explicit_rating.or_else(|| prev_entry.as_ref().and_then(|e| e.user_rating)),
            tags: merged_tags,
            ai_summary: final_summary,
            watched_episodes: prev_watched,
            total_episodes: resolved_total,
            episodes_aired: episodes_aired
                .filter(|&v| v > 0)
                .or_else(|| prev_entry.as_ref().map(|e| e.episodes_aired))
                .unwrap_or(0),
            status_shiki: status_shiki
                .filter(|s| !s.is_empty())
                .or_else(|| prev_entry.as_ref().map(|e| e.status_shiki.clone()))
                .unwrap_or_default(),
            next_episode_at: next_episode_at
                .or_else(|| prev_entry.as_ref().and_then(|e| e.next_episode_at.clone())),
            franchise: franchise
                .or_else(|| prev_entry.as_ref().and_then(|e| e.franchise.clone())),
            applied_delta: new_delta,
            updated_at: now,
        },
    );

    if is_first_time {
        guard.calibration_count += 1;
    }

    state.save(&guard);
    Ok(guard.clone())
}

#[tauri::command]
pub fn taste_auto_watch(
    state: State<'_, TasteManager>,
    shikimori_id: String,
    title: String,
    poster_url: String,
    tags: Vec<String>,
    watched_episodes: Vec<u32>,
    total_episodes: Option<u32>,
) -> Result<TasteStoreData, String> {
    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    if guard.library.contains_key(&shikimori_id) {
        return Ok(guard.clone());
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let cached_summary = guard
        .ai_cache
        .get(&shikimori_id)
        .map(|c| c.summary.clone())
        .unwrap_or_default();

    guard.library.insert(
        shikimori_id.clone(),
        LibraryEntry {
            shikimori_id,
            title,
            poster_url,
            status: "watching".to_string(),
            user_rating: None,
            tags,
            ai_summary: cached_summary,
            watched_episodes,
            total_episodes: total_episodes.unwrap_or(0),
            episodes_aired: 0,
            status_shiki: String::new(),
            next_episode_at: None,
            franchise: None,
            applied_delta: 0.0,
            updated_at: now,
        },
    );

    state.save(&guard);
    Ok(guard.clone())
}

fn reload_from_disk_if_newer(state: &TasteManager) {
    if let Ok(raw) = std::fs::read_to_string(&state.path) {
        if let Ok(disk_data) = serde_json::from_str::<TasteStoreData>(&raw) {
            if let Ok(mut guard) = state.data.lock() {
                *guard = disk_data;
            }
        }
    }
}
#[tauri::command]
pub fn taste_get_store(state: State<'_, TasteManager>) -> Result<TasteStoreData, String> {
    reload_from_disk_if_newer(&state);
    let guard = state.data.lock().map_err(|e| e.to_string())?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn taste_toggle_tag_ban(state: State<'_, TasteManager>, tag_name: String, is_banned: bool) -> Result<TasteStoreData, String> {
    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    let entry = guard.tag_weights.entry(tag_name.clone()).or_insert_with(|| TagWeight {
        tag_name,
        positive_score: 0.0,
        negative_score: 0.0,
        is_banned,
        is_favorite: false,
    });
    entry.is_banned = is_banned;
    state.save(&guard);
    Ok(guard.clone())
}

#[tauri::command]
pub fn taste_adjust_tag(state: State<'_, TasteManager>, tag_name: String, delta: f64) -> Result<TasteStoreData, String> {
    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    apply_tag_delta(&mut guard.tag_weights, &tag_name, delta);
    state.save(&guard);
    Ok(guard.clone())
}

#[tauri::command]
pub fn taste_add_combo_ban(state: State<'_, TasteManager>, tag_a: String, tag_b: String) -> Result<TasteStoreData, String> {
    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    if !tag_a.is_empty() && !tag_b.is_empty() && tag_a != tag_b {
        let id = format!("{}_{}", tag_a, tag_b);
        if !guard.combo_bans.iter().any(|c| c.id == id) {
            guard.combo_bans.push(ComboBan { id, tag_a, tag_b });
        }
    }
    state.save(&guard);
    Ok(guard.clone())
}

#[tauri::command]
pub fn taste_remove_combo_ban(state: State<'_, TasteManager>, id: String) -> Result<TasteStoreData, String> {
    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    guard.combo_bans.retain(|c| c.id != id);
    state.save(&guard);
    Ok(guard.clone())
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct ScoredFeedItem {
    pub anime: ShikiCard,
    pub match_score: f64,
    pub reason: String,
    pub is_wildcard: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct FeedPageResponse {
    pub items: Vec<ScoredFeedItem>,
    pub next_page: u32,
}

#[tauri::command]
pub async fn taste_generate_feed(
    state: State<'_, TasteManager>,
    filter_tag: Option<String>,
    page: Option<u32>,
    exclude_ids: Option<Vec<String>>,
    desired_count: Option<usize>,
) -> Result<FeedPageResponse, String> {
    taste_generate_feed_core(&state, filter_tag, page, exclude_ids, desired_count).await
}

async fn fill_missing_card_genres_and_desc(
    state: &TasteManager,
    items: &mut Vec<ScoredFeedItem>,
    filter_trope: Option<&str>,
) {
    let client = match http_client() {
        Ok(c) => c,
        Err(_) => return,
    };

    let target_trope = filter_trope.map(|s| s.trim()).filter(|s| !s.is_empty());
    let mut work_items = std::mem::take(items);

    // Ð¡Ð½Ð¸Ð¼Ð°ÐµÐ¼ ÑÐ½Ð°Ð¿ÑˆÐ¾Ñ‚ ÐºÑÑˆÐ°, Ñ‡Ñ‚Ð¾Ð±Ñ‹ Ð½Ðµ Ð´ÐµÑ€Ð¶Ð°Ñ‚ÑŒ Mutex Ð²Ð¾ Ð²Ñ€ÐµÐ¼Ñ ÑÐµÑ‚ÐµÐ²Ñ‹Ñ… Ð·Ð°Ð¿Ñ€Ð¾ÑÐ¾Ð²
    let ai_snapshot = state
        .data
        .lock()
        .ok()
        .map(|g| g.ai_cache.clone())
        .unwrap_or_default();

    // ÐŸÐ°Ñ€Ð°Ð»Ð»ÐµÐ»ÑŒÐ½Ð¾ Ð´Ð¾Ð³Ñ€ÑƒÐ¶Ð°ÐµÐ¼ Ð¶Ð°Ð½Ñ€Ñ‹ Ð¸ ÑÐ¸Ð½Ð¾Ð¿ÑÐ¸Ñ Ñ Shikimori Ð¿Ð°Ñ‡ÐºÐ°Ð¼Ð¸ Ð¿Ð¾ 6 Ð·Ð°Ð¿Ñ€Ð¾ÑÐ¾Ð²
    let mut fetched_map: std::collections::HashMap<String, (Vec<String>, String)> =
        std::collections::HashMap::new();

    let to_fetch: Vec<String> = work_items
        .iter()
        .filter(|it| {
            let cached = ai_snapshot.get(&it.anime.id);
            it.anime.tags.is_empty() || cached.map(|c| c.summary.trim().is_empty()).unwrap_or(true)
        })
        .map(|it| it.anime.id.clone())
        .collect();

    for chunk in to_fetch.chunks(6) {
        let mut set = tokio::task::JoinSet::new();
        for id in chunk {
            let c = client.clone();
            let anime_id = id.clone();
            set.spawn(async move {
                let mut genres = Vec::new();
                let mut raw_desc = String::new();
                if let Some(meta) = fetch_anime_meta_any(&c, &anime_id).await {
                    genres = meta.genres;
                    raw_desc = meta.description;
                }
                (anime_id, genres, raw_desc)
            });
        }
        while let Some(res) = set.join_next().await {
            if let Ok((id, genres, raw_desc)) = res {
                fetched_map.insert(id, (genres, raw_desc));
            }
        }
    }

    let mut kept = Vec::with_capacity(work_items.len());
    let mut new_cache_entries: Vec<(String, AiCacheItem)> = Vec::new();

    for mut item in work_items.drain(..) {
        let cached_entry = ai_snapshot.get(&item.anime.id).cloned();
        let mut raw_desc = String::new();

        if let Some((genres, desc)) = fetched_map.remove(&item.anime.id) {
            for g in genres {
                if !item.anime.tags.contains(&g) {
                    item.anime.tags.push(g);
                }
            }
            raw_desc = desc;
        }

        if let Some(trope) = target_trope {
            let (summary, trope_tags) = if let Some(c) = cached_entry.filter(|c| !c.trope_tags.is_empty()) {
                (c.summary, c.trope_tags)
            } else {
                match run_groq_enrichment(&item.anime.title, &raw_desc, &item.anime.tags).await {
                    Ok((sum, tags)) => {
                        new_cache_entries.push((
                            item.anime.id.clone(),
                            AiCacheItem {
                                summary: sum.clone(),
                                trope_tags: tags.clone(),
                            },
                        ));
                        (sum, tags)
                    }
                    Err(_) => (String::new(), Vec::new()),
                }
            };

            if !summary.trim().is_empty() {
                item.reason = summary;
            }

            let matches_trope = trope_tags.iter().any(|t| t.eq_ignore_ascii_case(trope));
            if !matches_trope {
                continue;
            }
            kept.push(item);
            if kept.len() >= 18 {
                break;
            }
        } else {
            if let Some(c) = cached_entry.filter(|c| !c.summary.trim().is_empty()) {
                item.reason = c.summary;
            } else if !raw_desc.trim().is_empty() {
                let mut clean_desc = String::with_capacity(raw_desc.len());
                let mut in_bracket = false;
                for ch in raw_desc.chars() {
                    if ch == '[' {
                        in_bracket = true;
                    } else if ch == ']' {
                        in_bracket = false;
                    } else if !in_bracket {
                        clean_desc.push(ch);
                    }
                }
                let trimmed = clean_desc.trim();
                if !trimmed.is_empty() {
                    let short: String = trimmed.chars().take(260).collect();
                    let formatted = if trimmed.chars().count() > 260 {
                        format!("{}...", short.trim())
                    } else {
                        short
                    };
                    item.reason = formatted.clone();
                    new_cache_entries.push((
                        item.anime.id.clone(),
                        AiCacheItem {
                            summary: formatted,
                            trope_tags: Vec::new(),
                        },
                    ));
                }
            }
            kept.push(item);
            if kept.len() >= 18 {
                break;
            }
        }
    }

    if !new_cache_entries.is_empty() {
        if let Ok(mut g) = state.data.lock() {
            for (k, v) in new_cache_entries {
                g.ai_cache.insert(k, v);
            }
            state.save(&g);
        }
    }

    *items = kept;
}
pub async fn taste_generate_feed_core(
    state: &TasteManager,
    raw_filter: Option<String>,
    page: Option<u32>,
    exclude_ids: Option<Vec<String>>,
    desired_count: Option<usize>,
) -> Result<FeedPageResponse, String> {
    let (filter_tag, filter_trope): (Option<String>, Option<String>) = match raw_filter {
        Some(ref s) if s.contains("::") => {
            let mut parts = s.splitn(2, "::");
            let g = parts.next().unwrap_or("").trim().to_string();
            let t = parts.next().unwrap_or("").trim().to_string();
            (
                if g.is_empty() { None } else { Some(g) },
                if t.is_empty() { None } else { Some(t) },
            )
        }
        other => (other, None),
    };
    let (mut seen_ids, banned_tags, net_weights, combo_bans) = {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        let seen: HashSet<String> = guard.library.keys().cloned().collect();
        let mut banned = HashSet::new();
        let mut nets = HashMap::new();
        for (k, w) in &guard.tag_weights {
            if w.is_banned {
                banned.insert(k.clone());
            }
            nets.insert(k.clone(), w.positive_score - w.negative_score);
        }
        (seen, banned, nets, guard.combo_bans.clone())
    };

    if let Some(ex) = exclude_ids {
        for id in ex {
            seen_ids.insert(id);
        }
    }

    let target_len = desired_count.unwrap_or(18).max(1);
    let mut cur_page = page.unwrap_or(1).max(1);
    let clean_tag = filter_tag.as_deref().map(|s| s.trim()).filter(|s| !s.is_empty());

    // Ð•ÑÐ»Ð¸ Ñ‚ÐµÐ³ â€” Ð¶Ð°Ð½Ñ€ Shikimori, Ñ„Ð¸Ð»ÑŒÑ‚Ñ€ÑƒÐµÐ¼ Ð¿Ñ€ÑÐ¼Ð¾ Ð² API Shikimori; ÐµÑÐ»Ð¸ Ñ‚Ñ€Ð¾Ð¿/ÐºÐ°ÑÑ‚Ð¾Ð¼Ð½Ñ‹Ð¹ Ñ‚ÐµÐ³ â€” Ð¸Ñ‰ÐµÐ¼ Ð¿Ð¾ Ð½Ð°Ð·Ð²Ð°Ð½Ð¸ÑŽ Ð¸Ð»Ð¸ Ð´Ð¾Ð±Ð¸Ñ€Ð°ÐµÐ¼ Ð¸Ð· Ñ‚Ð¾Ð¿Ð°
    let genre_id = clean_tag.and_then(resolve_shiki_genre_id).map(|s| s.to_string());
    let search_query = if clean_tag.is_some() && genre_id.is_none() {
        clean_tag.map(|s| s.to_string())
    } else {
        None
    };

    let mut matched = Vec::new();
    let mut wildcards = Vec::new();

    for attempt in 0..4 {
        let candidates = shiki_catalog_with_genre(
            "popularity".to_string(),
            None,
            search_query.clone(),
            genre_id.clone(),
            Some(cur_page),
        )
        .await?;

        let raw_len = candidates.len();
        cur_page += 1;

        for anime in candidates {
            if seen_ids.contains(&anime.id) {
                continue;
            }
            seen_ids.insert(anime.id.clone());

            if let Some(ft) = clean_tag {
                if genre_id.is_some() && !anime.tags.is_empty() {
                    let ft_low = ft.to_lowercase();
                    if !anime.tags.iter().any(|t| t.to_lowercase() == ft_low) {
                        continue;
                    }
                }
            }

            if anime.tags.iter().any(|t| banned_tags.contains(t)) {
                continue;
            }
            let hit_combo = combo_bans
                .iter()
                .any(|c| anime.tags.contains(&c.tag_a) && anime.tags.contains(&c.tag_b));
            if hit_combo {
                continue;
            }

            let mut total_net = 0.0;
            let mut best_tag = clean_tag
                .map(|s| s.to_string())
                .or_else(|| anime.tags.first().cloned())
                .unwrap_or_else(|| "ÐŸÐ¾Ð´Ð±Ð¾Ñ€ÐºÐ°".to_string());
            let mut best_net = 0.0;

            for t in &anime.tags {
                let w = *net_weights.get(t).unwrap_or(&0.0);
                total_net += w;
                if w > best_net {
                    best_net = w;
                    best_tag = t.clone();
                }
            }

            if total_net < -1500.0 {
                continue;
            }

            if best_net >= 300.0 || clean_tag.is_some() {
                let reason = if best_net >= 300.0 {
                    format!("ÐŸÐ¾ Ñ‚ÐµÐ³Ñƒ Â«{}Â» ({:.0}/10000)", best_tag, best_net.min(10000.0))
                } else {
                    format!("ÐšÐ°Ñ‚ÐµÐ³Ð¾Ñ€Ð¸Ñ Â«{}Â»", best_tag)
                };
                matched.push(ScoredFeedItem {
                    anime,
                    match_score: total_net,
                    reason,
                    is_wildcard: false,
                });
            } else {
                wildcards.push(ScoredFeedItem {
                    anime,
                    match_score: total_net,
                    reason: "Ð¡Ð²ÐµÐ¶Ð¸Ð¹ Ð¿Ð¾Ð¸ÑÐº â€¢ Ð Ð°ÑÑˆÐ¸Ñ€ÐµÐ½Ð¸Ðµ Ð²ÐºÑƒÑÐ°".to_string(),
                    is_wildcard: true,
                });
            }
        }

        if matched.len() + wildcards.len() >= target_len || raw_len == 0 {
            break;
        }
        if attempt == 1 && search_query.is_some() && matched.is_empty() {
            // Ð•ÑÐ»Ð¸ Ð¿Ð¾ Ñ€ÐµÐ´ÐºÐ¾Ð¼Ñƒ Ñ‚Ñ€Ð¾Ð¿Ñƒ Ð¿Ð¾Ð¸ÑÐº Shikimori Ð´Ð°Ð» 0, Ð¿Ñ€ÐµÐºÑ€Ð°Ñ‰Ð°ÐµÐ¼ Ð»Ð¸ÑˆÐ½Ð¸Ðµ Ð·Ð°Ð¿Ñ€Ð¾ÑÑ‹
            break;
        }
    }

    matched.sort_by(|a, b| b.match_score.partial_cmp(&a.match_score).unwrap_or(std::cmp::Ordering::Equal));

    let mut out = Vec::new();
    let (mut m_i, mut w_i) = (0, 0);
    while (m_i < matched.len() || w_i < wildcards.len()) && out.len() < target_len {
        for _ in 0..4 {
            if m_i < matched.len() && out.len() < target_len {
                out.push(matched[m_i].clone());
                m_i += 1;
            }
        }
        if w_i < wildcards.len() && out.len() < target_len {
            out.push(wildcards[w_i].clone());
            w_i += 1;
        }
    }

    fill_missing_card_genres_and_desc(state, &mut out, filter_trope.as_deref()).await;

    Ok(FeedPageResponse {
        items: out,
        next_page: cur_page,
    })
}

#[tauri::command]
pub fn taste_set_episodes(
    state: State<'_, TasteManager>,
    shikimori_id: String,
    title: String,
    poster_url: String,
    tags: Vec<String>,
    episodes: Vec<u32>,
    total_episodes: Option<u32>,
) -> Result<Vec<u32>, String> {
    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    let mut clean_eps: Vec<u32> = episodes.into_iter().filter(|&e| e > 0).collect();
    clean_eps.sort_unstable();
    clean_eps.dedup();

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let cached_summary = guard
        .ai_cache
        .get(&shikimori_id)
        .map(|c| c.summary.clone())
        .unwrap_or_default();

    if let Some(entry) = guard.library.get_mut(&shikimori_id) {
        entry.watched_episodes = clean_eps.clone();
        if let Some(tot) = total_episodes {
            if tot > 0 {
                entry.total_episodes = tot;
            }
        }
        entry.updated_at = now;
        if entry.status == "planned" && !clean_eps.is_empty() {
            entry.status = "watching".to_string();
        }
    } else {
        guard.library.insert(
            shikimori_id.clone(),
            LibraryEntry {
                shikimori_id,
                title,
                poster_url,
                status: if clean_eps.is_empty() { "planned".to_string() } else { "watching".to_string() },
                user_rating: None,
                tags,
                ai_summary: cached_summary,
                watched_episodes: clean_eps.clone(),
                total_episodes: total_episodes.unwrap_or(0),
                episodes_aired: 0,
                status_shiki: String::new(),
                next_episode_at: None,
                franchise: None,
                applied_delta: 0.0,
                updated_at: now,
            },
        );
    }

    state.save(&guard);
    Ok(clean_eps)
}

#[tauri::command]
pub async fn taste_refresh_ongoings(state: State<'_, TasteManager>) -> Result<TasteStoreData, String> {
    taste_refresh_ongoings_core(&state).await
}

pub async fn taste_refresh_ongoings_core(state: &TasteManager) -> Result<TasteStoreData, String> {
    let watching_items: Vec<(String, String, String)> = {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        guard
            .library
            .values()
            .filter(|e| e.status == "watching")
            .map(|e| (e.shikimori_id.clone(), e.title.clone(), e.poster_url.clone()))
            .collect()
    };

    if watching_items.is_empty() {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        return Ok(guard.clone());
    }

    let client = http_client()?;
    let mut updates = Vec::new();
    let mut fixed_posters: HashMap<String, String> = HashMap::new();

    for (id, title, poster) in watching_items.into_iter().take(20) {
        if let Some(st) = fetch_shiki_brief_status(&client, &id).await {
            if !st.image.is_empty() && !st.image.contains("missing_") && !st.image.contains("404") {
                fixed_posters.insert(id.clone(), st.image.clone());
            } else {
                let fixed = resolve_fallback_poster(&client, &id, &title, &st.romaji, &poster).await;
                if fixed != poster {
                    fixed_posters.insert(id.clone(), fixed);
                }
            }
            updates.push(st);
        }
    }

    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    for up in updates {
        if let Some(entry) = guard.library.get_mut(&up.id) {
            entry.status_shiki = up.status;
            if up.episodes > 0 {
                entry.total_episodes = up.episodes;
            }
            entry.episodes_aired = up.episodes_aired;
            entry.next_episode_at = up.next_episode_at;
            if up.franchise.is_some() {
                entry.franchise = up.franchise;
            }
        }
    }
    for (id, new_url) in fixed_posters {
        if let Some(entry) = guard.library.get_mut(&id) {
            entry.poster_url = new_url;
        }
    }
    state.save(&guard);
    Ok(guard.clone())
}


#[tauri::command]
pub async fn taste_enrich_from_shiki(
    state: State<'_, TasteManager>,
    shikimori_id: String,
) -> Result<TasteStoreData, String> {
    enrich_by_shiki_id_inner(&state, &shikimori_id).await
}

pub async fn enrich_by_shiki_id_inner(
    state: &TasteManager,
    shikimori_id: &str,
) -> Result<TasteStoreData, String> {
    if shikimori_id.starts_with("hub_") {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        return Ok(guard.clone());
    }

    let (title, existing_tags, cached_hit) = {
        let guard = state.data.lock().map_err(|e| e.to_string())?;
        let entry = guard.library.get(shikimori_id).cloned();
        let cached = guard.ai_cache.get(shikimori_id).cloned();
        (
            entry.as_ref().map(|e| e.title.clone()).unwrap_or_default(),
            entry.as_ref().map(|e| e.tags.clone()).unwrap_or_default(),
            cached,
        )
    };

    if let Some(c) = cached_hit {
        if !c.summary.trim().is_empty() {
            let mut guard = state.data.lock().map_err(|e| e.to_string())?;
            if let Some(lib_item) = guard.library.get_mut(shikimori_id) {
                lib_item.ai_summary = c.summary;
                let existing_lower: std::collections::HashSet<String> =
                    lib_item.tags.iter().map(|s| s.to_lowercase()).collect();
                for t in c.trope_tags {
                    if !existing_lower.contains(&t.to_lowercase()) && !lib_item.tags.contains(&t) {
                        lib_item.tags.push(t);
                    }
                }
                state.save(&guard);
            }
            return Ok(guard.clone());
        }
    }

    let client = http_client()?;
    let meta = fetch_anime_meta_any(&client, shikimori_id)
        .await
        .ok_or_else(|| "ÐÐµ ÑƒÐ´Ð°Ð»Ð¾ÑÑŒ Ð·Ð°Ð³Ñ€ÑƒÐ·Ð¸Ñ‚ÑŒ Ð´Ð°Ð½Ð½Ñ‹Ðµ Ñ‚Ð°Ð¹Ñ‚Ð»Ð° Ð½Ð¸ Ñ Shikimori, Ð½Ð¸ Ñ Jikan".to_string())?;

    let resolved_title = if !title.is_empty() {
        title
    } else if !meta.title.trim().is_empty() {
        meta.title.clone()
    } else {
        "ÐÐ½Ð¸Ð¼Ðµ".to_string()
    };

    let mut genres = existing_tags;
    let mut genre_names_lower = std::collections::HashSet::new();
    for clean in meta.genres {
        if !clean.is_empty() {
            genre_names_lower.insert(clean.to_lowercase());
            if !genres.contains(&clean) {
                genres.push(clean);
            }
        }
    }

    let (summary, trope_tags) = run_groq_enrichment(&resolved_title, &meta.description, &genres).await?;
    let final_summary = if summary.trim().is_empty() {
        "ÐšÑ€Ð°Ñ‚ÐºÐ¾Ðµ Ð¾Ð¿Ð¸ÑÐ°Ð½Ð¸Ðµ Ð½ÐµÐ´Ð¾ÑÑ‚ÑƒÐ¿Ð½Ð¾.".to_string()
    } else {
        summary
    };

    // ÐžÑ‚ÑÐµÐ¸Ð²Ð°ÐµÐ¼ Ñ‚Ñ€Ð¾Ð¿-Ñ‚ÐµÐ³Ð¸, ÐºÐ¾Ñ‚Ð¾Ñ€Ñ‹Ðµ ÑÐ¾Ð²Ð¿Ð°Ð´Ð°ÑŽÑ‚ Ñ Ð¶Ð°Ð½Ñ€Ð°Ð¼Ð¸ Shikimori
    let filtered_tropes: Vec<String> = trope_tags
        .into_iter()
        .filter(|t| {
            let low = t.to_lowercase();
            !genre_names_lower.contains(&low) && !(low == "Ð¿ÐµÑ€ÐµÑ€Ð¾Ð¶Ð´ÐµÐ½Ð¸Ðµ" && genre_names_lower.contains("Ð¸ÑÑÐºÐ°Ð¹"))
        })
        .collect();

    let mut guard = state.data.lock().map_err(|e| e.to_string())?;
    guard.ai_cache.insert(
        shikimori_id.to_string(),
        AiCacheItem {
            summary: final_summary.clone(),
            trope_tags: filtered_tropes.clone(),
        },
    );
    if let Some(lib_item) = guard.library.get_mut(shikimori_id) {
        lib_item.ai_summary = final_summary;
        for g in genres {
            if !lib_item.tags.contains(&g) {
                lib_item.tags.push(g);
            }
        }
        for t in filtered_tropes {
            if !lib_item.tags.contains(&t) {
                lib_item.tags.push(t);
            }
        }
    }
    state.save(&guard);
    Ok(guard.clone())
}




// ============================================================================
// Ð’Ð¡Ð¢Ð ÐžÐ•ÐÐÐ«Ð™ HTTP-Ð¡Ð•Ð Ð’Ð•Ð  Ð”Ð›Ð¯ IPHONE / PWA ÐÐ ÐŸÐžÐ Ð¢Ð£ 41000 (Ð¢ÐžÐšÐ•Ð: churban228)
// ============================================================================

#[derive(serde::Deserialize)]
struct ApiReactPayload {
    shikimori_id: String,
    title: String,
    poster_url: String,
    tags: Vec<String>,
    action: String,
    explicit_rating: Option<f64>,
    ai_summary: Option<String>,
    total_episodes: Option<u32>,
    episodes_aired: Option<u32>,
    status_shiki: Option<String>,
    next_episode_at: Option<String>,
    franchise: Option<String>,
}

#[derive(serde::Deserialize)]
struct ApiFeedPayload {
    filter_tag: Option<String>,
    filter_trope: Option<String>,
    page: Option<u32>,
    exclude_ids: Option<Vec<String>>,
    desired_count: Option<usize>,
}

#[derive(serde::Deserialize)]
struct ApiTagRulePayload {
    tag_name: String,
    is_favorite: bool,
    is_banned: bool,
}

#[derive(serde::Deserialize)]
struct ApiComboPayload {
    tag_a: String,
    tag_b: String,
}

#[derive(serde::Deserialize)]
struct ApiComboDelPayload {
    id: String,
}

#[derive(serde::Deserialize)]
struct ApiEnrichPayload {
    shikimori_id: String,
}

fn get_or_create_mobile_token(state: &TasteManager) -> String {
    let token = "churban228".to_string();
    let token_path = state.path.with_file_name("mobile_token.txt");
    let _ = std::fs::write(&token_path, &token);
    token
}

fn check_auth(headers: &axum::http::HeaderMap, expected_token: &str) -> Result<(), axum::http::StatusCode> {
    let provided = headers
        .get("x-Lumio-token")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim())
        .unwrap_or("");
    if provided == expected_token {
        Ok(())
    } else {
        Err(axum::http::StatusCode::UNAUTHORIZED)
    }
}

pub fn spawn_mobile_web_server(manager: std::sync::Arc<TasteManager>, dist_dir: std::path::PathBuf) {
    let token = get_or_create_mobile_token(&manager);
    println!("==========================================================");
    println!("[Lumio Mobile Sync] Ð¡ÐµÑ€Ð²ÐµÑ€ Ð·Ð°Ð¿ÑƒÑ‰ÐµÐ½ Ð½Ð° Ð¿Ð¾Ñ€Ñ‚Ñƒ 41000");
    println!("[Lumio Mobile Sync] Ð¢Ð¾ÐºÐµÐ½ Ð´Ð¾ÑÑ‚ÑƒÐ¿Ð° Ð´Ð»Ñ iPhone: {}", token);
    println!("==========================================================");

    tauri::async_runtime::spawn(async move {
        use axum::{
            extract::{Json, State as AxumState},
            http::{HeaderMap, StatusCode},
            routing::{get, post},
            Router,
        };
        use tower_http::{
            cors::{Any, CorsLayer},
            services::{ServeDir, ServeFile},
        };

        #[derive(Clone)]
        struct WebCtx {
            taste: std::sync::Arc<TasteManager>,
            token: String,
        }

        let ctx = WebCtx {
            taste: manager,
            token,
        };

        async fn api_ping(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
        ) -> Result<Json<serde_json::Value>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            Ok(Json(serde_json::json!({ "ok": true })))
        }

        async fn api_get_store(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            reload_from_disk_if_newer(&ctx.taste);
            let guard = ctx.taste.data.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Json(guard.clone()))
        }

        async fn api_react(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
            Json(p): Json<ApiReactPayload>,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let res = taste_react_core(
                &ctx.taste,
                p.shikimori_id,
                p.title,
                p.poster_url,
                p.tags,
                p.action,
                p.explicit_rating,
                p.ai_summary,
                p.total_episodes,
                p.episodes_aired,
                p.status_shiki,
                p.next_episode_at,
                p.franchise,
            )
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Json(res))
        }

        async fn api_feed(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
            Json(p): Json<ApiFeedPayload>,
        ) -> Result<Json<FeedPageResponse>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let combined_filter = match (p.filter_tag, p.filter_trope) {
                (Some(g), Some(t)) if !t.trim().is_empty() => Some(format!("{}::{}", g.trim(), t.trim())),
                (Some(g), _) => Some(g),
                (None, Some(t)) if !t.trim().is_empty() => Some(format!("::{}", t.trim())),
                _ => None,
            };
            let res = taste_generate_feed_core(
                &ctx.taste,
                combined_filter,
                p.page,
                p.exclude_ids,
                p.desired_count,
            )
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Json(res))
        }

        async fn api_tag_rule(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
            Json(p): Json<ApiTagRulePayload>,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let mut guard = ctx.taste.data.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let entry = guard.tag_weights.entry(p.tag_name.clone()).or_insert_with(|| TagWeight {
                tag_name: p.tag_name,
                positive_score: 0.0,
                negative_score: 0.0,
                is_banned: false,
                is_favorite: false,
            });
            entry.is_favorite = p.is_favorite;
            entry.is_banned = p.is_banned;
            ctx.taste.save(&guard);
            Ok(Json(guard.clone()))
        }

        async fn api_combo_add(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
            Json(p): Json<ApiComboPayload>,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let mut guard = ctx.taste.data.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            let ta = p.tag_a.trim().to_string();
            let tb = p.tag_b.trim().to_string();
            if !ta.is_empty() && !tb.is_empty() && ta != tb {
                let id = format!("{}_{}", ta, tb);
                if !guard.combo_bans.iter().any(|c| c.id == id) {
                    guard.combo_bans.push(ComboBan { id, tag_a: ta, tag_b: tb });
                }
                ctx.taste.save(&guard);
            }
            Ok(Json(guard.clone()))
        }

        async fn api_combo_del(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
            Json(p): Json<ApiComboDelPayload>,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let mut guard = ctx.taste.data.lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            guard.combo_bans.retain(|c| c.id != p.id);
            ctx.taste.save(&guard);
            Ok(Json(guard.clone()))
        }

        async fn api_enrich(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
            Json(p): Json<ApiEnrichPayload>,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let res = enrich_by_shiki_id_inner(&ctx.taste, &p.shikimori_id)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Json(res))
        }

        let index_html = dist_dir.join("index.html");
        let static_service = ServeDir::new(&dist_dir).not_found_service(ServeFile::new(index_html));

        #[derive(Deserialize)]
        struct ApiCatalogPayload {
            order: Option<String>,
            status: Option<String>,
            search: Option<String>,
            page: Option<u32>,
        }

        async fn api_catalog(
            headers: HeaderMap,
            Json(p): Json<ApiCatalogPayload>,
        ) -> Result<Json<Vec<ShikiCard>>, StatusCode> {
            let token = std::env::var("Lumio_MOBILE_TOKEN").unwrap_or_else(|_| "churban228".to_string());
            check_auth(&headers, &token)?;
            let order = p.order.unwrap_or_else(|| "popularity".to_string());
            let items = crate::shiki_kodik::shiki_catalog(order, p.status, p.search, p.page)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Json(items))
        }

        async fn api_refresh_ongoings(
            AxumState(ctx): AxumState<WebCtx>,
            headers: HeaderMap,
        ) -> Result<Json<TasteStoreData>, StatusCode> {
            check_auth(&headers, &ctx.token)?;
            let updated = taste_refresh_ongoings_core(&ctx.taste)
                .await
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            Ok(Json(updated))
        }
        let app = Router::new()
            .route("/api/catalog", post(api_catalog))
            .route("/api/refresh_ongoings", post(api_refresh_ongoings))
            .route("/api/ping", get(api_ping))
            .route("/api/store", get(api_get_store))
            .route("/api/react", post(api_react))
            .route("/api/feed", post(api_feed))
            .route("/api/tag_rule", post(api_tag_rule))
            .route("/api/combo_add", post(api_combo_add))
            .route("/api/combo_del", post(api_combo_del))
            .route("/api/enrich", post(api_enrich))
            .fallback_service(static_service)
            .layer(CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any))
            .with_state(ctx);

        let listener = match tokio::net::TcpListener::bind("0.0.0.0:41000").await {
            Ok(l) => l,
            Err(e) => {
                eprintln!("[Lumio Mobile Sync] ÐžÑˆÐ¸Ð±ÐºÐ° Ð¿Ñ€Ð¸Ð²ÑÐ·ÐºÐ¸ Ð¿Ð¾Ñ€Ñ‚Ð° 41000: {}", e);
                return;
            }
        };
        let _ = axum::serve(listener, app).await;
    });
}














