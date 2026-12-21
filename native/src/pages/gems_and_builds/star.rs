//! The Star Chart tab: web/views/gems_and_builds/star_chart.html and js/gems_and_builds/star_chart.js.

use std::collections::HashSet;

use iced::font::Weight;
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Background, Length, Padding, Task};
use serde_json::{json, Value};

use super::api;
use super::chart::{Chart, ChartScene, Click, Hit, Kind as NodeKind, Marks, Selection};
use super::fmt;
use super::templates;
use super::ui::*;
use crate::i18n::t;
use crate::pages::{Cx, MenuItem};
use crate::ui::canvas::{pan_zoom_with, Zoom, ZoomKind};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const PREF_KEY: &str = "state_star_chart";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Stats,
    Abilities,
    Obtainables,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Modal {
    Save,
    Rename(String),
    Delete(String),
}

#[derive(Debug)]
pub struct State {
    started: bool,
    loading: bool,
    error: Option<String>,
    chart: Option<Chart>,
    sel: Selection,
    code: String,
    cheat: bool,
    open: [bool; 3],
    templates: Vec<(String, String)>,
    template: String,
    stat_filter: String,
    search: String,
    stat_marks: HashSet<usize>,
    search_marks: HashSet<usize>,
    hover: Option<(usize, iced::Point)>,
    zoom: Zoom,
    revision: u64,
    modal: Option<Modal>,
    name: String,
    importing: bool,
    imported: usize,
}

impl Default for State {
    fn default() -> Self {
        State {
            started: false,
            loading: true,
            error: None,
            chart: None,
            sel: Selection::default(),
            code: String::new(),
            cheat: false,
            open: [true; 3],
            templates: Vec::new(),
            template: String::new(),
            stat_filter: String::new(),
            search: String::new(),
            stat_marks: HashSet::new(),
            search_marks: HashSet::new(),
            hover: None,
            zoom: Zoom::default(),
            revision: 0,
            modal: None,
            name: String::new(),
            importing: false,
            imported: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Result<(serde_json::Map<String, Value>, (f64, f64)), String>),
    Templates(Result<Vec<(String, String)>, String>),
    Hit(Hit),
    Menu(Hit),
    Double(Hit),
    Hover(Option<usize>, iced::Point),
    Zoom(ZoomKind),
    SelectAll,
    SelectConstellation(usize),
    DeselectConstellation(usize),
    Toggle(usize),
    CopyName(usize),
    Code(String),
    CopyCode,
    Cheat,
    Section(Section),
    Search(String),
    ClearSearch,
    StatFilter(String),
    Template(String),
    Save,
    Rename,
    Delete,
    Name(String),
    CloseModal,
    ConfirmModal,
    Overwrite(String, String, Option<String>),
    Saved(Result<(), String>, String, Option<String>),
    Deleted(Result<(), String>, String),
    Export,
    Exported(Result<Option<String>, String>),
    Import,
    ImportRead(Result<Option<String>, String>),
    ImportSaved(bool),
    ImportDone,
}

impl State {
    fn limit(&self) -> usize {
        if self.cheat {
            120
        } else {
            40
        }
    }

    fn limit_toast(&self, cx: &mut Cx) {
        cx.toast_problem(t("gems.star_chart.cannot_exceed_maximum_of_limit_active_no_a1d299").replace("{limit}", &self.limit().to_string()));
    }

    fn persist(&self, cx: &mut Cx) {
        cx.set_pref(PREF_KEY, json!({"buildCode": self.code, "cheatModeEnabled": self.cheat, "summarySections": {"stats": self.open[0], "abilities": self.open[1], "obtainables": self.open[2]}}));
    }

    /// The selection changed from the chart: the code follows it, as the web watcher does.
    fn selection_changed(&mut self, cx: &mut Cx) {
        if let Some(c) = &self.chart {
            self.code = c.encode(&self.sel);
        }
        self.after_change(cx);
    }

    fn after_change(&mut self, cx: &mut Cx) {
        self.revision += 1;
        self.match_template();
        self.persist(cx);
    }

    fn match_template(&mut self) {
        let Some(c) = &self.chart else { return };
        let code = self.code.trim();
        let current = c.normalize(code);
        self.template = if code.is_empty() { String::new() } else { self.templates.iter().find(|(_, tc)| c.normalize(tc) == current).map(|(n, _)| n.clone()).unwrap_or_default() };
    }

    fn load_code(&mut self, silent: bool, cx: &mut Cx) {
        let Some(c) = &self.chart else { return };
        let code = self.code.trim().to_string();
        if code.is_empty() {
            return;
        }
        let limit = self.limit();
        match c.load(&code, &mut self.sel, limit) {
            None => {
                if !silent {
                    cx.toast_problem(t("gems.star_chart.no_valid_nodes_found_in_build_code"));
                }
            }
            Some((loaded, skipped)) if !silent => {
                if skipped > 0 {
                    cx.toast_problem(t("gems.star_chart.loaded_loaded_nodes_skipped_skipped_max_f84184").replace("{loaded}", &loaded.to_string()).replace("{skipped}", &skipped.to_string()).replace("{limit}", &limit.to_string()));
                } else if loaded > 0 {
                    cx.toast(t("gems.star_chart.successfully_loaded_loaded_nodes").replace("{loaded}", &loaded.to_string()));
                }
            }
            Some(_) => {}
        }
    }

    fn remark(&mut self) {
        let Some(c) = &self.chart else { return };
        let stat = self.stat_filter.trim();
        self.stat_marks = if stat.is_empty() { HashSet::new() } else { (0..c.nodes.len()).filter(|i| c.nodes[*i].kind != NodeKind::Root && c.nodes[*i].stats.iter().any(|s| s.name.trim() == stat)).collect() };
        let q = self.search.trim().to_lowercase();
        self.search_marks = if q.chars().count() < 2 {
            HashSet::new()
        } else {
            (0..c.nodes.len())
                .filter(|i| {
                    let n = &c.nodes[*i];
                    if n.kind == NodeKind::Root {
                        return false;
                    }
                    let mut hay: Vec<&str> = Vec::new();
                    if !n.name.is_empty() {
                        hay.push(&n.name);
                    }
                    if !n.description.is_empty() {
                        hay.push(&n.description);
                    }
                    hay.extend(n.abilities.iter().map(String::as_str));
                    hay.extend(n.obtainables.iter().map(String::as_str));
                    hay.extend(n.stats.iter().filter(|s| !s.name.is_empty()).map(|s| s.name.as_str()));
                    hay.iter().any(|h| t(h).to_lowercase().contains(&q) || h.to_lowercase().contains(&q))
                })
                .collect()
        };
        self.revision += 1;
    }

    fn refresh_templates(&self) -> Task<Msg> {
        api::templates().map(Msg::Templates)
    }
}

pub fn load(state: &mut State, cx: &Cx) -> Task<Msg> {
    if state.started {
        return Task::none();
    }
    state.started = true;
    if let Some(saved) = cx.shared.settings.pref(PREF_KEY).filter(|v| v.is_object()) {
        state.cheat = saved.get("cheatModeEnabled") == Some(&Value::Bool(true));
        for (i, k) in ["stats", "abilities", "obtainables"].iter().enumerate() {
            if let Some(b) = saved.get("summarySections").and_then(|s| s.get(*k)).and_then(Value::as_bool) {
                state.open[i] = b;
            }
        }
        state.code = saved.get("buildCode").and_then(Value::as_str).unwrap_or_default().to_string();
    }
    Task::batch([state.refresh_templates(), api::star_chart().map(Msg::Loaded)])
}

fn wrap(m: Msg) -> super::Message {
    super::Message::Star(m)
}

pub fn update(state: &mut State, msg: Msg, cx: &mut Cx) -> Task<Msg> {
    match msg {
        Msg::Loaded(Ok((data, origin))) => {
            state.loading = false;
            match Chart::build(&data, origin) {
                Ok(c) => {
                    state.chart = Some(c);
                    if !state.code.is_empty() {
                        state.load_code(true, cx);
                        state.selection_changed(cx);
                    }
                    state.match_template();
                    state.remark();
                }
                Err(e) => state.error = Some(e),
            }
        }
        Msg::Loaded(Err(e)) => {
            state.loading = false;
            cx.toast_problem(t("gems.star_chart.error_loading_chart_data_error").replace("{error}", &e));
            state.error = Some(e);
        }
        Msg::Templates(Ok(list)) => {
            state.templates = list;
            state.match_template();
        }
        Msg::Templates(Err(e)) => cx.toast_problem(e),
        Msg::Hover(node, at) => state.hover = node.map(|i| (i, at)),
        Msg::Zoom(kind) => state.zoom = state.zoom.next(kind),
        Msg::Hit(hit) => {
            let limit = state.limit();
            let Some(c) = &state.chart else { return Task::none() };
            match hit {
                Hit::Anchor => {
                    if !state.sel.order.is_empty() {
                        state.sel.clear();
                        cx.toast(t("gems.star_chart.all_active_nodes_cleared"));
                        state.selection_changed(cx);
                    }
                }
                Hit::Node(i) => {
                    if c.nodes[i].kind == NodeKind::Root {
                        c.deselect(i, &mut state.sel);
                    } else if c.click(i, &mut state.sel, limit) == Click::Limit {
                        state.limit_toast(cx);
                    }
                    state.selection_changed(cx);
                }
            }
        }
        Msg::Double(Hit::Anchor) => return update(state, Msg::SelectAll, cx),
        Msg::Double(Hit::Node(i)) => {
            if state.chart.as_ref().is_some_and(|c| c.nodes[i].kind == NodeKind::Root) {
                return update(state, Msg::SelectConstellation(i), cx);
            }
        }
        Msg::Menu(Hit::Anchor) => {
            let mut items = vec![MenuItem::new(t("native.gems.clear_all_nodes"), wrap(Msg::Hit(Hit::Anchor))).icon(Icon::Close)];
            if state.cheat {
                items.push(MenuItem::new(t("native.gems.select_all_nodes"), wrap(Msg::SelectAll)).icon(Icon::Check));
            }
            cx.menu(items);
        }
        Msg::SelectAll => {
            let limit = state.limit();
            let Some(c) = &state.chart else { return Task::none() };
            if state.cheat && c.select_all(None, &mut state.sel, limit) {
                state.limit_toast(cx);
            }
            state.selection_changed(cx);
        }
        Msg::Menu(hit) => {
            let (Some(c), Hit::Node(i)) = (&state.chart, hit) else { return Task::none() };
            state.revision += 1;
            let mut items = Vec::new();
            if c.nodes[i].kind == NodeKind::Root {
                items.push(MenuItem::new(t("native.gems.select_constellation"), wrap(Msg::SelectConstellation(i))).icon(Icon::Check));
                items.push(MenuItem::new(t("native.gems.deselect_constellation"), wrap(Msg::DeselectConstellation(i))).icon(Icon::Close));
            } else {
                let on = state.sel.has(i);
                items.push(MenuItem::new(t(if on { "native.gems.deselect_node" } else { "native.gems.select_node" }), wrap(Msg::Toggle(i))).icon(if on { Icon::Close } else { Icon::Plus }));
            }
            items.push(MenuItem::separator());
            items.push(MenuItem::new(t("native.gems.copy_name"), wrap(Msg::CopyName(i))).icon(Icon::Copy));
            cx.menu(items);
        }
        Msg::SelectConstellation(i) => {
            let limit = state.limit();
            let Some(c) = &state.chart else { return Task::none() };
            if c.select_all(Some(c.nodes[i].constell), &mut state.sel, limit) {
                state.limit_toast(cx);
            }
            state.selection_changed(cx);
        }
        Msg::DeselectConstellation(i) => {
            let Some(c) = &state.chart else { return Task::none() };
            c.deselect(i, &mut state.sel);
            state.selection_changed(cx);
        }
        Msg::Toggle(i) => return update(state, Msg::Hit(Hit::Node(i)), cx),
        Msg::CopyName(i) => {
            if let Some(c) = &state.chart {
                cx.copy(t(c.nodes[i].title()));
            }
        }
        Msg::Code(code) => {
            state.code = code;
            if !state.code.is_empty() {
                state.load_code(true, cx);
            }
            state.after_change(cx);
        }
        Msg::CopyCode => {
            if state.code.is_empty() {
                cx.toast_problem(t("gems.star_chart.no_nodes_selected_to_copy"));
            } else {
                cx.toast(t("gems.star_chart.build_code_copied_to_clipboard"));
                return iced::clipboard::write(state.code.clone());
            }
        }
        Msg::Cheat => {
            if state.cheat && state.sel.len() > 40 {
                cx.toast_problem(t("gems.star_chart.reduce_active_nodes_to_40_or_fewer_befor_db38a4"));
                return Task::none();
            }
            state.cheat = !state.cheat;
            state.persist(cx);
            cx.toast(t(if state.cheat { "gems.star_chart.cheat_mode_enabled_node_limit_set_to_120" } else { "gems.star_chart.cheat_mode_disabled_node_limit_set_to_40" }));
        }
        Msg::Section(s) => {
            state.open[s as usize] = !state.open[s as usize];
            state.persist(cx);
        }
        Msg::Search(q) => {
            state.search = q;
            state.remark();
        }
        Msg::ClearSearch => {
            state.search.clear();
            state.remark();
        }
        Msg::StatFilter(s) => {
            state.stat_filter = s;
            state.remark();
        }
        Msg::Template(name) => {
            state.template = name.clone();
            if let Some((_, code)) = state.templates.iter().find(|(n, _)| *n == name) {
                state.code = code.clone();
                state.load_code(false, cx);
                state.selection_changed(cx);
            }
        }
        Msg::Save => {
            if state.cheat {
                cx.toast_problem(t("gems.star_chart.disable_cheat_mode_before_saving_templat_24905f"));
            } else if state.code.trim().is_empty() {
                cx.toast_problem(t("gems.star_chart.no_active_build_to_save"));
            } else {
                state.name.clear();
                state.modal = Some(Modal::Save);
                return iced::widget::operation::focus(NAME_ID);
            }
        }
        Msg::Rename => {
            if !state.template.is_empty() {
                state.name = state.template.clone();
                state.modal = Some(Modal::Rename(state.template.clone()));
                return iced::widget::operation::focus(NAME_ID);
            }
        }
        Msg::Delete => {
            if !state.template.is_empty() {
                state.modal = Some(Modal::Delete(state.template.clone()));
            }
        }
        Msg::Name(n) => state.name = n,
        Msg::CloseModal => state.modal = None,
        Msg::ConfirmModal => {
            let Some(modal) = state.modal.clone() else { return Task::none() };
            let name = state.name.trim().to_string();
            match modal {
                Modal::Save => {
                    if name.is_empty() {
                        cx.toast_problem(t("gems.star_chart.please_enter_a_name"));
                        return Task::none();
                    }
                    state.modal = None;
                    return save_checked(state, name, state.code.trim().to_string(), None, cx);
                }
                Modal::Rename(old) => {
                    state.modal = None;
                    if name.is_empty() {
                        cx.toast_problem(t("gems.star_chart.please_enter_a_name"));
                        return Task::none();
                    }
                    if name == old {
                        return Task::none();
                    }
                    let Some((_, code)) = state.templates.iter().find(|(n, _)| *n == old).cloned() else { return Task::none() };
                    return save_checked(state, name, code, Some(old), cx);
                }
                Modal::Delete(name) => {
                    state.modal = None;
                    return api::delete_template(name.clone()).map(move |r| Msg::Deleted(r, name.clone()));
                }
            }
        }
        Msg::Overwrite(name, code, old) => {
            let n = name.clone();
            return api::save_template(name, code).map(move |r| Msg::Saved(r, n.clone(), old.clone()));
        }
        Msg::Saved(r, name, old) => match (r, old) {
            (Ok(()), None) => {
                cx.toast(t("gems.star_chart.template_name_saved").replace("{name}", &name));
                state.template = name;
                return state.refresh_templates();
            }
            (Ok(()), Some(old)) => {
                cx.toast(t("gems.star_chart.template_renamed_to_name").replace("{name}", &name));
                state.template = name;
                return api::delete_template(old).discard().chain(api::templates().map(Msg::Templates));
            }
            (Err(_), None) => cx.toast_problem(t("gems.star_chart.error_saving_template")),
            (Err(_), Some(_)) => cx.toast_problem(t("gems.star_chart.error_renaming_template")),
        },
        Msg::Deleted(r, name) => match r {
            Ok(()) => {
                cx.toast(t("gems.star_chart.template_name_deleted").replace("{name}", &name));
                state.template.clear();
                return state.refresh_templates();
            }
            Err(_) => cx.toast_problem(t("gems.star_chart.error_deleting_template")),
        },
        Msg::Export => {
            if state.templates.is_empty() {
                cx.toast_problem(t("gems.star_chart.no_templates_to_export"));
                return Task::none();
            }
            return api::save_templates_file(t("gems.star_chart.export_all_templates_to_a_file"), templates::to_json(&state.templates)).map(Msg::Exported);
        }
        Msg::Exported(Ok(Some(path))) => cx.toast(t("native.gems.templates_saved_to_path").replace("{path}", &path)),
        Msg::Exported(Ok(None)) => {}
        Msg::Exported(Err(e)) => cx.toast_problem(e),
        Msg::Import => {
            if !state.importing {
                return api::read_templates_file(t("gems.star_chart.import_templates_from_a_file")).map(Msg::ImportRead);
            }
        }
        Msg::ImportRead(Ok(None)) => {}
        Msg::ImportRead(Err(e)) => cx.toast_problem(e),
        Msg::ImportRead(Ok(Some(text))) => match templates::parse(&text) {
            Err(templates::Bad::Invalid) => cx.toast_problem(t("gems.star_chart.invalid_templates_file")),
            Err(templates::Bad::Empty) => cx.toast_problem(t("gems.star_chart.no_valid_templates_in_file")),
            Ok(entries) => {
                state.importing = true;
                state.imported = 0;
                let saves = entries.into_iter().fold(Task::none(), |chain, (name, code)| chain.chain(api::save_template(name, code).map(|r| Msg::ImportSaved(r.is_ok()))));
                return saves.chain(Task::done(Msg::ImportDone));
            }
        },
        Msg::ImportSaved(ok) => state.imported += ok as usize,
        Msg::ImportDone => {
            state.importing = false;
            cx.toast(t("gems.star_chart.imported_count_templates").replace("{count}", &state.imported.to_string()));
            return state.refresh_templates();
        }
    }
    Task::none()
}

const NAME_ID: &str = "gems-star-template-name";

/// Saves, asking first when a template of that name already exists.
fn save_checked(state: &State, name: String, code: String, old: Option<String>, cx: &mut Cx) -> Task<Msg> {
    if state.templates.iter().any(|(n, _)| *n == name) {
        cx.confirm(
            t("gems.star_chart.overwrite_template"),
            t("gems.star_chart.a_template_named_name_already_exists_ove_0e5c9a").replace("{name}", &name),
            t("common.overwrite"),
            true,
            wrap(Msg::Overwrite(name, code, old)),
        );
        return Task::none();
    }
    Task::done(Msg::Overwrite(name, code, old))
}

// --- View --------------------------------------------------------------------------------

fn stat_line<'a>(name: &str, value: f64, pct: bool) -> El<'a, Msg> {
    row![text(format!("{}:", t(name)), FS_BODY, INK, Weight::Bold), body(format!("+{}{}", fmt::js(value), if pct { "%" } else { "" }))].spacing(S1).wrap().into()
}

fn chart_panel(state: &State) -> El<'_, Msg> {
    let hints = row![
        chip(Some(Icon::Check), t("gems.star_chart.click_nodes_to_select_path")),
        chip(Some(Icon::Close), t("gems.star_chart.click_center_to_clear_all")),
        chip(Some(Icon::Search), t("gems.star_chart.scroll_to_zoom_drag_to_pan")),
    ]
    .spacing(S2)
    .wrap();
    let zoom = row![
        icon_button(Icon::ZoomIn, t("gems.star_chart.zoom_in"), Some(Msg::Zoom(ZoomKind::By(1.0 / 0.85)))),
        icon_button(Icon::ZoomOut, t("gems.star_chart.zoom_out"), Some(Msg::Zoom(ZoomKind::By(1.0 / 1.176)))),
        icon_button(Icon::Expand, t("gems.star_chart.reset_view"), Some(Msg::Zoom(ZoomKind::Reset))),
    ]
    .spacing(S1);
    let toolbar = row![row![icon(Icon::Star, 16.0, MUTED), heading(t("gems.star_chart.interactive_star_chart"))].spacing(S2).align_y(Alignment::Center), Space::new().width(Length::Fill), hints, zoom].spacing(S3).align_y(Alignment::Center);
    let surface: El<'_, Msg> = match (&state.chart, &state.error) {
        (Some(chart), _) => pan_zoom_with(
            ChartScene {
                chart,
                sel: &state.sel,
                marks: Marks { stat: &state.stat_marks, search: &state.search_marks, filter_active: !state.stat_filter.is_empty() || state.search.trim().chars().count() >= 2 },
                revision: state.revision,
                on_click: Msg::Hit,
                on_menu: Msg::Menu,
                on_double: Msg::Double,
                on_hover: Msg::Hover,
            },
            0.5,
            4.0,
            state.zoom,
        ),
        (None, Some(e)) => container(empty_state(Icon::Warning, t("gems.star_chart.error_loading_chart_data_error").replace("{error}", ""), e.clone(), None)).center(Length::Fill).into(),
        (None, None) => container(loading_state(t("gems.star_chart.calculating_constellations"))).center(Length::Fill).into(),
    };
    let layer: El<'_, Msg> = match (&state.chart, state.hover) {
        (Some(c), Some((i, at))) if i < c.nodes.len() => {
            let n = &c.nodes[i];
            iced::widget::responsive(move |size| {
                let right = at.x + 15.0 + TOOLTIP_WIDTH > size.width;
                let low = at.y > size.height * 0.6;
                let pad = Padding {
                    left: if right { 0.0 } else { at.x + 15.0 },
                    right: if right { (size.width - at.x + 15.0).max(0.0) } else { 0.0 },
                    top: if low { 0.0 } else { at.y + 15.0 },
                    bottom: if low { (size.height - at.y + 15.0).max(0.0) } else { 0.0 },
                };
                container(node_tooltip(n))
                    .padding(pad)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(if right { Alignment::End } else { Alignment::Start })
                    .align_y(if low { Alignment::End } else { Alignment::Start })
                    .into()
            })
            .into()
        }
        _ => Space::new().into(),
    };
    let surface = iced::widget::stack![surface, layer];
    let well_ = container(surface).width(Length::Fill).height(Length::Fill).style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
    card(column![toolbar, well_].spacing(S3)).height(Length::Fill).into()
}

const TOOLTIP_WIDTH: f32 = 280.0;

/// The web's `#star-tooltip`: name, type, description, stats and abilities of the hovered node.
fn node_tooltip<'a>(n: &'a super::chart::Node) -> El<'a, Msg> {
    let mut col = column![heading(t(n.title())), label(t("gems.star_chart.type_node").replace("{type}", &t(&n.type_name)))].spacing(S1);
    if !n.description.is_empty() {
        col = col.push(body(t(&n.description)).color(MUTED));
    }
    for s in &n.stats {
        col = col.push(stat_line(&s.name, s.value, s.percentage));
    }
    for a in &n.abilities {
        col = col.push(body(t(a)));
    }
    container(col)
        .padding(S3)
        .width(TOOLTIP_WIDTH)
        .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_CONTROL), text_color: Some(INK), ..Default::default() })
        .into()
}

fn section<'a>(state: &'a State, which: Section, title_: String, lines: Vec<El<'a, Msg>>) -> El<'a, Msg> {
    let open = state.open[which as usize];
    let headrow = plain(row![text(title_, FS_BODY, INK, Weight::Semibold).width(Length::Fill), icon(if open { Icon::ChevronDown } else { Icon::ChevronRight }, 14.0, MUTED)].align_y(Alignment::Center).width(Length::Fill), Some(Msg::Section(which))).width(Length::Fill);
    let mut col = column![headrow].spacing(S2);
    if open {
        col = col.push(Column::with_children(lines).spacing(S1));
    }
    well(col).into()
}

fn summary_panel(state: &State) -> El<'_, Msg> {
    let limit = state.limit();
    let count = state.sel.len();
    let any = count > 0;
    let cheat_caption = format!("{}: {}", t("gems.star_chart.cheat_mode"), t(if state.cheat { "gems.star_chart.on" } else { "gems.star_chart.off" }));
    let meta = row![
        chip(Some(Icon::List), format!("{}: {count}/{limit}", t("common.nodes"))),
        chip(Some(if any { Icon::CircleCheck } else { Icon::Info }), t(if any { "common.active" } else { "common.empty" })),
        plain(chip(Some(if state.cheat { Icon::Burst } else { Icon::Gear }), cheat_caption), Some(Msg::Cheat)),
    ]
    .spacing(S2)
    .wrap();

    let code_row = row![field(&t("gems.star_chart.paste_build_code_here"), &state.code, Some(Msg::Code)).width(Length::Fill), icon_button(Icon::Copy, t("gems.star_chart.copy_build_code"), Some(Msg::CopyCode))].spacing(S2).align_y(Alignment::Center);
    let mut search = column![row![field(&t("gems.star_chart.search_nodes_abilities"), &state.search, Some(Msg::Search)).width(Length::Fill), icon_button(Icon::Close, t("gems.star_chart.clear_search"), (!state.search.is_empty()).then_some(Msg::ClearSearch))].spacing(S2).align_y(Alignment::Center)].spacing(S1);
    if state.search.trim().chars().count() >= 2 {
        search = search.push(label(format!("{}: {}", t("gems.star_chart.matches"), state.search_marks.len())));
    }
    let mut stats = vec![Choice::new("", t("native.gems.highlight_stat"))];
    if let Some(c) = &state.chart {
        stats.extend(c.stat_names().into_iter().map(|n| Choice::new(n.clone(), t(&n))));
    }
    let mut filter = column![row![container(choose(stats, &state.stat_filter, Msg::StatFilter)).width(Length::Fill), icon_button(Icon::Close, t("gems.star_chart.clear_stat_highlight"), (!state.stat_filter.is_empty()).then(|| Msg::StatFilter(String::new())))].spacing(S2).align_y(Alignment::Center)].spacing(S1);
    if !state.stat_filter.is_empty() {
        filter = filter.push(label(format!("{}: {}", t("gems.star_chart.highlighted_nodes"), state.stat_marks.len())));
    }
    let mut templates = vec![Choice::new("", t("native.gems.templates"))];
    templates.extend(state.templates.iter().map(|(n, _)| Choice::new(n.clone(), n.clone())));
    let save_tip = if state.cheat { t("gems.star_chart.disable_cheat_mode_before_saving_templat_aaf290") } else { t("gems.star_chart.save_template") };
    let mut tpl = row![container(choose(templates, &state.template, Msg::Template)).width(Length::Fill), tip(button(Kind::Primary, None, t("common.save"), (!state.cheat).then_some(Msg::Save)), save_tip)].spacing(S2).align_y(Alignment::Center);
    if !state.template.is_empty() {
        tpl = tpl.push(icon_button(Icon::Pen, t("gems.star_chart.rename_template"), Some(Msg::Rename)));
        tpl = tpl.push(icon_button(Icon::Trash, t("gems.star_chart.delete_template"), Some(Msg::Delete)));
    }

    let io = row![
        tip(button(Kind::Secondary, Some(Icon::Download), t("common.export"), Some(Msg::Export)), t("gems.star_chart.export_all_templates_to_a_file")),
        tip(button(Kind::Secondary, Some(Icon::Import), t("gems.star_chart.import"), (!state.importing).then_some(Msg::Import)), t("gems.star_chart.import_templates_from_a_file")),
    ]
    .spacing(S2)
    .wrap();

    let mut col = column![heading(t("gems.star_chart.current_build")), meta, code_row, search, filter, tpl, io, divider()].spacing(CONTROL_GAP);
    if !any {
        col = col.push(muted(t("gems.star_chart.select_nodes_to_calculate_stats")));
    } else if let Some(c) = &state.chart {
        col = col.push(label(t("gems.star_chart.nodes_active_count_limit").replace("{count}", &count.to_string()).replace("{limit}", &limit.to_string())));
        let s = c.summary(&state.sel);
        if !s.stats.is_empty() {
            col = col.push(section(state, Section::Stats, t("gems.star_chart.aggregated_stats"), s.stats.iter().map(|(n, p, v)| stat_line(n, *v, *p)).collect()));
        }
        if !s.abilities.is_empty() {
            col = col.push(section(state, Section::Abilities, t("gems.star_chart.active_abilities"), s.abilities.iter().map(|a| body(t(a)).into()).collect()));
        }
        if !s.obtainables.is_empty() {
            col = col.push(section(state, Section::Obtainables, t("gems.star_chart.obtainables"), s.obtainables.iter().map(|(n, k)| body(format!("{}{}", if *k > 1 { format!("{k}x ") } else { String::new() }, t(n))).into()).collect()));
        }
    }
    card(scroll(container(col).padding(iced::Padding { right: 10.0, ..Default::default() }))).height(Length::Fill).into()
}

fn modal_card<'a>(state: &'a State, modal: &'a Modal) -> El<'a, Msg> {
    let (title_, msg_, input) = match modal {
        Modal::Save => (t("gems.star_chart.save_template"), t("gems.star_chart.enter_a_name_for_your_build"), true),
        Modal::Rename(_) => (t("gems.star_chart.rename_template"), t("gems.star_chart.enter_a_new_name"), true),
        Modal::Delete(name) => (t("gems.star_chart.delete_template"), t("gems.star_chart.are_you_sure_you_want_to_delete_name").replace("{name}", name), false),
    };
    let mut content = column![muted(msg_)].spacing(S3);
    if input {
        content = content.push(field(&t("gems.star_chart.template_name"), &state.name, Some(Msg::Name)).id(NAME_ID).on_submit(Msg::ConfirmModal));
    }
    let danger = matches!(modal, Modal::Delete(_));
    let actions = vec![button(Kind::Ghost, None, t("common.cancel"), Some(Msg::CloseModal)), button(if danger { Kind::Danger } else { Kind::Primary }, None, t("gems.star_chart.confirm"), Some(Msg::ConfirmModal))];
    dialog(title_, None, content, actions, Msg::CloseModal, 380.0)
}

pub fn view(state: &State) -> El<'_, Msg> {
    let base: El<'_, Msg> = row![container(chart_panel(state)).width(Length::FillPortion(3)).height(Length::Fill), container(summary_panel(state)).width(Length::Fixed(340.0)).height(Length::Fill)].spacing(SURFACE_GAP).height(Length::Fill).into();
    match &state.modal {
        Some(m) => modal(base, modal_card(state, m), Msg::CloseModal),
        None => base,
    }
}
