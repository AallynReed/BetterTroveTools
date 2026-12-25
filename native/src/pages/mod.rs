//! Every page, registered once in `pages!` below. A page is a directory `pages/<page>/`:
//!
//! - `mod.rs`: `State: Default`, `Message: Debug + Clone`, and
//!   - `update(&mut State, Message, &mut Cx) -> Task<Message>`
//!   - `view(&State, &Shared) -> Element<Message>`
//!   - `opened(&mut State, &mut Cx) -> Task<Message>`: the user navigated to it, or its window
//!     came back from the tray
//!   - `closed(&mut State, &mut Cx) -> Task<Message>`: the user navigated away, or the window
//!     closed to the tray; stop any timer or watcher here. `cx.shared.current` says which page
//!     is on screen (`None` while the window is closed)
//!   - `event(&mut State, &Event, &mut Cx) -> Task<Message>`: a push from core, a deep link,
//!     or (to the current page only) a file dragged onto the window or an `Event::Key`
//!   - `open_tab(&mut State, &str)`: select a tab by name (deep links and `BTT_NATIVE_PAGE`)
//! - `api.rs`: the page's typed endpoints, each built on `crate::core::call`.
//!
//! Pages ask the shell for anything shared (settings, navigation, toasts, menus, dialogs,
//! the clipboard) through the helpers on [`Cx`]. Only calls more than one page needs live in
//! `crate::core`.

use iced::{Element, Task};

use crate::core::{GameInstall, Metadata, Settings};
use crate::gpu::Renderer;
use crate::host::Event;
use crate::ui::icons::Icon;

macro_rules! pages {
    ($($variant:ident => $module:ident),* $(,)?) => {
        $(pub mod $module;)*

        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum Page { $($variant),* }

        impl Page {
            pub const ALL: &'static [Page] = &[$(Page::$variant),*];

            /// The module name, as used by `BTT_NATIVE_PAGE`.
            pub fn key(self) -> &'static str {
                match self { $(Page::$variant => stringify!($module)),* }
            }

            pub fn from_key(key: &str) -> Option<Page> {
                Page::ALL.iter().copied().find(|p| p.key() == key)
            }
        }

        #[derive(Default)]
        pub struct States { $(pub $module: $module::State),* }

        #[derive(Debug, Clone)]
        pub enum Message { $($variant($module::Message)),* }

        $(impl From<$module::Message> for Message {
            fn from(m: $module::Message) -> Self { Message::$variant(m) }
        })*

        impl States {
            /// Frees what the views keep in memory, for when the window is closed to the tray.
            /// Pages with unsaved work or a job in flight keep their state.
            pub fn release(&mut self) {
                self.home = Default::default();
                self.codexes = Default::default();
                self.about = Default::default();
                if !self.game_explorer.running() {
                    self.game_explorer = Default::default();
                }
                self.mod_manager.release();
            }

            pub fn update(&mut self, message: Message, cx: &mut Cx) -> Task<Message> {
                match message { $(Message::$variant(m) => $module::update(&mut self.$module, m, cx).map(Message::$variant)),* }
            }

            pub fn view<'a>(&'a self, page: Page, shared: &'a Shared) -> Element<'a, Message> {
                match page { $(Page::$variant => $module::view(&self.$module, shared).map(Message::$variant)),* }
            }

            pub fn opened(&mut self, page: Page, cx: &mut Cx) -> Task<Message> {
                match page { $(Page::$variant => $module::opened(&mut self.$module, cx).map(Message::$variant)),* }
            }

            pub fn closed(&mut self, page: Page, cx: &mut Cx) -> Task<Message> {
                match page { $(Page::$variant => $module::closed(&mut self.$module, cx).map(Message::$variant)),* }
            }

            pub fn open_tab(&mut self, page: Page, tab: &str) {
                match page { $(Page::$variant => $module::open_tab(&mut self.$module, tab)),* }
            }

            /// Whether `open_tab` on `page` understands `tab`.
            #[cfg(test)]
            pub fn accepts_tab(page: Page, tab: &str) -> bool {
                match page { $(Page::$variant => $module::accepts_tab(tab)),* }
            }

            /// Core pushes and deep links go to every page.
            pub fn event(&mut self, event: &Event, cx: &mut Cx) -> Task<Message> {
                Task::batch([$($module::event(&mut self.$module, event, cx).map(Message::$variant)),*])
            }

            /// Window events (file drops, keys) go to the current page only.
            pub fn event_for(&mut self, page: Page, event: &Event, cx: &mut Cx) -> Task<Message> {
                match page { $(Page::$variant => $module::event(&mut self.$module, event, cx).map(Message::$variant)),* }
            }
        }
    };
}

pages! {
    Home => home,
    ModManager => mod_manager,
    ModderTools => modder_tools,
    GameExplorer => game_explorer,
    GemsAndBuilds => gems_and_builds,
    Calculators => calculators,
    Codexes => codexes,
    Account => account,
    Feedback => feedback,
    Settings => settings,
    About => about,
}

/// An outbound request core logged, for the in-app network list.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub rid: String,
    pub label: String,
    pub url: String,
    /// Local time it started, `HH:MM:SS`.
    pub time: String,
    /// `None` while in flight.
    pub ok: Option<bool>,
}

/// What every page may read. Only the shell writes it.
#[derive(Debug, Default)]
pub struct Shared {
    pub settings: Settings,
    pub installs: Vec<GameInstall>,
    pub metadata: Option<Metadata>,
    pub renderer: Option<Renderer>,
    pub requests: Vec<Request>,
    pub analytics: crate::analytics::State,
    /// The language every view is drawn in; views rebuild when it changes.
    pub language: String,
    /// The page on screen; `None` while the window is closed to the tray.
    pub current: Option<Page>,
}

impl Shared {
    pub fn is_current(&self, page: Page) -> bool {
        self.current == Some(page)
    }
}

/// Splits an `open_tab` string such as `trovesaurus?q=lantern` into the tab and its search.
pub fn tab_query(tab: &str) -> (&str, Option<String>) {
    match tab.split_once("?q=") {
        Some((t, q)) => (t, url::form_urlencoded::parse(format!("q={q}").as_bytes()).next().map(|(_, v)| v.into_owned()).filter(|v| !v.is_empty())),
        None => (tab, None),
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Info,
    Success,
    Problem,
}

/// One entry of a right-click menu. `message` goes back to the page that opened it.
#[derive(Debug, Clone)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<Icon>,
    pub danger: bool,
    pub message: Option<Message>,
    /// A hairline between groups; it has no label and cannot be picked.
    pub separator: bool,
}

#[allow(dead_code)]
impl MenuItem {
    pub fn new(label: String, message: impl Into<Message>) -> Self {
        MenuItem { label, icon: None, danger: false, message: Some(message.into()), separator: false }
    }

    pub fn separator() -> Self {
        MenuItem { label: String::new(), icon: None, danger: false, message: None, separator: true }
    }

    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Shown but not clickable.
    pub fn disabled(mut self) -> Self {
        self.message = None;
        self
    }
}

/// A question over the whole window. Build it with [`Confirm::new`] and raise it with `cx.ask`.
#[derive(Debug, Clone)]
pub struct Confirm {
    pub title: String,
    pub body: String,
    pub confirm: String,
    pub danger: bool,
    pub on_confirm: Message,
    /// Sent when the dialog is dismissed without confirming.
    pub on_cancel: Option<Message>,
    /// A list under the body, such as the mods an action touches.
    pub items: Vec<crate::ui::widgets::ConfirmItem>,
    /// A third answer between Cancel and confirm.
    pub extra: Option<(String, Message)>,
}

#[allow(dead_code)]
impl Confirm {
    pub fn new(title: String, body: String, confirm: String, on_confirm: impl Into<Message>) -> Self {
        Confirm { title, body, confirm, danger: false, on_confirm: on_confirm.into(), on_cancel: None, items: Vec::new(), extra: None }
    }

    pub fn danger(mut self, danger: bool) -> Self {
        self.danger = danger;
        self
    }

    pub fn on_cancel(mut self, m: impl Into<Message>) -> Self {
        self.on_cancel = Some(m.into());
        self
    }

    pub fn items(mut self, items: Vec<crate::ui::widgets::ConfirmItem>) -> Self {
        self.items = items;
        self
    }

    pub fn extra(mut self, caption: String, m: impl Into<Message>) -> Self {
        self.extra = Some((caption, m.into()));
        self
    }
}

/// The one button a toast may carry; pressing it sends `message` back to the page.
#[derive(Debug, Clone)]
pub struct ToastButton {
    pub caption: String,
    pub icon: Option<Icon>,
    pub message: Message,
}

/// What a page asks of the shell. Prefer the helpers on [`Cx`].
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Action {
    /// Store these settings; the shell applies language, accent, scale and font at once.
    SaveSettings(Settings),
    Navigate(Page, Option<String>),
    Analytics(crate::analytics::Message),
    /// Relaunch to apply the renderer setting.
    Restart,
    Copy(String),
    OpenUrl(String),
    Toast { text: String, tone: Tone, button: Option<ToastButton> },
    /// A menu at the pointer.
    Menu(Vec<MenuItem>),
    Confirm(Confirm),
    /// Counts a visit toward Home's "Most visited".
    CountVisit(Page),
}

pub struct Cx<'a> {
    pub shared: &'a Shared,
    pub actions: Vec<Action>,
}

#[allow(dead_code)]
impl<'a> Cx<'a> {
    pub fn new(shared: &'a Shared) -> Self {
        Cx { shared, actions: Vec::new() }
    }

    pub fn act(&mut self, action: Action) {
        self.actions.push(action);
    }

    /// Applies `change` to a copy of the current settings and saves it.
    pub fn edit_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut s = self.shared.settings.clone();
        change(&mut s);
        self.act(Action::SaveSettings(s));
    }

    /// Stores one value under `ui_preferences`, where the web app keeps per-view state.
    pub fn set_pref(&mut self, key: &str, value: serde_json::Value) {
        if self.shared.settings.pref(key) != Some(&value) {
            self.edit_settings(|s| s.set_pref(key, value));
        }
    }

    pub fn navigate(&mut self, page: Page) {
        self.act(Action::Navigate(page, None));
    }

    pub fn navigate_tab(&mut self, page: Page, tab: &str) {
        self.act(Action::Navigate(page, Some(tab.to_string())));
    }

    /// Counts a visit toward Home's "Most visited", as the web's `btt_navigate` does.
    pub fn count_visit(&mut self, page: Page) {
        self.act(Action::CountVisit(page));
    }

    pub fn toast(&mut self, text: String) {
        self.act(Action::Toast { text, tone: Tone::Success, button: None });
    }

    pub fn toast_problem(&mut self, text: String) {
        self.act(Action::Toast { text, tone: Tone::Problem, button: None });
    }

    /// A toast with an Undo button that sends `undo` back to the page.
    pub fn toast_undo(&mut self, text: String, undo: impl Into<Message>) {
        let button = ToastButton { caption: crate::i18n::t("native.undo"), icon: Some(Icon::RotateLeft), message: undo.into() };
        self.act(Action::Toast { text, tone: Tone::Info, button: Some(button) });
    }

    /// A success toast with one button, such as Open Folder after an export.
    pub fn toast_action(&mut self, text: String, caption: String, icon: Option<Icon>, message: impl Into<Message>) {
        let button = ToastButton { caption, icon, message: message.into() };
        self.act(Action::Toast { text, tone: Tone::Success, button: Some(button) });
    }

    /// Copies to the clipboard and says so.
    pub fn copy(&mut self, text: String) {
        self.act(Action::Copy(text));
    }

    pub fn open_url(&mut self, url: String) {
        self.act(Action::OpenUrl(url));
    }

    /// Opens a menu at the pointer; call it from a right-click message.
    pub fn menu(&mut self, items: Vec<MenuItem>) {
        self.act(Action::Menu(items));
    }

    pub fn confirm(&mut self, title: String, body: String, confirm: String, danger: bool, on_confirm: impl Into<Message>) {
        self.ask(Confirm::new(title, body, confirm, on_confirm).danger(danger));
    }

    /// Raises a question built with [`Confirm::new`]: a cancel message, an item list, a third button.
    pub fn ask(&mut self, confirm: Confirm) {
        self.act(Action::Confirm(confirm));
    }
}
