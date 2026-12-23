use crate::my_tab_state::{ComboAction, RulesConfig, TitleRecord};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RankedTitle {
    pub record: TitleRecord,
    pub score: i32,
    pub matched_combo_ids: Vec<String>,
}

/// Ранжирует и фильтрует список тайтлов по весам, жёсткому бану и комбо-банам.
pub fn rank_and_filter_titles<'a, I>(titles: I, rules: &RulesConfig) -> Vec<RankedTitle>
where
    I: IntoIterator<Item = &'a TitleRecord>,
{
    let mut results = Vec::new();

    for item in titles {
        let item_tags: HashSet<&str> = item.tags.iter().map(|t| t.as_str()).collect();

        // 1. Жёсткий бан тегов: любой запрещённый тег скрывает тайтл целиком.
        if item_tags
            .iter()
            .any(|tag| rules.hard_banned_tags.contains(*tag))
        {
            continue;
        }

        // 2. Комбо-баны: проверяем, все ли теги правила есть у тайтла.
        let mut combo_penalty = 0i32;
        let mut matched_combo_ids = Vec::new();
        let mut hidden_by_combo = false;

        for combo in &rules.combo_bans {
            if combo.tags.is_empty() {
                continue;
            }
            let all_present = combo.tags.iter().all(|t| item_tags.contains(t.as_str()));
            if all_present {
                matched_combo_ids.push(combo.id.clone());
                match combo.action {
                    ComboAction::Hide => {
                        hidden_by_combo = true;
                        break;
                    }
                    ComboAction::Penalty(pts) => {
                        combo_penalty += pts;
                    }
                }
            }
        }

        if hidden_by_combo {
            continue;
        }

        // 3. Сумма весов тегов + штрафы комбо-банов.
        let mut score = 0i32;
        for tag in &item_tags {
            if let Some(w) = rules.tag_weights.get(*tag) {
                score += *w;
            }
        }
        score -= combo_penalty.abs();

        results.push(RankedTitle {
            record: item.clone(),
            score,
            matched_combo_ids,
        });
    }

    // 4. Сортировка: по убыванию балла, затем по алфавиту названия.
    results.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| a.record.title.cmp(&b.record.title))
    });

    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::my_tab_state::{ComboBanRule, TitleRecord};

    #[test]
    fn filters_hard_bans_applies_combos_and_sorts() {
        let mut rules = RulesConfig::default();
        rules.set_tag_weight("экшен", 10);
        rules.set_tag_weight("драма", 4);
        rules.set_tag_weight("гарем", -6);
        rules.ban_tag("спойлер");
        rules.add_combo_ban(ComboBanRule::new(
            "hide_combo",
            &["экшен", "гарем"],
            ComboAction::Hide,
        ));
        rules.add_combo_ban(ComboBanRule::new(
            "pen_combo",
            &["драма", "гарем"],
            ComboAction::Penalty(3),
        ));

        let t1 = TitleRecord::new("1", "Alpha", vec!["экшен".into(), "драма".into()]);
        let t2 = TitleRecord::new("2", "Beta", vec!["экшен".into(), "гарем".into()]);
        let t3 = TitleRecord::new("3", "Gamma", vec!["драма".into(), "гарем".into()]);
        let t4 = TitleRecord::new("4", "Delta", vec!["экшен".into(), "спойлер".into()]);

        let ranked = rank_and_filter_titles([&t1, &t2, &t3, &t4], &rules);
        let ids: Vec<&str> = ranked.iter().map(|r| r.record.id.as_str()).collect();

        assert_eq!(ids, vec!["1", "3"]);
        assert_eq!(ranked[0].score, 14);
        assert_eq!(ranked[1].score, -5);
    }
}