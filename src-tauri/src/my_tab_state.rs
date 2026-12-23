#![allow(dead_code)]
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::Path;

/// Приводит тег к единому виду: trim + lowercase.
pub fn normalize_tag(raw: &str) -> String {
    raw.trim().to_lowercase()
}

/// Нормализует список тегов без дублей, сохраняя порядок.
pub fn normalize_tags(tags: &[String]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for t in tags {
        let norm = normalize_tag(t);
        if !norm.is_empty() && seen.insert(norm.clone()) {
            out.push(norm);
        }
    }
    out
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum WatchStatus {
    Planned,
    Watching,
    Completed,
    Dropped,
    OnHold,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TitleRecord {
    pub id: String,
    pub title: String,
    pub tags: Vec<String>,
    pub rating: Option<f32>,
    pub status: Option<WatchStatus>,
}

impl TitleRecord {
    pub fn new(id: impl Into<String>, title: impl Into<String>, tags: Vec<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            tags: normalize_tags(&tags),
            rating: None,
            status: None,
        }
    }

    pub fn set_tags(&mut self, tags: Vec<String>) {
        self.tags = normalize_tags(&tags);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ComboAction {
    Hide,
    Penalty(i32),
}

/// Правило запрещённого сочетания тегов (все теги из `tags` должны быть у тайтла).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ComboBanRule {
    pub id: String,
    pub tags: BTreeSet<String>,
    pub action: ComboAction,
}

impl ComboBanRule {
    pub fn new(id: impl Into<String>, tags: &[&str], action: ComboAction) -> Self {
        let norm_tags: BTreeSet<String> = tags
            .iter()
            .map(|t| normalize_tag(t))
            .filter(|t| !t.is_empty())
            .collect();
        Self {
            id: id.into(),
            tags: norm_tags,
            action,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq, Eq)]
pub struct RulesConfig {
    /// Веса тегов (+ / -).
    pub tag_weights: HashMap<String, i32>,
    /// Жёсткий бан-лист тегов (тайтл с любым из этих тегов скрывается).
    pub hard_banned_tags: HashSet<String>,
    /// Правила комбо-банов.
    pub combo_bans: Vec<ComboBanRule>,
}

impl RulesConfig {
    pub fn set_tag_weight(&mut self, tag: &str, weight: i32) {
        let norm = normalize_tag(tag);
        if norm.is_empty() {
            return;
        }
        if weight == 0 {
            self.tag_weights.remove(&norm);
        } else {
            self.tag_weights.insert(norm, weight);
        }
    }

    pub fn ban_tag(&mut self, tag: &str) {
        let norm = normalize_tag(tag);
        if !norm.is_empty() {
            self.hard_banned_tags.insert(norm);
        }
    }

    pub fn unban_tag(&mut self, tag: &str) {
        let norm = normalize_tag(tag);
        self.hard_banned_tags.remove(&norm);
    }

    pub fn add_combo_ban(&mut self, mut rule: ComboBanRule) {
        rule.tags = rule
            .tags
            .into_iter()
            .map(|t| normalize_tag(&t))
            .filter(|t| !t.is_empty())
            .collect();
        if rule.tags.len() >= 2 {
            self.combo_bans.retain(|r| r.id != rule.id);
            self.combo_bans.push(rule);
        }
    }
}

/// Закэшированный результат ИИ-обогащения по id тайтла.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnrichmentEntry {
    pub spoiler_free_summary: String,
    pub trope_tags: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TabPersistentState {
    pub rules: RulesConfig,
    pub titles: HashMap<String, TitleRecord>,
    /// Кэш обогащения по id тайтла.
    pub enrichment_cache: HashMap<String, EnrichmentEntry>,
}

impl TabPersistentState {
    pub fn upsert_title(&mut self, mut item: TitleRecord) {
        item.tags = normalize_tags(&item.tags);
        self.titles.insert(item.id.clone(), item);
    }

    /// Сохраняет обогащение в кэш, отбрасывая теги из жёсткого бан-листа.
    pub fn put_enrichment(
        &mut self,
        title_id: impl Into<String>,
        summary: impl Into<String>,
        trope_tags: &[String],
    ) {
        let filtered_tags: Vec<String> = normalize_tags(trope_tags)
            .into_iter()
            .filter(|t| !self.rules.hard_banned_tags.contains(t))
            .collect();

        self.enrichment_cache.insert(
            title_id.into(),
            EnrichmentEntry {
                spoiler_free_summary: summary.into().trim().to_string(),
                trope_tags: filtered_tags,
            },
        );
    }

    /// Пересчитывает кэш обогащения при изменении жёсткого бан-листа.
    pub fn scrub_cache_against_hard_bans(&mut self) {
        for entry in self.enrichment_cache.values_mut() {
            entry
                .trope_tags
                .retain(|t| !self.rules.hard_banned_tags.contains(t));
        }
    }

    pub fn load_from_file(path: &Path) -> io::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path)?;
        let state: Self = serde_json::from_str(&raw)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        Ok(state)
    }

    pub fn save_to_file(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)?;
            }
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        fs::write(path, json)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_tags_and_filters_banned_enrichment_tags() {
        let mut state = TabPersistentState::default();
        state.rules.set_tag_weight("  Экшен ", 5);
        state.rules.ban_tag("  Спойлер-Тег ");

        let title = TitleRecord::new("101", "Test Title", vec!["экшен".into(), " ЭКШЕН ".into()]);
        state.upsert_title(title);

        state.put_enrichment(
            "101",
            "Короткое описание без спойлеров.",
            &["экшен".into(), "спойлер-тег".into(), "ТропА".into()],
        );

        assert_eq!(state.rules.tag_weights.get("экшен"), Some(&5));
        let cached = state.enrichment_cache.get("101").unwrap();
        assert_eq!(cached.trope_tags, vec!["экшен", "тропа"]);
    }
}
