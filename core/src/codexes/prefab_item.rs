//! models/trove/prefab_item.py: the Item Codex.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use rayon::prelude::*;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Text};
use super::prefab::{self, Meta};
use super::prefab_ally::{load_blueprint_path_map, GameFiles, LanguageMap, PrefabIndex};
use crate::py;
use crate::game::archive::IndexedFile;

pub const ITEM_PREFIX: &str = "item/";

pub fn category_from_item_path(identifier: &str) -> String {
    let normalized = py::strip(&identifier.replace('\\', "/")).to_lowercase();
    for (prefix, label) in [("item/pet/", "Ally"), ("item/mount/", "Mount"), ("item/unlocker/", "Unlocker"), ("item/companion/", "Companion")] {
        if normalized.starts_with(prefix) {
            return label.into();
        }
    }
    let parts: Vec<&str> = normalized.split('/').collect();
    if normalized.starts_with("item/consumable/") {
        if parts.len() >= 3 && !parts[2].is_empty() {
            return py::title(&parts[2].replace('_', " "));
        }
        return "Consumable".into();
    }
    if parts.len() >= 2 && !parts[1].is_empty() {
        return py::title(&parts[1].replace('_', " "));
    }
    "Item".into()
}

fn unlock_title(normalized: &str) -> String {
    py::title(&py::stem_any_sep(normalized).replace('_', " "))
}

/// `str(path).replace("\\", "/").strip().removesuffix(".binfab")`.
fn normalize_unlock(path: &str) -> String {
    let s = py::strip(&path.replace('\\', "/")).to_string();
    s.strip_suffix(".binfab").map(str::to_string).unwrap_or(s)
}

struct ItemScan {
    identifier: String,
    meta: Meta,
}

/// One item row and the strings it still needs: its name, description and the name of
/// each unlock (with the path the unlock's empty-name fallback comes from).
struct ItemRow {
    id: String,
    fields: Map<String, Value>,
    name: Text,
    desc: Text,
    unlocks: Vec<(Text, String)>,
}

/// The items with their language strings still unresolved.
pub struct ParsedItems {
    game_path: String,
    rows: Vec<ItemRow>,
    total_unlocks: usize,
    parse_failures: Vec<String>,
}

pub fn build_items_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_items_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

pub fn parse_items_dataset(game_path: &Path) -> Result<ParsedItems> {
    let game = &GameFiles::open(game_path);
    let index = PrefabIndex::build(game)?;
    let blueprints = load_blueprint_path_map(game)?;

    let mut lookups: Vec<&str> = index.keys().filter(|k| k.starts_with(ITEM_PREFIX) && k.ends_with(".binfab")).collect();
    lookups.sort_unstable();
    let files: Vec<&IndexedFile> = lookups.iter().map(|k| index.get(k).unwrap()).collect();
    let mut parse_failures = Vec::new();
    let mut scans = Vec::new();
    for (file, prefab) in files.iter().zip(prefab::read_many(&files)?) {
        let identifier = file.full_path.strip_suffix(".binfab").unwrap_or(&file.full_path).to_string();
        match prefab {
            Some(p) => scans.push(ItemScan { meta: prefab::meta(&identifier, &p, &blueprints), identifier }),
            None => parse_failures.push(identifier),
        }
    }

    // Each unlock's display name, worked out once per distinct spelling.
    let mut spellings: Vec<String> = scans.iter().flat_map(|s| s.meta.unlocks.iter().map(|u| normalize_unlock(u))).filter(|u| !u.is_empty()).collect();
    spellings.sort_unstable();
    spellings.dedup();
    let targets: Vec<Option<&IndexedFile>> = spellings.iter().map(|u| index.get(&format!("{}.binfab", u).to_lowercase())).collect();
    let mut decoded = prefab::read_many(&targets.iter().flatten().copied().collect::<Vec<_>>())?.into_iter();
    let decoded: Vec<Option<serde_json::Value>> = targets.iter().map(|t| t.and_then(|_| decoded.next().flatten())).collect();
    let names: HashMap<&str, Text> = spellings
        .par_iter()
        .zip(decoded)
        .map(|(u, p)| (u.as_str(), p.map_or_else(|| Text::new("", unlock_title(u)), |p| prefab::meta(u, &p, &blueprints).name)))
        .collect();

    let mut cache: HashMap<String, Text> = HashMap::new();
    let mut rows = Vec::new();
    let mut total_unlocks = 0;
    for scan in scans {
        let mut unlocks = Vec::new();
        let mut unlock_names = Vec::new();
        for raw in &scan.meta.unlocks {
            let normalized = normalize_unlock(raw);
            if normalized.is_empty() {
                continue;
            }
            let cached = cache.entry(normalized.to_lowercase()).or_insert_with(|| names[normalized.as_str()].clone());
            unlock_names.push((cached.clone(), normalized.clone()));
            unlocks.push(json!({"path": normalized, "name": ""}));
        }
        total_unlocks += unlocks.len();
        let m = scan.meta;
        let fields = json!({
            "name": "",
            "desc": "",
            "category": category_from_item_path(&scan.identifier),
            "tradability": match m.movable {
                Some(true) => "Tradable",
                Some(false) => "Untradable",
                None => "",
            },
            "designer": m.designer,
            "filename": scan.identifier,
            "blueprint": m.blueprint,
            "name_key": m.name.key,
            "desc_key": m.desc.key,
            "lootbox": m.lootbox,
            "decay": m.decay,
            "unlocks": unlocks,
        });
        let Value::Object(fields) = fields else { unreachable!() };
        rows.push(ItemRow { id: scan.identifier, fields, name: m.name, desc: m.desc, unlocks: unlock_names });
    }
    Ok(ParsedItems { game_path: py::path_str_simple(game_path), rows, total_unlocks, parse_failures })
}

impl Localize for ParsedItems {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let rows: Vec<(String, Value)> = self
            .rows
            .par_iter()
            .map(|r| {
                let mut fields = r.fields.clone();
                fields.insert("name".into(), json!(r.name.resolve_or(language, || py::title(&py::stem_any_sep(&r.id).replace('_', " ")))));
                fields.insert("desc".into(), json!(r.desc.resolve(language)));
                if let Some(Value::Array(list)) = fields.get_mut("unlocks") {
                    for (item, (name, path)) in list.iter_mut().zip(&r.unlocks) {
                        item["name"] = json!(name.resolve_or(language, || unlock_title(path)));
                    }
                }
                (r.id.clone(), Value::Object(fields))
            })
            .collect();
        let rows: Map<String, Value> = rows.into_iter().collect();

        let count = |f: &dyn Fn(&Value) -> bool| rows.values().filter(|r| f(r)).count();
        let truthy = |v: &Value| crate::args::truthy(v);
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("item_count".into(), json!(rows.len()));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        manifest.insert("decoded_names".into(), json!(count(&|r| truthy(&r["name"]))));
        manifest.insert("decoded_descriptions".into(), json!(count(&|r| truthy(&r["desc"]))));
        manifest.insert("decoded_blueprints".into(), json!(count(&|r| truthy(&r["blueprint"]))));
        manifest.insert("with_unlocks".into(), json!(count(&|r| truthy(&r["unlocks"]))));
        manifest.insert("lootboxes".into(), json!(count(&|r| truthy(&r["lootbox"]))));
        manifest.insert("decay_items".into(), json!(count(&|r| truthy(&r["decay"]))));
        manifest.insert("with_tradability".into(), json!(count(&|r| truthy(&r["tradability"]))));
        manifest.insert("total_unlocks".into(), json!(self.total_unlocks));
        Ok((rows, manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_paths() {
        assert_eq!(category_from_item_path("item/consumable/gem_box/x"), "Gem Box");
        assert_eq!(category_from_item_path("item/pet/x"), "Ally");
        assert_eq!(category_from_item_path("item/x"), "X");
    }
}
