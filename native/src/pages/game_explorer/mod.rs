//! Game Explorer: the game's archive tree (File Explorer) and the Update Tracker, as
//! web/views/modder_tools/file_manager.html. Its picks are kept in
//! `ui_preferences.state_file_manager`, shared with the web app.

mod api;
mod explorer;
mod tracker;
mod tree;

use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::widget::operation::{self, AbsoluteOffset};
use iced::{Element, Task};
use serde_json::{json, Value};

use super::settings::Choice;
use super::{Cx, MenuItem, Shared};
use crate::core::{after, blocking};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use api::{Done, Install, LoadedTree, Progress, ScanDetails, Status, TrackingDir};
use tree::{Check, Filter, Open, Row, Selection, Since, Tree};

const STATE_KEY: &str = "state_file_manager";
const HINT_KEY: &str = "hint_file_manager_search_shortcuts_v1";
const LIST_ID: &str = "game-explorer-tree";
const SEARCH_ID: &str = "game-explorer-search";
const ROW_H: f32 = 30.0;
const SEARCH_DELAY: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Explorer,
    Tracker,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::Explorer => "tab-explorer",
            Tab::Tracker => "tab-tracker",
        }
    }
}

/// The long operations core can cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    LoadTree,
    MassExtract,
    BuildBaseline,
    ScanUpdates,
}

impl Op {
    fn key(self) -> &'static str {
        match self {
            Op::LoadTree => "load_tree",
            Op::MassExtract => "mass_extract",
            Op::BuildBaseline => "build_baseline",
            Op::ScanUpdates => "scan_updates",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Tracker {
    #[default]
    Empty,
    Checking,
    NoBaseline(Option<String>),
    Baseline { last_scan: String, game_path: String },
}

#[derive(Debug, Clone, Default)]
pub struct AddForm {
    name: String,
    path: String,
    browsing: bool,
}

/// The extraction bar's progress while an extraction, baseline build or scan runs.
#[derive(Debug, Clone, Default)]
pub struct Bar {
    active: bool,
    complete: bool,
    progress: Progress,
}

impl Bar {
    fn start() -> Bar {
        Bar { active: true, ..Bar::default() }
    }

    fn percent(&self) -> u32 {
        if self.complete {
            100
        } else if self.progress.total > 0 {
            (self.progress.current as f64 / self.progress.total as f64 * 100.0).round() as u32
        } else {
            0
        }
    }
}

#[derive(Default)]
pub struct State {
    hydrated: bool,
    tab: Tab,
    installs: Option<Vec<Install>>,
    install: String,
    tree: Option<Arc<Tree>>,
    open: Open,
    rows: Vec<Row>,
    selection: Selection,
    loading: bool,
    placeholder: Option<String>,
    query: String,
    search_gen: u64,
    search_pending: bool,
    filter: Option<Arc<Filter>>,
    active: Option<usize>,
    offset: f32,
    viewport: f32,
    extracting: bool,
    bar: Bar,
    dirs: Vec<TrackingDir>,
    dir: String,
    catalog: bool,
    advanced: bool,
    tracker: Tracker,
    building: bool,
    scanning: bool,
    adding: Option<AddForm>,
    /// Debug builds: `game_explorer:load` loads the tree at once, `load=term` also searches,
    /// `load=term!` then ticks the matches, and `add` opens the Add Extraction Path dialog.
    autoload: Option<String>,
    autoselect: bool,
}

impl State {
    pub fn running(&self) -> bool {
        self.loading || self.extracting || self.building || self.scanning
    }

    fn searching(&self) -> bool {
        self.filter.is_some()
    }

    fn matches(&self) -> &[u32] {
        self.filter.as_deref().map(|f| f.matches.as_slice()).unwrap_or(&[])
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(Tab),
    Installs(Result<Vec<Install>, String>),
    PickInstall(Choice),
    OpenInstall,
    Opened(Result<(), String>),
    Refresh,
    Load,
    Loaded(Result<Done<LoadedTree>, String>),
    Cancel(Op),
    CancelSent(Result<(), String>),
    Collapse,
    SelectAll,
    SelectVisible,
    ClearSelection,
    Query(String),
    SearchDue(u64),
    Searched(u64, Option<Arc<Filter>>, u128),
    PrevMatch,
    NextMatch,
    FocusSearch,
    DismissHint,
    Toggle(Row),
    Check(Row),
    RowMenu(Row),
    CopyPath(Row),
    ExtractOne(u32),
    ExtractedOne(Result<Option<String>, String>),
    Scrolled(f32, f32),
    Extract,
    ExtractTo(Result<Option<String>, String>),
    Extracted(Result<Done<()>, String>),
    ExtractReset,
    Dirs(Result<(Vec<TrackingDir>, String), String>),
    PickDir(Choice),
    OpenDir,
    Status(String, Result<Status, String>),
    Advanced,
    Catalog(bool),
    AddStart,
    AddName(String),
    AddBrowse,
    AddPicked(Result<Option<String>, String>),
    AddSave,
    AddSaved(Result<(), String>),
    AddClose,
    Build,
    Built(Result<Done<()>, String>),
    Scan,
    Scanned(Result<Done<ScanDetails>, String>),
    Stored(Result<(), String>),
}

/// Saves the picks and, like the web's install watcher, `last_game_path`, in one settings edit.
fn persist(state: &State, cx: &mut Cx) {
    let snapshot = json!({
        "activeTab": state.tab.key(),
        "selectedInstall": state.install,
        "selectedTrackerGame": state.install,
        "selectedTrackingDir": state.dir,
        "runCatalogMode": state.catalog,
        "showTrackerAdvanced": state.advanced,
    });
    let game = state.install.clone();
    let same_game = game.is_empty() || cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str) == Some(game.as_str());
    if same_game && cx.shared.settings.pref(STATE_KEY) == Some(&snapshot) {
        return;
    }
    cx.edit_settings(|s| {
        s.set_pref(STATE_KEY, snapshot);
        if !game.is_empty() {
            s.set("last_game_path", json!(game));
        }
    });
}

fn hydrate(state: &mut State, saved: &Value) {
    if let Some(v) = saved.get("selectedInstall").and_then(Value::as_str) {
        state.install = v.to_string();
    }
    if let Some(v) = saved.get("selectedTrackingDir").and_then(Value::as_str) {
        state.dir = v.to_string();
    }
    if let Some(v) = saved.get("runCatalogMode").and_then(Value::as_bool) {
        state.catalog = v;
    }
    if let Some(v) = saved.get("showTrackerAdvanced").and_then(Value::as_bool) {
        state.advanced = v;
    }
}

fn save_last_game(cx: &mut Cx, path: &str) {
    if path.is_empty() || cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str) == Some(path) {
        return;
    }
    let path = path.to_string();
    cx.edit_settings(|s| s.set("last_game_path", json!(path)));
}

fn wait(cx: &mut Cx) {
    cx.toast_problem(t("file_manager.please_wait_for_the_current_operation_to_5a80ba"));
}

/// Rebuilds the rows and keeps the list's scroll position inside them.
fn refresh_rows(state: &mut State) -> Task<Message> {
    state.rows = match &state.tree {
        Some(tree) => tree::flatten(tree, &state.open, state.filter.as_deref()),
        None => Vec::new(),
    };
    let max = (state.rows.len() as f32 * ROW_H - state.viewport).max(0.0);
    if state.offset > max {
        state.offset = max;
        return operation::scroll_to(LIST_ID, AbsoluteOffset { x: 0.0, y: max });
    }
    Task::none()
}

/// Scrolls just far enough to show the active search match.
fn reveal_active(state: &mut State) -> Task<Message> {
    let Some(file) = state.active.and_then(|a| state.matches().get(a).copied()) else { return Task::none() };
    let Some(index) = state.rows.iter().position(|r| *r == Row::File(file)) else { return Task::none() };
    let top = index as f32 * ROW_H;
    let view = if state.viewport > 0.0 { state.viewport } else { 400.0 };
    let target = if top < state.offset {
        top
    } else if top + ROW_H > state.offset + view {
        top + ROW_H - view
    } else {
        return Task::none();
    };
    state.offset = target;
    operation::scroll_to(LIST_ID, AbsoluteOffset { x: 0.0, y: target })
}

fn clear_search(state: &mut State) {
    state.query.clear();
    state.search_gen += 1;
    state.search_pending = false;
    state.filter = None;
    state.active = None;
}

fn check_status(state: &mut State) -> Task<Message> {
    if state.dir.is_empty() {
        state.tracker = Tracker::Empty;
        return Task::none();
    }
    state.tracker = Tracker::Checking;
    let dir = state.dir.clone();
    api::tracking_status(dir.clone()).map(move |r| Message::Status(dir.clone(), r))
}

fn set_dir(state: &mut State, dir: String) -> Task<Message> {
    state.dir = dir;
    let store = if state.dir.is_empty() { Task::none() } else { api::set_last_tracking_directory(state.dir.clone()).map(Message::Stored) };
    Task::batch([store, check_status(state)])
}

fn since_text(iso: &str) -> String {
    let seconds = chrono::DateTime::parse_from_rfc3339(iso).map(|d| (chrono::Utc::now() - d.with_timezone(&chrono::Utc)).num_seconds()).unwrap_or(0);
    let unit = |n: i64, id: &str| format!("{n} {}", t(id));
    match tree::since(seconds) {
        Since::Years(n) => unit(n, "file_manager.years_ago"),
        Since::Months(n) => unit(n, "file_manager.months_ago"),
        Since::Days(n) => unit(n, "file_manager.days_ago"),
        Since::Hours(n) => unit(n, "file_manager.hours_ago"),
        Since::Minutes(n) => unit(n, "file_manager.minutes_ago"),
        Since::JustNow => t("common.just_now"),
    }
}

fn last_used_time(iso: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(iso).map(|d| d.timestamp_millis()).unwrap_or(0)
}

fn time_text(seconds: i64) -> String {
    tree::format_time(seconds, |m| tf("common.count_minutes", &[("count", &m.to_string())]), |s| tf("file_manager.count_seconds", &[("count", &s.to_string())]))
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Tab(tab) => {
            if tab == state.tab {
                return Task::none();
            }
            if state.running() {
                cx.toast_problem(t("file_manager.cannot_switch_tabs_while_an_operation_is_e191df"));
                return Task::none();
            }
            state.tab = tab;
            if tab == Tab::Tracker {
                state.selection.clear();
            }
            persist(state, cx);
        }
        Message::Installs(result) => match result {
            Ok(list) => {
                let last = cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str).unwrap_or_default();
                state.install = list.iter().find(|g| g.path == last).or(list.first()).map(|g| g.path.clone()).unwrap_or_default();
                state.installs = Some(list);
                save_last_game(cx, &state.install.clone());
                if state.autoload.is_some() && !state.install.is_empty() {
                    return update(state, Message::Load, cx);
                }
            }
            Err(e) => {
                state.installs = Some(Vec::new());
                state.install.clear();
                cx.toast_problem(tf("common.game_path_detection_failed_error", &[("error", &e)]));
            }
        },
        Message::PickInstall(choice) => {
            if !choice.key.is_empty() && choice.key != state.install {
                state.install = choice.key;
                persist(state, cx);
            }
        }
        Message::OpenInstall => return open_folder(state.install.clone(), cx),
        Message::OpenDir => return open_folder(state.dir.clone(), cx),
        Message::Opened(result) => {
            if let Err(e) = result {
                cx.toast_problem(tf("common.failed_to_open_folder_error", &[("error", &e)]));
            }
        }
        Message::Refresh => {
            if state.running() {
                wait(cx);
                return Task::none();
            }
            return api::detected_game_paths().map(Message::Installs);
        }
        Message::Load => {
            if state.install.is_empty() {
                cx.toast_problem(t("common.select_a_game_first"));
                return Task::none();
            }
            if state.running() {
                wait(cx);
                return Task::none();
            }
            state.loading = true;
            state.tree = None;
            state.rows.clear();
            state.open = Open::default();
            state.selection = Selection::default();
            clear_search(state);
            state.offset = 0.0;
            state.placeholder = Some(format!("{} {}...", t("file_manager.parsing"), state.install));
            return api::load_tree(state.install.clone()).map(Message::Loaded);
        }
        Message::Loaded(result) => {
            state.loading = false;
            match result {
                Ok(Done::Finished(loaded)) => {
                    let tree = loaded.tree;
                    crate::log::info(
                        "game-explorer",
                        format!(
                            "tree: {} folders, {} files, {} index files, {:.1} MB json ({}), read {} ms, parsed {} ms, {:.1} MB of search text",
                            tree.folders.len(),
                            tree.file_count(),
                            tree.tfis.len(),
                            loaded.bytes as f64 / 1_048_576.0,
                            if loaded.from_cache { "cached" } else { "rebuilt" },
                            loaded.read_ms,
                            loaded.parse_ms,
                            tree.search_bytes() as f64 / 1_048_576.0
                        ),
                    );
                    state.open = Open::new(&tree);
                    state.selection = Selection::new(&tree);
                    state.tree = Some(tree);
                    state.placeholder = None;
                    let rows = refresh_rows(state);
                    if let Some(term) = state.autoload.take().filter(|q| !q.is_empty()) {
                        state.autoselect = term.ends_with('!');
                        let term = term.trim_end_matches('!').to_string();
                        return Task::batch([rows, update(state, Message::Query(term), cx)]);
                    }
                    return rows;
                }
                Ok(Done::Cancelled) => {
                    state.placeholder = Some(t("file_manager.archive_loading_cancelled"));
                    cx.toast(t("file_manager.archive_loading_cancelled"));
                }
                Err(e) => {
                    state.placeholder = Some(e.clone());
                    cx.toast_problem(e);
                }
            }
        }
        Message::Cancel(op) => return api::cancel(op.key()).map(Message::CancelSent),
        Message::CancelSent(result) => match result {
            Ok(()) => cx.toast(t("file_manager.cancelling_operation")),
            Err(_) => cx.toast_problem(t("file_manager.failed_to_send_cancel_request")),
        },
        Message::Collapse => {
            if state.running() {
                return Task::none();
            }
            state.open.collapse_folders();
            clear_search(state);
            return refresh_rows(state);
        }
        Message::SelectAll => {
            if let Some(tree) = &state.tree {
                if tree.file_count() > 0 {
                    state.selection.toggle_all(tree);
                }
            }
        }
        Message::SelectVisible => {
            if let (Some(tree), Some(filter)) = (&state.tree, &state.filter) {
                state.selection.toggle_matches(tree, &filter.matches);
            }
        }
        Message::ClearSelection => state.selection.clear(),
        Message::Query(q) => {
            state.query = q;
            state.search_gen += 1;
            state.active = None;
            if state.query.trim().chars().count() < tree::MIN_SEARCH {
                state.search_pending = false;
                if state.filter.take().is_some() {
                    return refresh_rows(state);
                }
                return Task::none();
            }
            state.search_pending = true;
            let generation = state.search_gen;
            return after(SEARCH_DELAY).map(move |_| Message::SearchDue(generation));
        }
        Message::SearchDue(generation) => {
            if generation != state.search_gen {
                return Task::none();
            }
            let Some(tree) = state.tree.clone() else {
                state.search_pending = false;
                return Task::none();
            };
            let term = state.query.clone();
            return blocking("tree-search", move || {
                let started = Instant::now();
                let filter = tree.search(&term);
                (filter, started.elapsed().as_micros())
            })
            .map(move |r| match r {
                Ok((filter, us)) => Message::Searched(generation, filter.map(Arc::new), us),
                Err(e) => {
                    crate::log::error("game-explorer", e);
                    Message::Searched(generation, None, 0)
                }
            });
        }
        Message::Searched(generation, filter, us) => {
            if generation != state.search_gen {
                return Task::none();
            }
            state.search_pending = false;
            let Some(filter) = filter else { return Task::none() };
            state.open.reveal(&filter);
            state.active = (!filter.matches.is_empty()).then_some(0);
            let matches = filter.matches.len();
            state.filter = Some(filter);
            if std::mem::take(&mut state.autoselect) {
                if let (Some(tree), Some(f)) = (&state.tree, &state.filter) {
                    state.selection.toggle_matches(tree, &f.matches);
                }
            }
            let started = Instant::now();
            let rows = refresh_rows(state);
            crate::log::info("game-explorer", format!("search: {matches} matches in {:.1} ms, {} rows flattened in {:.2} ms", us as f64 / 1000.0, state.rows.len(), started.elapsed().as_secs_f64() * 1000.0));
            return Task::batch([rows, reveal_active(state)]);
        }
        Message::PrevMatch | Message::NextMatch => {
            let count = state.matches().len();
            if count == 0 {
                return Task::none();
            }
            let delta = if matches!(message, Message::NextMatch) { 1 } else { -1 };
            let base = state.active.unwrap_or(0) as i64;
            state.active = Some((base + delta).rem_euclid(count as i64) as usize);
            return reveal_active(state);
        }
        Message::FocusSearch => return Task::batch([operation::focus(SEARCH_ID), operation::select_all(SEARCH_ID)]),
        Message::DismissHint => cx.set_pref(HINT_KEY, json!("dismissed")),
        Message::Toggle(row) => {
            match row {
                Row::Folder(id) => state.open.folders[id as usize] ^= true,
                Row::Group(id) => state.open.groups[id as usize] ^= true,
                Row::File(_) => return Task::none(),
            }
            return refresh_rows(state);
        }
        Message::Check(row) => {
            if let Some(tree) = &state.tree {
                match row {
                    Row::Folder(id) => state.selection.toggle_range(tree, tree.folders[id as usize].all.clone()),
                    Row::Group(id) => state.selection.toggle_range(tree, tree.folders[id as usize].files.clone()),
                    Row::File(f) => state.selection.toggle_file(tree, f),
                }
            }
        }
        Message::RowMenu(row) => {
            if let Some(tree) = &state.tree {
                cx.menu(row_menu(state, tree, row));
            }
        }
        Message::CopyPath(row) => {
            if let Some(tree) = &state.tree {
                match row {
                    Row::Folder(id) | Row::Group(id) => cx.copy(tree.folders[id as usize].path.to_string()),
                    Row::File(f) => cx.copy(tree.path(f)),
                }
            }
        }
        Message::ExtractOne(file) => {
            if state.running() {
                wait(cx);
                return Task::none();
            }
            if let Some(tree) = &state.tree {
                return api::extract_file(tree, file).map(Message::ExtractedOne);
            }
        }
        Message::ExtractedOne(result) => match result {
            Ok(Some(path)) => cx.toast(format!("{} {path}", t("file_manager.saved_to"))),
            Ok(None) => {}
            Err(e) => cx.toast_problem(format!("{} {e}", t("file_manager.extraction_failed"))),
        },
        Message::Scrolled(offset, viewport) => {
            state.offset = offset;
            state.viewport = viewport;
        }
        Message::Extract => {
            if state.running() {
                wait(cx);
                return Task::none();
            }
            return api::ask_extraction_directory().map(Message::ExtractTo);
        }
        Message::ExtractTo(result) => match result {
            Ok(Some(dest)) => {
                let Some(tree) = state.tree.clone() else { return Task::none() };
                if state.running() {
                    wait(cx);
                    return Task::none();
                }
                state.extracting = true;
                state.bar = Bar::start();
                return api::mass_extract(dest, tree, state.selection.bits.clone()).map(Message::Extracted);
            }
            Ok(None) => {}
            Err(e) => cx.toast_problem(e),
        },
        Message::Extracted(result) => match result {
            Ok(Done::Finished(())) => {
                state.bar.complete = true;
                return after(Duration::from_secs(2)).map(|_| Message::ExtractReset);
            }
            Ok(Done::Cancelled) => {
                cx.toast(t("common.extraction_cancelled"));
                state.bar = Bar::default();
                state.extracting = false;
            }
            Err(e) => {
                cx.toast_problem(format!("{}{e}", t("file_manager.error_during_extraction")));
                state.bar = Bar::default();
                state.extracting = false;
            }
        },
        Message::ExtractReset => {
            state.selection.clear();
            state.bar = Bar::default();
            state.extracting = false;
        }
        Message::Dirs(result) => match result {
            Ok((mut dirs, last)) => {
                dirs.sort_by_key(|d| std::cmp::Reverse(last_used_time(&d.last_used)));
                let pick = if dirs.iter().any(|d| d.path == last) { last.clone() } else { dirs.first().map(|d| d.path.clone()).unwrap_or_default() };
                state.dirs = dirs;
                if pick == last && pick == state.dir {
                    return check_status(state);
                }
                return set_dir(state, pick);
            }
            Err(e) => cx.toast_problem(e),
        },
        Message::PickDir(choice) => {
            if !choice.key.is_empty() && choice.key != state.dir {
                let task = set_dir(state, choice.key);
                persist(state, cx);
                return task;
            }
        }
        Message::Status(dir, result) => {
            if dir == state.dir {
                state.tracker = match result {
                    Ok(Status::Baseline { last_scan, game_path }) => Tracker::Baseline { last_scan, game_path },
                    Ok(Status::None { problem }) => Tracker::NoBaseline(problem),
                    Err(e) => Tracker::NoBaseline(Some(e)),
                };
            }
        }
        Message::Advanced => {
            state.advanced = !state.advanced;
            persist(state, cx);
        }
        Message::Catalog(on) => {
            state.catalog = on;
            persist(state, cx);
        }
        Message::AddStart => state.adding = Some(AddForm::default()),
        Message::AddName(name) => {
            if let Some(form) = state.adding.as_mut() {
                form.name = name;
            }
        }
        Message::AddBrowse => {
            if state.running() {
                return Task::none();
            }
            if let Some(form) = state.adding.as_mut() {
                form.browsing = true;
                return api::select_tracking_directory().map(Message::AddPicked);
            }
        }
        Message::AddPicked(result) => {
            if let Some(form) = state.adding.as_mut() {
                form.browsing = false;
                match result {
                    Ok(Some(path)) => {
                        if form.name.is_empty() {
                            form.name = path.rsplit('\\').next().unwrap_or_default().rsplit('/').next().unwrap_or_default().to_string();
                        }
                        form.path = path;
                    }
                    Ok(None) => {}
                    Err(e) => cx.toast_problem(e),
                }
            }
        }
        Message::AddSave => {
            if state.running() {
                wait(cx);
                return Task::none();
            }
            let Some(form) = &state.adding else { return Task::none() };
            let (name, path) = (form.name.trim().to_string(), form.path.trim().to_string());
            if name.is_empty() || path.is_empty() {
                cx.toast_problem(t("file_manager.please_provide_both_a_name_and_a_valid_p_75f358"));
                return Task::none();
            }
            return api::save_tracking_directory(name, path).map(Message::AddSaved);
        }
        Message::AddSaved(result) => match result {
            Ok(()) => {
                state.adding = None;
                cx.toast(t("file_manager.tracking_directory_saved"));
                return api::tracking_directories().map(Message::Dirs);
            }
            Err(e) => cx.toast_problem(e),
        },
        Message::AddClose => {
            if !state.running() {
                state.adding = None;
            }
        }
        Message::Build => {
            if state.install.is_empty() || state.dir.is_empty() {
                cx.toast_problem(t("file_manager.ensure_both_a_game_installation_and_trac_2e37fa"));
                return Task::none();
            }
            if state.running() {
                wait(cx);
                return Task::none();
            }
            state.building = true;
            state.bar = Bar::start();
            return api::build_baseline(state.install.clone(), state.dir.clone()).map(Message::Built);
        }
        Message::Built(result) => {
            state.building = false;
            state.bar = Bar::default();
            match result {
                Ok(Done::Finished(())) => {
                    cx.toast(t("file_manager.baseline_built_successfully"));
                    return check_status(state);
                }
                Ok(Done::Cancelled) => cx.toast(t("file_manager.baseline_build_cancelled")),
                Err(e) => cx.toast_problem(format!("{} {e}", t("file_manager.error_building_baseline"))),
            }
        }
        Message::Scan => {
            if state.install.is_empty() || state.dir.is_empty() {
                return Task::none();
            }
            if state.running() {
                wait(cx);
                return Task::none();
            }
            state.scanning = true;
            state.bar = Bar::start();
            return api::scan_updates(state.install.clone(), state.dir.clone(), state.catalog).map(Message::Scanned);
        }
        Message::Scanned(result) => {
            state.scanning = false;
            state.bar = Bar::default();
            match result {
                Ok(Done::Finished(d)) => {
                    if d.added == 0 && d.changed == 0 && d.removed == 0 {
                        cx.toast(t("file_manager.scan_complete_no_game_updates_detected_s_32dfc1"));
                    } else {
                        cx.toast(format!(
                            "{}\n\n{} {}\n{} {}\n{} {}\n\n{} {}",
                            t("file_manager.update_detected_and_extracted"),
                            t("file_manager.added"),
                            d.added,
                            t("file_manager.changed"),
                            d.changed,
                            t("file_manager.removed"),
                            d.removed,
                            t("file_manager.saved_to"),
                            d.folder.unwrap_or_default()
                        ));
                    }
                    return check_status(state);
                }
                Ok(Done::Cancelled) => cx.toast(t("file_manager.update_scan_cancelled")),
                Err(e) => cx.toast_problem(format!("{} {e}", t("file_manager.error_scanning_for_updates"))),
            }
        }
        Message::Stored(result) => {
            if let Err(e) = result {
                cx.toast_problem(e);
            }
        }
    }
    Task::none()
}

fn open_folder(path: String, cx: &mut Cx) -> Task<Message> {
    if path.is_empty() {
        cx.toast_problem(t("common.no_path_selected"));
        return Task::none();
    }
    api::open_path_in_explorer(path).map(Message::Opened)
}

fn row_menu(state: &State, tree: &Tree, row: Row) -> Vec<MenuItem> {
    let check = match row {
        Row::Folder(id) => state.selection.check(tree.folders[id as usize].all.clone()),
        Row::Group(id) => state.selection.check(tree.folders[id as usize].files.clone()),
        Row::File(f) => {
            if state.selection.bits.get(f) {
                Check::On
            } else {
                Check::Off
            }
        }
    };
    let pick = if check == Check::On {
        MenuItem::new(t("native.game_explorer.deselect"), Message::Check(row)).icon(Icon::Close)
    } else {
        MenuItem::new(t("native.game_explorer.select"), Message::Check(row)).icon(Icon::Check)
    };
    let fold = |open: bool| {
        if open {
            MenuItem::new(t("file_manager.collapse"), Message::Toggle(row)).icon(Icon::ChevronRight)
        } else {
            MenuItem::new(t("native.game_explorer.expand"), Message::Toggle(row)).icon(Icon::ChevronDown)
        }
    };
    let copy = MenuItem::new(t("native.game_explorer.copy_path"), Message::CopyPath(row)).icon(Icon::Copy);
    match row {
        Row::Folder(id) => vec![fold(state.open.folders[id as usize]), pick, copy],
        Row::Group(id) => vec![fold(state.open.groups[id as usize]), pick],
        Row::File(f) => {
            let extract = MenuItem::new(t("native.game_explorer.extract_file"), Message::ExtractOne(f)).icon(Icon::External);
            vec![pick, if state.running() { extract.disabled() } else { extract }, copy]
        }
    }
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    use crate::ui::theme::*;
    use crate::ui::widgets::*;
    use iced::widget::{column, container};
    use iced::Length;

    let tabs = tab_bar(vec![(Tab::Explorer, Some(Icon::FolderTree), t("common.file_explorer")), (Tab::Tracker, Some(Icon::Satellite), t("common.update_tracker"))], state.tab, Message::Tab);
    let body = match state.tab {
        Tab::Explorer => explorer::view(state, shared),
        Tab::Tracker => tracker::view(state),
    };
    let mut col = column![title(t("nav.game_explorer")), tabs, body].spacing(S4).height(Length::Fill);
    if state.selection.count > 0 || state.bar.active {
        col = col.push(explorer::bar(state));
    }
    let page: Element<'a, Message> = container(col).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into();
    match &state.adding {
        Some(form) => modal(page, tracker::add_dialog(state, form), Message::AddClose),
        None => page,
    }
}

/// Ctrl+F or / focuses the tree search; arrows step through its matches; Escape closes Add.
fn key(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    use iced::keyboard::key::Named;
    let (explorer_tab, searching, adding) = (state.tab == Tab::Explorer, !state.matches().is_empty(), state.adding.is_some());
    let message = match (event.key_char(), event.key_named()) {
        (Some(('f', mods, _)), _) if mods.command() && explorer_tab && !adding => Message::FocusSearch,
        (Some(('/', _, false)), _) if explorer_tab && !adding => Message::FocusSearch,
        (_, Some((Named::ArrowDown, _, _))) if explorer_tab && searching && !adding => Message::NextMatch,
        (_, Some((Named::ArrowUp, _, _))) if explorer_tab && searching && !adding => Message::PrevMatch,
        (_, Some((Named::Escape, _, _))) if adding => Message::AddClose,
        _ => return Task::none(),
    };
    update(state, message, cx)
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    if state.hydrated {
        return Task::none();
    }
    state.hydrated = true;
    if let Some(saved) = cx.shared.settings.pref(STATE_KEY).cloned() {
        hydrate(state, &saved);
    }
    Task::batch([api::detected_game_paths().map(Message::Installs), api::tracking_directories().map(Message::Dirs)])
}

pub fn event(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    if let Event::Key { .. } = event {
        return key(state, event, cx);
    }
    if let Some(args) = event.js("update_progress_ui") {
        if state.bar.active && !state.bar.complete {
            match api::progress(args) {
                Ok(p) => state.bar.progress = p,
                Err(e) => crate::log::warn("game-explorer", e),
            }
        }
    }
    Task::none()
}

fn tab_of(tab: &str) -> Option<Tab> {
    match tab {
        "tab-explorer" | "explorer" => Some(Tab::Explorer),
        "tab-tracker" | "tracker" => Some(Tab::Tracker),
        _ => None,
    }
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    tab_of(tab).is_some()
}

pub fn open_tab(state: &mut State, tab: &str) {
    if state.running() {
        return;
    }
    if let Some(t) = tab_of(tab) {
        state.tab = t;
        return;
    }
    match tab {
        "add" if cfg!(debug_assertions) => {
            state.tab = Tab::Tracker;
            state.adding = Some(AddForm::default());
        }
        _ if cfg!(debug_assertions) && (tab == "load" || tab.starts_with("load=")) => {
            state.tab = Tab::Explorer;
            state.autoload = Some(tab.strip_prefix("load=").unwrap_or_default().to_string());
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/native-tests/game_explorer")
    }

    /// Loads the real install's tree through core into a scratch profile and times the hot paths.
    /// `cargo test -p btt-native game_explorer::tests::real_tree -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_tree() {
        let game = std::env::var("BTT_GX_GAME").unwrap_or_else(|_| r"C:\Program Files (x86)\Glyph\Games\Trove\Live".into());
        std::env::set_var("BTT_DATA_DIR", scratch().join("measure"));
        let started = Instant::now();
        let v = btt_core::call("load_entire_game_tree", vec![json!(game)]).unwrap().unwrap();
        let Done::Finished(data) = api::finished(v).unwrap() else { panic!("cancelled") };
        println!("core load_entire_game_tree: {} ms", started.elapsed().as_millis());
        let name = data["cached_file"].as_str().unwrap().strip_prefix("/api/cache/").unwrap().to_string();
        let path = btt_core::paths::get_cache_root().join(name);
        let bytes = std::fs::read(path).unwrap();
        let started = Instant::now();
        let tree = Tree::parse(&bytes).unwrap();
        println!("parse {:.1} MB: {} ms, {} folders, {} files, {} index files, {:.1} MB search text", bytes.len() as f64 / 1_048_576.0, started.elapsed().as_millis(), tree.folders.len(), tree.file_count(), tree.tfis.len(), tree.search_bytes() as f64 / 1_048_576.0);

        let mut open = Open::new(&tree);
        let started = Instant::now();
        let rows = tree::flatten(&tree, &open, None);
        println!("flatten closed: {} rows in {} us", rows.len(), started.elapsed().as_micros());
        open.folders.iter_mut().for_each(|o| *o = true);
        open.groups.iter_mut().for_each(|o| *o = true);
        let started = Instant::now();
        let rows = tree::flatten(&tree, &open, None);
        println!("flatten fully open: {} rows in {} ms", rows.len(), started.elapsed().as_millis());
        for term in ["dragon", ".swf", "blueprints", "zzzzqqq"] {
            let started = Instant::now();
            let filter = tree.search(term).unwrap();
            let search = started.elapsed();
            let started = Instant::now();
            let rows = tree::flatten(&tree, &open, Some(&filter));
            println!("search {term:?}: {} matches in {} ms, {} rows flattened in {} us", filter.matches.len(), search.as_millis(), rows.len(), started.elapsed().as_micros());
        }
        let mut sel = Selection::new(&tree);
        let started = Instant::now();
        sel.toggle_all(&tree);
        println!("select all: {} files in {} us", sel.count, started.elapsed().as_micros());
        let started = Instant::now();
        let list = api::extraction_list(&tree, &sel.bits);
        println!("extraction list for all: {} entries in {} ms", list.len(), started.elapsed().as_millis());
    }

    /// Extracts every `.swf` through core into a scratch folder and checks sizes and progress pushes.
    /// Run after `real_tree` so the tree cache exists.
    #[test]
    #[ignore]
    fn real_extract() {
        let scratch = scratch();
        std::env::set_var("BTT_DATA_DIR", scratch.join("measure"));
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        btt_core::init(Box::new(crate::host::NativeHost), root, true, None);
        let bytes = std::fs::read(btt_core::paths::get_cache_root().join("temp_tree.json")).unwrap();
        let tree = Tree::parse(&bytes).unwrap();
        let filter = tree.search(".swf").unwrap();
        let mut sel = Selection::new(&tree);
        sel.toggle_matches(&tree, &filter.matches);
        let dest = scratch.join("extract-out");
        let list = api::extraction_list(&tree, &sel.bits);
        let started = Instant::now();
        let v = btt_core::call("mass_extract_files", vec![json!(dest.to_string_lossy()), Value::Array(list)]).unwrap().unwrap();
        assert_eq!(api::finished(v), Ok(Done::Finished(json!({}))));
        println!("extracted {} files ({} bytes) in {} ms", sel.count, sel.bytes, started.elapsed().as_millis());
        for &m in &filter.matches {
            let on_disk = std::fs::metadata(dest.join(tree.path(m))).unwrap().len();
            assert_eq!(on_disk, tree.files[m as usize].size, "{}", tree.path(m));
        }
        let pushes: Vec<Progress> = crate::host::drain().iter().filter_map(|e| e.js("update_progress_ui")).map(|a| api::progress(a).unwrap()).collect();
        let last = pushes.iter().max_by_key(|p| p.current).unwrap();
        println!("{} progress pushes, last {}/{} {:?}", pushes.len(), last.current, last.total, last.status);
        assert_eq!((last.current, last.total), (sel.count as u64, sel.count as u64));
    }
}
