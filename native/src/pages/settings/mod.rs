//! Settings: General, Directories and Notifications, as in web/views/settings.html.

use iced::widget::{column, container, row, Space};
use iced::{Alignment, Background, Element, Length, Task};
use serde_json::{json, Value};

mod api;
mod events;
mod repair;

use super::{Action, Cx, Shared};
use crate::analytics::{self, Service};
use crate::core::{CustomDir, Settings, DEFAULT_ACCENT};
use api::{Folders, Install, StartError};
use crate::host::Event;
use crate::i18n::{self, t, tf};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    General,
    Directories,
    Notifications,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    Data,
    ModCfgs,
}

#[derive(Debug, Default)]
pub struct State {
    pub tab: Tab,
    accent_draft: Option<String>,
    folders: Option<Folders>,
    data_draft: String,
    cfgs_draft: String,
    folder_busy: bool,
    folder_problem: Option<String>,
    adding: Option<CustomDir>,
    renaming: Option<CustomDir>,
    dir_problem: Option<String>,
    test_note: Option<(String, bool)>,
    available: Option<bool>,
    repair: repair::Repair,
    hydrated: bool,
    pinned_tab: bool,
}

const STATE_KEY: &str = "state_settings";

#[derive(Debug, Clone)]
pub enum Message {
    Tab(Tab),
    Flag(&'static str, bool),
    Analytics(analytics::Message),
    Language(Choice),
    Font(Choice),
    Scale(Choice),
    AccentDraft(String),
    AccentSubmit,
    AccentReset,
    Folders(Result<Folders, String>),
    FolderDraft(Folder, String),
    FolderBrowse(Folder),
    FolderPicked(Folder, Result<Option<String>, String>),
    FolderSave(Folder),
    FolderDefault(Folder),
    AddStart,
    AddBrowse,
    AddPicked(Result<Option<String>, String>),
    AddName(String),
    AddSave,
    AddCancel,
    RenameStart(CustomDir),
    RenameName(String),
    RenameSave,
    RenameCancel,
    Remove(String),
    Notifications(bool),
    Test,
    Tested(Result<bool, String>),
    Restart,
    Available(Result<bool, String>),
    FolderSaved(Folder, Result<Folders, String>),
    Event(&'static str, bool),
    ResetTipsAsk,
    ResetTips,
    RepairInstalls(Result<Vec<Install>, String>),
    RepairInstall(String),
    RepairDeep(bool),
    RepairAsk,
    RepairStart,
    RepairStarted(Result<(), StartError>),
    RepairCancel,
    RepairCancelSent(Result<Value, String>),
}

pub use crate::ui::widgets::Choice;

const SCALES: [f32; 12] = [1.5, 1.4, 1.3, 1.2, 1.1, 1.0, 0.95, 0.9, 0.85, 0.8, 0.75, 0.7];

fn scale_choices() -> Vec<Choice> {
    SCALES
        .iter()
        .map(|s| {
            let pct = (s * 100.0).round() as i64;
            let text = if pct == 100 { format!("100% ({})", t("settings.default")) } else { format!("{pct}%") };
            Choice { key: s.to_string(), text }
        })
        .collect()
}

fn font_choices() -> Vec<Choice> {
    let names = ["", "Product Sans", "Noto Sans", "Inter", "Roboto", "Segoe UI", "Arial"];
    theme::FONTS.iter().zip(names).map(|(k, n)| Choice { key: k.to_string(), text: if n.is_empty() { t("settings.system_font") } else { n.to_string() } }).collect()
}

fn language_choices() -> Vec<Choice> {
    i18n::languages().iter().map(|l| Choice { key: l.code.to_string(), text: format!("{} ({}%)", l.name, l.percent) }).collect()
}

fn folder_mut(state: &mut State, which: Folder) -> &mut String {
    match which {
        Folder::Data => &mut state.data_draft,
        Folder::ModCfgs => &mut state.cfgs_draft,
    }
}

fn folder_task(which: Folder, path: String) -> Task<Message> {
    match which {
        Folder::Data => api::set_data_dir(path),
        Folder::ModCfgs => api::set_mod_cfgs_path(path),
    }
    .map(move |r| Message::FolderSaved(which, r))
}

/// Drops the `onboarding_*` and `hint_*` preferences so tours and hints show again.
fn reset_tips(s: &mut Settings) {
    if let Some(Value::Object(prefs)) = s.raw.get_mut("ui_preferences") {
        prefs.retain(|k, _| !k.starts_with("onboarding_") && !k.starts_with("hint_"));
    }
}

fn last_component(path: &str) -> String {
    path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default().to_string()
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Tab(tab) => {
            state.tab = tab;
            cx.set_pref(STATE_KEY, json!({ "activeTab": tab_key(tab) }));
            return opened(state, cx);
        }
        Message::Flag(key, on) => cx.edit_settings(|s| s.set(key, json!(on))),
        Message::Analytics(m) => cx.act(Action::Analytics(m)),
        Message::Language(c) => cx.edit_settings(|s| s.set("locale", json!(c.key))),
        Message::Font(c) => cx.edit_settings(|s| s.set("app_font", json!(c.key))),
        Message::Scale(c) => {
            let value: f64 = c.key.parse().unwrap_or(1.0);
            cx.edit_settings(|s| s.set("ui_scale", json!(value)));
        }
        Message::AccentDraft(text) => state.accent_draft = Some(text),
        Message::AccentSubmit => {
            if let Some(color) = state.accent_draft.as_deref().and_then(parse_hex) {
                state.accent_draft = None;
                cx.edit_settings(|s| s.set("accent_color", json!(to_hex(color))));
            }
        }
        Message::AccentReset => {
            state.accent_draft = None;
            cx.edit_settings(|s| s.set("accent_color", json!(DEFAULT_ACCENT)));
        }
        Message::Folders(result) => {
            state.folder_busy = false;
            match result {
                Ok(f) => {
                    state.data_draft = f.data_dir.custom.clone();
                    state.cfgs_draft = f.mod_cfgs.custom.clone();
                    state.folders = Some(f);
                    state.folder_problem = None;
                }
                Err(e) => state.folder_problem = Some(e),
            }
        }
        Message::FolderDraft(which, text) => *folder_mut(state, which) = text,
        Message::FolderBrowse(which) => {
            state.folder_busy = true;
            let title = t(match which {
                Folder::Data => "settings.data_folder",
                Folder::ModCfgs => "settings.mod_cfgs_folder",
            });
            return api::browse_for_folder(title).map(move |r| Message::FolderPicked(which, r));
        }
        Message::FolderPicked(which, result) => {
            state.folder_busy = false;
            match result {
                Ok(Some(path)) => *folder_mut(state, which) = path,
                Ok(None) => {}
                Err(e) => state.folder_problem = Some(e),
            }
        }
        Message::FolderSave(which) => {
            state.folder_busy = true;
            let path = folder_mut(state, which).trim().to_string();
            return folder_task(which, path);
        }
        Message::FolderDefault(which) => {
            state.folder_busy = true;
            return folder_task(which, String::new());
        }
        Message::AddStart => {
            state.adding = Some(CustomDir { name: String::new(), path: String::new() });
            state.dir_problem = None;
        }
        Message::AddBrowse => return api::browse_for_game_dir().map(Message::AddPicked),
        Message::AddPicked(result) => match result {
            Ok(Some(path)) => {
                if let Some(form) = state.adding.as_mut() {
                    if form.name.trim().is_empty() {
                        form.name = last_component(&path);
                    }
                    form.path = path;
                }
                state.dir_problem = None;
            }
            Ok(None) => {}
            Err(e) => state.dir_problem = Some(e),
        },
        Message::AddName(name) => {
            if let Some(form) = state.adding.as_mut() {
                form.name = name;
            }
        }
        Message::AddSave => {
            let mut dirs = cx.shared.settings.custom_dirs();
            match state.adding.as_ref() {
                Some(form) if dirs.iter().any(|d| d.path == form.path) => cx.toast_problem(t("settings.this_directory_is_already_in_your_custom_23315c")),
                Some(form) if !form.path.is_empty() => {
                    let name = if form.name.trim().is_empty() { t("settings.custom_trove") } else { form.name.trim().to_string() };
                    dirs.push(CustomDir { name, path: form.path.clone() });
                    cx.edit_settings(|s| s.set_custom_dirs(&dirs));
                    state.adding = None;
                }
                _ => {}
            }
        }
        Message::AddCancel => state.adding = None,
        Message::RenameStart(dir) => state.renaming = Some(dir),
        Message::RenameName(name) => {
            if let Some(r) = state.renaming.as_mut() {
                r.name = name;
            }
        }
        Message::RenameSave => {
            if let Some(r) = state.renaming.take() {
                let name = if r.name.trim().is_empty() { t("settings.custom_trove") } else { r.name.trim().to_string() };
                let dirs: Vec<CustomDir> = cx.shared.settings.custom_dirs().into_iter().map(|d| if d.path == r.path { CustomDir { name: name.clone(), ..d } } else { d }).collect();
                cx.edit_settings(|s| s.set_custom_dirs(&dirs));
            }
        }
        Message::RenameCancel => state.renaming = None,
        Message::Remove(path) => {
            let dirs: Vec<CustomDir> = cx.shared.settings.custom_dirs().into_iter().filter(|d| d.path != path).collect();
            cx.edit_settings(|s| s.set_custom_dirs(&dirs));
        }
        Message::Notifications(on) => {
            state.test_note = None;
            cx.edit_settings(|s| s.set_notification("enabled", Value::Bool(on)));
            state.available = None;
        }
        Message::Test => {
            state.test_note = None;
            return api::notify_desktop(t("notifications.test.title"), t("notifications.test.body_desktop")).map(Message::Tested);
        }
        Message::Tested(result) => {
            state.test_note = match result {
                Ok(true) => {
                    cx.toast(t("settings.notifications_test_sent_desktop"));
                    None
                }
                Ok(false) => Some((t("native.test_not_shown"), true)),
                Err(e) => Some((e, true)),
            }
        }
        Message::Restart => cx.act(Action::Restart),
        Message::Available(r) => state.available = r.ok(),
        Message::FolderSaved(which, result) => {
            let (saved, failed) = match which {
                Folder::Data => ("settings.data_folder_saved", "settings.data_folder_save_failed"),
                Folder::ModCfgs => ("settings.mod_cfgs_folder_saved", "settings.mod_cfgs_folder_save_failed"),
            };
            match result {
                Ok(f) => {
                    cx.toast(t(saved));
                    return update(state, Message::Folders(Ok(f)), cx);
                }
                Err(e) => {
                    state.folder_busy = false;
                    cx.toast_problem(if e.is_empty() { t(failed) } else { e });
                }
            }
        }
        Message::Event(key, on) => {
            let events = events::with(&cx.shared.settings.notifications(), key, on);
            cx.edit_settings(|s| s.set_notification("events", events));
        }
        Message::ResetTipsAsk => cx.confirm(
            t("settings.reset_onboarding_tips"),
            t("settings.show_tutorial_hint_chips_again_for_suppo_4aebcf"),
            t("settings.reset_tips"),
            false,
            Message::ResetTips,
        ),
        Message::ResetTips => {
            cx.edit_settings(reset_tips);
            cx.toast(t("settings.onboarding_tips_have_been_reset_they_wil_dbc086"));
        }
        Message::RepairInstalls(result) => match result {
            Ok(list) => state.repair.set_installs(list),
            Err(e) => state.repair.load_problem = Some(e),
        },
        Message::RepairInstall(path) => {
            if !state.repair.busy() {
                state.repair.path = path;
            }
        }
        Message::RepairDeep(on) => {
            if !state.repair.busy() {
                state.repair.deep = on;
            }
        }
        Message::RepairAsk => {
            if let Some(chosen) = state.repair.chosen().filter(|_| !state.repair.busy()) {
                cx.confirm(
                    t("settings.repair_install"),
                    tf("native.repair_confirm", &[("name", &chosen.name)]),
                    t("settings.repair_start"),
                    false,
                    Message::RepairStart,
                );
            }
        }
        Message::RepairStart => {
            if state.repair.busy() || state.repair.path.is_empty() {
                return Task::none();
            }
            state.repair.begin();
            return api::repair_game_install(state.repair.path.clone(), state.repair.deep).map(Message::RepairStarted);
        }
        Message::RepairStarted(result) => state.repair.started(result),
        Message::RepairCancel => {
            state.repair.cancel();
            return api::cancel_game_repair().map(Message::RepairCancelSent);
        }
        Message::RepairCancelSent(result) => {
            if result.is_err() {
                state.repair.cancelling = false;
            }
        }
    }
    Task::none()
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    if !state.hydrated {
        state.hydrated = true;
        let saved = cx.shared.settings.pref(STATE_KEY).and_then(|v| v.get("activeTab")).and_then(Value::as_str).and_then(tab_of);
        if let (false, Some(tab)) = (state.pinned_tab, saved) {
            state.tab = tab;
        }
        #[cfg(debug_assertions)]
        if let Some(stage) = std::env::var("BTT_NATIVE_SETTINGS_REPAIR").ok().filter(|s| !s.is_empty()) {
            debug_repair(&mut state.repair, &stage);
            if stage == "confirm" {
                cx.confirm(t("settings.repair_install"), tf("native.repair_confirm", &[("name", "Glyph")]), t("settings.repair_start"), false, Message::RepairDeep(true));
            }
        }
    }
    match state.tab {
        Tab::Directories => {
            let mut tasks = Vec::new();
            if state.folders.is_none() {
                tasks.push(api::folder_settings().map(Message::Folders));
            }
            if state.repair.installs.is_none() {
                tasks.push(api::repair_installs().map(Message::RepairInstalls));
            }
            Task::batch(tasks)
        }
        Tab::Notifications => api::notifications_available().map(Message::Available),
        _ => Task::none(),
    }
}

/// Debug builds only: shows the repair section in one state without calling core.
#[cfg(debug_assertions)]
fn debug_repair(r: &mut repair::Repair, stage: &str) {
    r.set_installs(vec![Install { name: "Glyph".into(), path: "Glyph/Games/Trove/Live".into() }, Install { name: "Steam".into(), path: "steamapps/common/Trove/Games/Trove/Live".into() }]);
    let mut p = api::Progress { stage: "progress".into(), checked: 18_204, total: 41_377, repaired: 3, ..Default::default() };
    match stage {
        "none" => r.installs = Some(Vec::new()),
        "running" => {
            r.begin();
            r.started(Ok(()));
            r.progress(&p);
        }
        "done" => {
            p.stage = "done".into();
            p.failed = 2;
            p.errors = vec!["blueprints/x.blueprint: downloaded file failed its checksum".into(), "Trove.cfg: Access is denied. (os error 5)".into()];
            r.progress(&p);
        }
        "failed" => r.started(Err(StartError::Code("GAME_RUNNING".into()))),
        _ => {}
    }
}

fn tab_key(tab: Tab) -> &'static str {
    match tab {
        Tab::General => "general",
        Tab::Directories => "directories",
        Tab::Notifications => "notifications",
    }
}

fn tab_of(tab: &str) -> Option<Tab> {
    [Tab::General, Tab::Directories, Tab::Notifications].into_iter().find(|t| tab_key(*t) == tab)
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    tab_of(tab).is_some()
}

pub fn open_tab(state: &mut State, tab: &str) {
    if let Some(t) = tab_of(tab) {
        state.tab = t;
        state.pinned_tab = true;
    }
}

pub fn event(state: &mut State, event: &Event, _cx: &mut Cx) -> Task<Message> {
    match event.js_arg::<api::Progress>(api::REPAIR_PROGRESS) {
        Some(Ok(p)) if state.repair.progress(&p) => api::repair_installs().map(Message::RepairInstalls),
        Some(Err(e)) => {
            crate::log::warn("settings", e);
            Task::none()
        }
        _ => Task::none(),
    }
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let tabs = segmented(
        vec![
            (Tab::General, Some(Icon::Sliders), t("settings.general")),
            (Tab::Directories, Some(Icon::FolderTree), t("settings.directories")),
            (Tab::Notifications, Some(Icon::Bell), t("settings.notifications")),
        ],
        state.tab,
        Message::Tab,
    );
    let body: Element<'a, Message> = match state.tab {
        Tab::General => general(state, shared),
        Tab::Directories => directories(state, &shared.settings),
        Tab::Notifications => notifications(state, &shared.settings),
    };
    let page = column![title(t("nav.settings")), tabs, body].spacing(S4).max_width(980);
    scroll(container(page).padding(VIEW_PADDING).width(Length::Fill)).into()
}

fn flag<'a>(s: &Settings, key: &'static str, default: bool, name: &str, desc: &str) -> Element<'a, Message> {
    setting(t(name), t(desc), toggle(s.flag(key, default), move |on| Message::Flag(key, on)))
}

/// The opt out, and what the capture service is doing.
fn game_analytics<'a>(a: analytics::State) -> Element<'a, Message> {
    let out = a.allowed != Some(true);
    let opt_out = toggle(out, |on| Message::Analytics(if on { analytics::Message::Allow(false) } else { analytics::Message::Notice(true) }));
    let (status, action) = match (a.allowed, a.service) {
        (None | Some(false), _) => ("native.analytics.off", None),
        (_, Service::Running) => ("native.analytics.recording", None),
        (_, Service::Outdated) => ("native.analytics.outdated", Some("native.analytics.update")),
        (_, Service::Stopped) => ("native.analytics.stopped", Some("native.analytics.start")),
        (_, Service::Missing) => ("native.analytics.missing", Some("native.analytics.install")),
    };
    let mut line = row![note(t(status), false)].spacing(S3).align_y(Alignment::Center);
    if let Some(id) = action {
        line = line.push(Space::new().width(Length::Fill)).push(button(Kind::Secondary, Some(Icon::Shield), t(id), (!a.busy).then_some(Message::Analytics(analytics::Message::Install))));
    }
    section(t("native.analytics.title"), Some(t("native.analytics.ask")), vec![setting(t("native.analytics.opt_out"), t("native.analytics.opt_out_desc"), opt_out), line.into()])
}

fn general<'a>(state: &'a State, shared: &Shared) -> Element<'a, Message> {
    let s = &shared.settings;
    let accent_text = state.accent_draft.clone().unwrap_or_else(|| s.accent());
    let valid = parse_hex(&accent_text).is_some();
    let swatch_color = parse_hex(&accent_text).or_else(|| parse_hex(&s.accent())).unwrap_or(INK);
    let swatch = container(Space::new()).width(CONTROL_HEIGHT).height(CONTROL_HEIGHT).style(move |_| container::Style {
        background: Some(Background::Color(swatch_color)),
        border: border(HAIRLINE, RADIUS_CONTROL),
        ..Default::default()
    });
    let accent_control = row![
        swatch,
        field("#5ec6ff", &accent_text, Some(Message::AccentDraft)).on_submit(Message::AccentSubmit).width(110),
        button(Kind::Ghost, Some(Icon::RotateLeft), t("native.reset"), (s.accent() != DEFAULT_ACCENT).then_some(Message::AccentReset)),
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let mut accent_col = column![setting(t("settings.app_accent_color"), t("settings.customize_the_main_accent_color_of_the_a_666684"), accent_control)].spacing(S1);
    if !valid {
        accent_col = accent_col.push(note(t("native.accent_invalid"), true));
    }

    let langs = language_choices();
    let lang = langs.iter().find(|c| c.key == s.locale()).cloned();
    let fonts = font_choices();
    let font = fonts.iter().find(|c| c.key == s.font()).cloned();
    let font_col = column![setting(t("settings.app_font"), t("settings.select_a_font_family_that_supports_your_448276"), select(fonts, font, Message::Font))].spacing(S1);
    let scales = scale_choices();
    let scale = scales.iter().find(|c| (c.key.parse::<f32>().unwrap_or(0.0) - s.ui_scale()).abs() < 0.001).cloned();

    let appearance = section(
        t("settings.appearance"),
        None,
        vec![
            accent_col.into(),
            setting(t("app.language"), String::new(), select(langs, lang, Message::Language)),
            font_col.into(),
            setting(t("settings.ui_size"), t("settings.ui_size_desc"), select(scales, scale, Message::Scale)),
        ],
    );

    let accel = s.hardware_acceleration();
    let changed = crate::gpu::changed(accel);
    let failed = accel && crate::gpu::blocked().is_some();
    let mut accel_col = column![setting(t("native.hardware_acceleration"), t("native.hardware_acceleration_desc"), toggle(accel, |on| Message::Flag("hardware_acceleration", on)))].spacing(S2);
    if changed || failed {
        let text = if changed { t("native.restart_to_apply") } else { t("native.gpu_failed") };
        accel_col = accel_col.push(
            row![note(text, failed && !changed), Space::new().width(Length::Fill), button(Kind::Secondary, Some(Icon::RotateLeft), t("native.restart"), Some(Message::Restart))]
                .spacing(S3)
                .align_y(Alignment::Center),
        );
    }
    let window = section(t("settings.window_behavior"), None, vec![flag(s, "close_to_tray", true, "settings.close_to_tray", "settings.close_to_tray_desc"), accel_col.into()]);

    let updates = section(t("settings.updates"), None, vec![flag(s, "beta_builds", false, "settings.beta_builds", "settings.beta_builds_desc")]);
    let home = section(
        t("settings.home_page_preferences"),
        None,
        vec![
            flag(s, "show_community_content", true, "settings.show_community_content", "settings.show_livestreams_and_videos_on_home_turn_5a3438"),
            flag(s, "show_official_news", true, "settings.show_official_news", "settings.show_the_official_trove_news_carousel_on_f9bd20"),
            flag(s, "show_player_activity", true, "settings.show_player_activity", "settings.show_player_activity_desc"),
        ],
    );
    let mods = section(
        t("settings.mod_manager_preferences"),
        None,
        vec![
            flag(s, "auto_fix_names", true, "settings.auto_fix_mod_names", "settings.keeps_local_mod_filenames_aligned_with_t_1760b6"),
            flag(s, "show_mod_preview_on_info_side", true, "settings.show_mod_preview_on_info_side", "settings.shows_thumbnails_directly_on_each_mod_ca_61f774"),
        ],
    );
    let ux = section(
        t("settings.ux_preferences"),
        Some(t("settings.these_controls_help_the_app_explain_itse_e05a64")),
        vec![
            flag(s, "hide_beta_features", false, "settings.hide_beta_features", "settings.hide_tools_in_the_sidebar_that_are_still_f580f5"),
            setting(
                t("settings.reset_onboarding_tips"),
                t("settings.show_quick_tours_shortcut_reminders_and_6bfdbd"),
                button(Kind::Secondary, Some(Icon::RotateLeft), t("settings.reset_tips"), Some(Message::ResetTipsAsk)),
            ),
        ],
    );
    let analytics = analytics::SUPPORTED.then(|| game_analytics(shared.analytics));
    column![appearance].push(analytics).extend([window, updates, home, mods, ux]).spacing(SURFACE_GAP).into()
}

fn directories<'a>(state: &'a State, s: &Settings) -> Element<'a, Message> {
    let mut list = column![].spacing(S2);
    let dirs = s.custom_dirs();
    if dirs.is_empty() {
        list = list.push(muted(t("settings.no_custom_directories_added")));
    }
    for dir in dirs {
        let renaming = state.renaming.as_ref().filter(|r| r.path == dir.path);
        let line: Element<'a, Message> = match renaming {
            Some(r) => row![
                field(&t("settings.e_g_pts_server"), &r.name, Some(Message::RenameName)).on_submit(Message::RenameSave).width(Length::Fill),
                button(Kind::Primary, None, t("settings.save_name"), Some(Message::RenameSave)),
                button(Kind::Ghost, None, t("common.cancel"), Some(Message::RenameCancel)),
            ]
            .spacing(S2)
            .align_y(Alignment::Center)
            .into(),
            None => row![
                column![body(dir.name.clone()).font(theme::weight(iced::font::Weight::Semibold)), label(dir.path.clone())].spacing(S1).width(Length::Fill),
                icon_button(Icon::Pen, t("settings.edit_directory_name"), Some(Message::RenameStart(dir.clone()))),
                icon_button(Icon::Trash, t("common.delete"), Some(Message::Remove(dir.path.clone()))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center)
            .into(),
        };
        list = list.push(line);
    }
    let mut custom_rows: Vec<Element<'a, Message>> = vec![list.into()];
    match &state.adding {
        None => custom_rows.push(row![button(Kind::Primary, Some(Icon::Plus), t("settings.add_custom_directory"), Some(Message::AddStart))].into()),
        Some(form) => {
            let path_text = if form.path.is_empty() { t("settings.no_folder_selected") } else { form.path.clone() };
            custom_rows.push(divider());
            custom_rows.push(
                column![
                    label(t("settings.display_name")),
                    field(&t("settings.e_g_pts_server"), &form.name, Some(Message::AddName)).width(Length::Fill),
                    label(t("settings.folder_path")),
                    row![muted(path_text).width(Length::Fill), button(Kind::Secondary, Some(Icon::FolderOpen), t("common.browse"), Some(Message::AddBrowse))].spacing(CONTROL_GAP).align_y(Alignment::Center),
                    row![
                        Space::new().width(Length::Fill),
                        button(Kind::Ghost, None, t("common.cancel"), Some(Message::AddCancel)),
                        button(Kind::Primary, None, t("settings.save_directory"), (!form.path.is_empty()).then_some(Message::AddSave)),
                    ]
                    .spacing(S2),
                ]
                .spacing(S2)
                .into(),
            );
        }
    }
    if let Some(p) = &state.dir_problem {
        custom_rows.push(note(p.clone(), true));
    }
    let custom = section(t("settings.custom_game_directories"), Some(t("settings.add_custom_trove_installations_here_they_c088d8")), custom_rows);

    let mut col = column![custom].spacing(SURFACE_GAP);
    match &state.folders {
        None => col = col.push(card(muted(state.folder_problem.clone().unwrap_or_else(|| t("native.loading"))))),
        Some(f) => {
            if f.data_dir.supported {
                col = col.push(folder_section(state, Folder::Data, &f.data_dir, "settings.data_folder", "settings.data_folder_help", "settings.data_folder_restart_note"));
            }
            col = col.push(folder_section(state, Folder::ModCfgs, &f.mod_cfgs, "settings.mod_cfgs_folder", "settings.mod_cfgs_folder_help", "settings.mod_cfgs_folder_note"));
            if let Some(p) = &state.folder_problem {
                col = col.push(note(p.clone(), true));
            }
        }
    }
    col = col.push(repair::view(&state.repair));
    col.into()
}

fn folder_section<'a>(state: &'a State, which: Folder, f: &api::Folder, name: &str, help: &str, foot: &str) -> Element<'a, Message> {
    let locked = f.from_env || state.folder_busy;
    let draft = match which {
        Folder::Data => &state.data_draft,
        Folder::ModCfgs => &state.cfgs_draft,
    };
    let mut rows: Vec<Element<'a, Message>> = vec![
        column![label(t("settings.folder_currently_using")), body(f.current.clone())].spacing(S1).into(),
        column![
            label(t("settings.folder_custom_location")),
            row![
                field(&f.default, draft, (!f.from_env).then_some(move |v| Message::FolderDraft(which, v))).width(Length::Fill),
                button(Kind::Secondary, Some(Icon::FolderOpen), t("common.browse"), (!locked).then_some(Message::FolderBrowse(which))),
            ]
            .spacing(CONTROL_GAP)
            .align_y(Alignment::Center)
        ]
        .spacing(S1)
        .into(),
        row![
            button(Kind::Primary, None, if state.folder_busy { t("common.saving") } else { t("common.save") }, (!locked).then_some(Message::FolderSave(which))),
            button(Kind::Ghost, Some(Icon::RotateLeft), t("settings.folder_use_default"), (!locked && !f.custom.is_empty()).then_some(Message::FolderDefault(which))),
        ]
        .spacing(CONTROL_GAP)
        .into(),
        note(t(foot), false),
    ];
    if f.from_env {
        rows.push(note(tf("settings.data_folder_env_note", &[("name", &f.env_var)]), false));
    }
    section(t(name), Some(t(help)), rows)
}

fn notifications<'a>(state: &'a State, s: &Settings) -> Element<'a, Message> {
    let on = s.notifications_enabled();
    let mut rows: Vec<Element<'a, Message>> = vec![
        setting(t("settings.notifications_enable"), t("settings.notifications_enable_desc"), toggle(on, Message::Notifications)),
        row![button(Kind::Primary, Some(Icon::Send), t("settings.notifications_test"), on.then_some(Message::Test))].into(),
    ];
    if let Some((text, problem)) = &state.test_note {
        rows.push(note(text.clone(), *problem));
    }
    if state.available == Some(false) {
        rows.push(note(t("native.notifications_unavailable"), false));
    }
    let help = format!("{}\n{}", t("settings.notifications_help"), t("settings.notifications_desktop_note"));
    let main = section(t("settings.notifications"), Some(help), rows);
    column![main, event_toggles(s)].spacing(SURFACE_GAP).into()
}

fn event_toggles<'a>(s: &Settings) -> Element<'a, Message> {
    let n = s.notifications();
    let ink = if s.notifications_enabled() { INK } else { MUTED };
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    for (group, keys) in events::CATALOG {
        let mut col = column![micro(t(group), MUTED)].spacing(S3);
        for &key in keys {
            col = col.push(
                row![body(t(&events::label_id(key))).color(ink).width(Length::Fill), toggle(events::is_on(&n, key), move |on| Message::Event(key, on))]
                    .spacing(S4)
                    .align_y(Alignment::Center),
            );
        }
        rows.push(container(col).padding(iced::Padding::ZERO.top(S2)).into());
    }
    section(t("settings.notifications_events"), Some(t("settings.notifications_events_help")), rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_tips_drops_only_hint_and_onboarding_prefs() {
        let mut s = Settings::default();
        for key in ["hint_file_manager_search_shortcuts_v1", "onboarding_home", "state_settings"] {
            s.set_pref(key, json!(true));
        }
        reset_tips(&mut s);
        assert_eq!(s.raw["ui_preferences"], json!({"state_settings": true}));
    }

    #[test]
    fn tab_keys_round_trip() {
        for tab in [Tab::General, Tab::Directories, Tab::Notifications] {
            assert_eq!(tab_of(tab_key(tab)), Some(tab));
        }
        assert_eq!(tab_of("legacy"), None);
    }
}
