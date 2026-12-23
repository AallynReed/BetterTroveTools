//! About, as web/views/about.html: the app and system, the donate links, the community links,
//! contributors, supporters, translators, the changelog and the app licence.

use iced::widget::{button as ibutton, column, container, row, Column};
use iced::{Alignment, Background, Element, Length, Task};

mod api;

use super::{Cx, Shared};
use api::{Contributor, Group, SystemInfo};
use crate::gpu::Renderer;
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

const REPO: &str = "https://github.com/AallynReed/BetterTroveTools";
const DISCORD: &str = "https://discord.gg/Y7P2k99zAz";
const PACKAGER: &str = "https://github.com/Redhawk18";
const DONATE_LINKS: [(&str, &str, &str); 3] = [
    ("about.donate_cta_paypal", "paypal.me/waterin", "https://paypal.me/waterin"),
    ("about.donate_cta_kofi", "ko-fi.com/aallyn", "https://ko-fi.com/aallyn"),
    ("about.donate_cta_bmac", "buymeacoffee.com/aallyn", "https://buymeacoffee.com/aallyn"),
];
/// Chinese translators: the name id and the role id, as about.html lists them.
const TRANSLATORS: [(&str, &str); 5] = [
    ("about.liulianf", "about.translation_proofreading_technical_frame_738d06"),
    ("about.mewscat", "about.translation_proofreading_technical_frame_738d06"),
    ("about.d_fairytail", "about.translation_proofreading_technical_frame_738d06"),
    ("about.star_ss", "about.translation_proofreading_technical_frame_738d06"),
    ("about.leafgreen_snake", "about.translation_contributor"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    Changelog,
    License,
}

#[derive(Debug, Default)]
pub struct State {
    system: Option<Result<SystemInfo, String>>,
    license: Option<Result<String, String>>,
    contributors: Option<Vec<Contributor>>,
    supporters: Option<Vec<String>>,
    changelog: Option<Result<Vec<Group>, String>>,
    modal: Option<Modal>,
    copied: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    System(Result<SystemInfo, String>),
    License(Result<String, String>),
    Contributors(Result<Vec<Contributor>, String>),
    Supporters(Result<Vec<String>, String>),
    Changelog(Result<Vec<Group>, String>),
    CopyDebug,
    Open(String),
    Show(Option<Modal>),
}

pub fn closed(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    state.modal = None;
    Task::none()
}

pub fn opened(state: &mut State, _cx: &mut Cx) -> Task<Message> {
    state.copied = false;
    let mut tasks = Vec::new();
    if state.system.is_none() {
        tasks.push(api::system_info().map(Message::System));
    }
    if state.contributors.is_none() {
        tasks.push(api::contributors().map(Message::Contributors));
    }
    if state.supporters.is_none() {
        tasks.push(api::supporters().map(Message::Supporters));
    }
    if state.modal == Some(Modal::Changelog) && state.changelog.is_none() {
        tasks.push(api::changelog().map(Message::Changelog));
    }
    if state.modal == Some(Modal::License) && state.license.is_none() {
        tasks.push(api::app_license().map(Message::License));
    }
    Task::batch(tasks)
}

fn modal_of(tab: &str) -> Option<Modal> {
    match tab {
        "changelog" => Some(Modal::Changelog),
        "license" => Some(Modal::License),
        _ => None,
    }
}

/// `changelog` and `license` open those dialogs.
pub fn open_tab(state: &mut State, tab: &str) {
    state.modal = modal_of(tab);
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    modal_of(tab).is_some()
}

pub fn event(state: &mut State, event: &Event, _cx: &mut Cx) -> Task<Message> {
    if let Some((iced::keyboard::key::Named::Escape, _, _)) = event.key_named() {
        state.modal = None;
    }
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
    format!("{} {} | {}", s.os, s.os_release, s.processor)
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::System(r) => state.system = Some(r),
        Message::License(r) => state.license = Some(r),
        Message::Contributors(r) => {
            if let Err(e) = &r {
                crate::log::warn("about", format!("contributors: {e}"));
            }
            state.contributors = Some(r.unwrap_or_default());
        }
        Message::Supporters(r) => {
            if let Err(e) = &r {
                crate::log::warn("about", format!("supporters: {e}"));
            }
            state.supporters = Some(r.unwrap_or_default());
        }
        Message::Changelog(r) => state.changelog = Some(r),
        Message::CopyDebug => {
            let shared = cx.shared;
            let (name, version) = shared.metadata.as_ref().map(|m| (m.name.clone(), m.version.clone())).unwrap_or_default();
            let mut text = format!("App Name: {name}\nApp Version: {version}\nRenderer: {}\nLanguage: {}", renderer_text(shared.renderer.as_ref()), shared.language);
            if let Some(Ok(s)) = &state.system {
                text.push_str(&format!("\nOS: {} {} ({})\nProcessor: {}", s.os, s.os_release, s.architecture, s.processor));
            }
            state.copied = true;
            cx.toast(t("about.copied_debug_info_to_clipboard"));
            return iced::clipboard::write(text);
        }
        Message::Open(url) => {
            if !url.is_empty() {
                cx.open_url(url);
            }
        }
        Message::Show(modal) => {
            state.modal = modal;
            match modal {
                Some(Modal::Changelog) if state.changelog.is_none() => return api::changelog().map(Message::Changelog),
                Some(Modal::License) if state.license.is_none() => return api::app_license().map(Message::License),
                _ => {}
            }
        }
    }
    Task::none()
}

fn titled<'a>(glyph: Icon, name: String) -> Element<'a, Message> {
    row![icon(glyph, 18.0, MUTED), heading(name)].spacing(S2).align_y(Alignment::Center).into()
}

fn header<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let meta = shared.metadata.clone().unwrap_or_default();
    let copy_icon = if state.copied { Icon::Check } else { Icon::Copy };
    let version = row![muted(tf("about.version_version", &[("version", &meta.version)])), icon_button(copy_icon, t("about.copy_debug_info"), Some(Message::CopyDebug))].spacing(S1).align_y(Alignment::Center);
    let mut col = column![images::image(&Src::Bundled("assets/favicon.png".into()), 72.0, 72.0), title(meta.name.clone()), version].spacing(S2).align_x(Alignment::Center);
    if !meta.description.is_empty() {
        col = col.push(muted(t(&meta.description)).align_x(Alignment::Center));
    }
    if let Some(Ok(s)) = &state.system {
        col = col.push(label(system_text(s)));
    }
    col = col.push(label(renderer_text(shared.renderer.as_ref())));
    container(col).width(Length::Fill).center_x(Length::Fill).into()
}

fn donate<'a>() -> Element<'a, Message> {
    let buttons = DONATE_LINKS.iter().map(|(caption, detail, url)| tile_button(Icon::Heart, DONATE, t(caption), (*detail).to_string(), Some(Message::Open((*url).to_string())))).collect();
    card(
        column![
            row![icon(Icon::Heart, 20.0, DONATE), heading(t("about.donate_hero_title"))].spacing(S2).align_y(Alignment::Center),
            body(t("about.donate_hero_copy")),
            wrap(buttons),
            muted(t("about.donate_hero_perks")),
        ]
        .spacing(S3),
    )
    .into()
}

fn community<'a>() -> Element<'a, Message> {
    let links = vec![
        button(Kind::Secondary, Some(Icon::List), t("about.view_changelog"), Some(Message::Show(Some(Modal::Changelog)))),
        button(Kind::Secondary, Some(Icon::File), t("about.app_license_gpl"), Some(Message::Show(Some(Modal::License)))),
        button(Kind::Secondary, Some(Icon::Branch), t("about.github_repository"), Some(Message::Open(REPO.into()))),
        button(Kind::Secondary, Some(Icon::Discord), t("about.join_discord_support"), Some(Message::Open(DISCORD.into()))),
    ];
    card(column![titled(Icon::Users, t("about.community_support")), body(t("about.better_trove_tools_is_built_for_the_comm_e41dba")), wrap(links)].spacing(S3)).into()
}

fn contributors(state: &State) -> Element<'_, Message> {
    let list: Element<'_, Message> = match &state.contributors {
        None => loading_state(t("about.fetching_contributors")),
        Some(list) if list.is_empty() => muted(t("about.failed_to_load_contributors")).into(),
        Some(list) => wrap(
            list.iter()
                .map(|c| {
                    let face = ibutton(images::image(&Src::Remote(c.avatar.clone()), 40.0, 40.0)).padding(0).on_press(Message::Open(c.url.clone())).style(|_, _| ibutton::Style::default());
                    tip(face, tf("native.about.contributions", &[("login", &c.login), ("count", &c.contributions.to_string())]))
                })
                .collect(),
        ),
    };
    card(column![titled(Icon::Code, t("about.github_contributors")), body(t("about.a_huge_thank_you_to_everyone_who_has_con_6720dc")), list].spacing(S3)).into()
}

fn supporters(state: &State) -> Element<'_, Message> {
    let list: Element<'_, Message> = match &state.supporters {
        None => loading_state(t("about.fetching_supporters")),
        Some(list) if list.is_empty() => muted(t("about.no_supporters_listed_yet")).into(),
        Some(list) => wrap(list.iter().map(|name| row![icon(Icon::Heart, 12.0, DONATE), label(name.clone()).color(INK)].spacing(S1).align_y(Alignment::Center).into()).collect()),
    };
    card(column![titled(Icon::Star, t("about.supporters")), body(t("about.thank_you_to_everyone_supporting_the_pro_5ab5ad")), muted(t("about.supporter_perks")), list].spacing(S3)).into()
}

fn person<'a>(name: Element<'a, Message>, role: String) -> Element<'a, Message> {
    container(column![name, label(role)].spacing(2))
        .padding([S2, S3])
        .style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() })
        .into()
}

fn credits<'a>(meta_author: String) -> Element<'a, Message> {
    let translators = TRANSLATORS.iter().map(|(name, role)| person(body(t(name)).into(), t(role))).collect();
    let translation = card(
        column![
            titled(Icon::Globe, t("about.translation_contributors")),
            body(t("about.thank_you_to_the_community_members_helpi_fa816e")),
            micro(t("about.chinese"), MUTED),
            wrap(translators),
        ]
        .spacing(S3),
    );
    let packager = ibutton(body("Redhawk18")).padding(0).on_press(Message::Open(PACKAGER.into())).style(|theme, status| {
        let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
        ibutton::Style { text_color: if hot { accent(theme) } else { INK }, ..Default::default() }
    });
    let packaging = card(column![titled(Icon::Box, t("about.packaging")), body(t("about.packaging_intro")), wrap(vec![person(packager.into(), t("about.nixos_flake_packaging"))])].spacing(S3));
    let footer = column![body(tf("about.created_by_name", &[("name", &meta_author)])), label(t("about.special_thanks_to_trovesaurus_and_all_pr_3e7a4d"))].spacing(S1).align_x(Alignment::Center);
    column![translation, packaging, container(footer).center_x(Length::Fill).padding(S3)].spacing(SURFACE_GAP).into()
}

fn prefix_tone(kind: &str) -> PillTone {
    match kind {
        "feat" => PillTone::Success,
        "fix" => PillTone::Danger,
        "style" | "test" => PillTone::Warning,
        _ => PillTone::Neutral,
    }
}

fn changelog_body(state: &State) -> Element<'_, Message> {
    match &state.changelog {
        None => loading_state(t("about.loading_commits")),
        Some(Err(e)) => danger_text(e.clone()).into(),
        Some(Ok(groups)) if groups.is_empty() => muted(t("about.no_commits_found")).into(),
        Some(Ok(groups)) => {
            let mut col = Column::new().spacing(S4);
            for g in groups {
                let mut list = column![heading(g.version.clone())].spacing(S2);
                for c in &g.commits {
                    let hash = ibutton(text(c.short_sha.clone(), FS_LABEL, MUTED, iced::font::Weight::Bold).font(iced::Font::MONOSPACE)).padding(0).on_press(Message::Open(c.url.clone())).style(|theme, status| {
                        let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
                        ibutton::Style { text_color: if hot { INK } else { accent(theme) }, ..Default::default() }
                    });
                    let mut line = row![hash].spacing(S2).align_y(Alignment::Center);
                    if let Some((p, kind)) = &c.prefix {
                        line = line.push(badge(p.clone(), prefix_tone(kind)));
                    }
                    list = list.push(line.push(body(c.rest.trim().to_string()).width(Length::Fill)));
                }
                col = col.push(list);
            }
            col.into()
        }
    }
}

pub fn view<'a>(state: &'a State, shared: &'a Shared) -> Element<'a, Message> {
    let author = shared.metadata.as_ref().map(|m| m.author.clone()).unwrap_or_default();
    let columns = row![community(), column![contributors(state), supporters(state)].spacing(SURFACE_GAP)].spacing(SURFACE_GAP).align_y(Alignment::Start);
    let page = column![header(state, shared), donate(), columns, credits(author)].spacing(SURFACE_GAP).max_width(980);
    let base: Element<'a, Message> = scroll(container(page).padding(VIEW_PADDING).center_x(Length::Fill)).into();
    let close = Message::Show(None);
    match state.modal {
        None => base,
        Some(Modal::Changelog) => modal(base, dialog(t("about.changelog"), Some(Icon::List), container(scroll(changelog_body(state)).height(Length::Shrink)).max_height(520.0), vec![], close.clone(), 720.0), close),
        Some(Modal::License) => {
            let text_value = match &state.license {
                None => t("about.loading_license"),
                Some(Ok(text)) => text.clone(),
                Some(Err(e)) => e.clone(),
            };
            let body = container(scroll(text(text_value, FS_BODY, INK, iced::font::Weight::Normal).font(iced::Font::MONOSPACE).width(Length::Fill)).height(Length::Shrink)).max_height(520.0);
            modal(base, dialog(t("about.app_license"), Some(Icon::File), body, vec![], close.clone(), 720.0), close)
        }
    }
}
