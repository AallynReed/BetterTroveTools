//! Codexes: nine game-file catalogs (web/views/codexes.html and web/views/codexes/*). One
//! generic view drives them all; `model` reads each codex's rows, `filter` its search and sorts.
//! View state lives in `ui_preferences.state_codexes` and `state_<codex>`, shared with the web app.

mod api;
mod filter;
mod model;
mod search;

use std::sync::Arc;

use iced::font::Weight;
use iced::widget::text::Span;
use iced::widget::{button as ibutton, column, container, rich_text, row, span, Column, Space};
use iced::{Alignment, Background, Color, Element, Font, Length, Shadow, Task};
use serde_json::{json, Map, Value};

use super::settings::Choice;
use super::{Cx, MenuItem, Shared};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use api::{Install, Loaded};
use filter::{Filters, Shown};
use model::{Codex, Data, Hue, Line, Row};

const STATE_KEY: &str = "state_codexes";
const PREFAB_MISSING: &str = "Prefabs directory was not found:";
const ALLIES_HINT: &str = "hint_allies_search_shortcuts_v1";

#[derive(Debug, Default)]
struct Slot {
    seq: u64,
    loading: bool,
    loaded: Option<Loaded>,
    error: Option<String>,
    stale: bool,
    /// Freed when the page was left: the next load keeps the scroll and the active result.
    resume: bool,
}

#[derive(Debug, Default)]
struct View {
    f: Filters,
    /// `currentPage` and `pageSize` from the web's snapshot, written back as they were.
    extra: Map<String, Value>,
    shown: Shown,
    at: Scroll,
    /// The search result Up and Down last moved to, as `activeResultIndex`.
    active: Option<usize>,
}

#[derive(Debug)]
pub struct State {
    tab: Codex,
    pinned: bool,
    hydrated: bool,
    /// A search handed over by `open_tab`, run once the page is open.
    pending_query: Option<String>,
    installs: Option<Vec<Install>>,
    game_path: String,
    slots: [Slot; 8],
    views: [View; 9],
    detail: Option<u32>,
    export_count: usize,
}

impl Default for State {
    fn default() -> Self {
        State {
            tab: Codex::Allies,
            pinned: false,
            pending_query: None,
            hydrated: false,
            installs: None,
            game_path: String::new(),
            slots: Default::default(),
            views: Default::default(),
            detail: None,
            export_count: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(Codex),
    Search(String),
    Facet(usize, Choice),
    StatPick(Choice),
    StatDrop(String),
    Ability(Choice),
    Install(Choice),
    OpenFolder,
    Folder(Result<(), String>),
    RefreshPaths,
    Installs(bool, Result<Vec<Install>, String>),
    More,
    Rebuild,
    Export,
    Exported(Result<Option<String>, String>),
    Loaded(Data, u64, Result<Loaded, String>),
    Scroll(Scroll),
    FocusSearch,
    Step(i64),
    Detail(Option<u32>),
    DismissHint,
}

// --- Per-codex description ------------------------------------------------------------------

fn tab_label(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "common.allies",
        Codex::Mounts => "common.mounts",
        Codex::Dragons => "common.dragons",
        Codex::Mementos => "codexes.mementos",
        Codex::Recipes => "codexes.recipes",
        Codex::Items => "codexes.items",
        Codex::Fish => "codexes.fish",
        Codex::Badges => "codexes.badges",
        Codex::Styles => "codexes.styles",
    }
}

const SEARCH_ID: &str = "codexes-search";

fn grid_id(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "codexes-allies",
        Codex::Mounts => "codexes-mounts",
        Codex::Dragons => "codexes-dragons",
        Codex::Mementos => "codexes-mementos",
        Codex::Recipes => "codexes-recipes",
        Codex::Items => "codexes-items",
        Codex::Fish => "codexes-fish",
        Codex::Badges => "codexes-badges",
        Codex::Styles => "codexes-styles",
    }
}

/// Card heights: the web's cards hug their content, a virtual grid needs one height, so long
/// cards clip and open whole on click.
fn cell_height(c: Codex) -> f32 {
    match c {
        Codex::Allies | Codex::Mounts | Codex::Dragons => 300.0,
        Codex::Recipes => 240.0,
        Codex::Items => 230.0,
        Codex::Fish | Codex::Styles | Codex::Badges => 200.0,
        Codex::Mementos => 180.0,
    }
}

fn placeholder(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "Search by name or keyword (e.g., 'Clownish' or 'nearby enemy')...",
        Codex::Mounts => "codexes.search_mounts_by_name_or_keyword",
        Codex::Dragons => "codexes.search_dragons_by_name_or_keyword",
        Codex::Mementos => "codexes.search_mementos_by_name_source_or_keywor_c3985b",
        Codex::Recipes => "codexes.search_recipes_by_name_output_ingredient_f12aee",
        Codex::Items => "common.search_items_by_name_category_unlock_or_f90793",
        Codex::Fish => "fish.search_fish_by_name_source_rarity_or_pat_5a5579",
        Codex::Badges => "badges.search_badges_by_name_group_tier_or_cate_d79c6f",
        Codex::Styles => "styles.search_styles_by_name_family_or_equipment",
    }
}

fn search_tip(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "allies.advanced_search_keywords_author_or_desig_fd88fe",
        Codex::Mounts => "mounts.advanced_search_keywords_author_or_desig_b06e09",
        Codex::Dragons => "dragons.advanced_search_keywords_author_or_desig_77bc84",
        Codex::Mementos => "mementos.advanced_search_keywords_author_or_desig_f51fd4",
        Codex::Recipes => "recipes.advanced_search_keywords_name_category_i_0c40f7",
        Codex::Items => "items.advanced_search_keywords_name_category_u_8576d1",
        Codex::Fish => "fish.advanced_search_keywords_name_source_rar_0fbf36",
        Codex::Badges => "badges.advanced_search_keywords_name_group_tier_c2b259",
        Codex::Styles => "styles.advanced_search_keywords",
    }
}

fn loading_text(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "allies.loading_allies_from_game_files_this_may_a6f76e",
        Codex::Mounts => "mounts.loading_mounts_from_game_files_this_may_fec15c",
        Codex::Dragons => "dragons.loading_dragons_from_game_files_this_may_161127",
        Codex::Mementos => "mementos.loading_mementos_from_game_files_this_ma_ec6571",
        Codex::Recipes => "recipes.loading_recipes_from_game_files_this_may_36ad2e",
        Codex::Items => "items.loading_items_from_game_files_this_may_t_b3c88b",
        Codex::Fish => "fish.loading_fish_from_game_files_this_may_ta_77e064",
        Codex::Badges => "badges.loading_badges_from_game_files_this_may_b999ae",
        Codex::Styles => "styles.loading_styles_from_game_files",
    }
}

fn shell_text(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "codexes.loading_ally_codex",
        Codex::Mounts => "codexes.loading_mount_codex",
        Codex::Dragons => "codexes.loading_dragon_codex",
        Codex::Mementos => "codexes.loading_memento_codex",
        Codex::Recipes => "codexes.loading_recipe_codex",
        Codex::Items => "codexes.loading_item_codex",
        Codex::Fish => "codexes.loading_fish_codex",
        Codex::Badges => "codexes.loading_badge_codex",
        Codex::Styles => "codexes.loading_style_codex",
    }
}

fn rebuild_tip(c: Codex) -> &'static str {
    match c {
        Codex::Allies => "allies.clear_ally_cache_and_rebuild_from_game_f_a1b0c1",
        Codex::Mounts | Codex::Dragons => "common.clear_mount_cache_and_rebuild_from_game_5376bd",
        Codex::Mementos => "mementos.clear_memento_cache_and_rebuild_from_gam_60c7d6",
        Codex::Recipes => "recipes.clear_recipe_cache_and_rebuild_from_game_3ae89a",
        Codex::Items => "items.clear_item_cache_and_rebuild_from_game_f_137d9b",
        Codex::Fish => "fish.clear_fish_cache_and_rebuild_from_game_f_5f668b",
        Codex::Badges => "badges.clear_badge_cache_and_rebuild_from_game_21eb39",
        Codex::Styles => "styles.clear_style_cache_and_rebuild",
    }
}

/// `(cached, stale, live)` source lines; badges and styles have no stale line.
fn source_texts(c: Codex) -> [&'static str; 3] {
    match c {
        Codex::Allies => ["allies.loaded_ally_data_from_cached_game_file_s_3ece41", "allies.loaded_ally_data_from_cache_refreshing_i_13cb40", "allies.loaded_ally_data_from_live_game_files"],
        Codex::Mounts => ["mounts.loaded_mount_data_from_cached_game_file_cbdfaa", "mounts.loaded_mount_data_from_cache_refreshing_b17149", "mounts.loaded_mount_data_from_live_game_files"],
        Codex::Dragons => ["dragons.loaded_dragon_data_from_cached_game_file_0c302e", "dragons.loaded_dragon_data_from_cache_refreshing_3ad980", "dragons.loaded_dragon_data_from_live_game_files"],
        Codex::Mementos => ["mementos.loaded_memento_data_from_cached_game_fil_232003", "mementos.loaded_memento_data_from_cache_refreshin_0ef26a", "mementos.loaded_memento_data_from_live_game_files"],
        Codex::Recipes => ["recipes.loaded_recipe_data_from_cached_game_file_b84260", "recipes.loaded_recipe_data_from_cache_refreshing_b7261a", "recipes.loaded_recipe_data_from_live_game_files"],
        Codex::Items => ["items.loaded_item_data_from_cached_game_file_s_3ebc82", "items.loaded_item_data_from_cache_refreshing_i_cd0a43", "items.loaded_item_data_from_live_game_files"],
        Codex::Fish => ["fish.loaded_fish_data_from_cached_game_file_s_1562da", "fish.loaded_fish_data_from_cache_refreshing_i_e9df1d", "fish.loaded_fish_data_from_live_game_files"],
        Codex::Badges => ["badges.loaded_badge_data_from_cached_game_file_a0e7e4", "", "badges.loaded_badge_data_from_live_game_files"],
        Codex::Styles => ["styles.loaded_style_data_from_cached_game_files", "", "styles.loaded_style_data_from_live_game_files"],
    }
}

fn shows_cache_age(c: Codex) -> bool {
    !matches!(c, Codex::Fish | Codex::Badges | Codex::Styles)
}

/// Pref names of the select filters, and the label each one carries.
fn facets(c: Codex) -> &'static [(&'static str, &'static str)] {
    match c {
        Codex::Allies | Codex::Mounts | Codex::Mementos | Codex::Recipes | Codex::Items => &[("selectedCategory", "common.category")],
        Codex::Dragons => &[],
        Codex::Fish => &[("selectedSource", "common.source"), ("selectedRarity", "common.rarity")],
        Codex::Badges => &[("selectedTier", "common.tier"), ("selectedCategory", "common.category")],
        Codex::Styles => &[("selectedFamily", "styles.family"), ("selectedMastery", "styles.mastery")],
    }
}

fn has_stats(c: Codex) -> bool {
    matches!(c, Codex::Allies | Codex::Mounts | Codex::Dragons)
}

// --- State ----------------------------------------------------------------------------------

impl State {
    fn slot(&self, d: Data) -> &Slot {
        &self.slots[d.index()]
    }

    fn view_of(&self, c: Codex) -> &View {
        &self.views[c.index()]
    }

    fn rows(&self, c: Codex) -> Option<&Arc<Vec<Row>>> {
        self.slot(c.data()).loaded.as_ref().map(|l| &l.rows)
    }

    fn refilter(&mut self, c: Codex) {
        let Some(rows) = self.rows(c).cloned() else {
            self.views[c.index()].shown = Shown::default();
            return;
        };
        let started = std::time::Instant::now();
        let view = &mut self.views[c.index()];
        view.shown = filter::shown(c, &rows, &view.f);
        if cfg!(debug_assertions) {
            crate::log::info("codexes", format!("{} filtered to {} of {} in {:.2} ms", c.key(), view.shown.idx.len(), rows.len(), started.elapsed().as_secs_f64() * 1000.0));
        }
    }

    /// A filter changed: back to the top, as the web returns to page 1.
    fn changed(&mut self, c: Codex) -> Task<Message> {
        self.refilter(c);
        let view = &mut self.views[c.index()];
        view.extra.insert("currentPage".into(), json!(1));
        view.at.y = 0.0;
        view.active = None;
        self.detail = None;
        iced::widget::operation::snap_to(iced::widget::Id::new(grid_id(c)), iced::widget::operation::RelativeOffset::START)
    }

    fn snapshot(&self, c: Codex) -> Value {
        let v = self.view_of(c);
        let mut m = Map::new();
        m.insert("searchQuery".into(), json!(v.f.search));
        for (i, (name, _)) in facets(c).iter().enumerate() {
            m.insert((*name).into(), json!(v.f.facets[i]));
        }
        if has_stats(c) {
            m.insert("selectedStat".into(), json!(v.f.stats));
        }
        if c == Codex::Allies {
            m.insert("selectedAbility".into(), json!(v.f.ability));
        }
        m.insert("currentPage".into(), v.extra.get("currentPage").cloned().unwrap_or(json!(1)));
        if matches!(c, Codex::Allies | Codex::Mounts) {
            m.insert("pageSize".into(), v.extra.get("pageSize").cloned().unwrap_or(json!(36)));
        }
        Value::Object(m)
    }

    fn page_snapshot(&self) -> Value {
        json!({ "activeTab": self.tab.key(), "selectedGamePath": self.game_path })
    }

    fn hydrate(&mut self, cx: &Cx) {
        let settings = &cx.shared.settings;
        if let Some(saved) = settings.pref(STATE_KEY) {
            if let (false, Some(tab)) = (self.pinned, saved.get("activeTab").and_then(Value::as_str).and_then(Codex::from_key)) {
                self.tab = tab;
            }
            if let Some(p) = saved.get("selectedGamePath").and_then(Value::as_str) {
                self.game_path = p.to_string();
            }
        }
        for c in Codex::ALL {
            let Some(saved) = settings.pref(&format!("state_{}", c.key())).and_then(Value::as_object) else { continue };
            let v = &mut self.views[c.index()];
            if let Some(q) = saved.get("searchQuery").and_then(Value::as_str) {
                v.f.search = q.to_string();
            }
            for (i, (name, _)) in facets(c).iter().enumerate() {
                if let Some(s) = saved.get(*name).and_then(Value::as_str) {
                    v.f.facets[i] = s.to_string();
                }
            }
            match saved.get("selectedStat") {
                Some(Value::Array(a)) => v.f.stats = a.iter().filter_map(Value::as_str).map(str::to_string).collect(),
                Some(Value::String(s)) if !s.is_empty() => v.f.stats = vec![s.clone()],
                Some(_) => v.f.stats.clear(),
                None => {}
            }
            v.f.stats.truncate(3);
            if let Some(a) = saved.get("selectedAbility").and_then(Value::as_str) {
                v.f.ability = a.to_string();
            }
            for k in ["currentPage", "pageSize"] {
                if let Some(x) = saved.get(k) {
                    v.extra.insert(k.into(), x.clone());
                }
            }
        }
    }

    fn ensure(&mut self, d: Data, lang: &str) -> Task<Message> {
        if self.installs.is_none() {
            return Task::none();
        }
        let slot = &self.slots[d.index()];
        let fresh = slot.loaded.as_ref().is_some_and(|l| l.lang == lang) && !slot.stale;
        if slot.loading || (fresh && slot.error.is_none()) || (slot.error.is_some() && !slot.stale) {
            return Task::none();
        }
        self.start(d, false, lang, false)
    }

    fn start(&mut self, d: Data, force: bool, lang: &str, clear_first: bool) -> Task<Message> {
        let slot = &mut self.slots[d.index()];
        slot.seq += 1;
        slot.loading = true;
        slot.error = None;
        slot.stale = false;
        let (seq, path, lang) = (slot.seq, self.game_path.clone(), lang.to_string());
        let task = if clear_first { api::clear(d).then(move |_| api::load(d, force, path.clone(), lang.clone())) } else { api::load(d, force, path, lang) };
        task.map(move |r| Message::Loaded(d, seq, r))
    }
}

/// Writes these prefs (and the last used install) in one settings save, if any differ.
fn save(cx: &mut Cx, prefs: Vec<(String, Value)>, last_path: Option<String>) {
    let s = &cx.shared.settings;
    let changed = prefs.iter().any(|(k, v)| s.pref(k) != Some(v)) || last_path.as_ref().is_some_and(|p| s.raw.get("last_game_path").and_then(Value::as_str) != Some(p.as_str()));
    if changed {
        cx.edit_settings(|s| {
            for (k, v) in prefs {
                s.set_pref(&k, v);
            }
            if let Some(p) = last_path {
                s.set("last_game_path", json!(p));
            }
        });
    }
}

/// Leaving the page frees the datasets; filters, tab and scroll stay for the way back.
pub fn closed(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    for slot in &mut state.slots {
        if slot.loaded.take().is_some() || slot.loading {
            slot.seq += 1;
            slot.loading = false;
            slot.resume = true;
        }
    }
    for view in &mut state.views {
        view.shown = Default::default();
    }
    state.detail = None;
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    let first = if !state.hydrated {
        state.hydrated = true;
        state.hydrate(cx);
        api::installs(false).map(|r| Message::Installs(false, r))
    } else {
        let lang = cx.shared.language.clone();
        state.ensure(state.tab.data(), &lang)
    };
    match state.pending_query.take() {
        Some(q) => Task::batch([first, update(state, Message::Search(q), cx)]),
        None => first,
    }
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    Codex::from_key(crate::pages::tab_query(tab).0).is_some()
}

pub fn open_tab(state: &mut State, tab: &str) {
    let (tab, query) = crate::pages::tab_query(tab);
    if let Some(c) = Codex::from_key(tab) {
        state.tab = c;
        state.pinned = true;
        state.pending_query = query;
    }
}

/// Allies and mounts rows carry translated text, so a language change rebuilds the open codex.
pub fn event(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    if let Event::Key { .. } = event {
        return key(state, event, cx);
    }
    let Event::SettingsSaved { .. } = event else { return Task::none() };
    let lang = cx.shared.language.clone();
    let d = state.tab.data();
    if state.slot(d).loaded.as_ref().is_some_and(|l| l.lang != lang) {
        return state.ensure(d, &lang);
    }
    Task::none()
}

/// Ctrl+F or / focuses the search; in Allies, Mounts and Dragons, Up and Down in the search step
/// through the results, as their web scripts do.
fn key(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    use iced::keyboard::key::Named;
    if state.detail.is_some() {
        return Task::none();
    }
    let stepping = matches!(state.tab, Codex::Allies | Codex::Mounts | Codex::Dragons);
    let find = state.tab != Codex::Styles;
    let message = match (event.key_char(), event.key_named()) {
        (Some(('f', mods, _)), _) if mods.command() && find => Message::FocusSearch,
        (Some(('/', _, false)), _) if find => Message::FocusSearch,
        (_, Some((Named::ArrowDown, _, true))) if stepping => Message::Step(1),
        (_, Some((Named::ArrowUp, _, true))) if stepping => Message::Step(-1),
        _ => return Task::none(),
    };
    update(state, message, cx)
}

fn sections(c: Codex, shown: &Shown) -> Vec<std::ops::Range<usize>> {
    if filter::grouped(c) {
        shown.groups.iter().map(|g| g.start..g.start + g.len).collect()
    } else {
        Vec::new()
    }
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    let lang = cx.shared.language.clone();
    let c = state.tab;
    match message {
        Message::Tab(tab) => {
            state.tab = tab;
            state.detail = None;
            save(cx, vec![(STATE_KEY.into(), state.page_snapshot())], None);
            let restore = iced::widget::operation::scroll_to(iced::widget::Id::new(grid_id(tab)), iced::widget::operation::AbsoluteOffset { x: None, y: Some(state.view_of(tab).at.y) });
            return Task::batch([state.ensure(tab.data(), &lang), restore]);
        }
        Message::Search(q) => {
            state.views[c.index()].f.search = q;
            return persist_and(state, cx, c);
        }
        Message::Facet(i, choice) => {
            state.views[c.index()].f.facets[i] = choice.key;
            return persist_and(state, cx, c);
        }
        Message::StatPick(choice) => {
            let stats = &mut state.views[c.index()].f.stats;
            if choice.key.is_empty() {
                stats.clear();
            } else if stats.contains(&choice.key) {
                return Task::none();
            } else if stats.len() >= 3 {
                cx.toast_problem(t("common.you_can_select_up_to_3_stats"));
                return Task::none();
            } else {
                stats.push(choice.key);
            }
            return persist_and(state, cx, c);
        }
        Message::StatDrop(key) => {
            state.views[c.index()].f.stats.retain(|s| *s != key);
            return persist_and(state, cx, c);
        }
        Message::Ability(choice) => {
            state.views[c.index()].f.ability = choice.key;
            return persist_and(state, cx, c);
        }
        Message::Install(choice) => {
            if choice.key == state.game_path {
                return Task::none();
            }
            state.game_path = choice.key.clone();
            save(cx, vec![(STATE_KEY.into(), state.page_snapshot())], (!choice.key.is_empty()).then_some(choice.key));
            for slot in &mut state.slots {
                slot.stale = true;
            }
            return state.ensure(c.data(), &lang);
        }
        Message::OpenFolder => {
            if !state.game_path.is_empty() {
                return api::open_folder(state.game_path.clone()).map(Message::Folder);
            }
        }
        Message::Folder(Err(_)) => cx.toast_problem(t("codexes.failed_to_open_folder")),
        Message::Folder(Ok(())) => {}
        Message::RefreshPaths => return api::installs(true).map(|r| Message::Installs(true, r)),
        Message::Installs(refresh, result) => {
            let list = match result {
                Ok(list) => list,
                Err(e) => {
                    crate::log::warn("codexes", format!("game path detection failed: {e}"));
                    cx.toast_problem(t("common.game_path_detection_failed"));
                    Vec::new()
                }
            };
            let last = cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str).unwrap_or_default().to_string();
            let before = state.game_path.clone();
            state.game_path = [before.clone(), last, list.first().map(|i| i.path.clone()).unwrap_or_default()]
                .into_iter()
                .find(|p| !p.is_empty() && list.iter().any(|i| i.path == *p))
                .unwrap_or_default();
            state.installs = Some(list);
            if refresh || state.game_path != before {
                for slot in &mut state.slots {
                    slot.stale = true;
                }
            }
            save(cx, vec![(STATE_KEY.into(), state.page_snapshot())], None);
            return state.ensure(c.data(), &lang);
        }
        Message::More => {
            let slot = state.slot(c.data());
            let busy = slot.loading || state.installs.is_none();
            let mut rebuild = MenuItem::new(t("common.rebuild_cache"), Message::Rebuild).icon(Icon::RotateLeft);
            let mut export = MenuItem::new(t("codexes.export_csv"), Message::Export).icon(Icon::List);
            if busy {
                rebuild = rebuild.disabled();
            }
            if busy || state.view_of(c).shown.idx.is_empty() {
                export = export.disabled();
            }
            cx.menu(vec![rebuild, export]);
        }
        Message::Rebuild => {
            if !state.slot(c.data()).loading {
                return state.start(c.data(), true, &lang, true);
            }
        }
        Message::Export => {
            let (Some(rows), idx) = (state.rows(c).cloned(), state.view_of(c).shown.idx.clone()) else { return Task::none() };
            if idx.is_empty() {
                cx.toast_problem(t("codexes.nothing_to_export_adjust_filters"));
                return Task::none();
            }
            state.export_count = idx.len();
            let name = format!("trove_{}_{}.csv", c.key(), chrono::Utc::now().format("%Y-%m-%d"));
            return api::save_csv(name, move || model::to_csv(c, &rows, &idx)).map(Message::Exported);
        }
        Message::Exported(Ok(Some(file))) => cx.toast(tf("codexes.exported_count_rows_to_filename", &[("count", &state.export_count.to_string()), ("filename", &file)])),
        Message::Exported(Ok(None)) => {}
        Message::Exported(Err(e)) => {
            crate::log::warn("codexes", format!("CSV export failed: {e}"));
            cx.toast_problem(t("codexes.csv_export_failed"));
        }
        Message::Loaded(d, seq, result) => {
            let slot = &mut state.slots[d.index()];
            if seq != slot.seq {
                return Task::none();
            }
            slot.loading = false;
            state.detail = None;
            match result {
                Ok(loaded) => {
                    crate::log::info("codexes", format!("{} loaded {} rows ({})", d.endpoint(), loaded.rows.len(), loaded.source));
                    slot.loaded = Some(loaded);
                }
                Err(e) => {
                    crate::log::warn("codexes", format!("{}: {e}", d.endpoint()));
                    slot.error = Some(e);
                }
            }
            if std::mem::take(&mut state.slots[d.index()].resume) {
                for codex in Codex::ALL.into_iter().filter(|x| x.data() == d) {
                    state.refilter(codex);
                }
                return Task::none();
            }
            let mut tasks = Vec::new();
            for codex in Codex::ALL.into_iter().filter(|x| x.data() == d) {
                state.refilter(codex);
                state.views[codex.index()].at.y = 0.0;
                state.views[codex.index()].active = None;
                tasks.push(iced::widget::operation::snap_to(iced::widget::Id::new(grid_id(codex)), iced::widget::operation::RelativeOffset::START));
            }
            return Task::batch(tasks);
        }
        Message::Scroll(at) => state.views[c.index()].at = at,
        Message::FocusSearch => return focus_field(SEARCH_ID),
        Message::Step(by) => {
            let v = &mut state.views[c.index()];
            let n = v.shown.idx.len();
            if n == 0 {
                v.active = None;
                return Task::none();
            }
            let next = (v.active.map_or(-1, |a| a as i64) + by).rem_euclid(n as i64) as usize;
            v.active = Some(next);
            let (task, y) = Grid::new(grid_id(c), iced::Size::new(340.0, cell_height(c)), SURFACE_GAP).reveal_in(next, &sections(c, &v.shown), v.at);
            v.at.y = y;
            return task;
        }
        Message::Detail(d) => state.detail = d,
        Message::DismissHint => cx.set_pref(ALLIES_HINT, serde_json::json!("dismissed")),
    }
    Task::none()
}

fn persist_and(state: &mut State, cx: &mut Cx, c: Codex) -> Task<Message> {
    let task = state.changed(c);
    save(cx, vec![(format!("state_{}", c.key()), state.snapshot(c))], None);
    task
}

// --- View -----------------------------------------------------------------------------------

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let accent = parse_hex(&shared.settings.accent()).unwrap_or(Color::from_rgb8(0x5e, 0xc6, 0xff));
    let tabs = tab_bar(Codex::ALL.iter().map(|c| (*c, Some(c.glyph()), t(tab_label(*c)))).collect(), state.tab, Message::Tab);
    let content: Element<'a, Message> = container(column![tabs, body(state, shared, accent)].spacing(SURFACE_GAP)).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into();
    let c = state.tab;
    match (state.detail, state.rows(c)) {
        (Some(i), Some(rows)) if (i as usize) < rows.len() => {
            let row = &rows[i as usize];
            let v = state.view_of(c);
            let card = container(scroll(card_body(row, &v.f, accent, true))).max_height(620.0);
            modal(content, dialog(row.name.clone(), None, card, vec![], Message::Detail(None), 560.0), Message::Detail(None))
        }
        _ => content,
    }
}

fn body<'a>(state: &'a State, shared: &'a Shared, accent: Color) -> El<'a, Message> {
    let c = state.tab;
    let slot = state.slot(c.data());
    let v = state.view_of(c);
    let mut col = Column::new().spacing(S3).width(Length::Fill).height(Length::Fill);
    col = col.push(toolbar(state));
    if c == Codex::Allies && shared.settings.pref(ALLIES_HINT).and_then(Value::as_str) != Some("dismissed") {
        col = col.push(
            row![label(t("common.shortcuts_ctrl_cmd_f_focus_search_arrow_14b197")).width(Length::Fill), icon_button(Icon::Close, t("common.hide_this_tip"), Some(Message::DismissHint))]
                .spacing(S2)
                .align_y(Alignment::Center),
        );
    }
    col = col.push(row![icon(Icon::Warning, 14.0, WARNING), label(t("common.extracted_data_is_inferred_from_game_pre_bddd97")).color(WARNING)].spacing(S2).align_y(Alignment::Center));
    let error = slot.error.as_deref().unwrap_or("");
    if error.contains(PREFAB_MISSING) {
        col = col.push(row![icon(Icon::Warning, 14.0, DANGER_INK), danger_text(error.to_string())].spacing(S2).align_y(Alignment::Center));
    }
    if state.installs.is_none() || (slot.loading && slot.loaded.is_none()) {
        let text = if state.installs.is_none() { t(shell_text(c)) } else { t(loading_text(c)) };
        return col.push(loading_state(text)).into();
    }
    col = col.push(filters_row(state));
    col = col.push(status_line(state));
    let Some(rows) = state.rows(c) else { return col.into() };
    let shown = &v.shown;
    let f = &v.f;
    let active = v.active;
    let grid = virtual_grid_id(
        Grid::new(grid_id(c), iced::Size::new(340.0, cell_height(c)), SURFACE_GAP),
        shown.idx.len(),
        sections(c, shown),
        v.at,
        move |g| group_header(c, &shown.groups[g]),
        move |i, _w| {
            let ri = shown.idx[i];
            cell_card(&rows[ri as usize], ri, f, accent, active == Some(i))
        },
        Message::Scroll,
    );
    col.push(grid).into()
}

fn toolbar(state: &State) -> El<'_, Message> {
    let c = state.tab;
    let v = state.view_of(c);
    let search = container(tip(search_field_id(Some(SEARCH_ID), &t(placeholder(c)), &v.f.search, Message::Search), t(search_tip(c)))).width(Length::Fill);
    let open = tip(button(Kind::Primary, Some(Icon::FolderOpen), t("common.open_folder"), (!state.game_path.is_empty()).then_some(Message::OpenFolder)), t("common.open_selected_game_folder"));
    let refresh = tip(button(Kind::Secondary, Some(Icon::RotateLeft), t("common.refresh_paths"), Some(Message::RefreshPaths)), t("common.refresh_detected_games"));
    let more = tip(button(Kind::Ghost, Some(Icon::ChevronDown), t("common.more_actions"), Some(Message::More)), t(rebuild_tip(c)));
    let top = row![search, open, refresh, more].spacing(CONTROL_GAP).align_y(Alignment::Center);
    card(column![top].spacing(S3)).into()
}

fn choice(key: &str, text: String) -> Choice {
    Choice { key: key.to_string(), text }
}

fn labelled<'a>(caption: String, control: El<'a, Message>) -> El<'a, Message> {
    column![label(caption), control].spacing(S1).into()
}

fn filters_row(state: &State) -> El<'_, Message> {
    let c = state.tab;
    let v = state.view_of(c);
    let mut items: Vec<El<'_, Message>> = Vec::new();
    let installs: Vec<Choice> = state.installs.iter().flatten().map(|i| choice(&i.path, tf("common.name_path", &[("name", &i.name), ("path", &i.path)]))).collect();
    let current = installs.iter().find(|o| o.key == state.game_path).cloned();
    items.push(labelled(t("common.game_installation"), select_width(installs, current, Length::Shrink, Message::Install)));
    let options = state.slot(c.data()).loaded.as_ref().map(|l| l.options.clone());
    if let Some(o) = &options {
        for (i, (_, caption)) in facets(c).iter().enumerate() {
            let list: Vec<Choice> = o.facets[i].iter().map(|(text, value)| choice(value, text.clone())).collect();
            let cur = list.iter().find(|x| x.key == v.f.facets[i]).cloned().or_else(|| (!v.f.facets[i].is_empty()).then(|| choice(&v.f.facets[i], model::tr(&v.f.facets[i]))));
            items.push(labelled(t(caption), select(list, cur, move |ch| Message::Facet(i, ch))));
        }
        if has_stats(c) {
            let all = choice("", t("common.all_stats"));
            let mut list = vec![all.clone()];
            list.extend(o.stats.iter().map(|(k, text)| choice(k, text.clone())));
            items.push(labelled(t("common.required_stats"), select(list, Some(all), Message::StatPick)));
        }
        if c == Codex::Allies {
            let list: Vec<Choice> = o.abilities.iter().map(|(text, key)| choice(key, text.clone())).collect();
            let cur = list.iter().find(|x| x.key == v.f.ability).cloned();
            items.push(labelled(t("allies.required_abilities"), select(list, cur, Message::Ability)));
        }
    }
    let mut col = column![wrap(items)].spacing(S2);
    if has_stats(c) && !v.f.stats.is_empty() {
        let o = options.as_deref();
        let chips: Vec<(String, String)> = v.f.stats.iter().map(|k| (k.clone(), o.and_then(|o| o.stats.iter().find(|(x, _)| x == k)).map_or_else(|| t(k), |(_, text)| text.clone()))).collect();
        col = col.push(multi_select(chips, &v.f.stats, Message::StatDrop));
    }
    col.into()
}

fn status_line(state: &State) -> El<'_, Message> {
    let c = state.tab;
    let slot = state.slot(c.data());
    let v = state.view_of(c);
    let q = v.f.search.trim().chars().count();
    let error = slot.error.as_deref().filter(|e| !e.contains(PREFAB_MISSING));
    let left: El<'_, Message> = if slot.loading {
        row![icon(Icon::RotateLeft, 14.0, MUTED), label(t(loading_text(c)))].spacing(S2).align_y(Alignment::Center).into()
    } else if let Some(e) = error {
        row![icon(Icon::Warning, 14.0, DANGER_INK), danger_text(e.to_string())].spacing(S2).align_y(Alignment::Center).into()
    } else if q > 0 && q < 3 {
        row![icon(Icon::Info, 14.0, WARNING), label(t("common.minimum_3_characters_to_search")).color(WARNING)].spacing(S2).align_y(Alignment::Center).into()
    } else {
        label(summary(c, &v.shown, state.rows(c).map_or(0, |r| r.len()))).color(INK).into()
    };
    row![container(left).width(Length::Fill), label(source_line(c, slot))].spacing(S3).align_y(Alignment::Center).into()
}

fn summary(c: Codex, shown: &Shown, total: usize) -> String {
    let count = shown.idx.len();
    let from = if count == 0 { "0" } else { "1" };
    let (count_s, total_s) = (count.to_string(), total.to_string());
    let id = match c {
        Codex::Allies => "allies.showing_from_to_of_count_filtered_allies_4758ac",
        Codex::Mounts => "mounts.showing_from_to_of_count_filtered_mounts_a5a1ed",
        Codex::Dragons => "dragons.showing_from_to_of_count_filtered_dragon_c3b43a",
        Codex::Mementos => "mementos.showing_from_to_of_count_filtered_mement_8cd7ff",
        Codex::Recipes => "recipes.showing_from_to_of_count_filtered_recipe_0145d9",
        Codex::Items => "items.showing_from_to_of_count_filtered_items_51a2ed",
        Codex::Fish => "fish.showing_groups_from_to_of_gcount_count_f_dab94f",
        Codex::Badges => "badges.showing_groups_from_to_of_gcount_count_b_2bd8ed",
        Codex::Styles => "styles.showing_summary",
    };
    if filter::grouped(c) {
        let g = shown.groups.len().to_string();
        let from = if shown.groups.is_empty() { "0" } else { "1" };
        tf(id, &[("from", from), ("to", &g), ("gcount", &g), ("count", &count_s), ("total", &total_s), ("mastery", &shown.mastery.to_string())])
    } else {
        tf(id, &[("from", from), ("to", &count_s), ("count", &count_s), ("total", &total_s)])
    }
}

fn source_line(c: Codex, slot: &Slot) -> String {
    let Some(l) = &slot.loaded else { return String::new() };
    let [cached, stale, live] = source_texts(c);
    let id = match l.source.as_str() {
        "game-cache" => cached,
        "game-cache-stale" => stale,
        "game-live" => live,
        _ => "",
    };
    if id.is_empty() {
        return String::new();
    }
    let mut text = t(id);
    if shows_cache_age(c) && l.source == "game-cache" {
        if let Some(age) = l.age_seconds {
            let hours = (age / 3600.0).floor() as i64;
            if hours > 0 {
                text.push_str(&format!(" {}: {hours}h.", t("common.cache_age")));
            }
        }
    }
    text
}

fn group_header(c: Codex, g: &filter::Group) -> El<'_, Message> {
    let meta = match c {
        Codex::Fish => format!("{} {}", g.len, t("fish.fish")),
        Codex::Badges => format!("{} {} \u{b7} {} {}", g.len, t("badges.badges"), g.mastery, t("badges.mastery")),
        _ => format!("{} {} \u{b7} {} {}", g.len, t("styles.styles"), g.mastery, t("styles.mastery")),
    };
    column![row![heading(model::tr(&g.label)).width(Length::Fill), label(meta)].spacing(S3).align_y(Alignment::Center), divider()].spacing(S2).into()
}

// --- Cards ----------------------------------------------------------------------------------

fn hue(h: Hue, accent: Color) -> Color {
    match h {
        Hue::Muted => MUTED,
        Hue::Accent => accent,
        Hue::Warning => WARNING,
        Hue::Success => SUCCESS,
        Hue::Danger => DANGER_INK,
        Hue::Fixed(c) => c,
    }
}

/// Text with the search query marked, as the web's `highlightSearch`.
fn marked<'a>(text: &'a str, query: &str, size: f32, color: Color, w: Weight, accent: Color) -> El<'a, Message> {
    let spans: Vec<Span<'a, (), Font>> = search::runs(text, query)
        .into_iter()
        .map(|(r, on)| {
            let s: Span<'a, (), Font> = span(&text[r]).color(color).font(weight(w));
            if on {
                s.color(INK).background(Background::Color(alpha(accent, 0.2))).border(border(Color::TRANSPARENT, 3.0))
            } else {
                s
            }
        })
        .collect();
    rich_text(spans).size(size).line_height(1.4).font(font()).into()
}

fn image_box<'a>(row: &Row) -> El<'a, Message> {
    match &row.image {
        Some(url) => images::image(&Src::Remote(url.clone()), 48.0, 48.0),
        None => container(icon(Icon::Image, 20.0, PLACEHOLDER))
            .center(Length::Fixed(48.0))
            .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() })
            .into(),
    }
}

fn card_body<'a>(row: &'a Row, f: &'a Filters, accent: Color, full: bool) -> El<'a, Message> {
    let q = f.search.as_str();
    let mut title = Column::new().spacing(2).width(Length::Fill);
    title = title.push(marked(&row.name, q, FS_HEADING, INK, Weight::Semibold, accent));
    let k = &row.kicker;
    let k_color = if k.faded { alpha(MUTED, 0.7) } else { hue(k.hue, accent) };
    let mut kicker = row![].spacing(S1).align_y(Alignment::Center);
    if let Some(g) = k.icon {
        kicker = kicker.push(icon(g, 12.0, k_color));
    }
    kicker = kicker.push(label(k.text.clone()).color(k_color));
    title = title.push(kicker);
    if !row.makes.is_empty() {
        title = title.push(label(row.makes.clone()).color(accent));
    }
    if !row.designer.is_empty() {
        title = title.push(row![icon(Icon::Pen, 12.0, MUTED), marked(&row.designer, q, FS_LABEL, MUTED, Weight::Normal, accent)].spacing(S1).align_y(Alignment::Center));
    }
    let head = row![image_box(row), title].spacing(S3).align_y(Alignment::Start);

    let mut main = Column::new().spacing(S2).width(Length::Fill);
    if let Some(m) = &row.meta {
        let h = hue(m.hue, accent);
        main = main.push(
            container(row![micro(m.label.clone(), h), marked(&m.value, q, FS_LABEL, INK, Weight::Normal, accent)].spacing(S2).align_y(Alignment::Center))
                .padding([4, 8])
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(alpha(h, 0.08))), border: border(alpha(h, 0.2), RADIUS_CONTROL), ..Default::default() }),
        );
    }
    if !row.desc.is_empty() {
        main = main.push(marked(&row.desc, q, FS_BODY, MUTED, Weight::Normal, accent));
    }
    if !row.path.is_empty() {
        main = main.push(marked(&row.path, q, FS_LABEL, PLACEHOLDER, Weight::Normal, accent));
    }
    if !row.link.is_empty() {
        main = main.push(tip(row![icon(Icon::Paperclip, 12.0, PLACEHOLDER), label(row.link.clone()).color(PLACEHOLDER)].spacing(S1).align_y(Alignment::Center), t("styles.restyles")));
    }
    for line in &row.lines {
        main = main.push(stat_line(line, f, accent));
    }
    if !row.chips.is_empty() {
        let chips = move || wrap(row.chips.iter().map(|c| chip(c, q, accent)).collect());
        if full {
            main = main.push(chips());
        } else {
            // Only whole rows of chips show; the rest is in the detail card.
            main = main.push(iced::widget::responsive(move |size| {
                let rows = ((size.height + S2) / (CHIP_H + S2)).floor();
                if rows < 1.0 {
                    return Space::new().into();
                }
                container(chips()).max_height(rows * (CHIP_H + S2) - S2).clip(true).into()
            }));
        }
    }
    let main: El<'a, Message> = if full { main.into() } else { container(main).height(Length::Fill).clip(true).into() };

    let mut col = column![head, main].spacing(S3).width(Length::Fill);
    if !row.foot.is_empty() {
        let items: Vec<El<'a, Message>> = row
            .foot
            .iter()
            .map(|ft| {
                let c = if ft.faded { alpha(MUTED, 0.6) } else { hue(ft.hue, accent) };
                let mut r = row![].spacing(S1).align_y(Alignment::Center);
                if let Some(g) = ft.icon {
                    r = r.push(icon(g, 12.0, c));
                }
                r = r.push(label(ft.text.clone()).color(if ft.faded { alpha(MUTED, 0.6) } else { INK }));
                if ft.tip.is_empty() {
                    r.into()
                } else {
                    tip(r, ft.tip.clone())
                }
            })
            .collect();
        col = col.push(column![divider(), wrap(items)].spacing(S2));
    }
    if !full {
        col = col.height(Length::Fill);
    }
    col.into()
}

fn stat_line<'a>(line: &'a Line, f: &Filters, accent: Color) -> El<'a, Message> {
    match line {
        Line::Heading(text) => text_el(text, FS_BODY, accent, Weight::Bold),
        Line::Stat { text, key, key_t } => {
            let on = !f.stats.is_empty() && ((!key.is_empty() && f.stats.contains(key)) || (!key_t.is_empty() && f.stats.contains(key_t)));
            row![container(Space::new().width(4).height(4)).style(|_| container::Style { background: Some(Background::Color(MUTED)), border: border(Color::TRANSPARENT, RADIUS_PILL), ..Default::default() }), text_el(text, FS_LABEL, INK, if on { Weight::Bold } else { Weight::Normal })]
                .spacing(S2)
                .align_y(Alignment::Center)
                .into()
        }
        Line::Ability { text, key } => {
            let on = !f.ability.is_empty() && f.ability == *key;
            container(text_el(text, FS_LABEL, if on { accent } else { INK }, if on { Weight::Bold } else { Weight::Normal }))
                .padding([8, 12])
                .width(Length::Fill)
                .style(move |_| container::Style { background: Some(Background::Color(PAGE)), border: border(alpha(accent, 0.3), RADIUS_CONTROL), ..Default::default() })
                .into()
        }
    }
}

fn text_el<'a>(s: &'a str, size: f32, color: Color, w: Weight) -> El<'a, Message> {
    text(s, size, color, w).into()
}

const CHIP_H: f32 = 24.0;

fn chip<'a>(c: &'a model::Chip, q: &str, accent: Color) -> El<'a, Message> {
    let mut r = row![].spacing(S1).align_y(Alignment::Center);
    if let Some(n) = &c.count {
        r = r.push(container(text(n.as_str(), FS_MICRO, INK, Weight::Bold)).padding([1, 6]).style(move |_| container::Style { background: Some(Background::Color(alpha(accent, 0.3))), border: border(Color::TRANSPARENT, RADIUS_PILL), ..Default::default() }));
    }
    r = r.push(if c.highlight { marked(&c.text, q, FS_LABEL, INK, Weight::Normal, accent) } else { text_el(&c.text, FS_LABEL, INK, Weight::Normal) });
    let secondary = c.secondary;
    container(r)
        .padding([0, 10])
        .height(CHIP_H)
        .align_y(Alignment::Center)
        .style(move |_| {
            let (bg, edge) = if secondary { (RAISED, HAIRLINE) } else { (alpha(accent, 0.14), alpha(accent, 0.35)) };
            container::Style { background: Some(Background::Color(bg)), border: border(edge, RADIUS_PILL), ..Default::default() }
        })
        .into()
}

fn cell_card<'a>(row: &'a Row, index: u32, f: &'a Filters, accent: Color, active: bool) -> El<'a, Message> {
    ibutton(card_body(row, f, accent, false))
        .padding(SURFACE_PADDING)
        .width(Length::Fill)
        .height(Length::Fill)
        .on_press(Message::Detail(Some(index)))
        .style(move |_, status| {
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            let fill = if active { alpha(accent, 0.10) } else { PANEL };
            ibutton::Style { background: Some(Background::Color(fill)), text_color: INK, border: border(if hot || active { accent } else { HAIRLINE }, RADIUS_SURFACE), shadow: Shadow::default(), snap: true }
        })
        .into()
}

#[cfg(test)]
mod tests {
    /// Every locale id this page asks for resolves to real text.
    #[test]
    fn locale_ids_exist() {
        let sources = [include_str!("mod.rs"), include_str!("model.rs")];
        let mut missing = Vec::new();
        for src in sources {
            for part in src.split('"').skip(1).step_by(2) {
                let id_like = part.contains('.') && !part.contains(' ') && part.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '.');
                let known = ["common.", "codexes.", "allies.", "mounts.", "dragons.", "mementos.", "recipes.", "items.", "fish.", "badges.", "styles.", "native."];
                if id_like && known.iter().any(|k| part.starts_with(k)) && crate::i18n::t(part) == part {
                    missing.push(part.to_string());
                }
            }
        }
        assert!(missing.is_empty(), "missing locale ids: {missing:?}");
    }
}
