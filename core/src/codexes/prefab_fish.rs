//! The Fish Codex.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use anyhow::Result;
use indexmap::IndexMap;
use rayon::prelude::*;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Row};
use super::prefab;
use super::prefab_ally::{GameFiles, LanguageMap, PrefabIndex};
use super::prefab_badge::sort_by_order;
use crate::py;
use crate::game::archive::IndexedFile;

pub const FISH_PREFIX: &str = "item/fish/";
const CATALOGUE_PATH: &str = "fish/fish.binfab";
const WEIGHT_TABLE_PATH: &str = "meta/fishing/fishweightdata.binfab";
pub const RARITY_ORDER: [&str; 6] = ["common", "uncommon", "rare", "epic", "legendary", "relic"];

pub fn source_from(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let folder = if parts.len() > 3 { parts[2] } else { "" };
    match folder {
        "water" => "Water".into(),
        "lava" => "Lava".into(),
        "chocolate" => "Chocolate".into(),
        "plasma" => "Plasma".into(),
        "enchanted" => "Enchanted Water".into(),
        other => py::title(&other.replace('_', " ")),
    }
}

/// One fish in `fish/fish.binfab`: its size and trophy placeables.
pub struct CatalogueEntry {
    pub size: String,
    pub trophies: Map<String, Value>,
}

/// `fish/fish.binfab`, by lowercased fish prefab path.
pub fn parse_fish_catalogue(game: &GameFiles) -> Result<IndexMap<String, CatalogueEntry>> {
    let mut out = IndexMap::new();
    let Some(t) = prefab::read_table(game, CATALOGUE_PATH)? else { return Ok(out) };
    for f in prefab::list(&t["fish"]) {
        let mut trophies = Map::new();
        for (slot, field) in [("basic", "trophyPrefabBasic"), ("silver", "trophyPrefabSilver"), ("gold", "trophyPrefabGold")] {
            let path = prefab::text(&f[field]);
            if !path.is_empty() {
                trophies.insert(slot.into(), json!(path));
            }
        }
        out.insert(prefab::text(&f["prefab"]).to_lowercase(), CatalogueEntry { size: prefab::text(&f["size"]).to_string(), trophies });
    }
    Ok(out)
}

/// `meta/fishing/fishweightdata.binfab`: each fish size's weight range.
pub fn parse_fish_weights(game: &GameFiles) -> Result<Vec<(String, f64, f64)>> {
    let Some(t) = prefab::read_table(game, WEIGHT_TABLE_PATH)? else { return Ok(Vec::new()) };
    Ok(prefab::list(&t["fishWeightData"])
        .iter()
        .filter_map(|w| Some((prefab::text(&w["fishSizeType"]).to_string(), w["minWeight"].as_f64()?, w["maxWeight"].as_f64()?)))
        .collect())
}

pub fn build_fish_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_fish_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

/// The fish with their language strings still unresolved.
pub struct ParsedFish {
    game_path: String,
    weights: Vec<(String, f64, f64)>,
    rows: Vec<Row>,
    parse_failures: Vec<String>,
}

pub fn parse_fish_dataset(game_path: &Path) -> Result<ParsedFish> {
    let game = &GameFiles::open(game_path);
    let index = PrefabIndex::build(game)?;
    let catalogue = parse_fish_catalogue(game)?;
    let weights = parse_fish_weights(game)?;

    let mut lookups: Vec<&str> = index.keys().filter(|k| k.starts_with(FISH_PREFIX) && k.ends_with(".binfab")).collect();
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
        let (name, desc) = prefab::item_text(&identifier, &p);
        let item = prefab::component(&p, "item");
        let entry = catalogue.get(&identifier.to_lowercase());
        let size = entry.map_or("", |e| e.size.as_str());
        let weight = weights.iter().find(|w| w.0 == size && !size.is_empty());
        let row = json!({
            "name": "",
            "desc": "",
            "source": source_from(&identifier),
            "rarity": item.map_or("", |i| prefab::text(&i["rarity"])),
            "size": size,
            "blueprint": prefab::blueprint(&p),
            "tradable": item.and_then(|i| i["movable"].as_bool()),
            "filename": identifier,
            "weight_min": weight.map(|w| py::round_to(w.1, 3)),
            "weight_max": weight.map(|w| py::round_to(w.2, 3)),
            "trophies": entry.map(|e| e.trophies.clone()).unwrap_or_default(),
            "name_key": item.map_or("", |i| prefab::text(&i["name"])),
        });
        rows.push(Row::new(identifier, row, name, desc));
    }
    Ok(ParsedFish { game_path: py::path_str_simple(game_path), weights, rows, parse_failures })
}

impl Localize for ParsedFish {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let rows: Map<String, Value> = self.rows.par_iter().map(|r| (r.id.clone(), Value::Object(r.localize(language)))).collect::<Vec<_>>().into_iter().collect();

        let str_set = |field: &str| -> HashSet<String> { rows.values().filter_map(|r| r[field].as_str()).filter(|s| !s.is_empty()).map(str::to_string).collect() };
        let sources: Vec<String> = str_set("source").into_iter().collect::<BTreeSet<_>>().into_iter().collect();
        let count = |f: &dyn Fn(&Value) -> bool| rows.values().filter(|r| f(r)).count();
        let truthy = |v: &Value| crate::args::truthy(v);
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("fish_count".into(), json!(rows.len()));
        manifest.insert("sources".into(), json!(sources));
        manifest.insert("rarities".into(), json!(sort_by_order(str_set("rarity"), &RARITY_ORDER)));
        manifest.insert("decoded_names".into(), json!(count(&|r| truthy(&r["name"]))));
        manifest.insert("decoded_descriptions".into(), json!(count(&|r| truthy(&r["desc"]))));
        manifest.insert("with_blueprint".into(), json!(count(&|r| truthy(&r["blueprint"]))));
        manifest.insert("with_trophies".into(), json!(count(&|r| truthy(&r["trophies"]))));
        manifest.insert("with_weight".into(), json!(count(&|r| !r["weight_min"].is_null())));
        manifest.insert("weight_tiers".into(), Value::Array(self.weights.iter().map(|(size, a, b)| json!({"size": size, "min": a, "max": b})).collect()));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        Ok((rows, manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fish_fields() {
        assert_eq!(source_from("item/fish/lava/x"), "Lava");
        assert_eq!(source_from("item/fish/deep_sea/x"), "Deep Sea");
        assert_eq!(source_from("item/fish/x"), "");
    }
}
