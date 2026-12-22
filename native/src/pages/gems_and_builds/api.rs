//! Gems & Builds' endpoints: one typed function per core command, built on `crate::core::call`.

use iced::Task;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::core::{blocking, call, envelope, typed};

fn decode<T: DeserializeOwned>(name: &str, v: Value) -> Result<T, String> {
    serde_json::from_value(v).map_err(|e| format!("{name}: {e}"))
}

/// `(key, value)` pairs of a JSON object, in core's order.
fn pairs(v: &Value, name: &str) -> Result<Vec<(String, Value)>, String> {
    v.as_object().map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()).ok_or_else(|| format!("{name} returned no object"))
}

// --- Gem Builds -----------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct TroveClass {
    pub name: String,
    pub value: String,
}

pub fn classes() -> Task<Result<Vec<TroveClass>, String>> {
    typed("get_trove_classes", vec![], |v| envelope(v).and_then(|d| decode("get_trove_classes", d)))
}

/// Foods or allies: `(key, qualified_name)` in core's order.
#[derive(Debug, Clone)]
pub struct Named {
    pub key: String,
    pub name: Option<String>,
}

fn named(name: &str, v: Value) -> Result<Vec<Named>, String> {
    let data = envelope(v)?;
    Ok(pairs(&data, name)?.into_iter().map(|(key, d)| Named { name: d.get("qualified_name").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string), key }).collect())
}

pub fn foods() -> Task<Result<Vec<Named>, String>> {
    typed("get_food_data", vec![], |v| named("get_food_data", v))
}

pub fn allies() -> Task<Result<Vec<Named>, String>> {
    typed("get_ally_data", vec![], |v| named("get_ally_data", v))
}

/// Saved star chart builds as `(name, code)`, in saved order.
pub fn templates() -> Task<Result<Vec<(String, String)>, String>> {
    typed("get_star_chart_templates", vec![], |v| {
        let top = v.get("templates").cloned();
        let data = envelope(v)?;
        Ok(pairs(top.as_ref().unwrap_or(&data), "get_star_chart_templates")?.into_iter().map(|(k, c)| (k, c.as_str().unwrap_or_default().to_string())).collect())
    })
}

pub fn save_template(name: String, code: String) -> Task<Result<(), String>> {
    typed("save_star_chart_template", vec![json!(name), json!(code)], |v| envelope(v).map(|_| ()))
}

pub fn delete_template(name: String) -> Task<Result<(), String>> {
    typed("delete_star_chart_template", vec![json!(name)], |v| envelope(v).map(|_| ()))
}

/// Asks where to save `text` and writes it; the saved path, or `None` when cancelled.
pub fn save_templates_file(title: String, text: String) -> Task<Result<Option<String>, String>> {
    blocking("star-chart-export", move || {
        let dialog = btt_core::Dialog::new(&title).default_name(super::templates::FILE_NAME).filter("JSON", &["json"]);
        let Some(mut path) = crate::host::file_dialog(dialog).save_file() else { return Ok(None) };
        if path.extension().is_none() {
            path.set_extension("json");
        }
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
        Ok(Some(path.display().to_string()))
    })
    .map(|r| r.and_then(|inner| inner))
}

/// Asks for a templates file and reads it; `None` when cancelled.
pub fn read_templates_file(title: String) -> Task<Result<Option<String>, String>> {
    blocking("star-chart-import", move || {
        let dialog = btt_core::Dialog::new(&title).filter("JSON", &["json"]);
        let Some(path) = crate::host::file_dialog(dialog).pick_file() else { return Ok(None) };
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
    })
    .map(|r| r.and_then(|inner| inner))
}

/// Opens the file manager with `path` selected.
pub fn show_in_folder(path: String) -> Task<Result<(), String>> {
    typed("open_path_in_explorer", vec![json!(path), json!(true)], |v| envelope(v).map(|_| ()))
}

#[derive(Debug, Clone, Deserialize)]
pub struct Build {
    pub rank: u32,
    pub layout: String,
    pub base_dmg: f64,
    pub crit_dmg: f64,
    pub light: f64,
    pub bonus_dmg: f64,
    pub crit_bonus: f64,
    pub total_dmg: f64,
    /// Absent when the class has no bonus for the damage type.
    pub class_bonus: Option<f64>,
    pub coefficient: f64,
}

pub fn calculate_builds(config: Value) -> Task<Result<Vec<Build>, String>> {
    typed("calculate_gem_builds", vec![config], |v| {
        let data = envelope(v)?;
        decode("calculate_gem_builds", data.get("builds").cloned().ok_or("calculate_gem_builds returned no builds")?)
    })
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Split {
    pub critical_hit: f64,
    pub maximum_health: f64,
    pub maximum_health_per: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HealthRow {
    pub rank: u32,
    pub layout: String,
    pub critical_hit: f64,
    pub maximum_health: f64,
    pub maximum_health_per: f64,
    pub health: f64,
    pub empowered: Split,
    pub lesser: Split,
}

#[derive(Debug, Clone, Deserialize)]
pub struct HealthPlan {
    pub base: Option<Split>,
    pub results: Vec<HealthRow>,
}

pub fn optimize_health(config: Value) -> Task<Result<HealthPlan, String>> {
    typed("optimize_gem_health", vec![config], |v| envelope(v).and_then(|d| decode("optimize_gem_health", d)))
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct FlatPct {
    pub flat: f64,
    pub pct: f64,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Bounty {
    pub available: bool,
    pub physical: f64,
    pub magic: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChartSummary {
    pub paths: u64,
    pub stats: Vec<(String, FlatPct)>,
    pub bounty: Option<Bounty>,
}

/// What a build code adds. A code with no nodes is an error, as on the web.
pub fn parse_code(code: String) -> Task<Result<ChartSummary, String>> {
    typed("parse_star_chart_code", vec![json!(code)], |v| {
        let data = envelope(v)?;
        let paths = data.get("paths_count").and_then(Value::as_f64).unwrap_or(0.0);
        if paths <= 0.0 {
            return Err("Invalid build code".into());
        }
        let stats = match data.get("stats") {
            Some(s) => pairs(s, "parse_star_chart_code")?.into_iter().map(|(k, v)| decode("parse_star_chart_code", v).map(|fp| (k, fp))).collect::<Result<_, _>>()?,
            None => Vec::new(),
        };
        let bounty = match data.get("bounty_hunt") {
            Some(Value::Null) | None => None,
            Some(b) => Some(decode("parse_star_chart_code", b.clone())?),
        };
        Ok(ChartSummary { paths: paths as u64, stats, bounty })
    })
}

#[derive(Debug, Clone)]
pub enum Saved {
    To(String),
    Canceled,
    Failed { error: String },
}

pub fn save_csv(csv: String, name: &str) -> Task<Result<Saved, String>> {
    call("save_gem_builds_csv", vec![json!(csv), json!(name)]).map(|r| {
        let v = r?;
        if v.get("success") == Some(&Value::Bool(true)) {
            return Ok(Saved::To(crate::core::s(&v, "path")));
        }
        if crate::core::b(&v, "canceled") {
            return Ok(Saved::Canceled);
        }
        Ok(Saved::Failed { error: crate::core::s(&v, "error") })
    })
}

// --- Star Chart -----------------------------------------------------------------------

/// The chart's three constellations and the point the root lines start from.
pub fn star_chart() -> Task<Result<(Map<String, Value>, (f64, f64)), String>> {
    call("get_calculated_star_chart", vec![]).map(|r| {
        let v = r?;
        let origin = v.get("origin").or_else(|| v.get("data").and_then(|d| d.get("origin"))).cloned();
        let data = envelope(v)?;
        let Value::Object(map) = data else { return Err("get_calculated_star_chart returned no chart".into()) };
        let origin = match origin {
            Some(o) => decode::<(f64, f64)>("get_calculated_star_chart origin", o)?,
            None => (500.0, 500.0),
        };
        Ok((map, origin))
    })
}

// --- Evaluator and Simulator ------------------------------------------------------------

/// `name -> id` tables, each sorted by id as the web sorts them.
#[derive(Debug, Clone, Default)]
pub struct Lookups {
    pub types: Vec<(String, i64)>,
    pub elements: Vec<(String, i64)>,
    pub tiers: Vec<(String, i64)>,
    pub restrictions: Vec<(String, i64)>,
    pub stat_types: Vec<(String, i64)>,
    pub augment_types: Vec<(String, i64)>,
}

impl Lookups {
    pub fn name(table: &[(String, i64)], id: i64) -> Option<&str> {
        table.iter().find(|(_, v)| *v == id).map(|(n, _)| n.as_str())
    }
}

pub fn lookups() -> Task<Result<Lookups, String>> {
    typed("get_gem_lookups", vec![], |v| {
        let data = envelope(v)?;
        let table = |key: &str| -> Result<Vec<(String, i64)>, String> {
            let mut t: Vec<(String, i64)> = pairs(data.get(key).ok_or(format!("get_gem_lookups has no {key}"))?, key)?
                .into_iter()
                .map(|(k, v)| v.as_i64().map(|id| (k, id)).ok_or(format!("get_gem_lookups {key} is not a number")))
                .collect::<Result<_, _>>()?;
            t.sort_by_key(|(_, id)| *id);
            Ok(t)
        };
        Ok(Lookups { types: table("types")?, elements: table("elements")?, tiers: table("tiers")?, restrictions: table("restrictions")?, stat_types: table("stat_types")?, augment_types: table("augment_types")? })
    })
}

#[derive(Debug, Clone, Deserialize, serde::Serialize, PartialEq)]
pub struct FocusPlan {
    pub key: String,
    pub label: String,
    pub superior: i64,
    pub precise: i64,
    pub rough: i64,
    pub total: i64,
    pub recipe_totals: Map<String, Value>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FocusTotals {
    pub optimized_all: Option<FocusPlan>,
    pub optimized_precise_rough: Option<FocusPlan>,
    pub rough_only: Option<FocusPlan>,
}

impl FocusTotals {
    pub fn plans(&self) -> Vec<&FocusPlan> {
        [&self.optimized_all, &self.optimized_precise_rough, &self.rough_only].into_iter().flatten().collect()
    }

    pub fn any_cost(&self) -> bool {
        self.plans().iter().any(|p| p.total > 0)
    }
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SimpleResult {
    pub tier: i64,
    pub tier_name: String,
    #[serde(rename = "type")]
    pub kind: i64,
    pub type_name: String,
    pub level: i64,
    pub min_power_rank: f64,
    pub max_power_rank: f64,
    pub quality_percent: f64,
    pub is_within_range: bool,
    pub focus_totals: FocusTotals,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct SimpleEval {
    pub results: Vec<SimpleResult>,
    pub best_match: Option<SimpleResult>,
}

pub fn evaluate_simple(payload: Value) -> Task<Result<SimpleEval, String>> {
    typed("evaluate_gem_simple", vec![payload], |v| envelope(v).and_then(|d| decode("evaluate_gem_simple", d)))
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct StatResult {
    #[serde(rename = "type")]
    pub kind: i64,
    pub display_name: String,
    pub entered_value: f64,
    pub containers: i64,
    pub progress: f64,
    pub quality_percent: f64,
    pub is_within_range: bool,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FullResult {
    #[serde(rename = "type")]
    pub kind: i64,
    pub type_name: String,
    pub element: i64,
    pub element_name: String,
    pub restriction_name: Option<String>,
    pub quality_percent: f64,
    pub calculated_power_rank: f64,
    pub has_issues: bool,
    pub issues: Vec<String>,
    pub focus_totals: FocusTotals,
    pub headline_cost: Option<FocusPlan>,
    pub stats: Vec<StatResult>,
    pub tier: Option<i64>,
    pub level: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FullEval {
    pub results: Vec<FullResult>,
    pub best_match: Option<FullResult>,
    #[serde(default)]
    pub guessed_distribution: Vec<i64>,
}

pub fn evaluate(payload: Value) -> Task<Result<FullEval, String>> {
    typed("evaluate_gem", vec![payload], |v| envelope(v).and_then(|d| decode("evaluate_gem", d)))
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Guess {
    pub guessed_types: Vec<i64>,
    pub guessed_distribution: Vec<i64>,
}

pub fn guess_stats(payload: Value) -> Task<Result<Guess, String>> {
    typed("guess_gem_stats", vec![payload], |v| envelope(v).and_then(|d| decode("guess_gem_stats", d)))
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
pub struct Range {
    pub min_value: f64,
    pub max_value: f64,
}

/// A failed lookup is no hint, as on the web.
pub fn stat_range(payload: Value) -> Task<Result<Option<Range>, String>> {
    typed("get_gem_stat_range", vec![payload], |v| Ok(envelope(v).ok().and_then(|d| serde_json::from_value(d).ok())))
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct FocusPick {
    pub stat_display_name: String,
    pub quality_gain_percent: f64,
    pub resulting_quality_percent: f64,
    pub pr_gain: f64,
    pub resulting_power_rank: f64,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct NextFocus {
    pub per_stat: Vec<Value>,
    pub best_for_quality: Option<FocusPick>,
    pub best_for_power_rank: Option<FocusPick>,
}

pub fn next_focus(payload: Value) -> Task<Result<Option<NextFocus>, String>> {
    typed("simulate_next_focus", vec![payload], |v| Ok(envelope(v).ok().and_then(|d| serde_json::from_value(d).ok())))
}

/// The simulator's saved inventory, equipped slots and Primordial toggles.
pub fn load_storage() -> Task<Result<Value, String>> {
    typed("load_gem_storage", vec![], |v| {
        let sim = v.get("gem_simulator").cloned();
        let data = envelope(v)?;
        Ok(sim.unwrap_or(data))
    })
}

pub fn save_storage(data: Value) -> Task<Result<(), String>> {
    typed("save_gem_storage", vec![data], |v| envelope(v).map(|_| ()))
}

/// One gem from a create, level, augment, spark or flare call.
fn gem(name: &'static str, v: Value) -> Result<Value, String> {
    let data = envelope(v)?;
    data.get("gem").cloned().filter(Value::is_object).ok_or(format!("{name} returned no gem"))
}

pub fn create_gem(body: Value) -> Task<Result<Value, String>> {
    typed("create_gem", vec![body], |v| gem("create_gem", v))
}

pub fn level_up(g: Value) -> Task<Result<Value, String>> {
    typed("level_up_gem", vec![g], |v| gem("level_up_gem", v))
}

pub fn augment(g: Value, stat: i64, augment: i64) -> Task<Result<Value, String>> {
    typed("augment_gem", vec![g, json!(stat), json!(augment)], |v| gem("augment_gem", v))
}

pub fn spark(g: Value, stat: i64) -> Task<Result<Value, String>> {
    typed("spark_gem", vec![g, json!(stat)], |v| gem("spark_gem", v))
}

pub fn flare(g: Value, stat: i64) -> Task<Result<Value, String>> {
    typed("flare_gem", vec![g, json!(stat)], |v| gem("flare_gem", v))
}

pub fn mass_update(gems: Vec<Value>) -> Task<Result<Vec<Value>, String>> {
    typed("mass_update_gems", vec![Value::Array(gems)], |v| {
        let data = envelope(v)?;
        decode("mass_update_gems", data.get("gems").cloned().ok_or("mass_update_gems returned no gems")?)
    })
}
