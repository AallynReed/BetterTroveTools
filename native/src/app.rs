//! The shell: one window (or none, while collapsed into the tray), the rail, the page router,
//! and the layers over every page (toasts, menus, dialogs, the request log). Everything slow
//! happens in core on worker threads; this only holds snapshots.

mod clock;

use std::time::Duration;

use iced::widget::{column, container, mouse_area, opaque, row, stack, Column, Space};
use iced::{keyboard, window, Alignment, Background, Element, Length, Size, Subscription, Task, Theme};

use crate::analytics;
use crate::core::{self, Loaded, Metadata, Settings};
use crate::host::{self, Event, TrayAction};
use crate::i18n::{self, t, tf, tn};
use crate::palette::{self, Palette};
use crate::pages::{self, Action, Confirm, Cx, MenuItem, Page, Request, Shared, States, Tone};
use crate::ui::icons::Icon;
use crate::ui::theme::{self, *};
use crate::ui::widgets::*;
use crate::update;

const DOCS_URL: &str = "https://trove.aallyn.net/documentation";
const PALETTE_HINT: &str = "hint_command_palette_v1";
const REQUESTS_HINT: &str = "hint_request_log_v1";
const QUICK_OPEN_CARD: &str = "hint_command_palette_card_v1";
/// The version whose first open asked about game analytics.
const ANALYTICS_ASKED: &str = "game_analytics_asked";
const KEPT_REQUESTS: usize = 50;
const TOAST_SECONDS: u64 = 4;
const BUTTON_SECONDS: u64 = 7;

struct Toast {
    id: u64,
    text: String,
    tone: Tone,
    button: Option<(String, Option<Icon>, Message)>,
}

pub struct App {
    name: String,
    window: Option<window::Id>,
    shared: Shared,
    theme: Theme,
    page: Page,
    pages: States,
    collapsed: bool,
    reminders: bool,
    first_frame: bool,
    generation: u64,
    status: Option<String>,
    toasts: Vec<Toast>,
    next_toast: u64,
    menu: Option<(iced::Point, Vec<MenuItem>)>,
    confirm: Option<Confirm>,
    request_log: bool,
    analytics_checked: bool,
    analytics_notice: bool,
    palette: Option<Palette>,
    clock: (String, String),
    update: update::State,
    startup_link_asked: bool,
    times: Option<clock::Times>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Wake,
    Update(update::Message),
    Analytics(analytics::Message),
    AnalyticsSettings,
    Page(pages::Message),
    Nav(Page),
    ToggleRail,
    Docs,
    NotificationsShortcut,
    RailLanguage(Choice),
    WindowOpened(window::Id),
    WindowHandle(isize),
    CloseRequested(window::Id),
    WindowClosed(window::Id),
    Frame,
    Info(iced::system::Information),
    Loaded(Result<Loaded, String>),
    Metadata(Result<Metadata, String>),
    EventsApplied(Result<bool, String>),
    DismissStatus,
    Window(Event),
    Escape,
    Key(keyboard::Key, keyboard::Modifiers),
    PaletteToggle,
    PaletteInput(String),
    PaletteOpen(usize),
    Tick,
    ToastExpired(u64),
    ToastClosed(u64),
    ToastPress(u64),
    MenuPick(usize),
    CloseMenu,
    ConfirmYes,
    ConfirmNo,
    ConfirmExtra,
    RequestLog(bool),
    CopyLog,
    CopyUrl(String),
    Shot(window::Screenshot),
    Shut,
    StartupLink(Result<Option<String>, String>),
    TimesOpen(bool),
    Times(clock::Msg),
    Hints,
    DismissQuickOpen,
    Trim,
}

pub fn run(name: String, settings: Settings) -> iced::Result {
    iced::daemon(move || App::boot(name.clone(), settings.clone()), App::update, App::view)
        .title(App::title)
        .theme(App::theme)
        .subscription(App::subscription)
        .scale_factor(|app: &App, _| app.shared.settings.ui_scale())
        .antialiasing(true)
        .font(theme::PRODUCT_SANS)
        .run()
}

impl App {
    fn boot(name: String, settings: Settings) -> (App, Task<Message>) {
        i18n::set_language(&settings.locale());
        theme::set_font(&settings.font());
        crate::tray::create(&name);
        let reminders = settings.notifications_enabled();
        let theme = theme::build(parse_hex(&settings.accent()).unwrap_or(parse_hex(core::DEFAULT_ACCENT).expect("the default accent parses")));
        let (page, tab) = start_page();
        let mut app = App {
            name,
            window: None,
            shared: Shared { language: i18n::language(), settings, ..Shared::default() },
            theme,
            page,
            pages: States::default(),
            collapsed: false,
            reminders,
            first_frame: false,
            generation: 0,
            status: None,
            toasts: Vec::new(),
            next_toast: 0,
            menu: None,
            confirm: None,
            request_log: false,
            analytics_checked: false,
            analytics_notice: false,
            palette: None,
            clock: server_time(),
            update: update::State::default(),
            startup_link_asked: false,
            times: None,
        };
        if let Some(tab) = tab {
            app.pages.open_tab(page, &tab);
        }
        app.apply_tray();
        let mut tasks = vec![app.open_window(), core::get_settings().map(Message::Loaded), core::metadata().map(Message::Metadata)];
        if app.shared.settings.notifications_enabled() {
            tasks.push(core::apply_event_notifications(&app.shared.settings).map(Message::EventsApplied));
        }
        (app, Task::batch(tasks))
    }

    fn title(&self, _id: window::Id) -> String {
        self.name.clone()
    }

    fn theme(&self, _id: window::Id) -> Theme {
        self.theme.clone()
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            host::subscription().map(|_| Message::Wake),
            window::close_requests().map(Message::CloseRequested),
            window::close_events().map(Message::WindowClosed),
            iced::event::listen_with(window_event),
        ];
        // Only until the first frame is out: iced draws on demand, so nothing ticks when idle.
        if self.window.is_some() && !self.first_frame {
            subs.push(window::frames().map(|_| Message::Frame));
        }
        // The rail clock ticks once a second, and only while it is on screen.
        if self.window.is_some() && (!self.rail_narrow() || self.times.is_some()) {
            subs.push(Subscription::run(seconds).map(|_| Message::Tick));
        }
        Subscription::batch(subs)
    }

    fn open_window(&mut self) -> Task<Message> {
        let (id, opened) = window::open(window::Settings {
            size: Size::new(1700.0, 1000.0),
            min_size: Some(Size::new(1100.0, 700.0)),
            position: window::Position::Centered,
            icon: crate::tray::window_icon(),
            exit_on_close_request: false,
            ..window::Settings::default()
        });
        self.window = Some(id);
        self.first_frame = false;
        opened.map(Message::WindowOpened)
    }

    fn apply_tray(&self) {
        crate::tray::set_visible(self.collapsed || self.reminders);
    }

    fn show(&mut self) -> Task<Message> {
        self.collapsed = false;
        self.apply_tray();
        match self.window {
            Some(id) => Task::batch([window::minimize(id, false), window::gain_focus(id)]),
            None => self.open_window(),
        }
    }

    fn collapse_to_tray(&mut self, id: window::Id) -> Task<Message> {
        let closing = self.leave_page();
        self.window = None;
        self.collapsed = true;
        self.menu = None;
        self.palette = None;
        self.times = None;
        self.confirm = None;
        self.toasts.clear();
        self.pages.release();
        crate::ui::images::clear();
        self.apply_tray();
        let (title, body) = (self.name.clone(), tf("native.still_running", &[("name", &self.name)]));
        // A freshly shown tray icon drops balloons sent before the shell registers it.
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1200));
            btt_core::notify::notify_once("close_to_tray_first_time", &title, &body);
        });
        Task::batch([closing, window::close(id)])
    }

    /// Tells the page on screen it is going away and marks no page current.
    fn leave_page(&mut self) -> Task<Message> {
        let Some(old) = self.shared.current.take() else { return Task::none() };
        let mut cx = Cx::new(&self.shared);
        let task = self.pages.closed(old, &mut cx).map(Message::Page);
        let actions = cx.actions;
        if matches!(old, Page::Home | Page::Codexes) {
            crate::ui::images::clear();
        }
        Task::batch([task, self.apply(actions)])
    }

    fn quit(&mut self) -> Task<Message> {
        crate::tray::remove();
        crate::gpu::first_frame();
        crate::log::info("app", "quitting");
        iced::exit()
    }

    fn navigate(&mut self, page: Page) -> Task<Message> {
        let closing = if self.shared.current != Some(page) { self.leave_page() } else { Task::none() };
        self.page = page;
        self.menu = None;
        if self.window.is_some() {
            self.shared.current = Some(page);
        }
        let mut cx = Cx::new(&self.shared);
        let task = self.pages.opened(page, &mut cx).map(Message::Page);
        let actions = cx.actions;
        Task::batch([closing, task, self.apply(actions)])
    }

    /// Counts a visit for Home's "Most visited", as `trackNavVisit` in main.js.
    fn count_visit(&mut self, page: Page) -> Task<Message> {
        if matches!(page, Page::Home | Page::Feedback) {
            return Task::none();
        }
        let mut s = self.shared.settings.clone();
        let mut visits = s.pref(palette::VISITS_KEY).and_then(serde_json::Value::as_object).cloned().unwrap_or_default();
        let n = visits.get(page.key()).and_then(serde_json::Value::as_f64).unwrap_or(0.0) as i64;
        visits.insert(page.key().to_string(), serde_json::json!(n + 1));
        s.set_pref(palette::VISITS_KEY, serde_json::Value::Object(visits));
        self.save(s)
    }

    fn toast(&mut self, text: String, tone: Tone, button: Option<(String, Option<Icon>, Message)>) -> Task<Message> {
        self.next_toast += 1;
        let id = self.next_toast;
        let seconds = if button.is_some() { BUTTON_SECONDS } else { TOAST_SECONDS };
        self.toasts.push(Toast { id, text, tone, button });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
        core::after(Duration::from_secs(seconds)).map(move |_| Message::ToastExpired(id))
    }

    fn apply(&mut self, actions: Vec<Action>) -> Task<Message> {
        let mut tasks = Vec::new();
        for action in actions {
            tasks.push(match action {
                Action::SaveSettings(s) => self.save(s),
                Action::Navigate(p, tab) => {
                    if let Some(tab) = tab {
                        self.pages.open_tab(p, &tab);
                    }
                    self.navigate(p)
                }
                Action::Analytics(m) => self.run_analytics(m),
                Action::Restart => match crate::gpu::restart() {
                    Ok(()) => self.quit(),
                    Err(e) => self.toast(e.to_string(), Tone::Problem, None),
                },
                Action::Copy(text) => Task::batch([iced::clipboard::write(text), self.toast(t("common.copied_to_clipboard"), Tone::Success, None)]),
                Action::OpenUrl(url) => {
                    std::thread::spawn(move || {
                        if let Err(e) = open::that(&url) {
                            crate::log::warn("app", format!("could not open {url}: {e}"));
                        }
                    });
                    Task::none()
                }
                Action::Toast { text, tone, button } => self.toast(text, tone, button.map(|b| (b.caption, b.icon, Message::Page(b.message)))),
                Action::Menu(items) => {
                    self.menu = Some((crate::ui::pointer::last().0, items));
                    Task::none()
                }
                Action::Confirm(c) => {
                    self.confirm = Some(c);
                    Task::none()
                }
                Action::CountVisit(p) => self.count_visit(p),
            });
        }
        Task::batch(tasks)
    }

    fn save(&mut self, settings: Settings) -> Task<Message> {
        let old = std::mem::replace(&mut self.shared.settings, settings);
        self.generation += 1;
        core::save_settings(self.generation, &self.shared.settings);
        self.settings_changed(&old)
    }

    /// Applies whatever the new settings change about the shell.
    fn settings_changed(&mut self, old: &Settings) -> Task<Message> {
        let new = &self.shared.settings;
        if new.locale() != old.locale() {
            i18n::set_language(&new.locale());
            self.shared.language = i18n::language();
            crate::tray::refresh_language();
        }
        if new.accent() != old.accent() {
            if let Some(c) = parse_hex(&new.accent()) {
                self.theme = theme::build(c);
            }
        }
        if new.font() != old.font() {
            theme::set_font(&new.font());
        }
        let mut tasks = Vec::new();
        if new.notifications() != old.notifications() {
            tasks.push(core::apply_event_notifications(new).map(Message::EventsApplied));
        }
        let beta_changed = new.flag("beta_builds", false) != old.flag("beta_builds", false);
        if beta_changed {
            tasks.push(self.run_update(update::Message::Check { manual: false }));
        }
        Task::batch(tasks)
    }

    fn update_context(&self) -> (String, bool) {
        (self.shared.metadata.as_ref().map(|m| m.version.clone()).unwrap_or_default(), self.shared.settings.flag("beta_builds", false))
    }

    fn update_effects(&mut self, task: Task<update::Message>, effects: Vec<update::Effect>) -> Task<Message> {
        let mut tasks = vec![task.map(Message::Update)];
        for effect in effects {
            tasks.push(match effect {
                update::Effect::Toast(text, tone) => self.toast(text, tone, None),
                update::Effect::OpenUrl(url) => self.apply(vec![Action::OpenUrl(url)]),
                update::Effect::ClearCache => update::clear_cache().map(|r| Message::Update(update::Message::CacheCleared(r))),
                update::Effect::Quit => self.quit(),
            });
        }
        Task::batch(tasks)
    }

    fn run_update(&mut self, message: update::Message) -> Task<Message> {
        let (installed, beta) = self.update_context();
        let (task, effects) = update::update(&mut self.update, message, &update::Context { installed: &installed, beta });
        self.update_effects(task, effects)
    }

    /// Seeds the beta opt-in for testers already on a beta, then starts the launch check.
    fn start_updates(&mut self) -> Task<Message> {
        let (installed, _) = self.update_context();
        let seeded = if update::seeds_beta(&self.shared.settings, &installed) {
            let mut s = self.shared.settings.clone();
            s.set("beta_builds", serde_json::json!(true));
            self.save(s)
        } else {
            Task::none()
        };
        let beta = self.shared.settings.flag("beta_builds", false);
        let (task, effects) = update::start(&mut self.update, &update::Context { installed: &installed, beta });
        Task::batch([seeded, self.update_effects(task, effects)])
    }

    /// One first-run tip per launch, as main.js `maybeShowDiscoverabilityHints`: Quick Open first,
    /// then the request log. Each is marked seen as it shows.
    fn discoverability_hint(&mut self) -> Task<Message> {
        if self.analytics_notice {
            return Task::none();
        }
        let seen = |key: &str| self.shared.settings.pref(key).and_then(serde_json::Value::as_str) == Some("dismissed");
        let (key, text, caption, message) = if !seen(PALETTE_HINT) {
            (PALETTE_HINT, t("app.quick_open_is_available_from_the_sidebar_1dc9fd"), t("common.open"), Message::PaletteToggle)
        } else if !seen(REQUESTS_HINT) {
            (REQUESTS_HINT, t("app.the_requests_button_shows_every_external_035e62"), t("app.view"), Message::RequestLog(true))
        } else {
            return Task::none();
        };
        let mut s = self.shared.settings.clone();
        s.set_pref(key, serde_json::json!("dismissed"));
        Task::batch([self.save(s), self.toast(text, Tone::Info, Some((caption, None, message)))])
    }

    /// Asks anyone who has not chosen yet, on the first open of each version.
    fn ask_analytics(&mut self) -> Task<Message> {
        let Some(version) = self.shared.metadata.as_ref().map(|m| m.version.clone()) else { return Task::none() };
        let asked = self.shared.settings.pref(ANALYTICS_ASKED).and_then(serde_json::Value::as_str) == Some(version.as_str());
        if asked || !self.analytics_checked || self.shared.analytics.allowed.is_some() {
            return Task::none();
        }
        self.analytics_notice = true;
        let mut s = self.shared.settings.clone();
        s.set_pref(ANALYTICS_ASKED, serde_json::json!(version));
        self.save(s)
    }

    fn run_analytics(&mut self, message: analytics::Message) -> Task<Message> {
        let state = &mut self.shared.analytics;
        match message {
            analytics::Message::Checked(Ok(found)) => {
                *state = found;
                self.analytics_checked = true;
                return self.ask_analytics();
            }
            analytics::Message::Checked(Err(e)) => self.status = Some(e),
            analytics::Message::Notice(open) => self.analytics_notice = open,
            analytics::Message::Allow(on) => {
                self.analytics_notice = false;
                state.busy = true;
                return analytics::allow(on).map(Message::Analytics);
            }
            analytics::Message::Install => {
                state.busy = true;
                return analytics::install().map(Message::Analytics);
            }
            analytics::Message::Done(Ok(found)) => *state = found,
            analytics::Message::Done(Err(problem)) => {
                let text = match problem {
                    analytics::Problem::Declined => t("native.analytics.declined"),
                    analytics::Problem::Failed(e) => tf("native.analytics.failed", &[("error", &e)]),
                };
                let recheck = analytics::check().map(|m| match m {
                    analytics::Message::Checked(Ok(found)) => Message::Analytics(analytics::Message::Done(Ok(found))),
                    other => Message::Analytics(other),
                });
                return Task::batch([self.toast(text, Tone::Problem, None), recheck]);
            }
        }
        Task::none()
    }

    fn update_page(&mut self, message: pages::Message) -> Task<Message> {
        let mut cx = Cx::new(&self.shared);
        let task = self.pages.update(message, &mut cx).map(Message::Page);
        let actions = cx.actions;
        Task::batch([task, self.apply(actions)])
    }

    fn handle(&mut self, event: Event) -> Task<Message> {
        match &event {
            Event::RequestStarted { rid, label, url } => {
                let time = chrono::Local::now().format("%H:%M:%S").to_string();
                self.shared.requests.push(Request { rid: rid.clone(), label: label.clone(), url: url.clone(), time, ok: None });
                let finished = self.shared.requests.iter().filter(|r| r.ok.is_some()).count();
                if finished > KEPT_REQUESTS {
                    if let Some(i) = self.shared.requests.iter().position(|r| r.ok.is_some()) {
                        self.shared.requests.remove(i);
                    }
                }
            }
            Event::RequestFinished { rid, ok } => {
                if let Some(r) = self.shared.requests.iter_mut().find(|r| &r.rid == rid) {
                    r.ok = Some(*ok);
                }
            }
            Event::DeepLink(url) => crate::log::info("app", format!("deep link: {url}")),
            Event::Tray(TrayAction::Open) | Event::Show => return self.show(),
            Event::Tray(TrayAction::Quit) | Event::Quit => return self.quit(),
            Event::RemindersActive(on) => {
                self.reminders = *on;
                self.apply_tray();
            }
            Event::SettingsSaved { generation, result } => match result {
                Ok(map) if *generation == self.generation => self.shared.settings = Settings { raw: map.clone() },
                Ok(_) => {}
                Err(e) => self.status = Some(e.clone()),
            },
            Event::ImagesReady => {
                crate::ui::images::woken();
                return Task::none();
            }
            Event::Js { .. } | Event::FileHovered(_) | Event::FileDropped(_) | Event::FilesHoveredLeft | Event::Key { .. } => {}
        }
        let mut cx = Cx::new(&self.shared);
        let task = self.pages.event(&event, &mut cx).map(Message::Page);
        let actions = cx.actions;
        Task::batch([task, self.apply(actions)])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let quiet = matches!(message, Message::Frame | Message::Tick);
        let task = self.update_inner(message);
        if quiet {
            return task;
        }
        Task::batch([task, crate::ui::widgets::restore_scroll()])
    }

    fn update_inner(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Wake => {
                let tasks: Vec<_> = host::drain().into_iter().map(|e| self.handle(e)).collect();
                Task::batch(tasks)
            }
            Message::Page(m) => {
                self.menu = None;
                self.update_page(m)
            }
            Message::Nav(p) => {
                let counted = self.count_visit(p);
                Task::batch([counted, self.navigate(p)])
            }
            Message::NotificationsShortcut => {
                self.pages.open_tab(Page::Settings, "notifications");
                self.navigate(Page::Settings)
            }
            Message::ToggleRail => {
                let mut s = self.shared.settings.clone();
                let narrow = self.rail_narrow();
                s.set_pref("sidebar_collapsed", serde_json::json!(!narrow));
                self.save(s)
            }
            Message::Docs => self.apply(vec![Action::OpenUrl(DOCS_URL.to_string())]),
            Message::RailLanguage(c) => {
                let mut s = self.shared.settings.clone();
                s.set("locale", serde_json::json!(c.key));
                self.save(s)
            }
            Message::WindowOpened(id) => {
                host::set_ready();
                let mut tasks = vec![window::run(id, native_handle).map(Message::WindowHandle), self.navigate(self.page)];
                if !std::mem::replace(&mut self.startup_link_asked, true) {
                    tasks.push(startup_link().map(Message::StartupLink));
                    tasks.push(core::after(Duration::from_millis(900)).map(|_| Message::Hints));
                    if analytics::SUPPORTED {
                        tasks.push(analytics::check().map(Message::Analytics));
                    }
                }
                if self.shared.renderer.is_none() {
                    tasks.push(iced::system::information().map(Message::Info));
                }
                if let Some(delay) = tray_after() {
                    tasks.push(core::after(delay).map(move |_| Message::CloseRequested(id)));
                }
                Task::batch(tasks)
            }
            Message::WindowHandle(h) => {
                host::set_parent(h);
                Task::none()
            }
            Message::Trim => {
                if self.collapsed && self.window.is_none() {
                    trim_memory();
                }
                Task::none()
            }
            Message::CloseRequested(id) => {
                if self.shared.settings.close_to_tray() && crate::tray::exists() {
                    host::set_parent(0);
                    self.collapse_to_tray(id)
                } else {
                    self.quit()
                }
            }
            Message::WindowClosed(id) => {
                if self.window == Some(id) {
                    self.window = None;
                    return self.leave_page();
                }
                if self.collapsed {
                    return core::after(Duration::from_millis(1500)).map(|_| Message::Trim);
                }
                Task::none()
            }
            Message::Frame => {
                if std::mem::replace(&mut self.first_frame, true) {
                    return Task::none();
                }
                crate::gpu::first_frame();
                match (shot_path(), self.window) {
                    (Some(_), Some(id)) => core::after(shot_delay()).then(move |_| window::screenshot(id)).map(Message::Shot),
                    _ => Task::none(),
                }
            }
            Message::Shot(shot) => {
                let path = shot_path().unwrap_or_default();
                core::blocking("screenshot", move || save_png(&path, &shot)).map(|r| {
                    if let Ok(Err(e)) | Err(e) = r {
                        crate::log::error("app", format!("screenshot: {e}"));
                    }
                    Message::Shut
                })
            }
            Message::Shut => self.quit(),
            Message::Hints => self.discoverability_hint(),
            Message::DismissQuickOpen => {
                let mut s = self.shared.settings.clone();
                s.set_pref(QUICK_OPEN_CARD, serde_json::json!("dismissed"));
                self.save(s)
            }
            Message::TimesOpen(open) => {
                self.times = open.then(clock::Times::new);
                Task::none()
            }
            Message::Times(m) => match self.times.as_mut().and_then(|times| clock::update(times, m)) {
                Some((copied, said)) => Task::batch([iced::clipboard::write(copied), self.toast(said, Tone::Success, None)]),
                None => Task::none(),
            },
            Message::StartupLink(result) => match result {
                Ok(Some(url)) => self.handle(Event::DeepLink(url)),
                Ok(None) => Task::none(),
                Err(e) => {
                    crate::log::warn("app", format!("could not read the launch link: {e}"));
                    Task::none()
                }
            },
            Message::Info(info) => {
                self.shared.renderer = Some(crate::gpu::reported(&info.graphics_adapter, &info.graphics_backend));
                Task::none()
            }
            Message::Loaded(result) => match result {
                Ok(loaded) => {
                    self.shared.installs = loaded.installs;
                    if self.generation == 0 {
                        let old = std::mem::replace(&mut self.shared.settings, loaded.settings);
                        return self.settings_changed(&old);
                    }
                    Task::none()
                }
                Err(e) => {
                    self.status = Some(e);
                    Task::none()
                }
            },
            Message::Metadata(result) => match result {
                Ok(m) => {
                    self.shared.metadata = Some(m);
                    Task::batch([self.start_updates(), self.ask_analytics()])
                }
                Err(e) => {
                    self.status = Some(e);
                    Task::none()
                }
            },
            Message::Update(m) => self.run_update(m),
            Message::Analytics(m) => self.run_analytics(m),
            Message::AnalyticsSettings => {
                self.pages.open_tab(Page::Settings, "general");
                self.navigate(Page::Settings)
            }
            Message::EventsApplied(result) => {
                if let Err(e) = result {
                    self.status = Some(e);
                }
                Task::none()
            }
            Message::DismissStatus => {
                self.status = None;
                Task::none()
            }
            Message::Window(event) => {
                let mut cx = Cx::new(&self.shared);
                let task = self.pages.event_for(self.page, &event, &mut cx).map(Message::Page);
                let actions = cx.actions;
                Task::batch([task, self.apply(actions)])
            }
            Message::Escape => {
                if self.update.phase.is_some() {
                    return Task::none();
                }
                if self.update.ask.is_some() {
                    return self.run_update(update::Message::Cancel);
                }
                if self.menu.take().is_some() || self.palette.take().is_some() || self.times.take().is_some() {
                    return Task::none();
                }
                if self.confirm.is_some() {
                    return self.update(Message::ConfirmNo);
                }
                if std::mem::take(&mut self.request_log) {
                    return Task::none();
                }
                self.key_to_page(keyboard::Key::Named(keyboard::key::Named::Escape), keyboard::Modifiers::empty())
            }
            Message::Key(key, modifiers) => {
                let hide_beta = self.shared.settings.flag("hide_beta_features", false);
                if let Some(p) = self.palette.as_mut() {
                    return match key {
                        keyboard::Key::Named(keyboard::key::Named::ArrowDown) => p.step(1, hide_beta),
                        keyboard::Key::Named(keyboard::key::Named::ArrowUp) => p.step(-1, hide_beta),
                        _ => Task::none(),
                    };
                }
                if self.confirm.is_some() || self.menu.is_some() || self.request_log || self.analytics_notice || self.times.is_some() || self.update.ask.is_some() || self.update.phase.is_some() {
                    return Task::none();
                }
                self.key_to_page(key, modifiers)
            }
            Message::PaletteToggle => {
                if self.palette.take().is_some() || self.window.is_none() || self.update.phase.is_some() {
                    return Task::none();
                }
                self.menu = None;
                self.palette = Some(Palette::default());
                palette::focus()
            }
            Message::PaletteInput(q) => {
                if let Some(p) = self.palette.as_mut() {
                    p.set_query(q);
                }
                Task::none()
            }
            Message::PaletteOpen(i) => {
                let hide_beta = self.shared.settings.flag("hide_beta_features", false);
                let Some(pick) = self.palette.take().and_then(|p| p.results(hide_beta).into_iter().nth(i)) else { return Task::none() };
                match pick.target {
                    palette::Target::Url(url) => self.apply(vec![Action::OpenUrl(url.to_string())]),
                    palette::Target::Page(page, tab) => {
                        if let Some(tab) = tab {
                            self.pages.open_tab(page, &tab);
                        }
                        self.navigate(page)
                    }
                }
            }
            Message::Tick => {
                self.clock = server_time();
                Task::none()
            }
            Message::ToastExpired(id) | Message::ToastClosed(id) => {
                self.toasts.retain(|t| t.id != id);
                Task::none()
            }
            Message::ToastPress(id) => {
                let pressed = self.toasts.iter().position(|t| t.id == id).and_then(|i| self.toasts.remove(i).button);
                match pressed {
                    Some((_, _, m)) => self.update(m),
                    None => Task::none(),
                }
            }
            Message::MenuPick(i) => {
                let picked = self.menu.take().and_then(|(_, mut items)| (i < items.len()).then(|| items.swap_remove(i))).and_then(|item| item.message);
                match picked {
                    Some(m) => self.update_page(m),
                    None => Task::none(),
                }
            }
            Message::CloseMenu => {
                self.menu = None;
                Task::none()
            }
            Message::ConfirmYes => match self.confirm.take() {
                Some(c) => self.update_page(c.on_confirm),
                None => Task::none(),
            },
            Message::ConfirmNo => match self.confirm.take().and_then(|c| c.on_cancel) {
                Some(m) => self.update_page(m),
                None => Task::none(),
            },
            Message::ConfirmExtra => match self.confirm.take().and_then(|c| c.extra) {
                Some((_, m)) => self.update_page(m),
                None => Task::none(),
            },
            Message::RequestLog(open) => {
                self.request_log = open;
                Task::none()
            }
            Message::CopyLog => {
                let text = self.shared.requests.iter().map(|r| format!("[{}] {} {}", r.time, r.label, r.url)).collect::<Vec<_>>().join("\n");
                Task::batch([iced::clipboard::write(text), self.toast(t("app.entire_request_log_copied_to_clipboard"), Tone::Success, None)])
            }
            Message::CopyUrl(url) => Task::batch([iced::clipboard::write(url), self.toast(t("app.url_copied_to_clipboard"), Tone::Success, None)]),
        }
    }

    fn key_to_page(&mut self, key: keyboard::Key, modifiers: keyboard::Modifiers) -> Task<Message> {
        if self.window.is_none() {
            return Task::none();
        }
        self.update(Message::Window(Event::Key { key, modifiers, typing: crate::ui::pointer::typing() }))
    }

    fn rail_narrow(&self) -> bool {
        self.shared.settings.pref("sidebar_collapsed").and_then(serde_json::Value::as_bool).unwrap_or(false)
    }

    fn view(&self, _id: window::Id) -> Element<'_, Message> {
        let content = self.pages.view(self.page, &self.shared).map(Message::Page);
        let mut main = column![].width(Length::Fill).height(Length::Fill);
        if let Some(s) = &self.status {
            main = main.push(status_line(s.clone()));
        }
        main = main.push(container(content).width(Length::Fill).height(Length::Fill));
        if let Some(strip) = network_strip(&self.shared) {
            main = main.push(strip);
        }
        let line = container(Space::new()).width(1).height(Length::Fill).style(|_| container::Style { background: Some(Background::Color(HAIRLINE)), ..Default::default() });
        let mut base: Element<'_, Message> = container(row![self.rail(), line, main])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(Background::Color(PAGE)), text_color: Some(INK), ..Default::default() })
            .into();

        if self.request_log {
            base = modal(base, self.request_log_card(), Message::RequestLog(false));
        }
        if let Some(times) = &self.times {
            let tall = (crate::ui::pointer::last().1.height - 160.0).max(320.0);
            let content = container(scroll(container(clock::view(times).map(Message::Times)).padding(iced::Padding::ZERO.right(S3))).height(Length::Shrink)).max_height(tall);
            let card = dialog(t("app.global_times"), Some(Icon::Globe), content, vec![], Message::TimesOpen(false), 920.0);
            base = modal(base, card, Message::TimesOpen(false));
        }
        if let Some(c) = &self.confirm {
            let extra = c.extra.as_ref().map(|(caption, _)| (caption.clone(), Message::ConfirmExtra));
            base = ask_dialog(base, c.title.clone(), c.body.clone(), &c.items, c.confirm.clone(), c.danger, extra, Message::ConfirmYes, Message::ConfirmNo);
        }
        if self.analytics_notice {
            // A backdrop click keeps it open: the only ways out are Opt in and No thanks.
            base = modal(base, analytics::notice(self.shared.analytics).map(Message::Analytics), Message::Analytics(analytics::Message::Notice(true)));
        }
        if let Some(p) = &self.palette {
            let hide_beta = self.shared.settings.flag("hide_beta_features", false);
            base = modal(base, p.view(hide_beta, Message::PaletteInput, Message::PaletteOpen), Message::PaletteToggle);
        }
        if let Some((at, items)) = &self.menu {
            let entries = items.iter().enumerate().map(|(i, it)| MenuEntry { label: it.label.clone(), icon: it.icon, danger: it.danger, on_press: it.message.as_ref().map(|_| Message::MenuPick(i)), separator: it.separator }).collect();
            let size = crate::ui::pointer::last().1;
            let separators = items.iter().filter(|it| it.separator).count();
            let height = menu_height(separators, items.len() - separators);
            let x = at.x.min(size.width - 228.0).max(0.0);
            let y = if at.y + height > size.height { (at.y - height).max(0.0) } else { at.y };
            let catcher = mouse_area(Space::new().width(Length::Fill).height(Length::Fill)).on_press(Message::CloseMenu).on_right_press(Message::CloseMenu);
            base = stack![base, opaque(catcher), at_point(menu_card(entries), x, y)].into();
        }
        if let (Some(ask), Some(offer)) = (&self.update.ask, &self.update.offer) {
            let (yes, no) = (Message::Update(update::Message::Confirm), Message::Update(update::Message::Cancel));
            base = match ask {
                update::Ask::Install => confirm_dialog(base, t("app.install_update"), tf("app.download_and_install_v_version_now_the_a_2231eb", &[("version", offer.version())]), t("app.update_now"), false, yes, no),
                update::Ask::Failed(e) => confirm_dialog(base, t("app.failed_to_start_self_update"), e.clone(), t("app.open_release"), false, yes, no),
            };
        }
        if !self.toasts.is_empty() {
            let cards = self.toasts.iter().map(|toast| {
                let tone = match toast.tone {
                    Tone::Info => ToastTone::Info,
                    Tone::Success => ToastTone::Success,
                    Tone::Problem => ToastTone::Problem,
                };
                let button = toast.button.as_ref().map(|(caption, glyph, _)| (caption.clone(), *glyph, Message::ToastPress(toast.id)));
                toast_card(toast.text.clone(), tone, button, Message::ToastClosed(toast.id))
            });
            let col = Column::with_children(cards).spacing(S2).align_x(Alignment::End);
            base = stack![base, container(col).padding(S4).align_right(Length::Fill).align_bottom(Length::Fill)].into();
        }
        if let Some(phase) = self.update.phase {
            base = stack![base, update_overlay(phase)].into();
        }
        crate::ui::pointer::track(base)
    }

    fn request_log_card(&self) -> Element<'_, Message> {
        let body: Element<'_, Message> = if self.shared.requests.is_empty() {
            muted(t("app.no_requests_made_yet")).into()
        } else {
            let rows = self.shared.requests.iter().rev().map(|r| {
                let (glyph, color, tip_id) = match r.ok {
                    None => (Icon::RotateLeft, MUTED, "common.active"),
                    Some(true) => (Icon::Check, SUCCESS, "common.done"),
                    Some(false) => (Icon::Close, DANGER_INK, "app.failed"),
                };
                let url = iced::widget::button(label(r.url.clone()))
                    .padding(0)
                    .on_press(Message::CopyUrl(r.url.clone()))
                    .style(|_, _| iced::widget::button::Style { background: None, text_color: MUTED, ..Default::default() });
                let mut line = column![row![label(format!("[{}]", r.time)), tip(icon(glyph, 14.0, color), t(tip_id)), body(r.label.clone())].spacing(S2).align_y(Alignment::Center)].spacing(2);
                if r.label != r.url {
                    line = line.push(tip(url, t("app.click_to_copy_url")));
                }
                line.into()
            });
            scroll(Column::with_children(rows).spacing(S3)).height(Length::Fixed(420.0)).into()
        };
        let actions = vec![button(Kind::Secondary, Some(Icon::Copy), t("app.copy_entire_log"), Some(Message::CopyLog))];
        dialog(t("app.external_request_log"), Some(Icon::List), body, actions, Message::RequestLog(false), 720.0)
    }

    fn rail(&self) -> Element<'_, Message> {
        let narrow = self.rail_narrow();
        let hide_beta = self.shared.settings.flag("hide_beta_features", false);
        let item = |p: Page, glyph: Icon, id: &str, beta: bool, tone: NavTone| nav_item(glyph, t(id), self.page == p, narrow, beta, tone, Message::Nav(p));

        let mut header = row![icon_button(Icon::Bars, t("app.collapse_sidebar"), Some(Message::ToggleRail))].spacing(S2).align_y(Alignment::Center);
        if !narrow {
            let sub: Element<'_, Message> = match &self.shared.metadata {
                Some(m) => {
                    let clean = if update::is_prerelease(&m.version) { &m.version[..m.version.len() - 1] } else { m.version.as_str() };
                    let mut r = row![label(format!("v{clean}"))].spacing(S2).align_y(Alignment::Center);
                    if update::is_beta(&m.version) {
                        r = r.push(beta_pill());
                    }
                    let idle = !self.update.checking() && self.update.phase.is_none();
                    r.push(icon_button(Icon::RotateLeft, t("app.check_for_updates"), idle.then_some(Message::Update(update::Message::Check { manual: true })))).into()
                }
                None => label(t("native.desktop_app")).into(),
            };
            header = header.push(column![text(self.name.clone(), FS_BODY, INK, iced::font::Weight::Bold), sub]);
        }

        let mut nav = column![
            item(Page::Home, Icon::House, "nav.home", false, NavTone::Normal),
            item(Page::ModManager, Icon::Cubes, "nav.mod_manager", false, NavTone::Normal),
            item(Page::ModderTools, Icon::Toolbox, "nav.modder_tools", false, NavTone::Normal),
            item(Page::GameExplorer, Icon::FolderTree, "nav.game_explorer", false, NavTone::Normal),
            item(Page::GemsAndBuilds, Icon::Gem, "nav.gems_and_builds", false, NavTone::Normal),
            item(Page::Calculators, Icon::Calculator, "nav.calculators", false, NavTone::Normal),
        ]
        .spacing(S1);
        if !hide_beta {
            nav = nav.push(item(Page::Codexes, Icon::Paw, "nav.codexes", true, NavTone::Normal));
        }

        let active = self.shared.requests.iter().any(|r| r.ok.is_none());
        let shortcuts: Vec<Element<'_, Message>> = vec![
            icon_button(Icon::Bell, t("settings.notifications"), Some(Message::NotificationsShortcut)),
            icon_button(Icon::Gear, t("nav.settings"), Some(Message::Nav(Page::Settings))),
            icon_button(Icon::Book, t("nav.documentation"), Some(Message::Docs)),
            icon_button(Icon::Comment, t("nav.feedback"), Some(Message::Nav(Page::Feedback))),
            tip(
                iced::widget::button(container(themed_icon(Icon::Wifi, 18.0, move |theme| if active { accent(theme) } else { MUTED })).center(Length::Fill))
                    .width(CONTROL_HEIGHT)
                    .height(CONTROL_HEIGHT)
                    .padding(0)
                    .on_press(Message::RequestLog(true))
                    .style(|theme, status| {
                        let hot = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
                        iced::widget::button::Style { background: hot.then_some(Background::Color(alpha(RAISED, 0.6))), border: border(if hot { accent(theme) } else { iced::Color::TRANSPARENT }, RADIUS_CONTROL), ..Default::default() }
                    }),
                t("app.external_request_log"),
            ),
        ];
        let shortcuts: Element<'_, Message> = if narrow {
            Column::with_children(shortcuts).spacing(S1).align_x(Alignment::Center).width(Length::Fill).into()
        } else {
            iced::widget::Row::with_children(shortcuts).spacing(S1).into()
        };
        let mut footer = column![item(Page::Account, Icon::User, "nav.account", false, NavTone::Normal), shortcuts, item(Page::About, Icon::Heart, "nav.donate", false, NavTone::Donate)].spacing(S2);
        if !narrow {
            let langs: Vec<Choice> = i18n::languages().iter().map(|l| Choice { key: l.code.to_string(), text: format!("{} ({}%)", l.name, l.percent) }).collect();
            let current = langs.iter().find(|c| c.key == self.shared.language).cloned();
            footer = footer.push(column![micro(t("app.language"), MUTED), select_width(langs, current, Length::Fill, Message::RailLanguage)].spacing(S1));
            let clock = column![micro(t("app.server_time"), MUTED), label(self.clock.0.clone()), text(self.clock.1.clone(), FS_HEADING, INK, iced::font::Weight::Bold), label(t("app.click_for_time_zones_and_converter"))].spacing(2);
            let clock = iced::widget::button(clock).width(Length::Fill).padding([S2, S3]).on_press(Message::TimesOpen(true)).style(|theme, status| {
                let hot = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
                iced::widget::button::Style { background: Some(Background::Color(PANEL)), text_color: INK, border: border(if hot { accent(theme) } else { HAIRLINE }, RADIUS_SURFACE), ..Default::default() }
            });
            footer = footer.push(clock);
            if self.shared.settings.pref(QUICK_OPEN_CARD).and_then(serde_json::Value::as_str) != Some("dismissed") {
                footer = footer.push(quick_open_card());
            }
        }
        if self.shared.analytics.on() {
            footer = footer.push(analytics_line(narrow));
        }
        if let Some(offer) = &self.update.offer {
            footer = footer.push(update_button(offer.version(), narrow, self.update.phase.is_none()));
        }

        let width = if narrow { RAIL_NARROW } else { RAIL_WIDE };
        container(column![header, scroll(nav), footer].spacing(S4))
            .width(width)
            .height(Length::Fill)
            .padding(S3)
            .style(|_| container::Style { background: Some(Background::Color(PANEL)), ..Default::default() })
            .into()
    }
}

/// The rail's Quick Open tip: opens the command palette, and its cross hides it for good.
fn quick_open_card<'a>() -> Element<'a, Message> {
    let top = row![micro(t("app.quick_open"), MUTED), Space::new().width(Length::Fill), badge("Ctrl+K".into(), PillTone::Neutral), icon_button(Icon::Close, t("native.dismiss"), Some(Message::DismissQuickOpen))].spacing(S1).align_y(Alignment::Center);
    let content = column![top, body(t("app.jump_to_any_tool")).font(theme::weight(iced::font::Weight::Semibold)), label(t("app.search_tools_switch_views_and_jump_into_ccb569"))].spacing(2);
    iced::widget::button(content).width(Length::Fill).padding([S2, S3]).on_press(Message::PaletteToggle).style(|theme, status| {
        let hot = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
        iced::widget::button::Style { background: Some(Background::Color(PANEL)), text_color: INK, border: border(if hot { accent(theme) } else { HAIRLINE }, RADIUS_SURFACE), ..Default::default() }
    })
    .into()
}

/// Stays in the rail for as long as Trove data is being recorded; opens the setting that stops it.
fn analytics_line<'a>(narrow: bool) -> Element<'a, Message> {
    let mut content = row![icon(Icon::Info, 16.0, MUTED)].spacing(S2).align_y(Alignment::Center);
    if !narrow {
        content = content.push(label(t("native.analytics.on")).width(Length::Fill));
    }
    let line = iced::widget::button(container(content).center_x(Length::Fill)).width(Length::Fill).padding([S1, S3]).on_press(Message::AnalyticsSettings).style(|theme, status| {
        let hot = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
        iced::widget::button::Style { background: None, text_color: MUTED, border: border(if hot { accent(theme) } else { iced::Color::TRANSPARENT }, RADIUS_CONTROL), ..Default::default() }
    });
    tip(line, t("native.analytics.what"))
}

/// The rail's call to update, in warning ink as the web's pulsing button, without the pulse.
fn update_button<'a>(version: &str, narrow: bool, enabled: bool) -> Element<'a, Message> {
    let mut content = row![container(icon(Icon::Download, 18.0, WARNING)).center_x(24).center_y(24)].spacing(S3).align_y(Alignment::Center);
    if !narrow {
        content = content.push(text(tf("app.update_v_version", &[("version", version)]), FS_BODY, WARNING, iced::font::Weight::Semibold).width(Length::Fill));
    }
    let b = iced::widget::button(content)
        .width(Length::Fill)
        .padding([10, 11])
        .on_press_maybe(enabled.then_some(Message::Update(update::Message::Press)))
        .style(|_, status| {
            let hot = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
            iced::widget::button::Style {
                background: Some(Background::Color(alpha(WARNING, if hot { 0.22 } else { 0.12 }))),
                text_color: WARNING,
                border: border(if hot { WARNING } else { alpha(WARNING, 0.35) }, RADIUS_SURFACE),
                ..Default::default()
            }
        });
    tip(b, t("app.a_new_version_is_available_click_to_upda_1d6574"))
}

/// Covers the window while core downloads and starts the installer; nothing on it can be pressed.
fn update_overlay<'a>(phase: update::Phase) -> Element<'a, Message> {
    let (title_id, body_id) = match phase {
        update::Phase::Downloading => ("app.updating_better_trove_tools", "app.downloading_the_installer_and_preparing_6c20a2"),
        update::Phase::Installing => ("app.installing_update", "app.closing_the_app_window_and_starting_the_e43133"),
    };
    let card = container(column![themed_icon(Icon::Download, 36.0, accent), heading(t(title_id)), body(t(body_id)).color(MUTED).align_x(Alignment::Center)].spacing(S4).align_x(Alignment::Center))
        .padding(S5)
        .max_width(520)
        .style(|theme| container::Style { background: Some(Background::Color(PANEL)), border: border(alpha(accent(theme), 0.28), RADIUS_SURFACE), shadow: MODAL, text_color: Some(INK), ..Default::default() });
    opaque(iced::widget::center(card).style(|_| container::Style { background: Some(Background::Color(iced::Color::from_rgba(0.0, 0.0, 0.0, 0.7))), ..Default::default() }))
}

/// The `btt://` link this copy was launched with; later links arrive as `Event::DeepLink`.
fn startup_link() -> Task<Result<Option<String>, String>> {
    core::call("get_startup_url", vec![]).map(|r| r.map(|v| v.as_str().filter(|s| !s.is_empty()).map(String::from)))
}

fn at_point<'a>(content: Element<'a, Message>, x: f32, y: f32) -> Element<'a, Message> {
    at(content, x, y)
}

/// Trove's server clock: UTC-11, as the web rail shows it. Day and month names are English:
/// the web takes them from the browser's `Intl`, not from its locale files.
fn server_time() -> (String, String) {
    clock::trove_now()
}

/// One `()` at the top of every second, from a plain thread that stops with the subscription.
fn seconds() -> impl iced::futures::Stream<Item = ()> {
    iced::stream::channel(1, async |tx: iced::futures::channel::mpsc::Sender<()>| {
        let _ = std::thread::Builder::new().name("clock".into()).spawn(move || loop {
            let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0);
            std::thread::sleep(Duration::from_nanos(1_000_000_000 - nanos as u64 + 2_000_000));
            if tx.is_closed() {
                break;
            }
            let _ = tx.clone().try_send(());
        });
        std::future::pending::<()>().await;
    })
}

/// File drops and key presses for the current page, Escape to close whatever floats, and
/// Ctrl+K for the command palette even while a field has focus, as on the web.
fn window_event(event: iced::Event, status: iced::event::Status, _id: window::Id) -> Option<Message> {
    match event {
        iced::Event::Window(window::Event::FileHovered(p)) => Some(Message::Window(Event::FileHovered(p))),
        iced::Event::Window(window::Event::FileDropped(p)) => Some(Message::Window(Event::FileDropped(p))),
        iced::Event::Window(window::Event::FilesHoveredLeft) => Some(Message::Window(Event::FilesHoveredLeft)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => Some(Message::Escape),
        iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, physical_key, .. }) => {
            if modifiers.command() && key.to_latin(physical_key) == Some('k') {
                return Some(Message::PaletteToggle);
            }
            (status == iced::event::Status::Ignored).then_some(Message::Key(key, modifiers))
        }
        _ => None,
    }
}

/// Hands the pages the closed window no longer touches back to the system.
fn trim_memory() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Debug builds close to the tray this long after the window opens: `BTT_NATIVE_TRAY_AFTER` in ms.
fn tray_after() -> Option<Duration> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("BTT_NATIVE_TRAY_AFTER").ok().and_then(|v| v.parse().ok()).map(Duration::from_millis)
}

/// Debug builds can open on a page and tab: `BTT_NATIVE_PAGE=settings:notifications`.
fn start_page() -> (Page, Option<String>) {
    if !cfg!(debug_assertions) {
        return (Page::Home, None);
    }
    let raw = std::env::var("BTT_NATIVE_PAGE").unwrap_or_default();
    let (page, tab) = match raw.split_once(':') {
        Some((p, tab)) => (p, Some(tab.to_string())),
        None => (raw.as_str(), None),
    };
    match Page::from_key(page) {
        Some(p) => (p, tab),
        None => (Page::Home, None),
    }
}

/// Debug builds save one screenshot here after the first frame, then quit: `BTT_NATIVE_SHOT=<file.png>`.
fn shot_path() -> Option<String> {
    if !cfg!(debug_assertions) {
        return None;
    }
    std::env::var("BTT_NATIVE_SHOT").ok().filter(|p| !p.is_empty())
}

/// How long to let pages load before the screenshot: `BTT_NATIVE_SHOT_DELAY` in ms, default 1500.
fn shot_delay() -> Duration {
    Duration::from_millis(std::env::var("BTT_NATIVE_SHOT_DELAY").ok().and_then(|v| v.parse().ok()).unwrap_or(1500))
}

fn save_png(path: &str, shot: &window::Screenshot) -> Result<(), String> {
    let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&shot.rgba).map_err(|e| e.to_string())?;
    crate::log::info("app", format!("screenshot saved to {path}"));
    Ok(())
}

fn status_line<'a>(text_value: String) -> Element<'a, Message> {
    container(row![danger_text(text_value).width(Length::Fill), icon_button(Icon::Close, t("native.dismiss"), Some(Message::DismissStatus))].spacing(S3).align_y(Alignment::Center))
        .padding([S1, S3])
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(Background::Color(alpha(DANGER, 0.12))), border: border(alpha(DANGER, 0.35), 0.0), ..Default::default() })
        .into()
}

/// External requests in flight, so the network is never used out of sight.
fn network_strip(shared: &Shared) -> Option<Element<'_, Message>> {
    let active: Vec<&Request> = shared.requests.iter().filter(|r| r.ok.is_none()).collect();
    if active.is_empty() {
        return None;
    }
    let names = active.iter().map(|r| r.label.as_str()).collect::<Vec<_>>().join(", ");
    Some(
        mouse_area(
            container(row![label(tn("native.network_active", active.len() as i64, &[])).color(INK), label(names).width(Length::Fill)].spacing(S3))
                .padding([S1, S3])
                .width(Length::Fill)
                .style(|_| container::Style { background: Some(Background::Color(PANEL)), border: border(HAIRLINE, 0.0), ..Default::default() }),
        )
        .on_press(Message::RequestLog(true))
        .into(),
    )
}

/// The window's native handle on Windows, for parenting file dialogs. 0 elsewhere.
fn native_handle(w: &dyn iced::window::Window) -> isize {
    #[cfg(windows)]
    {
        use raw_window_handle::RawWindowHandle;
        if let Ok(RawWindowHandle::Win32(h)) = w.window_handle().map(|h| h.as_raw()) {
            return h.hwnd.get();
        }
    }
    let _ = w;
    0
}
