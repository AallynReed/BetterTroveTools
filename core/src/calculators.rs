//! The calculators' numbers, as web/js/calculators.js computes them.

use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::{Args, Cmd, Resp};

const MAGIC_FIND: &str = include_str!("../../web/assets/data/stats/magic_find.json");
const POWER_RANK: &str = include_str!("../../web/assets/data/stats/power_rank.json");
const LIGHT: &str = include_str!("../../web/assets/data/stats/light.json");

/// Blessing of the Lilypad scales the ally's own light by 15.5%.
pub const LILYPAD_LIGHT: f64 = 1.155;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Switch,
    PatronSwitch,
    Slider,
    /// Magic find's Trove Mastery row: only levels past 500 count.
    Mastery,
    PrMastery,
    PrGeodeMastery,
}

#[derive(Debug, Deserialize)]
struct Raw {
    name: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(default)]
    percentage: bool,
    #[serde(default)]
    value: f64,
    max: Option<f64>,
    default: Option<f64>,
    step: Option<f64>,
    #[serde(default)]
    perm: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub name: String,
    pub kind: Kind,
    pub percentage: bool,
    pub value: f64,
    pub max: Option<f64>,
    pub default: Option<f64>,
    pub default_checked: Option<bool>,
    pub step: Option<f64>,
    pub perm: bool,
    pub on: bool,
    pub num: f64,
}

impl Item {
    fn new(name: &str, kind: Kind, percentage: bool, value: f64, max: Option<f64>, default: Option<f64>) -> Item {
        Item { name: name.into(), kind, percentage, value, max, default, default_checked: None, step: None, perm: false, on: false, num: 0.0 }
    }

    pub fn is_switch(&self) -> bool {
        matches!(self.kind, Kind::Switch | Kind::PatronSwitch)
    }

    /// `item.max || item.value`, the slider's top.
    pub fn top(&self) -> f64 {
        self.max.filter(|m| *m != 0.0).unwrap_or(self.value)
    }

    /// The slider's bottom: mastery levels start at 1.
    pub fn bottom(&self) -> f64 {
        if matches!(self.kind, Kind::Mastery | Kind::PrMastery | Kind::PrGeodeMastery) {
            1.0
        } else {
            0.0
        }
    }
}

fn parse(json: &str) -> Vec<Item> {
    let raws: Vec<Raw> = serde_json::from_str(json).expect("the bundled stat tables parse");
    raws.into_iter()
        .map(|r| {
            let kind = match r.kind.as_str() {
                "switch" => Kind::Switch,
                "patron_switch" => Kind::PatronSwitch,
                _ => Kind::Slider,
            };
            Item { name: r.name, kind, percentage: r.percentage, value: r.value, max: r.max, default: r.default, default_checked: None, step: r.step, perm: r.perm, on: false, num: 0.0 }
        })
        .collect()
}

/// JavaScript's `parseInt` on a number: drop the fraction.
fn int(v: f64) -> f64 {
    if v.is_finite() {
        v.trunc()
    } else {
        0.0
    }
}

// --- Magic find --------------------------------------------------------------------------

pub fn mf_items() -> Vec<Item> {
    let mut items = vec![Item::new("Mastery", Kind::Mastery, false, 0.0, Some(1000.0), Some(900.0))];
    items.extend(parse(MAGIC_FIND));
    let mut patron = Item::new("Patron", Kind::PatronSwitch, true, 100.0, None, None);
    patron.default_checked = Some(false);
    items.push(patron);
    items.iter_mut().for_each(reset_mf);
    items
}

pub fn reset_mf(i: &mut Item) {
    if i.is_switch() {
        i.on = i.default_checked.unwrap_or(true);
    } else {
        i.num = i.default.unwrap_or(i.value);
    }
}

pub fn clamp_mf(i: &mut Item) {
    i.num = int(i.num).clamp(0.0, i.top());
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StarMf {
    pub flat: f64,
    pub pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MfStats {
    pub flat: f64,
    pub bonus: f64,
    pub patron: f64,
    pub total: f64,
    pub star_flat: f64,
    pub star_pct: f64,
}

fn mf_value(i: &Item) -> f64 {
    match i.kind {
        Kind::Switch | Kind::PatronSwitch => {
            if i.on {
                i.value
            } else {
                0.0
            }
        }
        Kind::Mastery => (i.num - 500.0).max(0.0),
        _ => i.num,
    }
}

/// The number on a magic find row's badge. A switch shows its value even when off.
pub fn mf_badge(i: &Item) -> f64 {
    if i.is_switch() {
        i.value
    } else {
        mf_value(i)
    }
}

pub fn mf_stats(items: &[Item], star: StarMf) -> MfStats {
    let (mut flat, mut bonus, mut patron) = (0.0, 0.0, 1.0);
    for i in items {
        let val = mf_value(i);
        if i.kind == Kind::PatronSwitch {
            patron = if i.on { i.value / 100.0 + 1.0 } else { 1.0 };
        } else if i.percentage {
            bonus += val;
        } else {
            flat += val;
        }
    }
    let (flat, bonus) = (flat + star.flat, bonus + star.pct);
    MfStats { flat, bonus, patron, total: (flat * (1.0 + bonus / 100.0) * patron).floor(), star_flat: star.flat, star_pct: star.pct }
}

/// The magic find a parsed star chart build adds: every stat whose name reads "magic find".
pub fn star_mf(stats: &Value) -> StarMf {
    let mut out = StarMf::default();
    if let Some(map) = stats.as_object() {
        for (name, values) in map {
            let normalized: String = name.to_lowercase().chars().filter(|c| !c.is_whitespace() && *c != '_' && *c != '-').collect();
            if !normalized.contains("magicfind") || !values.is_object() {
                continue;
            }
            out.flat += values.get("flat").and_then(Value::as_f64).unwrap_or(0.0);
            out.pct += values.get("pct").and_then(Value::as_f64).unwrap_or(0.0);
        }
    }
    out
}

// --- Power rank --------------------------------------------------------------------------

pub fn pr_items() -> Vec<Item> {
    let mut items = vec![
        Item::new("Trove Mastery", Kind::PrMastery, false, 0.0, Some(1100.0), Some(900.0)),
        Item::new("Geode Mastery", Kind::PrGeodeMastery, false, 0.0, Some(150.0), Some(100.0)),
    ];
    items.extend(parse(POWER_RANK));
    items.iter_mut().for_each(reset_pr);
    items
}

pub fn reset_pr(i: &mut Item) {
    if i.is_switch() {
        i.on = true;
    } else {
        i.num = i.default.unwrap_or(i.value);
    }
}

pub fn pr_number_max(i: &Item) -> f64 {
    match i.kind {
        Kind::PrMastery => 2000.0,
        Kind::PrGeodeMastery => 200.0,
        _ => i.value,
    }
}

pub fn clamp_pr(i: &mut Item) {
    i.num = int(i.num).clamp(0.0, pr_number_max(i));
}

/// Mastery levels to power rank: 4 each up to 500, 1 each up to the 1000 cap.
pub fn trove_mastery_pr(level: f64) -> f64 {
    let capped = level.min(1000.0);
    capped.min(500.0) * 4.0 + (capped - 500.0).max(0.0)
}

pub fn geode_mastery_pr(level: f64) -> f64 {
    level.min(100.0) * 5.0
}

pub fn pr_value(i: &Item) -> f64 {
    match i.kind {
        Kind::Switch | Kind::PatronSwitch => {
            if i.on {
                i.value
            } else {
                0.0
            }
        }
        Kind::PrMastery => trove_mastery_pr(i.num),
        Kind::PrGeodeMastery => geode_mastery_pr(i.num),
        _ => i.num,
    }
}

pub fn pr_total(items: &[Item]) -> f64 {
    items.iter().map(pr_value).sum()
}

/// Mastery's share of the total, and whether a patron row is on.
pub fn pr_breakdown(items: &[Item]) -> (f64, bool) {
    let mastery = items.iter().filter(|i| matches!(i.kind, Kind::PrMastery | Kind::PrGeodeMastery)).map(pr_value).sum();
    let patron = items.iter().any(|i| i.kind == Kind::Switch && i.name.to_lowercase().contains("patron") && i.on);
    (mastery, patron)
}

// --- Mastery tab -------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Mastery {
    pub power_rank: f64,
    pub damage: String,
    pub health: String,
    pub light: String,
    pub magic_find: String,
}

pub fn mastery(trove: f64, geode: f64) -> Mastery {
    let t = trove.min(1000.0);
    let g = geode.min(100.0);
    Mastery {
        power_rank: t.min(500.0) * 4.0 + (t - 500.0).max(0.0) + g * 5.0,
        damage: format!("+{:.1}%", trove.min(500.0) * 0.2),
        health: format!("+{:.1}%", trove.min(500.0) * 0.6),
        light: format!("+{}", grouped(geode.min(100.0) * 10.0, 3)),
        magic_find: format!("+{}", js_num((trove.min(1000.0) - 500.0).max(0.0))),
    }
}

pub fn clamp_mastery(trove: f64, geode: f64) -> (f64, f64) {
    (int(trove).clamp(0.0, 2000.0), int(geode).clamp(0.0, 200.0))
}

// --- Light -------------------------------------------------------------------------------

pub fn light_items() -> Vec<Item> {
    let mut items = parse(LIGHT);
    items.iter_mut().for_each(reset_light);
    items
}

pub fn is_geode_mastery(i: &Item) -> bool {
    i.kind == Kind::Slider && i.name.to_lowercase().contains("geode mastery")
}

pub fn is_ally(i: &Item) -> bool {
    i.name.trim() == "Ally"
}

pub fn reset_light(i: &mut Item) {
    if i.is_switch() {
        i.on = i.perm;
    } else if is_geode_mastery(i) {
        i.num = if i.perm { 100.0 } else { 0.0 };
    } else {
        i.num = if i.perm { i.value } else { 0.0 };
    }
}

pub fn light_slider_max(i: &Item) -> f64 {
    if is_geode_mastery(i) {
        150.0
    } else {
        i.top()
    }
}

pub fn light_number_max(i: &Item) -> f64 {
    if is_geode_mastery(i) {
        200.0
    } else {
        i.top()
    }
}

pub fn light_step(i: &Item) -> f64 {
    i.step.filter(|s| s.is_finite() && *s > 0.0).unwrap_or(1.0)
}

pub fn clamp_light(i: &mut Item) {
    let max = light_number_max(i);
    let step = light_step(i);
    let bounded = if i.num.is_finite() { i.num } else { 0.0 }.clamp(0.0, max);
    i.num = ((bounded / step).round() * step).clamp(0.0, max);
}

/// A fraction under 1 is a percent bonus (0.01 is +1%); anything else is flat light.
pub fn is_percent_bonus(v: f64) -> bool {
    v.is_finite() && v.fract() != 0.0 && v.abs() < 1.0
}

fn light_applied(i: &Item) -> f64 {
    if is_geode_mastery(i) {
        i.num.clamp(0.0, 100.0) * 10.0
    } else {
        i.num
    }
}

fn with_lilypad(i: &Item, v: f64, lilypad: bool) -> f64 {
    if lilypad && is_ally(i) {
        v * LILYPAD_LIGHT
    } else {
        v
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightStats {
    pub flat: f64,
    pub bonus_pct: f64,
    pub total: f64,
}

pub fn light_stats(items: &[Item], lilypad: bool) -> LightStats {
    let (mut flat, mut multiplier) = (0.0, 1.0);
    for i in items {
        let base = if i.is_switch() {
            if i.on {
                i.value
            } else {
                0.0
            }
        } else {
            light_applied(i)
        };
        let applied = with_lilypad(i, base, lilypad);
        if is_percent_bonus(i.value) {
            multiplier += applied;
        } else {
            flat += applied;
        }
    }
    LightStats { flat, bonus_pct: ((multiplier - 1.0) * 100.0).max(0.0), total: (flat * multiplier).floor() }
}

/// The number on a light row's badge, and whether it is a percent.
pub fn light_badge(i: &Item, lilypad: bool) -> (String, bool) {
    let shown = if i.is_switch() {
        i.value
    } else if is_geode_mastery(i) {
        light_applied(i)
    } else {
        i.num
    };
    let shown = with_lilypad(i, shown, lilypad);
    if is_percent_bonus(i.value) {
        let pct = shown.abs() * 100.0;
        let text = if pct.fract() == 0.0 { js_num(pct) } else { trim_zeros(&format!("{pct:.2}")) };
        (text, true)
    } else {
        (grouped(shown, 4), false)
    }
}

// --- Saved state -------------------------------------------------------------------------

/// What the web app keeps under `ui_preferences.state_calculators`, so both apps share it.
#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub tab: String,
    pub lilypad: bool,
    pub trove: f64,
    pub geode: f64,
    pub code: String,
    pub template: String,
}

fn key(i: &Item) -> String {
    i.name.clone()
}

fn values(items: &[Item]) -> Value {
    let map: Map<String, Value> = items.iter().map(|i| (key(i), if i.is_switch() { json!(i.on) } else { json!(i.num) })).collect();
    Value::Object(map)
}

pub fn snapshot(s: &Snapshot, mf: &[Item], pr: &[Item], light: &[Item]) -> Value {
    json!({
        "activeTab": s.tab,
        "lilypad": s.lilypad,
        "troveMastery": s.trove,
        "geodeMastery": s.geode,
        "starChartCode": s.code,
        "starChartTemplate": s.template,
        "mfValues": values(mf),
        "prValues": values(pr),
        "lightValues": values(light),
    })
}

/// JavaScript truthiness of a JSON value.
pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// JavaScript's `Number(v)`, with anything not finite read as 0.
fn number(v: &Value) -> f64 {
    let n = match v {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::String(s) if s.trim().is_empty() => 0.0,
        Value::String(s) => s.trim().parse().unwrap_or(f64::NAN),
        Value::Null => 0.0,
        _ => f64::NAN,
    };
    if n.is_finite() {
        n
    } else {
        0.0
    }
}

/// `parseInt(v, 10) || 0` for the mastery fields.
fn parse_int(v: &Value) -> f64 {
    match v {
        Value::Number(n) => int(n.as_f64().unwrap_or(0.0)),
        Value::String(s) => {
            let digits: String = s.trim().chars().enumerate().take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+'))).map(|(_, c)| c).collect();
            digits.parse().unwrap_or(0.0)
        }
        _ => 0.0,
    }
}

fn restore(items: &mut [Item], saved: Option<&Value>, clamp: fn(&mut Item), switch_value: fn(&Value) -> bool) {
    let Some(Value::Object(saved)) = saved else { return };
    for i in items.iter_mut() {
        if let Some(v) = saved.get(&key(i)) {
            if i.is_switch() {
                i.on = switch_value(v);
            } else {
                i.num = number(v);
                clamp(i);
            }
        }
    }
}

/// Applies a saved snapshot the way the web app's `applyStateSnapshot` does.
pub fn restore_snapshot(saved: &Value, s: &mut Snapshot, mf: &mut [Item], pr: &mut [Item], light: &mut [Item]) {
    if !saved.is_object() {
        return;
    }
    if let Some(tab) = saved.get("activeTab").and_then(Value::as_str) {
        s.tab = tab.to_string();
    }
    if let Some(v) = saved.get("troveMastery") {
        s.trove = parse_int(v);
    }
    if let Some(v) = saved.get("geodeMastery") {
        s.geode = parse_int(v);
    }
    if let Some(b) = saved.get("lilypad").and_then(Value::as_bool) {
        s.lilypad = b;
    }
    if let Some(c) = saved.get("starChartCode").and_then(Value::as_str) {
        s.code = c.to_string();
    }
    if let Some(c) = saved.get("starChartTemplate").and_then(Value::as_str) {
        s.template = c.to_string();
    }
    (s.trove, s.geode) = clamp_mastery(s.trove, s.geode);
    restore(mf, saved.get("mfValues"), clamp_mf, truthy);
    restore(pr, saved.get("prValues"), clamp_pr, truthy);
    restore(light, saved.get("lightValues"), clamp_light, truthy);
}

// --- Command -----------------------------------------------------------------------------

pub fn commands() -> Vec<Cmd> {
    vec![Cmd::std("get_calculators", get_calculators)]
}

fn row(i: &Item, number_max: f64, step: f64, badge: String, percent: bool) -> Value {
    let mut row = json!({ "name": i.name, "switch": i.is_switch(), "badge": badge, "percent": percent });
    if i.is_switch() {
        row["on"] = json!(i.on);
        row["multiplier"] = json!(i.kind == Kind::PatronSwitch);
    } else {
        row["num"] = json!(i.num);
        row["min"] = json!(i.bottom());
        row["max"] = json!(if is_geode_mastery(i) { light_slider_max(i) } else { i.top() });
        row["number_max"] = json!(number_max);
        row["step"] = json!(step);
    }
    row
}

/// `get_calculators(state, star_stats)`: every row and total. `state` is the
/// `ui_preferences.state_calculators` snapshot or null for the defaults, and `star_stats` the
/// `stats` of `parse_star_chart_code`.
fn get_calculators(a: &Args) -> anyhow::Result<Value> {
    let saved = a.get(0);
    if !saved.is_null() && !saved.is_object() {
        anyhow::bail!("get_calculators() needs an object or null as its state");
    }
    let (mut mf, mut pr, mut light) = (mf_items(), pr_items(), light_items());
    let mut s = Snapshot { tab: "pr-tab".into(), lilypad: true, trove: 900.0, geode: 100.0, code: String::new(), template: String::new() };
    restore_snapshot(saved, &mut s, &mut mf, &mut pr, &mut light);

    let (mastery_pr, patron) = pr_breakdown(&pr);
    let m = mastery(s.trove, s.geode);
    let found = mf_stats(&mf, star_mf(a.get(1)));
    let lit = light_stats(&light, s.lilypad);
    Ok(Resp::ok(json!({
        "state": snapshot(&s, &mf, &pr, &light),
        "power_rank": {
            "total": pr_total(&pr),
            "mastery": mastery_pr,
            "patron": patron,
            "rows": pr.iter().map(|i| row(i, pr_number_max(i), 1.0, grouped(pr_value(i), 4), false)).collect::<Vec<_>>(),
        },
        "mastery": { "power_rank": m.power_rank, "damage": m.damage, "health": m.health, "light": m.light, "magic_find": m.magic_find },
        "magic_find": {
            "total": found.total,
            "flat": found.flat,
            "bonus": found.bonus,
            "patron": found.patron,
            "star_flat": found.star_flat,
            "star_pct": found.star_pct,
            "rows": mf.iter().map(|i| row(i, i.top(), 1.0, js_num(mf_badge(i)), i.percentage)).collect::<Vec<_>>(),
        },
        "light": {
            "total": lit.total,
            "flat": lit.flat,
            "bonus_pct": lit.bonus_pct,
            "rows": light.iter().map(|i| {
                let (badge, percent) = light_badge(i, s.lilypad);
                row(i, light_number_max(i), light_step(i), badge, percent)
            }).collect::<Vec<_>>(),
        },
    })).into())
}

// --- Formatting --------------------------------------------------------------------------

/// A number as JavaScript prints it: no trailing `.0`.
pub fn js_num(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn trim_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// `toLocaleString` in English: thousands commas, at most `max_fraction` decimals.
pub fn grouped(v: f64, max_fraction: usize) -> String {
    let rounded = format!("{:.*}", max_fraction, v.abs());
    let rounded = trim_zeros(&rounded);
    let (whole, fraction) = rounded.split_once('.').map_or((rounded.as_str(), None), |(w, f)| (w, Some(f)));
    let mut out = String::new();
    for (n, c) in whole.chars().enumerate() {
        if n > 0 && (whole.len() - n) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if let Some(f) = fraction {
        out.push('.');
        out.push_str(f);
    }
    if v < 0.0 && out.chars().any(|c| c != '0' && c != '.' && c != ',') {
        out.insert(0, '-');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(items: &'a mut [Item], name: &str) -> &'a mut Item {
        items.iter_mut().find(|i| i.name == name).unwrap()
    }

    // Expected values were computed by running the functions in web/js/calculators.js
    // under Node with the same inputs.

    #[test]
    fn power_rank_matches_the_web() {
        let mut pr = pr_items();
        assert_eq!(pr_total(&pr), 59727.0);
        assert_eq!(pr_breakdown(&pr), (2900.0, false));
        find(&mut pr, "Trove Mastery").num = 1100.0;
        find(&mut pr, "Geode Mastery").num = 37.0;
        find(&mut pr, "Gems").on = false;
        assert_eq!(pr_total(&pr), 14972.0);
        let m = find(&mut pr, "Trove Mastery");
        m.num = 2500.7;
        clamp_pr(m);
        assert_eq!(m.num, 2000.0);
    }

    #[test]
    fn mastery_matches_the_web() {
        let m = mastery(900.0, 100.0);
        assert_eq!(m.power_rank, 2900.0);
        assert_eq!((m.damage.as_str(), m.health.as_str(), m.light.as_str(), m.magic_find.as_str()), ("+100.0%", "+300.0%", "+1,000", "+400"));
        let m = mastery(333.0, 7.0);
        assert_eq!(m.power_rank, 1367.0);
        assert_eq!((m.damage.as_str(), m.health.as_str(), m.light.as_str(), m.magic_find.as_str()), ("+66.6%", "+199.8%", "+70", "+0"));
        assert_eq!(clamp_mastery(2600.9, -3.0), (2000.0, 0.0));
    }

    #[test]
    fn magic_find_matches_the_web() {
        let mut mf = mf_items();
        let s = mf_stats(&mf, StarMf::default());
        assert_eq!((s.flat, s.bonus, s.patron, s.total), (7715.0, 50.0, 1.0, 11572.0));
        find(&mut mf, "Patron").on = true;
        find(&mut mf, "Dragons").num = 1234.0;
        let s = mf_stats(&mf, StarMf { flat: 120.0, pct: 6.0 });
        assert_eq!((s.flat, s.bonus, s.patron, s.total), (5269.0, 56.0, 2.0, 16439.0));
        let stats = json!({"Magic Find": {"flat": 100, "pct": 0}, "magic_find": {"flat": 20, "pct": 6}, "Light": {"flat": 50, "pct": 0}});
        assert_eq!(star_mf(&stats), StarMf { flat: 120.0, pct: 6.0 });
    }

    #[test]
    fn light_matches_the_web() {
        let mut light = light_items();
        let s = light_stats(&light, true);
        assert_eq!((s.flat, s.total), (14294.0625, 14294.0));
        let s = light_stats(&light, false);
        assert_eq!((s.flat, s.total), (14172.0, 14172.0));
        find(&mut light, "Enlightened Buff").on = true;
        find(&mut light, "Berserker Battler (Empowered Cosmic Gem Ability)").on = true;
        let s = light_stats(&light, true);
        assert_eq!((s.flat, s.total), (15044.0625, 15194.0));
        assert!((s.bonus_pct - 1.0).abs() < 1e-9);
        let ally = find(&mut light, "Ally").clone();
        assert_eq!(light_badge(&ally, true), ("909.5625".to_string(), false));
        let buff = find(&mut light, "Enlightened Buff").clone();
        assert_eq!(light_badge(&buff, true), ("1".to_string(), true));
        let gm = find(&mut light, "Geode Mastery Level");
        gm.num = 133.0;
        assert_eq!(light_badge(gm, true), ("1,000".to_string(), false));
        let rune = find(&mut light, "Rune");
        rune.num = 447.0;
        clamp_light(rune);
        assert_eq!(rune.num, 450.0);
    }

    #[test]
    fn saved_state_round_trips_like_the_web() {
        let (mut mf, mut pr, mut light) = (mf_items(), pr_items(), light_items());
        let mut s = Snapshot { tab: "pr-tab".into(), lilypad: true, trove: 900.0, geode: 100.0, code: String::new(), template: String::new() };
        let saved = json!({"activeTab": "light-tab", "troveMastery": "750abc", "geodeMastery": 300, "lilypad": false,
            "mfValues": {"Dragons": "99999", "Hat": 0, "Patron": "yes"}, "prValues": {"Gems": false}, "lightValues": {"Rune": 13}});
        restore_snapshot(&saved, &mut s, &mut mf, &mut pr, &mut light);
        assert_eq!((s.tab.as_str(), s.trove, s.geode, s.lilypad), ("light-tab", 750.0, 200.0, false));
        assert_eq!(find(&mut mf, "Dragons").num, 3800.0);
        assert!(!find(&mut mf, "Hat").on && find(&mut mf, "Patron").on);
        assert!(!find(&mut pr, "Gems").on);
        assert_eq!(find(&mut light, "Rune").num, 10.0);
        let back = snapshot(&s, &mf, &pr, &light);
        assert_eq!(back["mfValues"]["Dragons"], json!(3800.0));
        assert_eq!(back["activeTab"], json!("light-tab"));
    }

    #[test]
    fn command_answers_with_the_same_numbers() {
        let call = |args| crate::call("get_calculators", args).unwrap().unwrap();
        let named = |rows: &Value, name: &str| rows.as_array().unwrap().iter().find(|r| r["name"] == name).cloned().unwrap();

        let d = call(vec![Value::Null])["data"].clone();
        assert_eq!((&d["power_rank"]["total"], &d["magic_find"]["total"], &d["light"]["total"]), (&json!(59727.0), &json!(11572.0), &json!(14294.0)));
        assert_eq!(d["mastery"]["damage"], "+100.0%");
        assert_eq!(named(&d["magic_find"]["rows"], "Mastery")["badge"], "400");
        assert_eq!(named(&d["light"]["rows"], "Ally")["badge"], "909.5625");
        let geode = named(&d["light"]["rows"], "Geode Mastery Level");
        assert_eq!((&geode["max"], &geode["number_max"]), (&json!(150.0), &json!(200.0)));

        let state = json!({"mfValues": {"Patron": true, "Dragons": 1234}});
        let d = call(vec![state, json!({"Magic Find": {"flat": 120, "pct": 6}})])["data"].clone();
        assert_eq!(d["magic_find"]["total"], 16439.0);
        assert_eq!(d["state"]["mfValues"]["Dragons"], 1234.0);

        assert_eq!(call(vec![json!("nope")])["success"], false);
    }

    #[test]
    fn numbers_print_like_javascript() {
        assert_eq!(grouped(1234567.891, 4), "1,234,567.891");
        assert_eq!(grouped(909.5625, 4), "909.5625");
        assert_eq!(grouped(1000.0, 3), "1,000");
        assert_eq!(js_num(56.0), "56");
        assert_eq!(js_num(2.5), "2.5");
    }
}
