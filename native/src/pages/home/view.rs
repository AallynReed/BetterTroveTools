//! Home's layout: banners, quick tools, the now strip, stat tiles, the three sections and
//! their dialogs. Rich `v-html` snippets from the web view are plain styled text here.

use iced::font::Weight;
use iced::widget::text::Span;
use iced::widget::{button as ibutton, column, container, mouse_area, responsive, rich_text, row, scrollable, stack, Column, Row, Space};
use iced::{mouse, Alignment, Background, Color, ContentFit, Font, Length, Padding, Shadow, Size, Theme};

use super::calendar::{self, Timeline};
use super::model::{self, Card, CardKind, ChaosTime, Filter, Give, ListRow, Rich, RowBody, Section, Zone};
use super::{BuffKind, Carousel, Feed, ListModal, Media, Message, Overlay, Platform, State};
use crate::i18n::{t, tf};
use crate::pages::Shared;
use crate::ui::icons::Icon;
use crate::ui::images::{self, image, image_fit, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub const STREAMS_ID: &str = "home-streams";
pub const NEWS_ID: &str = "home-news";
const STREAM_W: f32 = 240.0;
const NEWS_W: f32 = 300.0;
const SAGE: &str = "https://trovesaurus.com/images/logos/Sage_64.png";

type El<'a> = iced::Element<'a, Message>;

// --- Small pieces ------------------------------------------------------------------------

fn rgb(v: u32) -> Color {
    Color::from_rgb8((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn bold<'a>(s: impl iced::widget::text::IntoFragment<'a>) -> iced::widget::Text<'a> {
    body(s).font(weight(Weight::Semibold))
}

/// A whole surface that acts as one button.
fn clickable<'a>(content: impl Into<El<'a>>, on: Option<Message>) -> El<'a> {
    match on {
        Some(m) => mouse_area(content).on_press(m).interaction(mouse::Interaction::Pointer).into(),
        None => content.into(),
    }
}

fn tinted<'a>(content: impl Into<El<'a>>, edge: Color, fill: Color) -> container::Container<'a, Message> {
    container(content).padding(SURFACE_PADDING).width(Length::Fill).style(move |_| container::Style {
        background: Some(Background::Color(fill)),
        border: border(edge, RADIUS_SURFACE),
        text_color: Some(INK),
        ..Default::default()
    })
}

/// A small square button around any glyph.
fn small<'a>(content: El<'a>, on: Option<Message>, name: String) -> El<'a> {
    let b = ibutton(container(content).center(Length::Fill)).width(28).height(28).padding(0).on_press_maybe(on).style(|theme, status| {
        let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
        let off = status == ibutton::Status::Disabled;
        ibutton::Style {
            background: hot.then_some(Background::Color(alpha(RAISED, 0.8))),
            text_color: if off { alpha(MUTED, 0.35) } else { MUTED },
            border: border(if hot { accent(theme) } else { Color::TRANSPARENT }, RADIUS_CONTROL),
            shadow: Shadow::default(),
            snap: true,
        }
    });
    if name.is_empty() {
        b.into()
    } else {
        tip(b, name)
    }
}

/// A chip that is on or off, for filters and toggles.
fn chip<'a>(caption: String, on: bool, press: Message) -> El<'a> {
    ibutton(body(caption).size(FS_LABEL))
        .padding([5, 12])
        .on_press(press)
        .style(move |theme, status| {
            let a = accent(theme);
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style {
                background: Some(Background::Color(if on { alpha(a, 0.14) } else if hot { alpha(RAISED, 0.6) } else { Color::TRANSPARENT })),
                text_color: if on { a } else if hot { INK } else { MUTED },
                border: border(if on { alpha(a, 0.45) } else { HAIRLINE }, RADIUS_PILL),
                shadow: Shadow::default(),
                snap: true,
            }
        })
        .into()
}

fn rich<'a>(r: &Rich, size: f32, color: Color) -> El<'a> {
    let span = |s: String, w: Weight| Span::<'a, (), Font>::new(s).font(weight(w)).color(color);
    rich_text(vec![span(r.before.clone(), Weight::Normal), span(r.bold.clone(), Weight::Bold), span(r.after.clone(), Weight::Normal)]).size(size).line_height(1.4).into()
}

fn line<'a>(g: Icon, content: El<'a>) -> El<'a> {
    row![icon(g, 13.0, MUTED), content].spacing(S1).align_y(Alignment::Center).into()
}

fn empty_row<'a>(i: Icon, caption: String, problem: bool) -> El<'a> {
    container(row![icon(i, 18.0, if problem { DANGER_INK } else { MUTED }), note(caption, problem)].spacing(S2).align_y(Alignment::Center)).padding([S3, S2]).into()
}

pub fn card_icon(id: &str) -> Icon {
    match id {
        "corruxion" => Icon::Burst,
        "fluxion" => Icon::Sliders,
        "stampy" => Icon::Paw,
        "d15" => Icon::Globe,
        "gardening" => Icon::Sun,
        _ => Icon::Star,
    }
}

fn icon_tile<'a>(content: El<'a>, hue: Color) -> El<'a> {
    container(content).center_x(36).center_y(36).style(move |_| container::Style { background: Some(Background::Color(alpha(hue, 0.16))), border: border(alpha(hue, 0.4), RADIUS_CONTROL), ..Default::default() }).into()
}

fn biome_pill<'a>(b: &model::Biome, name: String) -> El<'a> {
    let tile = image(&Src::Bundled(format!("assets/images/biomes/{}.png", b.icon)), 14.0, 14.0);
    let pill = container(row![tile, label(name).color(INK)].spacing(S1).align_y(Alignment::Center))
        .padding([2, 8])
        .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_PILL), ..Default::default() });
    tip(pill, tf("home.biome_name", &[("name", &t(&b.name))]))
}

fn horizontal<'a>(id: &'static str, content: impl Into<El<'a>>) -> El<'a> {
    scrollable(content)
        .id(iced::widget::Id::new(id))
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(6).scroller_width(6).margin(2).spacing(6)))
        .width(Length::Fill)
        .style(|theme, status| {
            let hot = matches!(status, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
            let mut s = scrollable::default(theme, status);
            s.horizontal_rail = scrollable::Rail {
                background: None,
                border: iced::Border::default(),
                scroller: scrollable::Scroller { background: Background::Color(if hot { MUTED } else { alpha(MUTED, 0.45) }), border: border(Color::TRANSPARENT, RADIUS_PILL) },
            };
            s
        })
        .into()
}

fn carousel<'a>(which: Carousel, id: &'static str, cards: Vec<El<'a>>, step: f32) -> El<'a> {
    // A plain wheel turn moves the strip sideways instead of scrolling the page, as on the web.
    let strip = iced::widget::mouse_area(horizontal(id, Row::with_children(cards).spacing(S3))).on_scroll(move |delta| {
        let by = match delta {
            iced::mouse::ScrollDelta::Lines { x, y } => -(if y != 0.0 { y } else { x }) * 60.0,
            iced::mouse::ScrollDelta::Pixels { x, y } => -(if y != 0.0 { y } else { x }),
        };
        Message::Step(which, by)
    });
    row![
        small(icon(Icon::ChevronLeft, 18.0, MUTED), Some(Message::Step(which, -step)), String::new()),
        strip,
        small(icon(Icon::ChevronRight, 18.0, MUTED), Some(Message::Step(which, step)), String::new())
    ]
    .spacing(S2)
    .align_y(Alignment::Center)
    .into()
}

// --- Page --------------------------------------------------------------------------------

pub fn page<'a>(state: &'a State, shared: &'a Shared) -> El<'a> {
    let mut col = Column::new().spacing(SURFACE_GAP).width(Length::Fill);
    if let Some(r) = state.release.as_ref().filter(|r| r.tag != state.release_seen) {
        col = col.push(whats_new(r));
    }
    if !state.support_dismissed {
        col = col.push(support());
    }
    col = col.push(quick_tools(state, shared));
    if let Some(strip) = now_strip(state) {
        col = col.push(strip);
    }
    if let Some(stats) = stat_row(state, shared) {
        col = col.push(stats);
    }
    col = col.push(label(t("home.drag_section_headers_to_reorder_click_th_455d26")));
    let shown: Vec<Section> = state.order.iter().copied().filter(|s| visible(*s, shared)).collect();
    for (i, s) in shown.iter().enumerate() {
        col = col.push(section(state, shared, *s, i, shown.len()));
    }
    let base: El<'a> = container(scroll(container(col).padding(VIEW_PADDING))).width(Length::Fill).height(Length::Fill).into();
    match &state.overlay {
        None => base,
        Some(Overlay::List(m)) => modal(base, list_dialog(m), Message::Close),
        Some(Overlay::D15 { .. }) => modal(base, d15_dialog(state), Message::Close),
        Some(Overlay::Calendar) => modal(base, calendar_dialog(state), Message::Close),
        Some(Overlay::Giveaways) => modal(base, giveaway_dialog(state), Message::Close),
    }
}

fn visible(s: Section, shared: &Shared) -> bool {
    match s {
        Section::Streams => shared.settings.flag("show_community_content", true),
        Section::News => shared.settings.flag("show_official_news", true),
        Section::Rotations => true,
    }
}

fn whats_new<'a>(r: &'a super::api::Release) -> El<'a> {
    let content = row![
        icon(Icon::Burst, 18.0, WARNING),
        clickable(row![pill(r.tag.clone(), PillTone::Accent), body(r.headline.clone())].spacing(S2).align_y(Alignment::Center).width(Length::Fill), Some(Message::Open(r.url.clone()))),
        icon_button(Icon::Close, t("home.dismiss"), Some(Message::DismissRelease))
    ]
    .spacing(S3)
    .align_y(Alignment::Center);
    card(content).padding([S2, SURFACE_PADDING]).into()
}

fn support<'a>() -> El<'a> {
    let content = row![
        icon(Icon::Heart, 20.0, DONATE),
        column![bold(t("home.support_card_title")), label(t("home.support_card_copy"))].spacing(2).width(Length::Fill),
        button(Kind::Secondary, Some(Icon::Heart), t("home.support_card_cta"), Some(Message::Support)),
        icon_button(Icon::Close, t("home.support_card_dismiss"), Some(Message::DismissSupport))
    ]
    .spacing(S3)
    .align_y(Alignment::Center);
    card(content).into()
}

// --- Quick tools -------------------------------------------------------------------------

fn quick_tools<'a>(state: &'a State, shared: &'a Shared) -> El<'a> {
    let custom = state.quick_custom_mode;
    let mode = pill(if custom { t("home.custom") } else { t("home.most_visited") }, if custom { PillTone::Accent } else { PillTone::Neutral });
    let mut actions = Row::new().spacing(S2);
    actions = if state.quick_editing {
        actions.push(tip(button(Kind::Primary, Some(Icon::Check), t("home.done"), Some(Message::QuickDone)), t("home.finish_editing_quick_tools")))
    } else {
        actions.push(tip(button(Kind::Secondary, Some(Icon::Pen), t("home.customize"), Some(Message::QuickEdit)), t("home.switch_between_auto_and_custom_mode")))
    };
    if custom {
        actions = actions.push(tip(button(Kind::Ghost, Some(Icon::RotateLeft), t("home.use_auto"), Some(Message::QuickAuto)), t("home.switch_between_auto_and_custom_mode")));
    }
    let head = row![row![heading(t("home.quick_tools")), mode].spacing(S3).align_y(Alignment::Center).width(Length::Fill), actions].align_y(Alignment::Center);

    let visits = super::visits(shared);
    let list = model::quick_list(custom, &state.quick_custom, &visits);
    let mut grid = Row::new().spacing(S3);
    for (i, slot) in list.iter().enumerate() {
        let selected = state.quick_slot == Some(i);
        let (glyph_el, caption, press): (El<'a>, String, Option<Message>) = match slot {
            Some(tool) => (
                icon(tool.icon, 20.0, INK),
                t(tool.label),
                Some(if state.quick_editing { Message::QuickSlot(i) } else { Message::QuickGo(tool.id) }),
            ),
            None => (icon(Icon::Plus, 20.0, MUTED), t("home.add_tool"), state.quick_editing.then_some(Message::QuickSlot(i))),
        };
        let mut inner = row![glyph_el, body(caption).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
        if state.quick_editing && slot.is_some() {
            inner = inner.push(icon(Icon::Pen, 14.0, MUTED));
        }
        let empty = slot.is_none();
        let editing = state.quick_editing;
        let b = ibutton(inner).width(Length::FillPortion(1)).padding([10, 12]).on_press_maybe(press).style(move |theme, status| {
            let a = accent(theme);
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style {
                background: Some(Background::Color(if hot { lift(RAISED) } else if empty { Color::TRANSPARENT } else { RAISED })),
                text_color: INK,
                border: iced::Border { color: if selected || hot { a } else if editing || empty { alpha(MUTED, 0.4) } else { HAIRLINE }, width: 1.0, radius: RADIUS_CONTROL.into() },
                shadow: Shadow::default(),
                snap: true,
            }
        });
        grid = grid.push(b);
    }
    let mut col = column![head, grid].spacing(S3);
    if let Some(i) = state.quick_slot {
        let hide_beta = shared.settings.flag("hide_beta_features", false);
        let mut options: Vec<El<'a>> = model::CATALOG.iter().filter(|t| !(t.beta && hide_beta)).map(|tool| chip(t(tool.label), false, Message::QuickSet(i, Some(tool.id)))).collect();
        options.push(chip(t("home.clear_slot"), false, Message::QuickSet(i, None)));
        col = col.push(tinted(column![row![bold(t("home.pick_a_tool")).width(Length::Fill), icon_button(Icon::Close, t("common.close"), Some(Message::QuickSlot(i)))].align_y(Alignment::Center), wrap(options)].spacing(S2), HAIRLINE, PAGE));
    }
    card(col).into()
}

fn lift(c: Color) -> Color {
    Color { r: c.r + (1.0 - c.r) * 0.06, g: c.g + (1.0 - c.g) * 0.06, b: c.b + (1.0 - c.b) * 0.06, a: c.a }
}

// --- Now strip and stats -----------------------------------------------------------------

fn now_cell<'a>(lead: El<'a>, hue: Color, caption: String, title_text: String, meta: Option<El<'a>>, urgent: bool, press: Option<Message>) -> El<'a> {
    let mut text_col = column![micro(caption, MUTED), bold(title_text)].spacing(2);
    if let Some(m) = meta {
        text_col = text_col.push(m);
    }
    let edge = if urgent { DANGER } else { HAIRLINE };
    let content = row![icon_tile(lead, hue), text_col].spacing(S3).align_y(Alignment::Center);
    container(clickable(tinted(content, edge, PANEL).padding([10, 12]), press)).width(Length::FillPortion(1)).into()
}

fn buff_lead<'a>(icon_url: Option<&String>, emoji: &str) -> El<'a> {
    match icon_url.filter(|u| !u.is_empty()) {
        Some(u) => image(&Src::Remote(u.clone()), 24.0, 24.0),
        None => body(emoji.to_string()).into(),
    }
}

fn now_strip<'a>(state: &'a State) -> Option<El<'a>> {
    let now = state.now;
    let mut cells: Vec<El<'a>> = Vec::new();
    if let Some(s) = &state.rotations.server {
        let d = &s.daily;
        cells.push(now_cell(buff_lead(d.icon.as_ref(), &d.emoji), rgb(model::hex(&d.color)), t("home.daily_buff"), t(&d.name), Some(label(tf("home.resets_in_time", &[("time", &model::countdown(model::next_reset(now), now))])).into()), false, Some(Message::Buffs(BuffKind::Daily))));
        let w = &s.weekly;
        cells.push(now_cell(buff_lead(w.icon.as_ref(), &w.emoji), rgb(model::hex(&w.color)), t("home.weekly_buff"), t(&w.name), Some(label(tf("home.changes_in_time", &[("time", &model::countdown(model::next_week_reset(now), now))])).into()), false, Some(Message::Buffs(BuffKind::Weekly))));
    }
    if let Some(c) = &state.chaos {
        let cc = model::chaos_card(c, now);
        let press = cc.identifier.as_ref().map(|i| Message::Open(format!("https://trovesaurus.com/{i}")));
        cells.push(now_cell(image(&Src::Remote(cc.icon_url.clone()), 24.0, 24.0), rgb(0xffb74d), t("home.chaos_chest"), t(&cc.name), Some(chaos_time(&cc.time, now)), false, press));
    }
    let cards = state.cards();
    if let Some(next) = model::next_departing(&cards, now) {
        let meta = label(tf("home.leaves_in_time", &[("time", &model::countdown(next.end.unwrap_or(now), now))])).into();
        cells.push(now_cell(icon(card_icon(next.id), 18.0, rgb(next.color)), rgb(next.color), t("home.departing_soon"), t(&next.name), Some(meta), next.urgent, Some(Message::Schedule(next.id))));
    }
    (!cells.is_empty()).then(|| Row::with_children(cells).spacing(S3).into())
}

fn chaos_time<'a>(time: &ChaosTime, now: i64) -> El<'a> {
    match time {
        ChaosTime::Fallback { start, end } => {
            let d = |ts: i64| Zone::Local.format(ts, "%-m/%-d/%Y");
            label(tf("home.dates_start_end", &[("start", &d(*start)), ("end", &d(*end))])).into()
        }
        ChaosTime::Changes(end) => rich(&Rich::around("home.changes_in_time", model::countdown(*end, now)), FS_LABEL, MUTED),
    }
}

fn stat_row<'a>(state: &'a State, shared: &'a Shared) -> Option<El<'a>> {
    let show_activity = shared.settings.flag("show_player_activity", true) && state.activity.error.is_none();
    let show_give = !(state.giveaways.error.is_some() && state.upcoming.error.is_some() && state.ended.error.is_some());
    let mut r = Row::new().spacing(S3);
    if show_activity {
        r = r.push(activity_tile(state));
    }
    if show_give {
        r = r.push(giveaway_tile(state));
    }
    (show_activity || show_give).then(|| r.into())
}

fn activity_tile<'a>(state: &'a State) -> El<'a> {
    let a = state.activity.data.first();
    let fmt = |v: Option<f64>| v.filter(|n| n.is_finite()).map_or("-".to_string(), model::grouped);
    let stat = |v: Option<f64>, id: &str| column![text(fmt(v), FS_HEADING, INK, Weight::Bold), label(t(id))].spacing(0).width(Length::FillPortion(1));
    let mut head = row![micro(t("home.activity.title"), MUTED)].spacing(S2).align_y(Alignment::Center);
    if let Some(stamp) = a.and_then(|a| a.window_end.filter(|w| *w != 0.0).or(a.computed_at)).filter(|s| *s != 0.0) {
        head = head.push(label(tf("home.activity.updated_label", &[("ago", &model::time_ago(stamp as i64, state.now))])));
    }
    let stats = row![stat(a.and_then(|a| a.estimate), "home.activity.last_1h"), stat(a.and_then(|a| a.estimate_24h), "home.activity.last_24h"), stat(a.and_then(|a| a.estimate_7d), "home.activity.last_7d")].spacing(S3);
    let content = row![icon_tile(icon(Icon::Users, 18.0, SUCCESS), SUCCESS), column![head, stats].spacing(S1).width(Length::Fill)].spacing(S3).align_y(Alignment::Center);
    let tile = container(tinted(content, HAIRLINE, PANEL)).width(Length::FillPortion(1));
    match a.and_then(|a| a.methodology.clone()).filter(|m| !m.is_empty()) {
        Some(m) => tip(tile, m),
        None => tile.into(),
    }
}

fn giveaway_lists(state: &State) -> (Vec<Give>, Vec<Give>, Vec<Give>) {
    let now = state.now;
    (model::giveaways(&model::open_only(&state.giveaways.data), now, true), model::giveaways(&state.upcoming.data, now, false), model::giveaways(&state.ended.data, now, false))
}

fn giveaway_tile<'a>(state: &'a State) -> El<'a> {
    let (open, upcoming, ended) = giveaway_lists(state);
    let s = model::tile(&open, &upcoming, &ended, [state.giveaways.state(), state.upcoming.state(), state.ended.state()], state.now);
    let mut line_el = row![bold(s.headline.clone())].spacing(S2).align_y(Alignment::Center);
    if !s.subline.is_empty() {
        line_el = line_el.push(label(s.subline.clone()).color(if s.urgent { DANGER_INK } else { MUTED }));
    }
    let end: El<'a> = if open.is_empty() { icon(Icon::ChevronRight, 18.0, MUTED) } else { button(Kind::Primary, None, t("home.giveaways.enter_button"), Some(Message::Giveaways)) };
    let content = row![
        icon_tile(icon(Icon::Gift, 18.0, WARNING), WARNING),
        column![row![micro(t("home.giveaways.title"), MUTED), label(s.status.clone())].spacing(S2).align_y(Alignment::Center), line_el].spacing(S1).width(Length::Fill),
        end
    ]
    .spacing(S3)
    .align_y(Alignment::Center);
    let tile = container(clickable(tinted(content, if s.urgent { DANGER } else { HAIRLINE }, PANEL), Some(Message::Giveaways))).width(Length::FillPortion(1));
    if s.tooltip.is_empty() {
        tile.into()
    } else {
        tip(tile, s.tooltip)
    }
}

// --- Sections ----------------------------------------------------------------------------

fn section<'a>(state: &'a State, shared: &'a Shared, s: Section, index: usize, count: usize) -> El<'a> {
    let i = Section::DEFAULT.iter().position(|x| *x == s).unwrap_or(0);
    let collapsed = state.collapsed[i];
    let (glyph_icon, title_id) = match s {
        Section::Streams => (Icon::Image, "home.community_content"),
        Section::News => (Icon::Book, "home.official_news"),
        Section::Rotations => (Icon::RotateLeft, "home.today_in_trove"),
    };
    let up = small(icon(Icon::ChevronUp, 16.0, MUTED), (index > 0).then_some(Message::Move(s, -1)), t("native.home.move_up"));
    let down = small(icon(Icon::ChevronDown, 16.0, MUTED), (index + 1 < count).then_some(Message::Move(s, 1)), t("native.home.move_down"));
    let fold = small(icon(if collapsed { Icon::ChevronRight } else { Icon::ChevronDown }, 16.0, INK), Some(Message::Collapse(s)), t(if collapsed { "native.home.expand" } else { "native.home.collapse" }));
    let grip = tip(crate::ui::drag::source(container(icon(Icon::Grip, 16.0, MUTED)).padding(S1), i), t("home.drag_to_reorder"));
    let mut head = row![grip, up, down, fold, themed_icon(glyph_icon, 18.0, accent), heading(t(title_id)).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
    if !collapsed {
        head = head.push(match s {
            Section::Streams => streams_tabs(state, shared),
            Section::News => {
                let on = state.show_shop;
                chip(t(if on { "home.hide_shop_offers" } else { "home.show_shop_offers" }), on, Message::ShopOffers)
            }
            Section::Rotations => line(Icon::Clock, row![label(t("home.trove_time")), bold(Zone::trove().format(state.now, "%H:%M"))].spacing(S1).align_y(Alignment::Center).into()),
        });
    }
    let mut col = column![head].spacing(S4);
    if !collapsed {
        col = col.push(match s {
            Section::Streams => streams(state),
            Section::News => news(state),
            Section::Rotations => rotations(state),
        });
    }
    crate::ui::drag::target(card(col), move |key, y| {
        let from = *Section::DEFAULT.get(key)?;
        (from != s).then_some(Message::DropSection(from, s, y >= 0.5))
    })
    .into()
}

fn streams_tabs<'a>(state: &'a State, shared: &'a Shared) -> El<'a> {
    let mut tabs = Vec::new();
    if shared.language == "zh_CN" {
        tabs.push((Platform::Bilibili, Some(Icon::BiliBili), "BiliBili".to_string()));
    }
    tabs.push((Platform::YouTube, Some(Icon::YouTube), "YouTube".to_string()));
    tabs.push((Platform::Twitch, Some(Icon::Twitch), "Twitch".to_string()));
    segmented(tabs, state.tab, Message::Tab)
}

fn platform_feed(state: &State) -> (&Feed<Media>, &'static str) {
    match state.tab {
        Platform::YouTube => (&state.youtube, "YouTube"),
        Platform::Twitch => (&state.twitch, "Twitch"),
        Platform::Bilibili => (&state.bilibili, "BiliBili"),
    }
}

fn streams<'a>(state: &'a State) -> El<'a> {
    let (feed, platform) = platform_feed(state);
    let disclaimer = label(tf("home.results_are_pulled_from_platform_search_516ec8", &[("platform", &t(platform))]));
    let content: El<'a> = if feed.loading && feed.data.is_empty() {
        loading_state(t("home.fetching_content"))
    } else if feed.data.is_empty() {
        match &feed.error {
            Some(e) => empty_row(Icon::Warning, e.clone(), true),
            None => empty_row(Icon::Image, t("home.no_content_available_right_now_check_bac_a102d0"), false),
        }
    } else {
        carousel(Carousel::Streams, STREAMS_ID, feed.data.iter().map(|m| stream_card(m, state.now)).collect(), 260.0)
    };
    column![disclaimer, content].spacing(S3).into()
}

fn stream_card<'a>(m: &'a Media, now: i64) -> El<'a> {
    let badge_text = match (m.viewers, m.published) {
        (Some(v), _) => format!("LIVE {}", model::grouped(v as f64)),
        (None, Some(p)) => model::time_ago(p, now),
        (None, None) => String::new(),
    };
    let tone = if m.viewers.is_some() { PillTone::Danger } else { PillTone::Neutral };
    let thumb = stack![
        image_fit(&Src::Remote(m.thumb.clone()), STREAM_W, STREAM_W * 9.0 / 16.0, ContentFit::Cover),
        container(container(badge(badge_text, tone)).style(|_| container::Style { background: Some(Background::Color(alpha(PAGE, 0.85))), border: border(Color::TRANSPARENT, RADIUS_PILL), ..Default::default() })).padding(S2).align_right(STREAM_W)
    ];
    let mut who = row![label(m.channel.clone())].spacing(S1).align_y(Alignment::Center);
    if m.verified {
        who = who.push(tip(icon(Icon::CircleCheck, 13.0, SUCCESS), t("home.verified")));
    }
    let info = column![container(bold(m.title.clone()).size(FS_LABEL + 1.0)).height(40).clip(true), who].spacing(S1).padding([S2, S3]);
    let c = container(column![thumb, info]).width(STREAM_W).clip(true).style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_SURFACE), ..Default::default() });
    clickable(c, Some(Message::Open(m.url.clone())))
}

fn news<'a>(state: &'a State) -> El<'a> {
    let mut col = Column::new().spacing(S3);
    let cats = model::news_categories(&state.news.data, state.show_shop);
    if !cats.is_empty() {
        let mut chips = vec![chip(t("home.all"), state.category == "all", Message::Category("all".into()))];
        for (c, n) in cats {
            chips.push(chip(format!("{}  {n}", t(&c)), state.category == c, Message::Category(c.clone())));
        }
        col = col.push(wrap(chips));
    }
    let items = model::filtered_news(&state.news.data, state.show_shop, &state.category);
    col = col.push(if state.news.loading {
        loading_state(t("home.loading_trove_news"))
    } else if state.news.error.is_some() {
        empty_row(Icon::Warning, t("home.failed_to_fetch_trove_news"), true)
    } else if items.is_empty() {
        empty_row(Icon::Book, t(if state.category == "all" { "home.no_news_articles_are_available_right_now" } else { "home.no_news_articles_match_this_filter" }), false)
    } else {
        carousel(Carousel::News, NEWS_ID, items.into_iter().map(|a| news_card(a, state.now)).collect(), 320.0)
    });
    col.into()
}

fn news_card<'a>(a: &'a super::api::Article, now: i64) -> El<'a> {
    let src = match a.image.as_deref().filter(|s| !s.is_empty()) {
        Some(u) => Src::Remote(u.to_string()),
        None => Src::Bundled("assets/images/no_preview.png".into()),
    };
    let mut pic = stack![image_fit(&src, NEWS_W, 150.0, ContentFit::Cover)];
    if let Some(c) = a.category.as_deref().filter(|c| !c.is_empty()) {
        pic = pic.push(container(container(pill(t(c), PillTone::Accent)).style(|_| container::Style { background: Some(Background::Color(alpha(PAGE, 0.85))), border: border(Color::TRANSPARENT, RADIUS_PILL), ..Default::default() })).padding(S2));
    }
    let when = a.published_at.as_deref().and_then(model::parse_time).map(|p| model::time_ago(p, now)).unwrap_or_default();
    let meta = row![line(Icon::Clock, label(when).into()), label(a.author.clone().unwrap_or_default())].spacing(S3).align_y(Alignment::Center);
    let info = column![
        meta,
        container(heading(a.title.clone()).size(FS_BODY + 1.0)).height(44).clip(true),
        container(label(a.summary.clone().unwrap_or_default())).height(54).clip(true),
        row![label(t("home.read_article")).style(|theme: &Theme| iced::widget::text::Style { color: Some(accent(theme)) }), themed_icon(Icon::External, 13.0, accent)].spacing(S1).align_y(Alignment::Center)
    ]
    .spacing(S2)
    .padding([S2, S3]);
    let c = container(column![pic, info]).width(NEWS_W).clip(true).style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_SURFACE), ..Default::default() });
    clickable(c, a.url.clone().filter(|u| !u.is_empty()).map(Message::Open))
}

fn rotations<'a>(state: &'a State) -> El<'a> {
    responsive(move |size: Size| {
        let left = rotations_left(state);
        let right = rotations_right(state);
        if size.width < 820.0 {
            column![left, right].spacing(SURFACE_GAP).into()
        } else {
            row![container(left).width(Length::FillPortion(1)), container(right).width(Length::FillPortion(1))].spacing(SURFACE_GAP).into()
        }
    })
    .height(Length::Shrink)
    .into()
}

fn sub_heading<'a>(i: Icon, id: &str) -> El<'a> {
    row![themed_icon(i, 16.0, accent), bold(t(id))].spacing(S2).align_y(Alignment::Center).into()
}

fn rotations_left<'a>(state: &'a State) -> El<'a> {
    let mut col = column![sub_heading(Icon::Star, "home.active_buffs")].spacing(S3);
    if !state.rotations_loaded {
        col = col.push(loading_state(t("home.fetching_server_data")));
    } else {
        if let Some(s) = &state.rotations.server {
            col = col.push(buff_card(&s.daily, true)).push(buff_card(&s.weekly, false));
        }
        if let Some(c) = &state.chaos {
            col = col.push(chaos_card(state, c));
        }
    }
    col = col.push(Space::new().height(S2)).push(sub_heading(Icon::Bell, "home.community_events"));
    let ev = &state.events;
    col = col.push(if ev.loading && ev.data.is_empty() {
        loading_state(t("home.loading_trovesaurus_calendar"))
    } else if ev.error.is_some() {
        empty_row(Icon::Warning, t("home.failed_to_fetch_events_from_trovesaurus"), true)
    } else if ev.data.is_empty() {
        empty_row(Icon::Bell, t("home.no_community_events_scheduled_right_now"), false)
    } else {
        Column::with_children(ev.data.iter().map(|e| event_card(e, state.now, state.zone()))).spacing(S2).into()
    });
    col.into()
}

fn buff_card<'a>(b: &'a super::api::Buff, daily: bool) -> El<'a> {
    let hue = rgb(model::hex(&b.color));
    let title_text = if daily { tf("home.daily_name", &[("name", &t(&b.name))]) } else { tf("home.weekly_name", &[("name", &t(&b.name))]) };
    let mut head = row![].spacing(S2).align_y(Alignment::Center);
    if let Some(u) = b.icon.as_ref().filter(|u| !u.is_empty()) {
        head = head.push(image(&Src::Remote(u.clone()), 24.0, 24.0));
    }
    head = head.push(bold(format!("{} {title_text}", b.emoji).trim().to_string()));
    let head: El<'a> = match b.banner.as_ref().filter(|u| !u.is_empty()).map(|u| images::look(&Src::Remote(u.clone()))) {
        Some(images::Look::Ready(h)) => {
            let shade = iced::gradient::Linear::new(iced::Degrees(90.0)).add_stop(0.0, Color::from_rgba(0.0, 0.0, 0.0, 0.9)).add_stop(0.2, Color::from_rgba(0.0, 0.0, 0.0, 0.9)).add_stop(1.0, Color::from_rgba(0.0, 0.0, 0.0, 0.1));
            let shade = container(Space::new()).width(Length::Fill).height(Length::Fill).style(move |_| container::Style { background: Some(Background::Gradient(shade.into())), ..Default::default() });
            let art = iced::widget::image(h).width(Length::Fill).height(Length::Fill).content_fit(iced::ContentFit::Cover);
            container(stack![art, shade, container(head).padding([S2, S3]).height(Length::Fill).align_y(Alignment::Center)]).height(42).clip(true).into()
        }
        _ => head.into(),
    };
    let list = |items: &[String]| Column::with_children(items.iter().map(|s| label(format!("- {}", t(s))).color(INK).into())).spacing(2);
    let content: El<'a> = if daily {
        let normal = b.normal_buffs.as_deref().unwrap_or(&b.buffs);
        let premium = b.premium_buffs.as_deref().unwrap_or(&b.buffs);
        row![
            column![row![icon(Icon::Crown, 12.0, MUTED), micro(t("native.home.basic"), MUTED)].spacing(S1).align_y(Alignment::Center), list(normal)].spacing(S1).width(Length::FillPortion(1)),
            column![row![icon(Icon::Crown, 12.0, WARNING), micro(t("common.patron"), WARNING)].spacing(S1).align_y(Alignment::Center), list(premium)].spacing(S1).width(Length::FillPortion(1))
        ]
        .spacing(S3)
        .into()
    } else {
        list(&b.buffs).into()
    };
    tinted(column![head, content].spacing(S2), alpha(hue, 0.6), PANEL).into()
}

fn chaos_card<'a>(state: &'a State, c: &'a super::api::Chaos) -> El<'a> {
    let cc = model::chaos_card(c, state.now);
    let mut name = row![bold(t(&cc.name))].spacing(S2).align_y(Alignment::Center);
    if cc.unknown {
        name = name.push(tip(icon(Icon::Warning, 14.0, WARNING), t("home.we_dont_know_the_item_yet")));
    }
    let content = row![image(&Src::Remote(cc.icon_url.clone()), 40.0, 40.0), column![name, line(Icon::Clock, chaos_time(&cc.time, state.now))].spacing(S1).width(Length::Fill)].spacing(S3).align_y(Alignment::Center);
    let press = cc.identifier.as_ref().map(|i| Message::Open(format!("https://trovesaurus.com/{i}")));
    let el = clickable(tinted(content, alpha(rgb(0xffb74d), 0.5), PANEL), press.clone());
    match press {
        Some(_) => tip(el, tf("home.name_click_to_view_on_trovesaurus", &[("name", &t(&cc.name))])),
        None => el,
    }
}

fn event_card<'a>(e: &'a super::api::CommunityEvent, now: i64, zone: Zone) -> El<'a> {
    let start = model::int_of(&e.startdate).unwrap_or(0);
    let end = model::int_of(&e.enddate).unwrap_or(0);
    let (status, tone) = if now < start {
        (tf("home.starts_in_time", &[("time", &model::countdown(start, now))]), PillTone::Accent)
    } else if now < end {
        (tf("home.ends_in_time", &[("time", &model::countdown(end, now))]), PillTone::Success)
    } else {
        (t("home.ended"), PillTone::Neutral)
    };
    let img = e.image.as_deref().filter(|s| !s.is_empty()).or(e.icon.as_deref().filter(|s| !s.is_empty())).unwrap_or(SAGE).to_string();
    let mut name = row![bold(t(&e.name))].spacing(S2).align_y(Alignment::Center);
    if let Some(c) = e.category.as_deref().filter(|c| !c.is_empty()) {
        name = name.push(pill(t(c), PillTone::Neutral));
    }
    let dates = row![line(Icon::Calendar, label(format!("{} - {}", zone.format(start, model::SHORT_DATE), zone.format(end, model::SHORT_DATE))).into()), badge(status, tone)].spacing(S3).align_y(Alignment::Center);
    let mut content = row![image(&Src::Remote(img), 44.0, 44.0), column![name, dates].spacing(S1).width(Length::Fill)].spacing(S3).align_y(Alignment::Center);
    let url = e.url.clone().filter(|u| !u.is_empty());
    if url.is_some() {
        content = content.push(icon(Icon::External, 14.0, MUTED));
    }
    clickable(tinted(content, HAIRLINE, PANEL).padding([10, 12]), url.map(Message::Open))
}

fn rotations_right<'a>(state: &'a State) -> El<'a> {
    let spotlight = clickable(
        tinted(
            row![
                icon(Icon::Calendar, 22.0, INK),
                column![bold(t("home.yearly_rotation_calendar")), label(t("home.see_the_full_merchant_and_buff_timeline_001166"))].spacing(2).width(Length::Fill),
                row![body(t("common.open")), icon(Icon::ChevronRight, 14.0, INK)].spacing(S1).align_y(Alignment::Center)
            ]
            .spacing(S3)
            .align_y(Alignment::Center),
            HAIRLINE,
            RAISED,
        ),
        Some(Message::Calendar),
    );
    let mut col = column![sub_heading(Icon::Cubes, "home.merchants_schedules"), spotlight].spacing(S3);
    if state.rotations_loaded {
        let cards = state.cards();
        let els: Vec<El<'a>> = cards.into_iter().map(merchant_card).collect();
        let mut grid = Column::new().spacing(S3);
        let mut it = els.into_iter();
        loop {
            match (it.next(), it.next()) {
                (Some(a), Some(b)) => grid = grid.push(row![container(a).width(Length::FillPortion(1)), container(b).width(Length::FillPortion(1))].spacing(S3)),
                (Some(a), None) => grid = grid.push(row![container(a).width(Length::FillPortion(1)), Space::new().width(Length::FillPortion(1))].spacing(S3)),
                _ => break,
            }
        }
        col = col.push(grid);
    }
    col.into()
}

fn merchant_card<'a>(c: Card) -> El<'a> {
    let hue = rgb(c.color);
    let ink = if c.active { INK } else { MUTED };
    let tone = if c.active { PillTone::Success } else { PillTone::Neutral };
    let mut name = Row::new().spacing(S2).align_y(Alignment::Center).push(bold(t(&c.name)).color(ink)).push(pill(t(c.status), tone));
    if c.urgent {
        name = name.push(pill(t("home.leaves_soon"), PillTone::Danger));
    }
    let mut info = column![name, line(Icon::Clock, rich(&c.time, FS_LABEL, MUTED))].spacing(S1).width(Length::Fill);
    if !c.biomes.is_empty() {
        info = info.push(wrap(c.biomes.iter().map(|b| biome_pill(b, t(&b.final_name))).collect()));
    }
    let content = row![icon_tile(icon(card_icon(c.id), 18.0, hue), hue), info].spacing(S3).align_y(Alignment::Start);
    let edge = if c.urgent { DANGER } else { alpha(hue, if c.active { 0.55 } else { 0.25 }) };
    let el = tinted(content, edge, PANEL);
    if c.kind == CardKind::D15 {
        tip(clickable(el, Some(Message::D15)), t("home.click_to_see_upcoming_schedule"))
    } else {
        el.into()
    }
}

// --- Dialogs -----------------------------------------------------------------------------

fn bounded<'a>(content: impl Into<El<'a>>, height: f32) -> El<'a> {
    container(scroll(container(content).padding(Padding { right: S3, ..Padding::ZERO }))).max_height(height).into()
}

fn list_dialog<'a>(m: &'a ListModal) -> El<'a> {
    let hue = rgb(m.color);
    let body_el: El<'a> = if m.loading {
        loading_state(t("home.loading_rotations"))
    } else if let Some(p) = &m.problem {
        empty_row(Icon::Warning, p.clone(), true)
    } else {
        bounded(Column::with_children(m.rows.iter().map(|r| list_row(r, hue))).spacing(S2), 560.0)
    };
    dialog(m.title.clone(), Some(m.glyph), body_el, vec![], Message::Close, 620.0)
}

fn list_row<'a>(r: &'a ListRow, hue: Color) -> El<'a> {
    let mut time = column![bold(r.label.clone()).color(if r.next { hue } else { INK })].spacing(2).width(150);
    time = time.push(if r.active { label(t("home.active_now")).color(hue).into() } else if r.time.is_empty() { Space::new().into() } else { line(Icon::Clock, label(r.time.clone()).into()) });
    let content: El<'a> = match &r.body {
        RowBody::Buff { emoji, name, buffs } => column![bold(format!("{emoji} {name}").trim().to_string())].extend(buffs.iter().map(|b| label(format!("- {b}")).into())).spacing(2).into(),
        RowBody::Times { phase, start, end } => {
            let mut c = Column::new().spacing(2);
            if let Some((p, color)) = phase {
                c = c.push(bold(p.clone()).color(rgb(*color)));
            }
            c.push(row![icon(Icon::ChevronRight, 12.0, INK), label(start.clone()).color(INK)].spacing(S1).align_y(Alignment::Center))
                .push(row![icon(Icon::SignOut, 12.0, MUTED), label(end.clone())].spacing(S1).align_y(Alignment::Center))
                .into()
        }
        RowBody::Biomes(list) => wrap(list.iter().map(|b| biome_pill(b, t(&b.final_name))).collect()),
    };
    let edge = r.edge.map(rgb).unwrap_or(HAIRLINE);
    tinted(row![time, container(content).width(Length::Fill)].spacing(S3).align_y(Alignment::Center), edge, if r.active { PANEL } else { RAISED }).padding([10, 12]).into()
}

fn d15_dialog<'a>(state: &'a State) -> El<'a> {
    let Some(Overlay::D15 { grid, rows, cols, slots, all, real_names }) = &state.overlay else { return Space::new().into() };
    let Some(d15) = &state.rotations.d15 else { return Space::new().into() };
    let green = rgb(0x4caf50);
    let now = state.now;
    let tools = row![chip(t("home.toggle_biome_names"), *real_names, Message::D15Names), chip(t("home.expand_collapse_all"), *all, Message::D15All)].spacing(S2);
    let slot_w = 132.0;
    let mut table = Column::new().spacing(S2);
    let mut head = Row::new().spacing(S2).push(Space::new().width(110));
    for (c, l) in grid.cols.iter().enumerate() {
        head = head.push(tip(clickable(container(label(l.clone()).color(INK)).width(slot_w).center_x(slot_w), Some(Message::D15Col(c))), t("home.click_to_toggle_column")));
    }
    table = table.push(head);
    for (r, (day, cells)) in grid.rows.iter().enumerate() {
        let mut line_el = Row::new().spacing(S2).align_y(Alignment::Start);
        line_el = line_el.push(tip(clickable(container(bold(day.clone()).size(FS_LABEL)).width(110).padding([6, 0]), Some(Message::D15Row(r))), t("home.click_to_toggle_row")));
        for (c, cell) in cells.iter().enumerate() {
            let Some(k) = cell else {
                line_el = line_el.push(Space::new().width(slot_w));
                continue;
            };
            let rot = &d15.rotations[*k];
            let open = slots[r][c] || cols[c] || rows[r] || *all;
            let current = now >= rot.start && now < rot.end;
            let passed = now >= rot.end && r == 0;
            let name_of = |b: &model::Biome| t(if *real_names { &b.name } else { &b.final_name });
            let inner: El<'a> = if open {
                Column::with_children(rot.biomes.iter().map(|b| biome_pill(b, name_of(b)))).spacing(S1).into()
            } else {
                Row::with_children(rot.biomes.iter().map(|b| tip(image(&Src::Bundled(format!("assets/images/biomes/{}.png", b.icon)), 16.0, 16.0), tf("home.biome_name", &[("name", &name_of(b))])))).spacing(S2).into()
            };
            let toggle = icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, 12.0, MUTED);
            let edge = if current { green } else { HAIRLINE };
            let fill = if passed { alpha(RAISED, 0.4) } else { RAISED };
            let cell_el = container(column![inner, toggle].spacing(S1).align_x(Alignment::Center)).width(slot_w).padding(S2).center_x(slot_w).style(move |_| container::Style { background: Some(Background::Color(fill)), border: border(edge, RADIUS_CONTROL), ..Default::default() });
            line_el = line_el.push(clickable(cell_el, Some(Message::D15Slot(r, c))));
        }
        table = table.push(line_el);
    }
    let grid_el = scrollable(table).direction(scrollable::Direction::Both { vertical: scrollable::Scrollbar::new().width(6).scroller_width(6), horizontal: scrollable::Scrollbar::new().width(6).scroller_width(6) }).height(Length::Shrink);
    let content = column![tools, container(grid_el).max_height(560)].spacing(S3);
    dialog(t("home.upcoming_d15_biomes"), Some(Icon::Globe), content, vec![], Message::Close, 1240.0)
}

fn calendar_dialog<'a>(state: &'a State) -> El<'a> {
    let left = row![
        tip(button(Kind::Secondary, None, t("home.today"), Some(Message::CalToday)), t("home.jump_to_today")),
        segmented(vec![(Filter::Full, None, t("home.full")), (Filter::Now, None, t("home.now")), (Filter::Next, None, t("home.next_24h"))], state.cal_filter, Message::CalFilter)
    ]
    .spacing(S3)
    .align_y(Alignment::Center);
    let right = row![label(t("home.drag_to_pan_timeline_mouse_wheel_to_scro_32c218")), segmented(vec![(false, None, t("home.local_time")), (true, None, t("common.trove_time"))], state.trove_time, Message::CalTrove)].spacing(S3).align_y(Alignment::Center);
    let toolbar = row![left, Space::new().width(Length::Fill), right].align_y(Alignment::Center);
    let jumps = row![
        chip("Corruxion".into(), false, Message::CalJump("corruxion")),
        chip("Fluxion".into(), false, Message::CalJump("fluxion")),
        chip(t("home.mana"), false, Message::CalJump("mana")),
        chip("Stampy".into(), false, Message::CalJump("stampy"))
    ]
    .spacing(S2);
    let body_el: El<'a> = match &state.cal_events {
        None => loading_state(t("native.loading")),
        Some(Err(_)) => empty_row(Icon::Warning, t("home.error_loading_calendar_data"), true),
        Some(Ok(_)) => {
            let tl = Timeline {
                cal: &state.cal,
                rows: model::filtered(&state.cal, state.cal_filter, state.now),
                now_px: model::now_px(&state.cal, state.now),
                zone: state.zone(),
                scroll: &state.cal_scroll,
                width: &state.cal_width,
                center: &state.cal_center,
            };
            container(calendar::timeline(tl)).width(Length::Fill).style(|_| container::Style { border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() }).into()
        }
    };
    let content = column![toolbar, jumps, body_el].spacing(S3).width(Length::Fill);
    dialog(t("home.yearly_rotation_calendar"), Some(Icon::List), content, vec![], Message::Close, 1240.0)
}

fn giveaway_dialog<'a>(state: &'a State) -> El<'a> {
    let (open, upcoming, ended) = giveaway_lists(state);
    let mut col = Column::new().spacing(S4);
    if state.signed_in == Some(false) {
        col = col.push(clickable(
            tinted(row![icon(Icon::Info, 16.0, MUTED), body(t("home.giveaways.signin_hint")).width(Length::Fill), button(Kind::Secondary, None, t("home.giveaways.sign_in"), Some(Message::SignIn))].spacing(S2).align_y(Alignment::Center), HAIRLINE, RAISED),
            Some(Message::SignIn),
        ));
    }
    let section_el = |id: &str, n: usize, feed: &Feed<super::api::Giveaway>, empty: &str, rows: Vec<El<'a>>| -> El<'a> {
        let head = row![bold(t(id)), badge(n.to_string(), PillTone::Neutral)].spacing(S2).align_y(Alignment::Center);
        let content: El<'a> = if feed.loading {
            loading_state(t("home.giveaways.loading"))
        } else if feed.error.is_some() {
            empty_row(Icon::Warning, t("home.giveaways.error"), true)
        } else if rows.is_empty() {
            label(t(empty)).into()
        } else {
            Column::with_children(rows).spacing(S2).into()
        };
        column![head, content].spacing(S2).into()
    };
    let open_rows = open.iter().map(|g| give_row(state, g, GiveKind::Open)).collect();
    let up_rows = upcoming.iter().map(|g| give_row(state, g, GiveKind::Upcoming)).collect();
    let end_rows = ended.iter().map(|g| give_row(state, g, GiveKind::Ended)).collect();
    col = col
        .push(section_el("home.giveaways.section_open_now", open.len(), &state.giveaways, "home.giveaways.no_ongoing", open_rows))
        .push(section_el("home.giveaways.section_upcoming", upcoming.len(), &state.upcoming, "home.giveaways.no_upcoming", up_rows))
        .push(section_el("home.giveaways.section_recently_ended", ended.len(), &state.ended, "home.giveaways.no_recent", end_rows));
    dialog(t("home.giveaways.title"), None, bounded(col, 600.0), vec![], Message::Close, 680.0)
}

#[derive(Clone, Copy, PartialEq)]
enum GiveKind {
    Open,
    Upcoming,
    Ended,
}

fn give_row<'a>(state: &'a State, g: &Give, kind: GiveKind) -> El<'a> {
    let mut titles = column![bold(g.prize.clone())].spacing(2);
    if !g.title.is_empty() && g.title != g.prize {
        titles = titles.push(label(g.title.clone()));
    }
    let mut col = column![row![icon_tile(icon(Icon::Gift, 16.0, WARNING), WARNING), titles].spacing(S3).align_y(Alignment::Center)].spacing(S2);
    if !g.description.is_empty() {
        col = col.push(body(g.description.clone()).color(MUTED));
    }
    let entries = tf("home.giveaways.entries_count", &[("count", &model::grouped(g.entries as f64))]);
    let meta: Vec<El<'a>> = match kind {
        GiveKind::Open => vec![
            tip(badge(entries, PillTone::Neutral), t("home.giveaways.entry_count_title")),
            tip(badge(g.odds.clone(), PillTone::Neutral), t("home.giveaways.odds_title")),
            badge(if g.ends > 0 { tf("home.ends_in_time", &[("time", &model::countdown(g.ends, state.now))]) } else { String::new() }, if g.urgent { PillTone::Danger } else { PillTone::Neutral }),
        ],
        GiveKind::Upcoming => vec![badge(if g.starts > 0 { tf("home.giveaways.starts_in_time", &[("time", &model::countdown(g.starts, state.now))]) } else { String::new() }, PillTone::Accent)],
        GiveKind::Ended => vec![
            match &g.winner {
                Some(w) => badge(tf("home.giveaways.winner_name", &[("name", w)]), PillTone::Success),
                None => badge(t("home.giveaways.no_winner"), PillTone::Neutral),
            },
            badge(entries, PillTone::Neutral),
        ],
    };
    col = col.push(wrap(meta));
    let time = |id: &str, ts: i64| row![label(t(id)), label(model::giveaway_time(ts)).color(INK)].spacing(S1);
    let times = if kind == GiveKind::Ended { column![time("home.giveaways.ended_at", g.ends)] } else { column![time("home.giveaways.starts_at", g.starts), time("home.giveaways.ends_at", g.ends)] };
    col = col.push(times.spacing(2));
    if kind == GiveKind::Open {
        let entered = state.entered.contains(&g.id);
        let joining = state.joining.as_deref() == Some(g.id.as_str());
        col = col.push(match state.signed_in {
            Some(true) if entered => button(Kind::Secondary, Some(Icon::CircleCheck), t("home.giveaways.entered"), None),
            Some(true) => button(Kind::Primary, None, t("home.giveaways.join_button"), (!joining).then(|| Message::Join(g.id.clone()))),
            _ => button(Kind::Secondary, Some(Icon::User), t("home.giveaways.signin_to_enter"), Some(Message::SignIn)),
        });
    }
    let edge = if g.urgent && kind == GiveKind::Open { DANGER } else { HAIRLINE };
    tinted(col, edge, RAISED).into()
}
