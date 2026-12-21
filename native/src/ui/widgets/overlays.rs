//! Things that float: modals, confirm dialogs, toasts and context menus.

use iced::widget::{button as ibutton, center, column, container, mouse_area, opaque, row, stack, Column, Space};
use iced::{Alignment, Background, Color, Length, Padding, Shadow, Theme, Vector};

use super::{body, button, divider, heading, icon, icon_button, label, themed_icon, El, Kind};
use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::theme::*;

pub const FLOATING: Shadow = Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.32), offset: Vector::new(0.0, 12.0), blur_radius: 28.0, };
pub const MODAL: Shadow = Shadow { color: Color::from_rgba(0.0, 0.0, 0.0, 0.50), offset: Vector::new(0.0, 18.0), blur_radius: 48.0, };

/// `content` floats over `base` on a dark backdrop; a click on the backdrop sends `on_close`.
/// The backdrop is not blurred: iced has no backdrop filter.
pub fn modal<'a, M: Clone + 'a>(base: impl Into<El<'a, M>>, content: impl Into<El<'a, M>>, on_close: M) -> El<'a, M> {
    let backdrop = mouse_area(center(opaque(content)).style(|_| container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.7))), ..Default::default() })).on_press(on_close);
    stack![base.into(), opaque(backdrop)].into()
}

/// The one dialog card: a title with a close button, a body, and actions on the right.
pub fn dialog<'a, M: Clone + 'a>(title_text: String, glyph: Option<Icon>, content: impl Into<El<'a, M>>, actions: Vec<El<'a, M>>, on_close: M, width: f32) -> El<'a, M> {
    let mut head = row![].spacing(S2).align_y(Alignment::Center);
    if let Some(g) = glyph {
        head = head.push(themed_icon(g, 18.0, accent));
    }
    head = head.push(heading(title_text).width(Length::Fill)).push(icon_button(Icon::Close, t("common.close"), Some(on_close)));
    let mut col = column![head, content.into()].spacing(S4);
    if !actions.is_empty() {
        col = col.push(row![Space::new().width(Length::Fill)].extend(actions).spacing(CONTROL_GAP).align_y(Alignment::Center));
    }
    container(col)
        .padding(S5)
        .max_width(width)
        .style(|_| container::Style { background: Some(Background::Color(PANEL)), border: border(HAIRLINE, RADIUS_SURFACE), shadow: MODAL, text_color: Some(INK), ..Default::default() })
        .into()
}

/// A yes or no question over `base`. `danger` makes the confirm button the danger kind.
pub fn confirm_dialog<'a, M: Clone + 'a>(base: impl Into<El<'a, M>>, title_text: String, body_text: String, confirm: String, danger: bool, on_confirm: M, on_cancel: M) -> El<'a, M> {
    let actions = vec![button(Kind::Ghost, None, t("common.cancel"), Some(on_cancel.clone())), button(if danger { Kind::Danger } else { Kind::Primary }, None, confirm, Some(on_confirm))];
    let card = dialog(title_text, if danger { Some(Icon::Warning) } else { None }, body(body_text).color(MUTED), actions, on_cancel.clone(), 460.0);
    modal(base, card, on_cancel)
}

/// One line of a question's item list: a name, an optional badge, details and a footer.
/// A detail is `(title, meta, note, quiet)`; quiet notes read in label ink.
#[derive(Debug, Clone, Default)]
pub struct ConfirmItem {
    pub label: String,
    pub badge: Option<String>,
    pub details: Vec<(String, String, String, bool)>,
    pub footer: String,
}

impl ConfirmItem {
    pub fn plain(label: String) -> Self {
        ConfirmItem { label, ..Default::default() }
    }
}

/// `confirm_dialog` with an optional item list under the body and an optional third answer.
#[allow(clippy::too_many_arguments)]
pub fn ask_dialog<'a, M: Clone + 'a>(
    base: impl Into<El<'a, M>>,
    title_text: String,
    body_text: String,
    items: &'a [ConfirmItem],
    confirm: String,
    danger: bool,
    extra: Option<(String, M)>,
    on_confirm: M,
    on_cancel: M,
) -> El<'a, M> {
    let mut content = Column::new().spacing(S3).push(body(body_text).color(MUTED));
    if !items.is_empty() {
        let mut list = Column::new().spacing(S2);
        for item in items {
            let mut head = row![body(format!("\u{2022} {}", item.label)).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
            if let Some(b) = &item.badge {
                head = head.push(super::badge(b.clone(), super::PillTone::Neutral));
            }
            let indent = Padding { left: 14.0, ..Padding::ZERO };
            let mut block = Column::new().spacing(S1).push(head);
            for (title, meta, note, quiet) in &item.details {
                let line = row![label(title.clone()).color(INK).width(Length::Fill), label(meta.clone())].spacing(S2);
                block = block.push(column![line, if *quiet { label(note.clone()) } else { label(note.clone()).color(MUTED) }].spacing(2).padding(indent));
            }
            if !item.footer.is_empty() {
                block = block.push(container(label(item.footer.clone())).padding(indent));
            }
            list = list.push(block);
        }
        content = content.push(container(super::scroll(list).height(Length::Shrink)).max_height(320));
    }
    let mut actions = vec![button(Kind::Ghost, None, t("common.cancel"), Some(on_cancel.clone()))];
    if let Some((caption, m)) = extra {
        actions.push(button(Kind::Secondary, None, caption, Some(m)));
    }
    actions.push(button(if danger { Kind::Danger } else { Kind::Primary }, None, confirm, Some(on_confirm)));
    let width = if items.is_empty() { 460.0 } else { 520.0 };
    let card = dialog(title_text, if danger { Some(Icon::Warning) } else { None }, content, actions, on_cancel.clone(), width);
    modal(base, card, on_cancel)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastTone {
    Info,
    Success,
    Problem,
}

/// One toast card. The shell stacks and times them; pages raise them through `Cx::toast`.
pub fn toast_card<'a, M: Clone + 'a>(caption: String, tone: ToastTone, action: Option<(String, Option<Icon>, M)>, on_close: M) -> El<'a, M> {
    let (glyph, hue): (Icon, fn(&Theme) -> Color) = match tone {
        ToastTone::Info => (Icon::Info, accent),
        ToastTone::Success => (Icon::CircleCheck, |_| SUCCESS),
        ToastTone::Problem => (Icon::Warning, |_| DANGER_INK),
    };
    let mut r = row![themed_icon(glyph, 18.0, hue), body(caption).width(Length::Fill)].spacing(S3).align_y(Alignment::Center);
    if let Some((text, glyph, m)) = action {
        r = r.push(button(Kind::Secondary, glyph, text, Some(m)));
    }
    r = r.push(icon_button(Icon::Close, t("native.dismiss"), Some(on_close)));
    container(r)
        .padding([S2, S3])
        .width(Length::Fixed(380.0))
        .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_SURFACE), shadow: FLOATING, text_color: Some(INK), ..Default::default() })
        .into()
}

/// One entry of a context menu as the shell draws it.
pub struct MenuEntry<M> {
    pub label: String,
    pub icon: Option<Icon>,
    pub danger: bool,
    pub on_press: Option<M>,
    pub separator: bool,
}

/// How tall a menu with these entries draws, so the shell can keep it inside the window.
pub fn menu_height(separators: usize, items: usize) -> f32 {
    items as f32 * 36.0 + separators as f32 * 9.0 + 8.0
}

/// The floating list a context menu shows. The shell places it at the pointer.
pub fn menu_card<'a, M: Clone + 'a>(entries: Vec<MenuEntry<M>>) -> El<'a, M> {
    let mut col = Column::new().spacing(2);
    for e in entries {
        if e.separator {
            col = col.push(container(divider()).padding([3, 6]));
            continue;
        }
        let danger = e.danger;
        let disabled = e.on_press.is_none();
        let mut r = row![].spacing(S2).align_y(Alignment::Center);
        match e.icon {
            Some(g) => r = r.push(icon(g, 16.0, if danger { DANGER_INK } else { MUTED })),
            None => r = r.push(Space::new().width(16)),
        }
        r = r.push(body(e.label).color(if disabled { PLACEHOLDER } else if danger { DANGER_INK } else { INK }));
        col = col.push(ibutton(r).width(Length::Fill).padding([7, 10]).on_press_maybe(e.on_press).style(move |theme, status| {
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            let fill = if danger { alpha(DANGER, 0.14) } else { alpha(accent(theme), 0.16) };
            ibutton::Style { background: hot.then_some(Background::Color(fill)), text_color: INK, border: border(Color::TRANSPARENT, RADIUS_CONTROL), shadow: Shadow::default(), snap: true }
        }));
    }
    container(col)
        .padding(4)
        .width(Length::Fixed(220.0))
        .style(|_| container::Style { background: Some(Background::Color(PANEL)), border: border(HAIRLINE, RADIUS_CONTROL), shadow: FLOATING, text_color: Some(INK), ..Default::default() })
        .into()
}

/// Sends `on_right_press` when `content` is right-clicked; answer it with `cx.menu(...)`.
pub fn context_area<'a, M: Clone + 'a>(content: impl Into<El<'a, M>>, on_right_press: M) -> El<'a, M> {
    mouse_area(content).on_right_press(on_right_press).into()
}
