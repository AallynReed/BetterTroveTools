//! Account: Discord sign-in and the signed-in profile, as web/views/account.html.

mod api;

use std::time::Duration;

use iced::font::Weight;
use iced::widget::{column, container, row, Column};
use iced::{Alignment, Element, Length, Task};

use super::{Cx, Shared};
use crate::host::Event;
use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;
use api::User;

const DASHBOARD_URL: &str = "https://trove.aallyn.net/dashboard";

#[derive(Debug, Default)]
pub struct State {
    loading: bool,
    loaded: bool,
    busy: bool,
    user: Option<User>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Me(Result<Option<User>, String>),
    SignIn,
    Opened(Result<(), String>),
    NotBusy,
    Completed(Result<Option<User>, String>),
    SignOut,
    SignedOut(Result<(), String>),
    Dashboard,
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    state.loading = !state.loaded;
    api::me().map(Message::Me)
}

pub fn open_tab(_state: &mut State, _tab: &str) {}

#[cfg(test)]
pub fn accepts_tab(_tab: &str) -> bool {
    false
}

/// Sign-in finishes when the browser hands back `btt://auth/discord?code=...`.
pub fn event(_state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    let Event::DeepLink(url) = event else { return Task::none() };
    let Some(query) = url.strip_prefix("btt://auth/discord") else { return Task::none() };
    let query = query.split_once('?').map_or("", |(_, q)| q);
    let param = |name: &str| url::form_urlencoded::parse(query.as_bytes()).find(|(k, _)| k == name).map(|(_, v)| v.into_owned());
    if param("error").is_some() {
        cx.toast_problem(t("account.sign_in_failed"));
        return Task::none();
    }
    match param("code").filter(|c| !c.is_empty()) {
        Some(code) => api::complete(code).map(Message::Completed),
        None => Task::none(),
    }
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Me(result) => {
            state.loading = false;
            state.loaded = true;
            match result {
                Ok(user) => state.user = user,
                Err(e) => crate::log::warn("account", format!("could not load the account: {e}")),
            }
        }
        Message::SignIn => {
            if state.busy {
                return Task::none();
            }
            state.busy = true;
            return api::begin_login().map(Message::Opened);
        }
        Message::Opened(Ok(())) => return crate::core::after(Duration::from_secs(4)).map(|_| Message::NotBusy),
        Message::Opened(Err(_)) => {
            state.busy = false;
            cx.toast_problem(t("account.sign_in_failed"));
        }
        Message::NotBusy => state.busy = false,
        Message::Completed(Ok(Some(user))) => {
            state.user = Some(user);
            state.loaded = true;
            state.busy = false;
            cx.toast(t("account.signed_in"));
            cx.navigate(super::Page::Account);
        }
        Message::Completed(_) => cx.toast_problem(t("account.sign_in_failed")),
        Message::SignOut => {
            if state.busy {
                return Task::none();
            }
            state.busy = true;
            return api::logout().map(Message::SignedOut);
        }
        Message::SignedOut(result) => {
            state.busy = false;
            match result {
                Ok(()) => {
                    state.user = None;
                    cx.toast(t("account.signed_out_toast"));
                }
                Err(_) => cx.toast_problem(t("account.sign_out_failed")),
            }
        }
        Message::Dashboard => cx.open_url(DASHBOARD_URL.to_string()),
    }
    Task::none()
}

pub fn view<'a>(state: &'a State, _shared: &'a Shared) -> Element<'a, Message> {
    let body: Element<'a, Message> = if state.loading {
        loading_state(t("account.loading"))
    } else {
        match &state.user {
            None => signed_out(state.busy),
            Some(user) => signed_in(user, state.busy),
        }
    };
    container(body).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).center_x(Length::Fill).into()
}

fn signed_out<'a>(busy: bool) -> Element<'a, Message> {
    let caption = if busy { t("account.opening_browser") } else { t("account.sign_in_with_discord") };
    let hero = column![
        icon(Icon::Discord, 56.0, MUTED),
        title(t("account.signed_out_title")),
        body(t("account.signed_out_copy")).align_x(Alignment::Center),
        button(Kind::Primary, Some(Icon::Discord), caption, (!busy).then_some(Message::SignIn)),
        muted(t("account.signed_out_note")),
    ]
    .spacing(S4)
    .align_x(Alignment::Center)
    .max_width(520);
    container(hero).center(Length::Fill).into()
}

fn signed_in<'a>(user: &'a User, busy: bool) -> Element<'a, Message> {
    let avatar: Element<'a, Message> = match user.avatar_url.as_deref().filter(|u| !u.is_empty()) {
        Some(url) => images::image(&Src::Remote(url.to_string()), 64.0, 64.0),
        None => icon(Icon::User, 48.0, MUTED),
    };
    let name = user.display_name.clone().filter(|n| !n.is_empty()).or_else(|| user.username.clone()).unwrap_or_default();
    let mut identity = column![text(name, FS_HEADING, INK, Weight::Bold)].spacing(2);
    if let Some(handle) = user.discord_handle.clone().filter(|h| !h.is_empty()) {
        identity = identity.push(row![icon(Icon::Discord, 14.0, MUTED), muted(handle)].spacing(S1).align_y(Alignment::Center));
    }
    let verified = if user.is_verified { pill(t("account.verified"), PillTone::Success) } else { pill(t("account.unverified"), PillTone::Warning) };
    let head = row![avatar, container(identity).width(Length::Fill), verified].spacing(S4).align_y(Alignment::Center);

    let field_row = |caption: String, value: Element<'a, Message>| row![label(caption).width(Length::FillPortion(2)), container(value).width(Length::FillPortion(3))].spacing(S3).align_y(Alignment::Center);
    let mut fields = Column::new().spacing(S3);
    fields = fields.push(field_row(t("account.trove_username"), body(user.username.clone().unwrap_or_default()).into()));
    if let Some(email) = user.email.clone().filter(|e| !e.is_empty()) {
        fields = fields.push(field_row(t("account.email"), body(email).into()));
    }
    let claim: Element<'a, Message> = match user.claimed_trove_display.clone().filter(|c| !c.is_empty()) {
        Some(c) => {
            let badge = if user.claim_verified { pill(t("account.claim_verified"), PillTone::Success) } else { pill(t("account.claim_pending"), PillTone::Warning) };
            row![body(c), badge].spacing(S2).align_y(Alignment::Center).into()
        }
        None => muted(t("account.no_claim")).into(),
    };
    fields = fields.push(field_row(t("account.claimed_trove_name"), claim));

    let actions = row![
        button(Kind::Secondary, Some(Icon::External), t("account.manage_on_website"), Some(Message::Dashboard)),
        button(Kind::Danger, Some(Icon::SignOut), t("account.sign_out"), (!busy).then_some(Message::SignOut)),
    ]
    .spacing(S2);
    let panel = card(column![head, divider(), fields, divider(), actions].spacing(S4)).max_width(640);
    column![panel, muted(t("account.cloud_hint"))].spacing(S4).align_x(Alignment::Center).width(Length::Fill).into()
}
