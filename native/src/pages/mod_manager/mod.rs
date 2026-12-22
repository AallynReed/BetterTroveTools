//! Mod Manager: My Mods, Mods Hub, Modpacks, Trovesaurus and Steam, as in web/views/mod_manager.html.

mod api;
mod browse;
mod installed;
mod logic;
mod steam;
mod widgets;

use iced::widget::image::Handle;
use iced::widget::{column, container, image as iimage, row};
use iced::{Alignment, ContentFit, Element, Length, Task};
use serde_json::Value;

use super::{Cx, Shared};
use crate::host::Event;
use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use api::Game;
use browse::Source;
use widgets::Ask;

pub const HUB: bool = btt_core::MODS_HUB_ENABLED;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Installed,
    Hub,
    Modpacks,
    Trovesaurus,
    Steam,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::Installed => "mod_manager",
            Tab::Hub => "mods_hub",
            Tab::Modpacks => "modpacks",
            Tab::Trovesaurus => "trovesaurus",
            Tab::Steam => "steam",
        }
    }
}

/// The picture shown over the page: a decoded preview or a remote image, with an optional link.
#[derive(Debug, Clone)]
pub enum Picture {
    Decoded(Handle),
    Loading,
    Remote(Src),
}

#[derive(Debug, Clone)]
pub struct Preview {
    pub picture: Picture,
    pub caption: String,
    pub link: Option<(String, String)>,
}

#[derive(Debug, Default)]
pub struct State {
    tab: Tab,
    started: bool,
    games: Vec<Game>,
    games_loaded: bool,
    installed: installed::State,
    hub: browse::State,
    packs: browse::State,
    ts: browse::State,
    steam: steam::State,
    preview: Option<Preview>,
    pending_tab: Option<Tab>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(Tab),
    Games(Result<Vec<Game>, String>),
    Installed(installed::Msg),
    Browse(Source, browse::Msg),
    Steam(steam::Msg),
    Answer(Box<Message>),
    Preview(Result<Handle, String>),
    ClosePreview,
    OpenUrl(String),
    Copy(String),
    OpenFolder(String),
    Opened(Result<(), String>),
}

impl State {
    /// Drops the downloaded catalogs; the installed list and any running job stay.
    /// Frees everything unless My Mods is in the middle of a job; the tab is kept.
    pub fn release(&mut self) {
        if self.installed.mutating() {
            self.hub = Default::default();
            self.packs = Default::default();
            self.ts = Default::default();
            self.preview = None;
            return;
        }
        *self = State { tab: self.tab, ..Default::default() };
    }

    fn browse(&mut self, s: Source) -> &mut browse::State {
        match s {
            Source::Hub => &mut self.hub,
            Source::Modpacks => &mut self.packs,
            Source::Trovesaurus => &mut self.ts,
        }
    }

    fn browse_ref(&self, s: Source) -> &browse::State {
        match s {
            Source::Hub => &self.hub,
            Source::Modpacks => &self.packs,
            Source::Trovesaurus => &self.ts,
        }
    }

    /// The Steam tab exists only while My Mods has a Steam install selected.
    fn steam_install(&self) -> Option<&str> {
        self.games.iter().find(|g| g.path == self.installed.install && g.is_steam).map(|g| g.path.as_str())
    }

    fn available(&self, tab: Tab) -> bool {
        match tab {
            Tab::Installed | Tab::Trovesaurus => true,
            Tab::Hub | Tab::Modpacks => HUB,
            Tab::Steam => self.steam_install().is_some(),
        }
    }

}

/// Asks a question over the window; `on_cancel` runs when it is closed without an answer.
pub fn ask(cx: &mut Cx, a: Ask<Message>, on_cancel: Option<Message>) {
    let mut c = crate::pages::Confirm::new(a.title, a.message, a.confirm, a.on_confirm).danger(a.danger).items(a.items);
    if let Some(m) = on_cancel {
        c = c.on_cancel(m);
    }
    if let Some((caption, m)) = a.extra {
        c = c.extra(caption, m);
    }
    cx.ask(c);
}

/// `{name} - {path}` options for an install picker.
fn game_choices(games: &[Game], empty_id: &str) -> Vec<Choice> {
    if games.is_empty() {
        return vec![Choice::new("", t(empty_id))];
    }
    games.iter().map(|g| Choice::new(&g.path, crate::i18n::tf("common.name_path", &[("name", &t(&g.name)), ("path", &g.path)]))).collect()
}

fn pref_obj(shared: &Shared, key: &str) -> serde_json::Map<String, Value> {
    shared.settings.pref(key).and_then(Value::as_object).cloned().unwrap_or_default()
}

fn set_tab(state: &mut State, tab: Tab, cx: &mut Cx) -> Task<Message> {
    let tab = if state.available(tab) { tab } else { Tab::Installed };
    let previous = state.tab;
    state.tab = tab;
    if !state.games_loaded {
        return Task::none();
    }
    let mut tasks = Vec::new();
    match tab {
        Tab::Installed if previous != Tab::Installed => {
            tasks.push(installed::load_profiles());
            if matches!(previous, Tab::Hub | Tab::Modpacks | Tab::Trovesaurus) && !state.installed.install.is_empty() {
                tasks.push(installed::load(state, cx, false));
            }
        }
        Tab::Hub | Tab::Modpacks | Tab::Trovesaurus => {
            let source = browse::source_of(tab);
            tasks.push(browse::activate(state, source, cx));
        }
        Tab::Steam => tasks.push(steam::activate(state)),
        _ => {}
    }
    Task::batch(tasks)
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Tab(tab) => return set_tab(state, tab, cx),
        Message::Games(result) => {
            let first = !state.games_loaded;
            state.games_loaded = true;
            match result {
                Ok(games) => state.games = games,
                Err(e) => {
                    state.games.clear();
                    cx.toast_problem(crate::i18n::tf("common.game_path_detection_failed_error", &[("error", &e)]));
                }
            }
            let mut tasks = vec![installed::games_changed(state, cx)];
            if first {
                tasks.push(installed::load_profiles());
                if state.tab != Tab::Installed {
                    let tab = state.tab;
                    state.tab = Tab::Installed;
                    tasks.push(set_tab(state, tab, cx));
                }
            } else {
                for s in [Source::Hub, Source::Modpacks, Source::Trovesaurus] {
                    tasks.push(browse::games_changed(state, s, cx));
                }
            }
            if !state.available(state.tab) {
                state.tab = Tab::Installed;
            }
            return Task::batch(tasks);
        }
        Message::Installed(m) => return installed::update(state, m, cx),
        Message::Browse(s, m) => return browse::update(state, s, m, cx),
        Message::Steam(m) => return steam::update(state, m, cx),
        Message::Answer(inner) => return update(state, *inner, cx),
        Message::Preview(result) => match result {
            Ok(h) => {
                if let Some(p) = state.preview.as_mut() {
                    p.picture = Picture::Decoded(h);
                }
            }
            Err(e) => {
                state.preview = None;
                cx.toast_problem(e);
            }
        },
        Message::ClosePreview => state.preview = None,
        Message::OpenUrl(url) => {
            if !url.is_empty() {
                cx.open_url(url);
            }
        }
        Message::Copy(text) => cx.copy(text),
        Message::OpenFolder(path) => {
            if path.is_empty() {
                cx.toast_problem(t("common.no_path_selected"));
            } else {
                return api::open_folder(path).map(Message::Opened);
            }
        }
        Message::Opened(result) => {
            if let Err(e) = result {
                cx.toast_problem(crate::i18n::tf("common.failed_to_open_folder_error", &[("error", &e)]));
            }
        }
    }
    Task::none()
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    if !state.started {
        state.pending_tab = None;
        state.started = true;
        installed::restore(state, cx.shared);
        for s in [Source::Hub, Source::Modpacks, Source::Trovesaurus] {
            browse::restore(state, s, cx.shared);
        }
        steam::restore(state, cx.shared);
        return api::detected_games().map(Message::Games);
    }
    let mut tasks = vec![installed::shown(state, cx)];
    if let Some(tab) = state.pending_tab.take() {
        tasks.push(set_tab(state, tab, cx));
    }
    Task::batch(tasks)
}

pub fn event(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    if let Event::DeepLink(url) = event {
        return deep_link(state, url, cx);
    }
    if !state.started {
        if let Some(Ok(r)) = event.js_arg::<Value>("receive_auto_mod_updates") {
            installed::auto_updates_toast(&r, cx);
        }
        return Task::none();
    }
    let mut tasks = vec![installed::event(state, event, cx), steam::event(state, event, cx)];
    for s in [Source::Hub, Source::Modpacks, Source::Trovesaurus] {
        tasks.push(browse::event(state, s, event, cx));
    }
    Task::batch(tasks)
}

/// `btt://trovesaurus?mod_id=` and `btt://mods?q=` open a browse tab on a search.
fn deep_link(state: &mut State, raw: &str, cx: &mut Cx) -> Task<Message> {
    let Ok(url) = url::Url::parse(raw) else { return Task::none() };
    if url.scheme() != "btt" {
        return Task::none();
    }
    let param = |k: &str| url.query_pairs().find(|(n, v)| n == k && !v.is_empty()).map(|(_, v)| v.into_owned());
    let (tab, query) = match url.host_str() {
        Some("trovesaurus") => match param("mod_id") {
            Some(id) => (Tab::Trovesaurus, Some(id)),
            None => return Task::none(),
        },
        Some("mods") if HUB => (Tab::Hub, param("q").or_else(|| param("slug"))),
        _ => return Task::none(),
    };
    if let Some(q) = query {
        state.browse(browse::source_of(tab)).pending_search = Some(q);
    }
    cx.navigate_tab(super::Page::ModManager, tab.key());
    Task::none()
}

pub fn source_tab(s: Source) -> Tab {
    match s {
        Source::Hub => Tab::Hub,
        Source::Modpacks => Tab::Modpacks,
        Source::Trovesaurus => Tab::Trovesaurus,
    }
}

fn tab_of(tab: &str) -> Option<Tab> {
    Some(match super::tab_query(tab).0 {
        "mod_manager" | "installed" | "my_mods" => Tab::Installed,
        "mods_hub" | "hub" => Tab::Hub,
        "modpacks" => Tab::Modpacks,
        "trovesaurus" => Tab::Trovesaurus,
        "steam" => Tab::Steam,
        _ => return None,
    })
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    tab_of(tab).is_some()
}

pub fn open_tab(state: &mut State, tab: &str) {
    let query = super::tab_query(tab).1;
    let Some(wanted) = tab_of(tab) else { return };
    if let (Some(q), Tab::Hub | Tab::Modpacks | Tab::Trovesaurus) = (query, wanted) {
        state.browse(browse::source_of(wanted)).pending_search = Some(q);
    }
    if state.games_loaded {
        state.pending_tab = Some(wanted);
    } else {
        state.tab = wanted;
    }
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let mut tabs = vec![(Tab::Installed, Some(Icon::Cubes), t("mod_manager.my_mods"))];
    if HUB {
        tabs.push((Tab::Hub, Some(Icon::Globe), t("mod_manager.mods_hub")));
        tabs.push((Tab::Modpacks, Some(Icon::List), t("mod_manager.modpacks")));
    }
    tabs.push((Tab::Trovesaurus, Some(Icon::Book), t("mod_manager.trovesaurus")));
    if state.available(Tab::Steam) {
        tabs.push((Tab::Steam, Some(Icon::Steam), t("steam.tab")));
    }
    let body: Element<'a, Message> = if !state.games_loaded {
        loading_state(t("mod_manager.searching_for_game_installs"))
    } else {
        match state.tab {
            Tab::Installed => installed::view(state, shared),
            Tab::Hub | Tab::Modpacks | Tab::Trovesaurus => browse::view(state, browse::source_of(state.tab)),
            Tab::Steam => steam::view(state),
        }
    };
    let page = column![tab_bar(tabs, state.tab, Message::Tab), body].spacing(S4).height(Length::Fill);
    let mut base: Element<'a, Message> = container(page).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into();
    base = overlays(state, base);
    if let Some(p) = &state.preview {
        base = preview_view(base, p);
    }
    base
}

fn overlays<'a>(state: &'a State, base: Element<'a, Message>) -> Element<'a, Message> {
    let base = installed::overlays(state, base);
    browse::overlays(state, base)
}

fn preview_view<'a>(base: Element<'a, Message>, p: &'a Preview) -> Element<'a, Message> {
    let picture: Element<'a, Message> = match &p.picture {
        Picture::Decoded(h) => iimage(h.clone()).width(Length::Fixed(720.0)).height(Length::Fixed(480.0)).content_fit(ContentFit::Contain).into(),
        Picture::Loading => container(loading_state(t("native.loading"))).width(720).height(480).into(),
        Picture::Remote(src) => images::image_fit(src, 720.0, 480.0, ContentFit::Contain),
    };
    let mut col = column![picture].spacing(S3).align_x(Alignment::Center);
    let mut foot = row![body(p.caption.clone()).width(Length::Fill)].spacing(S3).align_y(Alignment::Center);
    if let Some((caption, url)) = &p.link {
        foot = foot.push(widgets::btn(Kind::Secondary, Some(Icon::External), caption.clone(), None, Some(Message::OpenUrl(url.clone()))));
    }
    foot = foot.push(icon_button(Icon::Close, t("mod_manager.close_modal"), Some(Message::ClosePreview)));
    col = col.push(foot.width(720));
    let card = container(col).padding(S4).style(|_| container::Style {
        background: Some(iced::Background::Color(PANEL)),
        border: border(HAIRLINE, RADIUS_SURFACE),
        shadow: MODAL,
        ..Default::default()
    });
    modal(base, card, Message::ClosePreview)
}

/// The install picker row the browse tabs share: label, picker, folder and extra buttons.
pub fn install_row<'a>(games: &[Game], selected: &str, empty_id: &str, on_pick: impl Fn(Choice) -> Message + 'a, extra: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut r = row![
        label(t("common.install_to")),
        widgets::pick(game_choices(games, empty_id), selected, Length::Fill, on_pick),
        widgets::ibtn(Kind::Secondary, Icon::FolderOpen, t("common.open_selected_game_folder"), (!selected.is_empty()).then(|| Message::OpenFolder(selected.to_string()))),
    ]
    .spacing(CONTROL_GAP)
    .align_y(Alignment::Center);
    for e in extra {
        r = r.push(e);
    }
    r.into()
}
