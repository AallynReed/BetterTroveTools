//! Controls this page shares between its tabs: labelled fields, the preview picker, problem
//! lists and wells.

use iced::widget::{button as ibutton, column, container, image, row, stack};
use iced::{Alignment, Background, Color, ContentFit, Length, Shadow};

use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

pub use crate::ui::widgets::Choice as Pick;

/// A read-only field that shows a value, or its placeholder when empty.
pub fn readout<'a, M: Clone + 'a>(placeholder: &str, value: &str, invalid: bool) -> El<'a, M> {
    field_state(placeholder, value, invalid, None::<fn(String) -> M>).width(Length::Fill).into()
}

/// A full-width drop-down over `Pick`s, picked and answered by key.
pub fn pick_select<'a, M: Clone + 'a>(options: Vec<Pick>, key: &str, f: impl Fn(String) -> M + 'a) -> El<'a, M> {
    choice_select(options, key, Length::Fill, f)
}

/// A field label over its control.
pub fn labeled<'a, M: 'a>(caption: String, control: impl Into<El<'a, M>>) -> El<'a, M> {
    column![label(caption), control.into()].spacing(S1).width(Length::Fill).into()
}

/// A label with a small action on its right, such as Edit TMod's restore buttons.
pub fn labeled_with<'a, M: Clone + 'a>(caption: String, action: Option<(Icon, String, M)>, control: impl Into<El<'a, M>>) -> El<'a, M> {
    let mut head = row![label(caption).width(Length::Fill)].align_y(Alignment::Center).height(22);
    if let Some((glyph, name, m)) = action {
        head = head.push(small_icon(glyph, name, m, false));
    }
    column![head, control.into()].spacing(S1).width(Length::Fill).into()
}

/// A 24px icon button for rows and labels.
pub fn small_icon<'a, M: Clone + 'a>(glyph: Icon, name: String, on_press: M, danger: bool) -> El<'a, M> {
    let ink = if danger { DANGER_INK } else { MUTED };
    let b = ibutton(container(icon(glyph, 14.0, ink)).center(Length::Fill)).width(24).height(24).padding(0).on_press(on_press).style(move |theme, status| {
        let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
        ibutton::Style {
            background: hot.then(|| Background::Color(if danger { alpha(DANGER, 0.16) } else { alpha(RAISED, 0.8) })),
            text_color: ink,
            border: border(if hot { if danger { alpha(DANGER, 0.45) } else { accent(theme) } } else { Color::TRANSPARENT }, 6.0),
            shadow: Shadow::default(),
            snap: true,
        }
    });
    tip(b, name)
}

/// The mod preview: the image (or the bundled placeholder), a click to change it, and an x to drop it.
pub fn preview_picker<'a, M: Clone + 'a>(handle: Option<&image::Handle>, on_pick: M, on_remove: Option<M>) -> El<'a, M> {
    let size = 180.0;
    let picture: El<'a, M> = match handle {
        Some(h) => image(h.clone()).width(size).height(size).content_fit(ContentFit::Contain).into(),
        None => images::image_fit(&Src::Bundled("assets/images/no_preview.png".into()), size, size, ContentFit::Contain),
    };
    let caption = container(row![icon(Icon::Image, 14.0, MUTED), label(t("modder_tools.change_image"))].spacing(S1).align_y(Alignment::Center))
        .padding([4, 8])
        .style(|_| container::Style { background: Some(Background::Color(alpha(PAGE, 0.85))), border: border(HAIRLINE, RADIUS_PILL), ..Default::default() });
    let mut layers = stack![
        ibutton(container(picture).center(Length::Fill)).width(size).height(size).padding(0).on_press(on_pick).style(|theme, status| {
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style { background: Some(Background::Color(PAGE)), text_color: INK, border: border(if hot { accent(theme) } else { HAIRLINE }, RADIUS_SURFACE), shadow: Shadow::default(), snap: true }
        }),
        container(caption).width(size).height(size).align_x(Alignment::Center).align_y(Alignment::End).padding(S2),
    ];
    if let Some(m) = on_remove {
        layers = layers.push(container(small_icon(Icon::Close, t("modder_tools.remove_preview"), m, true)).width(size).align_x(Alignment::End).padding(6));
    }
    tip(layers, t("modder_tools.click_to_select_preview_image"))
}

/// A collapsible list of problems, like the web's `<details>`.
pub fn problems<'a, M: Clone + 'a>(glyph: Icon, summary: String, open: bool, on_toggle: M, hint: Option<String>, lines: Vec<El<'a, M>>) -> El<'a, M> {
    let head = ibutton(row![icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, 14.0, MUTED), icon(glyph, 16.0, WARNING), body(summary)].spacing(S2).align_y(Alignment::Center))
        .padding([6, 8])
        .width(Length::Fill)
        .on_press(on_toggle)
        .style(|_, _| ibutton::Style { background: None, text_color: INK, border: border(Color::TRANSPARENT, 0.0), shadow: Shadow::default(), snap: true });
    let mut col = column![head].spacing(S1);
    if open {
        if let Some(h) = hint {
            col = col.push(container(label(h)).padding([0.0, S5]));
        }
        for l in lines {
            col = col.push(container(l).padding([0.0, S5]));
        }
    }
    container(col)
        .padding(S1)
        .width(Length::Fill)
        .style(|_| container::Style { background: Some(Background::Color(alpha(WARNING, 0.06))), border: border(alpha(WARNING, 0.35), RADIUS_CONTROL), ..Default::default() })
        .into()
}

/// A bordered well that holds a list.
pub fn well<'a, M: 'a>(content: impl Into<El<'a, M>>, invalid: bool, highlight: bool) -> El<'a, M> {
    container(content)
        .width(Length::Fill)
        .style(move |theme| container::Style {
            background: Some(Background::Color(if highlight { alpha(accent(theme), 0.08) } else { PAGE })),
            border: border(if invalid { DANGER } else if highlight { accent(theme) } else { HAIRLINE }, RADIUS_SURFACE),
            ..Default::default()
        })
        .into()
}

/// A muted line with an icon in front, for notices.
pub fn notice<'a, M: 'a>(glyph: Icon, text_value: String, tone: Color) -> El<'a, M> {
    row![icon(glyph, 14.0, tone), label(text_value).color(if tone == MUTED { MUTED } else { tone })].spacing(S2).align_y(Alignment::Center).into()
}
