//! Codex rows: each cache file entry read once, off the UI thread, into display text,
//! lowercased search haystacks and CSV cells, as the per-codex web scripts derive them.

use iced::Color;
use serde_json::{Map, Value};

use super::search::locale_cmp;
use crate::i18n::{t, tf, tn};
use crate::ui::icons::Icon;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Data {
    Allies,
    Mounts,
    Mementos,
    Recipes,
    Items,
    Fish,
    Badges,
    Styles,
}

impl Data {
    pub const ALL: [Data; 8] = [Data::Allies, Data::Mounts, Data::Mementos, Data::Recipes, Data::Items, Data::Fish, Data::Badges, Data::Styles];

    pub fn index(self) -> usize {
        Data::ALL.iter().position(|d| *d == self).unwrap_or(0)
    }

    pub fn endpoint(self) -> &'static str {
        match self {
            Data::Allies => "get_allies_data",
            Data::Mounts => "get_mounts_data",
            Data::Mementos => "get_mementos_data",
            Data::Recipes => "get_recipes_data",
            Data::Items => "get_items_data",
            Data::Fish => "get_fish_data",
            Data::Badges => "get_badges_data",
            Data::Styles => "get_styles_data",
        }
    }

    pub fn clear_endpoint(self) -> &'static str {
        match self {
            Data::Allies => "clear_allies_cache",
            Data::Mounts => "clear_mounts_cache",
            Data::Mementos => "clear_mementos_cache",
            Data::Recipes => "clear_recipes_cache",
            Data::Items => "clear_items_cache",
            Data::Fish => "clear_fish_cache",
            Data::Badges => "clear_badges_cache",
            Data::Styles => "clear_styles_cache",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            Data::Allies => "ally",
            Data::Mounts => "mount",
            Data::Mementos => "memento",
            Data::Recipes => "recipe",
            Data::Items => "item",
            Data::Fish => "fish",
            Data::Badges => "badge",
            Data::Styles => "style",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Codex {
    Allies,
    Mounts,
    Dragons,
    Mementos,
    Recipes,
    Items,
    Fish,
    Badges,
    Styles,
}

impl Codex {
    pub const ALL: [Codex; 9] = [Codex::Allies, Codex::Mounts, Codex::Dragons, Codex::Mementos, Codex::Recipes, Codex::Items, Codex::Fish, Codex::Badges, Codex::Styles];

    pub fn index(self) -> usize {
        Codex::ALL.iter().position(|c| *c == self).unwrap_or(0)
    }

    pub fn key(self) -> &'static str {
        match self {
            Codex::Allies => "allies",
            Codex::Mounts => "mounts",
            Codex::Dragons => "dragons",
            Codex::Mementos => "mementos",
            Codex::Recipes => "recipes",
            Codex::Items => "items",
            Codex::Fish => "fish",
            Codex::Badges => "badges",
            Codex::Styles => "styles",
        }
    }

    pub fn glyph(self) -> crate::ui::icons::Icon {
        use crate::ui::icons::Icon;
        match self {
            Codex::Allies => Icon::Paw,
            Codex::Mounts => Icon::Horse,
            Codex::Dragons => Icon::Dragon,
            Codex::Mementos => Icon::Scroll,
            Codex::Recipes => Icon::Book,
            Codex::Items => Icon::Box,
            Codex::Fish => Icon::Fish,
            Codex::Badges => Icon::Shield,
            Codex::Styles => Icon::Shirt,
        }
    }

    pub fn from_key(key: &str) -> Option<Codex> {
        Codex::ALL.iter().copied().find(|c| c.key() == key)
    }

    pub fn data(self) -> Data {
        match self {
            Codex::Allies => Data::Allies,
            Codex::Mounts | Codex::Dragons => Data::Mounts,
            Codex::Mementos => Data::Mementos,
            Codex::Recipes => Data::Recipes,
            Codex::Items => Data::Items,
            Codex::Fish => Data::Fish,
            Codex::Badges => Data::Badges,
            Codex::Styles => Data::Styles,
        }
    }
}

/// A colour with a meaning; `Fixed` is game data (rarity, tier, the Geode track).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Hue {
    #[default]
    Muted,
    Accent,
    Warning,
    Success,
    Danger,
    Fixed(Color),
}

pub const GEODE: Color = Color::from_rgb(0.0, 0xbc as f32 / 255.0, 0xd4 as f32 / 255.0);

const fn rgb(v: u32) -> Color {
    Color::from_rgb((((v >> 16) & 0xff) as f32) / 255.0, (((v >> 8) & 0xff) as f32) / 255.0, ((v & 0xff) as f32) / 255.0)
}

const RARITY_ORDER: [&str; 6] = ["Common", "Uncommon", "Rare", "Epic", "Legendary", "Relic"];
const RARITY_COLORS: [u32; 6] = [0xb0bec5, 0x7ed957, 0x5ec6ff, 0xb066ff, 0xffd54f, 0xff8a65];
const TIER_ORDER: [&str; 7] = ["Bronze", "Silver", "Gold", "Platinum", "Diamond", "Obsidian", "Trovium"];
const TIER_COLORS: [u32; 7] = [0xcd7f32, 0xc0c0c0, 0xffd54f, 0xe5e4e2, 0xb9f2ff, 0x7a4dff, 0xff8a65];

#[derive(Debug, Clone, Default)]
pub struct Kicker {
    pub icon: Option<Icon>,
    pub hue: Hue,
    pub text: String,
    pub faded: bool,
}

#[derive(Debug, Clone)]
pub enum Line {
    Heading(String),
    /// A stat line; bold when the stats filter holds `key` or its translation.
    Stat { text: String, key: String, key_t: String },
    /// An ability; bold when the ability filter is exactly `key`.
    Ability { text: String, key: String },
}

#[derive(Debug, Clone, Default)]
pub struct Chip {
    pub count: Option<String>,
    pub text: String,
    pub secondary: bool,
    pub highlight: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Foot {
    pub icon: Option<Icon>,
    pub hue: Hue,
    pub text: String,
    pub tip: String,
    pub faded: bool,
}

#[derive(Debug, Clone)]
pub struct Meta {
    pub label: String,
    pub value: String,
    pub hue: Hue,
}

#[derive(Debug, Clone, Default)]
pub struct Row {
    pub name: String,
    /// The raw name, case-folded, for the A to Z sort.
    pub sort: String,
    pub kicker: Kicker,
    pub designer: String,
    pub makes: String,
    pub image: Option<String>,
    pub desc: String,
    pub path: String,
    pub link: String,
    pub meta: Option<Meta>,
    pub lines: Vec<Line>,
    pub chips: Vec<Chip>,
    pub foot: Vec<Foot>,
    /// Lowercased text per search operator; lists are joined with `\u{1}` so a value matches one entry.
    pub ops: Vec<(&'static str, String)>,
    /// The general haystack: one string, or `\u{1}`-joined fields where any one may match.
    pub general: String,
    pub facets: [String; 2],
    pub stats: Vec<(String, f64, bool)>,
    pub abilities: Vec<String>,
    pub group: String,
    pub presort: [String; 2],
    pub rank: u8,
    pub mastery: i64,
    /// Left out of this codex's own tab (unknown or unreleased categories).
    pub hidden: bool,
    pub dragon: bool,
    pub csv: Vec<String>,
}

impl Row {
    pub fn op(&self, key: &str) -> &str {
        self.ops.iter().find(|(k, _)| *k == key).map_or("", |(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, Default)]
pub struct Options {
    /// `(shown text, value)` per select filter.
    pub facets: [Vec<(String, String)>; 2],
    /// `(stat key, shown text)`, A to Z by the shown text.
    pub stats: Vec<(String, String)>,
    /// `(shown text, ability key)`, led by "All Abilities".
    pub abilities: Vec<(String, String)>,
}

// --- Value helpers -------------------------------------------------------------------------

fn st(v: &Value, k: &str) -> String {
    match v.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(Value::Number(n)) => js_num(n.as_f64().unwrap_or(0.0)),
        Some(other) => other.to_string(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn num(v: Option<&Value>) -> Option<f64> {
    v.and_then(Value::as_f64)
}

fn list<'v>(v: &'v Value, k: &str) -> &'v [Value] {
    v.get(k).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `t` on trimmed text; empty stays empty.
pub fn tr(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() {
        String::new()
    } else {
        t(s)
    }
}

fn or<'s>(a: &'s str, b: &'s str) -> &'s str {
    if a.is_empty() {
        b
    } else {
        a
    }
}

/// JavaScript's `String(number)` for the values codex files hold.
pub fn js_num(v: f64) -> String {
    if v == 0.0 {
        return "0".into();
    }
    if v.fract() == 0.0 && v.abs() < 1e21 {
        return format!("{}", v as i128);
    }
    format!("{v}")
}

/// `Number.toLocaleString()` in English: thousands grouped, every fraction digit kept.
pub fn grouped(v: f64) -> String {
    let s = js_num(v);
    let (int, frac) = match s.split_once('.') {
        Some((a, b)) => (a.to_string(), Some(b.to_string())),
        None => (s.clone(), None),
    };
    let (neg, digits) = match int.strip_prefix('-') {
        Some(d) => (true, d.to_string()),
        None => (false, int),
    };
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    let mut res = if neg { format!("-{out}") } else { out };
    if let Some(f) = frac {
        res.push('.');
        res.push_str(&f);
    }
    res
}

/// `parseInt` on a string field.
pub fn js_int(s: &str) -> Option<i64> {
    let s = s.trim_start();
    let (neg, rest) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.strip_prefix('+').unwrap_or(s)),
    };
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    let n: i64 = digits.parse().ok()?;
    Some(if neg { -n } else { n })
}

/// `normalizeCatalogImageId`; the shared kit also drops leading slashes.
pub fn catalog_id(value: &str, kit: bool) -> String {
    let mut s = value.to_string();
    if s.len() >= 10 && s.is_char_boundary(s.len() - 10) && s[s.len() - 10..].eq_ignore_ascii_case(".blueprint") {
        s.truncate(s.len() - 10);
    }
    let s = s.replace('\\', "/");
    let s = s.trim_start_matches('$');
    let s = if kit { s.trim_start_matches('/') } else { s };
    let s = s.trim_start_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '/'));
    s.trim().to_lowercase()
}

/// The Trovesaurus catalog picture for an id; `None` when the id is empty, where the web
/// would request `catalog/.png`.
pub fn catalog(value: &str, kit: bool) -> Option<String> {
    let id = catalog_id(value, kit);
    (!id.is_empty()).then(|| format!("https://trovesaurus.com/data/catalog/{id}.png"))
}

fn join(parts: &[String]) -> String {
    parts.join("\u{1}")
}

/// `CodexExport.joinList`.
pub fn join_list(values: &[String]) -> String {
    values.iter().map(|v| v.trim()).filter(|v| !v.is_empty()).collect::<Vec<_>>().join(" | ")
}

fn yes_no(b: bool) -> String {
    t(if b { "common.yes" } else { "common.no" })
}

/// `CodexExport.statsText`.
fn stats_text(stats: &[Value]) -> String {
    let parts: Vec<String> = stats
        .iter()
        .map(|stat| {
            if !stat.is_object() {
                return match stat {
                    Value::String(s) => s.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
            }
            let name = st(stat, "name").trim().to_string();
            let display = if truthy(stat.get("display_value")) { st(stat, "display_value").trim().to_string() } else { String::new() };
            if !name.is_empty() && !display.is_empty() {
                return format!("{name}: {display}");
            }
            if let (false, Some(v)) = (name.is_empty(), num(stat.get("value"))) {
                return format!("{name}: {}{}", js_num(v), if truthy(stat.get("is_percent")) { "%" } else { "" });
            }
            let text = if truthy(stat.get("text")) { st(stat, "text") } else { name };
            text.trim().to_string()
        })
        .collect();
    join_list(&parts)
}

fn foot(icon: Option<Icon>, hue: Hue, text: String) -> Foot {
    Foot { icon, hue, text, ..Default::default() }
}

fn mastery_foot(mastery: &str) -> Option<Foot> {
    let v = js_int(mastery).filter(|v| *v > 0)?;
    Some(foot(Some(Icon::Crown), Hue::Warning, tf("common.mastery_val", &[("val", &v.to_string())])))
}

// --- Stats (allies, mounts) -----------------------------------------------------------------

/// `formatStatValue`; mounts store percentages as fractions.
fn stat_value(stat: &Value, fraction: bool) -> String {
    for k in ["value_display", "display"] {
        if let Some(s) = stat.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
            return s.to_string();
        }
    }
    let Some(v) = num(stat.get("value")).filter(|v| v.is_finite()) else { return String::new() };
    if truthy(stat.get("is_percent")) {
        tf("common.value", &[("value", &grouped(if fraction { v * 100.0 } else { v }))])
    } else {
        grouped(v)
    }
}

/// `buildTranslatedStatLine`.
fn stat_line(stat: &Value, name_key: &str, fraction: bool) -> String {
    let name = tr(name_key);
    let value = stat_value(stat, fraction);
    if !value.is_empty() && !name.is_empty() {
        return tf("common.value_stat", &[("value", &value), ("stat", &name)]);
    }
    if value.is_empty() {
        name
    } else {
        value
    }
}

fn mount_stat_key(stat: &Value) -> String {
    let label = st(stat, "label");
    or(&label, &st(stat, "name")).trim().to_string()
}

/// `resolveStatHeading` for one numeric mount stat.
fn mount_heading(stat: &Value) -> String {
    let stat_name = [st(stat, "stat"), st(stat, "name"), st(stat, "label")].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    let value = match stat.get("display_value") {
        Some(Value::Null) | None => num(stat.get("value")),
        Some(Value::Number(n)) => n.as_f64(),
        Some(Value::String(s)) => s.trim().parse::<f64>().ok(),
        Some(_) => None,
    };
    let component = st(stat, "component_type");
    if component == "Wings" || stat_name == "Glide" {
        return t("common.flight");
    }
    if component == "Boat/Ship" || matches!(stat_name.as_str(), "Acceleration" | "Turning Rate" | "TurningRate") {
        return t("common.water");
    }
    if matches!(stat_name.as_str(), "MovementSpeed" | "Movement Speed") {
        let mag = value.is_some_and(|v| (v - 25.0).abs() < 0.0001);
        return t(if mag { "common.mag_rider" } else { "common.ground" });
    }
    match component.as_str() {
        "Stat Stats" => t("common.permanent_stat_increases"),
        "Mag Rider" => t("common.mag_rider"),
        "Mount" => t("common.ground"),
        "Wings" => t("common.flight"),
        "Boat/Ship" => t("common.water"),
        _ => String::new(),
    }
}

// --- Ingest ---------------------------------------------------------------------------------

/// Reads one codex cache file into rows and the filter choices built from them.
pub fn ingest(data: Data, value: Value) -> Result<(Vec<Row>, Options), String> {
    let Value::Object(map) = value else { return Err(format!("The {} cache file does not hold an object of entries.", data.singular())) };
    let mut rows = Vec::with_capacity(map.len());
    for (key, entry) in &map {
        if !entry.is_object() {
            return Err(format!("The {} entry {key} is not an object.", data.singular()));
        }
        rows.push(match data {
            Data::Allies => ally(key, entry),
            Data::Mounts => mount(key, entry),
            Data::Mementos => memento(key, entry),
            Data::Recipes => recipe(key, entry),
            Data::Items => item(key, entry),
            Data::Fish => fish(key, entry),
            Data::Badges => badge(key, entry),
            Data::Styles => style(key, entry),
        });
    }
    let options = options(data, &map, &rows);
    Ok((rows, options))
}

fn sorted_unique(values: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for v in values.filter(|v| !v.is_empty()) {
        if !seen.contains(&v) {
            seen.push(v);
        }
    }
    seen.sort();
    seen
}

fn rank_of(order: &[&str], v: &str) -> u8 {
    order.iter().position(|o| *o == v).map_or(99, |p| p as u8 + 1)
}

fn choices(all: &str, values: Vec<String>, tail: Option<(&str, &str)>) -> Vec<(String, String)> {
    let mut out = vec![(t(all), "All".to_string())];
    out.extend(values.into_iter().map(|v| (tr(&v), v)));
    if let Some((text, value)) = tail {
        out.push((t(text), value.to_string()));
    }
    out
}

fn options(data: Data, map: &Map<String, Value>, rows: &[Row]) -> Options {
    let field = |k: &str| sorted_unique(map.values().map(|v| st(v, k)));
    let mut o = Options::default();
    match data {
        Data::Allies | Data::Mounts | Data::Mementos | Data::Recipes | Data::Items => o.facets[0] = choices("All Categories", field("category"), None),
        Data::Fish => {
            o.facets[0] = choices("All Sources", field("source"), None);
            let mut r = field("rarity");
            r.sort_by_key(|v| rank_of(&RARITY_ORDER, v));
            o.facets[1] = choices("All Rarities", r, None);
        }
        Data::Badges => {
            let mut tiers = field("tier");
            tiers.sort_by_key(|v| rank_of(&TIER_ORDER, v));
            o.facets[0] = choices("All Tiers", tiers, Some(("(no tier)", "(none)")));
            o.facets[1] = choices("All Categories", field("in_game_category"), Some(("(uncategorized)", "(uncategorized)")));
        }
        Data::Styles => {
            o.facets[0] = choices("All Families", field("family"), Some(("(no family)", "(none)")));
            o.facets[1] = vec![(t("All Mastery"), "All".into()), (t("Has mastery"), "has".into()), (t("Review-only"), "review".into())];
        }
    }
    if matches!(data, Data::Allies | Data::Mounts) {
        let mut keys: Vec<String> = Vec::new();
        for v in map.values() {
            for stat in list(v, "stats") {
                let k = if data == Data::Allies { st(stat, "name") } else { or(&st(stat, "label"), &st(stat, "name")).to_string() };
                if !k.is_empty() && !keys.contains(&k) {
                    keys.push(k);
                }
            }
        }
        o.stats = keys.into_iter().map(|k| (k.clone(), t(&k))).collect();
        o.stats.sort_by(|a, b| locale_cmp(&a.1, &b.1));
    }
    if data == Data::Allies {
        let mut abilities: Vec<String> = Vec::new();
        for r in rows {
            for a in &r.abilities {
                if !abilities.contains(a) {
                    abilities.push(a.clone());
                }
            }
        }
        let mut list: Vec<(String, String)> = abilities.into_iter().map(|a| (t(&a), a)).collect();
        list.sort_by(|a, b| locale_cmp(&a.0, &b.0));
        o.abilities = vec![(t("allies.all_abilities"), String::new())];
        o.abilities.extend(list);
    }
    o
}

fn ally(key: &str, v: &Value) -> Row {
    let (name, desc, category, designer) = (st(v, "name"), st(v, "desc"), st(v, "category"), st(v, "designer"));
    let stats = list(v, "stats");
    let raw: Vec<&Value> = stats
        .iter()
        .filter(|s| s.is_object() && (s.get("text").and_then(Value::as_str).is_some_and(|t| !t.is_empty()) || (num(s.get("value")).is_some() && truthy(s.get("name")))))
        .collect();
    let mut lines = Vec::new();
    let mut stat_text = Vec::new();
    for s in &raw {
        let key = st(s, "name").trim().to_string();
        let built = stat_line(s, &key, false);
        let text = if num(s.get("value")).is_some() { built.clone() } else { st(s, "text") };
        stat_text.push(built.to_lowercase());
        lines.push(Line::Stat { text, key_t: tr(&key), key });
    }
    let parsed = stats
        .iter()
        .filter(|s| !st(s, "name").is_empty())
        .map(|s| (st(s, "name"), num(s.get("value")).unwrap_or_else(|| st(s, "value").trim().parse().unwrap_or(f64::NAN)), truthy(s.get("is_percent"))))
        .collect();
    let abilities: Vec<String> = list(v, "abilities").iter().filter(|a| truthy(Some(a))).map(|a| a.as_str().map_or_else(|| a.to_string(), str::to_string)).collect();
    lines.extend(abilities.iter().map(|a| Line::Ability { text: tr(a), key: a.clone() }));
    let explicit = st(v, "image");
    let image = if explicit.starts_with("http") { Some(explicit.clone()) } else { catalog(or(&st(v, "blueprint"), &explicit), false) };
    let (name_t, desc_t, cat_t) = (tr(&name), tr(&desc), tr(&category));
    let abilities_l: Vec<String> = abilities.iter().map(|a| tr(a).to_lowercase()).collect();
    let mut general = vec![name_t.to_lowercase(), designer.to_lowercase(), desc_t.to_lowercase(), cat_t.to_lowercase()];
    general.extend(abilities_l.iter().cloned());
    general.extend(stat_text);
    let (mastery, geode, pr) = (st(v, "mastery"), st(v, "mastery_geode"), st(v, "powerrank"));
    let mut foot_list = Vec::new();
    if !mastery.is_empty() || !geode.is_empty() || !pr.is_empty() {
        if !pr.is_empty() {
            if let Some(p) = js_int(&pr) {
                foot_list.push(foot(Some(Icon::Burst), Hue::Warning, tf("allies.power_rank_val", &[("val", &p.to_string())])));
            }
        }
        foot_list.extend(mastery_foot(&mastery));
        if let Some(g) = js_int(&geode).filter(|g| *g > 0) {
            foot_list.push(foot(Some(Icon::Gem), Hue::Fixed(GEODE), tf("allies.geode_mastery_val", &[("val", &g.to_string())])));
        }
    }
    let ability_names: Vec<String> = abilities.iter().map(|a| t(a)).collect();
    let csv = vec![
        tr(&name),
        tr(or(&category, "Unknown")),
        tr(&desc),
        or(&mastery, "0").to_string(),
        or(&geode, "0").to_string(),
        pr.clone(),
        stats_text(&raw.iter().map(|s| (*s).clone()).collect::<Vec<_>>()),
        join_list(&ability_names),
        designer.clone(),
        st(v, "filename"),
        st(v, "blueprint"),
        key.to_string(),
    ];
    let cat_or = or(&category, "Unknown").to_string();
    Row {
        sort: name.to_lowercase(),
        kicker: Kicker { text: tr(&cat_or), ..Default::default() },
        image,
        desc: format!("\"{desc_t}\""),
        lines,
        foot: foot_list,
        ops: vec![
            ("author", designer.to_lowercase()),
            ("name", name_t.to_lowercase()),
            ("ability", join(&abilities_l)),
            ("desc", desc_t.to_lowercase()),
            ("category", cat_t.to_lowercase()),
        ],
        general: join(&general),
        facets: [category.clone(), String::new()],
        stats: parsed,
        abilities,
        hidden: matches!(cat_or.as_str(), "Unknown" | "InProgress"),
        csv,
        name: name_t,
        designer,
        ..Default::default()
    }
}

fn mount(key: &str, v: &Value) -> Row {
    let (name, desc, category, designer) = (st(v, "name"), st(v, "desc"), st(v, "category"), st(v, "designer"));
    let stats = list(v, "stats");
    let kept: Vec<&Value> = stats
        .iter()
        .filter(|s| s.is_object() && (((s.get("label").is_some_and(Value::is_string) || s.get("name").is_some_and(Value::is_string)) && num(s.get("value")).is_some()) || s.get("text").is_some_and(Value::is_string)))
        .collect();
    let mut lines = Vec::new();
    let mut grouped_raw: Vec<Value> = Vec::new();
    let mut stat_text = Vec::new();
    let mut last = String::new();
    for s in &kept {
        let numeric = num(s.get("value")).is_some();
        if numeric {
            let heading = mount_heading(s);
            if !heading.is_empty() && heading != last {
                let text = tf("common.heading", &[("heading", &heading)]);
                grouped_raw.push(serde_json::json!({ "heading": heading, "text": text, "isHeading": true }));
                lines.push(Line::Heading(text));
                last = heading;
            }
        }
        let key = mount_stat_key(s);
        let built = stat_line(s, &key, true);
        stat_text.push(built.to_lowercase());
        let text = if numeric { built } else { st(s, "text") };
        lines.push(Line::Stat { text, key_t: tr(&key), key });
        grouped_raw.push((*s).clone());
    }
    let parsed = stats
        .iter()
        .filter_map(|s| {
            let k = or(&st(s, "label"), &st(s, "name")).to_string();
            (!k.is_empty()).then(|| (k, num(s.get("value")).unwrap_or_else(|| st(s, "value").trim().parse().unwrap_or(f64::NAN)), truthy(s.get("is_percent"))))
        })
        .collect();
    let explicit = st(v, "image");
    let image = if explicit.starts_with("http") { Some(explicit.clone()) } else { catalog(or(&st(v, "blueprint"), &explicit), false) };
    let (name_t, desc_t, cat_t) = (tr(&name), tr(&desc), tr(&category));
    let mut general = vec![name_t.to_lowercase(), designer.to_lowercase(), desc_t.to_lowercase(), cat_t.to_lowercase()];
    general.extend(stat_text);
    let mastery = st(v, "mastery");
    let movement: Vec<String> = v.get("movement_flags").and_then(Value::as_object).map(|m| m.iter().filter(|(_, f)| truthy(Some(f))).map(|(k, _)| k.clone()).collect()).unwrap_or_default();
    let cat_or = or(&category, "Unknown").to_string();
    let csv = vec![
        tr(&name),
        tr(&cat_or),
        tr(&desc),
        or(&mastery, "0").to_string(),
        stats_text(&grouped_raw),
        join_list(&movement),
        designer.clone(),
        st(v, "filename"),
        st(v, "blueprint"),
        key.to_string(),
    ];
    Row {
        sort: name.to_lowercase(),
        kicker: Kicker { text: tr(&cat_or), ..Default::default() },
        image,
        desc: format!("\"{desc_t}\""),
        lines,
        foot: mastery_foot(&mastery).into_iter().collect(),
        ops: vec![("author", designer.to_lowercase()), ("name", name_t.to_lowercase()), ("desc", desc_t.to_lowercase()), ("category", cat_t.to_lowercase())],
        general: join(&general),
        facets: [category.clone(), String::new()],
        stats: parsed,
        hidden: matches!(cat_or.as_str(), "Unknown" | "InProgress" | "READY_FOR_GAME"),
        dragon: category.to_lowercase().contains("dragon"),
        csv,
        name: name_t,
        designer,
        ..Default::default()
    }
}

fn memento(key: &str, v: &Value) -> Row {
    let (name, category, designer, label, source) = (st(v, "name"), st(v, "category"), st(v, "designer"), st(v, "source_label"), st(v, "source_name"));
    let fallback = key.rsplit('/').next().unwrap_or(key).replace('_', " ");
    let context = !label.is_empty() && !source.is_empty();
    let display = if context {
        or(&name, &fallback).to_string()
    } else {
        let stripped = strip_memento(&name);
        or(&stripped, &fallback).to_string()
    };
    let name_or = or(&name, &fallback).to_string();
    let cat_or = or(&category, "Unknown").to_string();
    let blueprint = st(v, "blueprint");
    let mastery = st(v, "mastery");
    let meta = context.then(|| Meta {
        label: tr(&label),
        value: tr(&source),
        hue: match label.to_lowercase().as_str() {
            "biome" => Hue::Warning,
            "boss" => Hue::Danger,
            "creature" => Hue::Success,
            _ => Hue::Muted,
        },
    });
    let (n, s, c, d) = (name_or.to_lowercase(), source.to_lowercase(), category.to_lowercase(), designer.to_lowercase());
    let csv = vec![
        tr(&display),
        tr(&category),
        tr(&st(v, "desc")),
        or(&mastery, "0").to_string(),
        tr(&label),
        tr(&source),
        tr(&st(v, "biome_name")),
        designer.clone(),
        st(v, "filename"),
        blueprint.clone(),
        key.to_string(),
    ];
    Row {
        name: tr(&display),
        sort: n.clone(),
        kicker: Kicker { text: tr(&cat_or), ..Default::default() },
        designer: if designer != "Trove Team" { designer.clone() } else { String::new() },
        image: if blueprint.is_empty() { None } else { catalog(&blueprint, true) },
        meta,
        foot: mastery_foot(&mastery).into_iter().collect(),
        general: join(&[n.clone(), s.clone(), c.clone(), d.clone()]),
        ops: vec![("author", d), ("name", n), ("category", c), ("source", s)],
        facets: [category.clone(), String::new()],
        hidden: matches!(cat_or.as_str(), "Unknown" | "InProgress" | "ReadyForGame" | "Hidden") || source.trim().is_empty(),
        csv,
        ..Default::default()
    }
}

fn strip_memento(name: &str) -> String {
    let s = name.trim_start();
    if s.len() >= 8 && s.is_char_boundary(8) && s[..8].eq_ignore_ascii_case("memento:") {
        s[8..].trim().to_string()
    } else {
        name.trim().to_string()
    }
}

fn pretty_path(v: &str) -> String {
    v.replace('\\', "/").trim_start_matches('/').trim().to_string()
}

fn recipe(key: &str, v: &Value) -> Row {
    let (name, category) = (st(v, "name"), st(v, "category"));
    let output_path = pretty_path(&st(v, "output_path"));
    let amount = if truthy(v.get("output_amount")) { num(v.get("output_amount")).unwrap_or_else(|| st(v, "output_amount").parse().unwrap_or(f64::NAN)) } else { 1.0 };
    let unlocks = if truthy(v.get("unlock_count")) { num(v.get("unlock_count")).unwrap_or(0.0) } else { 0.0 };
    let output = if output_path.is_empty() { pretty_path(or(&st(v, "filename"), key)) } else { output_path.clone() };
    let ingredients = list(v, "ingredients");
    let requirements: Vec<String> = list(v, "requirements").iter().map(|r| r.as_str().map_or_else(|| r.to_string(), str::to_string)).collect();
    let ingredient_l: Vec<String> = ingredients.iter().map(|i| format!("{} {}", st(i, "name"), st(i, "path")).to_lowercase()).collect();
    let (n, c, o) = (name.to_lowercase(), category.to_lowercase(), output.to_lowercase());
    let ing = ingredient_l.join(" ");
    let req = requirements.join(" ").to_lowercase();
    let mut chips: Vec<Chip> = ingredients.iter().map(|i| Chip { count: Some(st(i, "amount")), text: tr(&st(i, "name")), highlight: true, ..Default::default() }).collect();
    chips.extend(requirements.iter().map(|r| Chip { text: tr(r), secondary: true, highlight: true, ..Default::default() }));
    let lootbox = truthy(v.get("lootbox"));
    let decay = truthy(v.get("decay"));
    let mut foot_list = Vec::new();
    if lootbox {
        foot_list.push(foot(Some(Icon::Cubes), Hue::Warning, t("recipes.lootbox_output")));
    }
    if decay {
        foot_list.push(foot(None, Hue::Warning, t("recipes.decay_output")));
    }
    if unlocks != 0.0 {
        foot_list.push(foot(None, Hue::Accent, tn("common.unlocks_count", unlocks as i64, &[])));
    }
    let mastery = if truthy(v.get("mastery")) { st(v, "mastery") } else { "0".into() };
    let csv = vec![
        tr(&name),
        tr(&category),
        tr(&st(v, "desc")),
        or(&output, &output_path).to_string(),
        js_num(amount),
        join_list(&ingredients.iter().map(|i| format!("{}x {}", or(&st(i, "amount"), "1"), tr(or(&st(i, "name"), &st(i, "path"))))).collect::<Vec<_>>()),
        join_list(&requirements.iter().map(|r| tr(r)).collect::<Vec<_>>()),
        mastery,
        yes_no(lootbox),
        yes_no(decay),
        js_num(unlocks),
        st(v, "designer"),
        st(v, "filename"),
        st(v, "blueprint"),
        key.to_string(),
    ];
    Row {
        name: tr(&name),
        sort: n.clone(),
        kicker: Kicker { text: tr(or(&category, "Recipe")), ..Default::default() },
        makes: if amount > 1.0 { tn("recipes.makes_count", amount as i64, &[]) } else { String::new() },
        image: catalog(or(&st(v, "blueprint"), &output_path), true),
        desc: output.clone(),
        chips,
        foot: foot_list,
        general: format!("{n} {c} {o} {ing} {req}"),
        ops: vec![("name", n), ("category", c), ("ingredient", ing), ("output", o)],
        facets: [category.clone(), String::new()],
        csv,
        ..Default::default()
    }
}

/// `prettyNameFromPath`: the last path segment in title case.
pub fn pretty_name(value: &str) -> String {
    let mut normalized = value.replace('\\', "/");
    if normalized.len() >= 7 && normalized.is_char_boundary(normalized.len() - 7) && normalized[normalized.len() - 7..].eq_ignore_ascii_case(".binfab") {
        normalized.truncate(normalized.len() - 7);
    }
    let normalized = normalized.trim();
    let tail = normalized.split('/').filter(|s| !s.is_empty()).last().unwrap_or(normalized);
    let mut spaced = String::new();
    let mut gap = false;
    for c in tail.chars() {
        if c == '_' || c == '-' {
            gap = true;
            continue;
        }
        if gap {
            spaced.push(' ');
            gap = false;
        }
        spaced.push(c);
    }
    if gap {
        spaced.push(' ');
    }
    let mut out = String::new();
    let mut prev_word = false;
    for c in spaced.trim().chars() {
        let word = c.is_ascii_alphanumeric() || c == '_';
        out.push(if word && !prev_word { c.to_ascii_uppercase() } else { c });
        prev_word = word;
    }
    out
}

fn item(key: &str, v: &Value) -> Row {
    let (name, category, tradability) = (st(v, "name"), st(v, "category"), st(v, "tradability"));
    let unlocks: Vec<(String, String)> = list(v, "unlocks")
        .iter()
        .filter_map(|u| {
            let (path, name) = if u.is_object() && !u.is_array() {
                let path = [st(u, "path"), st(u, "filename"), st(u, "id")].into_iter().find(|s| !s.is_empty()).unwrap_or_default().trim().to_string();
                let name = st(u, "name").trim().to_string();
                (path.clone(), if name.is_empty() { pretty_name(&path) } else { name })
            } else {
                let path = u.as_str().map_or_else(|| if u.is_null() { String::new() } else { u.to_string() }, str::to_string).trim().to_string();
                (path.clone(), pretty_name(&path))
            };
            (!path.is_empty()).then_some((path, name))
        })
        .collect();
    let (n, c, p, d) = (name.to_lowercase(), category.to_lowercase(), st(v, "filename").to_lowercase(), st(v, "desc").to_lowercase());
    let u = unlocks.iter().map(|(path, name)| format!("{name} {path}")).collect::<Vec<_>>().join(" ").to_lowercase();
    let mut chips: Vec<Chip> = unlocks.iter().take(6).map(|(path, name)| Chip { text: tr(or(name, path)), secondary: true, highlight: true, ..Default::default() }).collect();
    if unlocks.len() > 6 {
        chips.push(Chip { text: tn("items.count_more", (unlocks.len() - 6) as i64, &[]), secondary: true, ..Default::default() });
    }
    let lootbox = truthy(v.get("lootbox"));
    let decay = truthy(v.get("decay"));
    let mut foot_list = Vec::new();
    if !tradability.is_empty() {
        let ok = tradability == "Tradable";
        foot_list.push(foot(Some(if ok { Icon::Check } else { Icon::Close }), if ok { Hue::Success } else { Hue::Muted }, tr(&tradability)));
    }
    if lootbox {
        foot_list.push(foot(Some(Icon::Cubes), Hue::Warning, t("items.lootbox")));
    }
    if decay {
        foot_list.push(foot(None, Hue::Warning, t("items.decay")));
    }
    if !unlocks.is_empty() {
        foot_list.push(foot(None, Hue::Accent, tn("common.unlocks_count", unlocks.len() as i64, &[])));
    }
    let csv = vec![
        tr(&name),
        tr(or(&category, "Item")),
        tr(&st(v, "desc")),
        tr(&tradability),
        yes_no(lootbox),
        yes_no(decay),
        unlocks.len().to_string(),
        join_list(&unlocks.iter().map(|(path, name)| or(name, path).to_string()).collect::<Vec<_>>()),
        st(v, "designer"),
        st(v, "filename"),
        st(v, "blueprint"),
        key.to_string(),
    ];
    Row {
        name: tr(&name),
        sort: n.clone(),
        kicker: Kicker { text: tr(or(&category, "Item")), ..Default::default() },
        image: catalog(or(or(&st(v, "blueprint"), &st(v, "filename")), key), true),
        desc: tr(&st(v, "desc")),
        path: st(v, "filename"),
        chips,
        foot: foot_list,
        general: format!("{n} {c} {p} {d} {u}"),
        ops: vec![("name", n), ("category", c), ("unlock", u), ("path", p)],
        facets: [category.clone(), String::new()],
        csv,
        ..Default::default()
    }
}

fn fish(key: &str, v: &Value) -> Row {
    let (name, source, rarity, path, desc) = (st(v, "name"), st(v, "source"), st(v, "rarity"), st(v, "filename"), st(v, "desc"));
    let (n, s, r, p, d) = (name.to_lowercase(), source.to_lowercase(), rarity.to_lowercase(), path.to_lowercase(), desc.to_lowercase());
    let hue = RARITY_ORDER.iter().position(|o| *o == rarity).map_or(Hue::Muted, |i| Hue::Fixed(rgb(RARITY_COLORS[i])));
    let (min, max) = (num(v.get("weight_min")), num(v.get("weight_max")));
    let trophies: Vec<String> = v.get("trophies").and_then(Value::as_object).map(|m| m.keys().cloned().collect()).unwrap_or_default();
    let tradable = v.get("tradable").and_then(Value::as_bool);
    let mut foot_list = Vec::new();
    if let (Some(a), Some(b)) = (min, max) {
        foot_list.push(Foot { text: format!("{} - {}", js_num(a), js_num(b)), tip: t("fish.weight_range_lbs"), ..Default::default() });
    }
    if !trophies.is_empty() {
        foot_list.push(Foot { icon: Some(Icon::Crown), hue: Hue::Warning, text: tn("fish.count_trophies", trophies.len() as i64, &[]), tip: t("fish.trophy_variants_basic_silver_gold"), ..Default::default() });
    }
    if let Some(ok) = tradable {
        foot_list.push(foot(Some(if ok { Icon::Check } else { Icon::Close }), if ok { Hue::Success } else { Hue::Muted }, t(if ok { "Tradable" } else { "Untradable" })));
    }
    let csv = vec![
        tr(&name),
        tr(&source),
        tr(&rarity),
        tr(&desc),
        min.map(js_num).unwrap_or_default(),
        max.map(js_num).unwrap_or_default(),
        trophies.len().to_string(),
        join_list(&trophies),
        tradable.map(|ok| t(if ok { "Tradable" } else { "Untradable" })).unwrap_or_default(),
        path.clone(),
        st(v, "blueprint"),
        key.to_string(),
    ];
    Row {
        name: tr(&name),
        sort: n.clone(),
        kicker: Kicker { icon: Some(Icon::Star), hue, text: tr(or(&rarity, "Fish")), faded: false },
        image: catalog(or(or(&st(v, "blueprint"), &path), key), true),
        desc: tr(&desc),
        path: path.clone(),
        foot: foot_list,
        general: format!("{n} {s} {r} {p} {d}"),
        ops: vec![("name", n), ("source", s), ("rarity", r), ("path", p)],
        facets: [source.clone(), rarity.clone()],
        group: or(&source, "Other").to_string(),
        rank: 99,
        csv,
        ..Default::default()
    }
}

fn prettify_group(s: &str) -> String {
    s.split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string()
}

fn badge(key: &str, v: &Value) -> Row {
    let (name, group, tier, category, path) = (st(v, "name"), st(v, "group"), st(v, "tier"), st(v, "in_game_category"), st(v, "filename"));
    let (n, g, ti, c, p) = (name.to_lowercase(), group.to_lowercase(), tier.to_lowercase(), category.to_lowercase(), path.to_lowercase());
    let mastery = num(v.get("mastery")).unwrap_or(0.0);
    let base = num(v.get("base")).unwrap_or(0.0);
    let mult = num(v.get("multiplier")).unwrap_or(0.0);
    let kicker = match TIER_ORDER.iter().position(|o| *o == tier) {
        _ if tier.is_empty() => Kicker { text: t("badges.untiered"), faded: true, ..Default::default() },
        Some(i) => Kicker { icon: Some(Icon::Star), hue: Hue::Fixed(rgb(TIER_COLORS[i])), text: tr(&tier), faded: false },
        None => Kicker { icon: Some(Icon::Star), text: tr(&tier), ..Default::default() },
    };
    let mut foot_list = Vec::new();
    if mastery != 0.0 {
        let text = if base != 0.0 && mult > 1.0 { format!("{} ({} \u{d7} {})", js_num(mastery), js_num(base), js_num(mult)) } else { js_num(mastery) };
        foot_list.push(Foot { icon: Some(Icon::Star), hue: Hue::Warning, text, tip: t("badges.mastery_base_multiplier"), faded: false });
    }
    let label = [category.clone(), prettify_group(&group)].into_iter().find(|s| !s.is_empty()).unwrap_or_else(|| "Other".into());
    let csv = vec![tr(&name), tr(&group), tr(&tier), tr(&category), tr(&st(v, "desc")), js_num(mastery), path.clone(), st(v, "blueprint"), key.to_string()];
    Row {
        name: tr(&name),
        sort: n.clone(),
        kicker,
        image: catalog(or(or(&st(v, "blueprint"), &path), key), true),
        desc: tr(&st(v, "desc")),
        path: path.clone(),
        foot: foot_list,
        general: format!("{n} {g} {ti} {c} {p}"),
        ops: vec![("name", n), ("group", g), ("tier", ti), ("category", c)],
        facets: [tier.clone(), category.clone()],
        group: label,
        presort: [or(&category, "~").to_string(), group.clone()],
        rank: rank_of(&TIER_ORDER, &tier),
        mastery: mastery as i64,
        csv,
        ..Default::default()
    }
}

fn style(key: &str, v: &Value) -> Row {
    let (name, family, equipment, path) = (st(v, "name"), st(v, "family"), st(v, "equipment_ref"), st(v, "filename"));
    let (n, f, e, p) = (name.to_lowercase(), family.to_lowercase(), equipment.to_lowercase(), path.to_lowercase());
    let mastery = num(v.get("mastery"));
    let geode = num(v.get("mastery_geode"));
    let kicker = if family.is_empty() { Kicker { text: t("styles.no_family"), faded: true, ..Default::default() } } else { Kicker { text: tr(&family), ..Default::default() } };
    let mut foot_list = Vec::new();
    match mastery {
        Some(m) => foot_list.push(foot(Some(Icon::Star), Hue::Warning, js_num(m))),
        None => foot_list.push(Foot { icon: Some(Icon::Info), text: t("styles.review_only"), tip: t("styles.mastery_review_only_hint"), faded: true, ..Default::default() }),
    }
    if let Some(g) = geode {
        foot_list.push(Foot { icon: Some(Icon::Gem), hue: Hue::Fixed(GEODE), text: js_num(g), tip: t("styles.geode_mastery"), faded: false });
    }
    let csv = vec![
        tr(&name),
        tr(&family),
        tr(&st(v, "category")),
        tr(&st(v, "desc")),
        js_num(mastery.unwrap_or(0.0)),
        js_num(geode.unwrap_or(0.0)),
        equipment.clone(),
        path.clone(),
        st(v, "blueprint"),
        key.to_string(),
    ];
    let image_id = [st(v, "blueprint"), equipment.clone(), path.clone(), key.to_string()].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
    Row {
        name: tr(&name),
        sort: n.clone(),
        kicker,
        image: catalog(&image_id, true),
        desc: tr(&st(v, "desc")),
        path: path.clone(),
        link: equipment.clone(),
        foot: foot_list,
        general: format!("{n} {f} {e} {p}"),
        ops: vec![("name", n), ("family", f), ("equipment", e)],
        facets: [family.clone(), if mastery.is_some() { "has".into() } else { "review".into() }],
        group: or(&family, "Other").to_string(),
        mastery: mastery.unwrap_or(0.0) as i64,
        csv,
        ..Default::default()
    }
}

// --- CSV ------------------------------------------------------------------------------------

/// The English column labels, as the web exports them whatever the language.
pub fn csv_headers(codex: Codex) -> &'static [&'static str] {
    match codex {
        Codex::Allies => &["Name", "Category", "Description", "Mastery", "Geode Mastery", "Power Rank", "Stats", "Abilities", "Designer", "Path", "Blueprint", "ID"],
        Codex::Mounts => &["Name", "Category", "Description", "Mastery", "Stats", "Movement", "Designer", "Path", "Blueprint", "ID"],
        Codex::Dragons => &["Name", "Category", "Description", "Mastery", "Stats", "Designer", "Path", "Blueprint", "ID"],
        Codex::Mementos => &["Name", "Category", "Description", "Mastery", "Source Type", "Source", "Biome", "Designer", "Path", "Blueprint", "ID"],
        Codex::Recipes => &["Name", "Category", "Description", "Output", "Output Amount", "Ingredients", "Requirements", "Mastery", "Lootbox", "Decay", "Unlock Count", "Designer", "Path", "Blueprint", "ID"],
        Codex::Items => &["Name", "Category", "Description", "Tradability", "Lootbox", "Decay", "Unlock Count", "Unlocks", "Designer", "Path", "Blueprint", "ID"],
        Codex::Fish => &["Name", "Source", "Rarity", "Description", "Weight Min", "Weight Max", "Trophy Count", "Trophy Variants", "Tradable", "Path", "Blueprint", "ID"],
        Codex::Badges => &["Name", "Group", "Tier", "Category", "Description", "Mastery", "Path", "Blueprint", "ID"],
        Codex::Styles => &["Name", "Family", "Category", "Description", "Mastery", "Geode Mastery", "Equipment Ref", "Path", "Blueprint", "ID"],
    }
}

fn csv_cell(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// RFC 4180 with a BOM and CRLF, as `CodexExport.toCsv`. Dragons drop the mounts' Movement column.
pub fn to_csv(codex: Codex, rows: &[Row], idx: &[u32]) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str(&csv_headers(codex).iter().map(|h| csv_cell(h)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    for &i in idx {
        let row = &rows[i as usize];
        let cells: Vec<String> = row.csv.iter().enumerate().filter(|(c, _)| !(codex == Codex::Dragons && *c == 5)).map(|(_, v)| csv_cell(v)).collect();
        out.push_str(&cells.join(","));
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn catalog_ids() {
        assert_eq!(catalog_id("$/Foo\\Bar.Blueprint", true), "foo/bar");
        assert_eq!(catalog_id("/x", false), "/x");
        assert_eq!(catalog("", true), None);
        assert_eq!(catalog("badge_x.blueprint", true).as_deref(), Some("https://trovesaurus.com/data/catalog/badge_x.png"));
    }

    #[test]
    fn number_text() {
        assert_eq!(grouped(1234567.5), "1,234,567.5");
        assert_eq!(grouped(3.0), "3");
        assert_eq!(js_num(25.0), "25");
        assert_eq!(js_int(" 12abc"), Some(12));
        assert_eq!(js_int(""), None);
    }

    #[test]
    fn unlock_names_from_paths() {
        assert_eq!(pretty_name("collections\\aura\\aura_acid-01.binfab"), "Aura Acid 01");
    }

    #[test]
    fn csv_quotes_and_drops_dragon_movement() {
        let row = Row { csv: (0..10).map(|i| if i == 0 { "a,\"b\"".to_string() } else { i.to_string() }).collect(), ..Default::default() };
        let text = to_csv(Codex::Dragons, &[row], &[0]);
        assert!(text.starts_with('\u{feff}'));
        assert!(text.contains("\"a,\"\"b\"\"\",1,2,3,4,6,7,8,9\r\n"));
    }

    #[test]
    fn ally_rows_read_like_the_web() {
        let v = json!({"m": {"category": "Store", "name": "Muzzy", "desc": "d", "designer": "Joe", "mastery": "0", "mastery_geode": "0", "powerrank": "5",
            "stats": [{"text": "3% Attack Speed", "name": "Attack Speed", "value": 3.0, "display_value": "3%", "is_percent": true}], "abilities": ["Zap"]}});
        let (rows, opts) = ingest(Data::Allies, v).unwrap();
        let r = &rows[0];
        assert_eq!(r.desc, "\"d\"");
        assert_eq!(r.csv[6], "Attack Speed: 3%");
        assert_eq!(r.foot.len(), 1);
        assert_eq!(opts.abilities.len(), 2);
        assert!(r.general.contains("joe"));
        assert!(ingest(Data::Allies, json!([])).is_err());
    }

    #[test]
    fn mount_stats_get_headings() {
        let v = json!({"k": {"category": "Store", "name": "M", "stats": [
            {"stat": "MovementSpeed", "label": "Movement Speed", "value": 25.0, "display_value": 25.0, "value_display": "25", "component_type": "Mount"},
            {"stat": "Glide", "label": "Glide", "value": 100.0, "value_display": "100", "component_type": "Wings"}]}});
        let (rows, _) = ingest(Data::Mounts, v).unwrap();
        assert!(matches!(rows[0].lines[0], Line::Heading(_)));
        assert_eq!(rows[0].lines.len(), 4);
    }
}
