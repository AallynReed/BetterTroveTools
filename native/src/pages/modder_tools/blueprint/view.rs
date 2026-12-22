//! The tab's panels around the stage: tools, slice, selection and paint on the left; save,
//! layers or parts, the check and materials on the right; the stage bar, the lighting
//! panel and the animation bar around the stage; the Controls dialog over it all.

use iced::widget::{button as ibutton, column, container, row, shader, stack, Space};
use iced::{Alignment, Background, Color, Element, Length};
use serde_json::Value;

use super::select::{Change, Grab, Scope};
use super::stage::Nav;
use super::{anim, doc, gpu, stack as layers, stage, Backdrop, Message, State, Tool};
use crate::i18n::{t, tf, tn};
use crate::pages::modder_tools::Message as Page;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

type El<'a> = Element<'a, Page>;

const KINDS: [&str; 11] = ["other", "melee", "gun", "staff", "bow", "spear", "fist", "mask", "hat", "hair", "deco"];

fn w(m: Message) -> Page {
    Page::Blueprint(m)
}

fn hex_colour(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn swatch<'a>(rgb: u32, on: bool) -> El<'a> {
    ibutton(Space::new().width(22).height(22))
        .padding(0)
        .on_press(w(Message::Swatch(rgb)))
        .style(move |theme, _| ibutton::Style { background: Some(Background::Color(hex_colour(rgb))), border: border(if on { accent(theme) } else { HAIRLINE }, 6.0).width(if on { 2.0 } else { 1.0 }), ..Default::default() })
        .into()
}

fn chip<'a>(rgb: u32, size: f32) -> El<'a> {
    container(Space::new().width(size).height(size)).style(move |_| container::Style { background: Some(Background::Color(hex_colour(rgb))), border: border(HAIRLINE, 3.0), ..Default::default() }).into()
}

fn panel<'a>(children: Vec<El<'a>>) -> El<'a> {
    scroll(card(column(children).spacing(S3).width(Length::Fill))).height(Length::Fill).into()
}

fn caption<'a>(s: String) -> El<'a> {
    label(s).color(MUTED).into()
}

fn hint<'a>(s: String) -> El<'a> {
    label(s).color(MUTED).into()
}

/// A small text button: the axis steps and nudges.
fn step<'a>(text: &str, name: String, on: Option<Message>) -> El<'a> {
    tip(button(Kind::Ghost, None, text.to_string(), on.map(w)), name)
}

fn nudges<'a>(values: Option<[i32; 3]>, f: impl Fn(usize, i32) -> Message) -> El<'a> {
    let mut r = row![].spacing(S1).align_y(Alignment::Center);
    for (a, axis) in ["X", "Y", "Z"].iter().enumerate() {
        r = r.push(label(axis.to_string()).color(MUTED));
        r = r.push(button(Kind::Ghost, None, "\u{2212}".into(), Some(w(f(a, -1)))));
        if let Some(v) = values {
            r = r.push(label(v[a].to_string()));
        }
        r = r.push(button(Kind::Ghost, None, "+".into(), Some(w(f(a, 1)))));
    }
    wrap(vec![r.into()])
}

fn empty(state: &State) -> El<'_> {
    let mut items: Vec<El> = vec![
        heading(t("native.blueprint.open_title")).into(),
        muted(t("native.blueprint.open_body")).into(),
        wrap(vec![
            button(Kind::Primary, Some(Icon::FolderOpen), t("native.blueprint.choose_file"), Some(w(Message::OpenBlueprint))),
            button(Kind::Secondary, Some(Icon::Cubes), t("native.blueprint.open_model"), Some(w(Message::OpenModel))),
            button(Kind::Secondary, Some(Icon::Import), t("native.blueprint.open_qb"), Some(w(Message::ImportQb))),
        ]),
        muted(t("native.blueprint.model_body")).into(),
        muted(t("native.blueprint.qb_body")).into(),
        divider(),
        heading(t("native.blueprint.from_game")).into(),
    ];
    let kinds = [("", "anything"), ("mount", "mounts"), ("dragon", "dragons"), ("ally", "allies"), ("skin", "costumes"), ("wings", "wings"), ("boat", "boats"), ("magrider", "magriders"), ("npc", "creatures"), ("other", "other")];
    let choices: Vec<Choice> = kinds.iter().map(|(k, id)| Choice::new(*k, t(&format!("native.blueprint.kind_{id}")))).collect();
    items.push(
        row![
            container(search_field(&t("native.blueprint.search_game"), &state.search, |s| w(Message::Search(s)))).width(Length::Fill),
            choice_select(choices, &state.kind, Length::Fixed(160.0), |k| w(Message::Kind(k))),
            button(Kind::Secondary, Some(Icon::Search), t("native.blueprint.search"), (!state.searching).then(|| w(Message::Find))),
        ]
        .spacing(S2)
        .align_y(Alignment::Center)
        .into(),
    );
    match &state.found {
        Some(super::api::Search::Indexing) => items.push(muted(t("native.blueprint.indexing")).into()),
        Some(super::api::Search::Failed(e)) => items.push(note(e.clone(), true)),
        Some(super::api::Search::Items(list, _)) if list.is_empty() => items.push(muted(t("native.blueprint.no_results")).into()),
        Some(super::api::Search::Items(list, _)) => {
            let rows: Vec<El> = list
                .iter()
                .take(24)
                .map(|f| {
                    let meta = if f.parts > 0 { tn("native.blueprint.parts_count", f.parts, &[]) } else { String::new() };
                    let name = if f.name.is_empty() { f.path.clone() } else { f.name.clone() };
                    let mut line = row![body(name).width(Length::Fill), label(meta).color(MUTED)].spacing(S2).align_y(Alignment::Center);
                    if f.animated {
                        line = line.push(pill(t("native.blueprint.animated"), PillTone::Neutral));
                    }
                    ibutton(line).width(Length::Fill).padding([6, 10]).on_press(w(Message::OpenGame(f.path.clone()))).style(|theme, s| ibutton::Style {
                        background: Some(Background::Color(if matches!(s, ibutton::Status::Hovered) { RAISED } else { Color::TRANSPARENT })),
                        text_color: INK,
                        border: border(if matches!(s, ibutton::Status::Hovered) { accent(theme) } else { Color::TRANSPARENT }, RADIUS_CONTROL),
                        ..Default::default()
                    })
                    .into()
                })
                .collect();
            items.push(column(rows).spacing(2).into());
            if list.len() > 24 {
                items.push(muted(tf("native.blueprint.showing", &[("shown", "24"), ("total", &list.len().to_string())])).into());
            }
        }
        None => {}
    }
    if let Some(p) = state.problem.as_ref().or(state.status.as_ref()) {
        items.insert(0, note(p.clone(), state.problem.is_some()));
    }
    if let Some(l) = &state.loading {
        return container(loading_state(l.clone())).center(Length::Fill).into();
    }
    scroll(container(card(column(items).spacing(S3)).max_width(760)).center_x(Length::Fill).padding([S5, 0.0])).height(Length::Fill).into()
}

fn tool_icon(tool: Tool) -> Icon {
    match tool {
        Tool::Paint => Icon::Pen,
        Tool::Pick => Icon::Copy,
        Tool::Add => Icon::Plus,
        Tool::Erase => Icon::Trash,
        Tool::Move => Icon::Grip,
        Tool::Select => Icon::Expand,
        Tool::Box => Icon::Box,
    }
}

impl State {
    /// `renderToolHint`.
    fn tool_hint(&self) -> String {
        let turn = t(&format!("native.blueprint.turn_{}", self.nav.key()));
        let with_turn = |k: &str| format!("{} {}", t(k), turn);
        let mut s = match self.tool {
            _ if self.anim.on => return t("native.blueprint.hint_animating"),
            None => return t("native.blueprint.hint_none"),
            Some(Tool::Paint) => with_turn("native.blueprint.hint_paint"),
            Some(Tool::Pick) => t("native.blueprint.hint_pick"),
            Some(Tool::Add) => with_turn("native.blueprint.hint_add"),
            Some(Tool::Erase) => with_turn("native.blueprint.hint_erase"),
            Some(Tool::Move) if self.project => {
                if self.doc().is_some_and(|d| d.locked) {
                    t("native.blueprint.hint_move_locked")
                } else {
                    t("native.blueprint.hint_move_part")
                }
            }
            Some(Tool::Move) if self.active == self.anchor && self.docs.len() > 1 => t("native.blueprint.hint_move_anchor"),
            Some(Tool::Move) => with_turn("native.blueprint.hint_move"),
            Some(Tool::Select) => t("native.blueprint.hint_select"),
            Some(Tool::Box) => t("native.blueprint.hint_box"),
        };
        if self.stacked() {
            s.push(' ');
            s.push_str(&tf("native.blueprint.working_on", &[("name", &self.part_name(self.active))]));
        }
        s
    }

    fn scope_hint(&self) -> Option<String> {
        if matches!(self.tool, Some(Tool::Pick | Tool::Add)) || self.scope == Scope::Voxel {
            return None;
        }
        let d = self.doc()?;
        Some(match self.selected.filter(|&i| i < d.vox.len() && d.vox.live[i]) {
            Some(i) => tn("native.blueprint.scope_matches", super::select::targets(d, i, self.scope).len() as i64, &[]),
            None if self.scope == Scope::Colour => t("native.blueprint.scope_colour_hint"),
            None => t("native.blueprint.scope_material_hint"),
        })
    }
}

fn left(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let mut items: Vec<El> = Vec::new();

    let mut tools: Vec<El> = Vec::new();
    for tool in Tool::ORDER {
        let on = state.tool == Some(tool);
        let name = t(&format!("native.blueprint.tool_{}", tool.key()));
        let title = format!("{} ({})", t(&format!("native.blueprint.title_{}", tool.key())), tool.shortcut());
        tools.push(tip(button(if on { Kind::Primary } else { Kind::Ghost }, Some(tool_icon(tool)), name, Some(w(Message::Tool(tool)))), title));
    }
    items.push(column![caption(t("native.blueprint.tools")), wrap(tools), hint(state.tool_hint())].spacing(S2).into());

    if !d.transforms.is_empty() {
        let mut turn = column![caption(t("native.blueprint.turn_it"))].spacing(S2);
        for (prefix, name) in [("rotate_", "native.blueprint.rotate"), ("mirror_", "native.blueprint.flip")] {
            let mut r = row![label(t(name)).color(MUTED).width(Length::Fixed(56.0))].spacing(S1).align_y(Alignment::Center);
            for (op, lbl) in d.transforms.iter().filter(|(o, _)| o.starts_with(prefix)) {
                let axis = op.rsplit('_').next().unwrap_or("").to_uppercase();
                r = r.push(step(&axis, lbl.clone(), (!state.anim.on && state.loading.is_none()).then(|| Message::Transform(op.clone()))));
            }
            turn = turn.push(r);
        }
        turn = turn.push(hint(t("native.blueprint.turn_hint")));
        items.push(divider());
        items.push(turn.into());
    }

    if state.tool == Some(Tool::Select) {
        let choices: Vec<Choice> = Grab::ALL.iter().map(|g| Choice::new(g.key(), t(&format!("native.blueprint.grab_{}", g.key())))).collect();
        items.push(column![caption(t("native.blueprint.tool_select")), choice_select(choices, state.grab.key(), Length::Fill, |k| w(Message::Grab(Grab::ALL.into_iter().find(|g| g.key() == k).unwrap_or_default())))].spacing(S2).into());
    }
    if state.tool == Some(Tool::Box) {
        items.push(column![caption(t("native.blueprint.the_box")), segmented(vec![(false, None, t("native.blueprint.box_fills")), (true, None, t("native.blueprint.box_clears"))], state.box_clear, |c| w(Message::BoxClear(c)))].spacing(S2).into());
    }

    let axis = state.slice.on.then_some(state.slice.axis);
    let mut slice = column![
        caption(t("native.blueprint.slice")),
        segmented(
            vec![
                (None, None, t("native.blueprint.slice_off")),
                (Some(0), None, "X".to_string()),
                (Some(1), None, "Y".to_string()),
                (Some(2), None, "Z".to_string()),
            ],
            axis,
            |a| w(Message::Slice(a))
        )
    ]
    .spacing(S2);
    if state.slice.on {
        let max = state.slice.max(d.size);
        let at = state.slice.at;
        slice = slice.push(
            row![
                step("\u{2212}", t("native.blueprint.slice_prev"), Some(Message::SliceAt(at - 1))),
                tip(container(slider(0.0..=max.max(1) as f32, at as f32, 1.0, |v| w(Message::SliceAt(v.round() as i32)))).width(Length::Fill), t("native.blueprint.slice_which")),
                step("+", t("native.blueprint.slice_next"), Some(Message::SliceAt(at + 1))),
                label(format!("{at} / {max}")).color(MUTED),
            ]
            .spacing(S1)
            .align_y(Alignment::Center),
        );
        slice = slice.push(hint(t("native.blueprint.slice_hint")));
    }
    items.push(divider());
    items.push(slice.into());

    if state.stacked() {
        items.push(divider());
        items.push(column![caption(t("native.blueprint.union")), button(Kind::Secondary, Some(Icon::LayerGroup), t("native.blueprint.union_layers"), state.loading.is_none().then(|| w(Message::Union))), hint(t("native.blueprint.union_hint"))].spacing(S2).into());
    }

    if !state.mask.rows.is_empty() {
        let n = state.mask.rows.len() as i64;
        let bar = column![
            body(tn("native.blueprint.selected_n", n, &[])),
            row![
                button(Kind::Secondary, None, t(if state.mask.out { "native.blueprint.working_outside" } else { "native.blueprint.working_inside" }), Some(w(Message::SelOut(!state.mask.out)))),
                button(Kind::Ghost, None, t("native.blueprint.clear"), Some(w(Message::SelClear))),
            ]
            .spacing(S2)
            .wrap(),
            nudges(None, Message::Nudge),
            checkbox(t("native.blueprint.leave_copy"), state.copy_behind, |on| w(Message::CopyBehind(on))),
        ]
        .spacing(S2);
        items.push(divider());
        items.push(bar.into());
    }

    let current = state.paint.rgb;
    let mut saved: Vec<El> = Vec::new();
    for &c in &state.swatches {
        saved.push(row![swatch(c, c == current), icon_button(Icon::Close, tf("native.blueprint.swatch_remove", &[("hex", &format!("#{c:06X}"))]), Some(w(Message::RemoveSwatch(c))))].spacing(0).align_y(Alignment::Center).into());
    }
    let mut colour = column![
        caption(t("native.blueprint.colour")),
        row![
            swatch(current, true),
            field_state("#FF6B6B", &state.hex_text(), parse_hex(&state.hex_text()).is_none(), Some(|s| w(Message::Hex(s)))),
            tip(icon_button(Icon::Plus, t("native.blueprint.swatch_add"), Some(w(Message::SaveSwatch))), t("native.blueprint.swatch_add")),
        ]
        .spacing(S2)
        .align_y(Alignment::Center),
    ]
    .spacing(S2);
    colour = colour.push(if saved.is_empty() { hint(t("native.blueprint.swatch_empty")) } else { wrap(saved) });
    let used: Vec<El> = d.summary().colours.iter().copied().filter(|c| *c != current).take(24).map(|c| swatch(c, false)).collect();
    if !used.is_empty() {
        colour = colour.push(caption(t("native.blueprint.in_this_model")));
        colour = colour.push(wrap(used));
    }

    let mats: Vec<Choice> = d.palette.iter().map(|p| Choice::new(p.t.to_string(), p.label.clone())).collect();
    let pal = d.palette.iter().find(|p| p.t == state.paint.t);
    let finishes: Vec<Choice> = pal.map(|p| p.options.iter().map(|o| Choice::new(o.w.to_string(), o.label.clone())).collect()).unwrap_or_default();
    let mut material = column![caption(t("native.blueprint.material")), choice_select(mats, &state.paint.t.to_string(), Length::Fill, |k| w(Message::Material(k)))].spacing(S2);
    if finishes.len() > 1 {
        let glass = pal.is_some_and(|p| p.class == "glass");
        material = material.push(caption(t(if glass { "native.blueprint.opacity" } else { "native.blueprint.finish" })));
        material = material.push(choice_select(finishes, &state.paint.w.to_string(), Length::Fill, |k| w(Message::Finish(k))));
    }

    let changes: Vec<Choice> = Change::ALL.iter().map(|c| Choice::new(c.key(), t(&format!("native.blueprint.change_{}", c.key())))).collect();
    let scopes: Vec<Choice> = Scope::ALL.iter().map(|s| Choice::new(s.key(), t(&format!("native.blueprint.scope_{}", s.key())))).collect();
    let mut mode = column![
        caption(t("native.blueprint.click_changes")),
        choice_select(changes, state.change.key(), Length::Fill, |k| w(Message::Change(Change::ALL.into_iter().find(|c| c.key() == k).unwrap_or_default()))),
        caption(t("native.blueprint.and_affects")),
        choice_select(scopes, state.scope.key(), Length::Fill, |k| w(Message::Scope(Scope::ALL.into_iter().find(|s| s.key() == k).unwrap_or_default()))),
    ]
    .spacing(S2);
    if let Some(h) = state.scope_hint() {
        mode = mode.push(hint(h));
    }
    items.push(divider());
    items.push(colour.into());
    items.push(material.into());
    items.push(mode.into());

    items.push(divider());
    items.push(row![body(t("native.blueprint.show_attachment")).width(Length::Fill), toggle(state.show_attach, |on| w(Message::ShowAttach(on)))].align_y(Alignment::Center).into());

    if state.project {
        items.push(divider());
        items.push(column![caption(t("native.blueprint.move_on_rig")), nudges(Some(d.mov), Message::MovePart)].spacing(S2).into());
    } else if state.stacked() && state.active != state.anchor {
        let modes: Vec<Choice> = state.docs[state.anchor].align_modes.iter().map(|(m, l)| Choice::new(m.clone(), l.clone())).collect();
        let shown = layers::placement(&state.docs, state.anchor, state.active);
        let mut fold = column![caption(t("native.blueprint.line_it_up"))].spacing(S2);
        if !modes.is_empty() {
            fold = fold.push(choice_select(modes, &d.mode, Length::Fill, |m| w(Message::Align(m))));
        }
        fold = fold.push(nudges(Some(d.offset), Message::Offset));
        if shown.is_none() {
            fold = fold.push(hint(t("native.blueprint.cannot_line_up")));
        }
        items.push(divider());
        items.push(fold.into());
    }
    panel(items)
}

fn layer_list(state: &State) -> El<'_> {
    let mut list = column![].spacing(S1);
    let order: Vec<usize> = if state.project { (0..state.docs.len()).collect() } else { (0..state.docs.len()).rev().collect() };
    for i in order {
        let p = &state.docs[i];
        let on = i == state.active;
        let name = state.part_name(i);
        let sub = if state.project {
            let mut s = match &p.ap {
                Some(a) => a.replace('_', " "),
                None => t("native.blueprint.not_placed"),
            };
            if p.added {
                s.push_str(&t("native.blueprint.part_new"));
            } else if p.mov != [0; 3] {
                s.push_str(&t("native.blueprint.part_moved"));
            }
            s
        } else {
            let mut s = tn("native.blueprint.voxels_n", p.summary().live as i64, &[]);
            match layers::placement(&state.docs, state.anchor, i) {
                _ if i == state.anchor => s.push_str(&t("native.blueprint.layer_anchor")),
                Some(at) => s.push_str(&tf("native.blueprint.layer_at", &[("x", &at[0].to_string()), ("y", &at[1].to_string()), ("z", &at[2].to_string())])),
                None => s.push_str(&t("native.blueprint.layer_cannot")),
            }
            s
        };
        let text = column![body(name), label(sub).color(MUTED)];
        let mut line = row![text.width(Length::Fill)].spacing(S1).align_y(Alignment::Center);
        if state.project {
            line = line.push(tip(icon_button(if p.locked { Icon::Lock } else { Icon::Unlock }, t(if p.locked { "native.blueprint.lock_locked" } else { "native.blueprint.lock_open" }), Some(w(Message::Lock(i)))), t(if p.locked { "native.blueprint.lock_locked" } else { "native.blueprint.lock_open" })));
        } else {
            line = line.push(tip(icon_button(Icon::Bookmark, t("native.blueprint.use_as_anchor"), (i != state.anchor).then(|| w(Message::Anchor(i)))), t("native.blueprint.use_as_anchor")));
            line = line.push(tip(icon_button(Icon::ArrowUp, t("native.blueprint.layer_up"), (i + 1 < state.docs.len()).then(|| w(Message::Reorder(i, true)))), t("native.blueprint.layer_up")));
            line = line.push(tip(icon_button(Icon::ArrowDown, t("native.blueprint.layer_down"), (i > 0).then(|| w(Message::Reorder(i, false)))), t("native.blueprint.layer_down")));
        }
        line = line.push(tip(toggle(p.visible, move |v| w(Message::Visible(i, v))), t("native.blueprint.show_or_hide")));
        let removable = state.docs.len() > 1 && (state.project || i != state.anchor);
        line = line.push(tip(icon_button(Icon::Trash, t("native.blueprint.remove"), removable.then(|| w(Message::RemoveDoc(i)))), t("native.blueprint.remove")));
        list = list.push(ibutton(line).width(Length::Fill).padding([4, 8]).on_press(w(Message::Active(i))).style(move |theme, s| ibutton::Style {
            background: Some(Background::Color(if on { alpha(accent(theme), 0.14) } else if matches!(s, ibutton::Status::Hovered) { RAISED } else { Color::TRANSPARENT })),
            text_color: INK,
            border: border(if on { accent(theme) } else { Color::TRANSPARENT }, RADIUS_CONTROL),
            ..Default::default()
        }));
    }
    list.into()
}

fn report_view(state: &State) -> Option<El<'_>> {
    let r = state.check.report.as_ref()?;
    let n = |k: &str| r.get("counts").and_then(|c| c.get(k)).and_then(Value::as_i64).unwrap_or(0);
    let mut col = column![].spacing(S2);
    let mut head = row![].spacing(S2).align_y(Alignment::Center);
    head = head.push(if n("error") > 0 { danger_text(tf("native.blueprint.to_fix", &[("count", &n("error").to_string())])) } else { body(t("native.blueprint.nothing_blocking")) });
    if n("warning") > 0 {
        head = head.push(label(tf("native.blueprint.to_look_at", &[("count", &n("warning").to_string())])).color(MUTED));
    }
    col = col.push(head);
    if state.check.stale {
        col = col.push(note(t("native.blueprint.check_stale"), false));
    }
    for (k, f) in r.get("findings").and_then(Value::as_array).into_iter().flatten().enumerate() {
        let s = |key: &str| f.get(key).and_then(Value::as_str).unwrap_or("").to_string();
        let colour = match s("level").as_str() {
            "error" => 0xff5555,
            "warning" => 0xffc857,
            _ => 0x58a6ff,
        };
        let count = f.get("voxels").and_then(Value::as_array).map(|v| v.len()).unwrap_or(0);
        let mut top = row![chip(colour, 8.0), body(s("title")).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
        if count > 0 {
            let shown = state.check.shown.contains(&k);
            top = top.push(button(if shown { Kind::Primary } else { Kind::Ghost }, None, tf("native.blueprint.show_n", &[("count", &count.to_string())]), Some(w(Message::Finding(k)))));
        }
        col = col.push(column![top, label(s("body")).color(MUTED)].spacing(S1));
    }
    for s in r.get("satisfied").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        col = col.push(row![icon(Icon::Check, 12.0, MUTED), label(s.to_string()).color(MUTED)].spacing(S2).align_y(Alignment::Center));
    }
    col = col.push(hint(t("native.blueprint.check_footer")));
    Some(col.into())
}

fn selected_view(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let mut col = column![caption(t("native.blueprint.selected"))].spacing(S2);
    match state.selected.filter(|&i| i < d.vox.len() && d.vox.live[i]) {
        None => col = col.push(hint(t("native.blueprint.click_to_select"))),
        Some(i) => {
            let c = d.cell(i);
            col = col.push(row![chip(d.vox.rgb[i], 18.0), column![body(d.label(i)), label(format!("{}, {}, {} \u{b7} #{:06X}", c[0], c[1], c[2], d.vox.rgb[i])).color(MUTED)]].spacing(S2).align_y(Alignment::Center));
            let note_key = match (d.edit[i], d.paint[i]) {
                (false, false) => Some("native.blueprint.sel_neither"),
                (false, true) => Some("native.blueprint.sel_no_material"),
                (true, false) => Some("native.blueprint.sel_no_colour"),
                _ => None,
            };
            if let Some(k) = note_key {
                col = col.push(hint(t(k)));
            }
        }
    }
    col.into()
}

fn materials_view(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let mut mats = column![caption(t("native.blueprint.materials_used"))].spacing(S2);
    let summary = d.summary();
    for (k, m) in summary.materials.iter().enumerate().take(40) {
        let mut chips = row![].spacing(2);
        for c in m.colours.iter().copied() {
            chips = chips.push(chip(c, 10.0));
        }
        if m.distinct > m.colours.len() {
            chips = chips.push(label(format!("+{}", m.distinct - m.colours.len())).color(MUTED));
        }
        let (can_m, can_c) = (d.edit[m.row], d.paint[m.row]);
        let action: El = if !can_m && !can_c {
            tip(icon(Icon::Lock, 12.0, MUTED), t("native.blueprint.row_locked"))
        } else {
            let title = t(if can_m && can_c { "native.blueprint.apply_all" } else if can_c { "native.blueprint.apply_colour_only" } else { "native.blueprint.apply_material_only" });
            tip(button(Kind::Ghost, None, t("native.blueprint.apply"), Some(w(Message::ApplyRow(k)))), title)
        };
        mats = mats.push(row![chips, body(d.label(m.row)).width(Length::Fill), label(m.count.to_string()).color(MUTED), action].spacing(S2).align_y(Alignment::Center));
    }
    let s = &d.stats;
    let mut notes: Vec<String> = Vec::new();
    if s.placeholders > 0 {
        notes.push(tn("native.blueprint.note_placeholders", s.placeholders, &[]));
    }
    if s.procedural > 0 {
        notes.push(tn("native.blueprint.note_procedural", s.procedural, &[]));
    }
    let other = s.locked - s.placeholders;
    if other > 0 {
        notes.push(tn("native.blueprint.note_locked", other, &[]));
    }
    if s.entities > 0 {
        notes.push(tn("native.blueprint.note_entities", s.entities, &[]));
    }
    match d.attachment {
        Some(a) => {
            let outside = (0..3).any(|k| a[k] < 0 || a[k] >= d.size[k]);
            let at = [("x", a[0].to_string()), ("y", a[1].to_string()), ("z", a[2].to_string())];
            let p: Vec<(&str, &str)> = at.iter().map(|(k, v)| (*k, v.as_str())).collect();
            notes.push(tf(if outside { "native.blueprint.attach_outside" } else { "native.blueprint.attach_inside" }, &p));
        }
        None if d.version != 5 && d.version > 0 => notes.push(tf("native.blueprint.attach_old", &[("version", &d.version.to_string())])),
        None => {}
    }
    for n in notes {
        mats = mats.push(hint(n));
    }
    mats.into()
}

fn right(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let dirty = state.dirty();
    let busy = state.loading.is_some();
    let edits: usize = state.docs.iter().map(|d| d.summary().edits).sum();
    let changed_parts = state.docs.iter().filter(|d| d.dirty() || d.mov != [0; 3]).count();
    let dirty_text = if !dirty {
        t("native.blueprint.no_changes")
    } else if state.project && changed_parts > 0 {
        tf("native.blueprint.changed_across", &[("voxels", &tn("native.blueprint.voxels_changed", edits as i64, &[])), ("parts", &tn("native.blueprint.parts_count", changed_parts as i64, &[]))])
    } else {
        tn("native.blueprint.changes", edits as i64, &[])
    };
    let (can_undo, can_redo) = if state.model_view() { (!state.history.undo.is_empty(), !state.history.redo.is_empty()) } else { (!d.history.is_empty(), !d.redo.is_empty()) };
    let scope = if state.model_view() { "model" } else { "part" };
    let mut save = column![
        caption(t("native.blueprint.save")),
        muted(dirty_text),
        button(Kind::Primary, Some(Icon::Download), t(if state.project { "native.blueprint.save_model" } else { "native.blueprint.save" }), (dirty && !busy).then(|| w(Message::Save))),
    ]
    .spacing(S2);
    if state.project {
        save = save.push(button(Kind::Secondary, None, t("native.blueprint.this_part_only"), (d.dirty() && !busy).then(|| w(Message::SavePart))));
    }
    save = save.push(
        row![
            tip(button(Kind::Secondary, Some(Icon::RotateLeft), t("native.blueprint.undo"), can_undo.then(|| w(Message::Undo))), t(&format!("native.blueprint.undo_{scope}"))),
            tip(button(Kind::Secondary, Some(Icon::Refresh), t("native.blueprint.redo"), can_redo.then(|| w(Message::Redo))), t(&format!("native.blueprint.redo_{scope}"))),
        ]
        .spacing(S2),
    );
    save = save.push(button(Kind::Danger, None, t("native.blueprint.revert_all"), dirty.then(|| w(Message::Revert))));
    let mut items: Vec<El> = vec![save.into(), divider()];

    let mut stack_col = column![caption(t(if state.project { "native.blueprint.parts" } else { "native.blueprint.layers" }))].spacing(S2);
    stack_col = stack_col.push(hint(t(if state.project { "native.blueprint.parts_hint" } else { "native.blueprint.layers_hint" })));
    if state.docs.len() > 1 || state.project {
        stack_col = stack_col.push(layer_list(state));
    }
    if state.project {
        match &state.rig {
            Some(rig) => {
                let mut keys: Vec<&String> = rig.rest.keys().collect();
                keys.sort();
                let mut choices = vec![Choice::new("", t("native.blueprint.not_placed"))];
                choices.extend(keys.into_iter().map(|k| Choice::new(k.clone(), k.replace('_', " "))));
                let label_key = if d.ap.is_some() { tf("native.blueprint.attaches_at", &[]) } else { tf("native.blueprint.where_does", &[("name", &state.part_name(state.active))]) };
                stack_col = stack_col.push(column![caption(label_key), choice_select(choices, d.ap.as_deref().unwrap_or(""), Length::Fill, |k| w(Message::Attach(k)))].spacing(S1));
            }
            None => stack_col = stack_col.push(hint(t("native.blueprint.no_rig"))),
        }
    }
    stack_col = stack_col.push(button(Kind::Secondary, Some(Icon::LayerGroup), t(if state.project { "native.blueprint.add_part" } else { "native.blueprint.add_layer" }), (!busy).then(|| w(if state.project { Message::AddPart } else { Message::AddLayer }))));
    if state.stacked() {
        let (n, hidden) = layers::stats(&state.docs, state.anchor);
        let mut s = tn("native.blueprint.flattens_to", n as i64, &[]);
        if hidden > 0 {
            s.push_str(&tn("native.blueprint.flatten_hidden", hidden as i64, &[]));
        }
        stack_col = stack_col.push(hint(s));
    } else if state.project {
        let unplaced = state.docs.iter().filter(|d| !doc::placed_on(state.rig.as_ref(), d)).count();
        stack_col = stack_col.push(hint(match &state.rig {
            Some(r) => {
                let mut s = tn("native.blueprint.parts_on_rig", state.docs.len() as i64, &[("rig", &r.name)]);
                if unplaced > 0 {
                    s.push_str(&tn("native.blueprint.to_place", unplaced as i64, &[]));
                }
                s
            }
            None => t("native.blueprint.no_matching_rig"),
        }));
    }
    items.push(stack_col.into());

    if !state.project {
        let types: Vec<String> = if d.creation_types.is_empty() { KINDS.iter().map(|k| k.to_string()).collect() } else { d.creation_types.clone() };
        let mut kinds: Vec<Choice> = types.iter().map(|k| Choice::new(k.clone(), crate::i18n::t(&format!("native.blueprint.make_{k}")))).collect();
        kinds.sort_by_key(|c| (c.key != "other", c.text.clone()));
        let kind = if state.check.kind.is_empty() { "other".to_string() } else { state.check.kind.clone() };
        let mut check = column![
            caption(t("native.blueprint.check_it_over")),
            hint(t("native.blueprint.check_hint")),
            row![choice_select(kinds, &kind, Length::Fill, |k| w(Message::CheckKind(k))), button(Kind::Secondary, Some(Icon::ListCheck), t("native.blueprint.check"), (!state.check.running && !busy).then(|| w(Message::RunCheck)))].spacing(S2).align_y(Alignment::Center),
        ]
        .spacing(S2);
        if let Some(r) = report_view(state) {
            check = check.push(r);
        }
        items.push(divider());
        items.push(check.into());
    }

    items.push(divider());
    items.push(selected_view(state));
    items.push(divider());
    items.push(materials_view(state));
    panel(items)
}

fn anim_bar(state: &State) -> El<'_> {
    let a = &state.anim;
    if a.graph.is_none() {
        return muted(t("native.blueprint.anim_loading")).into();
    }
    let mut bar = row![button(if a.current.is_none() { Kind::Primary } else { Kind::Ghost }, None, t("native.blueprint.rest_pose"), Some(w(Message::Program(None))))].spacing(S2).align_y(Alignment::Center);
    let bucketed = a.programs.len() > anim::FLAT_MAX;
    let mut shown: Vec<&anim::Program> = a.programs.iter().collect();
    if bucketed {
        let mut groups: Vec<&str> = a.programs.iter().map(|p| anim::clip_info(&p.name).0).collect();
        groups.sort_by_key(|g| anim::group_rank(g));
        groups.dedup();
        let group = if groups.contains(&a.group.as_str()) { a.group.clone() } else { groups.first().map(|g| g.to_string()).unwrap_or_default() };
        let choices: Vec<Choice> = groups.iter().map(|g| Choice::new(*g, t(&format!("native.blueprint.anim_{g}")))).collect();
        bar = bar.push(choice_select(choices, &group, Length::Fixed(140.0), |g| w(Message::Group(g))));
        shown.retain(|p| anim::clip_info(&p.name).0 == group);
    }
    let mut programs = row![].spacing(S1);
    for p in shown {
        let on = a.current.as_deref() == Some(p.key.as_str());
        let caption = if a.loading.as_deref() == Some(p.key.as_str()) { format!("{}\u{2026}", p.display(bucketed)) } else { p.display(bucketed) };
        programs = programs.push(button(if on { Kind::Primary } else { Kind::Ghost }, None, caption, Some(w(Message::Program(Some(p.key.clone()))))));
    }
    bar = bar.push(scroll_x(programs.into()));
    let mut out = column![bar].spacing(S2);
    if let Some(tl) = &a.timeline {
        let play = if a.playing { button(Kind::Secondary, Some(Icon::Pause), t("native.blueprint.pause"), Some(w(Message::PlayPause))) } else { button(Kind::Secondary, None, t("native.blueprint.play"), Some(w(Message::PlayPause))) };
        let time = label(format!("{:.2} / {:.2} s", a.t, tl.total)).color(MUTED);
        out = out.push(row![play, container(slider(0.0..=tl.total, a.t.min(tl.total), 0.01, |v| w(Message::Scrub(v)))).width(Length::Fill), time].spacing(S3).align_y(Alignment::Center));
    }
    out.into()
}

fn scroll_x<'a>(content: El<'a>) -> El<'a> {
    iced::widget::scrollable(content).direction(iced::widget::scrollable::Direction::Horizontal(iced::widget::scrollable::Scrollbar::new().width(4).scroller_width(4))).width(Length::Fill).into()
}

/// The stage's lighting and backdrop panel, as viewer_stage.js lays it out.
fn light_panel(state: &State) -> El<'_> {
    let l = state.light.unwrap_or_else(super::scene::LightCtl::defaults);
    let slide = |name: &str, range: std::ops::RangeInclusive<f32>, v: f32, unit: &str, k: usize| -> El {
        row![label(t(name)).color(MUTED).width(Length::Fixed(72.0)), container(slider(range, v, 1.0, move |x| w(Message::LightSet(k, x)))).width(Length::Fill), label(format!("{}{unit}", v.round())).color(MUTED).width(Length::Fixed(44.0))].spacing(S2).align_y(Alignment::Center).into()
    };
    let mut col = column![
        row![caption(t("native.blueprint.lighting")), Space::new().width(Length::Fill), button(Kind::Ghost, None, t("native.blueprint.reset"), state.light.is_some().then(|| w(Message::LightReset)))].align_y(Alignment::Center),
        slide("native.blueprint.intensity", 0.0..=100.0, l.intensity, "%", 0),
        slide("native.blueprint.direction", 0.0..=360.0, l.azimuth, "\u{b0}", 1),
        slide("native.blueprint.height", -90.0..=90.0, l.elevation, "\u{b0}", 2),
        divider(),
        caption(t("native.blueprint.backdrop")),
        segmented(Backdrop::ALL.iter().map(|b| (*b, None, t(&format!("native.blueprint.backdrop_{}", b.key())))).collect::<Vec<_>>(), state.backdrop, |b| w(Message::Backdrop(b))),
    ]
    .spacing(S2);
    if state.backdrop == Backdrop::Colour {
        let text = if state.backdrop_hex.is_empty() { format!("#{:06x}", state.backdrop_rgb) } else { state.backdrop_hex.clone() };
        col = col.push(row![chip(state.backdrop_rgb, 18.0), field_state("#121212", &text, super::rgb_of(&text).is_none(), Some(|s| w(Message::BackdropHex(s))))].spacing(S2).align_y(Alignment::Center));
    }
    container(card(col.width(Length::Fixed(300.0)))).align_right(Length::Fill).padding(S2).into()
}

fn centre(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let mut bar = row![].spacing(S3).align_y(Alignment::Center);
    if state.project && state.docs.len() > 1 {
        let choices: Vec<Choice> = (0..state.docs.len()).map(|i| Choice::new(i.to_string(), state.part_name(i))).collect();
        bar = bar.push(choice_select(choices, &state.active.to_string(), Length::Fixed(200.0), |k| w(Message::Active(k.parse().unwrap_or(0)))));
    } else {
        bar = bar.push(heading(d.name.clone()));
    }
    let live = d.summary().live as i64;
    let mut meta = tn("native.blueprint.voxels_n", live, &[]);
    if d.stats.voxels != live {
        meta.push_str(&tf("native.blueprint.was", &[("count", &d.stats.voxels.to_string())]));
    }
    meta.push_str(&tf("native.blueprint.meta_size", &[("version", &d.version.to_string()), ("x", &d.size[0].to_string()), ("y", &d.size[1].to_string()), ("z", &d.size[2].to_string())]));
    bar = bar.push(Space::new().width(Length::Fill));
    if state.project && state.docs.len() > 1 {
        bar = bar.push(button(if state.isolate { Kind::Primary } else { Kind::Ghost }, Some(Icon::Expand), t(if state.isolate { "native.blueprint.show_whole" } else { "native.blueprint.this_part_only" }), Some(w(Message::Isolate(!state.isolate)))));
    } else if state.stacked() {
        bar = bar.push(row![label(t("native.blueprint.this_layer_only")).color(MUTED), toggle(state.isolate, |on| w(Message::Isolate(on)))].spacing(S2).align_y(Alignment::Center));
    }
    if state.project && state.rig.as_ref().is_some_and(|r| !r.animations.is_empty()) {
        bar = bar.push(button(if state.anim.on { Kind::Primary } else { Kind::Ghost }, None, t(if state.anim.on { "native.blueprint.back_to_editing" } else { "native.blueprint.animate" }), Some(w(Message::Animate(!state.anim.on)))));
    }
    bar = bar.push(button(if state.light_open { Kind::Primary } else { Kind::Ghost }, Some(Icon::Sun), t("native.blueprint.lighting"), Some(w(Message::LightOpen(!state.light_open)))));
    bar = bar.push(button(Kind::Ghost, Some(Icon::Image), t("native.blueprint.save_png"), Some(w(Message::Snapshot))));
    bar = bar.push(icon_button(Icon::Close, t("native.blueprint.close"), Some(w(Message::Close))));

    let picture = if state.software { state.picture() } else { None };
    let input: El = stage::stage(picture, state.anim.playing && state.anim.on, state.left_mode(), state.nav, |i| w(Message::Stage(i))).into();
    let mut layers_: Vec<El> = Vec::new();
    if !state.software {
        if let Some(scene) = &state.scene {
            layers_.push(shader(gpu::Program { scene: scene.clone() }).width(Length::Fill).height(Length::Fill).into());
        }
    }
    layers_.push(input);
    if let Some(text) = state.hover_text().filter(|_| state.tool_live() || state.tool.is_none()) {
        let chip = container(label(text).color(INK)).padding([4, 8]).style(|_| container::Style { background: Some(Background::Color(alpha(PAGE, 0.85))), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
        layers_.push(container(chip).align_left(Length::Fill).align_bottom(Length::Fill).padding(S2).into());
    }
    if state.light_open {
        layers_.push(light_panel(state));
    }
    let view = container(stack(layers_).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style { background: Some(Background::Color(PAGE)), ..Default::default() })
        .clip(true);
    let mut col = column![column![bar, label(meta).color(MUTED)].spacing(S1), view].spacing(S2);
    if state.anim.on {
        col = col.push(anim_bar(state));
    }
    if let Some(s) = &state.status {
        col = col.push(label(s.clone()).color(MUTED));
    }
    col = col.push(
        row![
            wrap(vec![
                button(Kind::Ghost, Some(Icon::Cubes), t("native.blueprint.open_model"), Some(w(Message::OpenModel))),
                button(Kind::Ghost, Some(Icon::FolderOpen), t("native.blueprint.open_blueprint"), Some(w(Message::OpenBlueprint))),
                tip(button(Kind::Ghost, Some(Icon::Import), t("native.blueprint.import_qb"), Some(w(Message::ImportQb))), t("native.blueprint.import_qb_title")),
                tip(button(Kind::Ghost, Some(Icon::Download), t("native.blueprint.export_qb"), (state.loading.is_none()).then(|| w(Message::ExportQb))), t("native.blueprint.export_qb_title")),
            ]),
            button(Kind::Ghost, Some(Icon::Sliders), t("native.blueprint.controls"), Some(w(Message::Controls(true)))),
        ]
        .spacing(S2)
        .align_y(Alignment::Center),
    );
    col.width(Length::Fill).height(Length::Fill).into()
}

fn controls(state: &State) -> El<'_> {
    let nav = state.nav.key();
    let pair = |k: &str, v: String| -> El { row![label(t(k)).color(MUTED).width(Length::Fixed(220.0)), body(v).width(Length::Fill)].spacing(S3).into() };
    let mut rows = column![
        caption(t("native.blueprint.mouse_controls")),
        segmented(Nav::ALL.iter().map(|n| (*n, None, t(&format!("native.blueprint.nav_{}", n.key())))).collect::<Vec<_>>(), state.nav, |n| w(Message::Nav(n))),
        divider(),
        pair("native.blueprint.key_turn", t(&format!("native.blueprint.nav_turn_{nav}"))),
        pair("native.blueprint.key_pan", t(&format!("native.blueprint.nav_pan_{nav}"))),
        pair("native.blueprint.key_zoom", t(&format!("native.blueprint.nav_zoom_{nav}"))),
        pair("native.blueprint.key_use", t("native.blueprint.key_use_how")),
        pair("native.blueprint.key_pick_tool", t("native.blueprint.key_pick_tool_how")),
        pair("native.blueprint.key_region", t("native.blueprint.key_region_how")),
        pair("native.blueprint.key_add_take", t("native.blueprint.key_add_take_how")),
        pair("native.blueprint.key_pick_up", t("native.blueprint.key_pick_up_how")),
        pair("native.blueprint.undo", "Ctrl + Z".into()),
        pair("native.blueprint.redo", t("native.blueprint.key_redo_how")),
        pair("native.blueprint.key_slice", t("native.blueprint.key_slice_how")),
    ]
    .spacing(S2);
    if state.project {
        rows = rows.push(pair("native.blueprint.key_other_part", t("native.blueprint.key_other_part_how")));
        rows = rows.push(pair("native.blueprint.key_part_alone", t("native.blueprint.key_part_alone_how")));
        rows = rows.push(pair("native.blueprint.key_move_part", t("native.blueprint.key_move_part_how")));
    }
    rows = rows.push(hint(t("native.blueprint.controls_hint_mouse")));
    rows = rows.push(hint(t("native.blueprint.controls_hint_undo")));
    dialog(t("native.blueprint.controls"), Some(Icon::Sliders), rows, vec![button(Kind::Primary, None, t("native.blueprint.close"), Some(w(Message::Controls(false))))], w(Message::Controls(false)), 560.0)
}

pub fn view(state: &State) -> El<'_> {
    if state.docs.is_empty() {
        return empty(state);
    }
    let base: El = row![container(left(state)).width(250), centre(state), container(right(state)).width(290)].spacing(SURFACE_GAP).height(Length::Fill).into();
    if state.controls {
        return modal(base, controls(state), w(Message::Controls(false)));
    }
    base
}

impl State {
    fn hex_text(&self) -> String {
        if self.hex.is_empty() {
            format!("#{:06X}", self.paint.rgb)
        } else {
            self.hex.clone()
        }
    }
}
