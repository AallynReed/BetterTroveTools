//! The Mount Codex.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Row};
use super::prefab;
use super::prefab_ally::{find_prefabs, infer_mastery_base, load_blueprint_path_map, load_multipliers_map, prefabs_index, GameFiles, LanguageMap, MultiplierMap};
use super::stats::Mod;
use crate::py;

pub const MOUNT_PREFIX: &str = "collections/mount/";
pub const ITEM_MOUNT_PREFIX: &str = "item/mount/";

pub fn mount_key_from_prefab_path(prefab_path: &str) -> String {
    let normalized = prefab_path.replace('\\', "/");
    let rest = if normalized.to_lowercase().starts_with(MOUNT_PREFIX) { &normalized[MOUNT_PREFIX.len()..] } else { &normalized };
    py::stem_any_sep(rest).to_string()
}

/// Mount stem to its `collection_mount.binfab` category.
pub fn load_collection_mount_category_map(game: &GameFiles) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    for category in prefab::collection(game, "mount")? {
        for member in &category.members {
            out.insert(py::stem_any_sep(&member.replace('\\', "/")).to_string(), category.name.clone());
        }
    }
    Ok(out)
}

pub fn load_mount_multipliers_map(game: &GameFiles) -> Result<MultiplierMap> {
    let mut rows = load_multipliers_map(game)?;
    rows.retain(|k, _| k.starts_with(MOUNT_PREFIX));
    Ok(rows)
}

/// The heading a movement type's stats show under.
fn movement_heading(movement: &str) -> &str {
    match movement {
        "Boat" => "Boat/Ship",
        "Cart" => "Mag Rider",
        other => other,
    }
}

fn mount_stat(m: &Mod, component_type: &str) -> Value {
    let (display_value, is_percent) = m.display_value();
    let shown = super::stats::format_stat_display(display_value, is_percent);
    json!({
        "source": m.name,
        "stat": m.stat_name(),
        "label": super::stats::stat_label(&m.stat_name()),
        "value": m.change,
        "display_value": display_value,
        "is_percent": is_percent,
        "value_display": shown,
        "display": shown,
        "component_type": component_type,
    })
}

pub fn build_mounts_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_mounts_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

/// The mounts with their language strings still unresolved.
pub struct ParsedMounts {
    game_path: String,
    rows: Vec<Row>,
    collection_mount_prefabs: usize,
    item_mount_prefabs: usize,
    parse_failures: Vec<String>,
    unread_mods: Vec<String>,
}

pub fn parse_mounts_dataset(game_path: &Path) -> Result<ParsedMounts> {
    let game = &GameFiles::open(game_path);
    let index = prefabs_index(game)?;
    let mut mount_matches = find_prefabs(&index, MOUNT_PREFIX, None, mount_key_from_prefab_path);
    mount_matches.sort_by(|a, b| a.key.cmp(&b.key));
    let item_matches = find_prefabs(&index, ITEM_MOUNT_PREFIX, None, mount_key_from_prefab_path);
    let mounts = prefab::read_many(&mount_matches.iter().map(|m| m.file).collect::<Vec<_>>())?;
    let items = prefab::read_many(&item_matches.iter().map(|m| m.file).collect::<Vec<_>>())?;
    let blueprints = load_blueprint_path_map(game)?;
    let categories = load_collection_mount_category_map(game)?;
    let multipliers = load_mount_multipliers_map(game)?;
    let mut parse_failures = Vec::new();
    let mut unread_mods = Vec::new();

    // The items that unlock each mount.
    let mut variants: HashMap<String, Vec<Value>> = HashMap::new();
    for (m, p) in item_matches.iter().zip(&items) {
        let Some(p) = p else {
            parse_failures.push(m.prefab_path.to_string());
            continue;
        };
        for c in prefab::component(p, "collectionconsumable").map_or(&[][..], |c| prefab::list(&c["collectables"])) {
            if c["type"] == "Mount" {
                variants.entry(mount_key_from_prefab_path(prefab::text(&c["name"])).to_lowercase()).or_default().push(json!({"path": m.prefab_path}));
            }
        }
    }

    let mut rows = Vec::new();
    for (m, p) in mount_matches.iter().zip(&mounts) {
        let Some(p) = p else {
            parse_failures.push(m.prefab_path.to_string());
            continue;
        };
        let key = &m.key;
        let identifier = m.prefab_path.strip_suffix(".binfab").unwrap_or(m.prefab_path).to_string();
        let meta = prefab::meta(&identifier, p, &blueprints);
        let row = multipliers.get(&identifier);
        let (base_identifier, base) = infer_mastery_base(&identifier);
        let source = match row {
            Some(_) => "multiplier",
            None if base_identifier.starts_with(MOUNT_PREFIX) => "base",
            None => "unknown",
        };

        let mut stats = Vec::new();
        let (mut ground, mut wing, mut glide) = (Value::Null, Value::Null, Value::Null);
        let mut read = |v: &Value, heading: &str, stats: &mut Vec<Value>| -> Option<(String, String)> {
            let Some(stat) = Mod::read(v) else {
                unread_mods.push(identifier.clone());
                return None;
            };
            stats.push(mount_stat(&stat, heading));
            Some((stat.stat.to_string(), stat.kind.to_string()))
        };
        let interactable = prefab::component(p, "mountInteractable");
        for group in interactable.map_or(&[][..], |c| prefab::list(&c["movementMods"])) {
            let movement = prefab::text(&group["movementType"]);
            for v in prefab::list(&group["mods"]) {
                let Some((stat, _)) = read(v, movement_heading(movement), &mut stats) else { continue };
                match (movement, stat.as_str()) {
                    ("Mount", "MovementSpeed") => ground = json!(1.0),
                    ("Wings", "MovementSpeed") => wing = json!(1.0),
                    ("Wings", "Glide") => glide = json!(1.0),
                    _ => {}
                }
            }
        }
        for v in prefab::component(p, "collectablemods").map_or(&[][..], |c| prefab::list(&c["mods"])) {
            read(v, "Stat Stats", &mut stats);
        }

        let mut ability_paths: Vec<&str> = Vec::new();
        let effects = interactable.map_or(&[][..], |c| prefab::list(&c["mountedEffects"])).iter().map(prefab::text);
        let accessories = interactable.map_or(&[][..], |c| prefab::list(&c["accessories"])).iter().map(|a| prefab::text(&a["autoEquipPrefab"]));
        for a in effects.chain(accessories) {
            if !a.is_empty() && !ability_paths.contains(&a) {
                ability_paths.push(a);
            }
        }

        let record = json!({
            "name": "",
            "desc": "",
            "category": categories.get(key).map(String::as_str).unwrap_or("Unknown"),
            "designer": meta.designer,
            "filename": identifier,
            "blueprint": meta.blueprint,
            "mastery": row.map_or(base, |r| r.predicted).to_string(),
            "mastery_base": base.to_string(),
            "mastery_source": source,
            "stats": stats,
            "ability_paths": ability_paths,
            "movement_flags": {"ground": ground, "wing": wing, "glide": glide},
            "item_variants": variants.get(&key.to_lowercase()).cloned().unwrap_or_default(),
            "name_key": meta.name.key,
            "desc_key": meta.desc.key,
        });
        rows.push(Row::new(key.clone(), record, meta.name, meta.desc));
    }
    Ok(ParsedMounts {
        game_path: py::path_str_simple(game_path),
        rows,
        collection_mount_prefabs: mount_matches.len(),
        item_mount_prefabs: item_matches.len(),
        parse_failures,
        unread_mods,
    })
}

impl Localize for ParsedMounts {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let merged: Map<String, Value> = self.rows.iter().map(|r| (r.id.clone(), Value::Object(r.localize(language)))).collect();

        let count = |f: &dyn Fn(&Value) -> bool| merged.values().filter(|r| f(r)).count();
        let truthy = |v: &Value| crate::args::truthy(v);
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("mount_count".into(), json!(merged.len()));
        manifest.insert("collection_mount_prefabs".into(), json!(self.collection_mount_prefabs));
        manifest.insert("item_mount_prefabs".into(), json!(self.item_mount_prefabs));
        manifest.insert("decoded_names".into(), json!(count(&|r| truthy(&r["name"]))));
        manifest.insert("decoded_descriptions".into(), json!(count(&|r| truthy(&r["desc"]))));
        manifest.insert("decoded_mastery".into(), json!(count(&|r| r["mastery"] != "" && r["mastery"] != "0")));
        manifest.insert("base_mastery_fallbacks".into(), json!(count(&|r| r["mastery_source"] == "base")));
        manifest.insert("decoded_blueprints".into(), json!(count(&|r| truthy(&r["blueprint"]))));
        manifest.insert("decoded_categories".into(), json!(count(&|r| truthy(&r["category"]) && r["category"] != "Unknown")));
        manifest.insert("with_item_variants".into(), json!(count(&|r| truthy(&r["item_variants"]))));
        manifest.insert("with_stats".into(), json!(count(&|r| truthy(&r["stats"]))));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        manifest.insert("unread_mods".into(), json!(self.unread_mods));
        Ok((merged, manifest))
    }
}
