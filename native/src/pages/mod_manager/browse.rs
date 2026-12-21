//! Mods Hub, Modpacks and Trovesaurus: paged remote listings with install actions, as in
//! web/js/mod_manager/{mods_hub, modpacks, trovesaurus}.js.

use std::time::Duration;

use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, ContentFit, Element, Length, Size, Task};
use serde_json::{json, Value};

use super::api::{self, Card, PackVariant, Variant};
use super::installed::{pack_toast, url_component, variant_picker};
use super::logic;
use super::widgets::{self, btn, corner, ibtn, link, pick, Ask};
use super::{Message, Picture, Preview, State as Page, Tab, HUB};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::pages::{Cx, MenuItem, Shared};
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

const HUB_BASE: &str = "https://trove.aallyn.net/mods";
pub const SEARCH_ID: &str = "mod-browse-search";
const PROMO: &str = "promo_mods_hub_from_trovesaurus_v1";
const CELL: Size = Size { width: 240.0, height: 340.0 };
const GAP: f32 = 12.0;
const IMAGE_W: f32 = 214.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    Hub,
    Modpacks,
    Trovesaurus,
}

impl Source {
    fn pref(self) -> &'static str {
        match self {
            Source::Hub => "state_mods_hub",
            Source::Modpacks => "state_modpacks",
            Source::Trovesaurus => "state_trovesaurus",
        }
    }

    fn grid(self) -> &'static str {
        match self {
            Source::Hub => "mm-hub-grid",
            Source::Modpacks => "mm-packs-grid",
            Source::Trovesaurus => "mm-ts-grid",
        }
    }

    fn default_sort(self) -> &'static str {
        match self {
            Source::Hub => "popular",
            Source::Modpacks => "recent",
            Source::Trovesaurus => "hot",
        }
    }

    fn filter_key(self) -> &'static str {
        if self == Source::Trovesaurus {
            "selectedCategory"
        } else {
            "selectedTag"
        }
    }

    fn sorts(self) -> Vec<Choice> {
        let list: &[(&str, &str)] = match self {
            Source::Hub => &[
                ("popular", "mods_hub.sort_popular"),
                ("downloads", "mods_hub.sort_downloads"),
                ("stars", "mods_hub.sort_stars"),
                ("recent", "mods_hub.sort_recent"),
                ("new", "mods_hub.sort_new"),
                ("title", "mods_hub.sort_title"),
            ],
            Source::Modpacks => &[("recent", "modpacks.sort_recent"), ("downloads", "modpacks.sort_downloads"), ("new", "modpacks.sort_new"), ("title", "modpacks.sort_title")],
            Source::Trovesaurus => &[
                ("hot", "trovesaurus.hot_mods_default"),
                ("likes_desc", "trovesaurus.most_liked"),
                ("downloads_desc", "trovesaurus.most_downloaded"),
                ("date_desc", "trovesaurus.newest_first"),
                ("date_asc", "trovesaurus.oldest_first"),
            ],
        };
        list.iter().map(|(k, id)| Choice::new(*k, t(id))).collect()
    }

    fn filters(self, tags: &[String]) -> Vec<Choice> {
        match self {
            Source::Hub => std::iter::once(Choice::new("", t("mods_hub.all_categories"))).chain(tags.iter().map(|c| Choice::new(c, c.clone()))).collect(),
            Source::Trovesaurus => [
                ("", "trovesaurus.all_categories"),
                ("ui", "trovesaurus.ui_hud"),
                ("vfx", "trovesaurus.vfx"),
                ("mount", "common.mounts"),
                ("ally", "common.allies"),
                ("costume", "trovesaurus.costumes"),
                ("dragon", "common.dragons"),
            ]
            .iter()
            .map(|(k, id)| Choice::new(*k, t(id)))
            .collect(),
            Source::Modpacks => Vec::new(),
        }
    }

    fn no_game(self) -> String {
        t(if self == Source::Trovesaurus { "trovesaurus.could_not_automatically_detect_your_trov_34717f" } else { "mods_hub.could_not_detect_game" })
    }

    fn error_id(self) -> &'static str {
        if self == Source::Trovesaurus {
            "trovesaurus.error_error"
        } else {
            "mods_hub.error_error"
        }
    }
}

pub fn source_of(tab: Tab) -> Source {
    match tab {
        Tab::Modpacks => Source::Modpacks,
        Tab::Trovesaurus => Source::Trovesaurus,
        _ => Source::Hub,
    }
}

#[derive(Debug, Clone)]
enum Picker {
    Hub { key: String, name: String, installed: Option<String>, variants: Vec<Variant> },
    Pack { key: String, name: String, variants: Vec<PackVariant> },
}

#[derive(Debug, Default)]
pub struct State {
    init: bool,
    pub game: String,
    page: i64,
    max: i64,
    query: String,
    filter: String,
    sort: String,
    tags: Vec<String>,
    cards: Vec<Card>,
    loading: bool,
    error: Option<String>,
    token: u64,
    refreshing: bool,
    clearing: bool,
    at: Scroll,
    pub pending_search: Option<String>,
    picker: Option<Picker>,
    naming: Option<(String, String, bool)>,
    promo: bool,
    promo_done: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Game(Choice),
    Query(String),
    Search,
    Filter(Choice),
    Sort(Choice),
    Page(i64),
    Refresh,
    ClearCache,
    ClearCacheGo,
    Cleared(Result<(), String>),
    Sent(u64, Result<(), String>),
    InstallSent(String, Result<(), String>),
    Categories(Result<Vec<String>, String>),
    Scrolled(Scroll),
    Install(String),
    Variants(String, bool),
    HubVariants(String, bool, Result<Vec<Variant>, String>),
    PackVariants(String, bool, Result<Vec<PackVariant>, String>),
    PickHub(String),
    PickPack(Value),
    PickerClose,
    PackInstalled(String, Result<api::PackInstall, String>),
    Delete(String),
    DeleteGo(String),
    Deleted(String, Result<Option<String>, String>),
    Undo(String, String),
    Undone(String, Result<usize, String>),
    Menu(String),
    Image(String),
    Open(String),
    Author(String),
    Name(String),
    NameInput(String),
    NameSave,
    NameClose,
    Saved(String, Result<(), String>),
    PromoShow,
    PromoGo,
    PromoLater,
    PromoNever,
}

fn m(s: Source, x: Msg) -> Message {
    Message::Browse(s, x)
}

fn unknown(e: &str) -> String {
    if e.is_empty() {
        t("common.unknown_error_occurred")
    } else {
        e.to_string()
    }
}

/// Reads the saved page, search, filter and sort. The Mods Hub tag always starts empty.
pub fn restore(page: &mut Page, s: Source, shared: &Shared) {
    let saved = super::pref_obj(shared, s.pref());
    let st = page.browse(s);
    let text = |k: &str| saved.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
    st.page = saved.get("currentPage").and_then(Value::as_i64).unwrap_or(1).max(1);
    st.max = 1;
    st.query = text("searchQuery");
    st.filter = if s == Source::Trovesaurus { text("selectedCategory") } else { String::new() };
    st.sort = Some(text("selectedSort")).filter(|v| !v.is_empty()).unwrap_or_else(|| s.default_sort().to_string());
    st.game = text("selectedGame");
}

fn persist(st: &State, s: Source, cx: &mut Cx, last_game: bool) {
    let mut v = json!({ "currentPage": st.page, "searchQuery": st.query, "selectedSort": st.sort, "selectedGame": st.game });
    if s != Source::Modpacks {
        v[s.filter_key()] = json!(st.filter);
    }
    if last_game {
        let game = st.game.clone();
        cx.edit_settings(|set| {
            set.set("last_game_path", json!(game));
            set.set_pref(s.pref(), v);
        });
    } else {
        cx.set_pref(s.pref(), v);
    }
}

fn pick_game(page: &mut Page, s: Source, cx: &Cx) {
    let games = page.games.clone();
    let st = page.browse(s);
    if games.is_empty() {
        st.game.clear();
        return;
    }
    let last = if st.game.is_empty() { cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str).unwrap_or_default().to_string() } else { st.game.clone() };
    st.game = if games.iter().any(|g| g.path == last) {
        last
    } else {
        games.iter().find(|g| g.name.to_lowercase().contains("live")).unwrap_or(&games[0]).path.clone()
    };
}

/// The tab came on screen. The first time it picks an install and loads; later only a parked search reloads it.
pub fn activate(page: &mut Page, s: Source, cx: &mut Cx) -> Task<Message> {
    if !page.browse_ref(s).init {
        page.browse(s).init = true;
        pick_game(page, s, cx);
        let st = page.browse(s);
        if let Some(q) = st.pending_search.take() {
            st.query = q;
            st.page = 1;
        }
        let mut tasks = vec![fetch(st, s, st.page, false)];
        if s == Source::Hub {
            tasks.push(api::hub_categories().map(move |r| m(s, Msg::Categories(r))));
        }
        let dismissed = cx.shared.settings.pref(PROMO).and_then(Value::as_str) == Some("dismissed");
        if s == Source::Trovesaurus && HUB && !dismissed && !st.promo_done {
            st.promo_done = true;
            tasks.push(crate::core::after(Duration::from_millis(600)).map(move |_| m(s, Msg::PromoShow)));
        }
        return Task::batch(tasks);
    }
    let st = page.browse(s);
    if let Some(q) = st.pending_search.take() {
        st.query = q;
        st.page = 1;
        persist(st, s, cx, false);
        return fetch(st, s, 1, false);
    }
    Task::none()
}

/// A new scan of installs: keep the tab's install if it is still there.
pub fn games_changed(page: &mut Page, s: Source, cx: &mut Cx) -> Task<Message> {
    if !page.browse_ref(s).init {
        return Task::none();
    }
    let before = page.browse_ref(s).game.clone();
    if page.games.iter().any(|g| g.path == before) {
        return Task::none();
    }
    page.browse(s).game.clear();
    pick_game(page, s, cx);
    let st = page.browse(s);
    if st.game != before && s != Source::Modpacks {
        return fetch(st, s, 1, false);
    }
    Task::none()
}

fn fetch(st: &mut State, s: Source, page: i64, force: bool) -> Task<Message> {
    if st.game.is_empty() && s != Source::Modpacks {
        return Task::none();
    }
    st.loading = true;
    st.error = None;
    st.token += 1;
    let token = st.token;
    let page = page.max(1);
    let q = st.query.trim().to_string();
    let sent = match s {
        Source::Hub => api::hub_mods(page, q, st.filter.clone(), st.sort.clone(), st.game.clone(), token, force),
        Source::Modpacks => api::modpacks(page, q, st.sort.clone(), token),
        Source::Trovesaurus => api::trovesaurus_mods(page, q, st.filter.clone(), st.sort.clone(), st.game.clone(), token, force),
    };
    let sent = sent.map(move |r| m(s, Msg::Sent(token, r)));
    if page != st.page {
        st.at = Scroll::default();
        return Task::batch([sent, scroll_to_y(s.grid(), 0.0)]);
    }
    sent
}

fn token_matches(v: &Value, token: u64) -> bool {
    match v {
        Value::Null => true,
        Value::Number(n) => n.as_u64() == Some(token) || n.as_f64() == Some(token as f64),
        Value::String(x) => x == &token.to_string(),
        _ => false,
    }
}

/// Listings and install results core pushes back.
pub fn event(page: &mut Page, s: Source, event: &Event, cx: &mut Cx) -> Task<Message> {
    let (list_name, items, key, stars, install_name, install_key) = match s {
        Source::Hub => ("receive_mods_hub_mods", "mods", "ref", "stars", Some("receive_mods_hub_install_result"), "ref"),
        Source::Modpacks => ("receive_modpacks", "modpacks", "ref", "stars", None, ""),
        Source::Trovesaurus => ("receive_trovesaurus_mods", "mods", "id", "likes", Some("receive_install_result"), "mod_id"),
    };
    let st = page.browse(s);
    if let Some(Ok(v)) = event.js_arg::<Value>(list_name) {
        let l = api::listing(&v, items, key, stars);
        if !token_matches(&l.token, st.token) {
            return Task::none();
        }
        st.loading = false;
        match l.result {
            Ok((cards, p, max)) => {
                st.cards = cards;
                st.page = p;
                st.max = max;
                st.error = None;
                if st.refreshing {
                    cx.toast(t(match s {
                        Source::Hub => "mods_hub.refreshed_results",
                        Source::Modpacks => "modpacks.refreshed_results",
                        Source::Trovesaurus => "trovesaurus.refreshed_trovesaurus_results",
                    }));
                }
                persist(st, s, cx, false);
            }
            Err(e) => {
                st.cards.clear();
                st.error = Some(e);
            }
        }
        st.refreshing = false;
        return Task::none();
    }
    if let Some(name) = install_name {
        if let Some(Ok(v)) = event.js_arg::<Value>(name) {
            let r = api::install_result(&v, install_key);
            if let Some(c) = st.cards.iter_mut().find(|c| c.key.trim() == r.key) {
                c.installing = false;
                if r.result.is_ok() {
                    c.installed = true;
                    c.needs_update = false;
                    if r.branch.is_some() {
                        c.installed_branch = r.branch.clone();
                    }
                }
            }
            match r.result {
                Ok(()) => cx.toast(t("common.installed")),
                Err(e) => cx.toast_problem(tf(s.error_id(), &[("error", &e)])),
            }
            if page.installed.install == page.browse_ref(s).game {
                page.installed.mark_stale();
            }
        }
    }
    Task::none()
}

fn card_mut<'a>(st: &'a mut State, key: &str) -> Option<&'a mut Card> {
    st.cards.iter_mut().find(|c| c.key == key)
}

fn hub_install(st: &mut State, s: Source, key: &str, branch: Option<String>) -> Task<Message> {
    let game = st.game.clone();
    let Some(c) = card_mut(st, key) else { return Task::none() };
    c.installing = true;
    let k = key.to_string();
    match s {
        Source::Hub => api::install_hub(game, c.key.clone(), branch).map(move |r| m(s, Msg::InstallSent(k.clone(), r))),
        Source::Trovesaurus => api::install_trovesaurus(game, c.id.clone()).map(move |r| m(s, Msg::InstallSent(k.clone(), r))),
        Source::Modpacks => Task::none(),
    }
}

fn pack_install(st: &mut State, key: &str, variant: Value) -> Task<Message> {
    let game = st.game.clone();
    let Some(c) = card_mut(st, key) else { return Task::none() };
    c.installing = true;
    let k = key.to_string();
    api::install_modpack(game, c.handle.clone(), c.slug.clone(), variant).map(move |r| m(Source::Modpacks, Msg::PackInstalled(k.clone(), r)))
}

fn author_url(c: &Card) -> String {
    let handle = match &c.handle {
        Value::String(h) => h.trim().to_string(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    if handle.is_empty() {
        HUB_BASE.to_string()
    } else {
        format!("{HUB_BASE}/{}", url_component(&handle))
    }
}

fn id_text(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn ts_url(c: &Card) -> String {
    format!("https://trovesaurus.com/mod={}", id_text(&c.id))
}

fn ts_author_url(c: &Card) -> String {
    if c.author_id.trim().is_empty() {
        format!("https://trovesaurus.com/search?query={}", url_component(&c.author))
    } else {
        format!("https://trovesaurus.com/user={}", c.author_id)
    }
}

pub fn update(page: &mut Page, s: Source, msg: Msg, cx: &mut Cx) -> Task<Message> {
    let st = page.browse(s);
    match msg {
        Msg::Game(c) => {
            if c.key.is_empty() || c.key == st.game {
                return Task::none();
            }
            st.game = c.key;
            persist(st, s, cx, true);
            if s != Source::Modpacks {
                st.page = 1;
                return fetch(st, s, 1, false);
            }
        }
        Msg::Query(q) => {
            st.query = q;
            persist(st, s, cx, false);
        }
        Msg::Search => return fetch(st, s, 1, false),
        Msg::Filter(c) => {
            if c.key != st.filter {
                st.filter = c.key;
                st.page = 1;
                persist(st, s, cx, false);
                return fetch(st, s, 1, false);
            }
        }
        Msg::Sort(c) => {
            if c.key != st.sort {
                st.sort = c.key;
                st.page = 1;
                persist(st, s, cx, false);
                return fetch(st, s, 1, false);
            }
        }
        Msg::Page(p) => return fetch(st, s, p, false),
        Msg::Refresh => {
            if st.loading || st.refreshing || (st.game.is_empty() && s != Source::Modpacks) {
                return Task::none();
            }
            st.refreshing = true;
            let p = st.page;
            return fetch(st, s, p, s != Source::Modpacks);
        }
        Msg::ClearCache => {
            let message = t(if s == Source::Trovesaurus { "trovesaurus.clear_trovesaurus_cache_and_reload" } else { "mods_hub.clear_cache_confirm" });
            let a = Ask { title: t("common.clear_cache"), message, items: Vec::new(), confirm: t("common.clear"), danger: false, on_confirm: Message::Answer(Box::new(m(s, Msg::ClearCacheGo))), extra: None };
            super::ask(cx, a, None);
        }
        Msg::ClearCacheGo => {
            st.clearing = true;
            let task = if s == Source::Trovesaurus { api::clear_trovesaurus_cache() } else { api::clear_hub_cache() };
            return task.map(move |r| m(s, Msg::Cleared(r)));
        }
        Msg::Cleared(r) => {
            st.clearing = false;
            match r {
                Ok(()) => {
                    cx.toast(t(if s == Source::Trovesaurus { "trovesaurus.trovesaurus_cache_cleared" } else { "mods_hub.cache_cleared" }));
                    return fetch(st, s, 1, false);
                }
                Err(e) => cx.toast_problem(tf("common.failed_to_clear_cache_error", &[("error", &unknown(&e))])),
            }
        }
        Msg::Sent(token, r) => {
            if let Err(e) = r {
                if token == st.token {
                    st.loading = false;
                    st.refreshing = false;
                    st.cards.clear();
                    st.error = Some(unknown(&e));
                }
            }
        }
        Msg::InstallSent(key, r) => {
            if let Err(e) = r {
                if let Some(c) = card_mut(st, &key) {
                    c.installing = false;
                }
                cx.toast_problem(tf(s.error_id(), &[("error", &unknown(&e))]));
            }
        }
        Msg::Categories(r) => st.tags = r.unwrap_or_default(),
        Msg::Scrolled(at) => st.at = at,
        Msg::Install(key) => {
            let Some(c) = st.cards.iter().find(|c| c.key == key).cloned() else { return Task::none() };
            if c.installing {
                return Task::none();
            }
            if st.game.is_empty() {
                cx.toast_problem(s.no_game());
                return Task::none();
            }
            match s {
                Source::Hub => {
                    if c.installed && c.needs_update {
                        return hub_install(st, s, &key, c.installed_branch.clone());
                    }
                    if c.installed {
                        return Task::none();
                    }
                    return update(page, s, Msg::Variants(key, false), cx);
                }
                Source::Trovesaurus => {
                    if c.installed && !c.needs_update {
                        return Task::none();
                    }
                    return hub_install(st, s, &key, None);
                }
                Source::Modpacks => {
                    if c.variant_count.max(1.0) <= 1.0 {
                        return pack_install(st, &key, c.default_variant.clone());
                    }
                    return update(page, s, Msg::Variants(key, false), cx);
                }
            }
        }
        Msg::Variants(key, force) => {
            if st.game.is_empty() {
                cx.toast_problem(s.no_game());
                return Task::none();
            }
            let Some(c) = card_mut(st, &key) else { return Task::none() };
            if c.installing {
                return Task::none();
            }
            c.installing = true;
            let k = key.clone();
            return match s {
                Source::Hub => api::hub_variants(c.key.clone()).map(move |r| m(s, Msg::HubVariants(k.clone(), force, r))),
                Source::Modpacks => api::pack_variants(c.handle.clone(), c.slug.clone()).map(move |r| m(s, Msg::PackVariants(k.clone(), force, r))),
                Source::Trovesaurus => Task::none(),
            };
        }
        Msg::HubVariants(key, force, r) => {
            let Some(c) = card_mut(st, &key) else { return Task::none() };
            c.installing = false;
            match r {
                Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
                Ok(v) if v.is_empty() => cx.toast_problem(t("mods_hub.no_releases")),
                Ok(v) if v.len() == 1 && !force => {
                    let branch = v[0].branch.clone();
                    return hub_install(st, s, &key, Some(branch));
                }
                Ok(variants) => {
                    let installed = if c.installed { c.installed_branch.clone() } else { None };
                    st.picker = Some(Picker::Hub { key: key.clone(), name: c.name.clone(), installed, variants });
                }
            }
        }
        Msg::PackVariants(key, force, r) => {
            let Some(c) = card_mut(st, &key) else { return Task::none() };
            c.installing = false;
            match r {
                Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
                Ok(v) if v.is_empty() => cx.toast_problem(t("modpacks.empty")),
                Ok(v) if v.len() == 1 && !force => {
                    let name = v[0].name.clone();
                    return pack_install(st, &key, name);
                }
                Ok(variants) => st.picker = Some(Picker::Pack { key: key.clone(), name: c.name.clone(), variants }),
            }
        }
        Msg::PickHub(branch) => {
            if let Some(Picker::Hub { key, .. }) = st.picker.take() {
                return hub_install(st, s, &key, Some(branch));
            }
        }
        Msg::PickPack(name) => {
            if let Some(Picker::Pack { key, .. }) = st.picker.take() {
                return pack_install(st, &key, name);
            }
        }
        Msg::PickerClose => st.picker = None,
        Msg::PackInstalled(key, r) => {
            if let Some(c) = card_mut(st, &key) {
                c.installing = false;
            }
            match r {
                Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
                Ok(p) => {
                    pack_toast(p, cx);
                    if page.installed.install == page.browse_ref(s).game {
                        page.installed.mark_stale();
                    }
                }
            }
        }
        Msg::Delete(key) => {
            let Some(c) = st.cards.iter().find(|c| c.key == key) else { return Task::none() };
            if c.deleting {
                return Task::none();
            }
            if !c.installed {
                cx.toast_problem(t(if s == Source::Trovesaurus { "trovesaurus.this_mod_is_not_installed" } else { "mods_hub.this_mod_is_not_installed" }));
                return Task::none();
            }
            if st.game.is_empty() {
                cx.toast_problem(t(if s == Source::Trovesaurus { "trovesaurus.select_a_game_installation_first" } else { "mods_hub.select_game_first" }));
                return Task::none();
            }
            let a = Ask {
                title: t("common.delete_mod"),
                message: tf("common.are_you_sure_you_want_to_permanently_del_7a0256", &[("name", &c.name)]),
                items: Vec::new(),
                confirm: t("common.delete"),
                danger: true,
                on_confirm: Message::Answer(Box::new(m(s, Msg::DeleteGo(key)))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::DeleteGo(key) => {
            let game = st.game.clone();
            let Some(c) = card_mut(st, &key) else { return Task::none() };
            c.deleting = true;
            let k = key.clone();
            let task = if s == Source::Trovesaurus { api::delete_trovesaurus_installed(game, c.id.clone()) } else { api::delete_hub_installed(game, c.key.clone()) };
            return task.map(move |r| m(s, Msg::Deleted(k.clone(), r)));
        }
        Msg::Deleted(key, r) => {
            let Some(c) = card_mut(st, &key) else { return Task::none() };
            c.deleting = false;
            match r {
                Err(e) => cx.toast_problem(tf("common.failed_to_delete_mod_error", &[("error", &unknown(&e))])),
                Ok(token) => {
                    c.installed = false;
                    c.needs_update = false;
                    let text = tf("common.deleted_name", &[("name", &c.name)]);
                    match token {
                        Some(tok) => cx.toast_undo(text, m(s, Msg::Undo(key, tok))),
                        None => cx.toast(text),
                    }
                    if page.installed.install == page.browse_ref(s).game {
                        page.installed.mark_stale();
                    }
                }
            }
        }
        Msg::Undo(key, token) => return api::undo_delete(vec![token]).map(move |r| m(s, Msg::Undone(key.clone(), r))),
        Msg::Undone(key, r) => match r {
            Ok(0) => {
                if let Some(c) = card_mut(st, &key) {
                    c.installed = true;
                }
                cx.toast(t("common.deletion_undone"));
            }
            Ok(_) => cx.toast_problem(tf("common.undo_failed_error", &[("error", &t("common.unknown_error_occurred"))])),
            Err(e) => cx.toast_problem(tf("common.undo_failed_error", &[("error", &unknown(&e))])),
        },
        Msg::Menu(key) => {
            let Some(c) = st.cards.iter().find(|c| c.key == key) else { return Task::none() };
            let k = || key.clone();
            let mut items = Vec::new();
            match s {
                Source::Hub | Source::Trovesaurus => {
                    if !c.installed || c.needs_update {
                        let caption = if c.needs_update { "native.mod_manager.menu_update_mod" } else { "native.mod_manager.menu_install_mod" };
                        items.push(MenuItem::new(t(caption), m(s, Msg::Install(k()))).icon(if c.needs_update { Icon::RotateLeft } else { Icon::Plus }));
                        if s == Source::Trovesaurus {
                            items.push(MenuItem::separator());
                        }
                    }
                    if s == Source::Hub {
                        let caption = if c.installed { "native.mod_manager.menu_switch_variant" } else { "native.mod_manager.menu_choose_variant" };
                        items.push(MenuItem::new(t(caption), m(s, Msg::Variants(k(), true))).icon(Icon::Cubes));
                        items.push(MenuItem::separator());
                        items.push(MenuItem::new(t("native.mod_manager.menu_view_hub"), m(s, Msg::Open(c.page_url.clone()))).icon(Icon::External));
                    } else {
                        items.push(MenuItem::new(t("common.view_on_trovesaurus"), m(s, Msg::Open(ts_url(c)))).icon(Icon::External));
                    }
                    items.push(MenuItem::new(t("native.mod_manager.menu_copy_name"), Message::Copy(c.name.clone())).icon(Icon::Copy));
                }
                Source::Modpacks => {
                    items.push(MenuItem::new(t("native.mod_manager.menu_install_pack"), m(s, Msg::Install(k()))).icon(Icon::Plus));
                    if c.variant_count > 1.0 {
                        items.push(MenuItem::new(t("native.mod_manager.menu_choose_variant"), m(s, Msg::Variants(k(), true))).icon(Icon::Cubes));
                    }
                    items.push(MenuItem::new(t("profiles.save_as_profile"), m(s, Msg::Name(k()))).icon(Icon::Star));
                    items.push(MenuItem::separator());
                    items.push(MenuItem::new(t("native.mod_manager.menu_view_packs"), m(s, Msg::Open(c.page_url.clone()))).icon(Icon::External));
                    items.push(MenuItem::new(t("native.mod_manager.menu_copy_pack_name"), Message::Copy(c.name.clone())).icon(Icon::Copy));
                }
            }
            cx.menu(items);
        }
        Msg::Image(key) => {
            let Some(c) = st.cards.iter().find(|c| c.key == key) else { return Task::none() };
            if c.image.is_empty() {
                return Task::none();
            }
            let link = match s {
                Source::Hub => (!c.page_url.is_empty()).then(|| (t("mods_hub.view_on_hub"), c.page_url.clone())),
                Source::Modpacks => (!c.page_url.is_empty()).then(|| (t("modpacks.view_on_hub"), c.page_url.clone())),
                Source::Trovesaurus => Some((t("common.view_on_trovesaurus"), ts_url(c))),
            };
            page.preview = Some(Preview { picture: Picture::Remote(Src::Remote(c.image.clone())), caption: c.name.clone(), link });
        }
        Msg::Open(url) => {
            if !url.is_empty() {
                cx.open_url(url);
            }
        }
        Msg::Author(key) => {
            if let Some(c) = st.cards.iter().find(|c| c.key == key) {
                cx.open_url(if s == Source::Trovesaurus { ts_author_url(c) } else { author_url(c) });
            }
        }
        Msg::Name(key) => {
            if let Some(c) = st.cards.iter().find(|c| c.key == key) {
                st.naming = Some((key.clone(), c.name.clone(), false));
                return focus_field(NAME_INPUT);
            }
        }
        Msg::NameInput(v) => {
            if let Some(n) = st.naming.as_mut() {
                n.1 = v;
            }
        }
        Msg::NameSave => {
            let Some((key, value, saving)) = st.naming.as_mut() else { return Task::none() };
            let name = value.trim().to_string();
            if name.is_empty() || *saving {
                return Task::none();
            }
            let Some(c) = st.cards.iter().find(|c| c.key == *key) else { return Task::none() };
            *saving = true;
            let (handle, slug, variant) = (c.handle.clone(), c.slug.clone(), c.default_variant.clone());
            let n = name.clone();
            return api::save_pack_as_profile(handle, slug, variant, name).map(move |r| m(s, Msg::Saved(n.clone(), r)));
        }
        Msg::NameClose => st.naming = None,
        Msg::Saved(name, r) => match r {
            Err(e) => {
                if let Some(n) = st.naming.as_mut() {
                    n.2 = false;
                }
                cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))]));
            }
            Ok(()) => {
                st.naming = None;
                cx.toast(tf("profiles.saved", &[("name", &name)]));
                return super::installed::load_profiles();
            }
        },
        Msg::PromoShow => {
            if page.tab == Tab::Trovesaurus {
                page.browse(s).promo = true;
            }
        }
        Msg::PromoGo => {
            st.promo = false;
            return super::update(page, Message::Tab(Tab::Hub), cx);
        }
        Msg::PromoLater => st.promo = false,
        Msg::PromoNever => {
            st.promo = false;
            cx.set_pref(PROMO, json!("dismissed"));
        }
    }
    Task::none()
}

const NAME_INPUT: &str = "mm-pack-profile-name";

// --- View --------------------------------------------------------------------------------

pub fn view<'a>(page: &'a Page, s: Source) -> Element<'a, Message> {
    let st = page.browse_ref(s);
    let intro = t(match s {
        Source::Hub => "mods_hub.discover_copy",
        Source::Modpacks => "modpacks.discover_copy",
        Source::Trovesaurus => "common.discover_and_install_mods_directly_from_a5845b",
    });
    let mut extra = vec![widgets::ibtn(
        Kind::Secondary,
        Icon::Refresh,
        t("common.refresh_install_state"),
        (!st.loading && !st.refreshing && (s == Source::Modpacks || !st.game.is_empty())).then(|| m(s, Msg::Refresh)),
    )];
    if s != Source::Modpacks {
        let name = t(if s == Source::Trovesaurus { "common.clear_trovesaurus_cache" } else { "mods_hub.clear_cache" });
        extra.push(ibtn(Kind::Secondary, Icon::Broom, name, (!st.clearing).then(|| m(s, Msg::ClearCache))));
    }
    let empty_game = if s == Source::Trovesaurus { "trovesaurus.auto_detecting" } else { "mods_hub.auto_detecting" };
    let head = column![muted(intro), super::install_row(&page.games, &st.game, empty_game, move |c| m(s, Msg::Game(c)), extra)].spacing(S2);

    let placeholder = t(match s {
        Source::Hub => "mods_hub.search_placeholder",
        Source::Modpacks => "modpacks.search_placeholder",
        Source::Trovesaurus => "common.search_by_name_author_or_id",
    });
    let search = field(&placeholder, &st.query, Some(move |q| m(s, Msg::Query(q)))).id(SEARCH_ID).on_submit(m(s, Msg::Search)).width(Length::Fill);
    let mut bar = row![search].spacing(CONTROL_GAP).align_y(Alignment::Center);
    if s != Source::Modpacks {
        bar = bar.push(pick(s.filters(&st.tags), &st.filter, Length::Fixed(180.0), move |c| m(s, Msg::Filter(c))));
    }
    bar = bar
        .push(pick(s.sorts(), &st.sort, Length::Fixed(200.0), move |c| m(s, Msg::Sort(c))))
        .push(btn(Kind::Primary, Some(Icon::Search), t("common.search"), None, (!st.loading).then(|| m(s, Msg::Search))));

    let body: Element<'a, Message> = if st.loading {
        loading_state(t(match s {
            Source::Hub => "mods_hub.browsing",
            Source::Modpacks => "modpacks.browsing",
            Source::Trovesaurus => "common.browsing_trovesaurus",
        }))
    } else if let Some(e) = &st.error {
        widgets::state_line(e.clone(), true)
    } else if st.cards.is_empty() {
        widgets::state_line(
            t(match s {
                Source::Hub => "mods_hub.no_mods",
                Source::Modpacks => "modpacks.no_modpacks",
                Source::Trovesaurus => "common.no_mods_found_matching_your_search",
            }),
            false,
        )
    } else {
        virtual_grid_flat(Grid::new(s.grid(), CELL, GAP), st.cards.len(), st.at, move |i| mod_card(st, s, i), move |at| m(s, Msg::Scrolled(at)))
    };
    column![head, bar, container(body).height(Length::Fill).width(Length::Fill), widgets::pager(st.page, st.max.max(1), st.loading, move |p| m(s, Msg::Page(p)))]
        .spacing(S3)
        .height(Length::Fill)
        .into()
}

fn stat<'a>(g: Icon, value: f64, name: String, color: fn(&iced::Theme) -> iced::Color) -> Element<'a, Message> {
    tip(row![widgets::glyph(g, 13.0, color), label(logic::format_count(value))].spacing(S1).align_y(Alignment::Center), name)
}

fn mod_card<'a>(st: &'a State, s: Source, i: usize) -> Element<'a, Message> {
    let c = &st.cards[i];
    let key = || c.key.clone();
    let open_title = match s {
        Source::Hub => t("mods_hub.open_in_hub"),
        Source::Modpacks => t("modpacks.open_in_hub"),
        Source::Trovesaurus => t("common.open_in_trovesaurus"),
    };
    let url = if s == Source::Trovesaurus { ts_url(c) } else { c.page_url.clone() };
    let mut top = row![container(tip(link(c.name.clone(), FS_BODY, true, Some(m(s, Msg::Open(url)))), open_title)).width(Length::Fill).clip(true)].spacing(S1).align_y(Alignment::Center);
    if c.installed && s != Source::Modpacks {
        top = top.push(corner(Icon::Trash, t("common.delete_installed_mod"), true, (!c.deleting).then(|| m(s, Msg::Delete(key())))));
    }
    let author_tip = match s {
        Source::Trovesaurus if !c.author_id.is_empty() => tf("trovesaurus.view_author_profile", &[("author", &c.author)]),
        Source::Trovesaurus => tf("common.search_mods_by_author", &[("author", &c.author)]),
        _ => tf("mods_hub.view_author", &[("author", &c.author)]),
    };
    let author = container(tip(link(c.author.clone(), FS_LABEL, false, Some(m(s, Msg::Author(key())))), author_tip)).clip(true);

    let src = if c.image.is_empty() { Src::Bundled("assets/images/no_preview.png".into()) } else { Src::Remote(c.image.clone()) };
    let picture = iced::widget::button(container(images::image_fit(&src, IMAGE_W, 140.0, ContentFit::Contain)).center_x(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .on_press_maybe((!c.image.is_empty()).then(|| m(s, Msg::Image(key()))))
        .style(|_, _| iced::widget::button::Style { background: Some(iced::Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });

    let mut tags = row![].spacing(S1).align_y(Alignment::Center);
    if c.beta && s == Source::Hub {
        tags = tags.push(tip(pill(t("mods_hub.beta"), PillTone::Beta), t("mods_hub.beta_tip")));
    }
    for tag in c.tags.iter().take(3) {
        tags = tags.push(pill(tag.clone(), PillTone::Neutral));
    }

    let mut stats = row![stat(Icon::Download, c.downloads, t("common.downloads"), |_| SUCCESS)].spacing(S3).align_y(Alignment::Center);
    match s {
        Source::Hub => stats = stats.push(stat(Icon::Star, c.stars, t("mods_hub.stars"), |_| WARNING)),
        Source::Trovesaurus => stats = stats.push(stat(Icon::Heart, c.stars, t("common.likes"), |_| DANGER)),
        Source::Modpacks => {
            stats = stats.push(stat(Icon::Star, c.stars, t("modpacks.stars_label"), |_| WARNING)).push(stat(Icon::Cubes, c.mod_count, t("modpacks.mods_label"), accent));
            if c.variant_count > 1.0 {
                stats = stats.push(stat(Icon::Branch, c.variant_count, t("modpacks.variants_label"), |_| MUTED));
            }
        }
    }

    let (caption, g, kind, enabled) = if c.installing {
        (t("common.installing"), Icon::Refresh, Kind::Secondary, false)
    } else if s == Source::Modpacks {
        (t("common.install"), Icon::Download, Kind::Primary, true)
    } else if c.needs_update {
        (t("common.update"), Icon::Refresh, Kind::Primary, true)
    } else if c.installed {
        (t("common.installed"), Icon::Check, Kind::Secondary, false)
    } else {
        (t("common.install"), Icon::Download, Kind::Primary, true)
    };
    let mut actions = row![container(btn(kind, Some(g), caption, None, enabled.then(|| m(s, Msg::Install(key()))))).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
    match s {
        Source::Hub if c.installed => {
            let caption = c.installed_branch.clone().unwrap_or_else(|| t("mods_hub.switch_variant"));
            actions = actions.push(tip(btn(Kind::Secondary, Some(Icon::Branch), caption, None, (!c.installing).then(|| m(s, Msg::Variants(key(), true)))), t("mods_hub.switch_variant")));
        }
        Source::Modpacks => {
            actions = actions.push(tip(btn(Kind::Secondary, Some(Icon::Bookmark), t("profiles.profile"), None, (!c.installing).then(|| m(s, Msg::Name(key())))), t("profiles.save_as_profile")));
        }
        _ => {}
    }

    let col = column![top, author, Space::new().height(S1), tip(picture, t("common.click_to_enlarge_image")), container(tags).height(22).clip(true), stats, Space::new().height(Length::Fill), actions].spacing(S2);
    context_area(widgets::tile(col, widgets::Edge::None, false), m(s, Msg::Menu(key())))
}

/// The variant picker, the profile name prompt and the Mods Hub promotion.
pub fn overlays<'a>(page: &'a Page, base: Element<'a, Message>) -> Element<'a, Message> {
    let mut base = base;
    for s in [Source::Hub, Source::Modpacks, Source::Trovesaurus] {
        let st = page.browse_ref(s);
        if super::source_tab(s) != page.tab {
            continue;
        }
        match &st.picker {
            Some(Picker::Hub { name, installed, variants, .. }) => {
                base = variant_picker(base, name, variants, installed.as_deref(), move |b| m(s, Msg::PickHub(b)), m(s, Msg::PickerClose));
            }
            Some(Picker::Pack { name, variants, .. }) => {
                let mut list = Column::new().spacing(S2).push(muted(name.clone())).push(label(t("modpacks.choose_variant_hint")));
                for v in variants {
                    let meta = tf("modpacks.variant_mods", &[("available", &v.available_count.to_string()), ("count", &v.mod_count.to_string())]);
                    let head = row![widgets::glyph(Icon::Box, 14.0, |_| MUTED), body(v.label.clone()).font(weight(iced::font::Weight::Semibold))].spacing(S2).align_y(Alignment::Center);
                    let action = btn(Kind::Primary, Some(Icon::Download), t("common.install"), None, Some(m(s, Msg::PickPack(v.name.clone()))));
                    list = list.push(list_row(vec![column![head, label(meta)].spacing(2).width(Length::Fill).into(), action]));
                }
                let content = container(scroll(list).height(Length::Shrink)).max_height(420);
                base = modal(base, dialog(t("modpacks.choose_variant"), None, content, vec![], m(s, Msg::PickerClose), 560.0), m(s, Msg::PickerClose));
            }
            None => {}
        }
        if let Some((_, value, saving)) = &st.naming {
            let input = field(&t("profiles.name_placeholder"), value, Some(move |v| m(s, Msg::NameInput(v)))).id(NAME_INPUT).on_submit(m(s, Msg::NameSave)).width(Length::Fill);
            let ok = !value.trim().is_empty() && !saving;
            let actions = vec![
                btn(Kind::Secondary, None, t("common.cancel"), None, Some(m(s, Msg::NameClose))),
                btn(Kind::Primary, Some(Icon::Bookmark), if *saving { t("common.saving") } else { t("common.save") }, None, ok.then(|| m(s, Msg::NameSave))),
            ];
            base = modal(base, dialog(t("profiles.name_prompt_title"), None, input, actions, m(s, Msg::NameClose), 460.0), m(s, Msg::NameClose));
        }
        if st.promo {
            let content = column![body(t("mods_hub.promo_message")), btn(Kind::Ghost, None, t("mods_hub.promo_dont_show"), None, Some(m(s, Msg::PromoNever)))].spacing(S3);
            let actions = vec![
                btn(Kind::Secondary, None, t("mods_hub.promo_no"), None, Some(m(s, Msg::PromoLater))),
                btn(Kind::Primary, Some(Icon::ChevronRight), t("mods_hub.promo_yes"), None, Some(m(s, Msg::PromoGo))),
            ];
            base = modal(base, dialog(t("mods_hub.promo_title"), Some(Icon::Globe), content, actions, m(s, Msg::PromoLater), 460.0), m(s, Msg::PromoLater));
        }
    }
    base
}
