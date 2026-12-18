//! The Badge Codex.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use rayon::prelude::*;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Row};
use super::prefab;
use super::prefab_ally::{infer_mastery_base, load_multipliers_map, GameFiles, LanguageMap, MultiplierMap, PrefabIndex};
use crate::py;
use crate::game::archive::IndexedFile;

pub const BADGE_PREFIX: &str = "collections/badge/";
pub const TIER_ORDER: [&str; 7] = ["bronze", "silver", "gold", "platinum", "diamond", "obsidian", "trovium"];

/// `boxesopened_platinum` -> `("boxesopened", "Platinum")`.
pub fn split_group_tier(stem: &str) -> (String, String) {
    if let Some((group, tier)) = stem.rsplit_once('_') {
        if TIER_ORDER.contains(&tier) {
            return (group.to_string(), py::title(tier));
        }
    }
    (stem.to_string(), String::new())
}

pub fn load_badge_category_map(game: &GameFiles) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    for category in prefab::collection(game, "badge")? {
        for member in &category.members {
            out.entry(py::stem_any_sep(&member.replace('\\', "/")).to_string()).or_insert_with(|| category.name.clone());
        }
    }
    Ok(out)
}

/// `(base, multiplier, mastery)`; a missing or zero multiplier counts as 1.
pub fn compute_badge_mastery(identifier: &str, multipliers: &MultiplierMap) -> (i64, i64, i64) {
    let (_, base) = infer_mastery_base(identifier);
    let mult = multipliers.get(identifier).map(|r| r.multiplier).filter(|&m| m != 0).unwrap_or(1);
    (base, mult, base * mult)
}

/// Sorted by position in `order`, unknown last.
pub fn sort_by_order(values: HashSet<String>, order: &[&str]) -> Vec<String> {
    let mut v: Vec<String> = values.into_iter().collect();
    v.sort();
    v.sort_by_key(|t| order.iter().position(|o| *o == t.to_lowercase()).unwrap_or(99));
    v
}

pub fn build_badges_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_badges_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

/// The badges with their language strings still unresolved.
pub struct ParsedBadges {
    game_path: String,
    rows: Vec<Row>,
    parse_failures: Vec<String>,
}

pub fn parse_badges_dataset(game_path: &Path) -> Result<ParsedBadges> {
    let game = &GameFiles::open(game_path);
    let index = PrefabIndex::build(game)?;
    let multipliers = load_multipliers_map(game)?;
    let categories = load_badge_category_map(game)?;

    let mut lookups: Vec<&str> = index.keys().filter(|k| k.starts_with(BADGE_PREFIX) && k.ends_with(".binfab")).collect();
    lookups.sort_unstable();
    let files: Vec<&IndexedFile> = lookups.iter().map(|k| index.get(k).unwrap()).collect();
    let mut rows = Vec::new();
    let mut parse_failures = Vec::new();
    for (file, p) in files.iter().zip(prefab::read_many(&files)?) {
        let identifier = file.full_path.strip_suffix(".binfab").unwrap_or(&file.full_path).to_string();
        let Some(p) = p else {
            parse_failures.push(file.full_path.clone());
            continue;
        };
        let stem = identifier.rsplit('/').next().unwrap_or("").to_string();
        let (name, desc) = prefab::item_text(&identifier, &p);
        let (group, tier) = split_group_tier(&stem);
        let (base, mult, mastery) = compute_badge_mastery(&identifier, &multipliers);
        let row = json!({
            "name": "",
            "desc": "",
            "group": group,
            "tier": tier,
            "in_game_category": categories.get(&stem).cloned().unwrap_or_default(),
            "mastery": mastery,
            "base": base,
            "multiplier": mult,
            "blueprint": prefab::blueprint(&p),
            "filename": identifier,
            "name_key": prefab::component(&p, "item").map_or("", |i| prefab::text(&i["name"])),
        });
        rows.push(Row::new(identifier, row, name, desc));
    }
    Ok(ParsedBadges { game_path: py::path_str_simple(game_path), rows, parse_failures })
}

impl Localize for ParsedBadges {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let rows: Map<String, Value> = self.rows.par_iter().map(|r| (r.id.clone(), Value::Object(r.localize(language)))).collect::<Vec<_>>().into_iter().collect();

        let str_set = |field: &str| -> HashSet<String> { rows.values().filter_map(|r| r[field].as_str()).filter(|s| !s.is_empty()).map(str::to_string).collect() };
        let categories_sorted: Vec<String> = str_set("in_game_category").into_iter().collect::<BTreeSet<_>>().into_iter().collect();
        let groups: HashSet<&str> = rows.values().filter_map(|r| r["group"].as_str()).collect();
        let count = |f: &dyn Fn(&Value) -> bool| rows.values().filter(|r| f(r)).count();
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("badge_count".into(), json!(rows.len()));
        manifest.insert("tiers".into(), json!(sort_by_order(str_set("tier"), &TIER_ORDER)));
        manifest.insert("in_game_categories".into(), json!(categories_sorted));
        manifest.insert("group_count".into(), json!(groups.len()));
        manifest.insert("decoded_names".into(), json!(count(&|r| r["name"] != "")));
        manifest.insert("decoded_descriptions".into(), json!(count(&|r| r["desc"] != "")));
        manifest.insert("with_mastery".into(), json!(count(&|r| r["mastery"].as_i64().unwrap_or(0) > 0)));
        manifest.insert("total_mastery".into(), json!(rows.values().map(|r| r["mastery"].as_i64().unwrap_or(0)).sum::<i64>()));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        Ok((rows, manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers() {
        assert_eq!(split_group_tier("boxesopened_platinum"), ("boxesopened".into(), "Platinum".into()));
        assert_eq!(split_group_tier("dragon_beard"), ("dragon_beard".into(), String::new()));
    }
}
