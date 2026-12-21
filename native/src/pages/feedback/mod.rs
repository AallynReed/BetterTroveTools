//! Feedback: the web app's feedback dialog (web/index.html, web/js/main.js) as a page.

mod api;

use std::path::PathBuf;
use std::time::Duration;

use iced::widget::{column, container, row, stack, text_editor, Row};
use iced::{Alignment, Background, Element, Length, Task};

use super::settings::Choice;
use super::{Cx, Shared};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::images::{self, Handle};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use api::{Attachment, Refusal};

const MAX_FILES: usize = 4;
const MAX_BYTES: u64 = 5 * 1024 * 1024;
const CATEGORIES: [&str; 3] = ["general", "bug", "feature"];

#[derive(Debug, Clone, PartialEq)]
enum Status {
    None,
    Sending,
    Sent,
    Problem(String),
}

pub struct State {
    category: String,
    message: text_editor::Content,
    contact: String,
    attachments: Vec<(Attachment, Handle)>,
    status: Status,
    hovering: bool,
}

impl Default for State {
    fn default() -> Self {
        State { category: CATEGORIES[0].into(), message: text_editor::Content::new(), contact: String::new(), attachments: Vec::new(), status: Status::None, hovering: false }
    }
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State").field("category", &self.category).field("attachments", &self.attachments.len()).field("status", &self.status).finish()
    }
}

/// One picked or dropped file, read and checked on a worker.
#[derive(Debug, Clone)]
pub enum Picked {
    Ready(Attachment, Handle),
    WrongType,
    TooBig(String),
}

#[derive(Debug, Clone)]
pub enum Message {
    Category(Choice),
    Edit(text_editor::Action),
    Contact(String),
    Browse,
    Picked(Result<Vec<Picked>, String>),
    Remove(usize),
    Submit,
    Sent(Result<(), Refusal>),
    Reset,
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    if state.status == Status::Sent {
        state.status = Status::None;
    }
    Task::none()
}

pub fn open_tab(_state: &mut State, _tab: &str) {}

#[cfg(test)]
pub fn accepts_tab(_tab: &str) -> bool {
    false
}

/// Images dropped on the window while this page is open become attachments.
pub fn event(state: &mut State, event: &Event, _cx: &mut Cx) -> Task<Message> {
    match event {
        Event::FileHovered(_) => state.hovering = true,
        Event::FilesHoveredLeft => state.hovering = false,
        Event::FileDropped(path) => {
            state.hovering = false;
            return read(vec![path.clone()]);
        }
        _ => {}
    }
    Task::none()
}

fn read(paths: Vec<PathBuf>) -> Task<Message> {
    crate::core::blocking("feedback-attachments", move || paths.into_iter().map(|p| check(&p)).collect()).map(Message::Picked)
}

fn check(path: &std::path::Path) -> Picked {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(content_type) = api::content_type(&name) else { return Picked::WrongType };
    if std::fs::metadata(path).map(|m| m.len()).unwrap_or(0) > MAX_BYTES {
        return Picked::TooBig(name);
    }
    match std::fs::read(path).map_err(|e| e.to_string()).and_then(|bytes| images::decode(&bytes).map(|h| (bytes, h))) {
        Ok((bytes, handle)) => Picked::Ready(Attachment { name, content_type, bytes: bytes.into() }, handle),
        Err(_) => Picked::WrongType,
    }
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Category(c) => state.category = c.key,
        Message::Edit(action) => state.message.perform(action),
        Message::Contact(c) => state.contact = c,
        Message::Browse => {
            let dialog = btt_core::Dialog::new(&t("feedback.attachments_add_title")).filter(&t("feedback.attachments_label"), &["png", "jpg", "jpeg", "webp", "gif"]);
            return crate::core::blocking("feedback-browse", move || crate::host::file_dialog(dialog).pick_files().unwrap_or_default()).then(|r| match r {
                Ok(paths) if !paths.is_empty() => read(paths),
                _ => Task::none(),
            });
        }
        Message::Picked(Ok(picked)) => {
            let (mut overflow, mut wrong, mut big) = (false, false, None);
            for p in picked {
                if state.attachments.len() >= MAX_FILES {
                    overflow = true;
                    break;
                }
                match p {
                    Picked::Ready(a, h) => state.attachments.push((a, h)),
                    Picked::WrongType => wrong = true,
                    Picked::TooBig(name) => big = big.or(Some(name)),
                }
            }
            state.status = if overflow {
                Status::Problem(t("feedback.error_attachments_too_many"))
            } else if wrong {
                Status::Problem(t("feedback.error_attachment_wrong_type"))
            } else if let Some(name) = big {
                Status::Problem(tf("feedback.error_attachment_too_large", &[("name", &name)]))
            } else {
                Status::None
            };
        }
        Message::Picked(Err(e)) => state.status = Status::Problem(e),
        Message::Remove(i) => {
            if i < state.attachments.len() {
                state.attachments.remove(i);
            }
        }
        Message::Submit => {
            let message = state.message.text().trim().to_string();
            let contact = state.contact.trim().to_string();
            let problem = match (message.chars().count(), contact.chars().count()) {
                (n, _) if n < 5 => Some("feedback.error_too_short"),
                (n, _) if n > 2000 => Some("feedback.error_too_long"),
                (_, c) if c > 200 => Some("feedback.error_contact_too_long"),
                _ => None,
            };
            if let Some(id) = problem {
                state.status = Status::Problem(t(id));
                return Task::none();
            }
            state.status = Status::Sending;
            let app_version = cx.shared.metadata.as_ref().map(|m| m.version.clone()).unwrap_or_default();
            let files: Vec<Attachment> = state.attachments.iter().map(|(a, _)| a.clone()).collect();
            return api::send(api::Report { category: state.category.clone(), message, contact, app_version }, &files).map(Message::Sent);
        }
        Message::Sent(Ok(())) => {
            state.status = Status::Sent;
            state.message = text_editor::Content::new();
            state.contact.clear();
            state.attachments.clear();
            cx.toast(t("feedback.success"));
            return crate::core::after(Duration::from_millis(1500)).map(|_| Message::Reset);
        }
        Message::Sent(Err(Refusal::RateLimited)) => state.status = Status::Problem(t("feedback.error_rate_limited")),
        Message::Sent(Err(Refusal::Other(detail))) => {
            let generic = t("feedback.error_generic");
            state.status = Status::Problem(if detail.trim().is_empty() { generic } else { format!("{generic}: {}", detail.trim()) });
        }
        Message::Reset => {
            if state.status == Status::Sent {
                state.status = Status::None;
            }
        }
    }
    Task::none()
}

pub fn view<'a>(state: &'a State, _shared: &'a Shared) -> Element<'a, Message> {
    let choices: Vec<Choice> = CATEGORIES.iter().map(|c| Choice { key: (*c).into(), text: t(&format!("feedback.category_{c}")) }).collect();
    let current = choices.iter().find(|c| c.key == state.category).cloned();
    let count = state.message.text().trim_end_matches('\n').chars().count();
    let sending = state.status == Status::Sending;

    let scope = container(column![body(t("feedback.scope_title")).font(weight(iced::font::Weight::Bold)), muted(t("feedback.scope_body"))].spacing(S1))
        .padding([S3, S4])
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(Background::Color(alpha(WARNING, 0.12))), border: border(alpha(WARNING, 0.35), RADIUS_CONTROL), ..Default::default() });

    let editor = text_editor(&state.message)
        .placeholder(t("feedback.message_placeholder"))
        .on_action(Message::Edit)
        .height(180)
        .padding(S3)
        .style(|theme, status| {
            let focused = matches!(status, text_editor::Status::Focused { .. });
            text_editor::Style { background: Background::Color(PAGE), border: border(if focused { accent(theme) } else { HAIRLINE }, RADIUS_CONTROL), placeholder: MUTED, value: INK, selection: alpha(accent(theme), 0.35) }
        });

    let thumbs = state.attachments.iter().enumerate().map(|(i, (_, handle))| {
        let pic = container(iced::widget::image(handle.clone()).width(72).height(72).content_fit(iced::ContentFit::Cover)).style(|_| container::Style { border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
        stack![pic, container(icon_button(Icon::Close, t("feedback.attachments_remove"), Some(Message::Remove(i)))).align_right(72)].into()
    });
    let add = button(Kind::Secondary, Some(Icon::Paperclip), t("feedback.attachments_add_title"), (state.attachments.len() < MAX_FILES && !sending).then_some(Message::Browse));
    let attachments = column![
        row![label(t("feedback.attachments_label")).width(Length::Fill), label(format!("{}/{}", state.attachments.len(), MAX_FILES))].align_y(Alignment::Center),
        Row::with_children(thumbs).spacing(S2).push(add).align_y(Alignment::Center).wrap(),
        muted(t("feedback.attachments_hint")),
    ]
    .spacing(S2);

    let status: Option<Element<'a, Message>> = match &state.status {
        Status::None => None,
        Status::Sending => Some(muted(t("feedback.sending")).into()),
        Status::Sent => Some(row![icon(Icon::CircleCheck, 16.0, SUCCESS), body(t("feedback.success"))].spacing(S2).align_y(Alignment::Center).into()),
        Status::Problem(p) => Some(note(p.clone(), true)),
    };

    let mut form = column![
        heading(t("feedback.title")),
        muted(t("feedback.intro")),
        scope,
        column![label(t("feedback.category_label")), select(choices, current, Message::Category)].spacing(S1),
        column![row![label(t("feedback.message_label")).width(Length::Fill), label(format!("{count}/2000"))], editor].spacing(S1),
        column![label(t("feedback.contact_label")), field(&t("feedback.contact_placeholder"), &state.contact, Some(Message::Contact)), muted(t("feedback.contact_hint"))].spacing(S1),
        attachments,
    ]
    .spacing(S4);
    if let Some(s) = status {
        form = form.push(s);
    }
    form = form.push(row![button(Kind::Primary, Some(Icon::Comment), t("feedback.submit"), (!sending).then_some(Message::Submit))]);

    let panel = container(card(form).max_width(720)).style(move |theme| container::Style {
        border: border(if state.hovering { accent(theme) } else { iced::Color::TRANSPARENT }, RADIUS_SURFACE),
        ..Default::default()
    });
    container(scroll(container(panel).center_x(Length::Fill))).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into()
}
