//! home.js's computed values, ported as plain functions over the latest snapshots.

use chrono::{DateTime, Datelike, FixedOffset, Local, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use serde_json::{Map, Value};

pub use super::api::Biome;
use super::api::{Article, CalendarEvent, Chaos, Cycle, Gardening, Giveaway, Rotation, D15};
use crate::i18n::{t, tf};

pub const URGENT_SECS: i64 = 2 * 60 * 60;
pub const DAY: i64 = 86_400;
const TROVE_OFFSET: i32 = 11 * 3600;

// --- Time --------------------------------------------------------------------------------

/// Where wall-clock dates are read: the user's zone, or Trove's server zone (UTC-11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Zone {
    Local,
    Fixed(i32),
}

impl Zone {
    pub fn trove() -> Zone {
        Zone::Fixed(-TROVE_OFFSET)
    }

    pub fn wall(self, ts: i64) -> NaiveDateTime {
        match self {
            Zone::Local => Local.timestamp_opt(ts, 0).earliest().map(|d| d.naive_local()),
            Zone::Fixed(east) => FixedOffset::east_opt(east).and_then(|o| o.timestamp_opt(ts, 0).single()).map(|d| d.naive_local()),
        }
        .unwrap_or_default()
    }

    /// The instant of midnight on the wall date of `ts`, `days` later.
    pub fn midnight(self, ts: i64, days: i64) -> i64 {
        let date = self.wall(ts).date() + chrono::Duration::days(days);
        let naive = date.and_hms_opt(0, 0, 0).unwrap_or_default();
        match self {
            Zone::Local => Local.from_local_datetime(&naive).earliest().map(|d| d.timestamp()).unwrap_or_else(|| naive.and_utc().timestamp()),
            Zone::Fixed(east) => naive.and_utc().timestamp() - east as i64,
        }
    }

    pub fn format(self, ts: i64, pattern: &str) -> String {
        self.wall(ts).format(pattern).to_string()
    }
}

/// en-US `{ month: 'short', day: 'numeric' }`.
pub const SHORT_DATE: &str = "%b %-d";
/// en-US `{ month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' }`.
pub const SHORT_DATE_TIME: &str = "%b %-d, %I:%M %p";
pub const CLOCK: &str = "%I:%M %p";
pub const DAY_LABEL: &str = "%a, %b %-d";

/// An ISO time from the API as a Unix timestamp.
pub fn parse_time(s: &str) -> Option<i64> {
    let s = s.trim();
    if let Ok(d) = DateTime::parse_from_rfc3339(s) {
        return Some(d.timestamp());
    }
    for f in ["%Y-%m-%dT%H:%M:%S%.f", "%Y-%m-%d %H:%M:%S%.f", "%Y-%m-%dT%H:%M"] {
        if let Ok(n) = NaiveDateTime::parse_from_str(s, f) {
            return Local.from_local_datetime(&n).earliest().map(|d| d.timestamp());
        }
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok().map(|d| d.and_hms_opt(0, 0, 0).unwrap_or_default().and_utc().timestamp())
}

/// `parseInt` of a timestamp the API sent as a number or a string.
pub fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)),
        Value::String(s) => {
            let s = s.trim();
            let end = s.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))).map_or(s.len(), |(i, _)| i);
            s[..end].parse().ok()
        }
        _ => None,
    }
}

/// `getCountdown(ts, false)`.
pub fn countdown(target: i64, now: i64) -> String {
    let diff = (target - now).max(0);
    let (days, hours, mins) = (diff / DAY, (diff % DAY) / 3600, (diff % 3600) / 60);
    let n = |id: &str, v: i64| tf(id, &[("count", &v.to_string())]);
    let mut parts = Vec::new();
    if days > 0 {
        parts.push(n("home.count_days", days));
        if hours > 0 {
            parts.push(n("home.count_hours", hours));
        }
    } else if hours > 0 {
        parts.push(n("home.count_hours", hours));
        if mins > 0 {
            parts.push(n("common.count_minutes", mins));
        }
    } else {
        parts.push(n("common.count_minutes", mins));
    }
    parts.join(" ")
}

/// `getTimeAgo`.
pub fn time_ago(ts: i64, now: i64) -> String {
    let secs = (now - ts).abs();
    let (mins, hours, days) = (secs / 60, secs / 3600, secs / DAY);
    let n = |id: &str, v: i64| tf(id, &[("count", &v.to_string())]);
    if days > 7 {
        Zone::Local.format(ts, SHORT_DATE)
    } else if days > 0 {
        n("home.count_days_ago", days)
    } else if hours > 0 {
        n("home.count_hours_ago", hours)
    } else if mins > 0 {
        n("home.count_minutes_ago", mins)
    } else {
        t("common.just_now")
    }
}

/// The next server day rollover, 00:00 at UTC-11, which is 11:00 UTC.
pub fn next_reset(now: i64) -> i64 {
    let day = now.div_euclid(DAY) * DAY + 11 * 3600;
    if day <= now {
        day + DAY
    } else {
        day
    }
}

/// The next weekly buff change: Monday 00:00 at UTC-11.
pub fn next_week_reset(now: i64) -> i64 {
    let first = 4 * DAY + 11 * 3600;
    first + ((now - first).div_euclid(7 * DAY) + 1) * 7 * DAY
}

/// en-US `toLocaleString()` of a number.
pub fn grouped(n: f64) -> String {
    let rounded = (n * 1000.0).round() / 1000.0;
    let int = rounded.trunc().abs() as u64;
    let digits = int.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    let frac = rounded.abs().fract();
    if frac > 0.0 {
        let f = format!("{frac:.3}");
        out.push_str(f.trim_start_matches('0').trim_end_matches('0'));
    }
    if rounded < 0.0 {
        out.insert(0, '-');
    }
    out
}

/// A translated line with one bold run where `{time}` was.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Rich {
    pub before: String,
    pub bold: String,
    pub after: String,
}

impl Rich {
    pub fn around(id: &str, bold: String) -> Rich {
        let template = t(id);
        match template.split_once("{time}") {
            Some((a, b)) => Rich { before: a.to_string(), bold, after: b.to_string() },
            None => Rich { before: template, ..Default::default() },
        }
    }
}

// --- Rotations ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardKind {
    Merchant,
    Biome,
    D15,
    Gardening,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub kind: CardKind,
    pub id: &'static str,
    pub name: String,
    pub color: u32,
    pub active: bool,
    pub status: &'static str,
    pub time: Rich,
    pub biomes: Vec<Biome>,
    pub end: Option<i64>,
    pub urgent: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Inputs<'a> {
    pub corruxion: Option<&'a super::api::Merchant>,
    pub fluxion: Option<&'a super::api::Merchant>,
    pub stampy: Option<&'a Cycle>,
    pub d15: Option<&'a D15>,
    pub gardening: Option<&'a Gardening>,
    pub mana: Option<&'a Cycle>,
}

fn status(active: bool) -> &'static str {
    if active {
        "ACTIVE"
    } else {
        "AWAY"
    }
}

/// `merchantCards`: built, sorted D15 first then active first, and the soonest to end
/// within two hours marked urgent.
pub fn merchant_cards(i: &Inputs, now: i64) -> Vec<Card> {
    let mut cards = Vec::new();
    let card = |kind, id, name: String, color, active, status, time, biomes: Vec<Biome>, end| Card { kind, id, name, color, active, status, time, biomes, end, urgent: false };
    let merchant_time = |m: &super::api::Merchant| Rich { before: format!("{} ", t(&m.action)), bold: m.time_str.clone(), after: String::new() };
    if let Some(m) = i.corruxion {
        cards.push(card(CardKind::Merchant, "corruxion", "Corruxion".into(), 0x9c27b0, m.active, status(m.active), merchant_time(m), vec![], None));
    }
    if let Some(m) = i.fluxion {
        let name = if m.active { tf("home.fluxion_state", &[("state", &t(&m.state))]) } else { "Fluxion".into() };
        cards.push(card(CardKind::Merchant, "fluxion", name, 0x4fc3f7, m.active, status(m.active), merchant_time(m), vec![], None));
    }
    if let Some(s) = i.stampy.and_then(|s| s.current.as_ref()) {
        let active = now >= s.start && now < s.end;
        let time = if active { Rich::around("home.leaves_in_time", countdown(s.end, now)) } else { Rich::around("home.arrives_in_time", countdown(s.start, now)) };
        cards.push(card(CardKind::Biome, "stampy", "Stampy".into(), 0xff9800, active, status(active), time, s.biomes.clone(), active.then_some(s.end)));
    }
    if let Some(c) = i.d15.and_then(|d| d.current.as_ref()) {
        cards.push(card(CardKind::D15, "d15", "D15 Biomes".into(), 0x4caf50, true, "ACTIVE", Rich::around("home.ends_in_time", countdown(c.end, now)), c.biomes.clone(), Some(c.end)));
    }
    if let Some(g) = i.gardening {
        let (two, three) = (&g.two_day, &g.three_day);
        let mut names = Vec::new();
        if two.active {
            names.push("2-day plants");
        }
        if three.active {
            names.push("3-day plants");
        }
        let active = !names.is_empty();
        let color = match names.as_slice() {
            [one] if one.contains('3') => 0x4caf50,
            [_, _] => 0xff9800,
            _ => 0x8bc34a,
        };
        let name = if active { names.iter().map(|n| t(n)).collect::<Vec<_>>().join(" & ") } else { t("home.gardening_cycles") };
        let end = if two.active && three.active { two.end.min(three.end) } else if two.active { two.end } else { three.end };
        let time = if active {
            Rich::around("home.ends_in_time", countdown(end, now))
        } else {
            let sooner = two.start.min(three.start);
            let lead = if two.start == three.start {
                format!("{} & {} - ", t("home.2_day_plants"), t("home.3_day_plants"))
            } else {
                format!("{} - ", t(if sooner == two.start { "2-day plants" } else { "3-day plants" }))
            };
            let mut r = Rich::around("home.starts_in_time", countdown(sooner, now));
            r.before = format!("{lead}{}", r.before);
            r
        };
        cards.push(card(CardKind::Gardening, "gardening", name, color, active, if active { "HARVEST" } else { "GROWING" }, time, vec![], active.then_some(end)));
    }
    if let Some(c) = i.mana.and_then(|m| m.current.as_ref()) {
        cards.push(card(CardKind::Biome, "mana", "Wild Trovian Mana".into(), 0x00bcd4, true, "ACTIVE", Rich::around("home.ends_in_time", countdown(c.end, now)), c.biomes.clone(), Some(c.end)));
    }
    cards.sort_by(|a, b| {
        let d = (b.id == "d15").cmp(&(a.id == "d15"));
        d.then_with(|| b.active.cmp(&a.active))
    });
    let urgent_end = cards.iter().filter(|c| c.active).filter_map(|c| c.end).filter(|e| *e > now && e - now <= URGENT_SECS).min();
    for c in &mut cards {
        c.urgent = c.active && urgent_end.is_some() && c.end == urgent_end;
    }
    cards
}

/// The active card that leaves first, for the "Departing soon" cell.
pub fn next_departing(cards: &[Card], now: i64) -> Option<&Card> {
    cards.iter().filter(|c| c.active && c.end.is_some_and(|e| e > now)).min_by_key(|c| c.end)
}

#[derive(Debug, Clone, PartialEq)]
pub enum ChaosTime {
    Fallback { start: i64, end: i64 },
    Changes(i64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChaosCard {
    pub name: String,
    pub identifier: Option<String>,
    pub unknown: bool,
    pub icon_url: String,
    pub time: ChaosTime,
}

const CHAOS_ICON: &str = "https://trovesaurus.com/data/catalog/item_chaos_box.png";

/// `chaosChestCard`.
pub fn chaos_card(c: &Chaos, now: i64) -> ChaosCard {
    let fallback = ChaosCard { name: t("home.chaos_chest"), identifier: None, unknown: true, icon_url: CHAOS_ICON.into(), time: ChaosTime::Fallback { start: c.fallback_times.start, end: c.fallback_times.end } };
    let Some(d) = c.data.as_ref() else { return fallback };
    if d.end == 0 || d.end < now {
        return fallback;
    }
    let blueprint = d.blueprint.as_deref().filter(|b| !b.is_empty());
    let image = d.image_url.as_deref().filter(|u| !u.is_empty());
    let legacy = blueprint.map_or_else(|| CHAOS_ICON.to_string(), |b| format!("https://trovesaurus.com/data/catalog/{}.png", b.to_lowercase()));
    ChaosCard {
        name: if d.name.is_empty() { "Chaos Chest".into() } else { d.name.clone() },
        identifier: d.identifier.clone().filter(|i| !i.is_empty()),
        unknown: blueprint.is_none() && image.is_none(),
        icon_url: image.map_or(legacy, str::to_string),
        time: ChaosTime::Changes(d.end),
    }
}

// --- Schedules modal ---------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub enum RowBody {
    Buff { emoji: String, name: String, buffs: Vec<String> },
    Times { phase: Option<(String, u32)>, start: String, end: String },
    Biomes(Vec<Biome>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    pub label: String,
    pub next: bool,
    pub active: bool,
    pub time: String,
    pub edge: Option<u32>,
    pub body: RowBody,
}

pub fn hex(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x5ca8cc)
}

/// The daily buff schedule, Monday first, today's row active. Today is Trove's weekday.
pub fn daily_rows(file: &std::collections::BTreeMap<i64, super::api::Buff>, now: i64) -> Vec<ListRow> {
    let today = Zone::trove().wall(now).weekday().num_days_from_monday() as i64;
    (0..7)
        .filter_map(|i| {
            let d = file.get(&i)?;
            let active = i == today;
            Some(ListRow {
                label: t(&d.weekday),
                next: active,
                active,
                time: String::new(),
                edge: active.then(|| hex(&d.color)),
                body: RowBody::Buff { emoji: d.emoji.clone(), name: t(&d.name), buffs: d.normal_buffs.clone().unwrap_or_default().iter().map(|b| t(b)).collect() },
            })
        })
        .collect()
}

/// The weekly buff schedule from the current week on.
pub fn weekly_rows(file: &std::collections::BTreeMap<i64, super::api::Buff>, current: &str) -> Vec<ListRow> {
    let mut keys: Vec<String> = file.keys().map(|k| k.to_string()).collect();
    keys.sort();
    let active_index = keys.iter().find(|k| k.parse::<i64>().ok().and_then(|n| file.get(&n)).is_some_and(|b| b.name == current)).and_then(|k| k.parse::<i64>().ok()).unwrap_or(0);
    let len = keys.len() as i64;
    (0..len)
        .filter_map(|i| {
            let w = file.get(&((active_index + i) % len))?;
            let active = i == 0;
            Some(ListRow {
                label: if active { t("home.current_week") } else { tf("home.week_num", &[("num", &i.to_string())]) },
                next: active,
                active,
                time: String::new(),
                edge: active.then(|| hex(&w.color)),
                body: RowBody::Buff { emoji: w.emoji.clone(), name: t(&w.name), buffs: w.buffs.iter().map(|b| t(b)).collect() },
            })
        })
        .collect()
}

pub fn biome_rows(future: &[Rotation], now: i64) -> Vec<ListRow> {
    future
        .iter()
        .enumerate()
        .map(|(i, r)| ListRow {
            label: if i == 0 { t("home.next_rotation") } else { tf("home.rotation_num", &[("num", &(i + 1).to_string())]) },
            next: i == 0,
            active: false,
            time: tf("home.starts_in_time", &[("time", &countdown(r.start, now))]),
            edge: None,
            body: RowBody::Biomes(r.biomes.clone()),
        })
        .collect()
}

pub fn gardening_rows(g: &Gardening, now: i64, zone: Zone) -> Vec<ListRow> {
    g.future
        .iter()
        .enumerate()
        .map(|(i, r)| ListRow {
            label: if i == 0 { t("home.next_cycle") } else { tf("home.cycle_num", &[("num", &(i + 1).to_string())]) },
            next: i == 0,
            active: false,
            time: if r.start < now { tf("home.ends_in_time", &[("time", &countdown(r.end, now))]) } else { tf("home.starts_in_time", &[("time", &countdown(r.start, now))]) },
            edge: None,
            body: RowBody::Times { phase: Some((t(&r.name), if r.name.contains('3') { 0x4caf50 } else { 0x8bc34a })), start: zone.format(r.start, SHORT_DATE_TIME), end: zone.format(r.end, SHORT_DATE_TIME) },
        })
        .collect()
}

/// The D15 week: seven local days from today, each day's rotations in start order.
#[derive(Debug, Clone, PartialEq)]
pub struct D15Grid {
    pub cols: Vec<String>,
    pub rows: Vec<(String, Vec<Option<usize>>)>,
}

pub fn d15_grid(rotations: &[Rotation], now: i64, display: Zone) -> D15Grid {
    let days: Vec<(String, Vec<usize>)> = (0..7)
        .map(|i| {
            let start = Zone::Local.midnight(now, i);
            let end = start + DAY;
            let mut rots: Vec<usize> = (0..rotations.len()).filter(|&k| rotations[k].start < end && rotations[k].end > start).collect();
            rots.sort_by_key(|&k| rotations[k].start);
            (if i == 0 { t("home.today") } else { display.format(start, DAY_LABEL) }, rots)
        })
        .collect();
    let max = days.iter().map(|d| d.1.len()).max().unwrap_or(0);
    let cols = (0..max).map(|c| days.iter().find_map(|d| d.1.get(c)).map(|&k| display.format(rotations[k].start, CLOCK)).unwrap_or_default()).collect();
    let rows = days.into_iter().map(|(label, rots)| (label, (0..max).map(|c| rots.get(c).copied()).collect())).collect();
    D15Grid { cols, rows }
}

// --- Giveaways ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Give {
    pub id: String,
    pub title: String,
    pub prize: String,
    pub description: String,
    pub entries: i64,
    pub odds: String,
    pub starts: i64,
    pub ends: i64,
    pub urgent: bool,
    pub winner: Option<String>,
}

/// `mapGiveawayList`.
pub fn giveaways(list: &[Giveaway], now: i64, urgent_by_end: bool) -> Vec<Give> {
    list.iter()
        .map(|g| {
            let when = |s: &Option<String>| s.as_deref().and_then(parse_time).unwrap_or(0);
            let (starts, ends) = (when(&g.starts_at), when(&g.ends_at));
            let entries = g.entry_count.filter(|n| n.is_finite()).map_or(0, |n| n as i64);
            let odds = if entries > 0 { tf("home.giveaways.odds_percent", &[("percent", &format!("{:.2}", 100.0 / entries as f64))]) } else { t("home.giveaways.odds_unknown") };
            let prize = g.prize_name.clone().unwrap_or_default();
            Give {
                id: super::api::id_text(&g.id),
                title: g.title.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| prize.clone()),
                prize,
                description: g.description.clone().unwrap_or_default(),
                entries,
                odds,
                starts,
                ends,
                urgent: urgent_by_end && ends > 0 && ends - now <= URGENT_SECS,
                winner: g.winner_username.clone().filter(|w| !w.is_empty()),
            }
        })
        .collect()
}

pub fn open_only(list: &[Giveaway]) -> Vec<Giveaway> {
    list.iter().filter(|g| g.status.as_deref() == Some("open")).cloned().collect()
}

/// en-US `{ dateStyle: 'medium', timeStyle: 'short' }`.
pub fn giveaway_time(ts: i64) -> String {
    if ts == 0 {
        String::new()
    } else {
        Zone::Local.format(ts, "%b %-d, %Y, %-I:%M %p")
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Tile {
    pub status: String,
    pub headline: String,
    pub subline: String,
    pub tooltip: String,
    pub urgent: bool,
}

/// One bucket's state for the tile: `(loading, failed)`.
pub type BucketState = (bool, bool);

/// `giveawayTileSummary`: ongoing, then upcoming, then recently ended, then empty.
pub fn tile(open: &[Give], upcoming: &[Give], ended: &[Give], states: [BucketState; 3], now: i64) -> Tile {
    if states.iter().all(|s| s.0) {
        return Tile { headline: t("home.giveaways.loading"), ..Default::default() };
    }
    if states.iter().all(|s| s.1) {
        return Tile { headline: t("home.giveaways.error"), ..Default::default() };
    }
    let count = |id: &str, n: usize| tf(id, &[("count", &n.to_string())]);
    if let Some(first) = open.first() {
        return Tile {
            status: if open.len() == 1 { t("home.giveaways.tile_status_open") } else { count("home.giveaways.tile_status_open_count", open.len()) },
            headline: first.prize.clone(),
            subline: if first.ends > 0 { tf("home.ends_in_time", &[("time", &countdown(first.ends, now))]) } else { String::new() },
            tooltip: format!("{} - {}", first.prize, giveaway_time(first.ends)),
            urgent: first.urgent,
        };
    }
    if let Some(first) = upcoming.first() {
        return Tile {
            status: if upcoming.len() == 1 { t("home.giveaways.tile_status_upcoming") } else { count("home.giveaways.tile_status_upcoming_count", upcoming.len()) },
            headline: first.prize.clone(),
            subline: if first.starts > 0 { tf("home.giveaways.starts_in_time", &[("time", &countdown(first.starts, now))]) } else { String::new() },
            tooltip: format!("{} - {}", first.prize, giveaway_time(first.starts)),
            urgent: false,
        };
    }
    if !ended.is_empty() {
        return Tile {
            status: if ended.len() == 1 { t("home.giveaways.tile_status_recent") } else { count("home.giveaways.tile_status_recent_count", ended.len()) },
            headline: t("home.giveaways.recently_ended_short"),
            subline: t("home.giveaways.click_for_details"),
            tooltip: count("home.giveaways.recently_ended_tooltip", ended.len()),
            urgent: false,
        };
    }
    Tile { status: t("home.giveaways.tile_status_none"), headline: t("home.giveaways.empty_short"), subline: t("home.giveaways.click_for_details"), tooltip: t("home.giveaways.empty"), urgent: false }
}

// --- News --------------------------------------------------------------------------------

const SHOP: &str = "Shop Offers";

/// `newsCategoriesAvailable`: categories by count, most first, ties in first-seen order.
pub fn news_categories(news: &[Article], show_shop: bool) -> Vec<(String, usize)> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for cat in news.iter().flat_map(|a| a.categories.iter()) {
        if cat.is_empty() || (!show_shop && cat == SHOP) {
            continue;
        }
        match counts.iter_mut().find(|(c, _)| c == cat) {
            Some((_, n)) => *n += 1,
            None => counts.push((cat.clone(), 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts
}

/// `mappedNews`: shop offers hidden unless shown, the chosen category, the first ten.
pub fn filtered_news<'a>(news: &'a [Article], show_shop: bool, category: &str) -> Vec<&'a Article> {
    news.iter()
        .filter(|a| show_shop || !a.categories.iter().any(|c| c == SHOP))
        .filter(|a| category == "all" || a.categories.iter().any(|c| c == category))
        .take(10)
        .collect()
}

// --- Sections ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Streams,
    News,
    Rotations,
}

impl Section {
    pub const DEFAULT: [Section; 3] = [Section::Streams, Section::News, Section::Rotations];

    pub fn key(self) -> &'static str {
        match self {
            Section::Streams => "streams",
            Section::News => "news",
            Section::Rotations => "rotations",
        }
    }

    fn from_key(k: &str) -> Option<Section> {
        Section::DEFAULT.into_iter().find(|s| s.key() == k)
    }
}

/// A saved order with unknown ids dropped and missing ones appended.
pub fn hydrate_order(saved: Option<&Value>) -> Vec<Section> {
    let Some(Value::Array(list)) = saved else { return Section::DEFAULT.to_vec() };
    let mut out: Vec<Section> = Vec::new();
    for s in list.iter().filter_map(Value::as_str).filter_map(Section::from_key) {
        out.push(s);
    }
    for s in Section::DEFAULT {
        if !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

pub fn hydrate_collapsed(saved: Option<&Value>) -> [bool; 3] {
    let mut out = [false; 3];
    if let Some(Value::Object(m)) = saved {
        for (i, s) in Section::DEFAULT.iter().enumerate() {
            if let Some(Value::Bool(b)) = m.get(s.key()) {
                out[i] = *b;
            }
        }
    }
    out
}

/// Moves `section` one place up (`-1`) or down (`1`).
pub fn moved(order: &[Section], section: Section, by: isize) -> Vec<Section> {
    let mut out = order.to_vec();
    if let Some(i) = out.iter().position(|s| *s == section) {
        let j = i as isize + by;
        if j >= 0 && (j as usize) < out.len() {
            out.swap(i, j as usize);
        }
    }
    out
}

/// `onSectionDrop`: `section` taken out and put back before `onto`, or after it.
pub fn dropped(order: &[Section], section: Section, onto: Section, after: bool) -> Vec<Section> {
    let mut out: Vec<Section> = order.iter().copied().filter(|s| *s != section).collect();
    let at = out.iter().position(|s| *s == onto).map_or(out.len(), |i| i + after as usize);
    out.insert(at, section);
    out
}

// --- Quick tools -------------------------------------------------------------------------

pub use super::tools::{Tool, CATALOG};

pub const SLOTS: usize = 4;
pub const DEFAULT_TOOLS: [&str; 4] = ["gems_and_builds:gem-builds", "gems_and_builds:star-chart", "mod_manager:trovesaurus", "calculators"];

pub fn tool(id: &str) -> Option<&'static Tool> {
    CATALOG.iter().find(|t| t.id == id)
}

/// `topVisitedToolIds`: the most visited views' first tools, then the defaults.
pub fn top_visited(visits: &Map<String, Value>) -> Vec<&'static str> {
    let count = |id: &str| visits.get(id).and_then(Value::as_f64).unwrap_or(0.0);
    let mut ranked: Vec<&str> = ["mod_manager", "modder_tools", "gems_and_builds", "calculators", "codexes"].into_iter().filter(|id| count(id) > 0.0).collect();
    ranked.sort_by(|a, b| count(b).partial_cmp(&count(a)).unwrap_or(std::cmp::Ordering::Equal));
    let mut tools: Vec<&'static str> = Vec::new();
    for id in ranked {
        if let Some(t) = CATALOG.iter().find(|c| c.target == id) {
            if !tools.contains(&t.id) {
                tools.push(t.id);
            }
        }
        if tools.len() >= SLOTS {
            break;
        }
    }
    for def in DEFAULT_TOOLS {
        if tools.len() >= SLOTS {
            break;
        }
        if !tools.contains(&def) {
            tools.push(def);
        }
    }
    tools
}

/// `quickToolsList`: four slots, each a tool or empty.
pub fn quick_list(custom_mode: bool, custom: &[Option<String>], visits: &Map<String, Value>) -> [Option<&'static Tool>; SLOTS] {
    let ids: Vec<Option<String>> = if custom_mode { custom.to_vec() } else { top_visited(visits).into_iter().map(|s| Some(s.to_string())).collect() };
    std::array::from_fn(|i| ids.get(i).cloned().flatten().and_then(|id| tool(&id)))
}

// --- Calendar ----------------------------------------------------------------------------

pub const LABEL_W: f32 = 140.0;
pub const DAY_W: f32 = 40.0;
pub const TOTAL_DAYS: i64 = 730;

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub left: f32,
    pub width: f32,
    pub start: i64,
    pub end: i64,
    pub name: String,
    pub biome_names: Vec<String>,
    pub icons: Vec<String>,
    /// The event's own hue at 80%, and whether its text should be light.
    pub fill: Option<(u32, bool)>,
    pub class: String,
    pub label: Option<String>,
    pub kind: String,
    pub track: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: &'static str,
    pub name: &'static str,
    pub bars: Vec<Bar>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Day {
    pub num: u32,
    pub weekday: String,
    pub today: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Month {
    pub name: String,
    pub year: i32,
    pub days: usize,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Calendar {
    pub start: i64,
    pub days: Vec<Day>,
    pub months: Vec<Month>,
    pub tracks: Vec<Track>,
}

const TRACKS: [(&str, &[&str], &str, &str); 7] = [
    ("weekly_buff", &["weekly_buff"], "Weekly Buffs", "weekly"),
    ("dragon_merchants", &["corruxion", "fluxion"], "Dragon Merchants", ""),
    ("d15", &["d15"], "D15 Biomes", "gardening"),
    ("gardening_2", &["gardening_2"], "2-day plants", "gardening"),
    ("gardening_3", &["gardening_3"], "3-day plants", "gardening"),
    ("mana", &["mana"], "Wild Mana", "mana"),
    ("stampy", &["stampy"], "Stampy", "stampy"),
];

/// The 80% shade of `#rrggbb` and whether it reads as dark, as the web's custom bar style.
pub fn shade(color: &str) -> Option<(u32, bool)> {
    let h = color.trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    let ch = |shift: u32| (((v >> shift) & 0xff) as f64 * 0.8).floor() as u32;
    let (r, g, b) = (ch(16), ch(8), ch(0));
    let dark = ((r * 299 + g * 587 + b * 114) as f64 / 1000.0) < 128.0;
    Some(((r << 16) | (g << 8) | b, dark))
}

/// `loadYearlyCalendar`: a year either side of today, 40px a day.
pub fn calendar(events: &[CalendarEvent], now: i64, zone: Zone) -> Calendar {
    let start = zone.midnight(now, -365);
    let mut days = Vec::new();
    let mut months: Vec<Month> = Vec::new();
    let mut key = None;
    for i in 0..TOTAL_DAYS {
        let w = zone.wall(start + i * DAY);
        let k = (w.year(), w.month());
        if key != Some(k) {
            key = Some(k);
            months.push(Month { name: w.format("%B").to_string(), year: w.year(), days: 0 });
        }
        if let Some(m) = months.last_mut() {
            m.days += 1;
        }
        days.push(Day { num: w.day(), weekday: w.format("%a").to_string(), today: i == 365 });
    }
    let span = TOTAL_DAYS as f32 * DAY_W;
    let tracks = TRACKS
        .iter()
        .map(|(id, types, name, color)| {
            let bars = events
                .iter()
                .filter(|e| types.contains(&e.kind.as_str()))
                .filter_map(|e| {
                    let mut left = (e.start - start) as f32 / DAY as f32 * DAY_W;
                    let mut width = (e.end - e.start) as f32 / DAY as f32 * DAY_W;
                    if !(left + width > 0.0 && left < span) {
                        return None;
                    }
                    if left < 0.0 {
                        width += left;
                        left = 0.0;
                    }
                    let label = if *id == "weekly_buff" && width > 40.0 {
                        Some(t(&e.name))
                    } else if *id == "dragon_merchants" && width > 40.0 {
                        Some(if e.kind == "fluxion" { t(if e.name.contains("Voting") { "home.voting" } else { "home.selling" }) } else { t(&capitalize(&e.kind)) }.to_uppercase())
                    } else {
                        None
                    };
                    Some(Bar {
                        left,
                        width,
                        start: e.start,
                        end: e.end,
                        name: e.name.clone(),
                        biome_names: e.biome_names.clone(),
                        icons: e.icons.clone(),
                        fill: e.color.as_deref().and_then(shade),
                        class: if types.len() > 1 { e.kind.clone() } else { color.to_string() },
                        label,
                        kind: e.kind.clone(),
                        track: id,
                    })
                })
                .collect::<Vec<_>>();
            Track { id, name, bars }
        })
        .filter(|t| !t.bars.is_empty())
        .collect();
    Calendar { start, days, months, tracks }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// Where now falls, in px from the first day.
pub fn now_px(cal: &Calendar, now: i64) -> f32 {
    (now - cal.start) as f32 / DAY as f32 * DAY_W
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    Full,
    Now,
    Next,
}

/// The bars each track shows under a filter; tracks left empty are dropped.
pub fn filtered(cal: &Calendar, filter: Filter, now: i64) -> Vec<(usize, Vec<usize>)> {
    cal.tracks
        .iter()
        .enumerate()
        .map(|(ti, tr)| {
            let keep = tr
                .bars
                .iter()
                .enumerate()
                .filter(|(_, b)| match filter {
                    Filter::Full => true,
                    Filter::Now => b.start <= now && b.end > now,
                    Filter::Next => b.start > now && b.start <= now + DAY,
                })
                .map(|(i, _)| i)
                .collect::<Vec<_>>();
            (ti, keep)
        })
        .filter(|(_, b)| !b.is_empty())
        .collect()
}

/// `jumpToCalendarTarget`: the nearest upcoming match, else the latest past one.
pub fn jump(cal: &Calendar, target: &str, now: i64) -> Option<f32> {
    let matches = cal.tracks.iter().flat_map(|t| t.bars.iter()).filter(|b| match target {
        "mana" | "stampy" | "d15" => b.track == target || b.kind == target,
        "weekly_buff" => b.track == "weekly_buff",
        other => b.kind == other,
    });
    let delta = |b: &Bar| if b.start >= now { b.start - now } else { (now - b.start) + 999_999 };
    matches.min_by_key(|b| delta(b)).map(|b| b.left)
}

pub fn latest_release(list: &Value) -> Option<super::api::Release> {
    let latest = list.as_array()?.iter().find(|r| r.get("draft").and_then(Value::as_bool) != Some(true) && r.get("prerelease").and_then(Value::as_bool) != Some(true))?;
    let s = |k: &str| latest.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let tag = s("tag_name");
    let name = Some(s("name")).filter(|n| !n.is_empty()).unwrap_or_else(|| tag.clone());
    let body = s("body");
    let headline = body.lines().map(|l| l.trim_start_matches(|c: char| c == '#' || c == '-' || c == '*' || c == '>' || c.is_whitespace()).trim()).find(|l| !l.is_empty()).map(str::to_string).unwrap_or_else(|| name.clone());
    Some(super::api::Release { tag, url: s("html_url"), headline })
}

#[allow(dead_code)]
pub fn wall_hm(ts: i64, zone: Zone) -> (u32, u32) {
    let w = zone.wall(ts);
    (w.hour(), w.minute())
}

#[cfg(test)]
mod tests {
    use super::super::api::{Merchant, Plants};
    use super::*;
    use serde_json::json;

    const UTC: Zone = Zone::Fixed(0);

    #[test]
    fn countdown_matches_get_countdown() {
        crate::i18n::set_language("en_US");
        assert_eq!(countdown(100, 200), "0 minutes");
        assert_eq!(countdown(3 * DAY + 2 * 3600 + 59, 0), "3 days 2 hours");
        assert_eq!(countdown(DAY + 30 * 60, 0), "1 days");
        assert_eq!(countdown(3600 + 61, 0), "1 hours 1 minutes");
        assert_eq!(countdown(7200, 0), "2 hours");
    }

    #[test]
    fn time_ago_steps() {
        crate::i18n::set_language("en_US");
        assert_eq!(time_ago(1000, 1030), "Just now");
        assert_eq!(time_ago(0, 125), "2 minutes ago");
        assert_eq!(time_ago(0, 3 * 3600), "3 hours ago");
        assert_eq!(time_ago(0, 7 * DAY + 5), "7 days ago");
    }

    #[test]
    fn reset_is_eleven_utc() {
        let noon = 1_700_000_000 / DAY * DAY;
        assert_eq!(next_reset(noon), noon + 11 * 3600);
        assert_eq!(next_reset(noon + 11 * 3600), noon + DAY + 11 * 3600);
        // 2026-12-21 is a Monday; 11:00 UTC that day is 1797850800.
        assert_eq!(next_week_reset(1797850800 - 1), 1797850800);
        assert_eq!(next_week_reset(1797850800), 1797850800 + 7 * DAY);
    }

    #[test]
    fn numbers_group_like_to_locale_string() {
        assert_eq!(grouped(1234567.0), "1,234,567");
        assert_eq!(grouped(999.0), "999");
        assert_eq!(grouped(1234.5), "1,234.5");
        assert_eq!(grouped(0.0), "0");
    }

    #[test]
    fn timestamps_parse_from_numbers_and_strings() {
        assert_eq!(int_of(&json!(1700000000)), Some(1700000000));
        assert_eq!(int_of(&json!("1700000000")), Some(1700000000));
        assert_eq!(int_of(&json!("12abc")), Some(12));
        assert_eq!(int_of(&json!(null)), None);
        assert_eq!(parse_time("2024-01-02T03:04:05Z"), Some(1704164645));
        assert_eq!(parse_time("2024-01-02T03:04:05+01:00"), Some(1704164645 - 3600));
    }

    fn m(active: bool) -> Merchant {
        Merchant { active, time_str: "1h 2m".into(), action: "Leaves in".into(), state: "Voting".into() }
    }

    fn rot(start: i64, end: i64) -> Rotation {
        Rotation { start, end, biomes: vec![] }
    }

    #[test]
    fn cards_sort_d15_first_then_active_and_mark_the_soonest() {
        crate::i18n::set_language("en_US");
        let now = 1_000_000;
        let stampy = Cycle { current: Some(rot(now - 10, now + 3600)), future: vec![] };
        let mana = Cycle { current: Some(rot(now - 10, now + 1800)), future: vec![] };
        let d15 = D15 { current: Some(rot(now - 10, now + 5000)), rotations: vec![] };
        let (c, f) = (m(false), m(true));
        let i = Inputs { corruxion: Some(&c), fluxion: Some(&f), stampy: Some(&stampy), d15: Some(&d15), gardening: None, mana: Some(&mana) };
        let cards = merchant_cards(&i, now);
        let ids: Vec<&str> = cards.iter().map(|c| c.id).collect();
        assert_eq!(ids, ["d15", "fluxion", "stampy", "mana", "corruxion"]);
        assert_eq!(cards.iter().filter(|c| c.urgent).map(|c| c.id).collect::<Vec<_>>(), ["mana"]);
        assert_eq!(next_departing(&cards, now).map(|c| c.id), Some("mana"));
        assert_eq!(cards[1].name, "Fluxion (Voting)");
    }

    #[test]
    fn gardening_colour_and_title_follow_what_is_ready() {
        crate::i18n::set_language("en_US");
        let now = 500;
        let p = |active, start, end| Plants { active, start, end };
        let g = |two, three| Gardening { two_day: two, three_day: three, future: vec![] };
        let one = |g: &Gardening| merchant_cards(&Inputs { gardening: Some(g), ..Default::default() }, now).remove(0);
        let both = one(&g(p(true, 0, 900), p(true, 0, 800)));
        assert_eq!((both.color, both.name.as_str(), both.end, both.status), (0xff9800, "2-day plants & 3-day plants", Some(800), "HARVEST"));
        assert_eq!(one(&g(p(false, 600, 900), p(true, 0, 800))).color, 0x4caf50);
        let idle = one(&g(p(false, 600, 900), p(false, 700, 900)));
        assert_eq!((idle.color, idle.status, idle.end), (0x8bc34a, "GROWING", None));
        assert!(idle.time.before.starts_with("2-day plants - Starts in"));
    }

    fn give(id: i64, status: &str, entries: Option<f64>, ends: &str) -> Giveaway {
        serde_json::from_value(json!({"id": id, "status": status, "prize_name": format!("Prize {id}"), "entry_count": entries, "ends_at": ends, "starts_at": "2024-01-01T00:00:00Z"})).unwrap()
    }

    #[test]
    fn giveaway_odds_and_urgency() {
        crate::i18n::set_language("en_US");
        let now = parse_time("2024-01-01T10:00:00Z").unwrap();
        let list = [give(1, "open", Some(2.0), "2024-01-01T11:00:00Z"), give(2, "closed", Some(1000.0), "2024-01-02T00:00:00Z"), give(3, "open", None, "")];
        let all = giveaways(&list, now, true);
        assert_eq!(all[0].odds, "Odds 50.00%");
        assert_eq!(all[1].odds, "Odds 0.10%");
        assert_eq!(all[2].odds, "Odds unavailable");
        assert!(all[0].urgent && !all[1].urgent && !all[2].urgent);
        assert_eq!(open_only(&list).len(), 2);
    }

    #[test]
    fn tile_cascades() {
        crate::i18n::set_language("en_US");
        let now = 0;
        let g = Give { id: "1".into(), title: "T".into(), prize: "P".into(), description: String::new(), entries: 0, odds: String::new(), starts: 0, ends: 0, urgent: true, winner: None };
        let ok = [(false, false); 3];
        assert_eq!(tile(&[], &[], &[], [(true, false); 3], now).headline, "Loading giveaways...");
        assert_eq!(tile(&[], &[], &[], [(false, true); 3], now).headline, "Failed to fetch giveaways.");
        let open = tile(&[g.clone(), g.clone()], &[], &[], ok, now);
        assert_eq!((open.status.as_str(), open.headline.as_str(), open.urgent), ("2 open", "P", true));
        assert_eq!(tile(&[], &[g.clone()], &[], ok, now).status, "Upcoming");
        assert_eq!(tile(&[], &[], &[g.clone(), g], ok, now).status, "2 recently ended");
        assert_eq!(tile(&[], &[], &[], ok, now).status, "None active");
    }

    fn article(cats: &[&str]) -> Article {
        serde_json::from_value(json!({"title": "x", "published_at": "2024-01-01T00:00:00Z", "categories": cats})).unwrap()
    }

    #[test]
    fn news_filters_and_counts() {
        let mut news = vec![article(&["Patch"]), article(&["Shop Offers"]), article(&["Dev", "Patch"])];
        assert_eq!(news_categories(&news, false), vec![("Patch".to_string(), 2), ("Dev".to_string(), 1)]);
        assert_eq!(news_categories(&news, true).len(), 3);
        assert_eq!(filtered_news(&news, false, "all").len(), 2);
        assert_eq!(filtered_news(&news, true, "all").len(), 3);
        assert_eq!(filtered_news(&news, false, "Dev").len(), 1);
        news.extend((0..20).map(|_| article(&[])));
        assert_eq!(filtered_news(&news, true, "all").len(), 10);
    }

    #[test]
    fn section_order_hydrates_and_moves() {
        assert_eq!(hydrate_order(Some(&json!(["rotations", "bogus", "news"]))), [Section::Rotations, Section::News, Section::Streams]);
        assert_eq!(hydrate_order(None), Section::DEFAULT);
        assert_eq!(hydrate_collapsed(Some(&json!({"news": true, "streams": "x"}))), [false, true, false]);
        assert_eq!(moved(&Section::DEFAULT, Section::News, -1), [Section::News, Section::Streams, Section::Rotations]);
        assert_eq!(moved(&Section::DEFAULT, Section::Rotations, 1), Section::DEFAULT);
        assert_eq!(dropped(&Section::DEFAULT, Section::Streams, Section::Rotations, true), [Section::News, Section::Rotations, Section::Streams]);
        assert_eq!(dropped(&Section::DEFAULT, Section::Rotations, Section::Streams, false), [Section::Rotations, Section::Streams, Section::News]);
    }

    #[test]
    fn quick_tools_rank_by_visits_then_defaults() {
        let visits = json!({"codexes": 5, "calculators": 9, "mod_manager": 0}).as_object().unwrap().clone();
        assert_eq!(top_visited(&visits), ["calculators", "codexes:allies", "gems_and_builds:gem-builds", "gems_and_builds:star-chart"]);
        assert_eq!(top_visited(&Map::new()), DEFAULT_TOOLS);
        let custom = vec![Some("codexes:fish".to_string()), None];
        let list = quick_list(true, &custom, &visits);
        assert_eq!(list[0].map(|t| t.id), Some("codexes:fish"));
        assert!(list[1].is_none() && list[3].is_none());
    }

    #[test]
    fn calendar_places_bars_by_day() {
        crate::i18n::set_language("en_US");
        let now = parse_time("2024-06-15T12:00:00Z").unwrap();
        let ev = |kind: &str, start: i64, end: i64, color: Option<&str>| CalendarEvent { kind: kind.into(), start, end, name: "Fluxion (Voting)".into(), color: color.map(str::to_string), icons: vec![], biome_names: vec![] };
        let today = UTC.midnight(now, 0);
        let cal = calendar(&[ev("fluxion", today, today + 3 * DAY, Some("5ca8cc")), ev("stampy", today - 400 * DAY, today - 399 * DAY, None)], now, UTC);
        assert_eq!(cal.days.len(), 730);
        assert!(cal.days[365].today);
        assert_eq!(cal.months.iter().map(|m| m.days).sum::<usize>(), 730);
        assert_eq!(cal.tracks.len(), 1);
        let bar = &cal.tracks[0].bars[0];
        assert_eq!((bar.left, bar.width, bar.label.as_deref(), bar.class.as_str()), (365.0 * DAY_W, 120.0, Some("VOTING"), "fluxion"));
        assert_eq!(bar.fill, Some((0x4986a3, true)));
        assert_eq!(now_px(&cal, now), 365.5 * DAY_W);
        assert_eq!(filtered(&cal, Filter::Now, now).len(), 1);
        assert_eq!(filtered(&cal, Filter::Next, now).len(), 0);
        assert_eq!(jump(&cal, "fluxion", now), Some(365.0 * DAY_W));
        assert_eq!(jump(&cal, "mana", now), None);
    }

    #[test]
    fn d15_grid_groups_by_day() {
        crate::i18n::set_language("en_US");
        let now = Zone::Local.midnight(1_700_000_000, 0) + 3600;
        let start = Zone::Local.midnight(now, 0);
        let rots: Vec<Rotation> = (0..8).map(|i| rot(start + i * 3 * 3600, start + (i + 1) * 3 * 3600)).collect();
        let grid = d15_grid(&rots, now, Zone::Local);
        assert_eq!(grid.rows.len(), 7);
        assert_eq!(grid.rows[0].0, "Today");
        assert_eq!(grid.cols.len(), 8);
        assert_eq!(grid.rows[0].1[7], Some(7));
        assert!(grid.rows[1].1.iter().all(Option::is_none));
    }

    #[test]
    fn release_headline_strips_markdown() {
        let list = json!([{"draft": true, "tag_name": "x"}, {"tag_name": "v2", "name": "", "html_url": "u", "body": "## \n- * First line\nmore"}]);
        let r = latest_release(&list).unwrap();
        assert_eq!((r.tag.as_str(), r.headline.as_str()), ("v2", "First line"));
    }

    #[test]
    fn shade_matches_the_web_bar_style() {
        assert_eq!(shade("02679e"), Some((0x01527e, true)));
        assert_eq!(shade("ffffff"), Some((0xcccccc, false)));
        assert_eq!(shade("bad"), None);
    }
}
