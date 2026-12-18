//! The Memento Codex, including the Delve biome
//! matching that ties a biome memento to its `$DelveTier_*` name.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

use anyhow::Result;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::cache::Dataset;
use super::localize::{load_language, Localize, Text};
use super::prefab;
use super::prefab_ally::{
    clean_localized_text, find_prefabs, infer_mastery_base, load_blueprint_path_map, load_multipliers_map, prefabs_index, GameFiles, LanguageMap, MultiplierMap,
};
use crate::py;

pub const ITEM_UNLOCKER_PREFIX: &str = "item/unlocker/";
const DELVE_TIER_PREFIX: &str = "$DelveTier_";
const BLUEPRINT_PREFIXES: [&str; 3] = ["memento_biome_", "memento_mob_", "memento_boss_"];
const KEY_PREFIXES: [&str; 5] = [
    "$prefabs_item_unlocker_delve_path_",
    "$prefabs_item_unlocker_delve_boss_",
    "$prefabs_item_unlocker_delve_decor_",
    "$prefabs_npc_delve_path_",
    "$prefabs_npc_delve_boss_",
];

static MEMENTO_PREFIX_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*Memento:\s*").unwrap());
static CAMEL_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([a-z0-9])([A-Z])").unwrap());
static NON_ALNUM_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^A-Za-z0-9]+").unwrap());

fn normalize_token(value: &str) -> String {
    value.to_lowercase().chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

fn extract_key_suffix(value: &str) -> String {
    let text = clean_localized_text(value);
    let text = py::strip(&text);
    let text = text.strip_suffix("_name").unwrap_or(text);
    let text = text.strip_suffix("_description").unwrap_or(text);
    let text = text.strip_suffix("_desc").unwrap_or(text);
    for prefix in KEY_PREFIXES {
        if let Some(rest) = text.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    text.trim_start_matches('$').to_string()
}

fn extract_identifier_suffix(identifier: &str) -> String {
    let normalized = py::strip(&identifier.replace('\\', "/")).to_string();
    for sub in ["delve/path/", "delve/boss/", "delve/decor/"] {
        if let Some(rest) = normalized.strip_prefix(&format!("{}{}", ITEM_UNLOCKER_PREFIX, sub)) {
            return rest.to_string();
        }
    }
    py::name_any_sep(&normalized).to_string()
}

fn extract_blueprint_suffix(raw_blueprint: &str) -> String {
    let s = raw_blueprint.replace('\\', "/");
    let stem = py::name_any_sep(s.strip_suffix(".blueprint").unwrap_or(&s));
    for prefix in BLUEPRINT_PREFIXES {
        if let Some(rest) = stem.strip_prefix(prefix) {
            return rest.to_string();
        }
    }
    stem.to_string()
}

fn split_words(value: &str) -> Vec<String> {
    let text = value.replace('\\', "/");
    let text = CAMEL_RE.replace_all(&text, "$1 $2");
    let text = NON_ALNUM_RE.replace_all(&text, " ");
    py::split_ws(&text)
        .map(normalize_token)
        .filter(|n| !n.is_empty() && !n.bytes().all(|b| b.is_ascii_digit()) && n.chars().count() >= 3)
        .collect()
}

#[derive(Default, Clone)]
struct Features {
    words: HashSet<String>,
    joined: HashSet<String>,
}

fn build_match_features(values: &[String]) -> Features {
    let mut f = Features::default();
    for v in values {
        let n = normalize_token(v);
        if !n.is_empty() {
            f.joined.insert(n);
        }
        f.words.extend(split_words(v));
    }
    f
}

fn strip_memento_prefix(name: &str) -> String {
    py::strip(&MEMENTO_PREFIX_RE.replace(name, "")).to_string()
}

fn build_source_values(identifier: &str, raw_blueprint: &str, name_key: &str, name: &str) -> Vec<String> {
    [extract_identifier_suffix(identifier), extract_blueprint_suffix(raw_blueprint), extract_key_suffix(name_key), strip_memento_prefix(name)]
        .into_iter()
        .filter(|v| !v.is_empty())
        .collect()
}

/// One `$DelveTier_*` biome, with tokens learnt from the mementos matched to it.
struct TierProfile {
    biome_name: String,
    key: Features,
    name: Features,
    extra: Features,
}

impl TierProfile {
    fn other_words(&self) -> HashSet<&String> {
        self.name.words.union(&self.extra.words).collect()
    }
    fn other_joined(&self) -> HashSet<&String> {
        self.name.joined.union(&self.extra.joined).collect()
    }
}

fn build_tier_profiles(language: &LanguageMap) -> Vec<TierProfile> {
    language
        .iter()
        .filter(|(k, v)| !v.is_empty() && k.starts_with(DELVE_TIER_PREFIX))
        .map(|(k, v)| TierProfile {
            biome_name: v.clone(),
            key: build_match_features(&[k[DELVE_TIER_PREFIX.len()..].to_string()]),
            name: build_match_features(std::slice::from_ref(v)),
            extra: Features::default(),
        })
        .collect()
}

fn token_weights<'a>(sets: impl Iterator<Item = HashSet<&'a String>>) -> HashMap<&'a String, usize> {
    let mut counts: HashMap<&String, usize> = HashMap::new();
    for set in sets {
        for t in set {
            *counts.entry(t).or_default() += 1;
        }
    }
    counts.into_iter().map(|(t, c)| (t, (t.chars().count() * t.chars().count() / c).max(1))).collect()
}

fn match_tier_profile(profiles: &[TierProfile], values: &[String]) -> Option<usize> {
    let f = build_match_features(values);
    let kw = token_weights(profiles.iter().map(|p| p.key.words.iter().collect()));
    let kj = token_weights(profiles.iter().map(|p| p.key.joined.iter().collect()));
    let ow = token_weights(profiles.iter().map(|p| p.other_words()));
    let oj = token_weights(profiles.iter().map(|p| p.other_joined()));
    let weigh = |w: &HashMap<&String, usize>, shared: Vec<&String>| shared.iter().map(|t| w.get(t).copied().unwrap_or(1)).sum::<usize>();
    let mut best: Option<usize> = None;
    let mut best_score = (0usize, 0usize, 0usize, 0usize);
    for (i, p) in profiles.iter().enumerate() {
        let shared_kw: Vec<&String> = p.key.words.iter().filter(|t| f.words.contains(*t)).collect();
        let shared_kj: Vec<&String> = p.key.joined.iter().filter(|t| f.joined.contains(*t)).collect();
        let shared_ow: Vec<&String> = p.other_words().into_iter().filter(|t| f.words.contains(*t)).collect();
        let shared_oj: Vec<&String> = p.other_joined().into_iter().filter(|t| f.joined.contains(*t)).collect();
        let (n_kw, n_kj, n_ow) = (shared_kw.len(), shared_kj.len(), shared_ow.len());
        let mut prefix_bonus = 0;
        for sw in f.words.iter().filter(|w| w.chars().count() >= 4) {
            for pw in p.key.words.iter().filter(|w| w.chars().count() >= 4) {
                if sw.starts_with(pw.as_str()) || pw.starts_with(sw.as_str()) {
                    prefix_bonus += sw.chars().count().min(pw.chars().count());
                }
            }
        }
        let score = weigh(&kj, shared_kj) * 20 + weigh(&kw, shared_kw) * 10 + weigh(&oj, shared_oj) * 2 + weigh(&ow, shared_ow) + prefix_bonus;
        let tuple = (score, n_kw, n_kj, n_ow);
        if tuple > best_score {
            best_score = tuple;
            best = Some(i);
        }
    }
    best.filter(|_| best_score.0 > 0)
}

fn match_tier_by_biome_name(profiles: &[TierProfile], name: &str) -> Option<usize> {
    let wanted = normalize_token(&strip_memento_prefix(name));
    if wanted.is_empty() {
        return None;
    }
    profiles.iter().position(|p| normalize_token(&p.biome_name) == wanted)
}

fn enrich_tier_profile(profile: &mut TierProfile, values: &[String]) {
    let f = build_match_features(values);
    profile.extra.words.extend(f.words);
    profile.extra.joined.extend(f.joined);
}

fn build_memento_source(category: &str, name: &str, biome_name: &str) -> (&'static str, String) {
    match category {
        "DelveBiome" => ("Biome", if biome_name.is_empty() { strip_memento_prefix(name) } else { biome_name.to_string() }),
        "DelveBoss" => ("Boss", strip_memento_prefix(name)),
        "DelveCreature" => ("Creature", strip_memento_prefix(name)),
        _ => ("", String::new()),
    }
}

fn infer_memento_biome_name(identifier: &str, raw_blueprint: &str, name_key: &str, name: &str, category: &str, profiles: &[TierProfile]) -> String {
    if category == "DelveBiome" {
        if let Some(i) = match_tier_by_biome_name(profiles, name) {
            return profiles[i].biome_name.clone();
        }
    }
    let values = build_source_values(identifier, raw_blueprint, name_key, name);
    match_tier_profile(profiles, &values).map(|i| profiles[i].biome_name.clone()).unwrap_or_default()
}

/// `collection_memento.binfab`: unlocker identifier to its category.
pub fn load_collection_memento_category_map(game: &GameFiles) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    for category in prefab::collection(game, "memento")? {
        for member in &category.members {
            out.insert(member.clone(), category.name.clone());
        }
    }
    Ok(out)
}

pub fn load_memento_multipliers_map(game: &GameFiles) -> Result<MultiplierMap> {
    let mut rows = load_multipliers_map(game)?;
    rows.retain(|k, _| k.starts_with(ITEM_UNLOCKER_PREFIX));
    Ok(rows)
}

/// Everything about one memento that does not depend on the language.
struct MementoRaw {
    identifier: String,
    category: String,
    name: Text,
    desc: Text,
    raw_blueprint: String,
    blueprint: String,
    designer: String,
    mastery: i64,
    base: i64,
    from_multiplier: bool,
}

/// `p` is `None` when the collection lists a memento the client has no prefab for.
fn parse_memento(identifier: &str, category: &str, p: Option<&Value>, blueprints: &super::prefab_ally::BlueprintMap, multipliers: &MultiplierMap) -> MementoRaw {
    let meta = p.map(|p| prefab::meta(identifier, p, blueprints)).unwrap_or_else(|| prefab::Meta { designer: "Trove Team".into(), ..Default::default() });
    let (_, base) = infer_mastery_base(identifier);
    let row = multipliers.get(identifier);
    MementoRaw {
        identifier: identifier.to_string(),
        category: category.to_string(),
        name: meta.name,
        desc: meta.desc,
        raw_blueprint: p.map_or("", prefab::blueprint).to_string(),
        blueprint: meta.blueprint,
        designer: meta.designer,
        mastery: row.map_or(base, |r| r.predicted),
        base,
        from_multiplier: row.is_some(),
    }
}

impl MementoRaw {
    fn record(&self, language: &LanguageMap, profiles: &[TierProfile]) -> Map<String, Value> {
        let (identifier, category) = (self.identifier.as_str(), self.category.as_str());
        let name = self.name.resolve(language);
        let desc = self.desc.resolve(language);
        let biome_name = if category == "DelveBiome" { infer_memento_biome_name(identifier, &self.raw_blueprint, &self.name.key, &name, category, profiles) } else { String::new() };
        let (source_label, source_name) = build_memento_source(category, &name, &biome_name);
        let v = json!({
            "name": name,
            "desc": desc,
            "category": category,
            "designer": self.designer,
            "filename": identifier,
            "blueprint": self.blueprint,
            "biome_name": biome_name,
            "context_name": source_name,
            "source_label": source_label,
            "source_name": source_name,
            "mastery": self.mastery.to_string(),
            "mastery_base": self.base.to_string(),
            "mastery_source": if self.from_multiplier { "multiplier" } else { "base" },
            "name_key": self.name.key,
            "desc_key": self.desc.key,
            "stats": [],
            "ability_paths": [],
        });
        match v {
            Value::Object(m) => m,
            _ => unreachable!(),
        }
    }
}

/// The mementos with their language strings still unresolved. Biomes are matched by
/// their localized names, so that matching runs per language.
pub struct ParsedMementos {
    game_path: String,
    mementos: Vec<MementoRaw>,
    collection_categories: usize,
    item_unlocker_prefabs: usize,
    parse_failures: Vec<String>,
    missing_prefabs: Vec<String>,
}

pub fn build_mementos_dataset(game_path: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_mementos_dataset(game_path)?.localize(&*load_language(game_path, locale)?)
}

pub fn parse_mementos_dataset(game_path: &Path) -> Result<ParsedMementos> {
    let game = &GameFiles::open(game_path);
    let blueprints = load_blueprint_path_map(game)?;
    let categories = load_collection_memento_category_map(game)?;
    let multipliers = load_memento_multipliers_map(game)?;
    let index = prefabs_index(game)?;
    let identifier_of = |p: &str| p.strip_suffix(".binfab").unwrap_or(p).replace('\\', "/");
    let matches = find_prefabs(&index, ITEM_UNLOCKER_PREFIX, None, identifier_of);

    let mut identifiers: Vec<(&String, &String)> = categories.iter().filter(|(_, c)| !matches!(c.as_str(), "InProgress" | "ReadyForGame" | "Hidden")).collect();
    identifiers.sort_unstable();
    let by_key: HashMap<String, &super::prefab_ally::PrefabMatch> = matches.iter().map(|m| (m.key.to_lowercase(), m)).collect();
    let wanted: Vec<Option<&super::prefab_ally::PrefabMatch>> = identifiers.iter().map(|(id, _)| by_key.get(&id.to_lowercase()).copied()).collect();
    let decoded = prefab::read_many(&wanted.iter().flatten().map(|m| m.file).collect::<Vec<_>>())?;
    let mut decoded = decoded.into_iter();
    let mut mementos = Vec::new();
    let mut parse_failures = Vec::new();
    let mut missing_prefabs = Vec::new();
    for ((id, category), m) in identifiers.into_iter().zip(wanted) {
        let Some(m) = m else {
            missing_prefabs.push(id.clone());
            mementos.push(parse_memento(id, category, None, &blueprints, &multipliers));
            continue;
        };
        match decoded.next().flatten() {
            Some(p) => mementos.push(parse_memento(id, category, Some(&p), &blueprints, &multipliers)),
            None => parse_failures.push(m.prefab_path.to_string()),
        }
    }
    Ok(ParsedMementos {
        game_path: py::path_str_simple(game_path),
        mementos,
        collection_categories: categories.len(),
        item_unlocker_prefabs: matches.len(),
        parse_failures,
        missing_prefabs,
    })
}

impl Localize for ParsedMementos {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let mut profiles = build_tier_profiles(language);
        let mut merged = Map::new();
        for m in self.mementos.iter().filter(|m| m.category == "DelveBiome") {
            let record = m.record(language, &profiles);
            let biome = record["biome_name"].as_str().unwrap_or("").to_string();
            if !biome.is_empty() {
                if let Some(i) = match_tier_by_biome_name(&profiles, &biome) {
                    let values = build_source_values(&m.identifier, &m.raw_blueprint, &m.name.key, record["name"].as_str().unwrap_or(""));
                    enrich_tier_profile(&mut profiles[i], &values);
                }
            }
            merged.insert(m.identifier.clone(), Value::Object(record));
        }
        for m in self.mementos.iter().filter(|m| m.category != "DelveBiome") {
            merged.insert(m.identifier.clone(), Value::Object(m.record(language, &profiles)));
        }

        let count = |f: &dyn Fn(&Value) -> bool| merged.values().filter(|r| f(r)).count();
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("memento_count".into(), json!(merged.len()));
        manifest.insert("collection_categories".into(), json!(self.collection_categories));
        manifest.insert("item_unlocker_prefabs".into(), json!(self.item_unlocker_prefabs));
        manifest.insert("decoded_names".into(), json!(count(&|r| r["name"] != "")));
        manifest.insert("decoded_descriptions".into(), json!(count(&|r| r["desc"] != "")));
        manifest.insert("decoded_blueprints".into(), json!(count(&|r| r["blueprint"] != "")));
        manifest.insert("decoded_mastery".into(), json!(count(&|r| r["mastery"] != "" && r["mastery"] != "0")));
        manifest.insert("decoded_categories".into(), json!(count(&|r| r["category"] != "" && r["category"] != "Unknown")));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        manifest.insert("missing_prefabs".into(), json!(self.missing_prefabs));
        Ok((merged, manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_splitting() {
        assert_eq!(split_words("FrozenBay_deep2x 12 ab"), vec!["frozen", "bay", "deep2x"]);
        assert_eq!(extract_key_suffix("$prefabs_npc_delve_boss_kraken_name"), "kraken");
        assert_eq!(extract_identifier_suffix("item/unlocker/delve/path/memento_x"), "memento_x");
        assert_eq!(extract_blueprint_suffix("mementos/memento_biome_frost.blueprint"), "frost");
    }
}
