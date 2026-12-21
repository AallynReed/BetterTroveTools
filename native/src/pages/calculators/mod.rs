//! Calculators: power rank, mastery, magic find and light, as web/views/calculators.html.
//! The inputs are kept in `ui_preferences.state_calculators`, shared with the web app.

mod api;
mod math;

use iced::font::Weight;
use iced::widget::{column, container, responsive, row, Column, Row, Space};
use iced::{Alignment, Background, Color, Element, Length, Size, Task};

use super::settings::Choice;
use super::{Cx, Shared};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;
use math::{Item, Kind as ItemKind, Snapshot, StarMf};

/// Trove's light hue, used only to mark the Light calculator as the web view does.
const LIGHT_HUE: Color = Color::from_rgb(0.0, 0xbc as f32 / 255.0, 0xd4 as f32 / 255.0);
const STATE_KEY: &str = "state_calculators";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    PowerRank,
    Mastery,
    MagicFind,
    Light,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::PowerRank => "pr-tab",
            Tab::Mastery => "mastery-tab",
            Tab::MagicFind => "mf-tab",
            Tab::Light => "light-tab",
        }
    }

    fn from_key(key: &str) -> Option<Tab> {
        match key.trim_end_matches("-tab") {
            "pr" => Some(Tab::PowerRank),
            "mastery" => Some(Tab::Mastery),
            "mf" => Some(Tab::MagicFind),
            "light" => Some(Tab::Light),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    PowerRank,
    MagicFind,
    Light,
}

#[derive(Debug, Clone, PartialEq, Default)]
enum Star {
    #[default]
    Empty,
    Parsing,
    Parsed {
        paths: u64,
        mf: StarMf,
    },
    Invalid,
}

#[derive(Debug)]
pub struct State {
    tab: Tab,
    pinned_tab: bool,
    hydrated: bool,
    pr: Vec<Item>,
    mf: Vec<Item>,
    light: Vec<Item>,
    trove: f64,
    geode: f64,
    lilypad: bool,
    code: String,
    template: String,
    templates: Vec<(String, String)>,
    star: Star,
    parse_seq: u64,
}

impl Default for State {
    fn default() -> Self {
        State {
            tab: Tab::PowerRank,
            pinned_tab: false,
            hydrated: false,
            pr: math::pr_items(),
            mf: math::mf_items(),
            light: math::light_items(),
            trove: 900.0,
            geode: 100.0,
            lilypad: true,
            code: String::new(),
            template: String::new(),
            templates: Vec::new(),
            star: Star::Empty,
            parse_seq: 0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(Tab),
    Reset(Tab),
    Toggle(List, usize, bool),
    Slide(List, usize, f32),
    Number(List, usize, f64),
    Trove(f64),
    Geode(f64),
    Lilypad(bool),
    Code(String),
    Template(Choice),
    Templates(Result<Vec<(String, String)>, String>),
    Parsed(u64, Result<(u64, StarMf), String>),
}

impl State {
    fn list(&mut self, list: List) -> &mut Vec<Item> {
        match list {
            List::PowerRank => &mut self.pr,
            List::MagicFind => &mut self.mf,
            List::Light => &mut self.light,
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { tab: self.tab.key().into(), lilypad: self.lilypad, trove: self.trove, geode: self.geode, code: self.code.clone(), template: self.template.clone() }
    }

    fn persist(&self, cx: &mut Cx) {
        cx.set_pref(STATE_KEY, math::snapshot(&self.snapshot(), &self.mf, &self.pr, &self.light));
    }

    /// The saved build whose code is exactly this one, if any.
    fn sync_template(&mut self) {
        let code = self.code.trim();
        self.template = self.templates.iter().find(|(_, c)| !code.is_empty() && c == code).map(|(n, _)| n.clone()).unwrap_or_default();
    }

    fn parse(&mut self) -> Task<Message> {
        self.parse_seq += 1;
        let seq = self.parse_seq;
        let code = self.code.trim().to_string();
        if code.is_empty() {
            self.star = Star::Empty;
            return Task::none();
        }
        self.star = Star::Parsing;
        api::parse_code(code).map(move |r| Message::Parsed(seq, r))
    }
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    if state.hydrated {
        return Task::none();
    }
    state.hydrated = true;
    if let Some(saved) = cx.shared.settings.pref(STATE_KEY) {
        let pinned = state.tab;
        let mut snap = state.snapshot();
        math::restore_snapshot(saved, &mut snap, &mut state.mf, &mut state.pr, &mut state.light);
        state.tab = if state.pinned_tab { pinned } else { Tab::from_key(&snap.tab).unwrap_or(Tab::PowerRank) };
        (state.trove, state.geode, state.lilypad, state.code, state.template) = (snap.trove, snap.geode, snap.lilypad, snap.code, snap.template);
    }
    Task::batch([api::templates().map(Message::Templates), state.parse()])
}

#[cfg(test)]
pub fn accepts_tab(tab: &str) -> bool {
    Tab::from_key(tab).is_some()
}

pub fn open_tab(state: &mut State, tab: &str) {
    if let Some(t) = Tab::from_key(tab) {
        state.tab = t;
        state.pinned_tab = true;
    }
}

pub fn event(_state: &mut State, _event: &Event, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    let mut task = Task::none();
    match message {
        Message::Tab(tab) => state.tab = tab,
        Message::Reset(Tab::PowerRank) => state.pr.iter_mut().for_each(math::reset_pr),
        Message::Reset(Tab::Mastery) => (state.trove, state.geode) = (900.0, 100.0),
        Message::Reset(Tab::MagicFind) => {
            state.mf.iter_mut().for_each(math::reset_mf);
            state.code.clear();
            state.template.clear();
            task = state.parse();
        }
        Message::Reset(Tab::Light) => state.light.iter_mut().for_each(math::reset_light),
        Message::Toggle(list, i, on) => {
            if let Some(item) = state.list(list).get_mut(i) {
                item.on = on;
            }
        }
        Message::Slide(list, i, v) => {
            if let Some(item) = state.list(list).get_mut(i) {
                item.num = f64::from(v);
            }
        }
        Message::Number(list, i, v) => {
            if let Some(item) = state.list(list).get_mut(i) {
                item.num = if list == List::Light { v } else { v.trunc() };
            }
        }
        Message::Trove(v) => state.trove = v.trunc(),
        Message::Geode(v) => state.geode = v.trunc(),
        Message::Lilypad(on) => state.lilypad = on,
        Message::Code(code) => {
            state.code = code.trim().to_string();
            state.sync_template();
            task = state.parse();
        }
        Message::Template(choice) => {
            state.template = choice.key.clone();
            if let Some((_, code)) = state.templates.iter().find(|(n, _)| *n == choice.key) {
                if *code != state.code {
                    state.code = code.clone();
                    task = state.parse();
                }
            }
        }
        Message::Templates(result) => {
            state.templates = result.unwrap_or_default();
            state.sync_template();
            return Task::none();
        }
        Message::Parsed(seq, result) => {
            if seq == state.parse_seq {
                state.star = match result {
                    Ok((paths, mf)) => Star::Parsed { paths, mf },
                    Err(_) => Star::Invalid,
                };
            }
            return Task::none();
        }
    }
    state.persist(cx);
    task
}

pub fn view<'a>(state: &'a State, _shared: &'a Shared) -> Element<'a, Message> {
    let tabs = tab_bar(
        vec![
            (Tab::PowerRank, Some(Icon::Star), t("common.power_rank")),
            (Tab::Mastery, Some(Icon::Crown), t("calculators.mastery")),
            (Tab::MagicFind, Some(Icon::Gem), t("calculators.magic_find")),
            (Tab::Light, Some(Icon::Sun), t("common.light")),
        ],
        state.tab,
        Message::Tab,
    );
    let body = match state.tab {
        Tab::PowerRank => power_rank(state),
        Tab::Mastery => mastery(state),
        Tab::MagicFind => magic_find(state),
        Tab::Light => light(state),
    };
    container(column![tabs, body].spacing(SURFACE_GAP)).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into()
}

// --- Shared pieces -----------------------------------------------------------------------

/// The total over a tab: an eyebrow, the number in the tab's hue, chips, and Reset.
fn header<'a>(caption: String, total: String, hue: fn(&iced::Theme) -> Color, chips: Vec<Element<'a, Message>>, tab: Tab) -> Element<'a, Message> {
    let total_box = column![micro(caption, MUTED), text(total, FS_DISPLAY, INK, Weight::ExtraBold).line_height(1.0).style(move |theme: &iced::Theme| iced::widget::text::Style { color: Some(hue(theme)) })].spacing(S1);
    let chips = Row::with_children(chips).spacing(S2).wrap();
    let content = row![total_box, container(chips).width(Length::Fill).padding([0.0, S4]), button(Kind::Secondary, Some(Icon::RotateLeft), t("calculators.reset_defaults"), Some(Message::Reset(tab)))].spacing(S4).align_y(Alignment::Center);
    container(content)
        .padding(SURFACE_PADDING)
        .width(Length::Fill)
        .style(move |theme| container::Style { background: Some(Background::Color(PANEL)), border: border(alpha(hue(theme), 0.55), RADIUS_SURFACE), text_color: Some(INK), ..Default::default() })
        .into()
}

/// A summary chip: a bold name and its value.
fn chip<'a>(name: String, value: String) -> Element<'a, Message> {
    container(row![text(name, FS_LABEL, INK, Weight::Bold), label(value).color(INK)].spacing(S1).align_y(Alignment::Center))
        .padding([4, 10])
        .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_PILL), ..Default::default() })
        .into()
}

/// Cards in columns at least 280 wide, each hugging its own height.
fn cards<'a>(items: Vec<Element<'a, Message>>, max_width: Option<f32>) -> Element<'a, Message> {
    let mut items: Vec<Option<Element<'a, Message>>> = items.into_iter().map(Some).collect();
    let n = items.len();
    let cell = std::cell::RefCell::new(std::mem::take(&mut items));
    let grid = responsive(move |size: Size| {
        let mut slots = cell.borrow_mut();
        let columns = (((size.width + SURFACE_GAP) / (280.0 + SURFACE_GAP)).floor() as usize).max(1);
        let width = max_width.map_or(Length::FillPortion(1), |w| Length::Fixed(w.min((size.width - SURFACE_GAP * (columns as f32 - 1.0)) / columns as f32)));
        let mut col = Column::new().spacing(SURFACE_GAP);
        let mut i = 0;
        while i < n {
            let mut line = Row::new().spacing(SURFACE_GAP).align_y(Alignment::Start);
            for c in 0..columns {
                match slots.get_mut(i + c).and_then(Option::take) {
                    Some(el) => line = line.push(container(el).width(width)),
                    None if max_width.is_none() => line = line.push(Space::new().width(Length::FillPortion(1))),
                    None => {}
                }
            }
            col = col.push(line);
            i += columns;
        }
        scroll(col).into()
    });
    grid.into()
}

fn item_card<'a>(name: String, badge_text: String, tone: PillTone, control: Element<'a, Message>) -> Element<'a, Message> {
    card(column![row![body(name).font(weight(Weight::Medium)).width(Length::Fill), badge(badge_text, tone)].spacing(S2).align_y(Alignment::Center), control].spacing(CONTROL_GAP)).into()
}

fn slider_row<'a>(value: f64, min: f64, slider_max: f64, number_max: f64, step: f64, on_slide: impl Fn(f32) -> Message + 'a, on_number: impl Fn(f64) -> Message + 'a) -> Element<'a, Message> {
    let shown = value.clamp(min, slider_max) as f32;
    row![
        container(slider(min as f32..=slider_max as f32, shown, step as f32, on_slide)).width(Length::Fill),
        number_field(value, 0.0, number_max, on_number)
    ]
    .spacing(CONTROL_GAP)
    .align_y(Alignment::Center)
    .into()
}

fn warning_hue(_: &iced::Theme) -> Color {
    WARNING
}

fn light_hue(_: &iced::Theme) -> Color {
    LIGHT_HUE
}

// --- Tabs ----------------------------------------------------------------------------------

fn power_rank(state: &State) -> Element<'_, Message> {
    let (mastery_pr, patron) = math::pr_breakdown(&state.pr);
    let mut chips = vec![chip(t("calculators.mastery_pr"), math::grouped(mastery_pr, 4))];
    if patron {
        chips.push(chip(t("common.patron"), String::new()));
    }
    let head = header(t("calculators.total_power_rank"), math::grouped(math::pr_total(&state.pr), 4), warning_hue, chips, Tab::PowerRank);
    let items = state
        .pr
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let badge_text = tf("calculators.val_pr", &[("val", &math::grouped(math::pr_value(item), 4))]);
            let control: Element<'_, Message> = if item.is_switch() {
                toggle(item.on, move |on| Message::Toggle(List::PowerRank, i, on))
            } else {
                let min = if matches!(item.kind, ItemKind::PrMastery | ItemKind::PrGeodeMastery) { 1.0 } else { 0.0 };
                slider_row(item.num, min, item.top(), math::pr_number_max(item), 1.0, move |v| Message::Slide(List::PowerRank, i, v), move |v| Message::Number(List::PowerRank, i, v))
            };
            item_card(t(&item.name), badge_text, PillTone::Warning, control)
        })
        .collect();
    column![head, cards(items, None)].spacing(SURFACE_GAP).into()
}

fn mastery(state: &State) -> Element<'_, Message> {
    let m = math::mastery(state.trove, state.geode);
    let stat = |value: String, glyph: Icon, name: String, hue: Color| -> Element<'_, Message> {
        container(column![text(value, FS_TITLE, hue, Weight::Bold), row![icon(glyph, 14.0, MUTED), label(name)].spacing(S1).align_y(Alignment::Center)].spacing(2))
            .padding([S2, S3])
            .style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() })
            .into()
    };
    let chips = vec![
        stat(m.damage.clone(), Icon::Burst, t("calculators.damage"), INK),
        stat(m.health.clone(), Icon::Heart, t("common.health"), INK),
        stat(m.light.clone(), Icon::Sun, t("common.light"), LIGHT_HUE),
        stat(m.magic_find.clone(), Icon::Gem, t("calculators.magic_find"), INK),
    ];
    let head = header(t("calculators.total_mastery_power_rank"), math::grouped(m.power_rank, 3), warning_hue, chips, Tab::Mastery);
    let trove = item_card(
        t("calculators.trove_mastery"),
        t("calculators.soft_cap_1000"),
        PillTone::Neutral,
        slider_row(state.trove, 0.0, 1100.0, 2000.0, 1.0, |v| Message::Trove(f64::from(v)), Message::Trove),
    );
    let geode = item_card(
        t("calculators.geode_mastery"),
        t("calculators.soft_cap_100"),
        PillTone::Neutral,
        slider_row(state.geode, 0.0, 150.0, 200.0, 1.0, |v| Message::Geode(f64::from(v)), Message::Geode),
    );
    column![head, cards(vec![trove, geode], Some(360.0))].spacing(SURFACE_GAP).into()
}

fn magic_find(state: &State) -> Element<'_, Message> {
    let star = match &state.star {
        Star::Parsed { mf, .. } => *mf,
        _ => StarMf::default(),
    };
    let s = math::mf_stats(&state.mf, star);
    let mut chips = vec![chip(t("calculators.base_mf"), math::grouped(s.flat, 3)), chip(t("calculators.bonus"), format!("+{}%", math::js_num(s.bonus)))];
    if s.star_flat > 0.0 || s.star_pct > 0.0 {
        chips.push(chip(t("common.star_chart"), star_text(s.star_flat, s.star_pct)));
    }
    if s.patron > 1.0 {
        chips.push(chip(t("common.patron"), format!("x{}", math::js_num(s.patron))));
    }
    let head = header(t("calculators.total_magic_find"), math::grouped(s.total, 3), accent, chips, Tab::MagicFind);
    let mut items: Vec<Element<'_, Message>> = state
        .mf
        .iter()
        .enumerate()
        .map(|(i, item)| {
            let v = match item.kind {
                ItemKind::Mastery => (item.num - 500.0).max(0.0),
                _ if item.is_switch() => item.value,
                _ => item.num,
            };
            let (badge_text, tone) = if item.kind == ItemKind::PatronSwitch {
                (tf("calculators.val_multiplier", &[("val", &math::js_num(item.value))]), PillTone::Warning)
            } else if item.percentage {
                (tf("calculators.val_mf_c4ae44", &[("val", &math::js_num(v))]), PillTone::Success)
            } else {
                (tf("calculators.val_mf", &[("val", &math::js_num(v))]), PillTone::Accent)
            };
            let control: Element<'_, Message> = if item.is_switch() {
                toggle(item.on, move |on| Message::Toggle(List::MagicFind, i, on))
            } else {
                let min = if item.kind == ItemKind::Mastery { 1.0 } else { 0.0 };
                slider_row(item.num, min, item.top(), item.top(), 1.0, move |v| Message::Slide(List::MagicFind, i, v), move |v| Message::Number(List::MagicFind, i, v))
            };
            item_card(t(&item.name), badge_text, tone, control)
        })
        .collect();
    items.push(star_chart_card(state));
    column![head, cards(items, None)].spacing(SURFACE_GAP).into()
}

fn star_text(flat: f64, pct: f64) -> String {
    let mut parts = Vec::new();
    if flat > 0.0 {
        parts.push(format!("+{}", math::js_num(flat)));
    }
    if pct > 0.0 {
        parts.push(format!("+{}%", math::js_num(pct)));
    }
    parts.join(" / ")
}

fn star_chart_card(state: &State) -> Element<'_, Message> {
    let mut options = vec![Choice { key: String::new(), text: t("common.load_saved_star_chart") }];
    options.extend(state.templates.iter().map(|(name, _)| Choice { key: name.clone(), text: name.clone() }));
    let current = options.iter().find(|c| c.key == state.template).cloned();
    let picker = container(select(options, current, Message::Template)).width(Length::Fill);
    let code = field(&t("calculators.paste_star_chart_build_code"), &state.code, Some(Message::Code)).width(Length::Fill);
    let mut col = column![picker, code].spacing(S2);
    if !state.code.is_empty() {
        let line: Element<'_, Message> = match &state.star {
            Star::Invalid => row![icon(Icon::Warning, 14.0, DANGER_INK), danger_text(t("common.invalid_build_code"))].spacing(S1).align_y(Alignment::Center).into(),
            Star::Parsed { paths, mf } => {
                let found = if mf.flat <= 0.0 && mf.pct <= 0.0 { t("calculators.no_magic_find_stats_detected") } else { star_text(mf.flat, mf.pct) };
                label(format!("{}: {}  |  {}: {}", t("common.nodes"), paths, t("calculators.magic_find"), found)).into()
            }
            _ => label(t("native.loading")).into(),
        };
        col = col.push(line);
    }
    item_card(t("common.star_chart"), t("calculators.mf_only"), PillTone::Warning, col.into())
}

fn light(state: &State) -> Element<'_, Message> {
    let s = math::light_stats(&state.light, state.lilypad);
    let mut chips = vec![chip(t("calculators.base_light"), math::grouped(s.flat, 4))];
    if s.bonus_pct > 0.0 {
        chips.push(chip(t("calculators.bonus"), format!("+{:.0}%", s.bonus_pct)));
    }
    let head = header(t("calculators.total_light"), math::grouped(s.total, 3), light_hue, chips, Tab::Light);
    let mut items: Vec<Element<'_, Message>> = Vec::new();
    for (i, item) in state.light.iter().enumerate() {
        let (value, percent) = math::light_badge(item, state.lilypad);
        let badge_text = if percent { tf("calculators.val_light_6dd238", &[("val", &value)]) } else { tf("calculators.val_light", &[("val", &value)]) };
        let control: Element<'_, Message> = if item.is_switch() {
            toggle(item.on, move |on| Message::Toggle(List::Light, i, on))
        } else {
            slider_row(item.num, 0.0, math::light_slider_max(item), math::light_number_max(item), math::light_step(item), move |v| Message::Slide(List::Light, i, v), move |v| Message::Number(List::Light, i, v))
        };
        items.push(item_card(t(&item.name), badge_text, if percent { PillTone::Success } else { PillTone::Accent }, control));
        if math::is_ally(item) {
            items.push(item_card(t("calculators.blessing_of_the_lilypad"), format!("+15.5% {}", t("common.light")), PillTone::Success, toggle(state.lilypad, Message::Lilypad)));
        }
    }
    column![head, cards(items, None)].spacing(SURFACE_GAP).into()
}
