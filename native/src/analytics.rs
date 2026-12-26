//! Game analytics: this Windows user's choice and the capture service that follows it
//! (`capture/`). Nothing is recorded for a user until they opt in on the notice.

use iced::widget::{button as ibutton, column, container, row, text, Column, Space};
use iced::{Alignment, Background, Length, Task};

use crate::core;
use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub const SUPPORTED: bool = cfg!(windows);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Service {
    #[default]
    Missing,
    Stopped,
    /// Installed from an older version of the app.
    Outdated,
    Running,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct State {
    /// `None` until the user has answered the notice.
    pub allowed: Option<bool>,
    pub service: Service,
    pub busy: bool,
}

impl State {
    /// Also while the service is stopped, since Windows starts it again.
    pub fn on(self) -> bool {
        self.allowed == Some(true) && self.service != Service::Missing
    }
}

impl Service {
    /// Opting in installs it, which Windows asks permission for.
    fn needs_install(self) -> bool {
        matches!(self, Service::Missing | Service::Outdated)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Checked(Result<State, String>),
    /// Show or close the notice.
    Notice(bool),
    Allow(bool),
    Install,
    Done(Result<State, Problem>),
}

#[derive(Debug, Clone)]
pub enum Problem {
    /// The Windows permission prompt was turned down.
    Declined,
    Failed(String),
}

pub fn check() -> Task<Message> {
    core::blocking("analytics", system::state).map(Message::Checked)
}

/// Stores the choice, and installs the service when recording needs it.
pub fn allow(on: bool) -> Task<Message> {
    run(move || {
        // The installer creates the opt-in folder, so install before recording the first yes.
        if on && system::state().service.needs_install() {
            system::install()?;
        }
        system::set_allowed(on)?;
        Ok(())
    })
}

pub fn install() -> Task<Message> {
    run(system::install)
}

fn run(work: impl FnOnce() -> Result<(), Problem> + Send + 'static) -> Task<Message> {
    core::blocking("analytics", move || work().map(|()| system::state())).map(|r| Message::Done(r.unwrap_or_else(|e| Err(Problem::Failed(e)))))
}

/// Asks to record: what is recorded, where it goes and how to stop it.
pub fn notice<'a>(state: State) -> El<'a, Message> {
    let permission = state.service.needs_install().then_some("native.analytics.permission");
    let points = permission.into_iter().chain(["native.analytics.stop"]);
    let points = Column::with_children(points.map(|id| muted(format!("\u{2022} {}", t(id))).into())).spacing(S2);

    // Small and off to the left, so it sits quietly away from the accent button.
    let decline = ibutton(text(t("native.analytics.decline")).size(FS_LABEL)).padding(0).on_press(Message::Allow(false)).style(|_, status| {
        let hot = matches!(status, iced::widget::button::Status::Hovered | iced::widget::button::Status::Pressed);
        iced::widget::button::Style { background: None, text_color: if hot { INK } else { MUTED }, ..Default::default() }
    });
    let footer = row![decline, Space::new().width(Length::Fill), button(Kind::Primary, None, t("native.analytics.opt_in"), Some(Message::Allow(true)))].align_y(Alignment::Center);

    let head = row![themed_icon(Icon::Info, 18.0, accent), heading(t("native.analytics.title"))].spacing(S2).align_y(Alignment::Center);
    let content = column![body(t("native.analytics.ask")), points].spacing(S3);
    container(column![head, content, footer].spacing(S4))
        .padding(S5)
        .max_width(560.0)
        .style(|_| container::Style { background: Some(Background::Color(PANEL)), border: border(HAIRLINE, RADIUS_SURFACE), shadow: MODAL, text_color: Some(INK), ..Default::default() })
        .into()
}

#[cfg(windows)]
mod system {
    use std::path::PathBuf;

    use btt_capture::win;

    use super::{Problem, Service, State};

    /// A scratch profile never changes the real user's choice or the installed service.
    fn scratch() -> bool {
        std::env::var_os(btt_core::paths::DATA_DIR_ENV_VAR).is_some_and(|v| !v.is_empty())
    }

    /// Debug builds show one state in a scratch profile: `BTT_NATIVE_ANALYTICS=running`.
    fn debug_state() -> State {
        let service = match std::env::var("BTT_NATIVE_ANALYTICS").unwrap_or_default().as_str() {
            _ if !cfg!(debug_assertions) => return State::default(),
            "off" => return State { allowed: Some(false), ..State::default() },
            "ask" => return State { service: Service::Running, ..State::default() },
            "missing" => Service::Missing,
            "stopped" => Service::Stopped,
            "outdated" => Service::Outdated,
            "running" => Service::Running,
            _ => return State::default(),
        };
        State { allowed: Some(true), service, busy: false }
    }

    fn bundled() -> std::io::Result<PathBuf> {
        Ok(std::env::current_exe()?.with_file_name(win::EXE))
    }

    pub fn state() -> State {
        if scratch() {
            return debug_state();
        }
        let service = match win::status() {
            win::Status::Missing => Service::Missing,
            win::Status::Stopped => Service::Stopped,
            win::Status::Running if bundled().is_ok_and(|b| b.is_file() && !win::is_current(&b)) => Service::Outdated,
            win::Status::Running => Service::Running,
        };
        State { allowed: win::choice(), service, busy: false }
    }

    pub fn set_allowed(on: bool) -> Result<(), Problem> {
        if scratch() {
            return Ok(());
        }
        win::set_allowed(on).map_err(|e| Problem::Failed(e.to_string()))
    }

    pub fn install() -> Result<(), Problem> {
        if scratch() {
            return Ok(());
        }
        bundled().and_then(|b| win::install_elevated(&b)).map_err(|e| match e.kind() {
            std::io::ErrorKind::PermissionDenied => Problem::Declined,
            _ => Problem::Failed(e.to_string()),
        })
    }
}

#[cfg(not(windows))]
mod system {
    use super::{Problem, State};

    pub fn state() -> State {
        State::default()
    }

    pub fn set_allowed(_: bool) -> Result<(), Problem> {
        Ok(())
    }

    pub fn install() -> Result<(), Problem> {
        Ok(())
    }
}
