//! Read-only state: progress, pills, badges, empty and loading states.

use iced::font::Weight;
use iced::widget::{column, container, progress_bar, row};
use iced::{Alignment, Background, Color, Length, Theme};

use super::{body, icon, label, micro, title, El};
use crate::ui::icons::Icon;
use crate::ui::theme::*;

/// A 6px bar on a hairline track. `value` runs from 0 to 1.
pub fn progress<'a, M: 'a>(value: f32) -> El<'a, M> {
    progress_bar(0.0..=1.0, value.clamp(0.0, 1.0))
        .girth(6)
        .length(Length::Fill)
        .style(|theme: &Theme| progress_bar::Style {
            background: Background::Color(PAGE),
            bar: Background::Color(accent(theme)),
            border: border(HAIRLINE, RADIUS_PILL),
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Neutral,
    /// The current selection; the only tone that uses the accent.
    Accent,
    Success,
    Warning,
    Danger,
    Beta,
}

fn tone_color(tone: PillTone, theme: &Theme) -> Color {
    match tone {
        PillTone::Neutral => MUTED,
        PillTone::Accent => accent(theme),
        PillTone::Success => SUCCESS,
        PillTone::Warning => WARNING,
        PillTone::Danger => DANGER_INK,
        PillTone::Beta => BETA,
    }
}

/// A status pill in micro type: a hue at 35% on a 14% tint of itself.
pub fn pill<'a, M: 'a>(caption: String, tone: PillTone) -> El<'a, M> {
    container(micro(caption, MUTED).style(move |theme: &Theme| iced::widget::text::Style { color: Some(tone_color(tone, theme)) }))
        .padding([3, 9])
        .style(move |theme| {
            let c = tone_color(tone, theme);
            container::Style { background: Some(Background::Color(alpha(c, 0.14))), border: border(alpha(c, 0.35), RADIUS_PILL), ..Default::default() }
        })
        .into()
}

/// A value badge in body type, for readouts such as "+390 MF" on a row.
pub fn badge<'a, M: 'a>(caption: String, tone: PillTone) -> El<'a, M> {
    container(super::text(caption, FS_LABEL, MUTED, Weight::Bold).style(move |theme: &Theme| iced::widget::text::Style { color: Some(tone_color(tone, theme)) }))
        .padding([2, 8])
        .style(move |theme| {
            let c = tone_color(tone, theme);
            container::Style { background: Some(Background::Color(alpha(c, 0.12))), border: border(alpha(c, 0.30), RADIUS_PILL), ..Default::default() }
        })
        .into()
}

/// Nothing to show yet: an icon, one line on what is missing, and an optional way forward.
pub fn empty_state<'a, M: 'a>(glyph: Icon, heading_text: String, body_text: String, action: Option<El<'a, M>>) -> El<'a, M> {
    let mut col = column![icon(glyph, 36.0, MUTED), title(heading_text).size(FS_HEADING), label(body_text)].spacing(S2).align_x(Alignment::Center);
    if let Some(a) = action {
        col = col.push(a);
    }
    container(col).padding(S5).center_x(Length::Fill).into()
}

/// A still loading line. It does not animate, so an idle window stays idle.
pub fn loading_state<'a, M: 'a>(caption: String) -> El<'a, M> {
    container(row![icon(Icon::RotateLeft, 16.0, MUTED), body(caption).color(MUTED)].spacing(S2).align_y(Alignment::Center)).padding(S4).center_x(Length::Fill).into()
}
