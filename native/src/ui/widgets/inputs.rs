//! Inputs beyond the basics in `mod.rs`: search, multi-line text, numbers, checkboxes, radios,
//! multi-select.

use iced::widget::{button as ibutton, checkbox as icheckbox, container, pin, radio as iradio, row, stack, svg, text_editor, Row, Space};
use iced::{Alignment, Background, Color, Length, Shadow, Theme};

use super::{body, field, El};
use crate::ui::icons::Icon;
use crate::ui::theme::*;

/// A field with a search glyph and a clear button once it holds text.
pub fn search_field<'a, M: Clone + 'a>(placeholder: &str, value: &str, on_input: impl Fn(String) -> M + 'a) -> El<'a, M> {
    search_field_id(None, placeholder, value, on_input)
}

/// `search_field` with an id, so Ctrl+F can reach it through [`focus_field`].
pub fn search_field_id<'a, M: Clone + 'a>(id: Option<&'static str>, placeholder: &str, value: &str, on_input: impl Fn(String) -> M + 'a) -> El<'a, M> {
    let clear = (!value.is_empty()).then(|| on_input(String::new()));
    let mut input = field(placeholder, value, Some(on_input)).padding([8, 34]).width(Length::Fill);
    if let Some(id) = id {
        input = input.id(iced::widget::Id::new(id));
    }
    let glyph = container(svg(Icon::Search.handle()).width(16).height(16).style(|_, _| svg::Style { color: Some(MUTED) })).padding([9, 10]);
    let mut layers = stack![input, glyph].width(Length::Fill);
    if let Some(m) = clear {
        let x = ibutton(svg(Icon::Close.handle()).width(14).height(14).style(|_, _| svg::Style { color: Some(MUTED) }))
            .padding(10)
            .on_press(m)
            .style(|_, _| ibutton::Style { background: None, text_color: MUTED, border: border(Color::TRANSPARENT, 0.0), shadow: Shadow::default(), snap: true });
        layers = layers.push(container(x).align_right(Length::Fill));
    }
    layers.into()
}

/// Focuses the field with this id and selects its text, as Ctrl+F does on the web.
pub fn focus_field<T: Send + 'static>(id: &'static str) -> iced::Task<T> {
    use iced::widget::operation;
    operation::focus(iced::widget::Id::new(id)).chain(operation::select_all(iced::widget::Id::new(id)))
}

/// A multi-line field's state with an optional character cap, like a `<textarea maxlength>`.
#[derive(Debug, Default)]
pub struct Area {
    content: text_editor::Content,
    value: String,
    max: Option<usize>,
}

impl Area {
    pub fn new(max: Option<usize>) -> Self {
        Area { content: text_editor::Content::new(), value: String::new(), max }
    }

    pub fn value(&self) -> &str {
        &self.value
    }

    pub fn set(&mut self, text: &str) {
        let text: String = match self.max {
            Some(max) => text.chars().take(max).collect(),
            None => text.to_string(),
        };
        self.content = text_editor::Content::with_text(&text);
        self.value = text;
    }

    pub fn perform(&mut self, action: text_editor::Action) {
        use text_editor::{Action, Edit};
        let editing = action.is_edit();
        let mut action = action;
        if let (Some(max), Action::Edit(edit)) = (self.max, &action) {
            let selected = self.content.selection().map(|s| s.chars().count()).unwrap_or(0);
            let room = max.saturating_sub(self.value.chars().count().saturating_sub(selected));
            match edit {
                Edit::Insert(_) | Edit::Enter if room == 0 => return,
                Edit::Paste(text) if text.chars().count() > room => action = Action::Edit(Edit::Paste(std::sync::Arc::new(text.chars().take(room).collect()))),
                _ => {}
            }
        }
        self.content.perform(action);
        if editing {
            self.value = self.content.text();
        }
    }
}

/// A multi-line field `rows` lines tall, with the same edges as `field_state`.
pub fn area<'a, M: Clone + 'a>(state: &'a Area, placeholder: String, rows: u16, invalid: bool, on_action: impl Fn(text_editor::Action) -> M + 'a) -> El<'a, M> {
    text_editor::TextEditor::new(&state.content)
        .placeholder(placeholder)
        .on_action(on_action)
        .font(font())
        .size(FS_BODY)
        .padding([8, 10])
        .height(Length::Fixed(f32::from(rows) * 21.0 + 18.0))
        .style(move |theme, status| {
            let (focused, hovered) = match status {
                text_editor::Status::Focused { is_hovered } => (true, is_hovered),
                text_editor::Status::Hovered => (false, true),
                _ => (false, false),
            };
            let edge = if invalid {
                DANGER
            } else if focused {
                accent(theme)
            } else if hovered {
                Color { r: HAIRLINE.r + 0.07, g: HAIRLINE.g + 0.07, b: HAIRLINE.b + 0.07, a: 1.0 }
            } else {
                HAIRLINE
            };
            text_editor::Style { background: Background::Color(PAGE), border: border(edge, RADIUS_CONTROL), placeholder: PLACEHOLDER, value: INK, selection: alpha(accent(theme), 0.35) }
        })
        .into()
}

fn number_text(v: f64) -> String {
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

/// A numeric field. Typing keeps only digits, a point and a sign; the value is clamped to
/// `min..=max` as it is typed, and an empty field reads as `min`.
pub fn number_field<'a, M: Clone + 'a>(value: f64, min: f64, max: f64, on_change: impl Fn(f64) -> M + 'a) -> El<'a, M> {
    field("", &number_text(value), Some(move |s: String| {
        let kept: String = s.chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
        let v = kept.parse::<f64>().unwrap_or(min);
        on_change(v.clamp(min, max))
    }))
    .width(Length::Fixed(96.0))
    .into()
}

fn check_style(theme: &Theme, status: icheckbox::Status) -> icheckbox::Style {
    let a = accent(theme);
    let (checked, hot) = match status {
        icheckbox::Status::Active { is_checked } => (is_checked, false),
        icheckbox::Status::Hovered { is_checked } => (is_checked, true),
        icheckbox::Status::Disabled { is_checked } => (is_checked, false),
    };
    icheckbox::Style {
        background: Background::Color(if checked { a } else { PAGE }),
        icon_color: accent_ink(theme),
        border: border(if checked || hot { a } else { HAIRLINE }, 4.0),
        text_color: Some(INK),
    }
}

pub fn checkbox<'a, M: 'a>(caption: String, checked: bool, on_toggle: impl Fn(bool) -> M + 'a) -> El<'a, M> {
    icheckbox(checked).label(caption).on_toggle(on_toggle).size(16).spacing(S2).text_size(FS_BODY).font(font()).style(check_style).into()
}

/// What a three-state checkbox shows: ticked, part ticked, or clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Check {
    On,
    Some,
    #[default]
    Off,
}

/// A 16px checkbox that can also read "some", for a folder with some of its files ticked.
pub fn tri_check<'a, M: Clone + 'a>(state: Check, on_press: Option<M>) -> El<'a, M> {
    let mark: El<'a, M> = match state {
        Check::On => super::themed_icon(Icon::Check, 12.0, accent_ink),
        Check::Some => container(Space::new()).width(8).height(2).style(|theme: &Theme| container::Style { background: Some(Background::Color(accent_ink(theme))), ..Default::default() }).into(),
        Check::Off => Space::new().into(),
    };
    let filled = state != Check::Off;
    ibutton(container(mark).center(Length::Fill))
        .width(16)
        .height(16)
        .padding(0)
        .on_press_maybe(on_press)
        .style(move |theme, status| {
            let a = accent(theme);
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style { background: Some(Background::Color(if filled { a } else { PAGE })), text_color: INK, border: border(if filled || hot { a } else { HAIRLINE }, 4.0), shadow: Shadow::default(), snap: true }
        })
        .into()
}

pub fn radio<'a, V: Copy + Eq + 'a, M: Clone + 'a>(caption: String, value: V, selected: Option<V>, on_select: impl FnOnce(V) -> M) -> El<'a, M> {
    iradio(caption, value, selected, on_select)
        .size(16)
        .spacing(S2)
        .text_size(FS_BODY)
        .font(font())
        .style(|theme, status| {
            let a = accent(theme);
            let (on, hot) = match status {
                iradio::Status::Active { is_selected } => (is_selected, false),
                iradio::Status::Hovered { is_selected } => (is_selected, true),
            };
            iradio::Style { background: Background::Color(PAGE), dot_color: a, border_width: 1.0, border_color: if on || hot { a } else { HAIRLINE }, text_color: Some(INK) }
        })
        .into()
}

/// Filter chips: each option toggles on and off; selected ones take the accent.
pub fn multi_select<'a, T: Clone + PartialEq + 'a, M: Clone + 'a>(options: Vec<(T, String)>, selected: &[T], on_toggle: impl Fn(T) -> M + 'a) -> El<'a, M> {
    let mut r = Row::new().spacing(S2).align_y(Alignment::Center);
    for (value, caption) in options {
        let on = selected.contains(&value);
        r = r.push(
            ibutton(body(caption).size(FS_LABEL))
                .padding([5, 12])
                .on_press(on_toggle(value))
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
                }),
        );
    }
    r.wrap().into()
}

/// Puts `content` at `x`, `y` inside its parent; overlays use it for menus at the pointer.
pub fn at<'a, M: 'a>(content: impl Into<El<'a, M>>, x: f32, y: f32) -> El<'a, M> {
    pin(content).x(x).y(y).width(Length::Fill).height(Length::Fill).into()
}

/// Lays children left to right, wrapping onto new lines when the row is full.
pub fn wrap<'a, M: 'a>(children: Vec<El<'a, M>>) -> El<'a, M> {
    row(children).spacing(S2).wrap().into()
}
