//! Page-local pieces: buttons with a count badge, a drop-down at a chosen width, the browse
//! card shell and the pager.

use iced::font::Weight;
use iced::widget::{button as ibutton, container, row, svg, Space};
use iced::{Alignment, Background, Color, Length, Padding, Shadow, Theme};

use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::{body, select_width, text, tip, Choice, El, Kind, PillTone};

pub fn glyph<'a, M: 'a>(g: Icon, size: f32, color: impl Fn(&Theme) -> Color + 'a) -> El<'a, M> {
    svg(g.handle()).width(size).height(size).style(move |theme, _| svg::Style { color: Some(color(theme)) }).into()
}

fn lift(c: Color, by: f32) -> Color {
    Color { r: c.r + (1.0 - c.r) * by, g: c.g + (1.0 - c.g) * by, b: c.b + (1.0 - c.b) * by, a: c.a }
}

/// The shared button look, for buttons that carry a page-local glyph.
pub fn style(kind: Kind, theme: &Theme, status: ibutton::Status) -> ibutton::Style {
    let a = accent(theme);
    let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
    let (bg, ink, edge) = match kind {
        Kind::Primary => (if hot { lift(a, 0.12) } else { a }, accent_ink(theme), Color::TRANSPARENT),
        Kind::Secondary => (if hot { lift(RAISED, 0.06) } else { RAISED }, INK, if hot { a } else { HAIRLINE }),
        Kind::Ghost => (if hot { alpha(RAISED, 0.6) } else { Color::TRANSPARENT }, if hot { INK } else { MUTED }, if hot { a } else { Color::TRANSPARENT }),
        Kind::Danger => (alpha(DANGER, if hot { 0.20 } else { 0.12 }), DANGER_INK, alpha(DANGER, if hot { 0.55 } else { 0.35 })),
    };
    let disabled = status == ibutton::Status::Disabled;
    let fade = |c: Color| if disabled { alpha(c, c.a * 0.5) } else { c };
    ibutton::Style { background: Some(Background::Color(fade(bg))), text_color: fade(ink), border: border(fade(edge), RADIUS_CONTROL), shadow: Shadow::default(), snap: true }
}

/// A 34px button with an optional glyph and count badge.
pub fn btn<'a, M: Clone + 'a>(kind: Kind, g: Option<Icon>, caption: String, count: Option<usize>, on_press: Option<M>) -> El<'a, M> {
    let enabled = on_press.is_some();
    let ink = move |theme: &Theme| style(kind, theme, if enabled { ibutton::Status::Active } else { ibutton::Status::Disabled }).text_color;
    let mut content = row![].spacing(S2).align_y(Alignment::Center);
    if let Some(g) = g {
        content = content.push(glyph(g, 16.0, ink));
    }
    if !caption.is_empty() {
        content = content.push(body(caption).font(weight(if kind == Kind::Primary { Weight::Semibold } else { Weight::Normal })).style(|_| iced::widget::text::Style { color: None }));
    }
    if let Some(n) = count.filter(|n| *n > 0) {
        content = content.push(
            container(text(n.to_string(), FS_LABEL, MUTED, Weight::Bold).style(|_| iced::widget::text::Style { color: None }))
                .padding([0, 6])
                .style(|_| container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.22))), border: border(Color::TRANSPARENT, RADIUS_PILL), ..Default::default() }),
        );
    }
    let pad = if kind == Kind::Primary { 20 } else { 12 };
    ibutton(container(content).height(Length::Fill).align_y(Alignment::Center))
        .height(CONTROL_HEIGHT)
        .padding(Padding::from([0, pad]))
        .on_press_maybe(on_press)
        .style(move |theme, status| style(kind, theme, status))
        .into()
}

/// A square icon button with its name as a tooltip.
pub fn ibtn<'a, M: Clone + 'a>(kind: Kind, g: Icon, name: String, on_press: Option<M>) -> El<'a, M> {
    let enabled = on_press.is_some();
    let b = ibutton(container(glyph(g, 16.0, move |theme| style(kind, theme, if enabled { ibutton::Status::Active } else { ibutton::Status::Disabled }).text_color)).center(Length::Fill))
        .width(CONTROL_HEIGHT)
        .height(CONTROL_HEIGHT)
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |theme, status| style(kind, theme, status));
    tip(b, name)
}

/// A small glyph button for the corner of a card.
pub fn corner<'a, M: Clone + 'a>(g: Icon, name: String, danger: bool, on_press: Option<M>) -> El<'a, M> {
    let b = ibutton(container(glyph(g, 14.0, move |_| if danger { DANGER_INK } else { MUTED })).center(Length::Fill)).width(26).height(26).padding(0).on_press_maybe(on_press).style(move |theme, status| {
        let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
        let edge = if hot { if danger { alpha(DANGER, 0.55) } else { accent(theme) } } else { Color::TRANSPARENT };
        ibutton::Style { background: hot.then_some(Background::Color(alpha(RAISED, 0.8))), text_color: MUTED, border: border(edge, RADIUS_CONTROL), shadow: Shadow::default(), snap: true }
    });
    tip(b, name)
}

/// Text that reads as a link: accent on hover, no fill.
pub fn link<'a, M: Clone + 'a>(caption: String, size: f32, strong: bool, on_press: Option<M>) -> El<'a, M> {
    let w = if strong { Weight::Semibold } else { Weight::Normal };
    ibutton(text(caption, size, if strong { INK } else { MUTED }, w).wrapping(iced::widget::text::Wrapping::None).style(|_| iced::widget::text::Style { color: None }))
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |theme, status| {
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style { background: None, text_color: if hot { accent(theme) } else if strong { INK } else { MUTED }, border: border(Color::TRANSPARENT, 0.0), shadow: Shadow::default(), snap: true }
        })
        .into()
}

/// The shared drop-down at a chosen width.
pub fn pick<'a, M: Clone + 'a>(options: Vec<Choice>, key: &str, width: Length, f: impl Fn(Choice) -> M + 'a) -> El<'a, M> {
    let selected = options.iter().find(|c| c.key == key).cloned();
    select_width(options, selected, width, f)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    None,
    Accent,
    Warning,
    Danger,
}

/// The card surface for one mod in a grid; `edge` tints the border (conflicts, selection).
pub fn tile<'a, M: 'a>(content: impl Into<El<'a, M>>, edge: Edge, dim: bool) -> El<'a, M> {
    container(content)
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |theme| {
            let line = match edge {
                Edge::None => HAIRLINE,
                Edge::Accent => accent(theme),
                Edge::Warning => alpha(WARNING, 0.7),
                Edge::Danger => alpha(DANGER, 0.8),
            };
            container::Style {
                background: Some(Background::Color(if dim { alpha(PANEL, 0.7) } else { PANEL })),
                border: border(line, RADIUS_SURFACE),
                text_color: Some(INK),
                ..Default::default()
            }
        })
        .into()
}

/// The enable/disable pill-shaped button at the foot of a mod card.
pub fn status<'a, M: Clone + 'a>(caption: String, g: Icon, tone: PillTone, on_press: Option<M>) -> El<'a, M> {
    let ink = move |theme: &Theme| match tone {
        PillTone::Success => SUCCESS,
        PillTone::Danger => DANGER_INK,
        PillTone::Accent => accent(theme),
        _ => MUTED,
    };
    let content = row![glyph(g, 14.0, ink), text(caption, FS_LABEL, MUTED, Weight::Semibold).style(|_| iced::widget::text::Style { color: None })].spacing(S1).align_y(Alignment::Center);
    ibutton(container(content).height(Length::Fill).align_y(Alignment::Center))
        .height(28)
        .padding(Padding::from([0, 10]))
        .on_press_maybe(on_press)
        .style(move |theme, st| {
            let hot = matches!(st, ibutton::Status::Hovered | ibutton::Status::Pressed);
            let c = ink(theme);
            ibutton::Style { background: Some(Background::Color(alpha(c, if hot { 0.22 } else { 0.12 }))), text_color: c, border: border(alpha(c, if hot { 0.6 } else { 0.3 }), RADIUS_PILL), shadow: Shadow::default(), snap: true }
        })
        .into()
}

/// Previous, "Page x of y", next.
pub fn pager<'a, M: Clone + 'a>(page: i64, max: i64, busy: bool, go: impl Fn(i64) -> M) -> El<'a, M> {
    let caption = format!("{} {} {} {}", t("common.page"), page, t("common.of"), max);
    row![
        Space::new().width(Length::Fill),
        btn(Kind::Secondary, Some(Icon::ChevronLeft), t("common.previous"), None, (page > 1 && !busy).then(|| go(page - 1))),
        body(caption).font(weight(Weight::Semibold)),
        btn(Kind::Secondary, Some(Icon::ChevronRight), t("common.next"), None, (page < max && !busy).then(|| go(page + 1))),
        Space::new().width(Length::Fill),
    ]
    .spacing(S4)
    .align_y(Alignment::Center)
    .into()
}

pub use crate::ui::widgets::ConfirmItem as AskItem;

/// A question for `super::ask`, with an optional list and a third answer.
#[derive(Debug, Clone)]
pub struct Ask<M> {
    pub title: String,
    pub message: String,
    pub items: Vec<AskItem>,
    pub confirm: String,
    pub danger: bool,
    pub on_confirm: M,
    pub extra: Option<(String, M)>,
}

/// A one-line state over the grid area: loading, empty or a problem.
pub fn state_line<'a, M: 'a>(caption: String, problem: bool) -> El<'a, M> {
    let ink = if problem { DANGER_INK } else { MUTED };
    let mut r = row![].spacing(S2).align_y(Alignment::Center);
    if problem {
        r = r.push(crate::ui::widgets::icon(Icon::Warning, 16.0, ink));
    }
    container(r.push(body(caption).color(ink))).padding(S5).center_x(Length::Fill).into()
}
