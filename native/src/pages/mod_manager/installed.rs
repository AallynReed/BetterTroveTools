//! My Mods: the selected install's mods, as in web/js/mod_manager/index.js.

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Duration;

use iced::widget::{checkbox as icheckbox, column, container, image as iimage, mouse_area, row, Column, Space};
use iced::{Alignment, Background, ContentFit, Element, Length, Size, Task};
use serde_json::{json, Value};

use super::api::{self, InstalledMod, Profile, Share, ShareEntry, Variant};
use super::logic::{self, Status};
use super::widgets::{self, btn, corner, ibtn, link, pick, Ask, AskItem};
use super::{Message, Picture, Preview, State as Page, HUB};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::pages::{Cx, MenuItem, Shared};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const PREF: &str = "state_mod_manager";
const GRID: &str = "mm-installed-grid";
const GAP: f32 = 12.0;
const HUB_BASE: &str = "https://trove.aallyn.net/mods";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Toggling,
    Updating,
    Locking,
    Deleting,
    Unsubscribing,
}

/// A sequence of calls run one at a time: updates, locks, deletes or share installs.
#[derive(Debug, Clone)]
enum RunKind {
    Update { reasons: Vec<String>, bulk: bool },
    Lock(bool),
    Delete { tokens: Vec<String> },
    Share,
}

#[derive(Debug, Clone)]
struct Run {
    kind: RunKind,
    queue: VecDeque<(String, String)>,
    current: Option<(String, String)>,
    total: usize,
    failed: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct ShareModal {
    busy: bool,
    share: Share,
}

#[derive(Debug, Clone, Default)]
struct ImportModal {
    text: String,
    reading: bool,
    installing: bool,
    entries: Vec<ShareEntry>,
    error: Option<String>,
    generation: u64,
}

#[derive(Debug, Clone)]
struct Picker {
    path: String,
    name: String,
    r: String,
    installed: Option<String>,
    variants: Vec<Variant>,
}

/// Totals the toolbar and bulk bar draw, worked out once per message instead of per frame.
#[derive(Debug, Default)]
struct Counts {
    targets: logic::Targets,
    updatable: usize,
    selected: usize,
    hidden: usize,
    all_shown: bool,
}

#[derive(Debug, Default)]
pub struct State {
    pub install: String,
    mods: Vec<InstalledMod>,
    shown: Vec<usize>,
    loading: bool,
    load_error: Option<String>,
    status_text: String,
    generation: u64,
    thumbs: bool,
    query: String,
    status: Status,
    active: Option<usize>,
    at: Scroll,
    select_mode: bool,
    selected: HashSet<String>,
    /// The card a shift-click range starts from, as `lastSelectedIndex`.
    last_selected: Option<usize>,
    counts: Counts,
    busy: HashMap<String, Busy>,
    bulk_busy: bool,
    run: Option<Run>,
    refreshing: bool,
    fixing: bool,
    clearing: bool,
    importing: bool,
    applying: bool,
    profiles: Vec<Profile>,
    profile: String,
    rename: Option<(String, String, bool)>,
    share: Option<ShareModal>,
    import: Option<ImportModal>,
    picker: Option<Picker>,
    maintenance: bool,
    watch_generation: u64,
    refresh_pending: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Install(Choice),
    Loaded(u64, bool, Result<api::Installed, String>),
    HubStates(u64, bool, bool, Result<HashMap<String, api::HubState>, String>),
    Urls(u64, Result<HashMap<String, String>, String>),
    Updates(u64, bool, Result<api::Updates, String>),
    Watched,
    Query(String),
    FocusSearch,
    Status(Choice),
    Prev,
    Next,
    Scrolled(Scroll),
    DismissHint,
    Reload,
    Rescan,
    CheckUpdates,
    Toggle(String),
    Toggled(String, Result<api::Toggled, String>),
    Reenable(String, usize),
    Reenabled(String, usize, Result<api::Toggled, String>),
    Update(String),
    Updated(String, Result<(), String>),
    UpdateAll,
    BulkUpdate,
    UpdateMany(Vec<String>, bool),
    UpdateManyGo(Vec<String>, bool),
    Lock(String),
    Locked(String, bool, Result<(), String>),
    Delete(String),
    DeleteGo(String),
    Deleted(String, Result<Option<String>, String>),
    Undo(Vec<String>, Option<Box<InstalledMod>>),
    Undone(Option<Box<InstalledMod>>, usize, Result<usize, String>),
    Unsubscribe(String),
    UnsubscribeGo(String),
    Unsubscribed(String, Result<(), api::Problem>),
    Step(Result<Option<String>, String>),
    Menu(String),
    Preview(String),
    Author(String),
    SelectMode,
    Select(String),
    SelectAll,
    ClearSelection,
    BulkEnable(bool),
    BulkEnabled(bool, Vec<(String, String)>, Result<api::Bulk, String>),
    BulkLock(bool),
    BulkDelete,
    BulkDeleteGo,
    Maintenance,
    FixNames,
    Fixed(Result<i64, String>),
    ClearCache,
    ClearCacheGo,
    Cleared(Result<(), String>),
    ImportTpack,
    Imported(Result<Option<api::PackInstall>, String>),
    AutoUpdate,
    AutoUpdateSet(bool),
    Profiles(Result<Vec<Profile>, String>),
    Profile(Choice),
    Apply,
    Checked(Result<(bool, usize), String>),
    ApplyConfirm(bool),
    ApplyGo(bool),
    ApplyCancel,
    ProfileUpdated(Result<(), String>),
    Applied(Result<(i64, i64), String>),
    RenameOpen,
    RenameInput(String),
    RenameSave,
    RenameClose,
    Renamed(String, Result<(), String>),
    RemoveProfile,
    RemoveProfileGo,
    ProfileRemoved(String, Result<(), String>),
    ShareOpen,
    ShareMade(Result<Share, String>),
    ShareClose,
    ImportOpen,
    ImportText(String),
    ImportRead(u64),
    ImportReadDone(String, Result<Vec<ShareEntry>, String>),
    ImportPick(usize, bool),
    ImportInstall,
    ImportClose,
    Variants(String),
    VariantsLoaded(String, Result<Vec<Variant>, String>),
    VariantInstall(String),
    VariantInstalled(Result<(), String>),
    PickerClose,
    WatchFired(u64),
}

fn m(x: Msg) -> Message {
    Message::Installed(x)
}

fn unknown(e: &str) -> String {
    if e.is_empty() {
        t("common.unknown_error_occurred")
    } else {
        e.to_string()
    }
}

fn find<'a>(st: &'a State, path: &str) -> Option<&'a InstalledMod> {
    st.mods.iter().find(|x| x.path == path)
}

fn find_mut<'a>(st: &'a mut State, path: &str) -> Option<&'a mut InstalledMod> {
    st.mods.iter_mut().find(|x| x.path == path)
}

fn name_of(st: &State, path: &str) -> String {
    find(st, path).map(|x| x.name.clone()).unwrap_or_else(|| path.to_string())
}

impl State {
    /// Another tab changed this install's mods: reload when My Mods next shows.
    pub fn mark_stale(&mut self) {
        self.refresh_pending = true;
    }

    fn derive(&mut self) {
        let shown: HashSet<&str> = self.shown.iter().map(|i| self.mods[*i].path.as_str()).collect();
        let picked: Vec<&InstalledMod> = self.mods.iter().filter(|x| self.selected.contains(&x.path)).collect();
        self.counts = Counts {
            targets: logic::targets(&self.mods, &self.selected),
            updatable: self.mods.iter().filter(|x| logic::can_update(x)).count(),
            selected: picked.len(),
            hidden: picked.iter().filter(|x| !shown.contains(x.path.as_str())).count(),
            all_shown: !self.shown.is_empty() && self.shown.iter().all(|i| self.selected.contains(&self.mods[*i].path)),
        };
    }

    fn refilter(&mut self) {
        self.shown = logic::filtered(&self.mods, &self.query, self.status);
        self.active = None;
        self.derive();
    }

    pub(super) fn mutating(&self) -> bool {
        self.loading || self.fixing || self.importing || self.applying || self.clearing || self.run.is_some() || self.bulk_busy || !self.busy.is_empty()
    }

    fn cell(&self) -> Size {
        Size::new(290.0, if self.thumbs { 300.0 } else { 150.0 })
    }
}

/// Reads the saved selection, search and filter.
pub fn restore(page: &mut Page, shared: &Shared) {
    let saved = super::pref_obj(shared, PREF);
    let st = &mut page.installed;
    st.install = saved.get("selectedInstall").and_then(Value::as_str).unwrap_or_default().to_string();
    st.query = saved.get("searchQuery").and_then(Value::as_str).unwrap_or_default().to_string();
    st.status = Status::from_key(saved.get("filterStatus").and_then(Value::as_str).unwrap_or("all"));
    st.status_text = t("mod_manager.scanning_mod_directory");
}

fn persist(st: &State, cx: &mut Cx, last_game: bool) {
    let value = json!({ "selectedInstall": st.install, "searchQuery": st.query, "filterStatus": st.status.key() });
    let path = st.install.clone();
    if last_game {
        cx.edit_settings(|s| {
            s.set("last_game_path", json!(path));
            s.set_pref(PREF, value);
        });
    } else {
        cx.set_pref(PREF, value);
    }
}

/// After a scan of installs: keep the selection if it is still there, else the last used, else the first.
pub fn games_changed(page: &mut Page, cx: &mut Cx) -> Task<Message> {
    let games = &page.games;
    let st = &mut page.installed;
    if games.is_empty() {
        st.install.clear();
        st.mods.clear();
        st.refilter();
        return Task::none();
    }
    let keep = !st.install.is_empty() && games.iter().any(|g| g.path == st.install);
    let changed = if keep {
        false
    } else {
        let last = cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str).unwrap_or_default().to_string();
        st.install = if games.iter().any(|g| g.path == last) { last } else { games[0].path.clone() };
        true
    };
    if changed {
        persist(st, cx, true);
    }
    if changed || st.mods.is_empty() {
        return load(page, cx, false);
    }
    Task::none()
}

pub fn load_profiles() -> Task<Message> {
    if !HUB {
        return Task::none();
    }
    api::profiles().map(|r| m(Msg::Profiles(r)))
}

/// Rescans the install. `quiet` keeps the current list on screen while it runs.
pub fn load(page: &mut Page, cx: &mut Cx, quiet: bool) -> Task<Message> {
    let st = &mut page.installed;
    if st.install.is_empty() {
        return Task::none();
    }
    st.generation += 1;
    let generation = st.generation;
    let auto_fix = cx.shared.settings.flag("auto_fix_names", true);
    st.thumbs = cx.shared.settings.flag("show_mod_preview_on_info_side", true);
    if !quiet {
        st.loading = true;
        st.mods.clear();
        st.refilter();
        st.load_error = None;
        st.status_text = t(if auto_fix { "mod_manager.scanning_mods_and_auto_fixing_names" } else { "mod_manager.scanning_mods_and_verifying_configs" });
    }
    let watch = api::watch_install(st.install.clone()).map(|_| m(Msg::Watched));
    let scan = api::installed_mods(st.install.clone(), auto_fix, st.thumbs).map(move |r| m(Msg::Loaded(generation, quiet, r)));
    Task::batch([watch, scan])
}

fn enrich(st: &mut State, notify: bool, force: bool) -> Task<Message> {
    let generation = st.generation;
    if HUB {
        return api::hub_states(st.install.clone(), force).map(move |r| m(Msg::HubStates(generation, notify, force, r)));
    }
    trovesaurus_pass(st, notify, force)
}

fn trovesaurus_pass(st: &State, notify: bool, force: bool) -> Task<Message> {
    let generation = st.generation;
    Task::batch([
        api::mod_urls(st.install.clone()).map(move |r| m(Msg::Urls(generation, r))),
        api::mod_updates(st.install.clone(), force).map(move |r| m(Msg::Updates(generation, notify, r))),
    ])
}

fn request_update(st: &State, x: &InstalledMod) -> Task<Result<(), String>> {
    match &x.hub {
        Some(h) => api::install_hub_sync(st.install.clone(), h.r.clone(), h.branch.clone()),
        None => api::perform_update(st.install.clone(), x.path.clone()),
    }
}

/// The mods folder changed under us: reload after it settles, never over our own writes.
const SEARCH_ID: &str = "mod-manager-search";
const RENAME_INPUT: &str = "mod-manager-profile-rename";
const HINT_KEY: &str = "hint_mod_manager_search_shortcuts_v1";

/// My Mods' keys, as `onKeyDown` in mod_manager/index.js: Ctrl+F or / focuses the search, Up and
/// Down in the search step through results, and in select mode Ctrl+A selects every shown
/// card and Escape leaves select mode.
fn key(page: &mut Page, event: &Event, cx: &mut Cx) -> Task<Message> {
    use iced::keyboard::key::Named;
    let find = match event.key_char() {
        Some(('f', mods, _)) => mods.command(),
        Some(('/', _, typing)) => !typing,
        _ => false,
    };
    if page.preview.is_some() {
        return Task::none();
    }
    if page.tab != super::Tab::Installed {
        let browsing = matches!(page.tab, super::Tab::Hub | super::Tab::Modpacks | super::Tab::Trovesaurus);
        return if find && browsing { focus_field(super::browse::SEARCH_ID) } else { Task::none() };
    }
    let st = &page.installed;
    let selecting = st.select_mode && st.picker.is_none() && st.import.is_none();
    let msg = match (event.key_char(), event.key_named()) {
        (_, Some((Named::Escape, _, _))) if st.share.is_some() => Msg::ShareClose,
        (_, Some((Named::Escape, _, _))) if st.import.is_some() => Msg::ImportClose,
        _ if find => Msg::FocusSearch,
        (Some(('a', mods, false)), _) if mods.command() && selecting => Msg::SelectAll,
        (_, Some((Named::Escape, _, false))) if selecting => Msg::SelectMode,
        (_, Some((Named::ArrowDown, _, true))) => Msg::Next,
        (_, Some((Named::ArrowUp, _, true))) => Msg::Prev,
        _ => return Task::none(),
    };
    update(page, msg, cx)
}

pub fn event(page: &mut Page, event: &Event, cx: &mut Cx) -> Task<Message> {
    if let Event::Key { .. } = event {
        return key(page, event, cx);
    }
    if let Some(Ok(r)) = event.js_arg::<Value>("receive_auto_mod_updates") {
        auto_updates_toast(&r, cx);
        return folder_changed(&mut page.installed, None);
    }
    if let Some(args) = event.js("receive_mods_changed") {
        let path = args.first().and_then(Value::as_str).map(str::to_string);
        return folder_changed(&mut page.installed, path);
    }
    Task::none()
}

pub fn auto_updates_toast(r: &Value, cx: &mut Cx) {
    let names = |k: &str| r.get(k).and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>()).unwrap_or_default();
    let (updated, failed) = (names("updated"), names("failed"));
    if !failed.is_empty() {
        let (done, total) = (updated.len().to_string(), (updated.len() + failed.len()).to_string());
        cx.toast_problem(tf("mod_manager.auto_update_partial", &[("done", &done), ("total", &total), ("names", &failed.join(", "))]));
    } else if !updated.is_empty() {
        cx.toast(tf("mod_manager.auto_update_done", &[("count", &updated.len().to_string())]));
    }
}

fn folder_changed(st: &mut State, path: Option<String>) -> Task<Message> {
    if st.install.is_empty() || path.as_deref().is_some_and(|p| p != st.install) {
        return Task::none();
    }
    st.watch_generation += 1;
    let generation = st.watch_generation;
    crate::core::after(Duration::from_secs(1)).map(move |_| m(Msg::WatchFired(generation)))
}

/// The page came back on screen: run a reload the watcher held back.
pub fn shown(page: &mut Page, cx: &mut Cx) -> Task<Message> {
    if page.installed.refresh_pending && !page.installed.install.is_empty() {
        page.installed.refresh_pending = false;
        return load(page, cx, true);
    }
    Task::none()
}

fn start_run(page: &mut Page, kind: RunKind, items: Vec<(String, String)>) -> Task<Message> {
    let total = items.len();
    page.installed.run = Some(Run { kind, queue: items.into(), current: None, total, failed: Vec::new() });
    step(page)
}

/// Starts the next call of the running sequence, or finishes it.
fn step(page: &mut Page) -> Task<Message> {
    let st = &mut page.installed;
    let Some(run) = st.run.as_mut() else { return Task::none() };
    let Some((key, name)) = run.queue.pop_front() else { return Task::none() };
    run.current = Some((key.clone(), name));
    let kind = run.kind.clone();
    match kind {
        RunKind::Update { .. } => {
            let Some(x) = find(st, &key).cloned() else { return Task::done(m(Msg::Step(Err(String::new())))) };
            st.busy.insert(key, Busy::Updating);
            request_update(st, &x).map(|r| m(Msg::Step(r.map(|_| None))))
        }
        RunKind::Lock(on) => api::set_lock(st.install.clone(), key, on).map(|r| m(Msg::Step(r.map(|_| None)))),
        RunKind::Delete { .. } => {
            st.busy.insert(key.clone(), Busy::Deleting);
            api::delete_mod(st.install.clone(), key).map(|r| m(Msg::Step(r)))
        }
        RunKind::Share => {
            let i: usize = key.parse().unwrap_or(usize::MAX);
            match st.import.as_ref().and_then(|im| im.entries.get(i)) {
                Some(e) => api::install_shared(st.install.clone(), e).map(|r| m(Msg::Step(r.map(|_| None)))),
                None => Task::done(m(Msg::Step(Err(String::new())))),
            }
        }
    }
}

fn step_done(page: &mut Page, result: Result<Option<String>, String>, cx: &mut Cx) -> Task<Message> {
    let st = &mut page.installed;
    let Some(mut run) = st.run.take() else { return Task::none() };
    let Some((key, name)) = run.current.take() else { return Task::none() };
    st.busy.remove(&key);
    match (&mut run.kind, result) {
        (RunKind::Update { .. }, Ok(_)) => {
            if let Some(x) = find_mut(st, &key) {
                x.has_update = false;
            }
        }
        (RunKind::Update { reasons, .. }, Err(e)) => {
            run.failed.push(name);
            if !e.is_empty() && !reasons.contains(&e) {
                reasons.push(e);
            }
        }
        (RunKind::Lock(on), Ok(_)) => {
            let on = *on;
            if let Some(x) = find_mut(st, &key) {
                x.locked = on;
            }
        }
        (RunKind::Delete { tokens }, Ok(token)) => {
            tokens.extend(token);
            logic::remove_mod(&mut st.mods, &key);
            st.selected.remove(&key);
            st.refilter();
        }
        (RunKind::Share, Ok(_)) => {
            if let Some(e) = st.import.as_mut().and_then(|im| key.parse::<usize>().ok().and_then(|i| im.entries.get_mut(i))) {
                e.installed = true;
                e.selected = false;
            }
        }
        (RunKind::Share, Err(_)) => {
            if let Some(e) = st.import.as_mut().and_then(|im| key.parse::<usize>().ok().and_then(|i| im.entries.get_mut(i))) {
                e.selected = false;
            }
            run.failed.push(name);
        }
        (_, Err(_)) => run.failed.push(name),
    }
    if !run.queue.is_empty() {
        st.run = Some(run);
        return step(page);
    }
    finish_run(page, run, cx)
}

fn finish_run(page: &mut Page, run: Run, cx: &mut Cx) -> Task<Message> {
    let st = &mut page.installed;
    let (failed, total) = (run.failed.len(), run.total);
    let done = (total - failed).to_string();
    let total_s = total.to_string();
    let names = run.failed.join(", ");
    match run.kind {
        RunKind::Update { reasons, bulk } => {
            if bulk {
                st.bulk_busy = false;
            }
            if failed > 0 {
                let mut text = tf("mod_manager.update_all_partial", &[("done", &done), ("total", &total_s), ("names", &names)]);
                if !reasons.is_empty() {
                    text.push('\n');
                    text.push_str(&reasons.join("\n"));
                }
                cx.toast_problem(text);
            } else {
                cx.toast(tf("mod_manager.update_all_done", &[("count", &done)]));
            }
            load(page, cx, false)
        }
        RunKind::Lock(on) => {
            st.bulk_busy = false;
            if failed > 0 {
                cx.toast_problem(tf("mod_manager.bulk_partial", &[("done", &done), ("total", &total_s), ("names", &names)]));
            } else {
                cx.toast(tf(if on { "mod_manager.bulk_locked_count" } else { "mod_manager.bulk_unlocked_count" }, &[("count", &done)]));
            }
            st.refilter();
            Task::none()
        }
        RunKind::Delete { tokens } => {
            st.bulk_busy = false;
            if failed > 0 {
                cx.toast_problem(tf("mod_manager.bulk_partial", &[("done", &done), ("total", &total_s), ("names", &names)]));
            }
            if failed == total {
                return Task::none();
            }
            let message = tf("mod_manager.bulk_deleted_count", &[("count", &done)]);
            if tokens.is_empty() {
                if failed == 0 {
                    cx.toast(message);
                }
            } else {
                cx.toast_undo(message, m(Msg::Undo(tokens, None)));
            }
            Task::none()
        }
        RunKind::Share => {
            if let Some(im) = st.import.as_mut() {
                im.installing = false;
            }
            if failed > 0 {
                cx.toast_problem(tf("mod_manager.share_install_partial", &[("done", &done), ("total", &total_s), ("names", &names)]));
            } else {
                cx.toast(tf("mod_manager.share_install_done", &[("count", &done)]));
                st.import = None;
            }
            load(page, cx, false)
        }
    }
}

fn update_notes_item(x: &InstalledMod) -> AskItem {
    let Some(n) = x.notes.as_ref().filter(|n| !n.entries.is_empty()) else { return AskItem::plain(x.name.clone()) };
    let more = n.total.saturating_sub(n.entries.len());
    AskItem {
        label: x.name.clone(),
        badge: Some(n.entries[0].version.clone()).filter(|v| !v.is_empty()),
        details: n
            .entries
            .iter()
            .map(|e| {
                let title = [e.version.as_str(), e.title.as_str()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" \u{b7} ");
                let quiet = e.notes.is_empty();
                (title, logic::short_date(&e.date), if quiet { t("mod_manager.update_notes_none") } else { e.notes.clone() }, quiet)
            })
            .collect(),
        footer: if more > 0 { tf("mod_manager.update_notes_more", &[("count", &more.to_string())]) } else { String::new() },
    }
}

fn author_url(x: &InstalledMod) -> Option<String> {
    if let Some(handle) = x.hub.as_ref().and_then(|h| h.handle.as_ref()) {
        return Some(format!("{HUB_BASE}/{}", url_component(handle)));
    }
    let id = x.author_id.trim();
    (!id.is_empty()).then(|| format!("https://trovesaurus.com/user={}", url_component(id)))
}

pub fn url_component(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")
}

pub fn update(page: &mut Page, msg: Msg, cx: &mut Cx) -> Task<Message> {
    let task = handle(page, msg, cx);
    page.installed.derive();
    task
}

fn handle(page: &mut Page, msg: Msg, cx: &mut Cx) -> Task<Message> {
    match msg {
        Msg::Install(c) => {
            if c.key.is_empty() || c.key == page.installed.install {
                return Task::none();
            }
            page.installed.install = c.key;
            persist(&page.installed, cx, true);
            if !page.available(super::Tab::Steam) && page.tab == super::Tab::Steam {
                page.tab = super::Tab::Installed;
            }
            page.steam.install_changed();
            return load(page, cx, false);
        }
        Msg::Loaded(generation, quiet, result) => {
            let st = &mut page.installed;
            if generation != st.generation {
                return Task::none();
            }
            st.loading = false;
            match result {
                Ok(data) => {
                    if !data.read_only_configs.is_empty() {
                        cx.toast_problem(tf("mod_manager.cfg_read_only_skipped", &[("mods", &data.read_only_configs.join(", "))]));
                    }
                    if !data.unreadable.is_empty() {
                        cx.toast_problem(tf("mod_manager.unreadable_mods_skipped", &[("files", &data.unreadable.join(", "))]));
                    }
                    st.mods = data.mods;
                    st.load_error = None;
                    st.selected.retain(|p| data_has(&st.mods, p));
                    st.refilter();
                    return enrich(st, false, false);
                }
                Err(e) => {
                    let message = tf("mod_manager.error_loading_mods_error", &[("error", &unknown(&e))]);
                    if quiet {
                        cx.toast_problem(message);
                    } else {
                        st.load_error = Some(message);
                    }
                }
            }
        }
        Msg::HubStates(generation, notify, force, result) => {
            let st = &mut page.installed;
            if generation != st.generation {
                return Task::none();
            }
            if let Ok(states) = result {
                for x in st.mods.iter_mut() {
                    let Some(s) = states.get(&x.path) else { continue };
                    x.beta = s.beta;
                    x.has_update = s.has_update;
                    x.notes = s.notes.clone();
                    if let Some(u) = &s.link.page_url {
                        x.ts_url = Some(u.clone());
                    }
                    x.hub = Some(s.link.clone());
                }
                st.refilter();
            }
            if st.mods.iter().any(|x| x.hub.is_none()) {
                return trovesaurus_pass(st, notify, force);
            }
            st.refreshing = false;
            if notify {
                cx.toast(t("mod_manager.update_state_refreshed"));
            }
        }
        Msg::Urls(generation, result) => {
            let st = &mut page.installed;
            if generation != st.generation {
                return Task::none();
            }
            if let Ok(urls) = result {
                for x in st.mods.iter_mut().filter(|x| x.hub.is_none()) {
                    if let Some(u) = urls.get(&x.path) {
                        x.ts_url = Some(u.clone());
                    }
                }
                st.refilter();
            }
        }
        Msg::Updates(generation, notify, result) => {
            let st = &mut page.installed;
            if generation != st.generation {
                return Task::none();
            }
            st.refreshing = false;
            match result {
                Ok(u) => {
                    for x in st.mods.iter_mut().filter(|x| x.hub.is_none()) {
                        x.has_update = u.updates.get(&x.path).copied().unwrap_or(false);
                        x.notes = u.changes.get(&x.path).cloned();
                    }
                    st.refilter();
                    if notify {
                        cx.toast(t("mod_manager.update_state_refreshed"));
                    }
                }
                Err(e) => {
                    if notify {
                        cx.toast_problem(tf("mod_manager.failed_to_refresh_updates_error", &[("error", &unknown(&e))]));
                    }
                }
            }
        }
        Msg::Watched => {}
        Msg::Query(q) => {
            page.installed.query = q;
            page.installed.refilter();
            persist(&page.installed, cx, false);
        }
        Msg::Status(c) => {
            page.installed.status = Status::from_key(&c.key);
            page.installed.refilter();
            persist(&page.installed, cx, false);
        }
        Msg::Prev | Msg::Next => {
            let st = &mut page.installed;
            let n = st.shown.len();
            if n == 0 {
                st.active = None;
                return Task::none();
            }
            let i = match (st.active, matches!(msg, Msg::Next)) {
                (None, true) => 0,
                (None, false) => n - 1,
                (Some(a), true) => (a + 1) % n,
                (Some(a), false) => (a + n - 1) % n,
            };
            st.active = Some(i);
            let (task, y) = Grid::new(GRID, st.cell(), GAP).reveal(i, st.at);
            st.at.y = y;
            return task;
        }
        Msg::Scrolled(at) => page.installed.at = at,
        Msg::DismissHint => cx.set_pref(HINT_KEY, serde_json::json!("dismissed")),
        Msg::Reload => return load(page, cx, false),
        Msg::Rescan => return super::api::detected_games().map(Message::Games),
        Msg::CheckUpdates => {
            let st = &mut page.installed;
            if st.install.is_empty() {
                return Task::none();
            }
            st.refreshing = true;
            st.generation += 1;
            return enrich(st, true, true);
        }
        Msg::Toggle(path) => {
            let st = &page.installed;
            let Some(x) = find(st, &path) else { return Task::none() };
            if st.busy.contains_key(&path) {
                return Task::none();
            }
            if x.disabled_by_trove {
                let rivals: Vec<String> = x.conflicts_with.iter().filter(|c| c.enabled).map(|c| c.name.clone()).collect();
                if rivals.is_empty() {
                    return handle(page, Msg::Reenable(path, 0), cx);
                }
                let a = Ask {
                    title: tf("mod_manager.reenable_title", &[("name", &x.name)]),
                    message: t("mod_manager.reenable_conflicts_message"),
                    items: rivals.iter().cloned().map(AskItem::plain).collect(),
                    confirm: t("mod_manager.reenable"),
                    danger: false,
                    on_confirm: Message::Answer(Box::new(m(Msg::Reenable(path, rivals.len())))),
                    extra: None,
                };
                super::ask(cx, a, None);
                return Task::none();
            }
            let install = st.install.clone();
            page.installed.busy.insert(path.clone(), Busy::Toggling);
            return api::toggle_mod(install, path.clone()).map(move |r| m(Msg::Toggled(path.clone(), r)));
        }
        Msg::Toggled(path, result) => {
            let st = &mut page.installed;
            st.busy.remove(&path);
            match result {
                Err(e) => cx.toast_problem(tf("mod_manager.failed_to_toggle_mod_error", &[("error", &unknown(&e))])),
                Ok(r) => {
                    let Some(i) = st.mods.iter().position(|x| x.path == path) else { return Task::none() };
                    let x = &mut st.mods[i];
                    x.enabled = r.enabled;
                    x.disabled_by_trove = r.disabled_by_trove;
                    if let Some(p) = r.new_path {
                        if st.selected.remove(&x.path) {
                            st.selected.insert(p.clone());
                        }
                        x.path = p;
                    }
                    let name = x.name.clone();
                    logic::propagate_conflict(&mut st.mods, i);
                    st.refilter();
                    cx.toast(tf(if r.enabled { "mod_manager.enabled_name" } else { "mod_manager.disabled_name" }, &[("name", &name)]));
                }
            }
        }
        Msg::Reenable(path, rivals) => {
            let st = &mut page.installed;
            if st.busy.contains_key(&path) {
                return Task::none();
            }
            st.busy.insert(path.clone(), Busy::Toggling);
            return api::reenable_mod(st.install.clone(), path.clone()).map(move |r| m(Msg::Reenabled(path.clone(), rivals, r)));
        }
        Msg::Reenabled(path, rivals, result) => {
            let name = name_of(&page.installed, &path);
            page.installed.busy.remove(&path);
            match result {
                Err(e) => cx.toast_problem(tf("mod_manager.failed_to_toggle_mod_error", &[("error", &unknown(&e))])),
                Ok(_) if rivals > 0 => cx.toast(tf("mod_manager.reenabled_name_disabled_count", &[("name", &name), ("count", &rivals.to_string())])),
                Ok(_) => cx.toast(tf("mod_manager.enabled_name", &[("name", &name)])),
            }
            return load(page, cx, true);
        }
        Msg::Update(path) => {
            let st = &mut page.installed;
            let Some(x) = find(st, &path).cloned() else { return Task::none() };
            if st.busy.contains_key(&path) || x.locked || x.workshop {
                return Task::none();
            }
            st.busy.insert(path.clone(), Busy::Updating);
            return request_update(st, &x).map(move |r| m(Msg::Updated(path.clone(), r)));
        }
        Msg::Updated(path, result) => {
            let st = &mut page.installed;
            st.busy.remove(&path);
            match result {
                Err(e) => cx.toast_problem(tf("mod_manager.failed_to_update_mod_error", &[("error", &unknown(&e))])),
                Ok(()) => {
                    let name = name_of(st, &path);
                    if let Some(x) = find_mut(st, &path) {
                        x.has_update = false;
                    }
                    cx.toast(tf("mod_manager.updated_name", &[("name", &name)]));
                    return load(page, cx, false);
                }
            }
        }
        Msg::UpdateAll => {
            let paths = page.installed.mods.iter().filter(|x| logic::can_update(x)).map(|x| x.path.clone()).collect();
            return handle(page, Msg::UpdateMany(paths, false), cx);
        }
        Msg::BulkUpdate => {
            let st = &page.installed;
            let paths = logic::targets(&st.mods, &st.selected).update.iter().map(|i| st.mods[*i].path.clone()).collect();
            return handle(page, Msg::UpdateMany(paths, true), cx);
        }
        Msg::UpdateMany(paths, bulk) => {
            let st = &page.installed;
            if st.run.is_some() || paths.is_empty() {
                return Task::none();
            }
            let items: Vec<AskItem> = paths.iter().filter_map(|p| find(st, p)).map(update_notes_item).collect();
            let list_key = if items.iter().any(|i| !i.details.is_empty()) { "mod_manager.update_all_confirm_list_notes" } else { "mod_manager.update_all_confirm_list" };
            let a = Ask {
                title: t("mod_manager.update_all"),
                message: format!("{}\n{}", t("mod_manager.update_all_confirm"), tf(list_key, &[("count", &paths.len().to_string())])),
                items,
                confirm: t("common.update"),
                danger: false,
                on_confirm: Message::Answer(Box::new(m(Msg::UpdateManyGo(paths, bulk)))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::UpdateManyGo(paths, bulk) => {
            let items: Vec<(String, String)> = paths.iter().map(|p| (p.clone(), name_of(&page.installed, p))).collect();
            if bulk {
                page.installed.bulk_busy = true;
            }
            return start_run(page, RunKind::Update { reasons: Vec::new(), bulk }, items);
        }
        Msg::Step(result) => return step_done(page, result, cx),
        Msg::Lock(path) => {
            let st = &mut page.installed;
            let Some(x) = find(st, &path) else { return Task::none() };
            if st.busy.contains_key(&path) || x.workshop {
                return Task::none();
            }
            let next = !x.locked;
            st.busy.insert(path.clone(), Busy::Locking);
            return api::set_lock(st.install.clone(), path.clone(), next).map(move |r| m(Msg::Locked(path.clone(), next, r)));
        }
        Msg::Locked(path, next, result) => {
            let st = &mut page.installed;
            st.busy.remove(&path);
            match result {
                Err(e) => cx.toast_problem(unknown(&e)),
                Ok(()) => {
                    let name = name_of(st, &path);
                    if let Some(x) = find_mut(st, &path) {
                        x.locked = next;
                    }
                    st.refilter();
                    cx.toast(tf(if next { "mod_manager.updates_locked_name" } else { "mod_manager.updates_unlocked_name" }, &[("name", &name)]));
                }
            }
        }
        Msg::Delete(path) => {
            let Some(x) = find(&page.installed, &path) else { return Task::none() };
            if page.installed.busy.contains_key(&path) || x.workshop {
                return Task::none();
            }
            let a = Ask {
                title: t("common.delete_mod"),
                message: tf("common.are_you_sure_you_want_to_permanently_del_7a0256", &[("name", &x.name)]),
                items: Vec::new(),
                confirm: t("common.delete"),
                danger: true,
                on_confirm: Message::Answer(Box::new(m(Msg::DeleteGo(path)))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::DeleteGo(path) => {
            let st = &mut page.installed;
            st.busy.insert(path.clone(), Busy::Deleting);
            return api::delete_mod(st.install.clone(), path.clone()).map(move |r| m(Msg::Deleted(path.clone(), r)));
        }
        Msg::Deleted(path, result) => {
            let st = &mut page.installed;
            st.busy.remove(&path);
            match result {
                Err(e) => cx.toast_problem(tf("common.failed_to_delete_mod_error", &[("error", &unknown(&e))])),
                Ok(token) => {
                    let snapshot = find(st, &path).cloned();
                    let name = snapshot.as_ref().map(|x| x.name.clone()).unwrap_or_default();
                    logic::remove_mod(&mut st.mods, &path);
                    st.selected.remove(&path);
                    st.refilter();
                    let text = tf("common.deleted_name", &[("name", &name)]);
                    match token {
                        Some(tok) => cx.toast_undo(text, m(Msg::Undo(vec![tok], snapshot.map(Box::new)))),
                        None => cx.toast(text),
                    }
                }
            }
        }
        Msg::Undo(tokens, snapshot) => {
            let total = tokens.len();
            return api::undo_delete(tokens).map(move |r| m(Msg::Undone(snapshot.clone(), total, r)));
        }
        Msg::Undone(snapshot, total, result) => {
            let failed = result.as_ref().map(|f| *f).unwrap_or(total);
            if failed > 0 {
                let detail = match &result {
                    Err(e) => e.clone(),
                    Ok(_) => format!("{failed}/{total}"),
                };
                cx.toast_problem(tf("common.undo_failed_error", &[("error", &detail)]));
            } else {
                cx.toast(t("common.deletion_undone"));
            }
            match snapshot {
                Some(x) if failed == 0 => {
                    page.installed.mods.insert(0, *x);
                    page.installed.refilter();
                }
                Some(_) => {}
                None => return load(page, cx, true),
            }
        }
        Msg::Unsubscribe(path) => {
            let Some(x) = find(&page.installed, &path) else { return Task::none() };
            if !x.workshop || page.installed.busy.contains_key(&path) {
                return Task::none();
            }
            let a = Ask {
                title: t("mod_manager.unsubscribe"),
                message: tf("mod_manager.unsubscribe_confirm", &[("name", &x.name)]),
                items: Vec::new(),
                confirm: t("mod_manager.unsubscribe"),
                danger: true,
                on_confirm: Message::Answer(Box::new(m(Msg::UnsubscribeGo(path)))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::UnsubscribeGo(path) => {
            let st = &mut page.installed;
            st.busy.insert(path.clone(), Busy::Unsubscribing);
            return api::unsubscribe(st.install.clone(), path.clone()).map(move |r| m(Msg::Unsubscribed(path.clone(), r)));
        }
        Msg::Unsubscribed(path, result) => {
            let st = &mut page.installed;
            st.busy.remove(&path);
            let name = name_of(st, &path);
            match result {
                Err(p) if p.code == "STEAM_UNAVAILABLE" => cx.toast_problem(t("mod_manager.unsubscribe_steam_unavailable")),
                Err(p) => cx.toast_problem(tf("mod_manager.unsubscribe_failed_error", &[("error", &unknown(&p.error))])),
                Ok(()) => {
                    logic::remove_mod(&mut st.mods, &path);
                    st.selected.remove(&path);
                    st.refilter();
                    cx.toast(tf("mod_manager.unsubscribed_name", &[("name", &name)]));
                }
            }
        }
        Msg::Menu(path) => {
            let st = &page.installed;
            if st.select_mode {
                return Task::none();
            }
            let Some(x) = find(st, &path) else { return Task::none() };
            let p = || path.clone();
            let toggle_label = if x.enabled {
                "native.mod_manager.menu_disable"
            } else if x.disabled_by_trove {
                "native.mod_manager.menu_reenable"
            } else {
                "native.mod_manager.menu_enable"
            };
            let mut items = vec![MenuItem::new(t(toggle_label), m(Msg::Toggle(p()))).icon(if x.enabled { Icon::Close } else { Icon::Check })];
            if logic::can_update(x) {
                items.push(MenuItem::new(t("app.install_update"), m(Msg::Update(p()))).icon(Icon::RotateLeft));
            }
            if logic::can_manage(x) {
                items.push(MenuItem::new(t(if x.locked { "native.mod_manager.menu_unlock" } else { "native.mod_manager.menu_lock" }), m(Msg::Lock(p()))).icon(Icon::Sliders));
            }
            if x.hub.is_some() {
                items.push(MenuItem::new(t("native.mod_manager.menu_switch_variant"), m(Msg::Variants(p()))).icon(Icon::Cubes));
            }
            if logic::can_manage(x) {
                items.push(MenuItem::new(t("common.delete_mod"), m(Msg::Delete(p()))).icon(Icon::Trash).danger());
            }
            if x.workshop {
                items.push(MenuItem::new(t("mod_manager.unsubscribe"), m(Msg::Unsubscribe(p()))).icon(Icon::Close).danger());
            }
            items.push(MenuItem::separator());
            items.push(MenuItem::new(t("native.mod_manager.menu_copy_name"), Message::Copy(x.name.clone())).icon(Icon::Copy));
            cx.menu(items);
        }
        Msg::Preview(path) => {
            let Some(x) = find(&page.installed, &path) else { return Task::none() };
            let Some(data) = x.image.clone() else { return Task::none() };
            page.preview = Some(Preview { picture: Picture::Loading, caption: x.name.clone(), link: None });
            return api::full_preview(data).map(Message::Preview);
        }
        Msg::Author(path) => {
            if let Some(url) = find(&page.installed, &path).and_then(author_url) {
                cx.open_url(url);
            }
        }
        Msg::SelectMode => {
            let st = &mut page.installed;
            st.select_mode = !st.select_mode;
            if !st.select_mode {
                st.selected.clear();
                st.last_selected = None;
            }
        }
        Msg::Select(path) => {
            let st = &mut page.installed;
            if !st.select_mode {
                return Task::none();
            }
            let on = !st.selected.contains(&path);
            let index = st.shown.iter().position(|i| st.mods[*i].path == path);
            let range = match (index, st.last_selected) {
                (Some(i), Some(last)) if crate::ui::pointer::modifiers().shift() => i.min(last)..=i.max(last),
                (Some(i), _) => i..=i,
                (None, _) => 0..=0,
            };
            let paths: Vec<String> = if index.is_some() { st.shown[range].iter().filter_map(|i| st.mods.get(*i).map(|x| x.path.clone())).collect() } else { vec![path] };
            for p in paths {
                if on {
                    st.selected.insert(p);
                } else {
                    st.selected.remove(&p);
                }
            }
            if index.is_some() {
                st.last_selected = index;
            }
        }
        Msg::FocusSearch => return focus_field(SEARCH_ID),
        Msg::SelectAll => {
            let st = &mut page.installed;
            let paths: Vec<String> = st.shown.iter().map(|i| st.mods[*i].path.clone()).collect();
            st.selected.extend(paths);
        }
        Msg::ClearSelection => {
            page.installed.selected.clear();
            page.installed.last_selected = None;
        }
        Msg::BulkEnable(on) => {
            let st = &mut page.installed;
            let tg = logic::targets(&st.mods, &st.selected);
            let idx = if on { tg.enable } else { tg.disable };
            if st.bulk_busy || idx.is_empty() {
                return Task::none();
            }
            st.bulk_busy = true;
            let list: Vec<(String, String)> = idx.iter().map(|i| (st.mods[*i].path.clone(), st.mods[*i].name.clone())).collect();
            for (p, _) in &list {
                st.busy.insert(p.clone(), Busy::Toggling);
            }
            let paths = list.iter().map(|(p, _)| p.clone()).collect();
            return api::set_mods_enabled(st.install.clone(), paths, on).map(move |r| m(Msg::BulkEnabled(on, list.clone(), r)));
        }
        Msg::BulkEnabled(on, list, result) => {
            let st = &mut page.installed;
            st.bulk_busy = false;
            for (p, _) in &list {
                st.busy.remove(p);
            }
            match result {
                Err(e) => cx.toast_problem(tf("mod_manager.failed_to_toggle_mod_error", &[("error", &unknown(&e))])),
                Ok(r) => {
                    for (from, to) in &r.moved {
                        if st.selected.remove(from) {
                            st.selected.insert(to.clone());
                        }
                    }
                    let done = (list.len() - r.failed.len()).to_string();
                    if r.failed.is_empty() {
                        cx.toast(tf(if on { "mod_manager.bulk_enabled_count" } else { "mod_manager.bulk_disabled_count" }, &[("count", &done)]));
                    } else {
                        let names: Vec<String> = r.failed.iter().map(|f| list.iter().find(|(p, _)| p == f).map(|(_, n)| n.clone()).unwrap_or_else(|| f.clone())).collect();
                        cx.toast_problem(tf("mod_manager.bulk_partial", &[("done", &done), ("total", &list.len().to_string()), ("names", &names.join(", "))]));
                    }
                }
            }
            return load(page, cx, true);
        }
        Msg::BulkLock(on) => {
            let st = &mut page.installed;
            let tg = logic::targets(&st.mods, &st.selected);
            let idx = if on { tg.lock } else { tg.unlock };
            if st.bulk_busy || st.run.is_some() || idx.is_empty() {
                return Task::none();
            }
            st.bulk_busy = true;
            let items = idx.iter().map(|i| (st.mods[*i].path.clone(), st.mods[*i].name.clone())).collect();
            return start_run(page, RunKind::Lock(on), items);
        }
        Msg::BulkDelete => {
            let st = &page.installed;
            let idx = logic::targets(&st.mods, &st.selected).remove;
            if st.bulk_busy || idx.is_empty() {
                return Task::none();
            }
            let count = idx.len().to_string();
            let a = Ask {
                title: tf("mod_manager.bulk_delete_title", &[("count", &count)]),
                message: t("mod_manager.bulk_delete_message"),
                items: idx.iter().map(|i| AskItem::plain(st.mods[*i].name.clone())).collect(),
                confirm: t("common.delete"),
                danger: true,
                on_confirm: Message::Answer(Box::new(m(Msg::BulkDeleteGo))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::BulkDeleteGo => {
            let st = &mut page.installed;
            let idx = logic::targets(&st.mods, &st.selected).remove;
            if st.run.is_some() || idx.is_empty() {
                return Task::none();
            }
            st.bulk_busy = true;
            let items = idx.iter().map(|i| (st.mods[*i].path.clone(), st.mods[*i].name.clone())).collect();
            return start_run(page, RunKind::Delete { tokens: Vec::new() }, items);
        }
        Msg::Maintenance => page.installed.maintenance = !page.installed.maintenance,
        Msg::FixNames => {
            let st = &mut page.installed;
            if st.install.is_empty() {
                cx.toast_problem(t("common.select_a_game_first"));
                return Task::none();
            }
            st.fixing = true;
            return api::fix_names(st.install.clone()).map(|r| m(Msg::Fixed(r)));
        }
        Msg::Fixed(result) => {
            page.installed.fixing = false;
            match result {
                Ok(n) => {
                    cx.toast(tf("mod_manager.fixed_count_mod_file_names", &[("count", &n.to_string())]));
                    return load(page, cx, false);
                }
                Err(e) => cx.toast_problem(tf("mod_manager.failed_to_fix_names_error", &[("error", &unknown(&e))])),
            }
        }
        Msg::ClearCache => {
            let a = Ask {
                title: t("common.clear_cache"),
                message: t("mod_manager.clear_mod_manager_cache_files_now"),
                items: Vec::new(),
                confirm: t("common.clear"),
                danger: false,
                on_confirm: Message::Answer(Box::new(m(Msg::ClearCacheGo))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::ClearCacheGo => {
            page.installed.clearing = true;
            return api::clear_mod_manager_cache().map(|r| m(Msg::Cleared(r)));
        }
        Msg::Cleared(result) => {
            page.installed.clearing = false;
            match result {
                Ok(()) => cx.toast(t("mod_manager.mod_manager_cache_cleared")),
                Err(e) => cx.toast_problem(tf("common.failed_to_clear_cache_error", &[("error", &unknown(&e))])),
            }
        }
        Msg::ImportTpack => {
            let st = &mut page.installed;
            if !HUB || st.importing {
                return Task::none();
            }
            if st.install.is_empty() {
                cx.toast_problem(t("common.select_a_game_first"));
                return Task::none();
            }
            st.importing = true;
            return api::import_tpack(st.install.clone()).map(|r| m(Msg::Imported(r)));
        }
        Msg::Imported(result) => {
            page.installed.importing = false;
            match result {
                Err(e) => cx.toast_problem(tf("mod_manager.import_tpack_failed", &[("error", &unknown(&e))])),
                Ok(None) => {}
                Ok(Some(p)) => {
                    pack_toast(p, cx);
                    return load(page, cx, false);
                }
            }
        }
        Msg::AutoUpdate => {
            let on = cx.shared.settings.flag("auto_update_mods", false);
            if on {
                return handle(page, Msg::AutoUpdateSet(false), cx);
            }
            let locked: Vec<String> = page.installed.mods.iter().filter(|x| x.locked).map(|x| x.name.clone()).collect();
            let tail = if locked.is_empty() { t("mod_manager.auto_update_no_locked") } else { tf("mod_manager.auto_update_locked_list", &[("count", &locked.len().to_string())]) };
            let a = Ask {
                title: t("mod_manager.auto_update_enable_title"),
                message: format!("{}\n{}", t("mod_manager.auto_update_enable_confirm"), tail),
                items: locked.into_iter().map(AskItem::plain).collect(),
                confirm: t("mod_manager.enable"),
                danger: false,
                on_confirm: Message::Answer(Box::new(m(Msg::AutoUpdateSet(true)))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::AutoUpdateSet(on) => {
            cx.edit_settings(|s| s.set("auto_update_mods", json!(on)));
            cx.toast(t(if on { "mod_manager.auto_update_enabled" } else { "mod_manager.auto_update_disabled" }));
        }
        Msg::Profiles(result) => {
            let st = &mut page.installed;
            if let Ok(list) = result {
                st.profiles = list;
                if !st.profiles.iter().any(|p| p.id == st.profile) {
                    st.profile = st.profiles.first().map(|p| p.id.clone()).unwrap_or_default();
                }
            }
        }
        Msg::Profile(c) => page.installed.profile = c.key,
        Msg::Apply => {
            let st = &mut page.installed;
            let Some(p) = selected_profile(st).cloned() else { return Task::none() };
            if st.install.is_empty() {
                cx.toast_problem(t("common.select_a_game_first"));
                return Task::none();
            }
            if st.applying {
                return Task::none();
            }
            st.applying = true;
            return api::check_profile(p.id).map(|r| m(Msg::Checked(r)));
        }
        Msg::Checked(result) => {
            if let Ok((true, n)) = result {
                if n > 0 {
                    let a = Ask {
                        title: t("profiles.updates_available_title"),
                        message: tf("profiles.updates_available_message", &[("count", &n.to_string())]),
                        items: Vec::new(),
                        confirm: t("profiles.update_then_apply"),
                        danger: false,
                        on_confirm: Message::Answer(Box::new(m(Msg::ApplyConfirm(true)))),
                        extra: Some((t("profiles.apply_without_update"), Message::Answer(Box::new(m(Msg::ApplyConfirm(false)))))),
                    };
                    super::ask(cx, a, Some(m(Msg::ApplyCancel)));
                    return Task::none();
                }
            }
            return handle(page, Msg::ApplyConfirm(false), cx);
        }
        Msg::ApplyConfirm(do_update) => {
            let Some(p) = selected_profile(&page.installed) else {
                page.installed.applying = false;
                return Task::none();
            };
            let a = Ask {
                title: tf("profiles.apply_confirm_title", &[("name", &p.name)]),
                message: t("profiles.apply_full_switch_warning"),
                items: Vec::new(),
                confirm: t("profiles.apply"),
                danger: true,
                on_confirm: Message::Answer(Box::new(m(Msg::ApplyGo(do_update)))),
                extra: None,
            };
            super::ask(cx, a, Some(m(Msg::ApplyCancel)));
        }
        Msg::ApplyCancel => page.installed.applying = false,
        Msg::ApplyGo(do_update) => {
            let st = &page.installed;
            let Some(p) = selected_profile(st).cloned() else { return handle(page, Msg::ApplyCancel, cx) };
            if do_update {
                return api::update_profile(p.id).map(|r| m(Msg::ProfileUpdated(r)));
            }
            return api::apply_profile(st.install.clone(), p.id).map(|r| m(Msg::Applied(r)));
        }
        Msg::ProfileUpdated(result) => match result {
            Err(e) => {
                page.installed.applying = false;
                cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))]));
            }
            Ok(()) => return handle(page, Msg::ApplyGo(false), cx),
        },
        Msg::Applied(result) => {
            page.installed.applying = false;
            match result {
                Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
                Ok((installed, disabled)) => {
                    let name = selected_profile(&page.installed).map(|p| p.name.clone()).unwrap_or_default();
                    cx.toast(tf("profiles.applied", &[("name", &name), ("count", &installed.to_string()), ("disabled", &disabled.to_string())]));
                    return Task::batch([load_profiles(), load(page, cx, false)]);
                }
            }
        }
        Msg::RenameOpen => {
            if let Some(p) = selected_profile(&page.installed) {
                page.installed.rename = Some((p.id.clone(), p.name.clone(), false));
                return focus_field(RENAME_INPUT);
            }
        }
        Msg::RenameInput(v) => {
            if let Some(r) = page.installed.rename.as_mut() {
                r.1 = v;
            }
        }
        Msg::RenameSave => {
            let Some(r) = page.installed.rename.as_mut() else { return Task::none() };
            let name = r.1.trim().to_string();
            if name.is_empty() || r.2 {
                return Task::none();
            }
            r.2 = true;
            return api::rename_profile(r.0.clone(), name.clone()).map(move |res| m(Msg::Renamed(name.clone(), res)));
        }
        Msg::RenameClose => page.installed.rename = None,
        Msg::Renamed(name, result) => match result {
            Err(e) => {
                if let Some(r) = page.installed.rename.as_mut() {
                    r.2 = false;
                }
                cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))]));
            }
            Ok(()) => {
                cx.toast(tf("profiles.renamed", &[("name", &name)]));
                page.installed.rename = None;
                return load_profiles();
            }
        },
        Msg::RemoveProfile => {
            let Some(p) = selected_profile(&page.installed) else { return Task::none() };
            let a = Ask {
                title: t("profiles.remove_confirm_title"),
                message: tf("profiles.remove_confirm_message", &[("name", &p.name)]),
                items: Vec::new(),
                confirm: t("profiles.remove"),
                danger: true,
                on_confirm: Message::Answer(Box::new(m(Msg::RemoveProfileGo))),
                extra: None,
            };
            super::ask(cx, a, None);
        }
        Msg::RemoveProfileGo => {
            let Some(p) = selected_profile(&page.installed).cloned() else { return Task::none() };
            return api::delete_profile(p.id).map(move |r| m(Msg::ProfileRemoved(p.name.clone(), r)));
        }
        Msg::ProfileRemoved(name, result) => match result {
            Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
            Ok(()) => {
                cx.toast(tf("profiles.removed", &[("name", &name)]));
                return load_profiles();
            }
        },
        Msg::ShareOpen => {
            let st = &mut page.installed;
            if st.install.is_empty() {
                return Task::none();
            }
            st.share = Some(ShareModal { busy: true, share: Share::default() });
            return api::create_share_code(st.install.clone()).map(|r| m(Msg::ShareMade(r)));
        }
        Msg::ShareMade(result) => {
            if let Some(s) = page.installed.share.as_mut() {
                s.busy = false;
                s.share = result.unwrap_or_else(|e| Share { error: Some(e), ..Default::default() });
            }
        }
        Msg::ShareClose => page.installed.share = None,
        Msg::ImportOpen => {
            if page.installed.install.is_empty() {
                return Task::none();
            }
            page.installed.import = Some(ImportModal::default());
            return iced::widget::operation::focus(IMPORT_INPUT);
        }
        Msg::ImportText(text) => {
            let Some(im) = page.installed.import.as_mut() else { return Task::none() };
            if im.installing {
                return Task::none();
            }
            im.text = text;
            im.entries.clear();
            im.error = None;
            im.reading = false;
            im.generation += 1;
            if im.text.trim().is_empty() {
                return Task::none();
            }
            let generation = im.generation;
            return crate::core::after(Duration::from_millis(300)).map(move |_| m(Msg::ImportRead(generation)));
        }
        Msg::ImportRead(generation) => {
            let install = page.installed.install.clone();
            let Some(im) = page.installed.import.as_mut().filter(|im| im.generation == generation) else { return Task::none() };
            im.reading = true;
            let text = im.text.clone();
            return api::read_share_code(install, text.clone()).map(move |r| m(Msg::ImportReadDone(text.clone(), r)));
        }
        Msg::ImportReadDone(text, result) => {
            let Some(im) = page.installed.import.as_mut().filter(|im| im.text == text) else { return Task::none() };
            im.reading = false;
            match result {
                Ok(entries) => im.entries = entries,
                Err(e) => im.error = Some(unknown(&e)),
            }
        }
        Msg::ImportPick(i, on) => {
            if let Some(e) = page.installed.import.as_mut().filter(|im| !im.installing).and_then(|im| im.entries.get_mut(i)) {
                if e.available {
                    e.selected = on;
                }
            }
        }
        Msg::ImportInstall => {
            let Some(im) = page.installed.import.as_mut() else { return Task::none() };
            if im.installing || page.installed.run.is_some() {
                return Task::none();
            }
            let items: Vec<(String, String)> = im.entries.iter().enumerate().filter(|(_, e)| e.selected && e.available).map(|(i, e)| (i.to_string(), share_entry_name(e))).collect();
            if items.is_empty() {
                return Task::none();
            }
            im.installing = true;
            return start_run(page, RunKind::Share, items);
        }
        Msg::ImportClose => {
            if !page.installed.import.as_ref().is_some_and(|im| im.installing) {
                page.installed.import = None;
            }
        }
        Msg::Variants(path) => {
            if !HUB {
                return Task::none();
            }
            let Some(r) = find(&page.installed, &path).and_then(|x| x.hub.as_ref()).map(|h| h.r.clone()) else { return Task::none() };
            return api::hub_variants(r).map(move |res| m(Msg::VariantsLoaded(path.clone(), res)));
        }
        Msg::VariantsLoaded(path, result) => match result {
            Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
            Ok(v) if v.is_empty() => cx.toast_problem(t("mods_hub.no_releases")),
            Ok(variants) => {
                let Some(x) = find(&page.installed, &path) else { return Task::none() };
                let Some(h) = &x.hub else { return Task::none() };
                page.installed.picker = Some(Picker { path: path.clone(), name: x.name.clone(), r: h.r.clone(), installed: h.branch.clone(), variants });
            }
        },
        Msg::VariantInstall(branch) => {
            let Some(p) = page.installed.picker.take() else { return Task::none() };
            let _ = p.path;
            return api::install_hub_sync(page.installed.install.clone(), p.r, Some(branch)).map(|r| m(Msg::VariantInstalled(r)));
        }
        Msg::VariantInstalled(result) => match result {
            Err(e) => cx.toast_problem(tf("mods_hub.error_error", &[("error", &unknown(&e))])),
            Ok(()) => {
                cx.toast(t("common.installed"));
                return load(page, cx, false);
            }
        },
        Msg::PickerClose => page.installed.picker = None,
        Msg::WatchFired(generation) => {
            let st = &mut page.installed;
            if generation != st.watch_generation {
                return Task::none();
            }
            if st.mutating() || page.tab != super::Tab::Installed || !cx.shared.is_current(crate::pages::Page::ModManager) {
                st.refresh_pending = true;
                return Task::none();
            }
            st.refresh_pending = false;
            return load(page, cx, true);
        }
    }
    Task::none()
}

fn data_has(mods: &[InstalledMod], path: &str) -> bool {
    mods.iter().any(|x| x.path == path)
}

pub fn pack_toast(p: api::PackInstall, cx: &mut Cx) {
    let count = p.installed.to_string();
    if p.quarantined > 0 {
        cx.toast(tf("modpacks.installed_with_quarantine", &[("count", &count), ("disabled", &p.quarantined.to_string())]));
    } else {
        cx.toast(tf("modpacks.installed_summary", &[("count", &count)]));
    }
}

fn selected_profile(st: &State) -> Option<&Profile> {
    st.profiles.iter().find(|p| p.id == st.profile)
}

fn source_label(source: &str) -> String {
    match source {
        "hub" => t("mod_manager.mods_hub"),
        "trovesaurus" => t("mod_manager.trovesaurus"),
        "workshop" => t("steam.title"),
        other => t(other),
    }
}

fn share_entry_name(e: &ShareEntry) -> String {
    if e.name.is_empty() {
        let id = match &e.id {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        format!("{} {}", source_label(&e.source), id)
    } else {
        e.name.clone()
    }
}

const IMPORT_INPUT: &str = "mm-share-import-input";

// --- View --------------------------------------------------------------------------------

pub fn view<'a>(page: &'a Page, shared: &'a Shared) -> Element<'a, Message> {
    let st = &page.installed;
    let none = st.install.is_empty();
    let mut col = Column::new().spacing(S3).height(Length::Fill).push(toolbar(page, shared));

    let status_options: Vec<Choice> = Status::ALL.iter().map(|s| Choice::new(s.key(), t(s.label_id()))).collect();
    let counts = tf("mod_manager.showing_shown_of_filtered_filtered_mods_c83e95", &[("shown", &st.shown.len().to_string()), ("filtered", &st.shown.len().to_string()), ("total", &st.mods.len().to_string())]);
    let search = row![
        container(search_field_id(Some(SEARCH_ID), &t("mod_manager.search_mods_by_name_or_author"), &st.query, |q| m(Msg::Query(q)))).width(Length::Fill),
        ibtn(Kind::Secondary, Icon::ArrowUp, t("mod_manager.previous_result_arrow_up"), Some(m(Msg::Prev))),
        ibtn(Kind::Secondary, Icon::ArrowDown, t("mod_manager.next_result_arrow_down"), Some(m(Msg::Next))),
        pick(status_options, st.status.key(), Length::Fixed(200.0), |c| m(Msg::Status(c))),
        btn(if st.select_mode { Kind::Secondary } else { Kind::Ghost }, Some(Icon::ListCheck), t("mod_manager.select_mods"), None, (!st.mods.is_empty()).then(|| m(Msg::SelectMode))),
        label(counts),
    ]
    .spacing(CONTROL_GAP)
    .align_y(Alignment::Center);
    col = col.push(search);
    if shared.settings.pref(HINT_KEY).and_then(Value::as_str) != Some("dismissed") {
        col = col.push(
            row![label(t("common.shortcuts_ctrl_cmd_f_focus_search_arrow_14b197")).width(Length::Fill), icon_button(Icon::Close, t("common.hide_this_tip"), Some(m(Msg::DismissHint)))]
                .spacing(S2)
                .align_y(Alignment::Center),
        );
    }
    if st.select_mode {
        col = col.push(bulk_bar(st));
    }

    let body: Element<'a, Message> = if st.loading {
        loading_state(st.status_text.clone())
    } else if none {
        widgets::state_line(t("mod_manager.select_a_game_installation_to_view_insta_fd57c0"), false)
    } else if let Some(e) = &st.load_error {
        widgets::state_line(e.clone(), true)
    } else if st.mods.is_empty() {
        widgets::state_line(t("mod_manager.no_mods_found_in_the_selected_directory"), false)
    } else if st.shown.is_empty() {
        widgets::state_line(t("mod_manager.no_mods_match_your_current_filters"), false)
    } else {
        virtual_grid_flat(Grid::new(GRID, st.cell(), GAP), st.shown.len(), st.at, move |i| mod_card(st, i), |at| m(Msg::Scrolled(at)))
    };
    col.push(container(body).height(Length::Fill).width(Length::Fill)).into()
}

fn toolbar<'a>(page: &'a Page, shared: &'a Shared) -> Element<'a, Message> {
    let st = &page.installed;
    let none = st.install.is_empty();
    let mut context = row![column![
        label(t("mod_manager.current_trove_path")),
        row![
            pick(super::game_choices(&page.games, "mod_manager.searching_for_game_installs"), &st.install, Length::Fill, |c| m(Msg::Install(c))),
            ibtn(Kind::Secondary, Icon::FolderOpen, t("common.open_selected_game_folder"), (!none && !st.loading).then(|| Message::OpenFolder(st.install.clone()))),
        ]
        .spacing(S2)
        .align_y(Alignment::Center)
    ]
    .spacing(S1)
    .width(Length::FillPortion(1))]
    .spacing(S4)
    .align_y(Alignment::End);
    if HUB {
        let options: Vec<Choice> = if st.profiles.is_empty() {
            vec![Choice::new("", t("profiles.no_profiles"))]
        } else {
            st.profiles
                .iter()
                .map(|p| Choice::new(&p.id, tf("profiles.option_label", &[("name", &if p.name.is_empty() { t("profiles.untitled") } else { p.name.clone() }), ("count", &p.mod_count.to_string())])))
                .collect()
        };
        let has = selected_profile(st).is_some();
        let apply_caption = if st.applying { t("profiles.applying_short") } else { t("profiles.apply") };
        context = context.push(
            column![
                label(t("profiles.profiles")),
                row![
                    pick(options, &st.profile, Length::Fill, |c| m(Msg::Profile(c))),
                    btn(Kind::Secondary, Some(Icon::CircleCheck), apply_caption, None, (has && !none && !st.applying).then(|| m(Msg::Apply))),
                    ibtn(Kind::Ghost, Icon::Pen, t("profiles.rename"), has.then(|| m(Msg::RenameOpen))),
                    ibtn(Kind::Ghost, Icon::Trash, t("profiles.remove"), has.then(|| m(Msg::RemoveProfile))),
                ]
                .spacing(S2)
                .align_y(Alignment::Center)
            ]
            .spacing(S1)
            .width(Length::FillPortion(1)),
        );
    }

    let updatable = st.counts.updatable;
    let updating = st.run.as_ref().is_some_and(|r| matches!(r.kind, RunKind::Update { .. }));
    let auto_on = shared.settings.flag("auto_update_mods", false);
    let mut actions = row![
        btn(
            Kind::Primary,
            Some(Icon::Download),
            if updating { t("mod_manager.updating") } else { t("mod_manager.update_all") },
            (!updating).then_some(updatable),
            (!none && !updating && updatable > 0).then(|| m(Msg::UpdateAll))
        ),
        btn(Kind::Secondary, Some(Icon::Search), if st.refreshing { t("mod_manager.checking") } else { t("mod_manager.check_updates") }, None, (!none && !st.refreshing).then(|| m(Msg::CheckUpdates))),
        btn(Kind::Secondary, Some(Icon::Refresh), t("mod_manager.reload_mods"), None, (!none && !st.loading).then(|| m(Msg::Reload))),
        btn(Kind::Secondary, Some(Icon::RotateLeft), t("mod_manager.find_installs"), None, Some(m(Msg::Rescan))),
    ]
    .spacing(CONTROL_GAP)
    .align_y(Alignment::Center);
    if HUB {
        actions = actions.push(btn(Kind::Secondary, Some(Icon::Import), if st.importing { t("mod_manager.importing") } else { t("mod_manager.import_tpack") }, None, (!none && !st.importing).then(|| m(Msg::ImportTpack))));
    }
    actions = actions
        .push(btn(Kind::Secondary, Some(Icon::Share), t("mod_manager.share_mods"), None, (!none && !st.loading).then(|| m(Msg::ShareOpen))))
        .push(btn(Kind::Secondary, Some(Icon::Paste), t("mod_manager.paste_share_code"), None, (!none).then(|| m(Msg::ImportOpen))))
        .push(row![toggle(auto_on, |_| m(Msg::AutoUpdate)), tip(body(t("mod_manager.auto_update")), t("mod_manager.auto_update_title"))].spacing(S2).align_y(Alignment::Center))
        .push(btn(Kind::Ghost, Some(Icon::Wrench), t("mod_manager.maintenance"), None, Some(m(Msg::Maintenance))));
    let mut col = column![context, actions.wrap()].spacing(S3);
    if st.maintenance {
        col = col.push(
            row![
                btn(Kind::Secondary, Some(Icon::Tag), if st.fixing { t("mod_manager.processing") } else { t("mod_manager.fix_names") }, None, (!none && !st.fixing).then(|| m(Msg::FixNames))),
                btn(Kind::Secondary, Some(Icon::Broom), if st.clearing { t("mod_manager.clearing") } else { t("common.clear_cache") }, None, (!st.clearing).then(|| m(Msg::ClearCache))),
                label(t("mod_manager.advanced_actions")),
            ]
            .spacing(CONTROL_GAP)
            .align_y(Alignment::Center),
        );
    }
    card(col).into()
}

fn bulk_bar<'a>(st: &'a State) -> Element<'a, Message> {
    let tg = &st.counts.targets;
    let (selected, hidden, all_shown) = (st.counts.selected, st.counts.hidden, st.counts.all_shown);
    let busy = st.bulk_busy;
    let updating = st.run.is_some();
    let mut left = row![body(tf("mod_manager.selected_count", &[("count", &selected.to_string())])).font(weight(iced::font::Weight::Semibold))].spacing(S2).align_y(Alignment::Center);
    if hidden > 0 {
        left = left.push(label(tf("mod_manager.selected_hidden_count", &[("count", &hidden.to_string())])));
    }
    left = left
        .push(btn(Kind::Ghost, None, t("mod_manager.select_all_shown"), None, (!all_shown && !st.shown.is_empty()).then(|| m(Msg::SelectAll))))
        .push(btn(Kind::Ghost, None, t("mod_manager.clear_selection"), None, (selected > 0).then(|| m(Msg::ClearSelection))));
    let right = row![
        btn(Kind::Secondary, Some(Icon::CircleCheck), t("mod_manager.enable"), Some(tg.enable.len()), (!busy && !tg.enable.is_empty()).then(|| m(Msg::BulkEnable(true)))),
        btn(Kind::Secondary, Some(Icon::Pause), t("mod_manager.disable"), Some(tg.disable.len()), (!busy && !tg.disable.is_empty()).then(|| m(Msg::BulkEnable(false)))),
        btn(Kind::Secondary, Some(Icon::Download), t("common.update"), Some(tg.update.len()), (!busy && !updating && !tg.update.is_empty()).then(|| m(Msg::BulkUpdate))),
        btn(Kind::Secondary, Some(Icon::Lock), t("mod_manager.lock"), Some(tg.lock.len()), (!busy && !tg.lock.is_empty()).then(|| m(Msg::BulkLock(true)))),
        btn(Kind::Secondary, Some(Icon::Unlock), t("mod_manager.unlock"), Some(tg.unlock.len()), (!busy && !tg.unlock.is_empty()).then(|| m(Msg::BulkLock(false)))),
        btn(Kind::Danger, Some(Icon::Trash), t("common.delete"), Some(tg.remove.len()), (!busy && !tg.remove.is_empty()).then(|| m(Msg::BulkDelete))),
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    card(wrap(vec![left.into(), Space::new().width(S4).into(), right.into()])).padding([8, 14]).into()
}

fn pill_tag<'a>(caption: String, tone: PillTone) -> Element<'a, Message> {
    pill(caption, tone)
}

fn mod_card<'a>(st: &'a State, i: usize) -> Element<'a, Message> {
    let x = &st.mods[st.shown[i]];
    let busy = st.busy.get(&x.path).copied();
    let active = logic::active_conflict(x);
    let selected = st.select_mode && st.selected.contains(&x.path);
    let path = || x.path.clone();

    let mut top = row![].spacing(S1).align_y(Alignment::Center);
    if st.select_mode {
        top = top.push(icheckbox(selected).size(16).style(|theme, status| {
            let a = accent(theme);
            let on = matches!(status, icheckbox::Status::Active { is_checked: true } | icheckbox::Status::Hovered { is_checked: true });
            icheckbox::Style { background: Background::Color(if on { a } else { PAGE }), icon_color: accent_ink(theme), border: border(if on { a } else { HAIRLINE }, 4.0), text_color: None }
        }));
    }
    if x.has_conflicts {
        let title = if active { t("mod_manager.critical_conflict") } else { t("mod_manager.potential_conflict") };
        let names: Vec<String> = x.conflicts_with.iter().map(|c| format!("{} ({})", c.name, if c.enabled { t("mod_manager.enabled") } else { t("mod_manager.disabled") })).collect();
        top = top.push(tip(icon(Icon::Warning, 16.0, if active { DANGER_INK } else { WARNING }), format!("{title}\n\u{2022} {}", names.join("\n\u{2022} "))));
    }
    let title: Element<'a, Message> = match &x.ts_url {
        Some(u) => tip(link(x.name.clone(), FS_BODY, true, (!st.select_mode).then(|| Message::OpenUrl(u.clone()))), if x.hub.is_some() { t("mods_hub.open_in_hub") } else { tf("mod_manager.title_click_to_view_on_trovesaurus", &[("title", &x.name)]) }),
        None => text(x.name.clone(), FS_BODY, INK, iced::font::Weight::Semibold).wrapping(iced::widget::text::Wrapping::None).into(),
    };
    top = top.push(if x.enabled { faded(title) } else { container(title).width(Length::Fill).clip(true).into() });
    if logic::can_manage(x) && !st.select_mode {
        top = top.push(corner(if x.locked { Icon::Lock } else { Icon::Unlock }, t(if x.locked { "mod_manager.unlock_updates" } else { "mod_manager.lock_updates" }), false, (busy.is_none()).then(|| m(Msg::Lock(path())))));
        top = top.push(corner(Icon::Trash, t("common.delete_mod"), true, (busy.is_none()).then(|| m(Msg::Delete(path())))));
    }
    if x.workshop && !st.select_mode {
        top = top.push(corner(Icon::Unlink, t("mod_manager.unsubscribe"), true, (busy.is_none()).then(|| m(Msg::Unsubscribe(path())))));
    }

    let author: Element<'a, Message> = match author_url(x) {
        Some(_) if !st.select_mode => tip(link(x.author.clone(), FS_LABEL, false, Some(m(Msg::Author(path())))), t("mod_manager.view_author_profile")),
        _ => label(x.author.clone()).wrapping(iced::widget::text::Wrapping::None).into(),
    };
    let mut meta = row![container(author).width(Length::Fill).clip(true)].spacing(S2).align_y(Alignment::Center);
    let version = logic::mod_version(&x.version);
    if !version.is_empty() {
        meta = meta.push(tip(label(version), t("mod_manager.mod_version")));
    }

    let mut col = column![top, meta].spacing(S1);
    if st.thumbs {
        let picture: Element<'a, Message> = match &x.thumb {
            Some(h) => iimage(h.clone()).width(Length::Fill).height(150).content_fit(ContentFit::Contain).into(),
            None => container(row![icon(Icon::Image, 16.0, PLACEHOLDER), label(t("mod_manager.no_preview"))].spacing(S2).align_y(Alignment::Center)).center_x(Length::Fill).center_y(150).into(),
        };
        let has = x.thumb.is_some() && x.image.is_some();
        let b = iced::widget::button(container(picture).width(Length::Fill).height(150).clip(true))
            .padding(0)
            .width(Length::Fill)
            .on_press_maybe((has && !st.select_mode).then(|| m(Msg::Preview(path()))))
            .style(|_, _| iced::widget::button::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
        col = col.push(Space::new().height(S1)).push(tip(b, t(if has { "mod_manager.open_preview" } else { "mod_manager.no_preview_available" })));
    }

    let mut tags: Vec<Element<'a, Message>> = Vec::new();
    if logic::can_update(x) {
        tags.push(pill_tag(t("common.update"), PillTone::Success));
    }
    if x.locked {
        tags.push(tip(pill_tag(t("mod_manager.locked"), PillTone::Warning), t("mod_manager.updates_locked_tip")));
    }
    if x.beta {
        tags.push(tip(pill_tag(t("mods_hub.beta"), PillTone::Beta), t("mods_hub.beta_tip")));
    }
    if x.workshop {
        tags.push(tip(pill_tag(t("mod_manager.workshop"), PillTone::Neutral), t("mod_manager.workshop_tip")));
    }
    if let Some(h) = &x.hub {
        let caption = h.branch.clone().unwrap_or_else(|| t("mod_manager.mods_hub"));
        let chip = iced::widget::button(pill(caption, PillTone::Neutral)).padding(0).on_press_maybe((!st.select_mode).then(|| m(Msg::Variants(path())))).style(|_, _| iced::widget::button::Style::default());
        tags.push(tip(chip, t("mods_hub.switch_variant")));
    }
    col = col.push(container(row(tags).spacing(S1).align_y(Alignment::Center)).height(22).clip(true));

    let mut foot = row![].spacing(S2).align_y(Alignment::Center);
    if logic::can_update(x) {
        foot = foot.push(btn(Kind::Secondary, Some(Icon::Download), t("common.update"), None, (busy.is_none() && !st.select_mode).then(|| m(Msg::Update(path())))));
    }
    foot = foot.push(Space::new().width(Length::Fill)).push(status_button(x, busy, !st.select_mode));
    col = col.push(Space::new().height(Length::Fill)).push(foot);

    let edge = if selected {
        widgets::Edge::Accent
    } else if active {
        widgets::Edge::Danger
    } else if x.has_conflicts {
        widgets::Edge::Warning
    } else if st.active == Some(i) {
        widgets::Edge::Accent
    } else {
        widgets::Edge::None
    };
    let tile = widgets::tile(col, edge, !x.enabled);
    if st.select_mode {
        mouse_area(tile).on_press(m(Msg::Select(path()))).into()
    } else {
        context_area(tile, m(Msg::Menu(path())))
    }
}

fn status_button<'a>(x: &'a InstalledMod, busy: Option<Busy>, live: bool) -> Element<'a, Message> {
    let working = busy == Some(Busy::Toggling);
    let (caption, g, tone, hint) = if working {
        (t("mod_manager.working"), Icon::RotateLeft, PillTone::Neutral, String::new())
    } else if x.disabled_by_trove {
        (t("mod_manager.disabled_by_trove"), Icon::Ban, PillTone::Danger, t("mod_manager.disabled_by_trove_tip"))
    } else if x.enabled {
        (t("mod_manager.enabled_df174a"), Icon::CircleCheck, PillTone::Success, t("mod_manager.click_to_disable_mod"))
    } else {
        (t("mod_manager.disabled"), Icon::Pause, PillTone::Neutral, t("mod_manager.click_to_enable_mod"))
    };
    let b = widgets::status(caption, g, tone, (live && busy.is_none()).then(|| m(Msg::Toggle(x.path.clone()))));
    if hint.is_empty() {
        b
    } else {
        tip(b, hint)
    }
}

/// Dialogs this tab owns: share, paste a code, rename a profile and the variant picker.
pub fn overlays<'a>(page: &'a Page, base: Element<'a, Message>) -> Element<'a, Message> {
    let st = &page.installed;
    let mut base = base;
    if let Some(s) = &st.share {
        let mut content = Column::new().spacing(S3);
        if s.busy {
            content = content.push(loading_state(t("mod_manager.share_building")));
        } else {
            match &s.share.error {
                Some(e) => content = content.push(note(e.clone(), true)),
                None => {
                    content = content.push(muted(tf("mod_manager.share_hint", &[("count", &s.share.count.to_string())])));
                    content = content.push(field("", &s.share.code, None::<fn(String) -> Message>).width(Length::Fill));
                }
            }
            if !s.share.unshareable.is_empty() {
                content = content.push(label(tf("mod_manager.share_skipped", &[("count", &s.share.unshareable.len().to_string())])).color(INK));
                content = content.push(label(s.share.unshareable.join(", ")));
            }
        }
        let mut actions = vec![btn(Kind::Secondary, None, t("common.close"), None, Some(m(Msg::ShareClose)))];
        if !s.busy && !s.share.code.is_empty() {
            actions.push(btn(Kind::Primary, Some(Icon::Copy), t("mod_manager.copy_share_code"), None, Some(Message::Copy(s.share.code.clone()))));
        }
        base = modal(base, dialog(t("mod_manager.share_mods"), Some(Icon::Send), content, actions, m(Msg::ShareClose), 560.0), m(Msg::ShareClose));
    }
    if let Some(im) = &st.import {
        let mut content = Column::new().spacing(S3).push(muted(t("mod_manager.paste_share_code_hint")));
        let input = field(&t("mod_manager.paste_share_code_placeholder"), &im.text, (!im.installing).then_some(|v| m(Msg::ImportText(v)))).id(IMPORT_INPUT).width(Length::Fill);
        content = content.push(input);
        if im.reading {
            content = content.push(loading_state(t("mod_manager.share_reading")));
        } else if let Some(e) = &im.error {
            content = content.push(note(e.clone(), true));
        } else if !im.entries.is_empty() {
            let mut list = Column::new().spacing(S2);
            for (i, e) in im.entries.iter().enumerate() {
                let mut meta = source_label(&e.source);
                if !e.author.is_empty() {
                    meta.push_str(&format!(" \u{b7} {}", e.author));
                }
                if let Value::String(b) = &e.branch {
                    meta.push_str(&format!(" \u{b7} {b}"));
                }
                if !e.available {
                    meta.push_str(&format!(" \u{b7} {}", t("mod_manager.share_unavailable")));
                }
                let mut name = row![body(share_entry_name(e))].spacing(S2).align_y(Alignment::Center);
                if e.installed {
                    name = name.push(pill(t("common.installed"), PillTone::Success));
                }
                let enabled = e.available && !im.installing;
                let check: Element<'a, Message> = if enabled {
                    checkbox(String::new(), e.selected, move |on| m(Msg::ImportPick(i, on)))
                } else {
                    icheckbox(e.selected).size(16).into()
                };
                list = list.push(row![check, column![name, label(meta)].spacing(2)].spacing(S2).align_y(Alignment::Center));
            }
            content = content.push(container(scroll(list).height(Length::Shrink)).max_height(300));
        }
        let selected = im.entries.iter().filter(|e| e.selected && e.available).count();
        let caption = if im.installing { t("mod_manager.share_installing") } else { tf("mod_manager.share_install_count", &[("count", &selected.to_string())]) };
        let actions = vec![
            btn(Kind::Secondary, None, t("common.cancel"), None, (!im.installing).then(|| m(Msg::ImportClose))),
            btn(Kind::Primary, Some(Icon::Download), caption, None, (selected > 0 && !im.installing).then(|| m(Msg::ImportInstall))),
        ];
        base = modal(base, dialog(t("mod_manager.paste_share_code"), None, content, actions, m(Msg::ImportClose), 560.0), m(Msg::ImportClose));
    }
    if let Some((_, value, busy)) = &st.rename {
        let input = field(&t("profiles.name_placeholder"), value, Some(|v| m(Msg::RenameInput(v)))).id(RENAME_INPUT).on_submit(m(Msg::RenameSave)).width(Length::Fill);
        let ok = !value.trim().is_empty() && !busy;
        let actions = vec![
            btn(Kind::Secondary, None, t("common.cancel"), None, Some(m(Msg::RenameClose))),
            btn(Kind::Primary, Some(Icon::Check), if *busy { t("common.saving") } else { t("common.save") }, None, ok.then(|| m(Msg::RenameSave))),
        ];
        base = modal(base, dialog(t("profiles.rename_title"), None, input, actions, m(Msg::RenameClose), 460.0), m(Msg::RenameClose));
    }
    if let Some(p) = &st.picker {
        base = variant_picker(base, &p.name, &p.variants, p.installed.as_deref(), |b| m(Msg::VariantInstall(b)), m(Msg::PickerClose));
    }
    base
}

/// The Mods Hub variant list, shared by My Mods and the Mods Hub tab.
pub fn variant_picker<'a>(base: Element<'a, Message>, name: &str, variants: &'a [Variant], installed: Option<&str>, install: impl Fn(String) -> Message, close: Message) -> Element<'a, Message> {
    let mut list = Column::new().spacing(S2).push(muted(name.to_string())).push(label(t("mods_hub.choose_variant_hint")));
    for v in variants {
        let current = installed == Some(v.branch.as_str());
        let mut meta = v.title.clone();
        if !v.tag.is_empty() {
            meta.push_str(&format!(" \u{b7} {}", v.tag));
        }
        let size = logic::format_bytes(v.size);
        if !size.is_empty() {
            meta.push_str(&format!(" \u{b7} {size}"));
        }
        meta.push_str(&format!(" \u{b7} .{}", if v.format.is_empty() { "tmod" } else { &v.format }));
        let mut head = row![widgets::glyph(Icon::Branch, 14.0, |_| MUTED), body(v.branch.clone()).font(weight(iced::font::Weight::Semibold))].spacing(S2).align_y(Alignment::Center);
        if current {
            head = head.push(pill(t("common.installed"), PillTone::Accent));
        }
        let action = btn(if current { Kind::Secondary } else { Kind::Primary }, Some(if current { Icon::Refresh } else { Icon::Download }), t(if current { "common.update" } else { "common.install" }), None, Some(install(v.branch.clone())));
        list = list.push(list_row(vec![column![head, label(meta)].spacing(2).width(Length::Fill).into(), action]));
    }
    let content = container(scroll(list).height(Length::Shrink)).max_height(420);
    modal(base, dialog(t("mods_hub.choose_variant"), None, content, vec![], close.clone(), 560.0), close)
}
