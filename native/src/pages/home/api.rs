//! Home's endpoints: one typed function per core command, built on `crate::core::call`.
//! The Kiwi feeds answer `null` at once and push their data later through `receive_*`.

use std::collections::BTreeMap;

use iced::Task;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::core::{blocking, call, envelope, typed};

// --- Pushed feeds ------------------------------------------------------------------------

/// The page call each feed answers through, in the order `refresh` fires them.
pub const YOUTUBE: &str = "receive_youtube_videos";
pub const TWITCH: &str = "receive_twitch_streams";
pub const BILIBILI: &str = "receive_bilibili_videos";
pub const EVENTS: &str = "receive_events_data";
pub const NEWS: &str = "receive_trove_news";
pub const GIVEAWAYS: &str = "receive_giveaways";
pub const UPCOMING: &str = "receive_upcoming_giveaways";
pub const ENDED: &str = "receive_ended_giveaways";
pub const ACTIVITY: &str = "receive_player_activity";
pub const LIVE: &str = "receive_live_event";

/// Starts one feed fetch; the answer is a push, so only a failure to start comes back.
pub fn start(name: &'static str) -> Task<Result<(), String>> {
    call(name, vec![]).map(|r| r.map(|_| ()))
}

/// Drops every feed fetch still in flight; their pushes never arrive.
pub fn cancel_fetches() -> Task<Result<(), String>> {
    call("cancel_home_fetches", vec![]).map(|r| r.map(|_| ()))
}

/// The `{success, data, error}` a `receive_*` push carries, decoded into `T`.
pub fn pushed<T: DeserializeOwned>(v: &Value) -> Result<T, String> {
    if v.get("success").and_then(Value::as_bool) != Some(true) {
        return Err(v.get("error").and_then(Value::as_str).unwrap_or("The feed reported a failure without a message.").to_string());
    }
    let data = v.get("data").cloned().ok_or("the feed answer had no data")?;
    serde_json::from_value(data).map_err(|e| e.to_string())
}

#[derive(Debug, Clone, Deserialize)]
pub struct Video {
    pub url: String,
    pub thumbnail_url: String,
    pub title: String,
    pub channel: String,
    #[serde(default)]
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Stream {
    pub user_login: String,
    pub user_name: String,
    pub viewer_count: i64,
    pub thumbnail_url: String,
    pub title: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CommunityEvent {
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub icon: Option<String>,
    pub startdate: Value,
    pub enddate: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Article {
    pub title: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub image: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub categories: Vec<String>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub summary: Option<String>,
    #[serde(default)]
    pub published_at: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Giveaway {
    pub id: Value,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub prize_name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub entry_count: Option<f64>,
    #[serde(default)]
    pub starts_at: Option<String>,
    #[serde(default)]
    pub ends_at: Option<String>,
    #[serde(default)]
    pub winner_username: Option<String>,
}

/// Each field is read on its own, as home.js checks `typeof`: a field of another type is
/// left blank instead of failing the whole tile.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Activity {
    #[serde(default, deserialize_with = "number")]
    pub estimate: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub estimate_24h: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub estimate_7d: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub window_end: Option<f64>,
    #[serde(default, deserialize_with = "number")]
    pub computed_at: Option<f64>,
    #[serde(default, deserialize_with = "string")]
    pub methodology: Option<String>,
}

fn number<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f64>, D::Error> {
    Ok(Value::deserialize(d)?.as_f64())
}

fn string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::String(s) => Some(s),
        _ => None,
    })
}

// --- Rotations ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct Buff {
    pub name: String,
    pub color: String,
    #[serde(default)]
    pub emoji: String,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub banner: Option<String>,
    #[serde(default)]
    pub weekday: String,
    #[serde(default)]
    pub buffs: Vec<String>,
    #[serde(default)]
    pub normal_buffs: Option<Vec<String>>,
    #[serde(default)]
    pub premium_buffs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Merchant {
    pub active: bool,
    pub time_str: String,
    pub action: String,
    #[serde(default)]
    pub state: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Merchants {
    pub corruxion: Merchant,
    pub fluxion: Merchant,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerData {
    pub daily: Buff,
    pub weekly: Buff,
    pub merchants: Merchants,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Biome {
    pub name: String,
    pub final_name: String,
    pub icon: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Rotation {
    pub start: i64,
    pub end: i64,
    pub biomes: Vec<Biome>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct D15 {
    pub current: Option<Rotation>,
    pub rotations: Vec<Rotation>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Cycle {
    pub current: Option<Rotation>,
    pub future: Vec<Rotation>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Plants {
    pub active: bool,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Harvest {
    pub name: String,
    pub start: i64,
    pub end: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Gardening {
    pub two_day: Plants,
    pub three_day: Plants,
    pub future: Vec<Harvest>,
}

/// Every schedule the rotations section draws. Each part fails on its own, as on the web.
/// `get_merchant_schedules` is left out: only the web's unreachable merchant modal read it.
#[derive(Debug, Clone, Default)]
pub struct Rotations {
    pub server: Option<ServerData>,
    pub d15: Option<D15>,
    pub mana: Option<Cycle>,
    pub stampy: Option<Cycle>,
    pub gardening: Option<Gardening>,
    pub problems: Vec<String>,
}

fn keep<T: DeserializeOwned>(name: &str, data: Value, problems: &mut Vec<String>) -> Option<T> {
    serde_json::from_value(data).map_err(|e| problems.push(format!("{name}: {e}"))).ok()
}

pub fn rotations() -> Task<Rotations> {
    let names = ["get_current_server_data", "get_d15_rotation", "get_wild_mana_rotation", "get_stampy_rotation", "get_gardening_rotation"];
    blocking("home-rotations", move || {
        let run = |n: &str| btt_core::call(n, vec![]).unwrap_or_else(|| Err(format!("No backend function named '{n}'")));
        let mut problems = Vec::new();
        let mut get = |n: &str| -> Option<Value> {
            match run(n).and_then(envelope) {
                Ok(v) => Some(v),
                Err(e) => {
                    problems.push(format!("{n}: {e}"));
                    None
                }
            }
        };
        let raw: Vec<Option<Value>> = names.iter().map(|n| get(n)).collect();
        let mut out = Rotations::default();
        let parse = |i: usize| -> Option<Value> { raw[i].clone() };
        out.server = parse(0).and_then(|v| keep(names[0], v, &mut problems));
        out.d15 = parse(1).and_then(|v| keep(names[1], v, &mut problems));
        out.mana = parse(2).and_then(|v| keep(names[2], v, &mut problems));
        out.stampy = parse(3).and_then(|v| keep(names[3], v, &mut problems));
        out.gardening = parse(4).and_then(|v| keep(names[4], v, &mut problems));
        out.problems = problems;
        out
    })
    .map(|r| r.unwrap_or_else(|e| Rotations { problems: vec![e], ..Default::default() }))
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChaosItem {
    pub name: String,
    pub end: i64,
    #[serde(default)]
    pub identifier: Option<String>,
    #[serde(default)]
    pub blueprint: Option<String>,
    #[serde(default)]
    pub image_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Window {
    pub start: i64,
    pub end: i64,
}

/// `data` is `null` when the API names no item; the fallback week sits beside it.
#[derive(Debug, Clone, Deserialize)]
pub struct Chaos {
    pub data: Option<ChaosItem>,
    pub fallback_times: Window,
}

pub fn chaos() -> Task<Result<Chaos, String>> {
    typed("get_chaos_chest_data", vec![], |v| {
        if v.get("success").and_then(Value::as_bool) != Some(true) {
            return Err(v.get("error").and_then(Value::as_str).unwrap_or("The chaos chest could not be read.").to_string());
        }
        serde_json::from_value(v).map_err(|e| e.to_string())
    })
}

#[derive(Debug, Clone, Deserialize)]
pub struct CalendarEvent {
    #[serde(rename = "type")]
    pub kind: String,
    pub start: i64,
    pub end: i64,
    pub name: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub icons: Vec<String>,
    #[serde(default)]
    pub biome_names: Vec<String>,
}

pub fn calendar() -> Task<Result<Vec<CalendarEvent>, String>> {
    typed("get_yearly_calendar_data", vec![], |v| {
        let data = envelope(v)?;
        let events = data.get("events").cloned().ok_or("the calendar answer had no events")?;
        serde_json::from_value(events).map_err(|e| e.to_string())
    })
}

#[derive(Debug, Clone, Default)]
pub struct LiveStatus {
    pub connected: bool,
}

pub fn live_status() -> Task<Result<LiveStatus, String>> {
    typed("get_live_feed_status", vec![], |v| {
        let data = envelope(v)?;
        let connected = data.get("connected").and_then(Value::as_bool).ok_or("the live feed status had no connected flag")?;
        Ok(LiveStatus { connected })
    })
}

// --- Schedule files ----------------------------------------------------------------------

/// `web/assets/data/<kind>_buffs.json`, keyed by its numeric string keys.
pub fn buff_file(kind: &'static str) -> Task<Result<BTreeMap<i64, Buff>, String>> {
    blocking("home-buffs", move || {
        let ctx = btt_core::ctx::try_ctx().ok_or("core is not running")?;
        let path = ctx.web_path(format!("assets/data/{kind}_buffs.json"));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let raw: BTreeMap<String, Buff> = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        raw.into_iter().map(|(k, v)| k.parse::<i64>().map(|n| (n, v)).map_err(|_| format!("{kind}_buffs.json has a key that is not a number: {k}"))).collect()
    })
    .map(|r| r.and_then(|x| x))
}

// --- Giveaways ---------------------------------------------------------------------------

/// Whether a site session exists. Signed out answers without a request.
pub fn signed_in() -> Task<Result<bool, String>> {
    typed("site_auth_me", vec![], |v| Ok(envelope(v)?.get("authenticated").and_then(Value::as_bool) == Some(true)))
}

pub fn my_giveaways() -> Task<Result<Vec<String>, String>> {
    typed("site_giveaway_mine", vec![], |v| {
        let data = envelope(v)?;
        let ids = data.get("giveaway_ids").and_then(Value::as_array).ok_or("the answer had no giveaway_ids")?;
        Ok(ids.iter().map(id_text).collect())
    })
}

#[derive(Debug, Clone)]
pub struct Entered {
    pub entered: bool,
    pub entry_count: Option<f64>,
}

pub fn enter_giveaway(id: String) -> Task<Result<Entered, String>> {
    typed("site_giveaway_enter", vec![json!(id)], |v| {
        let data = envelope(v)?;
        Ok(Entered { entered: data.get("entered").and_then(Value::as_bool) == Some(true), entry_count: data.get("entry_count").and_then(Value::as_f64) })
    })
}

/// A giveaway id as text, whether the API sent a string or a number.
pub fn id_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

// --- What's new --------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub tag: String,
    pub url: String,
    pub headline: String,
}

const RELEASES: &str = "https://api.github.com/repos/AallynReed/BetterTroveTools/releases?per_page=3";

/// The newest published release, or `None` when there is none.
pub fn latest_release() -> Task<Result<Option<Release>, String>> {
    blocking("home-releases", || {
        let ctx = btt_core::ctx::try_ctx().ok_or("core is not running")?;
        let req = ctx.external_request("Fetching latest release", RELEASES);
        let got = btt_core::http::get_json(RELEASES, std::time::Duration::from_secs(10));
        req.finish(got.is_ok());
        let list = got.map_err(|e| e.to_string())?;
        Ok(super::model::latest_release(&list))
    })
    .map(|r| r.and_then(|x| x))
}
