//! Prefabs read by field name with trove-binfab.

use anyhow::{bail, Context, Result};
use rayon::prelude::*;
use serde_json::Value;

use super::localize::Text;
use super::prefab_ally::{
    extract_designer_from_blueprint, infer_mastery_base, read_files, resolve_blueprint_catalog_path, BlueprintMap, GameFiles, MultiplierMap, MultiplierRow,
};
use crate::game::archive::IndexedFile;
use crate::py;

/// The named JSON of one file, by its path under `prefabs/`.
pub fn decode(path: &str, bytes: &[u8]) -> Result<Value, trove_binfab::Error> {
    let b = trove_binfab::parse(bytes)?;
    Ok(trove_binfab::to_json(&b, &trove_binfab::Options::named(format!("prefabs/{}", path))))
}

/// Reads and decodes many prefabs in parallel: `None` for a file that does not parse.
pub fn read_many(files: &[&IndexedFile]) -> Result<Vec<Option<Value>>> {
    let blobs = read_files(files)?;
    Ok(files.par_iter().zip(blobs.par_iter()).map(|(f, b)| decode(&f.full_path, b).ok()).collect())
}

/// The fields of a data table under `prefabs/`, `None` when the file is missing.
pub fn read_table(game: &GameFiles, path: &str) -> Result<Option<Value>> {
    let Some(bytes) = game.read_prefab(path)? else { return Ok(None) };
    let mut v = decode(path, &bytes).with_context(|| format!("prefabs/{}", path))?;
    Ok(Some(v["fields"].take()))
}

/// The fields of an entity's component, by its name.
pub fn component<'a>(prefab: &'a Value, name: &str) -> Option<&'a Value> {
    prefab["components"].as_array()?.iter().find(|c| c["name"] == name).map(|c| &c["fields"])
}

pub fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

pub fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// `blueprintrender.blueprint`, the model an entity shows.
pub fn blueprint(prefab: &Value) -> &str {
    component(prefab, "blueprintrender").map_or("", |c| text(&c["blueprint"]))
}

pub fn any_text(v: &Value, f: &dyn Fn(&str) -> bool) -> bool {
    match v {
        Value::String(s) => f(s),
        Value::Array(a) => a.iter().any(|x| any_text(x, f)),
        Value::Object(o) => o.values().any(|x| any_text(x, f)),
        _ => false,
    }
}

/// The name and description keys of the first effect component that has one. Every
/// effect class shares a base section: description at `0.2`, name at `0.23`, which the
/// name table names in some classes only.
pub fn effect_text(prefab: &Value) -> Option<(String, String)> {
    let names = trove_binfab::schema::get();
    list(&prefab["components"]).iter().find_map(|c| {
        let class = names.component_class(c["id"].as_i64()? as i128)?;
        if names.field(Some(class), "", "0.19").enum_name != Some("KEffectIconType") {
            return None;
        }
        let at = |pos: &str| text(&c["fields"][names.field(Some(class), "", pos).name.unwrap_or(pos)]).to_string();
        let (name, desc) = (at("0.23"), at("0.2"));
        (!name.is_empty() || !desc.is_empty()).then_some((name, desc))
    })
}

/// `meta/powerrank.binfab`: each `KPowerRank` name to the power rank it adds.
pub fn power_ranks(game: &GameFiles) -> Result<std::collections::HashMap<String, i64>> {
    let Some(t) = read_table(game, "meta/powerrank.binfab")? else { bail!("prefabs/meta/powerrank.binfab is missing") };
    list(&t["powerRanks"])
        .iter()
        .map(|r| Ok((text(&r["powerRank"]).to_string(), r["value"].as_i64().context("prefabs/meta/powerrank.binfab: a value is not a number")?)))
        .collect()
}

/// Text a prefab shows: a `$` language key, or literal text (`@` marks it as such).
pub fn shown(s: &str) -> Text {
    if s.starts_with('$') {
        Text::new(s, "")
    } else {
        Text::new("", s.trim_start_matches('@').trim())
    }
}

/// What the codexes show for a prefab: from its `item` and `blueprintrender` components.
#[derive(Debug, Clone, Default)]
pub struct Meta {
    pub name: Text,
    pub desc: Text,
    pub blueprint: String,
    /// The blueprint came from `blueprintrender`, not the prefab's own name.
    pub blueprint_found: bool,
    pub designer: String,
    pub lootbox: bool,
    pub decay: bool,
    /// What using it unlocks (`collectionconsumable`), itself left out.
    pub unlocks: Vec<String>,
    pub movable: Option<bool>,
}

/// The `item` component's name and description, the name falling back to the path's.
pub fn item_text(path: &str, prefab: &Value) -> (Text, Text) {
    let item = component(prefab, "item");
    let field = |k: &str| item.map_or("", |i| text(&i[k]));
    let mut name = shown(field("name"));
    if name.fallback.is_empty() {
        name.fallback = pretty_name_from_path(path);
    }
    (name, shown(field("description")))
}

pub fn meta(path: &str, prefab: &Value, blueprints: &BlueprintMap) -> Meta {
    let item = component(prefab, "item");
    let (name, desc) = item_text(path, prefab);
    let found = blueprint(prefab);
    let raw = if found.is_empty() { py::stem_any_sep(&path.replace('\\', "/")).to_string() } else { found.to_string() };
    let resolved = resolve_blueprint_catalog_path(&raw, blueprints);
    let own = path.to_lowercase();
    let mut unlocks: Vec<String> = Vec::new();
    for c in component(prefab, "collectionconsumable").map_or(&[][..], |c| list(&c["collectables"])) {
        let name = text(&c["name"]);
        if !name.is_empty() && name.to_lowercase() != own && !unlocks.iter().any(|u| u == name) {
            unlocks.push(name.to_string());
        }
    }
    let designer = designer(&[&raw, &resolved], &unlocks, blueprints);
    Meta {
        name,
        desc,
        blueprint: resolved,
        blueprint_found: !found.is_empty(),
        designer,
        lootbox: any_text(prefab, &|s| s.contains("LootTable")),
        decay: any_text(prefab, &|s| s.contains("quantitydecay")),
        unlocks,
        movable: item.and_then(|i| i["movable"].as_bool()),
    }
}

/// The `[designer]` on a blueprint or its catalog file, else on a blueprint it unlocks.
pub fn designer(own: &[&str], unlocks: &[String], blueprints: &BlueprintMap) -> String {
    own.iter()
        .map(|b| extract_designer_from_blueprint(b))
        .chain(own.iter().filter_map(|b| blueprints.designer_of(b).map(str::to_string)))
        .chain(unlocks.iter().filter(|u| u.to_lowercase().ends_with(".blueprint")).map(|u| extract_designer_from_blueprint(u)))
        .find(|d| !d.is_empty())
        .unwrap_or_else(|| "Trove Team".to_string())
}

/// `item/pet/cool_cat_notrade` as `Cool Cat`.
pub fn pretty_name_from_path(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    let mut stem = py::stem_any_sep(&normalized);
    for suffix in ["_notrade", "_trade"] {
        if let Some(s) = stem.strip_suffix(suffix) {
            stem = s;
            break;
        }
    }
    py::title(py::strip(&stem.replace('_', " ")))
}

/// One category of a `collections/collection_*` table.
pub struct Category {
    pub name: String,
    pub members: Vec<String>,
}

pub fn collection(game: &GameFiles, kind: &str) -> Result<Vec<Category>> {
    let Some(t) = read_table(game, &format!("collections/collection_{}.binfab", kind))? else { return Ok(Vec::new()) };
    Ok(list(&t["categories"])
        .iter()
        .map(|c| Category { name: text(&c["name"]).to_string(), members: list(&c["collectables"]).iter().map(|m| text(&m["name"]).to_string()).collect() })
        .collect())
}

/// The equipment appearances in a `meta/*multipliers.binfab` table, which name them by
/// blueprint file: each as [`appearance_key`] to its multiplier.
pub fn appearance_multipliers(game: &GameFiles, path: &str) -> Result<std::collections::HashMap<String, i64>> {
    let mut out = std::collections::HashMap::new();
    let Some(t) = read_table(game, path)? else { return Ok(out) };
    for group in list(&t["multipliers"]) {
        let value = group["multiplier"].as_f64().with_context(|| format!("{}: a multiplier is not a number", path))?;
        for c in list(&group["collectables"]) {
            let name = text(&c["name"]);
            if name.to_lowercase().ends_with(".blueprint") {
                out.insert(appearance_key(name), value as i64);
            }
        }
    }
    Ok(out)
}

/// A blueprint's file name, lowercased, without its folder or `[designer]`.
pub fn appearance_key(blueprint: &str) -> String {
    let file = blueprint.replace('\\', "/");
    let file = file.rsplit('/').next().unwrap_or("").to_lowercase();
    let mut out = String::with_capacity(file.len());
    let mut depth = 0;
    for c in file.chars() {
        match c {
            '[' => depth += 1,
            ']' if depth > 0 => depth -= 1,
            c if depth == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The models an entity renders, in component order: `blueprintrender` and each part.
pub fn models(prefab: &Value) -> Vec<&str> {
    let mut out = Vec::new();
    for c in list(&prefab["components"]) {
        match c["name"].as_str() {
            Some("blueprintrender") => out.push(text(&c["fields"]["blueprint"])),
            Some("parts") => {
                if let Some(parts) = c["fields"]["parts"].as_object() {
                    for part in parts.values() {
                        if let Some(b) = part.as_object().and_then(|p| p.values().filter_map(Value::as_str).find(|v| v.to_lowercase().ends_with(".blueprint"))) {
                            out.push(b);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out.retain(|b| !b.is_empty());
    out
}

/// Every collectable in a `meta/*multipliers.binfab` table, with its mastery predicted
/// as the collection's base times the multiplier.
pub fn multipliers(game: &GameFiles, path: &str) -> Result<MultiplierMap> {
    let mut rows = MultiplierMap::new();
    let Some(t) = read_table(game, path)? else { return Ok(rows) };
    for group in list(&t["multipliers"]) {
        let value = group["multiplier"].as_f64().with_context(|| format!("{}: a multiplier is not a number", path))?;
        if value.fract() != 0.0 {
            bail!("{}: multiplier {} is not a whole number", path, value);
        }
        let multiplier = value as i64;
        for c in list(&group["collectables"]) {
            let (identifier, base) = infer_mastery_base(text(&c["name"]));
            rows.insert(identifier.clone(), MultiplierRow { identifier, multiplier, base, predicted: base * multiplier });
        }
    }
    Ok(rows)
}
