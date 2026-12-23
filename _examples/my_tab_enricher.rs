use crate::my_tab_state::{normalize_tags, EnrichmentEntry, TabPersistentState};

/// Проверяет, есть ли уже готовое обогащение в кэше по id тайтла.
pub fn get_cached_enrichment(
    state: &TabPersistentState,
    title_id: &str,
) -> Option<EnrichmentEntry> {
    state.enrichment_cache.get(title_id).cloned()
}

/// Нормализует и сохраняет обогащение в кэш, убирая запрещённые теги из бан-листа.
/// Подходит как для ответа от внешнего ИИ/API, так и для локального черновика.
pub fn store_spoiler_free_enrichment(
    state: &mut TabPersistentState,
    title_id: &str,
    raw_summary: &str,
    raw_trope_tags: &[String],
) -> EnrichmentEntry {
    let cleaned_summary = clean_spoiler_free_summary(raw_summary);
    let cleaned_tags: Vec<String> = normalize_tags(raw_trope_tags)
        .into_iter()
        .filter(|tag| !state.rules.hard_banned_tags.contains(tag))
        .collect();

    state.put_enrichment(title_id, cleaned_summary, &cleaned_tags);
    state
        .enrichment_cache
        .get(title_id)
        .cloned()
        .unwrap_or(EnrichmentEntry {
            spoiler_free_summary: String::new(),
            trope_tags: Vec::new(),
        })
}

/// Простая очистка текста пересказа от лишних пробелов и переносов строк.
fn clean_spoiler_free_summary(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Лёгкий локальный fallback-пересказ без спойлеров на случай, если ИИ/API ещё не вызывался.
pub fn build_local_fallback_summary(title_name: &str, tags: &[String]) -> String {
    let clean_title = title_name.trim();
    let norm_tags = normalize_tags(tags);
    if norm_tags.is_empty() {
        format!("{clean_title}: краткая карточка тайтла без спойлеров.")
    } else {
        let preview_tags: Vec<String> = norm_tags.into_iter().take(4).collect();
        format!(
            "{clean_title}: тайтл с акцентом на теги — {}. Краткое описание без спойлеров.",
            preview_tags.join(", ")
        )
    }
}