//! The Recipe Codex, read field by field: each recipe's materials, results and
//! requirements, the catalogue order and the stations and professions that list it.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use anyhow::Result;
use indexmap::IndexMap;
use rayon::prelude::*;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Text};
use super::prefab::{self, component, list, pretty_name_from_path, text, Meta};
use super::prefab_ally::{
    infer_mastery_base, load_blueprint_path_map, load_multipliers_map, read_files, resolve_blueprint_catalog_path, GameFiles, LanguageMap, MultiplierMap, PrefabIndex,
};
use crate::game::archive::IndexedFile;
use crate::py;

pub const RECIPE_PREFIX: &str = "recipes/";
/// The guide boards' component: a list of pages, each listing recipes.
const GUIDE_COMPONENT: i64 = 1054;

pub fn category_from_output(recipe_path: &str, output_path: &str) -> String {
    let lowered_output = output_path.to_lowercase();
    const MAPPING: [(&str, &str); 12] = [
        ("item/mount/", "Mount"),
        ("collections/mount/", "Mount"),
        ("item/pet/", "Ally"),
        ("collections/pet/", "Ally"),
        ("item/unlocker/", "Memento"),
        ("item/plantseed/", "Seed"),
        ("item/consumable/titles/", "Title"),
        ("placeable/", "Placeable"),
        ("block/", "Block"),
        ("item/lootbox/newrings/", "Ring"),
        ("item/consumable/gearcrafting/", "Gear"),
        ("item/costume/", "Costume"),
    ];
    if let Some((_, label)) = MAPPING.iter().find(|(p, _)| lowered_output.starts_with(p)) {
        return label.to_string();
    }
    let lowered_recipe = recipe_path.to_lowercase();
    let stem = py::stem_any_sep(&lowered_recipe);
    let stem = stem.strip_prefix("recipe_").unwrap_or(stem);
    if !stem.is_empty() {
        return py::title(stem.split('_').next().unwrap_or(""));
    }
    "Recipe".into()
}

/// One result of a recipe: an item, a collectable, a title or a server claim.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub path: String,
    pub amount: i64,
    pub kind: String,
    pub id: String,
    pub collectable: bool,
}

impl Output {
    fn read(r: &Value) -> Output {
        let collectable = text(&r["collectable"]["name"]);
        let (title, claim) = (text(&r["titleId"]), text(&r["claimId"]));
        let kind = if !collectable.is_empty() {
            match &r["collectable"]["type"] {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            }
        } else if !title.is_empty() {
            "Title".into()
        } else if !claim.is_empty() {
            "Claim".into()
        } else {
            "Item".into()
        };
        let prefab = text(&r["prefab"]);
        Output {
            path: if prefab.is_empty() { collectable } else { prefab }.to_string(),
            amount: r["quantity"].as_i64().unwrap_or(0),
            kind,
            id: if title.is_empty() { claim } else { title }.to_string(),
            collectable: !collectable.is_empty(),
        }
    }

    fn to_value(&self) -> Value {
        json!({"path": self.path, "amount": self.amount, "type": self.kind, "id": self.id})
    }
}

/// The requirement tree as the labels the codex lists; `setnone` branches are what
/// must not hold, so they add nothing.
pub fn requirement_labels(requirement: &Value, out: &mut Vec<String>) {
    let kind = text(&requirement["type"]).to_lowercase();
    let object = &requirement["object"];
    let mut push = |s: String| {
        if !out.contains(&s) {
            out.push(s);
        }
    };
    match kind.as_str() {
        "setnone" => return,
        "zonetag" => list(&object["tags"]).iter().map(text).filter(|t| !t.is_empty()).for_each(|t| push(format!("Zone: {}", t))),
        "activeclass" => push("Active Class".into()),
        "powerrank" => push("Power Rank".into()),
        "hascollection" => push("Requires Collection".into()),
        "hastitle" => push("Requires Title".into()),
        _ => {}
    }
    for child in list(&object["requirements"]) {
        requirement_labels(child, out);
    }
    if object["requirement"].is_object() {
        requirement_labels(&object["requirement"], out);
    }
}

/// `learnedByDrop` recipes give the recipe base mastery; a multipliers row overrides.
pub fn recipe_mastery(stem: &str, recipe: &Value, multipliers: &MultiplierMap) -> (Option<i64>, &'static str) {
    if let Some(row) = multipliers.get(stem) {
        return (Some(row.predicted), "multipliers");
    }
    let learned = &recipe["learnedByDrop"];
    match learned.as_i64().map(|v| v != 0).or_else(|| learned.as_bool()) {
        Some(true) => (Some(infer_mastery_base(stem).1), "prefab"),
        Some(false) => (Some(0), "prefab"),
        None => (None, "review"),
    }
}

/// A recipe's place in `collection_recipe.binfab`.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogueEntry {
    pub order: usize,
    pub duplicate: bool,
}

impl CatalogueEntry {
    pub fn to_value(&self) -> Value {
        let mut v = json!({"order": self.order, "in_catalogue": true});
        if self.duplicate {
            v["duplicate"] = json!(true);
        }
        v
    }
}

pub fn load_recipe_catalogue(game: &GameFiles, known_ids: &HashSet<String>) -> Result<IndexMap<String, CatalogueEntry>> {
    let mut out: IndexMap<String, CatalogueEntry> = IndexMap::new();
    for category in prefab::collection(game, "recipe")? {
        for id in category.members.iter().map(|m| m.to_lowercase()).filter(|m| known_ids.contains(m)) {
            let order = out.len();
            out.entry(id).and_modify(|e| e.duplicate = true).or_insert(CatalogueEntry { order, duplicate: false });
        }
    }
    Ok(out)
}

pub fn provider_lane_for(path: &str) -> &'static str {
    let l = path.to_lowercase();
    if l.contains("profession") {
        "profession"
    } else if l.contains("workbench") || l.contains("/crafting/") || l.contains("forge") {
        "bench"
    } else if l.contains("vendor") {
        "vendor"
    } else if l.contains("guideui") {
        "guide"
    } else if l.contains("interact") {
        "interactive"
    } else {
        "other"
    }
}

pub fn provider_id_from_path(path: &str) -> String {
    let text = path.replace('\\', "/");
    let text = text.strip_prefix("prefabs/").unwrap_or(&text);
    text.strip_suffix(".binfab").unwrap_or(text).to_string()
}

/// Every recipe id a station, profession or guide board lists, in its order.
pub fn listed_recipes(prefab: &Value) -> Vec<&str> {
    let mut out = Vec::new();
    if let Some(c) = component(prefab, "crafting") {
        for category in list(&c["recipeCategories"]) {
            out.extend(list(&category["recipes"]).iter().map(text));
        }
    }
    if prefab["class"] == "ProfessionData" {
        for category in list(&prefab["fields"]["categories"]) {
            out.extend(list(&category["recipes"]).iter().map(text));
        }
    }
    for c in list(&prefab["components"]).iter().filter(|c| c["id"] == GUIDE_COMPONENT) {
        for page in list(&c["fields"]["0.1"]) {
            out.extend(list(&page["0.5"]).iter().map(|e| text(&e["0.1"]["0.2"])));
        }
    }
    out.retain(|id| !id.is_empty());
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProviderRow {
    pub provider: String,
    pub provider_path: String,
    pub lane: &'static str,
}

impl ProviderRow {
    pub fn to_value(&self) -> Value {
        json!({"provider": self.provider, "provider_path": self.provider_path, "lane": self.lane})
    }
}

pub fn known_recipe_ids(index: &PrefabIndex) -> HashSet<String> {
    index
        .keys()
        .filter(|k| k.starts_with(RECIPE_PREFIX) && k.ends_with(".binfab"))
        .map(|k| {
            let last = k.rsplit('/').next().unwrap_or("");
            last.strip_suffix(".binfab").unwrap_or(last).to_lowercase()
        })
        .collect()
}

/// `recipe_id -> providers`. Every prefab outside `recipes/` that mentions a recipe and
/// is a profession table or an entity with a crafting or guide component is read; only
/// the fields that list recipes to craft count.
pub fn build_recipe_provider_map(index: &PrefabIndex, known_ids: &HashSet<String>) -> Result<(HashMap<String, Vec<ProviderRow>>, usize)> {
    let names = trove_binfab::schema::get();
    let crafting = names.component_id("crafting");
    let files: Vec<&IndexedFile> = index.iter().filter(|(k, _)| k.ends_with(".binfab") && !k.starts_with(RECIPE_PREFIX)).map(|(_, f)| f).collect();
    let listed: Vec<Option<Vec<String>>> = read_files(&files)?
        .par_iter()
        .zip(&files)
        .map(|(bytes, f)| {
            let path = format!("prefabs/{}", f.full_path);
            let table = names.table_for(&path).map(|(schema, _)| schema);
            if py::find(bytes, b"recipe_", 0).is_none() || table.is_some_and(|t| t != "ProfessionData") {
                return Some(Vec::new());
            }
            let b = trove_binfab::parse(bytes).ok()?;
            let lists = match &b {
                trove_binfab::Binfab::Entity { components, .. } => components.iter().any(|(id, _)| Some(*id) == crafting || *id == GUIDE_COMPONENT as i128),
                trove_binfab::Binfab::Object(_) => table.is_some(),
            };
            if !lists {
                return Some(Vec::new());
            }
            let prefab = trove_binfab::to_json(&b, &trove_binfab::Options::named(path));
            Some(listed_recipes(&prefab).into_iter().map(str::to_lowercase).filter(|id| known_ids.contains(id)).collect())
        })
        .collect();
    let mut failures = 0;
    let mut providers: HashMap<String, Vec<ProviderRow>> = HashMap::new();
    for (f, ids) in files.iter().zip(listed) {
        let Some(ids) = ids else {
            failures += 1;
            continue;
        };
        let provider = provider_id_from_path(&f.full_path);
        let lane = provider_lane_for(&f.full_path);
        for recipe_id in ids {
            let rows = providers.entry(recipe_id).or_default();
            if !rows.iter().any(|r| r.provider == provider) {
                rows.push(ProviderRow { provider: provider.clone(), provider_path: f.full_path.clone(), lane });
            }
        }
    }
    Ok((providers, failures))
}

/// The prefab each path names, read and summarized once (in parallel).
fn resolve_referenced(index: &PrefabIndex, paths: &[String], blueprints: &super::prefab_ally::BlueprintMap) -> Result<HashMap<String, Option<Meta>>> {
    let targets: Vec<Option<&IndexedFile>> = paths.iter().map(|p| index.lookup_prefab(p)).collect();
    let mut decoded = prefab::read_many(&targets.iter().flatten().copied().collect::<Vec<_>>())?.into_iter();
    let decoded: Vec<Option<Value>> = targets.iter().map(|t| t.and_then(|_| decoded.next().flatten())).collect();
    Ok(paths
        .par_iter()
        .zip(targets)
        .zip(decoded)
        .map(|((path, target), prefab)| {
            let meta = match (target, prefab) {
                (Some(f), Some(p)) => Some(prefab::meta(f.full_path.strip_suffix(".binfab").unwrap_or(&f.full_path), &p, blueprints)),
                _ => None,
            };
            (path.to_lowercase(), meta)
        })
        .collect())
}

/// One recipe row and the strings it still needs. Each name has a fallback for when it
/// comes out empty.
struct RecipeRow {
    id: String,
    fields: Map<String, Value>,
    name: (Text, String),
    desc: Text,
    ingredients: Vec<(Text, String)>,
}

/// The recipes with their language strings still unresolved.
pub struct ParsedRecipes {
    game_path: String,
    rows: Vec<RecipeRow>,
    parse_failures: Vec<String>,
    decoded_outputs: usize,
    decoded_blueprints: usize,
    total_ingredients: usize,
    catalogue_rows: usize,
    provider_recipes: usize,
    provider_parse_failures: usize,
}

pub fn build_recipes_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_recipes_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

pub fn parse_recipes_dataset(game_path: &Path) -> Result<ParsedRecipes> {
    let game = &GameFiles::open(game_path);
    let index = PrefabIndex::build(game)?;
    let blueprints = load_blueprint_path_map(game)?;
    let multipliers = load_multipliers_map(game)?;
    let known_ids = known_recipe_ids(&index);
    let catalogue = load_recipe_catalogue(game, &known_ids)?;
    let (providers, provider_parse_failures) = build_recipe_provider_map(&index, &known_ids)?;

    let mut lookups: Vec<&str> = index.keys().filter(|k| k.starts_with(RECIPE_PREFIX) && k.ends_with(".binfab")).collect();
    lookups.sort_unstable();
    let files: Vec<&IndexedFile> = lookups.iter().map(|k| index.get(k).unwrap()).collect();
    let recipes = prefab::read_many(&files)?;

    let mut referenced: Vec<String> = Vec::new();
    for r in recipes.iter().flatten() {
        let fields = &r["fields"];
        referenced.extend(list(&fields["results"]).iter().map(|x| Output::read(x).path));
        referenced.extend(list(&fields["materials"]).iter().map(|m| text(&m["prefab"]).to_string()));
    }
    referenced.retain(|r| !r.is_empty());
    referenced.sort_unstable();
    referenced.dedup();
    let resolved = resolve_referenced(&index, &referenced, &blueprints)?;

    let mut rows = Vec::new();
    let mut parse_failures = Vec::new();
    let (mut decoded_outputs, mut decoded_bp, mut total_ingredients) = (0, 0, 0);
    for (file, recipe) in files.iter().zip(&recipes) {
        let recipe_id = file.full_path.strip_suffix(".binfab").unwrap_or(&file.full_path).to_string();
        let Some(recipe) = recipe else {
            parse_failures.push(recipe_id);
            continue;
        };
        let fields = &recipe["fields"];
        let outputs: Vec<Output> = list(&fields["results"]).iter().map(Output::read).collect();
        let output = outputs.first().map_or("", |o| o.path.as_str());
        if !output.is_empty() {
            decoded_outputs += 1;
        }
        let fallback_path = if output.is_empty() { recipe_id.as_str() } else { output };
        // A result that is no prefab (a skin, a style, a claim) takes its picture and
        // designer from the first style blueprint among the results.
        let output_meta = resolved.get(&output.to_lowercase()).cloned().flatten().unwrap_or_else(|| {
            let style = outputs.iter().map(|o| o.path.as_str()).find(|p| p.to_lowercase().ends_with(".blueprint"));
            let raw = style.map_or_else(|| py::stem_any_sep(fallback_path).to_string(), str::to_string);
            let blueprint = if style.is_some() { resolve_blueprint_catalog_path(&raw, &blueprints) } else { raw.clone() };
            Meta {
                name: Text::new("", pretty_name_from_path(fallback_path)),
                designer: prefab::designer(&[&blueprint, &raw], &[], &blueprints),
                blueprint,
                ..Default::default()
            }
        });
        if output_meta.blueprint_found {
            decoded_bp += 1;
        }

        // What crafting it adds to a collection: a collectable result, or what an item
        // result unlocks when used.
        let mut unlocks: Vec<&str> = Vec::new();
        for o in &outputs {
            let found: Vec<&str> = if o.collectable {
                vec![o.path.as_str()]
            } else {
                resolved.get(&o.path.to_lowercase()).and_then(Option::as_ref).map_or_else(Vec::new, |m| m.unlocks.iter().map(String::as_str).collect())
            };
            for u in found {
                if !unlocks.iter().any(|x| x.eq_ignore_ascii_case(u)) {
                    unlocks.push(u);
                }
            }
        }

        let mut ingredients = Vec::new();
        let mut ingredient_names = Vec::new();
        for m in list(&fields["materials"]) {
            let path = text(&m["prefab"]);
            if path.is_empty() {
                continue;
            }
            let fallback = pretty_name_from_path(path);
            let name = resolved.get(&path.to_lowercase()).cloned().flatten().map_or_else(|| Text::new("", fallback.clone()), |meta| meta.name);
            ingredient_names.push((name, fallback));
            ingredients.push(json!({"path": path, "amount": m["quantity"].as_i64().unwrap_or(0), "name": ""}));
        }
        total_ingredients += ingredients.len();

        let mut requirements = Vec::new();
        requirement_labels(&fields["requirement"], &mut requirements);
        let stem = recipe_id.rsplit('/').next().unwrap_or("").to_lowercase();
        let (mastery, mastery_source) = recipe_mastery(&stem, fields, &multipliers);
        let catalogue_info = catalogue.get(&stem);
        let provider_rows: Vec<Value> = providers.get(&stem).map(|rows| rows.iter().map(ProviderRow::to_value).collect()).unwrap_or_default();
        let amount = outputs.first().map_or(0, |o| o.amount);
        let row = json!({
            "name": "",
            "desc": "",
            "category": category_from_output(&recipe_id, output),
            "designer": output_meta.designer,
            "filename": recipe_id,
            "mastery": mastery,
            "mastery_source": mastery_source,
            "blueprint": output_meta.blueprint,
            "lootbox": output_meta.lootbox,
            "decay": output_meta.decay,
            "unlock_count": unlocks.len(),
            "output_path": output,
            "output_amount": if amount > 0 { amount } else { 1 },
            "outputs": outputs.iter().map(Output::to_value).collect::<Vec<_>>(),
            "ingredients": ingredients,
            "requirements": requirements,
            "in_catalogue": catalogue_info.is_some(),
            "catalogue": catalogue_info.map(CatalogueEntry::to_value),
            "providers": provider_rows,
        });
        let Value::Object(row) = row else { unreachable!() };
        rows.push(RecipeRow { name: (output_meta.name, pretty_name_from_path(&recipe_id)), id: recipe_id, fields: row, desc: output_meta.desc, ingredients: ingredient_names });
    }

    Ok(ParsedRecipes {
        game_path: py::path_str_simple(game_path),
        rows,
        parse_failures,
        decoded_outputs,
        decoded_blueprints: decoded_bp,
        total_ingredients,
        catalogue_rows: catalogue.len(),
        provider_recipes: providers.len(),
        provider_parse_failures,
    })
}

impl Localize for ParsedRecipes {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let rows: Vec<(String, Value)> = self
            .rows
            .par_iter()
            .map(|r| {
                let mut fields = r.fields.clone();
                fields.insert("name".into(), json!(r.name.0.resolve_or(language, || r.name.1.clone())));
                fields.insert("desc".into(), json!(r.desc.resolve(language)));
                if let Some(Value::Array(list)) = fields.get_mut("ingredients") {
                    for (item, (name, fallback)) in list.iter_mut().zip(&r.ingredients) {
                        item["name"] = json!(name.resolve_or(language, || fallback.clone()));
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
        manifest.insert("recipe_count".into(), json!(rows.len()));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        manifest.insert("decoded_outputs".into(), json!(self.decoded_outputs));
        manifest.insert("with_extra_outputs".into(), json!(count(&|r| r["outputs"].as_array().is_some_and(|o| o.len() > 1))));
        manifest.insert("resolved_names".into(), json!(count(&|r| truthy(&r["name"]))));
        manifest.insert("resolved_descriptions".into(), json!(count(&|r| truthy(&r["desc"]))));
        manifest.insert("decoded_blueprints".into(), json!(self.decoded_blueprints));
        manifest.insert("with_requirements".into(), json!(count(&|r| truthy(&r["requirements"]))));
        manifest.insert("with_ingredients".into(), json!(count(&|r| truthy(&r["ingredients"]))));
        manifest.insert("total_ingredients".into(), json!(self.total_ingredients));
        manifest.insert("mastery_from_multipliers".into(), json!(count(&|r| r["mastery_source"] == "multipliers")));
        manifest.insert("mastery_from_prefab".into(), json!(count(&|r| r["mastery_source"] == "prefab")));
        manifest.insert("mastery_review_only".into(), json!(count(&|r| r["mastery_source"] == "review")));
        manifest.insert("catalogue_rows".into(), json!(self.catalogue_rows));
        manifest.insert("in_catalogue".into(), json!(count(&|r| truthy(&r["in_catalogue"]))));
        manifest.insert("with_providers".into(), json!(count(&|r| truthy(&r["providers"]))));
        manifest.insert("provider_recipes".into(), json!(self.provider_recipes));
        manifest.insert("provider_parse_failures".into(), json!(self.provider_parse_failures));
        Ok((rows, manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipe_fields() {
        assert_eq!(pretty_name_from_path("item/pet/cool_cat_notrade.binfab"), "Cool Cat");
        assert_eq!(category_from_output("recipes/recipe_block_glass", ""), "Block");
        assert_eq!(category_from_output("recipes/x", "collections/mount/dragon_green"), "Mount");
        assert_eq!(provider_id_from_path("prefabs/placeable/x_interactive.binfab"), "placeable/x_interactive");
        let req = json!({"type": "setall", "object": {"requirements": [
            {"type": "zonetag", "object": {"tags": ["Giantlands"]}},
            {"type": "setnone", "object": {"requirements": [{"type": "HasTitle", "object": {}}]}},
            {"type": "PowerRank", "object": {"min": 15000}},
        ]}});
        let mut labels = Vec::new();
        requirement_labels(&req, &mut labels);
        assert_eq!(labels, ["Zone: Giantlands", "Power Rank"]);
        let claim = json!({"prefab": "", "quantity": 0, "claimId": "", "titleId": "", "collectable": {"type": "Mount", "name": "collections/mount/x"}});
        assert_eq!(Output::read(&claim), Output { path: "collections/mount/x".into(), amount: 0, kind: "Mount".into(), id: "".into(), collectable: true });
    }
}
