//! The shared controls. Pages build from these so every surface reads the same tokens.
//! Pages treat this folder as read-only; ask for a new shared widget rather than styling one by hand.

mod inputs;
mod lists;
mod overlays;
mod status;

pub use inputs::*;
#[allow(unused_imports)]
pub use lists::*;
pub use overlays::*;
pub use status::*;

use iced::border::Radius;
use iced::font::Weight;
use iced::widget::{button as ibutton, column, container, pick_list, row, scrollable, slider as islider, svg, text as itext, text_input, toggler, tooltip, Space};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Shadow, Theme, Vector};

use super::icons::Icon;
use super::theme::*;

pub type El<'a, M> = Element<'a, M>;

// --- Text ------------------------------------------------------------------------------

pub fn text<'a>(s: impl itext::IntoFragment<'a>, size: f32, color: Color, weight: Weight) -> itext::Text<'a> {
    itext(s).size(size).color(color).font(super::theme::weight(weight)).line_height(1.4)
}

pub fn title<'a>(s: impl itext::IntoFragment<'a>) -> itext::Text<'a> {
    text(s, FS_TITLE, INK, Weight::Bold).line_height(1.2)
}

pub fn heading<'a>(s: impl itext::IntoFragment<'a>) -> itext::Text<'a> {
    text(s, FS_HEADING, INK, Weight::Semibold).line_height(1.3)
}

pub fn body<'a>(s: impl itext::IntoFragment<'a>) -> itext::Text<'a> {
    text(s, FS_BODY, INK, Weight::Normal).line_height(1.5)
}

pub fn muted<'a>(s: impl itext::IntoFragment<'a>) -> itext::Text<'a> {
    text(s, FS_BODY, MUTED, Weight::Normal).line_height(1.5)
}

pub fn label<'a>(s: impl itext::IntoFragment<'a>) -> itext::Text<'a> {
    text(s, FS_LABEL, MUTED, Weight::Normal)
}

pub fn danger_text<'a>(s: impl itext::IntoFragment<'a>) -> itext::Text<'a> {
    text(s, FS_LABEL, DANGER_INK, Weight::Normal)
}

/// The eyebrow type: sidebar section labels, pills, badges.
pub fn micro<'a>(s: String, color: Color) -> itext::Text<'a> {
    text(s.to_uppercase(), FS_MICRO, color, Weight::ExtraBold).line_height(1.2)
}

pub fn icon<'a, M: 'a>(i: Icon, size: f32, color: Color) -> El<'a, M> {
    svg(i.handle()).width(size).height(size).style(move |_, _| svg::Style { color: Some(color) }).into()
}

// --- Surfaces --------------------------------------------------------------------------

/// A resting surface: panel graphite on a hairline, no shadow.
pub fn card<'a, M: 'a>(content: impl Into<El<'a, M>>) -> container::Container<'a, M> {
    container(content).padding(SURFACE_PADDING).width(Length::Fill).style(|_| container::Style {
        background: Some(Background::Color(PANEL)),
        border: border(HAIRLINE, RADIUS_SURFACE),
        text_color: Some(INK),
        ..container::Style::default()
    })
}

/// A heading over its rows inside one card.
pub fn section<'a, M: 'a>(heading_text: String, help: Option<String>, rows: Vec<El<'a, M>>) -> El<'a, M> {
    let mut col = column![heading(heading_text)].spacing(S3);
    if let Some(h) = help {
        col = col.push(label(h));
    }
    for r in rows {
        col = col.push(r);
    }
    card(col).into()
}

/// One setting: its name and a one-line description on the left, the control on the right.
pub fn setting<'a, M: 'a>(name: String, description: String, control: impl Into<El<'a, M>>) -> El<'a, M> {
    let mut text = column![body(name).font(super::theme::weight(Weight::Medium))].spacing(S1).width(Length::Fill);
    if !description.is_empty() {
        text = text.push(label(description));
    }
    row![text, control.into()]
        .spacing(S4)
        .align_y(Alignment::Center)
        .into()
}

/// One line of text on a card that fades out at the right edge when it does not fit.
pub fn faded<'a, M: 'a>(content: impl Into<El<'a, M>>) -> El<'a, M> {
    let fade = container(Space::new()).width(20).height(Length::Fill).style(|_| {
        let shade = iced::gradient::Linear::new(iced::Degrees(90.0)).add_stop(0.0, alpha(PANEL, 0.0)).add_stop(1.0, PANEL);
        container::Style { background: Some(Background::Gradient(iced::Gradient::Linear(shade))), ..Default::default() }
    });
    iced::widget::stack![container(content).width(Length::Fill).clip(true), container(fade).align_right(Length::Fill)].width(Length::Fill).into()
}

pub fn divider<'a, M: 'a>() -> El<'a, M> {
    container(Space::new().height(1)).width(Length::Fill).height(1).style(|_| container::Style { background: Some(Background::Color(HAIRLINE)), ..Default::default() }).into()
}

/// The BETA label, right-aligned in a nav item.
pub fn beta_pill<'a, M: 'a>() -> El<'a, M> {
    container(micro("Beta".into(), BETA)).padding([2, 8]).style(|_| container::Style {
        background: Some(Background::Color(BETA_FIELD)),
        border: border(alpha(BETA, 0.35), RADIUS_PILL),
        ..Default::default()
    })
    .into()
}

/// A short note under a control, in muted or danger ink.
pub fn note<'a, M: 'a>(s: String, problem: bool) -> El<'a, M> {
    if problem {
        danger_text(s).into()
    } else {
        label(s).into()
    }
}

/// A scrolling area that makes room for its scrollbar only while there is something to scroll.
pub fn scroll_beside<'a, M: 'a>(content: impl Into<El<'a, M>>) -> scrollable::Scrollable<'a, M> {
    scroll(content).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6).margin(2).spacing(0)))
}

pub fn scroll<'a, M: 'a>(content: impl Into<El<'a, M>>) -> scrollable::Scrollable<'a, M> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(6).margin(2)))
        .height(Length::Fill)
        .style(|theme, status| {
            let hot = matches!(status, scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. });
            let rail = scrollable::Rail {
                background: None,
                border: Border::default(),
                scroller: scrollable::Scroller { background: Background::Color(if hot { MUTED } else { alpha(MUTED, 0.45) }), border: border(Color::TRANSPARENT, RADIUS_PILL) },
            };
            let mut style = scrollable::default(theme, status);
            style.vertical_rail = rail;
            style.horizontal_rail = rail;
            style
        })
}

// --- Buttons ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

fn lift(c: Color, by: f32) -> Color {
    Color { r: c.r + (1.0 - c.r) * by, g: c.g + (1.0 - c.g) * by, b: c.b + (1.0 - c.b) * by, a: c.a }
}

fn button_style(kind: Kind, theme: &Theme, status: ibutton::Status) -> ibutton::Style {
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

/// A 34px button. `on_press: None` shows it disabled.
pub fn button<'a, M: Clone + 'a>(kind: Kind, glyph: Option<Icon>, caption: String, on_press: Option<M>) -> El<'a, M> {
    let ink_for = move |theme: &Theme| button_style(kind, theme, ibutton::Status::Active).text_color;
    let mut content = row![].spacing(S2).align_y(Alignment::Center);
    if let Some(g) = glyph {
        content = content.push(themed_icon(g, 16.0, ink_for));
    }
    if !caption.is_empty() {
        content = content.push(body(caption).inherit_color().font(super::theme::weight(if kind == Kind::Primary { Weight::Semibold } else { Weight::Normal })));
    }
    let pad = if kind == Kind::Primary { 20 } else { 12 };
    ibutton(container(content).height(Length::Fill).align_y(Alignment::Center))
        .height(CONTROL_HEIGHT)
        .padding(Padding::from([0, pad]))
        .on_press_maybe(on_press)
        .style(move |theme, status| button_style(kind, theme, status))
        .into()
}

/// An icon button with its name as a tooltip.
pub fn icon_button<'a, M: Clone + 'a>(glyph: Icon, name: String, on_press: Option<M>) -> El<'a, M> {
    let b = ibutton(container(themed_icon(glyph, 18.0, |_| MUTED)).center(Length::Fill))
        .width(CONTROL_HEIGHT)
        .height(CONTROL_HEIGHT)
        .padding(0)
        .on_press_maybe(on_press)
        .style(|theme, status| button_style(Kind::Ghost, theme, status));
    tip(b, name)
}

/// A taller secondary button: an icon in its own colour beside a caption and a muted second line.
pub fn tile_button<'a, M: Clone + 'a>(glyph: Icon, glyph_color: Color, caption: String, detail: String, on_press: Option<M>) -> El<'a, M> {
    let content = row![icon(glyph, 22.0, glyph_color), column![body(caption).font(super::theme::weight(Weight::Semibold)), label(detail)].spacing(2)].spacing(S3).align_y(Alignment::Center);
    ibutton(content).padding([S3, S4]).on_press_maybe(on_press).style(|theme, status| button_style(Kind::Secondary, theme, status)).into()
}

pub fn themed_icon<'a, M: 'a>(i: Icon, size: f32, color: impl Fn(&Theme) -> Color + 'a) -> El<'a, M> {
    svg(i.handle()).width(size).height(size).style(move |theme, _| svg::Style { color: Some(color(theme)) }).into()
}

pub fn tip<'a, M: 'a>(content: impl Into<El<'a, M>>, name: String) -> El<'a, M> {
    tooltip(
        content,
        container(label(name).color(INK)).padding([4, 8]).style(|_| container::Style {
            background: Some(Background::Color(RAISED)),
            border: border(HAIRLINE, RADIUS_CONTROL),
            shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.32), offset: Vector::new(0.0, 12.0), blur_radius: 28.0 },
            ..Default::default()
        }),
        tooltip::Position::Bottom,
    )
    .gap(4)
    .into()
}

// --- Inputs ----------------------------------------------------------------------------

pub fn toggle<'a, M: 'a>(on: bool, f: impl Fn(bool) -> M + 'a) -> El<'a, M> {
    toggler(on)
        .on_toggle(f)
        .size(20)
        .style(|theme, status| {
            let a = accent(theme);
            let (checked, hot, disabled) = match status {
                toggler::Status::Active { is_toggled } => (is_toggled, false, false),
                toggler::Status::Hovered { is_toggled } => (is_toggled, true, false),
                toggler::Status::Disabled { is_toggled } => (is_toggled, false, true),
            };
            let fade = |c: Color| if disabled { alpha(c, c.a * 0.5) } else { c };
            toggler::Style {
                background: Background::Color(fade(if checked { a } else { RAISED })),
                background_border_width: 1.0,
                background_border_color: fade(if checked { a } else if hot { a } else { HAIRLINE }),
                foreground: Background::Color(fade(if checked { accent_ink(theme) } else { MUTED })),
                foreground_border_width: 0.0,
                foreground_border_color: Color::TRANSPARENT,
                text_color: None,
                border_radius: None,
                padding_ratio: 0.2,
            }
        })
        .into()
}

/// A drop-down option: the stored key and the text shown for it.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub key: String,
    pub text: String,
}

impl Choice {
    pub fn new(key: impl Into<String>, text: impl Into<String>) -> Self {
        Choice { key: key.into(), text: text.into() }
    }
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

/// A 220px drop-down. `T`'s `Display` is the label the user reads.
pub fn select<'a, T, M>(options: Vec<T>, selected: Option<T>, f: impl Fn(T) -> M + 'a) -> El<'a, M>
where
    T: ToString + PartialEq + Clone + 'a,
    M: Clone + 'a,
{
    select_width(options, selected, Length::Fixed(220.0), f)
}

/// `select` over `Choice`s, picked by key, sending the key.
pub fn choice_select<'a, M: Clone + 'a>(options: Vec<Choice>, key: &str, width: Length, f: impl Fn(String) -> M + 'a) -> El<'a, M> {
    let current = options.iter().find(|o| o.key == key).cloned();
    select_width(options, current, width, move |c: Choice| f(c.key))
}

/// A drop-down at `width`, such as `Length::Fill` in a form column.
pub fn select_width<'a, T, M>(options: Vec<T>, selected: Option<T>, width: impl Into<Length>, f: impl Fn(T) -> M + 'a) -> El<'a, M>
where
    T: ToString + PartialEq + Clone + 'a,
    M: Clone + 'a,
{
    pick_list(options, selected, f)
        .font(super::theme::font())
        .text_size(FS_BODY)
        .padding([8, 10])
        .width(width)
        .style(|theme, status| {
            let a = accent(theme);
            let edge = match status {
                pick_list::Status::Active => HAIRLINE,
                _ => a,
            };
            pick_list::Style { text_color: INK, placeholder_color: PLACEHOLDER, handle_color: MUTED, background: Background::Color(PAGE), border: border(edge, RADIUS_CONTROL) }
        })
        .menu_style(|theme| iced::overlay::menu::Style {
            background: Background::Color(PANEL),
            border: border(HAIRLINE, RADIUS_CONTROL),
            text_color: INK,
            selected_text_color: INK,
            selected_background: Background::Color(alpha(accent(theme), 0.22)),
            shadow: Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.32), offset: Vector::new(0.0, 12.0), blur_radius: 28.0 },
        })
        .into()
}

pub fn field<'a, M: Clone + 'a>(placeholder: &str, value: &str, on_input: Option<impl Fn(String) -> M + 'a>) -> text_input::TextInput<'a, M> {
    field_state(placeholder, value, false, on_input)
}

/// `field` with a danger edge when `invalid`, once a form has been checked and this value is wrong.
pub fn field_state<'a, M: Clone + 'a>(placeholder: &str, value: &str, invalid: bool, on_input: Option<impl Fn(String) -> M + 'a>) -> text_input::TextInput<'a, M> {
    text_input(placeholder, value)
        .on_input_maybe(on_input)
        .font(super::theme::font())
        .size(FS_BODY)
        .padding([8, 10])
        .style(move |theme, status| {
            let a = accent(theme);
            let edge = match status {
                _ if invalid => DANGER,
                text_input::Status::Focused { .. } => a,
                text_input::Status::Hovered => lift(HAIRLINE, 0.1),
                _ => HAIRLINE,
            };
            let disabled = status == text_input::Status::Disabled;
            text_input::Style {
                background: Background::Color(PAGE),
                border: border(edge, RADIUS_CONTROL),
                icon: MUTED,
                placeholder: PLACEHOLDER,
                value: if disabled { alpha(INK, 0.55) } else { INK },
                selection: alpha(a, 0.35),
            }
        })
}

/// A range with no handle: the filled share of the track is the reading.
pub fn slider<'a, M: Clone + 'a>(range: std::ops::RangeInclusive<f32>, value: f32, step: f32, f: impl Fn(f32) -> M + 'a) -> El<'a, M> {
    islider(range, value, f)
        .step(step)
        .height(CONTROL_HEIGHT)
        .style(|theme, _| islider::Style {
            rail: islider::Rail { backgrounds: (Background::Color(accent(theme)), Background::Color(PAGE)), width: 6.0, border: border(HAIRLINE, RADIUS_PILL) },
            handle: islider::Handle { shape: islider::HandleShape::Circle { radius: 0.0 }, background: Background::Color(Color::TRANSPARENT), border_width: 0.0, border_color: Color::TRANSPARENT },
        })
        .into()
}

/// One tab: its value, an optional icon, its name, and whether it carries the Beta pill.
/// Plain `(value, icon, name)` tuples convert into it; `(value, icon, name, beta)` too.
pub struct TabEntry<T> {
    pub value: T,
    pub icon: Option<Icon>,
    pub caption: String,
    pub beta: bool,
    pub tip: Option<String>,
}

impl<T> TabEntry<T> {
    pub fn tip(mut self, tip: String) -> Self {
        self.tip = Some(tip);
        self
    }
}

impl<T> From<(T, Option<Icon>, String)> for TabEntry<T> {
    fn from((value, icon, caption): (T, Option<Icon>, String)) -> Self {
        TabEntry { value, icon, caption, beta: false, tip: None }
    }
}

impl<T> From<(T, Option<Icon>, String, bool)> for TabEntry<T> {
    fn from((value, icon, caption, beta): (T, Option<Icon>, String, bool)) -> Self {
        TabEntry { value, icon, caption, beta, tip: None }
    }
}

/// Tabs inside a view: muted at rest, the current one an accent tint with accent ink.
pub fn segmented<'a, T: Copy + PartialEq + 'a, M: Clone + 'a, E: Into<TabEntry<T>>>(options: Vec<E>, current: T, f: impl Fn(T) -> M + 'a) -> El<'a, M> {
    let mut r = row![].spacing(S2);
    for entry in options {
        let TabEntry { value, icon: glyph, caption, beta, tip: hint } = entry.into();
        let on = value == current;
        let mut content = row![].spacing(S2).align_y(Alignment::Center);
        if let Some(g) = glyph {
            content = content.push(themed_icon(g, 16.0, move |theme| if on { accent(theme) } else { MUTED }));
        }
        content = content.push(body(caption).font(super::theme::weight(if on { Weight::Semibold } else { Weight::Normal })));
        if beta {
            content = content.push(beta_pill());
        }
        let b = ibutton(container(content).height(Length::Fill).align_y(Alignment::Center))
                .height(CONTROL_HEIGHT)
                .padding([0, 14])
                .on_press(f(value))
                .style(move |theme, status| {
                    let a = accent(theme);
                    let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
                    ibutton::Style {
                        background: Some(Background::Color(if on { alpha(a, 0.14) } else if hot { alpha(RAISED, 0.6) } else { Color::TRANSPARENT })),
                        text_color: if on { a } else if hot { INK } else { MUTED },
                        border: border(if on { alpha(a, 0.45) } else { Color::TRANSPARENT }, RADIUS_CONTROL),
                        shadow: Shadow::default(),
                        snap: true,
                    }
                });
        r = r.push(match hint {
            Some(h) => tip(b, h),
            None => b.into(),
        });
    }
    r.wrap().into()
}

/// Page-level tabs, keyed by an enum. The one tab vocabulary (see DESIGN.md).
pub fn tab_bar<'a, T: Copy + PartialEq + 'a, M: Clone + 'a, E: Into<TabEntry<T>>>(tabs: Vec<E>, current: T, f: impl Fn(T) -> M + 'a) -> El<'a, M> {
    segmented(tabs, current, f)
}

// --- Navigation ------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NavTone {
    Normal,
    Donate,
}

/// A rail entry. Narrow shows the icon alone with its name as a tooltip.
pub fn nav_item<'a, M: Clone + 'a>(glyph: Icon, name: String, active: bool, narrow: bool, beta: bool, tone: NavTone, on_press: M) -> El<'a, M> {
    let ink = move |theme: &Theme, hot: bool| -> Color {
        let _ = theme;
        match (tone, active, hot) {
            (NavTone::Donate, false, _) => DONATE,
            (_, true, _) => WHITE,
            (_, false, true) => INK,
            _ => MUTED,
        }
    };
    let tile = container(themed_icon(glyph, 18.0, move |theme| ink(theme, false))).center_x(24).center_y(24);
    let mut content = row![tile].spacing(S3).align_y(Alignment::Center);
    if !narrow {
        content = content.push(text(name.clone(), FS_BODY, MUTED, Weight::Semibold).width(Length::Fill).inherit_color());
        if beta {
            content = content.push(beta_pill());
        }
    }
    let b = ibutton(content)
        .width(Length::Fill)
        .padding(Padding::from([10, 11]))
        .on_press(on_press)
        .style(move |theme, status| {
            let a = accent(theme);
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            let base = if tone == NavTone::Donate { DONATE } else { a };
            let background = if active {
                Some(Background::Gradient(iced::Gradient::Linear(
                    iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2)).add_stop(0.0, alpha(base, 0.30)).add_stop(1.0, alpha(base, 0.14)),
                )))
            } else if hot {
                Some(Background::Color(alpha(base, 0.12)))
            } else {
                None
            };
            ibutton::Style {
                background,
                text_color: ink(theme, hot),
                border: Border { color: if active { alpha(base, 0.28) } else if hot { alpha(base, 0.24) } else { Color::TRANSPARENT }, width: 1.0, radius: Radius::from(RADIUS_SURFACE) },
                shadow: Shadow::default(),
                snap: true,
            }
        });
    if narrow {
        tooltip(b, container(label(name).color(INK)).padding([4, 8]).style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() }), tooltip::Position::Right).gap(8).into()
    } else {
        b.into()
    }
}

trait InheritColor {
    fn inherit_color(self) -> Self;
}

impl InheritColor for itext::Text<'_> {
    /// Takes the enclosing button's ink instead of a fixed color.
    fn inherit_color(self) -> Self {
        self.style(|_| itext::Style { color: None })
    }
}
