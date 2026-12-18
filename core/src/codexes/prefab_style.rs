//! The Style Codex (the `equipment/` appearance prefabs).

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use anyhow::Result;
use rayon::prelude::*;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Row};
use super::prefab;
use super::prefab_ally::{GameFiles, LanguageMap, PrefabIndex};
use crate::py;
use crate::game::archive::IndexedFile;

pub const STYLE_PREFIX: &str = "equipment/";
const EQUIPMENT_APPEARANCE_BASE: i64 = 1;
const FAMILY_TOKENS: [(&str, &str); 16] = [
    ("banner", "Banner"),
    ("helm", "Hat"),
    ("hat", "Hat"),
    ("face", "Face"),
    ("hair", "Hair"),
    ("mask", "Face"),
    ("weapon", "Weapon"),
    ("sword", "Weapon"),
    ("staff", "Weapon"),
    ("bow", "Weapon"),
    ("gun", "Weapon"),
    ("pistol", "Weapon"),
    ("spear", "Weapon"),
    ("fist", "Weapon"),
    ("axe", "Weapon"),
    ("lance", "Weapon"),
];

/// The prefab stem: the style's stable equipment id.
pub fn equipment_id(rel: &str) -> String {
    let s = rel.replace('\\', "/");
    let last = s.rsplit('/').next().unwrap_or("");
    last.strip_suffix(".binfab").unwrap_or(last).to_string()
}

pub fn style_family(rel: &str) -> &'static str {
    let stem = equipment_id(rel).to_lowercase();
    FAMILY_TOKENS.iter().find(|(t, _)| stem.contains(t)).map_or("", |(_, l)| l)
}

/// The multiplier of the first model the style renders that the table lists.
fn multiplier_for(models: &[&str], rows: &HashMap<String, i64>) -> Option<i64> {
    models.iter().find_map(|m| rows.get(&prefab::appearance_key(m)).copied())
}

pub fn build_styles_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_styles_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

/// The styles with their language strings still unresolved.
pub struct ParsedStyles {
    game_path: String,
    rows: Vec<Row>,
    parse_failures: Vec<String>,
}

pub fn parse_styles_dataset(game_path: &Path) -> Result<ParsedStyles> {
    let game = &GameFiles::open(game_path);
    let index = PrefabIndex::build(game)?;
    let multipliers = prefab::appearance_multipliers(game, "meta/multipliers.binfab")?;
    let geode = prefab::appearance_multipliers(game, "meta/geode_multipliers.binfab")?;

    let mut lookups: Vec<&str> = index.keys().filter(|k| k.starts_with(STYLE_PREFIX) && k.ends_with(".binfab")).collect();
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
        let eid = equipment_id(&identifier);
        let (name, desc) = prefab::item_text(&identifier, &p);
        let item = prefab::component(&p, "item");
        let family = style_family(&identifier);
        let category = if family.is_empty() { item.map_or("", |i| prefab::text(&i["category"])) } else { family };
        let models = prefab::models(&p);
        let row = json!({
            "name": "",
            "desc": "",
            "category": category,
            "family": family,
            "equipment_ref": eid,
            "mastery": multiplier_for(&models, &multipliers).map_or(EQUIPMENT_APPEARANCE_BASE, |m| EQUIPMENT_APPEARANCE_BASE * m),
            "mastery_geode": multiplier_for(&models, &geode).map(|m| EQUIPMENT_APPEARANCE_BASE * m),
            "blueprint": models.first().copied().unwrap_or(""),
            "filename": identifier,
            "name_key": item.map_or("", |i| prefab::text(&i["name"])),
        });
        rows.push(Row::new(identifier, row, name, desc));
    }
    Ok(ParsedStyles { game_path: py::path_str_simple(game_path), rows, parse_failures })
}

impl Localize for ParsedStyles {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let rows: Map<String, Value> = self.rows.par_iter().map(|r| (r.id.clone(), Value::Object(r.localize(language)))).collect::<Vec<_>>().into_iter().collect();

        let families: BTreeSet<&str> = rows.values().filter_map(|r| r["family"].as_str()).filter(|s| !s.is_empty()).collect();
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("style_count".into(), json!(rows.len()));
        manifest.insert("families".into(), json!(families));
        manifest.insert("decoded_names".into(), json!(rows.values().filter(|r| r["name"] != "").count()));
        manifest.insert("decoded_descriptions".into(), json!(rows.values().filter(|r| r["desc"] != "").count()));
        manifest.insert("with_geode".into(), json!(rows.values().filter(|r| r["mastery_geode"].as_i64().unwrap_or(0) != 0).count()));
        manifest.insert("total_mastery".into(), json!(rows.values().map(|r| r["mastery"].as_i64().unwrap_or(0)).sum::<i64>()));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        Ok((rows, manifest))
    }
}
