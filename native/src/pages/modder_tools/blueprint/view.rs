//! The tab's panels around the stage: tools and paint on the left, save, parts and
//! materials on the right, the stage bar and the animation bar around the stage.

use iced::widget::{button as ibutton, column, container, row, shader, stack, Space};
use iced::{Alignment, Background, Color, Element, Length};

use super::{anim, gpu, stage, Message, State, Tool};
use crate::i18n::{t, tf, tn};
use crate::pages::modder_tools::Message as Page;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

type El<'a> = Element<'a, Page>;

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

fn panel<'a>(children: Vec<El<'a>>) -> El<'a> {
    scroll(card(column(children).spacing(S3).width(Length::Fill))).height(Length::Fill).into()
}

fn empty(state: &State) -> El<'_> {
    let mut items: Vec<El> = vec![
        heading(t("native.blueprint.open_title")).into(),
        muted(t("native.blueprint.open_body")).into(),
        row![button(Kind::Primary, Some(Icon::FolderOpen), t("native.blueprint.choose_file"), Some(w(Message::OpenBlueprint))), button(Kind::Secondary, Some(Icon::Cubes), t("native.blueprint.open_model"), Some(w(Message::OpenModel)))].spacing(S2).into(),
        muted(t("native.blueprint.model_body")).into(),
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
    if let Some(p) = &state.problem {
        items.insert(0, note(p.clone(), true));
    }
    if let Some(l) = &state.loading {
        return container(loading_state(l.clone())).center(Length::Fill).into();
    }
    scroll(container(card(column(items).spacing(S3)).max_width(760)).center_x(Length::Fill).padding([S5, 0.0])).height(Length::Fill).into()
}

fn left(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let tools = vec![(Tool::Paint, Some(Icon::Pen), t("native.blueprint.tool_paint")), (Tool::Pick, Some(Icon::Copy), t("native.blueprint.tool_pick")), (Tool::Add, Some(Icon::Plus), t("native.blueprint.tool_add")), (Tool::Erase, Some(Icon::Trash), t("native.blueprint.tool_erase"))];
    let mut tool_col = column![label(t("native.blueprint.tools")).color(MUTED)].spacing(S2);
    for (tool, icon, name) in tools {
        let on = state.tool == Some(tool);
        tool_col = tool_col.push(button(if on { Kind::Primary } else { Kind::Ghost }, icon, name, Some(w(Message::Tool(tool)))));
    }
    let hint = match state.tool {
        _ if state.anim.on => t("native.blueprint.hint_animating"),
        Some(Tool::Paint) => t("native.blueprint.hint_paint"),
        Some(Tool::Pick) => t("native.blueprint.hint_pick"),
        Some(Tool::Add) => t("native.blueprint.hint_add"),
        Some(Tool::Erase) => t("native.blueprint.hint_erase"),
        None => t("native.blueprint.hint_none"),
    };
    tool_col = tool_col.push(label(hint).color(MUTED));

    let current = state.paint.rgb;
    let mut swatches: Vec<El> = d.summary().colours.iter().copied().filter(|c| *c != current).map(|c| swatch(c, false)).collect();
    swatches.insert(0, swatch(current, true));
    let colour = column![label(t("native.blueprint.colour")).color(MUTED), field_state("#FF6B6B", &state.hex_text(), parse_hex(&state.hex_text()).is_none(), Some(|s| w(Message::Hex(s)))), wrap(swatches)].spacing(S2);

    let mats: Vec<Choice> = d.palette.iter().map(|p| Choice::new(p.t.to_string(), p.label.clone())).collect();
    let finishes: Vec<Choice> = d.palette.iter().find(|p| p.t == state.paint.t).map(|p| p.options.iter().map(|o| Choice::new(o.w.to_string(), o.label.clone())).collect()).unwrap_or_default();
    let mut material = column![label(t("native.blueprint.material")).color(MUTED), choice_select(mats, &state.paint.t.to_string(), Length::Fill, |k| w(Message::Material(k)))].spacing(S2);
    if finishes.len() > 1 {
        material = material.push(label(t("native.blueprint.finish")).color(MUTED));
        material = material.push(choice_select(finishes, &state.paint.w.to_string(), Length::Fill, |k| w(Message::Finish(k))));
    }
    let attach = row![body(t("native.blueprint.show_attachment")).width(Length::Fill), toggle(state.show_attach, |on| w(Message::ShowAttach(on)))].align_y(Alignment::Center);
    panel(vec![tool_col.into(), divider(), colour.into(), material.into(), divider(), attach.into()])
}

fn right(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let dirty = state.dirty();
    let edits: usize = state.docs.iter().map(|d| d.summary().edits).sum();
    let busy = state.loading.is_some();
    let save = column![
        label(t("native.blueprint.save")).color(MUTED),
        muted(if dirty { tn("native.blueprint.changes", edits as i64, &[]) } else { t("native.blueprint.no_changes") }),
        button(Kind::Primary, Some(Icon::Download), t("native.blueprint.save"), (dirty && !busy).then(|| w(Message::Save))),
        row![
            button(Kind::Secondary, Some(Icon::RotateLeft), t("native.blueprint.undo"), (!d.history.is_empty()).then(|| w(Message::Undo))),
            button(Kind::Secondary, None, t("native.blueprint.redo"), (!d.redo.is_empty()).then(|| w(Message::Redo))),
        ]
        .spacing(S2),
        button(Kind::Danger, None, t("native.blueprint.revert_all"), dirty.then(|| w(Message::Revert))),
    ]
    .spacing(S2);
    let mut items: Vec<El> = vec![save.into()];

    if state.project && state.docs.len() > 1 {
        let cut = super::doc::part_prefix(&state.docs.iter().map(|d| d.name.clone()).collect::<Vec<_>>());
        let mut parts = column![label(t("native.blueprint.parts")).color(MUTED)].spacing(S1);
        for (i, p) in state.docs.iter().enumerate() {
            let name = super::doc::strip_ext(&p.name).get(cut..).unwrap_or(&p.name).replace('_', " ");
            let on = i == state.active;
            let sub = match &p.ap {
                Some(a) if a.replace('_', " ") == name => None,
                Some(a) => Some(a.replace('_', " ")),
                None => Some(t("native.blueprint.unplaced")),
            };
            let mut text = column![body(name)];
            if let Some(s) = sub {
                text = text.push(label(s).color(MUTED));
            }
            let line = row![text.width(Length::Fill), toggle(p.visible, move |v| w(Message::Visible(i, v)))].spacing(S2).align_y(Alignment::Center);
            parts = parts.push(
                ibutton(line).width(Length::Fill).padding([4, 8]).on_press(w(Message::Active(i))).style(move |theme, s| ibutton::Style {
                    background: Some(Background::Color(if on { alpha(accent(theme), 0.14) } else if matches!(s, ibutton::Status::Hovered) { RAISED } else { Color::TRANSPARENT })),
                    text_color: INK,
                    border: border(if on { accent(theme) } else { Color::TRANSPARENT }, RADIUS_CONTROL),
                    ..Default::default()
                }),
            );
        }
        items.push(divider());
        items.push(parts.into());
    }

    let mut mats = column![label(t("native.blueprint.materials_used")).color(MUTED)].spacing(S2);
    let summary = d.summary();
    for m in summary.materials.iter().take(40) {
        let mut chips = row![].spacing(2);
        for c in m.colours.iter().copied() {
            chips = chips.push(container(Space::new().width(10).height(10)).style(move |_| container::Style { background: Some(Background::Color(hex_colour(c))), border: border(HAIRLINE, 3.0), ..Default::default() }));
        }
        if m.distinct > m.colours.len() {
            chips = chips.push(label(format!("+{}", m.distinct - m.colours.len())).color(MUTED));
        }
        mats = mats.push(row![chips, body(d.label(m.row)).width(Length::Fill), label(m.count.to_string()).color(MUTED)].spacing(S2).align_y(Alignment::Center));
    }
    items.push(divider());
    items.push(mats.into());
    let s = &d.stats;
    if s.locked + s.procedural + s.placeholders > 0 {
        items.push(note(tf("native.blueprint.protected", &[("count", &(s.locked + s.procedural + s.placeholders).to_string())]), false));
    }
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

fn centre(state: &State) -> El<'_> {
    let d = state.doc().expect("a model is open");
    let mut bar = row![].spacing(S3).align_y(Alignment::Center);
    if state.project && state.docs.len() > 1 {
        let cut = super::doc::part_prefix(&state.docs.iter().map(|d| d.name.clone()).collect::<Vec<_>>());
        let choices: Vec<Choice> = state.docs.iter().enumerate().map(|(i, p)| Choice::new(i.to_string(), super::doc::strip_ext(&p.name).get(cut..).unwrap_or(&p.name).replace('_', " "))).collect();
        bar = bar.push(choice_select(choices, &state.active.to_string(), Length::Fixed(200.0), |k| w(Message::Active(k.parse().unwrap_or(0)))));
    } else {
        bar = bar.push(heading(d.name.clone()));
    }
    let meta = tf("native.blueprint.meta", &[("count", &d.summary().live.to_string()), ("x", &d.size[0].to_string()), ("y", &d.size[1].to_string()), ("z", &d.size[2].to_string())]);
    bar = bar.push(label(meta).color(MUTED).width(Length::Fill));
    if state.project && state.docs.len() > 1 {
        bar = bar.push(row![label(t("native.blueprint.this_part_only")).color(MUTED), toggle(state.isolate, |on| w(Message::Isolate(on)))].spacing(S2).align_y(Alignment::Center));
    }
    if state.project && state.rig.as_ref().is_some_and(|r| !r.animations.is_empty()) {
        bar = bar.push(row![label(t("native.blueprint.animate")).color(MUTED), toggle(state.anim.on, |on| w(Message::Animate(on)))].spacing(S2).align_y(Alignment::Center));
    }
    bar = bar.push(icon_button(Icon::Close, t("native.blueprint.close"), Some(w(Message::Close))));

    let picture = if state.software { state.picture() } else { None };
    let input: El = stage::stage(picture, state.anim.playing && state.anim.on, state.tool_live(), |i| w(Message::Stage(i))).into();
    let mut layers: Vec<El> = Vec::new();
    if !state.software {
        if let Some(scene) = &state.scene {
            layers.push(shader(gpu::Program { scene: scene.clone() }).width(Length::Fill).height(Length::Fill).into());
        }
    }
    layers.push(input);
    if let Some(text) = state.hover_text().filter(|_| state.tool_live() || state.tool.is_none()) {
        let chip = container(label(text).color(INK)).padding([4, 8]).style(|_| container::Style { background: Some(Background::Color(alpha(PAGE, 0.85))), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
        layers.push(container(chip).align_left(Length::Fill).align_bottom(Length::Fill).padding(S2).into());
    }
    let view = container(stack(layers).width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style { background: Some(Background::Color(PAGE)), ..Default::default() })
        .clip(true);
    let mut col = column![bar, view].spacing(S2);
    if state.anim.on {
        col = col.push(anim_bar(state));
    }
    if let Some(s) = &state.status {
        col = col.push(label(s.clone()).color(MUTED));
    }
    col = col.push(row![button(Kind::Ghost, Some(Icon::Cubes), t("native.blueprint.open_model"), Some(w(Message::OpenModel))), button(Kind::Ghost, Some(Icon::FolderOpen), t("native.blueprint.open_blueprint"), Some(w(Message::OpenBlueprint)))].spacing(S2));
    col.width(Length::Fill).height(Length::Fill).into()
}

pub fn view(state: &State) -> El<'_> {
    if state.docs.is_empty() {
        return empty(state);
    }
    row![container(left(state)).width(230), centre(state), container(right(state)).width(270)].spacing(SURFACE_GAP).height(Length::Fill).into()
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
