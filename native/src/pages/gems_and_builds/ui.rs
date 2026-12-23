//! Small pieces the four tabs share.

use iced::font::Weight;
use iced::widget::{button as ibutton, column, container, row, tooltip};
use iced::{Alignment, Background, Color, Element, Length, Shadow, Vector};

use crate::ui::icons::Icon;
use crate::ui::images::{self, Look, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

/// A card whose content scrolls, with the scrollbar in the card's right padding.
pub fn scroll_card<'a, M: 'a>(content: impl Into<El<'a, M>>, footer: Option<El<'a, M>>, title: Option<String>) -> El<'a, M> {
    let inset = iced::Padding { right: SURFACE_PADDING, ..Default::default() };
    let mut col = column![].spacing(S3);
    if let Some(title) = title {
        col = col.push(heading(title));
    }
    col = col.push(scroll(container(content).padding(inset)));
    if let Some(footer) = footer {
        col = col.push(container(footer).padding(inset));
    }
    card(col).padding(iced::Padding { right: 0.0, ..iced::Padding::new(SURFACE_PADDING) }).height(Length::Fill).into()
}

/// A select over `options` showing the one whose key is `current`.
pub fn choose<'a, M: Clone + 'a>(options: Vec<Choice>, current: &str, f: impl Fn(String) -> M + 'a) -> El<'a, M> {
    choice_select(options, current, Length::Fill, f)
}

fn floating<'a, M: 'a>(content: impl Into<El<'a, M>>) -> container::Container<'a, M> {
    container(content).padding([6, 10]).max_width(340).style(|_| container::Style {
        background: Some(Background::Color(RAISED)),
        border: border(HAIRLINE, RADIUS_CONTROL),
        shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.32), offset: Vector::new(0.0, 12.0), blur_radius: 28.0 },
        text_color: Some(INK),
        ..Default::default()
    })
}

/// The info glyph with its hint in a tooltip, where the web toggles a note.
pub fn help<'a, M: 'a>(hint: String) -> El<'a, M> {
    tooltip(icon(Icon::Info, 14.0, MUTED), floating(label(hint).color(INK)), tooltip::Position::Bottom).gap(4).into()
}

/// `content` with a rich hover card.
pub fn hover<'a, M: 'a>(content: impl Into<El<'a, M>>, card: impl Into<El<'a, M>>) -> El<'a, M> {
    tooltip(content, floating(card), tooltip::Position::FollowCursor).into()
}

/// A field caption, optionally with a hint.
pub fn caption<'a, M: 'a>(text_: String, hint: Option<String>) -> El<'a, M> {
    let mut r = row![label(text_)].spacing(S1).align_y(Alignment::Center);
    if let Some(h) = hint {
        r = r.push(help(h));
    }
    r.into()
}

/// A section heading inside a card.
pub fn head<'a, M: 'a>(glyph: Icon, text_: String) -> El<'a, M> {
    row![icon(glyph, 16.0, MUTED), heading(text_)].spacing(S2).align_y(Alignment::Center).into()
}

/// A labelled control stacked 4px under its caption.
pub fn labelled<'a, M: 'a>(cap: El<'a, M>, control: impl Into<El<'a, M>>) -> El<'a, M> {
    column![cap, control.into()].spacing(S1).width(Length::Fill).into()
}

/// A metric chip: a glyph and its text on a raised pill.
pub fn chip<'a, M: 'a>(glyph: Option<Icon>, text_: String) -> El<'a, M> {
    let mut r = row![].spacing(S1).align_y(Alignment::Center);
    if let Some(g) = glyph {
        r = r.push(icon(g, 13.0, MUTED));
    }
    r = r.push(label(text_).color(INK));
    container(r).padding([4, 10]).style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_PILL), ..Default::default() }).into()
}

/// A stat tile: its name in label type over the value.
pub fn stat<'a, M: 'a>(name: String, value: String) -> El<'a, M> {
    container(column![label(name), text(value, FS_HEADING, INK, Weight::Bold)].spacing(2))
        .padding([S2, S3])
        .style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() })
        .into()
}

/// An inset well inside a card.
pub fn well<'a, M: 'a>(content: impl Into<El<'a, M>>) -> container::Container<'a, M> {
    container(content).padding(S3).width(Length::Fill).style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() })
}

/// A highlighted well: the current best, in an accent tint.
pub fn best_well<'a, M: 'a>(content: impl Into<El<'a, M>>) -> container::Container<'a, M> {
    container(content).padding(S3).width(Length::Fill).style(|theme| {
        let a = accent(theme);
        container::Style { background: Some(Background::Color(alpha(a, 0.08))), border: border(alpha(a, 0.45), RADIUS_SURFACE), ..Default::default() }
    })
}

/// A bundled image, falling back through `fallbacks` when one cannot be read.
pub fn picture<'a, M: 'a>(paths: &[String], w: f32, h: f32) -> El<'a, M> {
    for (i, p) in paths.iter().enumerate() {
        let src = Src::Bundled(p.clone());
        if i + 1 < paths.len() && matches!(images::look(&src), Look::Failed) {
            continue;
        }
        return images::image(&src, w, h);
    }
    iced::widget::Space::new().width(w).height(h).into()
}

/// A plain clickable surface with no chrome of its own.
pub fn plain<'a, M: Clone + 'a>(content: impl Into<El<'a, M>>, on_press: Option<M>) -> ibutton::Button<'a, M> {
    ibutton(content).padding(0).on_press_maybe(on_press).style(|_, _| ibutton::Style { background: None, text_color: INK, border: border(Color::TRANSPARENT, 0.0), shadow: Shadow::default(), snap: true })
}

/// A previous or next arrow; the shared icon set has only a right chevron, so back turns it.
pub fn step_button<'a, M: Clone + 'a>(back: bool, on_press: Option<M>) -> El<'a, M> {
    let enabled = on_press.is_some();
    let turn = if back { std::f32::consts::PI } else { 0.0 };
    let glyph = iced::widget::svg(Icon::ChevronRight.handle())
        .width(16)
        .height(16)
        .rotation(iced::Rotation::Floating(iced::Radians(turn)))
        .style(move |_, _| iced::widget::svg::Style { color: Some(if enabled { INK } else { alpha(MUTED, 0.4) }) });
    ibutton(container(glyph).center(Length::Fill))
        .width(CONTROL_HEIGHT)
        .height(CONTROL_HEIGHT)
        .padding(0)
        .on_press_maybe(on_press)
        .style(|_, status| ibutton::Style {
            background: matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed).then_some(Background::Color(RAISED)),
            text_color: INK,
            border: border(HAIRLINE, RADIUS_CONTROL),
            shadow: Shadow::default(),
            snap: true,
        })
        .into()
}

/// A table row: cells laid out by width portion, right aligned unless `left`.
pub fn cells<'a, M: 'a>(items: Vec<(El<'a, M>, u16, bool)>) -> El<'a, M> {
    let mut r = row![].spacing(S3).align_y(Alignment::Center);
    for (el, portion, left) in items {
        let c = container(el).width(Length::FillPortion(portion));
        r = r.push(if left { c.align_left(Length::FillPortion(portion)) } else { c.align_right(Length::FillPortion(portion)) });
    }
    r.into()
}

pub fn into<'a, M: 'a>(e: impl Into<Element<'a, M>>) -> El<'a, M> {
    e.into()
}
