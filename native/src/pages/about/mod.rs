//! About: version, renderer, system and the app licence, as in web/views/about.html.

use iced::widget::{column, container, row, Space};
use iced::{Alignment, Element, Length, Task};

mod api;

use super::{Cx, Shared};
use api::SystemInfo;
use crate::gpu::Renderer;
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

#[derive(Debug, Default)]
pub struct State {
    system: Option<Result<SystemInfo, String>>,
    license: Option<Result<String, String>>,
    copied: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    System(Result<SystemInfo, String>),
    License(Result<String, String>),
    CopyDebug,
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    state.copied = false;
    let mut tasks = Vec::new();
    if state.system.is_none() {
        tasks.push(api::system_info().map(Message::System));
    }
    if state.license.is_none() {
        tasks.push(api::app_license().map(Message::License));
    }
    Task::batch(tasks)
}

pub fn open_tab(_state: &mut State, _tab: &str) {}

#[cfg(test)]
pub fn accepts_tab(_tab: &str) -> bool {
    false
}

pub fn event(_state: &mut State, _event: &Event, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

fn renderer_text(r: Option<&Renderer>) -> String {
    match r {
        Some(Renderer::Gpu { adapter, backend }) => tf("native.renderer_gpu", &[("adapter", adapter), ("backend", backend)]),
        Some(Renderer::Software) => t("native.renderer_software"),
        None => t("native.renderer_pending"),
    }
}

fn system_text(s: &SystemInfo) -> String {
    format!("{} {} ({}) | {}", s.os, s.os_release, s.architecture, s.processor)
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::System(r) => state.system = Some(r),
        Message::License(r) => state.license = Some(r),
        Message::CopyDebug => {
            let shared = cx.shared;
            let (name, version) = shared.metadata.as_ref().map(|m| (m.name.clone(), m.version.clone())).unwrap_or_default();
            let mut text = format!("App Name: {name}\nApp Version: {version}\nRenderer: {}\nLanguage: {}", renderer_text(shared.renderer.as_ref()), shared.language);
            if let Some(Ok(s)) = &state.system {
                text.push_str(&format!("\nOS: {} {} ({})\nProcessor: {}", s.os, s.os_release, s.architecture, s.processor));
            }
            state.copied = true;
            cx.copy(text);
        }
    }
    Task::none()
}

fn fact<'a>(name: String, value: String) -> Element<'a, Message> {
    row![label(name).width(Length::Fixed(140.0)), body(value).width(Length::Fill)].spacing(S3).align_y(Alignment::Start).into()
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let meta = shared.metadata.clone().unwrap_or_default();
    let system = match &state.system {
        None => t("native.loading"),
        Some(Ok(s)) => system_text(s),
        Some(Err(e)) => e.clone(),
    };
    let header = column![
        title(meta.name.clone()),
        muted(tf("about.version_version", &[("version", &meta.version)])),
        muted(tf("about.created_by_name", &[("name", &meta.author)])),
    ]
    .spacing(S1);
    let facts = card(
        column![
            fact(t("native.renderer"), renderer_text(shared.renderer.as_ref())),
            fact(t("native.system"), system),
            row![
                Space::new().width(Length::Fill),
                button(Kind::Secondary, Some(Icon::Copy), if state.copied { t("about.copied_debug_info_to_clipboard") } else { t("about.copy_debug_info") }, Some(Message::CopyDebug)),
            ],
        ]
        .spacing(S3),
    );
    let license_text = match &state.license {
        None => t("about.loading_license"),
        Some(Ok(text)) => text.clone(),
        Some(Err(e)) => e.clone(),
    };
    let license = card(column![heading(t("about.app_license_mit")), container(text(license_text, FS_LABEL, MUTED, iced::font::Weight::Normal)).width(Length::Fill)].spacing(S3));
    let page = column![header, facts, license].spacing(SURFACE_GAP).max_width(980);
    scroll(container(page).padding(VIEW_PADDING).width(Length::Fill)).into()
}
