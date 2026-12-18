//! Prefabs read by field name with trove-binfab.

use anyhow::{bail, Context, Result};
use rayon::prelude::*;
use serde_json::Value;

use super::prefab_ally::{infer_mastery_base, read_files, GameFiles, MultiplierMap, MultiplierRow};
use crate::game::archive::IndexedFile;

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
