//! models/trove/prefab_ally.py: the shared game-data readers (language strings,
//! blueprint paths, mastery multipliers, collection tables) and the Ally Codex.
//!
//! The index/archive half of the Python module lives in [`crate::game::archive`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock};

use anyhow::{bail, Result};
use indexmap::IndexMap;
use rayon::prelude::*;
use regex::Regex;
use serde_json::{json, Map, Value};

use super::binfab::{parse_binfab_content, ParsedPrefab};
use super::binfab_reader;
use super::prefab;
use super::cache::Dataset;
use super::localize::{Localize, Text};
use super::stats::Mod;
use crate::py;
use crate::game::archive::{self, GameIndex, IndexedFile};

pub const PREFAB_PREFIX: &str = "collections/pet/";
pub const ITEM_PET_PREFIX: &str = "item/pet/";
pub const MULTIPLIER_FILE: &str = "meta/multipliers.binfab";
pub const GEODE_MULTIPLIER_FILE: &str = "meta/geode_multipliers.binfab";

static DESIGNER_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]").unwrap());

// --- Reading files out of the archives -------------------------------------------------

/// One indexed file's bytes, sharing its inflated archive.
#[derive(Clone)]
pub struct Blob {
    buf: Arc<Vec<u8>>,
    start: usize,
    end: usize,
}

impl std::ops::Deref for Blob {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.buf[self.start..self.end]
    }
}

pub use crate::game::archive::{decompress as inflate, read_archive_content};

fn blob(buf: Arc<Vec<u8>>, file: &IndexedFile) -> Blob {
    let start = (file.entry.offset as usize).min(buf.len());
    let end = (file.entry.offset as usize + file.entry.size as usize).min(buf.len());
    Blob { buf, start, end }
}

/// `archive_content[offset:offset + size]` of one indexed file.
pub fn read_file(file: &IndexedFile) -> Result<Blob> {
    Ok(blob(read_archive_content(&archive::archive_path(&file.tfi_path, &file.entry))?, file))
}

/// Reads many files, checking and inflating each archive they touch once (in parallel).
pub fn read_files(files: &[&IndexedFile]) -> Result<Vec<Blob>> {
    let mut keys: Vec<(&Path, u32)> = files.iter().map(|f| (f.tfi_path.as_path(), f.entry.archive_index)).collect();
    keys.sort_unstable();
    keys.dedup();
    let archives: HashMap<(&Path, u32), Arc<Vec<u8>>> = keys
        .into_par_iter()
        .map(|(tfi, n)| Ok(((tfi, n), read_archive_content(&tfi.with_file_name(format!("archive{}.tfa", n)))?)))
        .collect::<Result<_>>()?;
    Ok(files.iter().map(|f| blob(archives[&(f.tfi_path.as_path(), f.entry.archive_index)].clone(), f)).collect())
}

/// Something derived from one parsed index, rebuilt only when the index is reloaded.
struct Derived<T>(parking_lot::Mutex<Option<(Arc<GameIndex>, Arc<T>)>>);

impl<T> Derived<T> {
    const fn new() -> Self {
        Derived(parking_lot::Mutex::new(None))
    }

    fn get(&self, index: &Arc<GameIndex>, build: impl FnOnce() -> Result<T>) -> Result<Arc<T>> {
        if let Some((i, v)) = &*self.0.lock() {
            if Arc::ptr_eq(i, index) {
                return Ok(v.clone());
            }
        }
        let value = Arc::new(build()?);
        *self.0.lock() = Some((index.clone(), value.clone()));
        Ok(value)
    }
}

/// `game_path / "prefabs"`, which must exist.
pub fn require_prefabs_root(game_path: &Path) -> Result<PathBuf> {
    let root = game_path.join("prefabs");
    if !root.exists() {
        bail!("Prefabs directory was not found: {}", py::path_str_simple(&root));
    }
    Ok(root)
}

/// One install as a build sees it: each archive index is loaded (and checked against the
/// files on disk) once per `GameFiles`, not on every lookup as Python did.
pub struct GameFiles {
    path: PathBuf,
    indexes: parking_lot::Mutex<HashMap<PathBuf, Arc<GameIndex>>>,
}

impl GameFiles {
    pub fn open(path: &Path) -> Self {
        GameFiles { path: path.to_path_buf(), indexes: parking_lot::Mutex::new(HashMap::new()) }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The parsed index of `<game>/<parts...>` (empty when the folder is missing).
    pub fn index(&self, parts: &[&str]) -> Result<Arc<GameIndex>> {
        let root = parts.iter().fold(self.path.clone(), |p, part| p.join(part));
        if let Some(hit) = self.indexes.lock().get(&root) {
            return Ok(hit.clone());
        }
        let index = archive::load_index(&root)?;
        self.indexes.lock().insert(root, index.clone());
        Ok(index)
    }

    /// One file under `<game>/prefabs` by its path there (exact, then case-insensitive).
    pub fn read_prefab(&self, path: &str) -> Result<Option<Blob>> {
        self.index(&["prefabs"])?.find(path).map(read_file).transpose()
    }
}

/// `build_prefab_entry_map`: every prefab by lowercased path. A later duplicate replaces
/// an earlier one but keeps its place, like the Python dict.
pub struct PrefabIndex {
    pub index: Arc<GameIndex>,
    by_key: IndexMap<String, usize>,
}

static PREFAB_INDEXES: Derived<PrefabIndex> = Derived::new();

impl PrefabIndex {
    pub fn build(game: &GameFiles) -> Result<Arc<Self>> {
        require_prefabs_root(game.path())?;
        let index = game.index(&["prefabs"])?;
        PREFAB_INDEXES.get(&index, || {
            let mut by_key = IndexMap::with_capacity(index.files.len());
            for (i, f) in index.files.iter().enumerate() {
                by_key.insert(f.full_path.to_lowercase(), i);
            }
            Ok(PrefabIndex { index: index.clone(), by_key })
        })
    }

    pub fn get(&self, lower_key: &str) -> Option<&IndexedFile> {
        self.by_key.get(lower_key).map(|&i| &self.index.files[i])
    }

    /// The file [`PrefabIndex::read_prefab_content`] would read.
    pub fn lookup_prefab(&self, prefab_path: &str) -> Option<&IndexedFile> {
        let normalized = py::strip(&prefab_path.replace('\\', "/")).to_string();
        let normalized = normalized.strip_suffix(".binfab").unwrap_or(&normalized);
        if normalized.is_empty() {
            return None;
        }
        self.get(&format!("{}.binfab", normalized).to_lowercase())
    }

    /// `(lowercased path, file)` in the map's order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &IndexedFile)> {
        self.by_key.iter().map(|(k, &i)| (k.as_str(), &self.index.files[i]))
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.by_key.keys().map(String::as_str)
    }

    /// `read_prefab_content`: `(prefab_path, bytes)` for a path with or without `.binfab`.
    pub fn read_prefab_content(&self, prefab_path: &str) -> Result<Option<(String, Blob)>> {
        match self.lookup_prefab(prefab_path) {
            Some(f) => Ok(Some((f.full_path.clone(), read_file(f)?))),
            None => Ok(None),
        }
    }
}

// --- Keys and identifiers ------------------------------------------------------------

pub fn ally_key_from_prefab_path(prefab_path: &str) -> String {
    let normalized = prefab_path.replace('\\', "/");
    let rest = if normalized.to_lowercase().starts_with(PREFAB_PREFIX) { &normalized[PREFAB_PREFIX.len()..] } else { &normalized };
    let key = py::stem_any_sep(rest);
    if key == "tentacle_bopplepod" {
        return "tentacle_bobblepod".into();
    }
    key.to_string()
}

pub fn item_ally_key_from_prefab_path(prefab_path: &str) -> String {
    let key = ally_key_from_prefab_path(prefab_path);
    for suffix in ["_notrade", "_trade"] {
        if let Some(k) = key.strip_suffix(suffix) {
            return k.to_string();
        }
    }
    key
}

pub fn ally_family_key(ally_key: &str) -> String {
    let parts: Vec<&str> = ally_key.split('_').collect();
    if parts.len() >= 2 {
        return parts[..2].join("_");
    }
    ally_key.to_string()
}

/// The collection a mastery identifier belongs to and its base mastery.
pub fn infer_mastery_base(identifier: &str) -> (String, i64) {
    let normalized = identifier.replace('\\', "/");
    const RULES: [(&str, i64); 11] = [
        ("collections/mount", 50),
        ("collections/boat", 50),
        ("collections/badge", 20),
        ("collections/tome", 20),
        ("collections/pet", 10),
        ("item/companion", 10),
        ("collections/sail", 10),
        ("item/fish", 5),
        ("item/unlocker", 5),
        ("recipe_", 2),
        ("equipment_", 0),
    ];
    for (prefix, base) in RULES {
        if normalized.contains(prefix) {
            return (normalized, base);
        }
    }
    if !normalized.contains('/') {
        return (format!("collections/skin/{}", normalized), 35);
    }
    (normalized, 0)
}

// --- Mastery multipliers -------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MultiplierRow {
    pub identifier: String,
    pub multiplier: i64,
    pub base: i64,
    pub predicted: i64,
}

pub type MultiplierMap = IndexMap<String, MultiplierRow>;

pub fn load_multipliers_map(game: &GameFiles) -> Result<MultiplierMap> {
    prefab::multipliers(game, MULTIPLIER_FILE)
}

pub fn load_geode_multipliers_map(game: &GameFiles) -> Result<MultiplierMap> {
    prefab::multipliers(game, GEODE_MULTIPLIER_FILE)
}

/// Pet stem to its collection category (`collection_pet.binfab`).
pub fn load_collection_pet_category_map(game: &GameFiles) -> Result<HashMap<String, String>> {
    let mut out = HashMap::new();
    for category in prefab::collection(game, "pet")? {
        for member in &category.members {
            out.insert(py::stem_any_sep(&member.replace('\\', "/")).to_string(), category.name.clone());
        }
    }
    Ok(out)
}

// --- Blueprints ----------------------------------------------------------------------

pub fn extract_designer_from_blueprint(blueprint: &str) -> String {
    DESIGNER_RE.captures(py::stem_any_sep(blueprint)).map(|c| c[1].to_string()).unwrap_or_default()
}

/// `re.sub(r"\[[^\]]+\]", "", text)`.
pub fn strip_brackets(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('[') {
        let after = &rest[i + 1..];
        match after.find(']') {
            Some(j) if j > 0 => {
                out.push_str(&rest[..i]);
                rest = &after[j + 1..];
            }
            Some(_) => {
                out.push_str(&rest[..=i]);
                rest = after;
            }
            None => break,
        }
    }
    out.push_str(rest);
    out
}

/// `re.sub(r"^[^A-Za-z0-9_/]+", "", text)`.
fn strip_leading_junk(text: &str) -> &str {
    text.trim_start_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '/'))
}

pub fn normalize_blueprint_catalog_id(blueprint: &str) -> String {
    let text = py::strip(&blueprint.replace('\\', "/")).to_string();
    if text.is_empty() {
        return String::new();
    }
    let text = strip_brackets(strip_leading_junk(text.strip_suffix(".blueprint").unwrap_or(&text)));
    let text = if text.contains('/') { text.rsplit('/').next().unwrap_or("") } else { &text };
    text.trim_start_matches('$').to_string()
}

pub fn normalize_blueprint_lookup_key(value: &str) -> String {
    let text = py::strip(&value.replace('\\', "/")).to_lowercase();
    let text = text.strip_suffix(".blueprint").unwrap_or(&text);
    // Lowercased, so only lowercase letters survive `^[^a-z0-9_/]+`.
    let text = text.trim_start_matches(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '/'));
    strip_brackets(text).rsplit('/').next().unwrap_or("").to_string()
}

/// `load_blueprint_path_map`: exact lookups plus `(lookup key, path)` for prefix matches.
#[derive(Default)]
pub struct BlueprintMap {
    pub exact: HashMap<String, String>,
    pub entries: Vec<(String, String)>,
    /// Designer credits, by the lowercased path of the blueprint without its `[designer]`.
    pub designers: HashMap<String, String>,
    /// `entries` indexes sorted by key, for prefix ranges.
    sorted: Vec<usize>,
    lens: Vec<usize>,
}

impl BlueprintMap {
    pub fn new(exact: HashMap<String, String>, entries: Vec<(String, String)>) -> Self {
        let mut sorted: Vec<usize> = (0..entries.len()).collect();
        sorted.sort_by(|&a, &b| entries[a].0.cmp(&entries[b].0));
        let lens = entries.iter().map(|(_, p)| p.chars().count()).collect();
        BlueprintMap { exact, entries, sorted, lens, designers: HashMap::new() }
    }

    /// The designer credited on a `name[designer].blueprint` beside this blueprint.
    pub fn designer_of(&self, blueprint: &str) -> Option<&str> {
        let path = blueprint.replace('\\', "/").to_lowercase();
        let path = path.strip_suffix(".blueprint").unwrap_or(&path);
        self.designers.get(&strip_brackets(path)).map(String::as_str)
    }

    /// The first shortest path whose key starts with `prefix`.
    fn shortest_with_prefix(&self, prefix: &str) -> Option<&str> {
        let lo = self.sorted.partition_point(|&i| self.entries[i].0.as_str() < prefix);
        let hi = lo + self.sorted[lo..].partition_point(|&i| self.entries[i].0.starts_with(prefix));
        self.sorted[lo..hi].iter().filter(|&&i| self.lens[i] > 0).min_by_key(|&&i| (self.lens[i], i)).map(|&i| self.entries[i].1.as_str())
    }
}

static BLUEPRINT_MAPS: Derived<BlueprintMap> = Derived::new();

/// Every `.blueprint` under `game_path / "blueprints"`, cached until its index changes.
pub fn load_blueprint_path_map(game: &GameFiles) -> Result<Arc<BlueprintMap>> {
    if !game.path().join("blueprints").exists() {
        return Ok(Arc::new(BlueprintMap::default()));
    }
    let index = game.index(&["blueprints"])?;
    BLUEPRINT_MAPS.get(&index, || {
        let rows: Vec<Option<[String; 5]>> = index
            .files
            .par_iter()
            .map(|f| {
                let normalized = f.full_path.replace('\\', "/");
                let lowered = normalized.to_lowercase();
                if !lowered.ends_with(".blueprint") {
                    return None;
                }
                let no_ext = normalized.strip_suffix(".blueprint").unwrap_or(&normalized).to_string();
                let basename = py::name_any_sep(&no_ext).to_lowercase();
                let unbracketed = strip_brackets(&basename);
                let key = normalize_blueprint_lookup_key(&basename);
                Some([lowered, basename, unbracketed, no_ext, key])
            })
            .collect();
        let mut exact = HashMap::with_capacity(rows.len() * 2);
        let mut entries = Vec::with_capacity(rows.len());
        let mut designers = HashMap::new();
        for [lowered, basename, unbracketed, no_ext, key] in rows.into_iter().flatten() {
            let designer = extract_designer_from_blueprint(&no_ext);
            if !designer.is_empty() {
                designers.entry(strip_brackets(&no_ext.to_lowercase())).or_insert(designer);
            }
            exact.entry(lowered).or_insert_with(|| no_ext.clone());
            exact.entry(basename).or_insert_with(|| no_ext.clone());
            exact.entry(unbracketed).or_insert_with(|| no_ext.clone());
            entries.push((key, no_ext));
        }
        Ok(BlueprintMap { designers, ..BlueprintMap::new(exact, entries) })
    })
}

pub fn resolve_blueprint_catalog_path(blueprint: &str, map: &BlueprintMap) -> String {
    let normalized = py::strip(&blueprint.replace('\\', "/")).to_string();
    if normalized.is_empty() {
        return String::new();
    }
    let trimmed = normalized.strip_suffix(".blueprint").unwrap_or(&normalized).trim_start_matches('$');
    let normalized = strip_leading_junk(trimmed).to_string();
    let basename = py::name_any_sep(&normalized).to_lowercase();
    let keys = [format!("{}.blueprint", normalized.to_lowercase()), basename.clone(), strip_brackets(&basename)];
    for key in &keys {
        if let Some(hit) = map.exact.get(key) {
            return hit.clone();
        }
    }
    if let Some(best) = map.shortest_with_prefix(&normalize_blueprint_lookup_key(&normalized)) {
        return best.to_string();
    }
    normalize_blueprint_catalog_id(&normalized)
}

// --- Localization ----------------------------------------------------------------------

/// `clean_localized_text`: strips a one-letter `x$` prefix, backticks and escaped newlines.
pub fn clean_localized_text(text: &str) -> String {
    let mut text: String = {
        let mut chars = text.chars();
        match (chars.next(), chars.next(), chars.next()) {
            (Some(a), Some('$'), Some(c)) if a.is_ascii_alphabetic() && py::is_word(c) => format!("${}", &text[2..]),
            _ => text.to_string(),
        }
    };
    if text.starts_with("$$") {
        text = format!("${}", text.trim_start_matches('$'));
    }
    let text = text.replace("\\n", "\n");
    let mut text = py::strip(text.trim_matches('`')).to_string();
    if !text.starts_with('$') && text.starts_with("\\\"") {
        text.remove(0);
    }
    text
}

/// `(value, next)`, or `None` past the end or after 10 bytes.
pub fn read_varint(data: &[u8], offset: usize) -> Option<(u128, usize)> {
    let mut value: u128 = 0;
    let mut shift = 0u32;
    let mut cursor = offset;
    while cursor < data.len() && shift <= 63 {
        let byte = data[cursor];
        value |= ((byte & 0x7F) as u128) << shift;
        cursor += 1;
        if byte & 0x80 == 0 {
            return Some((value, cursor));
        }
        shift += 7;
    }
    None
}

pub type LanguageMap = IndexMap<String, String>;

fn is_key_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

/// Every `$key 0x18 <uleb len> <utf-8 value>` record of a language file.
pub fn extract_localization_map(content: &[u8]) -> LanguageMap {
    let mut mapping = LanguageMap::new();
    let n = content.len();
    let mut cursor = 0;
    while let Some(off) = content.get(cursor..).and_then(|c| c.iter().position(|&b| b == b'$')) {
        let start = cursor + off;
        let mut end = start + 1;
        while end < n && is_key_byte(content[end]) {
            end += 1;
        }
        if end >= n || content[end] != 0x18 {
            cursor = start + 1;
            continue;
        }
        let Some((length, value_start)) = read_varint(content, end + 1) else {
            cursor = start + 1;
            continue;
        };
        if value_start as u128 + length > n as u128 {
            cursor = start + 1;
            continue;
        }
        let value_end = value_start + length as usize;
        let key = clean_localized_text(&py::ascii_ignore(&content[start..end]));
        let value = clean_localized_text(&py::utf8_ignore(&content[value_start..value_end]));
        if key.starts_with('$') && !value.is_empty() && !value.starts_with('$') {
            mapping.insert(key, value);
        }
        cursor = value_end;
    }
    mapping
}

/// The last language map built, with the index and inflated archives it came from.
type LanguageCache = (Arc<GameIndex>, Vec<Arc<Vec<u8>>>, Arc<LanguageMap>);
static LANGUAGES: parking_lot::Mutex<Option<LanguageCache>> = parking_lot::Mutex::new(None);

/// Every string of `languages/<locale>`, later files overriding earlier ones. Reused
/// while neither the index nor an archive under it has changed.
pub fn load_language_map(game: &GameFiles, locale: &str) -> Result<Arc<LanguageMap>> {
    if !game.path().join("languages").join(locale).exists() {
        return Ok(Arc::new(LanguageMap::new()));
    }
    let index = game.index(&["languages", locale])?;
    let files: Vec<&IndexedFile> = index.files.iter().collect();
    let blobs = read_files(&files)?;
    let mut archives: Vec<Arc<Vec<u8>>> = Vec::new();
    for b in &blobs {
        if !archives.iter().any(|a| Arc::ptr_eq(a, &b.buf)) {
            archives.push(b.buf.clone());
        }
    }
    if let Some((i, a, map)) = &*LANGUAGES.lock() {
        if Arc::ptr_eq(i, &index) && a.len() == archives.len() && a.iter().zip(&archives).all(|(x, y)| Arc::ptr_eq(x, y)) {
            return Ok(map.clone());
        }
    }
    let parts: Vec<LanguageMap> = blobs.par_iter().map(|b| extract_localization_map(b)).collect();
    let mut mapping = LanguageMap::with_capacity(parts.iter().map(|p| p.len()).sum());
    for part in parts {
        mapping.extend(part);
    }
    let mapping = Arc::new(mapping);
    *LANGUAGES.lock() = Some((index, archives, mapping.clone()));
    Ok(mapping)
}

pub fn resolve_localized_value(language: &LanguageMap, key: &str) -> String {
    if key.is_empty() {
        return String::new();
    }
    let k = clean_localized_text(key);
    let get = |k: &str| language.get(k).cloned().unwrap_or_default();
    let value = get(&k);
    if !value.is_empty() {
        return value;
    }
    if let Some(base) = k.strip_suffix('0') {
        return get(base);
    }
    if let Some(base) = k.strip_suffix("_description") {
        return get(&format!("{}_desc", base));
    }
    if let Some(base) = k.strip_suffix("_desc") {
        return get(&format!("{}_description", base));
    }
    String::new()
}

/// Ability prefabs' name and description: the text on their effect component.
pub fn parse_ability_prefabs(game: &GameFiles, ability_paths: &[String]) -> Result<(HashMap<String, (Text, Text)>, Vec<String>)> {
    let index = game.index(&["prefabs"])?;
    let found: Vec<(&String, &IndexedFile)> = ability_paths.iter().filter_map(|a| index.find(&format!("{}.binfab", a)).map(|f| (a, f))).collect();
    let decoded = prefab::read_many(&found.iter().map(|(_, f)| *f).collect::<Vec<_>>())?;
    let mut out = HashMap::new();
    let mut failures = Vec::new();
    for ((path, file), p) in found.into_iter().zip(decoded) {
        match p {
            None => failures.push(file.full_path.clone()),
            Some(p) => {
                if let Some((name, desc)) = prefab::effect_text(&p) {
                    out.insert(path.clone(), (prefab::shown(&name), prefab::shown(&desc)));
                }
            }
        }
    }
    Ok((out, failures))
}

/// The `47 20 <mode> 1E 62 <lookup> 18 <len>` header of a pet/mount item prefab.
pub fn parse_item_pet_signature(content: &[u8]) -> Value {
    let n = content.len();
    let read = |mut pos: usize| -> (u128, usize) {
        let (mut value, mut shift) = (0u128, 0u32);
        while pos < n {
            let byte = content[pos];
            if shift < 128 {
                value |= ((byte & 0x7F) as u128) << shift;
            }
            pos += 1;
            if byte & 0x80 == 0 {
                break;
            }
            shift += 7;
        }
        (value, pos)
    };
    for pos in 0..n.saturating_sub(8).min(96) {
        if content[pos] != 0x47 || content[pos + 1] != 0x20 || content[pos + 3] != 0x1E || content[pos + 4] != 0x62 {
            continue;
        }
        let (lookup_id, read_pos) = read(pos + 5);
        if read_pos >= n || content[read_pos] != 0x18 {
            continue;
        }
        let (string_len, _) = read(read_pos + 1);
        return json!({
            "mode": content[pos + 2],
            "lookup_id": binfab_reader::int_value(lookup_id as i128),
            "string_len": binfab_reader::int_value(string_len as i128),
            "content_size": n,
        });
    }
    json!({})
}

const PR_SPECIAL_30: &[u8] = b"\x2E\x00\x08\x30\x00\x40\x01\x1E\xE2\x05";

/// Power Rank: the `<0x30 varint tier> <0x40 0x01>` component, by tier.
pub fn decode_known_power_rank(content: &[u8]) -> &'static str {
    if py::contains(content, PR_SPECIAL_30) {
        return "30";
    }
    let n = content.len();
    let mut i = 0;
    while i + 2 < n {
        if content[i] != 0x30 {
            i += 1;
            continue;
        }
        let Ok((value, j)) = binfab_reader::read_uleb(content, i + 1) else {
            i += 1;
            continue;
        };
        if j + 1 < n && content[j] == 0x40 && content[j + 1] == 0x01 {
            return match value {
                0 => "0",
                600 | 620 => "50",
                800 => "5",
                802 => "20",
                804 => "75",
                _ => "",
            };
        }
        i = j;
    }
    ""
}

// --- Ally Codex ----------------------------------------------------------------------

/// A pet/mount/memento prefab picked out of the index.
pub struct PrefabMatch<'a> {
    pub file: &'a IndexedFile,
    pub prefab_path: &'a str,
    /// The ally/mount key, or the memento identifier.
    pub key: String,
}

impl PrefabMatch<'_> {
    pub fn internal_name(&self) -> String {
        self.file.entry.name.replace('\\', "/")
    }
}

/// Index files under `prefix` ending in `.binfab`, keyed by `key_of`.
pub fn find_prefabs<'a>(index: &'a GameIndex, prefix: &str, exclude_suffix: Option<&str>, key_of: fn(&str) -> String) -> Vec<PrefabMatch<'a>> {
    index
        .files
        .iter()
        .filter(|f| {
            let lowered = f.full_path.to_lowercase();
            lowered.starts_with(prefix) && lowered.ends_with(".binfab") && exclude_suffix.is_none_or(|s| !lowered.ends_with(s))
        })
        .map(|f| PrefabMatch { file: f, prefab_path: &f.full_path, key: key_of(&f.full_path) })
        .collect()
}

/// The Python loaders' order: grouped by `(index, archive)` in first-seen order.
pub fn grouped_order(matches: &[PrefabMatch]) -> Vec<usize> {
    let mut groups: IndexMap<(&Path, u32), Vec<usize>> = IndexMap::new();
    for (i, m) in matches.iter().enumerate() {
        groups.entry((m.file.tfi_path.as_path(), m.file.entry.archive_index)).or_default().push(i);
    }
    groups.into_values().flatten().collect()
}

/// A loaded prefab: its match, bytes, and (when parsed) the stat parse.
pub struct LoadedPrefab<'a> {
    pub m: &'a PrefabMatch<'a>,
    pub content: Blob,
    pub parsed: Option<ParsedPrefab>,
}

/// Reads `matches` in the loaders' order; `parse` says whether (and how) to stat-parse.
pub fn load_prefabs<'a>(matches: &'a [PrefabMatch<'a>], parse: Option<bool>) -> Result<Vec<LoadedPrefab<'a>>> {
    let order = grouped_order(matches);
    let files: Vec<&IndexedFile> = order.iter().map(|&i| matches[i].file).collect();
    let blobs = read_files(&files)?;
    Ok(order
        .par_iter()
        .zip(blobs)
        .map(|(&i, content)| {
            let m = &matches[i];
            let parsed = parse.map(|fallbacks| parse_binfab_content(&content, m.prefab_path, fallbacks));
            LoadedPrefab { m, content, parsed }
        })
        .collect())
}

/// The prefabs index, which must exist (the `find_*_prefabs` scans run over it).
pub fn prefabs_index(game: &GameFiles) -> Result<Arc<GameIndex>> {
    require_prefabs_root(game.path())?;
    game.index(&["prefabs"])
}

pub fn build_allies_dataset(game_path: &Path, extract_dir: &Path, locale: &str) -> Result<(Map<String, Value>, Map<String, Value>)> {
    parse_allies_dataset(game_path, extract_dir)?.localize(&*load_language_map(&GameFiles::open(game_path), locale)?)
}

/// One ally and the keys its strings come from.
struct AllyRow {
    key: String,
    fields: Map<String, Value>,
    name: Text,
    desc: Text,
    ability_paths: Vec<String>,
}

/// The allies with their language strings still unresolved.
pub struct ParsedAllies {
    game_path: String,
    extract_dir: String,
    rows: Vec<AllyRow>,
    abilities: HashMap<String, (Text, Text)>,
    match_count: usize,
    extracted_count: usize,
    decoded_tooltips: usize,
    ability_path_count: usize,
    decoded_mastery: usize,
    decoded_geode_mastery: usize,
    parse_failures: Vec<String>,
    unread_mods: Vec<String>,
    unknown_power_ranks: Vec<String>,
}

pub fn parse_allies_dataset(game_path: &Path, extract_dir: &Path) -> Result<ParsedAllies> {
    let game = &GameFiles::open(game_path);
    let index = prefabs_index(game)?;
    let mut matches = find_prefabs(&index, PREFAB_PREFIX, Some("_npc.binfab"), ally_key_from_prefab_path);
    let match_count = matches.len();
    // A file kept under an old name gives way to the one named after its ally.
    let renamed = |m: &PrefabMatch| py::stem_any_sep(m.prefab_path) != m.key;
    matches.sort_by(|a, b| a.key.cmp(&b.key).then(renamed(a).cmp(&renamed(b))));
    matches.dedup_by(|later, first| later.key == first.key);
    let prefabs = prefab::read_many(&matches.iter().map(|m| m.file).collect::<Vec<_>>())?;
    let blueprints = load_blueprint_path_map(game)?;
    let multipliers = load_multipliers_map(game)?;
    let geode = load_geode_multipliers_map(game)?;
    let categories = load_collection_pet_category_map(game)?;
    let ranks = prefab::power_ranks(game)?;

    let mut rows = Vec::new();
    let mut parse_failures = Vec::new();
    let mut unread_mods = Vec::new();
    let mut unknown_power_ranks = Vec::new();
    let mut decoded_tooltips = 0;
    let mut all_abilities: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for (m, p) in matches.iter().zip(&prefabs) {
        let Some(p) = p else {
            parse_failures.push(m.prefab_path.to_string());
            continue;
        };
        let filename = m.prefab_path.strip_suffix(".binfab").unwrap_or(m.prefab_path).to_string();
        let equipment = prefab::component(p, "equipment");
        let mut stats = Vec::new();
        let mut lines = Vec::new();
        for v in equipment.map_or(&[][..], |e| prefab::list(&e["mods"])) {
            let Some(stat) = Mod::read(v) else {
                unread_mods.push(filename.clone());
                continue;
            };
            let line = stat.line();
            if !lines.contains(&line) {
                lines.push(line);
                stats.push(stat.ally_stat());
            }
        }
        decoded_tooltips += !stats.is_empty() as usize;
        let powerrank = match equipment.map(|e| &e["powerRank"]) {
            Some(Value::String(r)) => ranks.get(r).map(i64::to_string),
            Some(Value::Number(n)) => Some(n.to_string()),
            _ => None,
        };
        if powerrank.is_none() {
            unknown_power_ranks.push(filename.clone());
        }
        let ability_paths: Vec<String> =
            prefab::component(p, "equippableeffect").map_or(&[][..], |e| prefab::list(&e["effectPrefabs"])).iter().map(|a| prefab::text(a).to_string()).collect();
        all_abilities.extend(ability_paths.iter().cloned());
        let Some(category) = categories.get(&m.key) else { continue };
        let meta = prefab::meta(&filename, p, &blueprints);
        let record = json!({
            "category": category,
            "name": "",
            "desc": "",
            "designer": meta.designer,
            "filename": filename,
            "blueprint": meta.blueprint,
            "mastery": multipliers.get(&filename).map(|r| r.predicted.to_string()).unwrap_or_else(|| "0".into()),
            "mastery_geode": geode.get(&filename).map(|r| r.predicted.to_string()).unwrap_or_else(|| "0".into()),
            "powerrank": powerrank.unwrap_or_default(),
            "stats": stats,
            "ability_paths": ability_paths,
            "ability_names": [],
            "abilities": [],
        });
        let Value::Object(fields) = record else { unreachable!() };
        rows.push(AllyRow { key: m.key.clone(), fields, name: meta.name, desc: meta.desc, ability_paths });
    }
    let ability_list: Vec<String> = all_abilities.into_iter().collect();
    let (abilities, ability_failures) = parse_ability_prefabs(game, &ability_list)?;
    parse_failures.extend(ability_failures);
    let filename = |r: &AllyRow| r.fields["filename"].as_str().unwrap_or("").to_string();
    Ok(ParsedAllies {
        game_path: py::path_str_simple(game_path),
        extract_dir: py::path_str_simple(extract_dir),
        decoded_mastery: rows.iter().filter(|r| multipliers.contains_key(&filename(r))).count(),
        decoded_geode_mastery: rows.iter().filter(|r| geode.contains_key(&filename(r))).count(),
        rows,
        abilities,
        match_count,
        extracted_count: prefabs.iter().filter(|p| p.is_some()).count(),
        decoded_tooltips,
        ability_path_count: ability_list.len(),
        parse_failures,
        unread_mods,
        unknown_power_ranks,
    })
}

impl Localize for ParsedAllies {
    fn localize(&self, language: &LanguageMap) -> Result<Dataset> {
        let abilities: HashMap<&String, (String, String)> = self.abilities.iter().map(|(k, (n, d))| (k, (n.resolve(language), d.resolve(language)))).collect();
        let rows: Vec<(String, Value)> = self
            .rows
            .par_iter()
            .map(|r| {
                let mut fields = r.fields.clone();
                fields.insert("name".into(), json!(r.name.resolve(language)));
                fields.insert("desc".into(), json!(r.desc.resolve(language)));
                let infos: Vec<&(String, String)> = r.ability_paths.iter().filter_map(|p| abilities.get(p)).collect();
                fields.insert("ability_names".into(), json!(infos.iter().filter(|i| !i.0.is_empty()).map(|i| &i.0).collect::<Vec<_>>()));
                fields.insert("abilities".into(), json!(infos.iter().filter(|i| !i.1.is_empty()).map(|i| &i.1).collect::<Vec<_>>()));
                (r.key.clone(), Value::Object(fields))
            })
            .collect();
        let named = self.rows.iter().filter(|r| !resolve_localized_value(language, &r.name.key).is_empty()).count();
        let merged: Map<String, Value> = rows.into_iter().collect();

        let count = |f: &dyn Fn(&Value) -> bool| merged.values().filter(|r| f(r)).count();
        let mut manifest = Map::new();
        manifest.insert("game_path".into(), json!(self.game_path));
        manifest.insert("match_count".into(), json!(self.match_count));
        manifest.insert("extracted_count".into(), json!(self.extracted_count));
        manifest.insert("matched_allies".into(), json!(merged.len()));
        manifest.insert("decoded_tooltips".into(), json!(self.decoded_tooltips));
        manifest.insert("extract_dir".into(), json!(self.extract_dir));
        manifest.insert("ability_paths".into(), json!(self.ability_path_count));
        manifest.insert("resolved_abilities".into(), json!(abilities.values().filter(|a| !a.0.is_empty() || !a.1.is_empty()).count()));
        manifest.insert("decoded_mastery".into(), json!(self.decoded_mastery));
        manifest.insert("decoded_geode_mastery".into(), json!(self.decoded_geode_mastery));
        manifest.insert("decoded_names".into(), json!(named));
        manifest.insert("decoded_descriptions".into(), json!(count(&|r| r["desc"] != "")));
        manifest.insert("decoded_powerrank".into(), json!(count(&|r| r["powerrank"] != "")));
        manifest.insert("parse_failures".into(), json!(self.parse_failures));
        manifest.insert("unread_mods".into(), json!(self.unread_mods));
        manifest.insert("unknown_power_ranks".into(), json!(self.unknown_power_ranks));
        Ok((merged, manifest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_text_cleanup() {
        assert_eq!(clean_localized_text("x$prefabs_a"), "$prefabs_a");
        assert_eq!(clean_localized_text("$$$a"), "$a");
        assert_eq!(clean_localized_text("`hello\\nworld`"), "hello\nworld");
        assert_eq!(clean_localized_text("`hello` "), "hello`");
        assert_eq!(clean_localized_text("\\\"quoted"), "\"quoted");
        assert_eq!(clean_localized_text("x$ a"), "x$ a");
    }

    #[test]
    fn inflates_unterminated_streams() {
        use std::io::Write;
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&data).unwrap();
        enc.flush().unwrap();
        let synced = enc.get_ref().clone();
        assert_eq!(inflate(&synced).unwrap(), data);
        assert_eq!(inflate(&enc.finish().unwrap()).unwrap(), data);
    }

    #[test]
    fn mastery_bases() {
        assert_eq!(infer_mastery_base("collections/pet/x"), ("collections/pet/x".into(), 10));
        assert_eq!(infer_mastery_base("recipe_x"), ("recipe_x".into(), 2));
        assert_eq!(infer_mastery_base("hat_x"), ("collections/skin/hat_x".into(), 35));
    }

    #[test]
    fn blueprint_resolution() {
        let entries = vec![("pet_cat".to_string(), "pets/pet_cat_long".to_string()), ("pet_cat".to_string(), "pets/pet_cat".to_string())];
        let map = BlueprintMap::new(HashMap::new(), entries);
        assert_eq!(resolve_blueprint_catalog_path("$pet_cat.blueprint", &map), "pets/pet_cat");
        assert_eq!(resolve_blueprint_catalog_path("nothing[Bob].blueprint", &map), "nothing");
        assert_eq!(extract_designer_from_blueprint("a/c_c_pet[Bob].blueprint"), "Bob");
    }
}
