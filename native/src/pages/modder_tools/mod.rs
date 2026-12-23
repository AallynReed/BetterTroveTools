//! Modder Tools, as web/views/modder_tools.html and web/js/modder_tools/index.js: one tab
//! per tool, sharing the selected game install.

mod api;
mod blueprint;
mod build;
mod edit_tmod;
mod extract;
mod manage;
mod shared;
mod software;
mod steam;
mod widgets;

use iced::widget::{column, container};
use iced::{Element, Length, Task};
use serde_json::{json, Value};

use super::{Cx, Page as AppPage, Shared};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use api::{Install, R};

const STATE_PREF: &str = "state_modder_tools";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Build,
    Extract,
    EditTmod,
    ManageMods,
    ManageModpacks,
    Steam,
    QbEditor,
    Software,
}

impl Tab {
    const ALL: [Tab; 8] = [Tab::Build, Tab::Extract, Tab::EditTmod, Tab::ManageMods, Tab::ManageModpacks, Tab::Steam, Tab::QbEditor, Tab::Software];

    fn key(self) -> &'static str {
        match self {
            Tab::Build => "build",
            Tab::Extract => "extract",
            Tab::EditTmod => "edit_tmod",
            Tab::ManageMods => "manage_mods",
            Tab::ManageModpacks => "manage_modpacks",
            Tab::Steam => "steam",
            Tab::QbEditor => "qb_editor",
            Tab::Software => "software",
        }
    }

    fn from_key(key: &str) -> Option<Tab> {
        Tab::ALL.into_iter().find(|t| t.key() == key)
    }
}

/// What every tab reads: the installs and the selected one, and what the shell knows.
#[derive(Debug, Default)]
pub struct Common {
    installs: Vec<Install>,
    game: String,
    steam_supported: bool,
    signed_in: bool,
    pending_steam_tmod: Option<String>,
}

impl Common {
    fn available(&self, tab: Tab) -> bool {
        match tab {
            Tab::ManageMods | Tab::ManageModpacks => self.signed_in,
            Tab::Steam => self.steam_supported,
            _ => true,
        }
    }
}

#[derive(Debug)]
pub struct State {
    tab: Tab,
    requested: Option<String>,
    hydrated: bool,
    auth_known: bool,
    steam_known: bool,
    restored: bool,
    /// On screen in an open window; the Build tab watches its folder only then.
    visible: bool,
    common: Common,
    build: build::State,
    extract: extract::State,
    edit: edit_tmod::State,
    mods: manage::State,
    packs: manage::State,
    steam: steam::State,
    blueprint: blueprint::State,
}

impl Default for State {
    fn default() -> Self {
        State {
            tab: Tab::Build,
            requested: None,
            hydrated: false,
            auth_known: false,
            steam_known: false,
            restored: false,
            visible: false,
            common: Common::default(),
            build: build::State::default(),
            extract: extract::State::default(),
            edit: edit_tmod::State::default(),
            mods: manage::State::new(manage::Hub::Mods),
            packs: manage::State::new(manage::Hub::Modpacks),
            steam: steam::State::default(),
            blueprint: blueprint::State::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bar {
    Tab(Tab),
    SignIn,
}

#[derive(Debug, Clone)]
pub enum Message {
    Bar(Bar),
    Tab(Tab),
    Game(String),
    Installs(R<Vec<Install>>),
    Auth(R<bool>),
    SteamStatus(R<Value>),
    OpenUrl(String),
    Build(build::Message),
    Extract(extract::Message),
    EditTmod(edit_tmod::Message),
    ManageMods(manage::Message),
    ManageModpacks(manage::Message),
    Steam(steam::Message),
    Blueprint(blueprint::Message),
}

impl State {
    /// Switches tab, telling the old one it is hidden and the new one it is shown.
    fn switch(&mut self, tab: Tab, cx: &mut Cx) -> Task<Message> {
        if !self.common.available(tab) {
            return Task::none();
        }
        let mut tasks = Vec::new();
        if self.tab != tab {
            if self.tab == Tab::Build {
                tasks.push(build::hidden(&mut self.build));
            }
            self.tab = tab;
            self.persist(cx);
        }
        tasks.push(self.shown());
        Task::batch(tasks)
    }

    fn shown(&mut self) -> Task<Message> {
        match self.tab {
            Tab::Build if !self.visible => Task::none(),
            Tab::Build => build::shown(&mut self.build, &self.common),
            Tab::ManageMods => manage::shown(&mut self.mods),
            Tab::ManageModpacks => manage::shown(&mut self.packs),
            Tab::Steam => steam::shown(&mut self.steam, &mut self.common),
            Tab::QbEditor => blueprint::shown(&mut self.blueprint),
            _ => Task::none(),
        }
    }

    fn persist(&self, cx: &mut Cx) {
        cx.set_pref(STATE_PREF, json!({ "activeTab": self.tab.key(), "selectedGamePath": self.common.game }));
    }

    /// Once sign-in and Steam support are known, open the requested or saved tab if it can show.
    fn restore(&mut self, cx: &mut Cx) -> Task<Message> {
        if !self.auth_known || !self.steam_known {
            return Task::none();
        }
        let wanted = self.requested.take().or_else(|| {
            if self.restored {
                return None;
            }
            cx.shared.settings.pref(STATE_PREF).and_then(|p| p.get("activeTab")).and_then(Value::as_str).map(String::from)
        });
        self.restored = true;
        let Some(key) = wanted else { return self.fallback(cx) };
        let tab = Tab::from_key(&key).filter(|t| self.common.available(*t)).unwrap_or(Tab::Build);
        if tab == self.tab {
            return self.shown();
        }
        self.switch(tab, cx)
    }

    fn fallback(&mut self, cx: &mut Cx) -> Task<Message> {
        if self.common.available(self.tab) {
            return Task::none();
        }
        self.switch(Tab::Build, cx)
    }

    fn game_changed(&mut self) -> Task<Message> {
        Task::batch([build::game_changed(&mut self.build, &self.common), edit_tmod::game_changed(&mut self.edit)])
    }
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Bar(Bar::Tab(tab)) | Message::Tab(tab) => return state.switch(tab, cx),
        Message::Bar(Bar::SignIn) => cx.navigate(AppPage::Account),
        Message::Game(path) => {
            if path == state.common.game {
                return Task::none();
            }
            state.common.game = path.clone();
            let snapshot = json!({ "activeTab": state.tab.key(), "selectedGamePath": path });
            cx.edit_settings(|s| {
                if !path.is_empty() {
                    s.set("last_game_path", json!(path));
                }
                s.set_pref(STATE_PREF, snapshot);
            });
            return state.game_changed();
        }
        Message::Installs(result) => {
            match result {
                Ok(installs) => {
                    let last = cx.shared.settings.raw.get("last_game_path").and_then(Value::as_str).unwrap_or_default().to_string();
                    let game = if installs.iter().any(|i| i.path == last) { last } else { installs.first().map(|i| i.path.clone()).unwrap_or_default() };
                    state.common.installs = installs;
                    if game != state.common.game {
                        state.common.game = game;
                        return state.game_changed();
                    }
                }
                Err(e) => {
                    state.common.installs.clear();
                    state.common.game.clear();
                    cx.toast_problem(tf("common.game_path_detection_failed_error", &[("error", &e)]));
                    return state.game_changed();
                }
            }
        }
        Message::Auth(result) => {
            state.auth_known = true;
            state.common.signed_in = result.unwrap_or(false);
            return state.restore(cx);
        }
        Message::SteamStatus(result) => {
            state.steam_known = true;
            if let Ok(st) = result.as_ref().map_err(String::clone).and_then(steam::status) {
                state.common.steam_supported = st.supported;
                state.steam.apply_status(st);
            }
            return state.restore(cx);
        }
        Message::OpenUrl(url) => cx.open_url(url),
        Message::Build(m) => return build::update(&mut state.build, &mut state.common, m, cx),
        Message::Extract(m) => return extract::update(&mut state.extract, m, cx),
        Message::EditTmod(m) => return edit_tmod::update(&mut state.edit, &mut state.common, m, cx),
        Message::ManageMods(m) => return manage::update(&mut state.mods, m, cx),
        Message::ManageModpacks(m) => return manage::update(&mut state.packs, m, cx),
        Message::Steam(m) => return steam::update(&mut state.steam, m, cx),
        Message::Blueprint(m) => return blueprint::update(&mut state.blueprint, m, cx),
    }
    Task::none()
}

/// The page left the screen: the Build tab stops watching its folder.
pub fn closed(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    state.visible = false;
    if state.tab == Tab::Build {
        return build::hidden(&mut state.build);
    }
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    state.visible = true;
    if !state.hydrated {
        state.hydrated = true;
        build::hydrate(&mut state.build, cx);
    }
    let mut tasks = vec![
        api::detected_game_paths().map(Message::Installs),
        api::signed_in().map(Message::Auth),
        api::steam("steam_workshop_status", vec![]).map(Message::SteamStatus),
    ];
    if state.auth_known && state.steam_known && state.requested.is_none() {
        tasks.push(state.shown());
    }
    Task::batch(tasks)
}

pub fn event(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    if let Some(args) = event.js("receive_build_source_changed") {
        let dir = args.first().and_then(Value::as_str).unwrap_or_default();
        if state.tab == Tab::Build {
            return build::source_changed(&mut state.build, &state.common, dir);
        }
        return Task::none();
    }
    if let Some(args) = event.js("receive_steam_workshop_progress") {
        let payload = args.first().cloned().unwrap_or(Value::Null);
        return steam::on_progress(&mut state.steam, &payload, cx);
    }
    if state.tab == Tab::QbEditor {
        return match event {
            Event::FileDropped(path) => blueprint::dropped(&mut state.blueprint, path.clone()),
            Event::Key { key, modifiers, typing: false } => blueprint::key(&mut state.blueprint, key, *modifiers),
            _ => Task::none(),
        };
    }
    if state.tab != Tab::Build {
        return Task::none();
    }
    match event {
        Event::FileHovered(_) => build::hovered(&mut state.build, true),
        Event::FilesHoveredLeft => build::hovered(&mut state.build, false),
        Event::FileDropped(path) => return build::dropped(&mut state.build, path.to_string_lossy().into_owned()),
        Event::Key { key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape), .. } => build::escape(&mut state.build),
        _ => {}
    }
    Task::none()
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    Tab::from_key(tab).is_some()
}

pub fn open_tab(state: &mut State, tab: &str) {
    if Tab::from_key(tab).is_some() {
        state.requested = Some(tab.to_string());
    }
}

pub fn view<'a>(state: &'a State, _shared: &'a Shared) -> Element<'a, Message> {
    let c = &state.common;
    let entry = |bar: Bar, glyph: Icon, caption: String| TabEntry::from((bar, Some(glyph), caption));
    let mut tabs = vec![
        entry(Bar::Tab(Tab::Build), Icon::Toolbox, t("modder_tools.build_tmod")),
        entry(Bar::Tab(Tab::Extract), Icon::FolderOpen, t("modder_tools.extract_tmod")),
        entry(Bar::Tab(Tab::EditTmod), Icon::Pen, t("modder_tools.edit_tmod")),
    ];
    if c.signed_in {
        tabs.push(entry(Bar::Tab(Tab::ManageMods), Icon::Cubes, t("manage.mods_tab")));
        tabs.push(entry(Bar::Tab(Tab::ManageModpacks), Icon::List, t("manage.modpacks_tab")));
    } else {
        tabs.push(entry(Bar::SignIn, Icon::User, t("manage.signin_tab")).tip(t("manage.signin_tab_hint")));
    }
    if c.steam_supported {
        tabs.push(entry(Bar::Tab(Tab::Steam), Icon::Steam, t("steam.tab")));
    }
    tabs.push(TabEntry::from((Bar::Tab(Tab::QbEditor), Some(Icon::Image), t("modder_tools.blueprint_editor"), true)));
    tabs.push(entry(Bar::Tab(Tab::Software), Icon::Gear, t("modder_tools.modding_software")).tip(t("modder_tools.tools_and_software_used_for_creating_tro_2664e8")));
    let bar = tab_bar(tabs, Bar::Tab(state.tab), Message::Bar);

    let content: Element<'a, Message> = match state.tab {
        Tab::Build => build::view(&state.build, c),
        Tab::Extract => extract::view(&state.extract),
        Tab::EditTmod => edit_tmod::view(&state.edit, c),
        Tab::ManageMods => manage::view(&state.mods),
        Tab::ManageModpacks => manage::view(&state.packs),
        Tab::Steam => steam::view(&state.steam, c),
        Tab::QbEditor => blueprint::view(&state.blueprint),
        Tab::Software => software::view(),
    };
    let main: Element<'a, Message> = if state.tab == Tab::QbEditor { content } else { scroll_beside(container(content).width(Length::Fill)).height(Length::Fill).into() };
    let page: Element<'a, Message> = container(column![bar, main].spacing(SURFACE_GAP)).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into();

    if let Some((title_text, body_text, yes, no)) = build::dialog(&state.build).filter(|_| state.tab == Tab::Build) {
        let actions = vec![button(Kind::Ghost, None, t("common.cancel"), Some(no.clone())), button(Kind::Danger, None, t("common.overwrite"), Some(yes))];
        return modal(page, dialog(title_text, Some(Icon::Warning), body(body_text).color(MUTED), actions, no.clone(), 460.0), no);
    }
    if state.tab == Tab::EditTmod {
        if let Some((card, close)) = edit_tmod::dialog(&state.edit) {
            return modal(page, card, close);
        }
    }
    page
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_keys_round_trip() {
        for tab in Tab::ALL {
            assert_eq!(Tab::from_key(tab.key()), Some(tab));
        }
        let common = Common { steam_supported: false, signed_in: false, ..Common::default() };
        assert!(!common.available(Tab::ManageMods));
        assert!(!common.available(Tab::Steam));
        assert!(common.available(Tab::QbEditor));
    }
}
