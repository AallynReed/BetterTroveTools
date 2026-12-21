//! Home: community feeds, official news, today's rotations, giveaways and player activity,
//! as web/views/home.html and web/js/home.js. Feeds arrive as `receive_*` pushes; the live
//! feed's `receive_live_event` says which part changed.

mod api;
mod calendar;
mod model;
mod tools;
mod view;

use std::cell::Cell;
use std::collections::{BTreeMap, HashSet};
use std::time::{Duration, Instant};

use iced::{Element, Task};
use serde_json::{json, Value};

use super::{Cx, Page, Shared};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use api::{Activity, Article, Buff, CalendarEvent, Chaos, CommunityEvent, Giveaway, Release, Rotations};
use model::{Calendar, D15Grid, Filter, ListRow, Section, Zone};

const ORDER_KEY: &str = "home_section_order_v1";
const COLLAPSED_KEY: &str = "home_section_collapsed_v1";
const QUICK_KEY: &str = "home_quick_tools_v1";
const WHATS_NEW_KEY: &str = "home_whats_new_seen_version_v1";
const SUPPORT_KEY: &str = "home_support_card_dismissed_v1";
const VISITS_KEY: &str = "home_nav_visits";
const CATEGORY_KEY: &str = "home_news_category_v1";
const SHOP_KEY: &str = "show_news_shop_offers";

const TTL: Duration = Duration::from_secs(30);
const TTL_STREAMING: Duration = Duration::from_secs(5 * 60);
const COMMUNITY_EVERY: Duration = Duration::from_secs(10 * 60);
const NEWS_EVERY: Duration = Duration::from_secs(30 * 60);
const FALLBACK_EVERY: Duration = Duration::from_secs(2 * 60);

/// One feed as home.js keeps it: the last good data stays while a refresh loads.
#[derive(Debug, Clone)]
pub struct Feed<T> {
    pub loading: bool,
    pub error: Option<String>,
    pub data: Vec<T>,
}

impl<T> Default for Feed<T> {
    fn default() -> Self {
        Feed { loading: true, error: None, data: Vec::new() }
    }
}

impl<T> Feed<T> {
    fn begin(&mut self) {
        self.loading = true;
        self.error = None;
    }

    fn land(&mut self, r: Result<Vec<T>, String>) {
        self.loading = false;
        match r {
            Ok(d) => {
                self.data = d;
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }

    fn state(&self) -> model::BucketState {
        (self.loading, self.error.is_some())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    YouTube,
    Twitch,
    Bilibili,
}

#[derive(Debug, Clone)]
pub struct Media {
    pub url: String,
    pub thumb: String,
    pub title: String,
    pub channel: String,
    pub published: Option<i64>,
    pub viewers: Option<i64>,
    pub verified: bool,
}

#[derive(Debug, Clone)]
pub struct ListModal {
    pub title: String,
    pub glyph: Icon,
    pub color: u32,
    pub rows: Vec<ListRow>,
    pub loading: bool,
    pub problem: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Overlay {
    List(ListModal),
    D15 { grid: D15Grid, rows: Vec<bool>, cols: Vec<bool>, slots: Vec<Vec<bool>>, all: bool, real_names: bool },
    Calendar,
    Giveaways,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Carousel {
    Streams,
    News,
}

#[derive(Debug)]
pub struct State {
    hydrated: bool,
    now: i64,
    seen: Cell<u64>,
    seen_at_tick: u64,
    ticking: bool,
    tick_seq: u64,
    schedules_seq: u64,
    last_refresh: Option<Instant>,
    last_community: Instant,
    last_news: Instant,
    last_fallback: Instant,
    next_reset: i64,
    live: bool,

    tab: Platform,
    youtube: Feed<Media>,
    twitch: Feed<Media>,
    bilibili: Feed<Media>,
    events: Feed<CommunityEvent>,
    news: Feed<Article>,
    giveaways: Feed<Giveaway>,
    upcoming: Feed<Giveaway>,
    ended: Feed<Giveaway>,
    activity: Feed<Activity>,
    activity_disabled: bool,
    rotations: Rotations,
    rotations_loaded: bool,
    chaos: Option<Chaos>,

    order: Vec<Section>,
    collapsed: [bool; 3],
    quick_custom_mode: bool,
    quick_custom: Vec<Option<String>>,
    quick_editing: bool,
    quick_slot: Option<usize>,
    category: String,
    show_shop: bool,
    release: Option<Release>,
    release_seen: String,
    support_dismissed: bool,

    overlay: Option<Overlay>,
    signed_in: Option<bool>,
    entered: HashSet<String>,
    joining: Option<String>,

    cal_events: Option<Result<Vec<CalendarEvent>, String>>,
    cal: Calendar,
    cal_filter: Filter,
    trove_time: bool,
    cal_scroll: Cell<f32>,
    cal_width: Cell<f32>,
    cal_center: Cell<bool>,
    /// A dialog asked for by name (deep links and `BTT_NATIVE_PAGE=home:<name>`).
    wanted: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        let now = Instant::now();
        State {
            hydrated: false,
            now: chrono::Utc::now().timestamp(),
            seen: Cell::new(0),
            seen_at_tick: 0,
            ticking: false,
            tick_seq: 0,
            schedules_seq: 0,
            last_refresh: None,
            last_community: now,
            last_news: now,
            last_fallback: now,
            next_reset: 0,
            live: false,
            tab: Platform::YouTube,
            youtube: Feed::default(),
            twitch: Feed::default(),
            bilibili: Feed::default(),
            events: Feed::default(),
            news: Feed::default(),
            giveaways: Feed::default(),
            upcoming: Feed::default(),
            ended: Feed::default(),
            activity: Feed::default(),
            activity_disabled: false,
            rotations: Rotations::default(),
            rotations_loaded: false,
            chaos: None,
            order: Section::DEFAULT.to_vec(),
            collapsed: [false; 3],
            quick_custom_mode: false,
            quick_custom: model::DEFAULT_TOOLS.iter().map(|s| Some(s.to_string())).collect(),
            quick_editing: false,
            quick_slot: None,
            category: "all".into(),
            show_shop: false,
            release: None,
            release_seen: String::new(),
            support_dismissed: false,
            overlay: None,
            signed_in: None,
            entered: HashSet::new(),
            joining: None,
            cal_events: None,
            cal: Calendar::default(),
            cal_filter: Filter::Full,
            trove_time: false,
            cal_scroll: Cell::new(0.0),
            cal_width: Cell::new(0.0),
            cal_center: Cell::new(false),
            wanted: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffKind {
    Daily,
    Weekly,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick(u64),
    Started(Result<(), String>),
    Rotations(Rotations),
    SchedulesSoon(u64),
    Chaos(Result<Chaos, String>),
    Live(Result<api::LiveStatus, String>),
    Release(Result<Option<Release>, String>),
    Tab(Platform),
    Step(Carousel, f32),
    Open(String),
    Collapse(Section),
    Move(Section, isize),
    /// A section dragged onto another, before it or after it when the flag is set.
    DropSection(Section, Section, bool),
    ShopOffers,
    Category(String),
    QuickEdit,
    QuickDone,
    QuickAuto,
    QuickSlot(usize),
    QuickSet(usize, Option<&'static str>),
    QuickGo(&'static str),
    DismissRelease,
    DismissSupport,
    Support,
    Buffs(BuffKind),
    BuffFile(BuffKind, Result<BTreeMap<i64, Buff>, String>),
    Schedule(&'static str),
    D15,
    D15Names,
    D15All,
    D15Row(usize),
    D15Col(usize),
    D15Slot(usize, usize),
    Calendar,
    CalendarData(Result<Vec<CalendarEvent>, String>),
    CalFilter(Filter),
    CalTrove(bool),
    CalToday,
    CalJump(&'static str),
    Giveaways,
    SignedIn(Result<bool, String>),
    Mine(Result<Vec<String>, String>),
    Join(String),
    Joined(String, Result<api::Entered, String>),
    SignIn,
    Close,
}

impl State {
    fn zone(&self) -> Zone {
        if self.trove_time {
            Zone::trove()
        } else {
            Zone::Local
        }
    }

    fn fresh(&self) -> bool {
        self.last_refresh.is_some_and(|t| t.elapsed() < if self.live { TTL_STREAMING } else { TTL })
    }

    fn tick(&mut self) -> Task<Message> {
        self.tick_seq += 1;
        self.ticking = true;
        self.seen_at_tick = self.seen.get();
        let seq = self.tick_seq;
        let now = chrono::Utc::now().timestamp();
        let wait = (60 - now.rem_euclid(60)) as u64;
        crate::core::after(Duration::from_secs(wait)).map(move |_| Message::Tick(seq))
    }

    fn community(&mut self, cx: &Cx) -> Task<Message> {
        if !cx.shared.settings.flag("show_community_content", true) {
            return Task::none();
        }
        self.last_community = Instant::now();
        let zh = cx.shared.language == "zh_CN";
        if zh && self.tab != Platform::Bilibili {
            self.tab = Platform::Bilibili;
        } else if !zh && self.tab == Platform::Bilibili {
            self.tab = Platform::YouTube;
        }
        let mut names = vec!["get_youtube_videos", "get_twitch_streams"];
        if zh {
            names.push("get_bilibili_videos");
        }
        names.push("get_trovesaurus_events");
        Task::batch(names.into_iter().map(|n| api::start(n).map(Message::Started)))
    }

    fn refresh_news(&mut self, cx: &Cx) -> Task<Message> {
        self.last_news = Instant::now();
        if cx.shared.settings.flag("show_official_news", true) {
            self.news.begin();
            api::start("get_trove_news").map(Message::Started)
        } else {
            self.news = Feed { loading: false, error: None, data: Vec::new() };
            Task::none()
        }
    }

    fn refresh_giveaways(&mut self) -> Task<Message> {
        for b in [&mut self.giveaways, &mut self.upcoming, &mut self.ended] {
            b.begin();
        }
        Task::batch(["get_giveaways", "get_upcoming_giveaways", "get_ended_giveaways"].into_iter().map(|n| api::start(n).map(Message::Started)))
    }

    fn refresh_activity(&mut self, cx: &Cx) -> Task<Message> {
        if cx.shared.settings.flag("show_player_activity", true) && !self.activity_disabled {
            self.activity.begin();
            api::start("get_player_activity").map(Message::Started)
        } else {
            self.activity = Feed { loading: false, error: self.activity_disabled.then(|| "disabled".to_string()), data: Vec::new() };
            Task::none()
        }
    }

    fn refresh_all(&mut self, cx: &Cx, news: bool, force: bool) -> Task<Message> {
        if !force && self.fresh() {
            return Task::none();
        }
        self.last_refresh = Some(Instant::now());
        self.show_shop = cx.shared.settings.flag(SHOP_KEY, false);
        let mut tasks = vec![self.community(cx)];
        if news {
            tasks.push(self.refresh_news(cx));
        } else if !cx.shared.settings.flag("show_official_news", true) {
            self.news = Feed { loading: false, error: None, data: Vec::new() };
        }
        tasks.push(self.refresh_giveaways());
        tasks.push(self.refresh_activity(cx));
        tasks.push(api::rotations().map(Message::Rotations));
        tasks.push(api::chaos().map(Message::Chaos));
        Task::batch(tasks)
    }

    fn hydrate(&mut self, cx: &Cx) {
        let s = &cx.shared.settings;
        self.order = model::hydrate_order(s.pref(ORDER_KEY));
        self.collapsed = model::hydrate_collapsed(s.pref(COLLAPSED_KEY));
        if let Some(Value::Object(q)) = s.pref(QUICK_KEY) {
            match q.get("mode").and_then(Value::as_str) {
                Some("custom") => self.quick_custom_mode = true,
                Some("auto") => self.quick_custom_mode = false,
                _ => {}
            }
            if let Some(Value::Array(list)) = q.get("custom") {
                self.quick_custom = list.iter().map(|v| v.as_str().map(str::to_string)).collect();
            }
        }
        if let Some(Value::String(c)) = s.pref(CATEGORY_KEY) {
            self.category = c.clone();
        }
        self.release_seen = s.pref(WHATS_NEW_KEY).and_then(Value::as_str).unwrap_or("").to_string();
        self.support_dismissed = s.pref(SUPPORT_KEY).and_then(Value::as_bool).unwrap_or(false);
        self.show_shop = s.flag(SHOP_KEY, false);
    }

    fn persist_sections(&self, cx: &mut Cx) {
        let order: Vec<Value> = self.order.iter().map(|s| json!(s.key())).collect();
        let collapsed: serde_json::Map<String, Value> = Section::DEFAULT.iter().enumerate().map(|(i, s)| (s.key().to_string(), json!(self.collapsed[i]))).collect();
        cx.edit_settings(|s| {
            s.set_pref(ORDER_KEY, Value::Array(order));
            s.set_pref(COLLAPSED_KEY, Value::Object(collapsed));
        });
    }

    fn persist_quick(&self, cx: &mut Cx) {
        let custom: Vec<Value> = self.quick_custom.iter().map(|o| o.as_ref().map_or(Value::Null, |s| json!(s))).collect();
        cx.set_pref(QUICK_KEY, json!({ "mode": if self.quick_custom_mode { "custom" } else { "auto" }, "custom": custom }));
    }

    fn cards(&self) -> Vec<model::Card> {
        let r = &self.rotations;
        let server = r.server.as_ref();
        model::merchant_cards(
            &model::Inputs {
                corruxion: server.map(|s| &s.merchants.corruxion),
                fluxion: server.map(|s| &s.merchants.fluxion),
                stampy: r.stampy.as_ref(),
                d15: r.d15.as_ref(),
                gardening: r.gardening.as_ref(),
                mana: r.mana.as_ref(),
            },
            self.now,
        )
    }

    fn rebuild_calendar(&mut self) {
        if let Some(Ok(events)) = &self.cal_events {
            self.cal = model::calendar(events, self.now, self.zone());
        }
    }

    fn open_d15(&mut self) {
        let Some(d) = &self.rotations.d15 else { return };
        let grid = model::d15_grid(&d.rotations, self.now, self.zone());
        let (r, c) = (grid.rows.len(), grid.cols.len());
        self.overlay = Some(Overlay::D15 { grid, rows: vec![false; r], cols: vec![false; c], slots: vec![vec![false; c]; r], all: false, real_names: false });
    }
}

fn media_videos(r: Result<Vec<api::Video>, String>, verified: &'static [&'static str]) -> Result<Vec<Media>, String> {
    let mut list: Vec<Media> = r?
        .into_iter()
        .map(|v| Media {
            published: v.published_at.as_deref().and_then(model::parse_time),
            verified: verified.contains(&v.channel.as_str()),
            url: v.url,
            thumb: v.thumbnail_url,
            title: v.title,
            channel: v.channel,
            viewers: None,
        })
        .collect();
    list.sort_by(|a, b| b.published.cmp(&a.published));
    Ok(list)
}

fn media_streams(r: Result<Vec<api::Stream>, String>) -> Result<Vec<Media>, String> {
    let mut list: Vec<api::Stream> = r?;
    list.sort_by(|a, b| b.viewer_count.cmp(&a.viewer_count));
    Ok(list
        .into_iter()
        .map(|v| Media {
            url: format!("https://twitch.tv/{}", v.user_login),
            thumb: v.thumbnail_url.replace("{width}", "440").replace("{height}", "248"),
            title: v.title,
            channel: v.user_name,
            published: None,
            viewers: Some(v.viewer_count),
            verified: v.user_login.eq_ignore_ascii_case("trovegame"),
        })
        .collect())
}

/// Home left the screen: stop the minute tick and drop feeds still in flight, as home.js does
/// on unmount. A dropped feed refetches next time Home opens.
pub fn closed(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    state.tick_seq += 1;
    state.ticking = false;
    let s = &*state;
    let in_flight = [s.youtube.loading, s.twitch.loading, s.bilibili.loading, s.events.loading, s.news.loading, s.giveaways.loading, s.upcoming.loading, s.ended.loading, s.activity.loading];
    if in_flight.contains(&true) {
        state.last_refresh = None;
    }
    api::cancel_fetches().map(Message::Started)
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    state.now = chrono::Utc::now().timestamp();
    let mut tasks = Vec::new();
    if !state.hydrated {
        state.hydrated = true;
        state.hydrate(cx);
        state.next_reset = model::next_reset(state.now);
        tasks.push(state.refresh_all(cx, true, true));
        tasks.push(api::live_status().map(Message::Live));
        tasks.push(api::latest_release().map(Message::Release));
    } else {
        tasks.push(state.refresh_all(cx, true, false));
    }
    if !state.ticking {
        tasks.push(state.tick());
    }
    match state.wanted.as_deref() {
        Some("calendar") => tasks.push(update(state, Message::Calendar, cx)),
        Some("giveaways") => tasks.push(update(state, Message::Giveaways, cx)),
        _ => {}
    }
    if state.wanted.as_deref() == Some("d15") && state.rotations_loaded {
        state.open_d15();
    }
    if state.wanted.as_deref() != Some("d15") || state.rotations_loaded {
        state.wanted = None;
    }
    Task::batch(tasks)
}

/// `calendar`, `giveaways` and `d15` open that dialog.
#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    tab == "d15"
}

pub fn open_tab(state: &mut State, tab: &str) {
    state.wanted = Some(tab.to_string());
}

pub fn event(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    macro_rules! feed {
        ($name:expr, $ty:ty, $land:expr) => {
            if let Some(args) = event.js($name) {
                let r: Result<$ty, String> = args.first().ok_or_else(|| format!("{} had no argument", $name)).and_then(api::pushed);
                $land(state, r);
                return Task::none();
            }
        };
    }
    feed!(api::YOUTUBE, Vec<api::Video>, |s: &mut State, r| s.youtube.land(media_videos(r, &["Trove"])));
    feed!(api::TWITCH, Vec<api::Stream>, |s: &mut State, r| s.twitch.land(media_streams(r)));
    feed!(api::BILIBILI, Vec<api::Video>, |s: &mut State, r| s.bilibili.land(media_videos(r, &[])));
    feed!(api::EVENTS, Vec<CommunityEvent>, |s: &mut State, r| s.events.land(r));
    feed!(api::NEWS, Vec<Article>, |s: &mut State, r| s.news.land(r));
    feed!(api::GIVEAWAYS, Vec<Giveaway>, |s: &mut State, r| s.giveaways.land(r));
    feed!(api::UPCOMING, Vec<Giveaway>, |s: &mut State, r| s.upcoming.land(r));
    feed!(api::ENDED, Vec<Giveaway>, |s: &mut State, r| s.ended.land(r));
    feed!(api::ACTIVITY, Activity, |s: &mut State, r: Result<Activity, String>| {
        if let Err(e) = &r {
            if e.split(|c: char| !c.is_ascii_digit()).any(|w| w == "404") {
                s.activity_disabled = true;
            }
        }
        s.activity.land(r.map(|a| vec![a]));
    });
    let Some(live) = event.js_args::<(String, Value)>(api::LIVE) else { return Task::none() };
    let (kind, data) = match live {
        Ok(v) => v,
        Err(e) => {
            cx.toast_problem(e);
            return Task::none();
        }
    };
    if kind == "_status" {
        state.live = data.get("connected").and_then(Value::as_bool) == Some(true);
        return Task::none();
    }
    if !state.ticking {
        return Task::none();
    }
    match kind.as_str() {
        "chaos" => api::chaos().map(Message::Chaos),
        "activity" => state.refresh_activity(cx),
        "trove_news" => state.refresh_news(cx),
        "giveaways" => state.refresh_giveaways(),
        "daily_bonuses" | "challenge" | "fluxion" | "corruxion" | "stampy" | "longshade" | "wild_mana" => {
            state.schedules_seq += 1;
            let seq = state.schedules_seq;
            crate::core::after(Duration::from_millis(400)).map(move |_| Message::SchedulesSoon(seq))
        }
        _ => Task::none(),
    }
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Tick(seq) => {
            if seq != state.tick_seq {
                return Task::none();
            }
            if state.seen.get() == state.seen_at_tick {
                state.ticking = false;
                return Task::none();
            }
            state.now = chrono::Utc::now().timestamp();
            let mut tasks = vec![api::rotations().map(Message::Rotations)];
            if state.now >= state.next_reset {
                state.next_reset = model::next_reset(state.now);
                tasks.push(state.refresh_all(cx, false, true));
                if matches!(state.overlay, Some(Overlay::Calendar)) {
                    tasks.push(api::calendar().map(Message::CalendarData));
                }
            } else if !state.live && state.last_fallback.elapsed() >= FALLBACK_EVERY {
                state.last_fallback = Instant::now();
                tasks.push(state.refresh_all(cx, false, true));
            } else {
                if state.last_community.elapsed() >= COMMUNITY_EVERY {
                    tasks.push(state.community(cx));
                }
                if state.last_news.elapsed() >= NEWS_EVERY {
                    tasks.push(state.refresh_news(cx));
                }
            }
            tasks.push(state.tick());
            Task::batch(tasks)
        }
        Message::Started(r) => {
            if let Err(e) = r {
                cx.toast_problem(e);
            }
            Task::none()
        }
        Message::Rotations(r) => {
            for p in &r.problems {
                crate::log::warn("home", p.clone());
            }
            if !state.rotations_loaded && !r.problems.is_empty() {
                cx.toast_problem(r.problems.join("\n"));
            }
            let old = std::mem::replace(&mut state.rotations, r);
            let fresh = &mut state.rotations;
            fresh.server = fresh.server.take().or(old.server);
            fresh.d15 = fresh.d15.take().or(old.d15);
            fresh.mana = fresh.mana.take().or(old.mana);
            fresh.stampy = fresh.stampy.take().or(old.stampy);
            fresh.gardening = fresh.gardening.take().or(old.gardening);
            state.rotations_loaded = true;
            if state.wanted.as_deref() == Some("d15") {
                state.wanted = None;
                state.open_d15();
            }
            Task::none()
        }
        Message::SchedulesSoon(seq) => {
            if seq == state.schedules_seq {
                api::rotations().map(Message::Rotations)
            } else {
                Task::none()
            }
        }
        Message::Chaos(r) => {
            match r {
                Ok(c) => state.chaos = Some(c),
                Err(e) => crate::log::warn("home", format!("chaos chest: {e}")),
            }
            Task::none()
        }
        Message::Live(r) => {
            match r {
                Ok(s) => state.live = s.connected,
                Err(e) => crate::log::warn("home", format!("live feed status: {e}")),
            }
            Task::none()
        }
        Message::Release(r) => {
            match r {
                Ok(rel) => state.release = rel,
                Err(e) => crate::log::warn("home", format!("latest release: {e}")),
            }
            Task::none()
        }
        Message::Tab(p) => {
            state.tab = p;
            Task::none()
        }
        Message::Step(which, by) => {
            let id = match which {
                Carousel::Streams => view::STREAMS_ID,
                Carousel::News => view::NEWS_ID,
            };
            iced::widget::operation::scroll_by(iced::widget::Id::new(id), iced::widget::scrollable::AbsoluteOffset { x: by, y: 0.0 })
        }
        Message::Open(url) => {
            cx.open_url(url);
            Task::none()
        }
        Message::Collapse(s) => {
            if let Some(i) = Section::DEFAULT.iter().position(|x| *x == s) {
                state.collapsed[i] = !state.collapsed[i];
            }
            state.persist_sections(cx);
            Task::none()
        }
        Message::Move(s, by) => {
            state.order = model::moved(&state.order, s, by);
            state.persist_sections(cx);
            Task::none()
        }
        Message::DropSection(from, onto, after) => {
            state.order = model::dropped(&state.order, from, onto, after);
            state.persist_sections(cx);
            Task::none()
        }
        Message::ShopOffers => {
            state.show_shop = !state.show_shop;
            let v = state.show_shop;
            cx.edit_settings(|s| s.set(SHOP_KEY, json!(v)));
            Task::none()
        }
        Message::Category(c) => {
            state.category = c;
            cx.set_pref(CATEGORY_KEY, json!(state.category));
            Task::none()
        }
        Message::QuickEdit => {
            if !state.quick_custom_mode {
                state.quick_custom_mode = true;
                if state.quick_custom.is_empty() {
                    state.quick_custom = model::top_visited(&visits(cx.shared)).into_iter().map(|s| Some(s.to_string())).collect();
                }
            }
            state.quick_editing = true;
            state.quick_slot = None;
            state.persist_quick(cx);
            Task::none()
        }
        Message::QuickDone => {
            state.quick_editing = false;
            state.quick_slot = None;
            state.persist_quick(cx);
            Task::none()
        }
        Message::QuickAuto => {
            state.quick_custom_mode = false;
            state.quick_editing = false;
            state.quick_slot = None;
            state.persist_quick(cx);
            Task::none()
        }
        Message::QuickSlot(i) => {
            if state.quick_editing {
                state.quick_slot = if state.quick_slot == Some(i) { None } else { Some(i) };
            }
            Task::none()
        }
        Message::QuickSet(i, id) => {
            while state.quick_custom.len() < model::SLOTS {
                state.quick_custom.push(None);
            }
            state.quick_custom[i] = id.map(str::to_string);
            state.quick_slot = None;
            state.persist_quick(cx);
            Task::none()
        }
        Message::QuickGo(id) => {
            if let Some(tool) = model::tool(id) {
                cx.count_visit(tool.page);
                match tool.tab {
                    Some(tab) => cx.navigate_tab(tool.page, tab),
                    None => cx.navigate(tool.page),
                }
            }
            Task::none()
        }
        Message::DismissRelease => {
            if let Some(r) = &state.release {
                state.release_seen = r.tag.clone();
                cx.set_pref(WHATS_NEW_KEY, json!(r.tag));
            }
            Task::none()
        }
        Message::DismissSupport => {
            state.support_dismissed = true;
            cx.set_pref(SUPPORT_KEY, json!(true));
            Task::none()
        }
        Message::Support => {
            cx.navigate_tab(Page::About, "donate-hero");
            Task::none()
        }
        Message::Buffs(kind) => {
            let Some(server) = &state.rotations.server else { return Task::none() };
            let buff = if kind == BuffKind::Daily { &server.daily } else { &server.weekly };
            let name = if kind == BuffKind::Daily { tf("home.daily_name", &[("name", &t(&buff.name))]) } else { tf("home.weekly_name", &[("name", &t(&buff.name))]) };
            state.overlay = Some(Overlay::List(ListModal { title: tf("home.title_schedule", &[("title", &name)]), glyph: Icon::Sun, color: model::hex(&buff.color), rows: Vec::new(), loading: true, problem: None }));
            api::buff_file(if kind == BuffKind::Daily { "daily" } else { "weekly" }).map(move |r| Message::BuffFile(kind, r))
        }
        Message::BuffFile(kind, r) => {
            let current = state.rotations.server.as_ref().map(|s| s.weekly.name.clone()).unwrap_or_default();
            let now = state.now;
            if let Some(Overlay::List(m)) = &mut state.overlay {
                m.loading = false;
                match r {
                    Ok(file) => m.rows = if kind == BuffKind::Daily { model::daily_rows(&file, now) } else { model::weekly_rows(&file, &current) },
                    Err(e) => m.problem = Some(e),
                }
            }
            Task::none()
        }
        Message::Schedule(id) => {
            let cards = state.cards();
            let Some(card) = cards.iter().find(|c| c.id == id) else { return Task::none() };
            let rows = match card.kind {
                model::CardKind::D15 => {
                    state.open_d15();
                    return Task::none();
                }
                model::CardKind::Biome => {
                    let src = if id == "stampy" { state.rotations.stampy.as_ref() } else { state.rotations.mana.as_ref() };
                    src.map(|c| model::biome_rows(&c.future, state.now)).unwrap_or_default()
                }
                model::CardKind::Gardening => state.rotations.gardening.as_ref().map(|g| model::gardening_rows(g, state.now, state.zone())).unwrap_or_default(),
                model::CardKind::Merchant => return Task::none(),
            };
            state.overlay = Some(Overlay::List(ListModal { title: tf("home.upcoming_name_schedule", &[("name", &t(&card.name))]), glyph: view::card_icon(card.id), color: card.color, rows, loading: false, problem: None }));
            Task::none()
        }
        Message::D15 => {
            state.open_d15();
            Task::none()
        }
        Message::D15Names | Message::D15All | Message::D15Row(_) | Message::D15Col(_) | Message::D15Slot(..) => {
            if let Some(Overlay::D15 { rows, cols, slots, all, real_names, .. }) = &mut state.overlay {
                match message {
                    Message::D15Names => *real_names = !*real_names,
                    Message::D15All => *all = !*all,
                    Message::D15Row(r) => {
                        rows[r] = !rows[r];
                        let v = rows[r];
                        slots[r].iter_mut().for_each(|s| *s = v);
                    }
                    Message::D15Col(c) => cols[c] = !cols[c],
                    Message::D15Slot(r, c) => slots[r][c] = !slots[r][c],
                    _ => {}
                }
            }
            Task::none()
        }
        Message::Calendar => {
            state.overlay = Some(Overlay::Calendar);
            state.cal_events = None;
            api::calendar().map(Message::CalendarData)
        }
        Message::CalendarData(r) => {
            state.now = chrono::Utc::now().timestamp();
            state.cal_events = Some(r);
            state.rebuild_calendar();
            state.cal_center.set(true);
            Task::none()
        }
        Message::CalFilter(f) => {
            state.cal_filter = f;
            Task::none()
        }
        Message::CalTrove(on) => {
            if state.trove_time != on {
                state.trove_time = on;
                state.rebuild_calendar();
                state.cal_center.set(true);
            }
            Task::none()
        }
        Message::CalToday => {
            state.cal_center.set(true);
            Task::none()
        }
        Message::CalJump(target) => {
            match model::jump(&state.cal, target, state.now) {
                Some(left) => state.cal_scroll.set(calendar::scroll_to(left, 0.35, state.cal_width.get())),
                None => cx.toast_problem(t("home.no_timeline_entries_found_for_this_targe_018634")),
            }
            Task::none()
        }
        Message::Giveaways => {
            state.overlay = Some(Overlay::Giveaways);
            api::signed_in().map(Message::SignedIn)
        }
        Message::SignedIn(r) => match r {
            Ok(on) => {
                state.signed_in = Some(on);
                if on {
                    api::my_giveaways().map(Message::Mine)
                } else {
                    state.entered.clear();
                    Task::none()
                }
            }
            Err(e) => {
                crate::log::warn("home", format!("sign-in state: {e}"));
                state.signed_in = Some(false);
                Task::none()
            }
        },
        Message::Mine(r) => {
            if let Ok(ids) = r {
                state.entered = ids.into_iter().collect();
            }
            Task::none()
        }
        Message::Join(id) => {
            if state.signed_in != Some(true) {
                return update(state, Message::SignIn, cx);
            }
            if state.joining.is_some() || state.entered.contains(&id) {
                return Task::none();
            }
            state.joining = Some(id.clone());
            api::enter_giveaway(id.clone()).map(move |r| Message::Joined(id.clone(), r))
        }
        Message::Joined(id, r) => {
            state.joining = None;
            match r {
                Ok(e) if e.entered => {
                    state.entered.insert(id.clone());
                    if let (Some(n), Some(g)) = (e.entry_count, state.giveaways.data.iter_mut().find(|g| api::id_text(&g.id) == id)) {
                        g.entry_count = Some(n);
                    }
                    cx.toast(t("home.giveaways.entered_toast"));
                }
                Ok(_) => cx.toast_problem(t("home.giveaways.enter_failed")),
                Err(e) => cx.toast_problem(if e.is_empty() { t("home.giveaways.enter_failed") } else { e }),
            }
            Task::none()
        }
        Message::SignIn => {
            state.overlay = None;
            cx.navigate(Page::Account);
            Task::none()
        }
        Message::Close => {
            state.overlay = None;
            Task::none()
        }
    }
}

fn visits(shared: &Shared) -> serde_json::Map<String, Value> {
    shared.settings.pref(VISITS_KEY).and_then(Value::as_object).cloned().unwrap_or_default()
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    state.seen.set(state.seen.get() + 1);
    view::page(state, shared)
}


#[cfg(test)]
mod tests {
    use super::*;

    fn push(state: &mut State, payload: Value) {
        let shared = Shared::default();
        let mut cx = Cx::new(&shared);
        let _ = event(state, &Event::Js { name: api::ACTIVITY.to_string(), args: vec![payload] }, &mut cx);
    }

    #[test]
    fn home_activity_lands_and_shows() {
        let mut s = State::default();
        push(&mut s, json!({"success": true, "data": {"estimate": 1200, "estimate_24h": 5000.5, "estimate_7d": 9000, "window_end": 1792400000, "computed_at": null, "methodology": "m"}}));
        assert!(s.activity.error.is_none() && !s.activity.loading);
        let a = &s.activity.data[0];
        assert_eq!((a.estimate, a.estimate_24h, a.estimate_7d, a.window_end), (Some(1200.0), Some(5000.5), Some(9000.0), Some(1792400000.0)));
        assert_eq!(a.methodology.as_deref(), Some("m"));
    }

    #[test]
    fn home_activity_odd_field_types_still_show() {
        let mut s = State::default();
        push(&mut s, json!({"success": true, "data": {"estimate": "12", "estimate_24h": 50, "computed_at": "now", "methodology": {"k": 1}, "extra": [1]}}));
        assert!(s.activity.error.is_none());
        let a = &s.activity.data[0];
        assert_eq!((a.estimate, a.estimate_24h, a.estimate_7d, a.computed_at), (None, Some(50.0), None, None));
        assert!(a.methodology.is_none());
    }

    #[test]
    fn home_activity_404_hides_and_stops_asking() {
        let mut s = State::default();
        push(&mut s, json!({"success": false, "error": "404 Client Error: Not Found for url: https://api.aallyn.net/v1/activity/current", "code": "ACTIVITY_FETCH_FAILED"}));
        assert!(s.activity.error.is_some() && s.activity_disabled);
        let shared = Shared::default();
        let _ = s.refresh_activity(&Cx::new(&shared));
        assert!(s.activity.error.is_some() && !s.activity.loading);
    }

    #[test]
    fn home_activity_other_failure_hides_but_retries() {
        let mut s = State::default();
        push(&mut s, json!({"success": false, "error": "500 Server Error: Internal Server Error for url: x"}));
        assert!(s.activity.error.is_some() && !s.activity_disabled);
    }
}
