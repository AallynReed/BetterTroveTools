//! The gem evaluator: web/views/gems_and_builds/gem_evaluator.html and js/gems_and_builds/gem_evaluator.js.

use iced::font::Weight;
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Length, Task};
use serde_json::{json, Value};

use super::api::{self, FocusPlan, FocusTotals, FullEval, Guess, Lookups, NextFocus, Range, SimpleEval};
use super::fmt;
use super::ui::*;
use crate::host::Event;
use crate::i18n::t;
use crate::pages::Cx;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const PREF_KEY: &str = "state_gem_evaluator";
const HISTORY_KEY: &str = "gem_evaluator_history_v1";
const HISTORY_LIMIT: usize = 20;
const RECIPES: [&str; 8] = ["bound_brilliance", "heart_of_darkness", "water_gem_dust", "air_gem_dust", "fire_gem_dust", "diamond_dragonite", "titan_soul", "flux"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Simple,
    Full,
}

#[derive(Debug, Clone, Default)]
struct StatRow {
    kind: Option<i64>,
    value: String,
    extra: i64,
}

#[derive(Debug, Default)]
pub struct State {
    started: bool,
    mode: Mode,
    lookups: Lookups,
    s_type: i64,
    s_tier: i64,
    s_pr: String,
    s_level: String,
    f_type: i64,
    f_tier: i64,
    f_level: String,
    stats: [StatRow; 3],
    simple: Option<SimpleEval>,
    full: Option<FullEval>,
    evaluating: bool,
    guessing: bool,
    guess_seq: u64,
    ranges: [Option<Range>; 3],
    range_seq: u64,
    next: Option<NextFocus>,
    history: Vec<Value>,
    compare: [Option<Value>; 2],
    show_compare: bool,
    show_math: bool,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Lookups(Result<Lookups, String>),
    Mode(Mode),
    SType(String),
    STier(String),
    SPr(String),
    SLevel(String),
    FType(String),
    FTier(String),
    FLevel(String),
    StatValue(usize, String),
    StatType(usize, String),
    Guess,
    Guessed(u64, bool, bool, Result<Guess, String>),
    Submit,
    Simple(Result<SimpleEval, String>),
    Full(Value, Result<FullEval, String>),
    Range(u64, usize, Result<Option<Range>, String>),
    Next(Result<Option<NextFocus>, String>),
    Restore(usize),
    DeleteHistory(String),
    ClearHistory,
    PinHistory(usize, usize),
    PinCurrent(usize),
    Swap,
    CloseCompare,
    Math,
}

fn level_number(s: &str) -> i64 {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| (v.trunc() as i64).clamp(1, 35)).unwrap_or(1)
}

impl State {
    fn available_extra(&self) -> i64 {
        level_number(&self.f_level).min(15) / 5
    }

    fn can_guess(&self) -> bool {
        self.stats.iter().all(|s| !s.value.trim().is_empty() && fmt::number(&s.value) >= 0.0)
    }

    fn needs_guess(&self) -> bool {
        self.stats.iter().any(|s| s.kind.is_none())
    }

    fn invalid(&self) -> bool {
        self.stats.iter().any(|s| s.kind.is_none() || s.value.trim().is_empty() || fmt::number(&s.value) < 0.0)
    }

    fn normalize_spread(&mut self) {
        let max = self.available_extra();
        let mut used = 0;
        for s in &mut self.stats {
            s.extra = s.extra.clamp(0, 3);
            if used + s.extra > max {
                s.extra = (max - used).max(0);
            }
            used += s.extra;
        }
    }

    fn payload(&self) -> Value {
        let stats: Vec<Value> = self.stats.iter().map(|s| json!({"type": s.kind.unwrap_or(0), "value": fmt::json(fmt::number(&s.value)), "extra_containers": s.extra})).collect();
        json!({"type": self.f_type, "tier": self.f_tier, "level": level_number(&self.f_level), "stats": stats})
    }

    fn element(&self) -> i64 {
        if self.stats.iter().any(|s| s.kind == Some(7)) {
            4
        } else {
            1
        }
    }

    fn guess(&mut self, silent: bool, then_evaluate: bool) -> Task<Msg> {
        if !self.can_guess() {
            return Task::none();
        }
        self.guessing = true;
        self.guess_seq += 1;
        let seq = self.guess_seq;
        api::guess_stats(self.payload()).map(move |r| Msg::Guessed(seq, silent, then_evaluate, r))
    }

    fn apply_distribution(&mut self, d: &[i64]) {
        if d.len() == 3 {
            for (s, e) in self.stats.iter_mut().zip(d) {
                s.extra = *e;
            }
        }
    }

    fn refresh_ranges(&mut self) -> Task<Msg> {
        self.range_seq += 1;
        let seq = self.range_seq;
        let element = self.element();
        let level = level_number(&self.f_level);
        let mut tasks = Vec::new();
        for i in 0..3 {
            match self.stats[i].kind {
                None => self.ranges[i] = None,
                Some(kind) => {
                    let p = json!({"tier": self.f_tier, "type": self.f_type, "stat_type": kind, "element": element, "level": level, "extra_containers": self.stats[i].extra});
                    tasks.push(api::stat_range(p).map(move |r| Msg::Range(seq, i, r)));
                }
            }
        }
        Task::batch(tasks)
    }

    /// The web's value watcher: spread kept in bounds, and missing types guessed in full mode.
    fn values_changed(&mut self) -> Task<Msg> {
        self.normalize_spread();
        if self.mode == Mode::Full && self.can_guess() && self.needs_guess() {
            return self.guess(true, false);
        }
        Task::none()
    }

    fn evaluate(&mut self) -> Task<Msg> {
        self.evaluating = true;
        let payload = self.payload();
        api::evaluate(payload.clone()).map(move |r| Msg::Full(payload.clone(), r))
    }

    fn persist_history(&self, cx: &mut Cx) {
        cx.set_pref(HISTORY_KEY, Value::Array(self.history.iter().take(HISTORY_LIMIT).cloned().collect()));
    }

    fn tier_name(&self, tier: i64) -> String {
        Lookups::name(&self.lookups.tiers, tier).unwrap_or_default().to_string()
    }
}

fn hash(payload: &Value) -> String {
    let n = |v: &Value| v.as_f64().map(fmt::js).unwrap_or_default();
    let stats: Vec<String> = payload["stats"].as_array().into_iter().flatten().map(|s| format!("{}:{}:{}", n(&s["type"]), n(&s["value"]), n(&s["extra_containers"]))).collect();
    format!("{}:{}:{}:{}", n(&payload["type"]), n(&payload["tier"]), n(&payload["level"]), stats.join("|"))
}

fn entry(payload: Value, result: &Value) -> Value {
    let stat_names: Vec<Value> = result["stats"].as_array().into_iter().flatten().map(|s| s["display_name"].clone()).collect();
    json!({
        "hash": hash(&payload),
        "savedAt": chrono::Utc::now().timestamp_millis(),
        "payload": payload,
        "summary": {
            "type": result["type"], "type_name": result["type_name"], "tier": result["tier"], "level": result["level"],
            "quality_percent": result["quality_percent"], "calculated_power_rank": result["calculated_power_rank"],
            "element": result["element"], "restriction_name": result["restriction_name"], "stat_names": stat_names,
        }
    })
}

pub fn load(state: &mut State, cx: &Cx) -> Task<Msg> {
    if state.started {
        return Task::none();
    }
    state.started = true;
    (state.s_type, state.s_tier, state.s_level) = (1, 4, "1".into());
    (state.f_type, state.f_tier, state.f_level) = (1, 4, "1".into());
    if let Some(mode) = cx.shared.settings.pref(PREF_KEY).and_then(|v| v.get("activeMode")).and_then(Value::as_str) {
        state.mode = if mode == "full" { Mode::Full } else { Mode::Simple };
    }
    if let Some(list) = cx.shared.settings.pref(HISTORY_KEY).and_then(Value::as_array) {
        state.history = list.iter().take(HISTORY_LIMIT).cloned().collect();
    }
    api::lookups().map(Msg::Lookups)
}

/// Ctrl+G guesses the stats in full mode, as the web's `onHotkey`.
pub fn event(state: &mut State, event: &Event, _cx: &mut Cx) -> Task<Msg> {
    match event.key_char() {
        Some(('g', mods, _)) if mods.command() && state.mode == Mode::Full && state.can_guess() && !state.guessing => state.guess(false, false),
        _ => Task::none(),
    }
}

fn id(s: &str) -> i64 {
    s.parse().unwrap_or(0)
}

pub fn update(state: &mut State, msg: Msg, cx: &mut Cx) -> Task<Msg> {
    match msg {
        Msg::Lookups(Ok(l)) => state.lookups = l,
        Msg::Lookups(Err(e)) => cx.toast_problem(e),
        Msg::Mode(m) => {
            state.mode = m;
            state.simple = None;
            state.full = None;
            cx.set_pref(PREF_KEY, json!({"activeMode": if m == Mode::Full { "full" } else { "simple" }}));
        }
        Msg::SType(v) => state.s_type = id(&v),
        Msg::STier(v) => state.s_tier = id(&v),
        Msg::SPr(v) => state.s_pr = v,
        Msg::SLevel(v) => state.s_level = v,
        Msg::FType(v) => {
            state.f_type = id(&v);
            return Task::batch([state.values_changed(), state.refresh_ranges()]);
        }
        Msg::FTier(v) => {
            state.f_tier = id(&v);
            return Task::batch([state.values_changed(), state.refresh_ranges()]);
        }
        Msg::FLevel(v) => {
            state.f_level = v;
            return Task::batch([state.values_changed(), state.refresh_ranges()]);
        }
        Msg::StatValue(i, v) => {
            state.stats[i].value = v;
            return state.values_changed();
        }
        Msg::StatType(i, v) => {
            state.stats[i].kind = v.parse().ok();
            return state.refresh_ranges();
        }
        Msg::Guess => return state.guess(false, false),
        Msg::Guessed(seq, silent, then_evaluate, r) => {
            if seq != state.guess_seq {
                return Task::none();
            }
            state.guessing = false;
            let mut tasks = Vec::new();
            match r {
                Ok(g) => {
                    for (s, k) in state.stats.iter_mut().zip(&g.guessed_types) {
                        s.kind = Some(*k);
                    }
                    state.apply_distribution(&g.guessed_distribution);
                    tasks.push(state.refresh_ranges());
                }
                Err(e) if !silent => cx.toast_problem(t("gems.gem_evaluator.could_not_guess_stats_error").replace("{error}", &e)),
                Err(_) => {}
            }
            if then_evaluate {
                if state.invalid() {
                    cx.toast_problem(t("gems.gem_evaluator.fill_in_all_three_stat_rows_before_evalu_03eb62"));
                } else {
                    tasks.push(state.evaluate());
                }
            }
            return Task::batch(tasks);
        }
        Msg::Submit => {
            if state.evaluating {
                return Task::none();
            }
            if state.mode == Mode::Simple {
                let pr = fmt::number(&state.s_pr);
                let level = if state.s_level.trim().is_empty() { 1.0 } else { fmt::number(&state.s_level) };
                if !(pr > 0.0) || !(level > 0.0) {
                    cx.toast_problem(t("gems.gem_evaluator.fill_in_power_rank_and_level_before_eval_8bc743"));
                    return Task::none();
                }
                state.evaluating = true;
                return api::evaluate_simple(json!({"type": state.s_type, "tier": state.s_tier, "power_rank": fmt::json(pr), "level": fmt::json(level)})).map(Msg::Simple);
            }
            if state.invalid() && state.can_guess() {
                return state.guess(true, true);
            }
            if state.invalid() {
                cx.toast_problem(t("gems.gem_evaluator.fill_in_all_three_stat_rows_before_evalu_03eb62"));
                return Task::none();
            }
            return state.evaluate();
        }
        Msg::Simple(r) => {
            state.evaluating = false;
            match r {
                Ok(e) => state.simple = Some(e),
                Err(e) => cx.toast_problem(t("gems.gem_evaluator.could_not_evaluate_gem_error").replace("{error}", &e)),
            }
        }
        Msg::Full(payload, r) => {
            state.evaluating = false;
            match r {
                Ok(e) => {
                    state.apply_distribution(&e.guessed_distribution.clone());
                    let first = e.results.first().cloned();
                    state.full = Some(e);
                    if let Some(first) = first {
                        let raw = serde_json::to_value(RawResult::from(&first)).unwrap_or_default();
                        let item = entry(payload.clone(), &raw);
                        let h = item["hash"].clone();
                        state.history.retain(|x| x["hash"] != h);
                        state.history.insert(0, item);
                        state.history.truncate(HISTORY_LIMIT);
                        state.persist_history(cx);
                        state.next = None;
                        return Task::batch([api::next_focus(state.payload()).map(Msg::Next), state.refresh_ranges()]);
                    }
                }
                Err(e) => cx.toast_problem(t("gems.gem_evaluator.could_not_evaluate_gem_error").replace("{error}", &e)),
            }
        }
        Msg::Range(seq, i, r) => {
            if seq == state.range_seq {
                state.ranges[i] = r.ok().flatten();
            }
        }
        Msg::Next(r) => {
            if state.mode == Mode::Full && state.full.as_ref().is_some_and(|f| !f.results.is_empty()) {
                state.next = r.ok().flatten();
            }
        }
        Msg::Restore(i) => {
            let Some(p) = state.history.get(i).map(|e| e["payload"].clone()) else { return Task::none() };
            let n = |v: &Value| v.as_f64().unwrap_or(0.0);
            state.f_type = n(&p["type"]) as i64;
            state.f_tier = n(&p["tier"]) as i64;
            state.f_level = fmt::js(n(&p["level"]));
            for (row, s) in state.stats.iter_mut().zip(p["stats"].as_array().into_iter().flatten()) {
                row.kind = s["type"].as_i64();
                row.value = s["value"].as_f64().map(fmt::js).unwrap_or_default();
                row.extra = s["extra_containers"].as_i64().unwrap_or(0);
            }
            state.mode = Mode::Full;
            cx.set_pref(PREF_KEY, json!({"activeMode": "full"}));
            state.full = None;
            state.next = None;
            return update(state, Msg::Submit, cx);
        }
        Msg::DeleteHistory(h) => {
            state.history.retain(|e| e["hash"].as_str() != Some(&h));
            for slot in &mut state.compare {
                if slot.as_ref().is_some_and(|e| e["hash"].as_str() == Some(&h)) {
                    *slot = None;
                }
            }
            state.persist_history(cx);
        }
        Msg::ClearHistory => {
            state.history.clear();
            state.compare = [None, None];
            state.persist_history(cx);
        }
        Msg::PinHistory(i, slot) => {
            if let Some(e) = state.history.get(i) {
                state.compare[slot] = Some(e.clone());
                state.show_compare = true;
            }
        }
        Msg::PinCurrent(slot) => {
            if let Some(first) = state.full.as_ref().and_then(|f| f.results.first()) {
                let raw = serde_json::to_value(RawResult::from(first)).unwrap_or_default();
                state.compare[slot] = Some(entry(state.payload(), &raw));
                state.show_compare = true;
            }
        }
        Msg::Swap => state.compare.swap(0, 1),
        Msg::CloseCompare => {
            state.compare = [None, None];
            state.show_compare = false;
        }
        Msg::Math => state.show_math = !state.show_math,
    }
    Task::none()
}

/// The fields of a full result a history entry keeps.
#[derive(serde::Serialize)]
struct RawResult {
    #[serde(rename = "type")]
    kind: i64,
    type_name: String,
    tier: Option<i64>,
    level: Option<i64>,
    quality_percent: f64,
    calculated_power_rank: Value,
    element: i64,
    restriction_name: Option<String>,
    stats: Vec<Value>,
}

impl From<&api::FullResult> for RawResult {
    fn from(r: &api::FullResult) -> Self {
        RawResult {
            kind: r.kind,
            type_name: r.type_name.clone(),
            tier: r.tier,
            level: r.level,
            quality_percent: r.quality_percent,
            calculated_power_rank: fmt::json(r.calculated_power_rank),
            element: r.element,
            restriction_name: r.restriction_name.clone(),
            stats: r.stats.iter().map(|s| json!({"display_name": s.display_name})).collect(),
        }
    }
}

// --- View --------------------------------------------------------------------------------

fn number3(v: f64) -> String {
    fmt::locale(v, 0, 3, true)
}

fn gem_icon(kind: i64, light: bool) -> String {
    if light {
        format!("assets/gems/gem_types/{kind}/elements/4.png")
    } else if kind == 2 {
        "assets/gems/misc/empowered.png".into()
    } else {
        "assets/gems/misc/lesser.png".into()
    }
}

fn options(table: &[(String, i64)]) -> Vec<Choice> {
    table.iter().map(|(n, v)| Choice::new(v.to_string(), t(n))).collect()
}

fn focus_plans<'a>(totals: &'a FocusTotals, icon_path: String) -> El<'a, Msg> {
    let mut col = column![text(t("gems.gem_evaluator.focuses_to_finish_upgrading"), FS_BODY, INK, Weight::Semibold)].spacing(S2);
    if !totals.any_cost() {
        col = col.push(row![picture(&[icon_path], 32.0, 32.0), column![text(t("gems.gem_evaluator.no_more_focuses_needed"), FS_BODY, INK, Weight::Bold), label(t("gems.gem_evaluator.this_gem_is_already_fully_upgraded_for_t_4a2e23"))].spacing(2)].spacing(S2).align_y(Alignment::Center));
        return well(col).into();
    }
    let mut tiles = Vec::new();
    for plan in totals.plans() {
        tiles.push(plan_tile(plan, icon_path.clone()));
    }
    well(col.push(wrap(tiles))).into()
}

fn plan_tile<'a>(plan: &'a FocusPlan, icon_path: String) -> El<'a, Msg> {
    let head_ = row![picture(&[icon_path], 28.0, 28.0), column![text(t(&plan.label), FS_BODY, INK, Weight::Bold), label(format!("{} {}", fmt::js(plan.total as f64), t("gems.gem_evaluator.focuses")))].spacing(2)].spacing(S2).align_y(Alignment::Center);
    let focuses: Vec<El<'a, Msg>> = [("superior", "Superior", plan.superior, 3), ("precise", "Precise", plan.precise, 2), ("rough", "Rough", plan.rough, 1)]
        .into_iter()
        .filter(|(_, _, n, _)| *n > 0)
        .map(|(_, name, n, img)| item_chip(format!("assets/gems/augments/{img}.png"), format!("{} {}", n, t(name))))
        .collect();
    let recipes: Vec<El<'a, Msg>> = RECIPES
        .iter()
        .filter_map(|k| {
            let amount = plan.recipe_totals.get(*k).and_then(Value::as_f64).unwrap_or(0.0);
            (amount > 0.0).then(|| {
                let name = k.split('_').map(|p| p[..1].to_uppercase() + &p[1..]).collect::<Vec<_>>().join(" ");
                item_chip(format!("assets/gems/misc/items/{k}.png"), format!("{} {}", number3(amount), t(&name)))
            })
        })
        .collect();
    container(column![head_, wrap(focuses), divider(), wrap(recipes)].spacing(S2)).padding(S3).width(Length::Fixed(300.0)).style(|_| container::Style { background: Some(iced::Background::Color(PANEL)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() }).into()
}

fn item_chip<'a>(path: String, caption_: String) -> El<'a, Msg> {
    container(row![picture(&[path], 18.0, 18.0), label(caption_).color(INK)].spacing(S1).align_y(Alignment::Center))
        .padding([3, 8])
        .style(|_| container::Style { background: Some(iced::Background::Color(RAISED)), border: border(HAIRLINE, RADIUS_PILL), ..Default::default() })
        .into()
}

fn history_panel(state: &State) -> El<'_, Msg> {
    let mut headrow = row![icon(Icon::RotateLeft, 14.0, MUTED), text(t("gems.gem_evaluator.recent_gems"), FS_BODY, INK, Weight::Semibold), Space::new().width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
    if !state.history.is_empty() {
        headrow = headrow.push(icon_button(Icon::Trash, t("gems.gem_evaluator.clear_history"), Some(Msg::ClearHistory)));
    }
    let mut col = column![headrow].spacing(S2);
    if state.history.is_empty() {
        col = col.push(container(column![icon(Icon::Gem, 22.0, MUTED), label(t("gems.gem_evaluator.evaluate_a_gem_to_save_it_here"))].spacing(S2).align_x(Alignment::Center)).padding(S4).center_x(Length::Fill));
    }
    for (i, e) in state.history.iter().enumerate() {
        let s = &e["summary"];
        let n = |v: &Value| v.as_f64().unwrap_or(0.0);
        let kind = n(&s["type"]) as i64;
        let title_ = format!("{}% \u{00b7} {} {}", fmt::fixed(n(&s["quality_percent"]), 1), t("gems.gem_evaluator.pr"), s["calculated_power_rank"].as_f64().map(fmt::js).unwrap_or_default());
        let sub = format!("{} \u{00b7} {} \u{00b7} {} {}", t(&state.tier_name(n(&s["tier"]) as i64)), t(s["type_name"].as_str().unwrap_or_default()), t("gems.gem_evaluator.lv"), s["level"].as_f64().map(fmt::js).unwrap_or_default());
        let stats = s["stat_names"].as_array().into_iter().flatten().filter_map(Value::as_str).map(t).collect::<Vec<_>>().join(" \u{00b7} ");
        let restore = tip(plain(row![picture(&[gem_icon(kind, false)], 28.0, 28.0), column![text(title_, FS_LABEL, INK, Weight::Bold), label(sub), label(stats)].spacing(1)].spacing(S2).align_y(Alignment::Center), Some(Msg::Restore(i))).width(Length::Fill), t("gems.gem_evaluator.click_to_re_evaluate_this_gem"));
        let h = e["hash"].as_str().unwrap_or_default().to_string();
        let actions = row![
            tip(button(Kind::Ghost, None, "A".into(), Some(Msg::PinHistory(i, 0))), t("gems.gem_evaluator.pin_to_compare_a")),
            tip(button(Kind::Ghost, None, "B".into(), Some(Msg::PinHistory(i, 1))), t("gems.gem_evaluator.pin_to_compare_b")),
            icon_button(Icon::Close, t("common.delete"), Some(Msg::DeleteHistory(h))),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        col = col.push(well(column![restore, actions].spacing(S1)).padding(S2));
    }
    card(scroll(container(col).padding(iced::Padding { right: 10.0, ..Default::default() }))).height(Length::Fill).into()
}

fn form_panel(state: &State) -> El<'_, Msg> {
    let modes = segmented(vec![(Mode::Simple, None, t("gems.gem_evaluator.simple_evaluator")), (Mode::Full, None, t("gems.gem_evaluator.full_evaluator"))], state.mode, Msg::Mode);
    let lead = if state.mode == Mode::Simple { t("gems.gem_evaluator.estimate_gem_quality_using_only_power_ra_f90ece") } else { t("gems.gem_evaluator.back_calculate_a_gem_s_quality_from_its_15455d") };
    let mut col = column![modes, column![head(Icon::Search, t("common.gem_evaluator")), muted(lead)].spacing(S1)].spacing(S3);
    let types = options(&state.lookups.types);
    let tiers = options(&state.lookups.tiers);
    if state.mode == Mode::Simple {
        col = col.push(
            row![
                labelled(label(t("common.type")).into(), choose(types, &state.s_type.to_string(), Msg::SType)),
                labelled(label(t("common.rarity")).into(), choose(tiers, &state.s_tier.to_string(), Msg::STier)),
                labelled(label(t("common.power_rank")).into(), field("", &state.s_pr, Some(Msg::SPr)).on_submit(Msg::Submit)),
            ]
            .spacing(CONTROL_GAP),
        );
        col = col.push(row![labelled(label(t("common.level")).into(), field("", &state.s_level, Some(Msg::SLevel)).on_submit(Msg::Submit)), Space::new().width(Length::FillPortion(2))].spacing(CONTROL_GAP));
    } else {
        col = col.push(
            row![
                labelled(label(t("common.type")).into(), choose(types, &state.f_type.to_string(), Msg::FType)),
                labelled(label(t("common.rarity")).into(), choose(tiers, &state.f_tier.to_string(), Msg::FTier)),
                labelled(label(t("common.level")).into(), field("", &state.f_level, Some(Msg::FLevel)).on_submit(Msg::Submit)),
            ]
            .spacing(CONTROL_GAP),
        );
        let spread = state.stats.iter().map(|s| s.extra.to_string()).collect::<Vec<_>>().join(" / ");
        let guess_caption = if state.guessing { "\u{2026}".to_string() } else { t("gems.gem_evaluator.guess_stats") };
        col = col.push(
            row![
                label(format!("{}:", t("gems.gem_evaluator.guessed_proc_spread"))),
                text(spread, FS_LABEL, INK, Weight::Bold),
                help(t("gems.gem_evaluator.extra_containers_behind_each_stat_in_the_baf599")),
                Space::new().width(Length::Fill),
                tip(button(Kind::Secondary, None, guess_caption, (!state.guessing && state.can_guess()).then_some(Msg::Guess)), format!("{}: Ctrl+G", t("gems.gem_evaluator.hotkey"))),
            ]
            .spacing(S1)
            .align_y(Alignment::Center),
        );
        let base: Vec<(String, i64)> = state.lookups.stat_types.iter().filter(|(_, v)| *v <= 7).cloned().collect();
        for i in 0..3 {
            let taken: Vec<i64> = (0..3).filter(|j| *j != i).filter_map(|j| state.stats[j].kind).collect();
            let mut opts = vec![Choice::new("", format!("({})", t("gems.gem_evaluator.select_stat")))];
            opts.extend(base.iter().filter(|(_, v)| !taken.contains(v)).map(|(n, v)| Choice::new(v.to_string(), t(n))));
            let current = state.stats[i].kind.map(|k| k.to_string()).unwrap_or_default();
            let mut block = column![row![field(&t("gems.gem_evaluator.stat_value"), &state.stats[i].value, Some(move |v| Msg::StatValue(i, v))).on_submit(Msg::Submit).width(Length::Fill), choose(opts, &current, move |v| Msg::StatType(i, v))].spacing(S2).align_y(Alignment::Center)].spacing(S1);
            if let (Some(r), Some(_)) = (state.ranges[i], state.stats[i].kind) {
                let v = fmt::number(&state.stats[i].value);
                let out = v != 0.0 && !v.is_nan() && (v < r.min_value || v > r.max_value);
                let mut hint = row![label(format!("{}: {} - {}", t("gems.gem_evaluator.typical_range"), number3(r.min_value), number3(r.max_value))).color(if out { WARNING } else { MUTED })].spacing(S2);
                let span = r.max_value - r.min_value;
                if v > 0.0 && span > 0.0 {
                    let pct = ((v - r.min_value) / span * 100.0).clamp(0.0, 100.0);
                    hint = hint.push(Space::new().width(Length::Fill)).push(label(format!("{}%", fmt::fixed(pct, 0))).color(INK));
                }
                block = block.push(hint);
            }
            col = col.push(block);
        }
    }
    let caption_ = if state.evaluating { "\u{2026}".to_string() } else { t("gems.gem_evaluator.calculate_gem") };
    col = col.push(button(Kind::Primary, None, caption_, (!state.evaluating).then_some(Msg::Submit)));
    card(col).into()
}

fn compare_panel(state: &State) -> Option<El<'_, Msg>> {
    if !state.show_compare || state.compare.iter().all(Option::is_none) {
        return None;
    }
    let slot = |i: usize, name: &'static str| -> El<'_, Msg> {
        let body_: El<'_, Msg> = match &state.compare[i] {
            Some(e) => {
                let s = &e["summary"];
                let n = |v: &Value| v.as_f64().unwrap_or(0.0);
                row![
                    picture(&[gem_icon(n(&s["type"]) as i64, false)], 28.0, 28.0),
                    column![
                        text(format!("{}%", fmt::fixed(n(&s["quality_percent"]), 2)), FS_HEADING, INK, Weight::Bold),
                        label(format!("{} {}", t("gems.gem_evaluator.pr"), fmt::js(n(&s["calculated_power_rank"])))),
                        label(format!("{} \u{00b7} {} \u{00b7} {} {}", t(&state.tier_name(n(&s["tier"]) as i64)), t(s["type_name"].as_str().unwrap_or_default()), t("gems.gem_evaluator.lv"), fmt::js(n(&s["level"])))),
                    ]
                    .spacing(1)
                ]
                .spacing(S2)
                .align_y(Alignment::Center)
                .into()
            }
            None => label(t(if i == 0 { "gems.gem_evaluator.pin_a_gem_to_slot_a" } else { "gems.gem_evaluator.pin_a_gem_to_slot_b" })).into(),
        };
        well(column![micro(name.into(), MUTED), body_].spacing(S1)).into()
    };
    let delta: El<'_, Msg> = match (&state.compare[0], &state.compare[1]) {
        (Some(a), Some(b)) => {
            let n = |e: &Value, k: &str| e["summary"][k].as_f64().unwrap_or(0.0);
            let q: f64 = fmt::fixed(n(b, "quality_percent") - n(a, "quality_percent"), 2).parse().unwrap_or(0.0);
            let pr = n(b, "calculated_power_rank") - n(a, "calculated_power_rank");
            let tone = |v: f64| if v >= 0.0 { SUCCESS } else { DANGER_INK };
            column![
                row![label(t("gems.gem_evaluator.quality")), text(format!("{}{}%", if q >= 0.0 { "+" } else { "" }, fmt::js(q)), FS_BODY, tone(q), Weight::Bold)].spacing(S2),
                row![label(t("gems.gem_evaluator.pr")), text(format!("{}{}", if pr >= 0.0 { "+" } else { "" }, fmt::js(pr)), FS_BODY, tone(pr), Weight::Bold)].spacing(S2),
            ]
            .spacing(S1)
            .into()
        }
        _ => label(t("gems.gem_evaluator.pin_gems_to_a_and_b_to_compare")).into(),
    };
    let both = state.compare.iter().all(Option::is_some);
    let headrow = row![
        head(Icon::Sliders, t("gems.gem_evaluator.compare")),
        Space::new().width(Length::Fill),
        icon_button(Icon::RotateLeft, t("gems.gem_evaluator.swap_a_and_b"), both.then_some(Msg::Swap)),
        icon_button(Icon::Close, t("gems.gem_evaluator.close_compare"), Some(Msg::CloseCompare)),
    ]
    .spacing(S1)
    .align_y(Alignment::Center);
    Some(card(column![headrow, row![slot(0, "A"), container(delta).width(Length::Fixed(160.0)).center_x(Length::Fixed(160.0)), slot(1, "B")].spacing(S3).align_y(Alignment::Center)].spacing(S3)).into())
}

fn simple_results(state: &State) -> Vec<El<'_, Msg>> {
    let Some(e) = &state.simple else { return Vec::new() };
    let mut cards = Vec::new();
    for r in &e.results {
        let best = e.best_match.as_ref().is_some_and(|b| b.kind == r.kind && b.tier == r.tier);
        let head_ = row![picture(&[gem_icon(r.kind, false)], 32.0, 32.0), column![text(format!("{} {}", t(&r.tier_name), t(&r.type_name)), FS_BODY, INK, Weight::Bold), label(format!("{} {}", t("common.level"), r.level))].spacing(2)].spacing(S2).align_y(Alignment::Center);
        let meta = row![stat(t("gems.gem_evaluator.power_rank_range"), format!("{} - {}", number3(r.min_power_rank), number3(r.max_power_rank))), stat(t("gems.gem_evaluator.estimated_quality"), format!("{}%", fmt::fixed(r.quality_percent, 2)))].spacing(S2);
        let mut col = column![head_, meta.wrap()].spacing(S3);
        if !r.is_within_range {
            col = col.push(label(t("gems.gem_evaluator.input_warning")).color(WARNING));
        }
        col = col.push(focus_plans(&r.focus_totals, gem_icon(r.kind, false)));
        cards.push(if best { best_well(col).into() } else { card(col).into() });
    }
    cards
}

fn full_results(state: &State) -> Vec<El<'_, Msg>> {
    let Some(e) = &state.full else { return Vec::new() };
    let mut cards = Vec::new();
    for r in &e.results {
        let best = e.best_match.as_ref().is_some_and(|b| b.kind == r.kind);
        let light = r.stats.iter().any(|s| s.kind == 7);
        let icon_path = gem_icon(r.kind, light);
        let pr = fmt::js(r.calculated_power_rank);
        let bar = row![
            picture(&[icon_path.clone()], 40.0, 40.0),
            stat(t("gems.gem_evaluator.quality"), format!("{}%", fmt::fixed(r.quality_percent, 2))),
            stat(t("common.power_rank"), pr.clone()),
            Space::new().width(Length::Fill),
            tip(button(Kind::Secondary, None, t("gems.gem_evaluator.pin_a"), Some(Msg::PinCurrent(0))), t("gems.gem_evaluator.pin_to_compare_slot_a")),
            tip(button(Kind::Secondary, None, t("gems.gem_evaluator.pin_b"), Some(Msg::PinCurrent(1))), t("gems.gem_evaluator.pin_to_compare_slot_b")),
        ]
        .spacing(S2)
        .align_y(Alignment::Center);
        let mut sub = format!("{}: {}", t("common.element"), t(&r.element_name));
        if let Some(rn) = r.restriction_name.as_deref().filter(|s| !s.is_empty()) {
            sub.push_str(&format!(" \u{00b7} {}: {}", t("common.restriction"), t(rn)));
        }
        let mut col = column![bar, column![heading(t(&r.type_name)), label(sub)].spacing(2)].spacing(S3);
        col = col.push(row![stat(t("gems.gem_evaluator.gem_type"), t(&r.type_name)), stat(t("common.power_rank"), pr), stat(t("common.restriction"), t(r.restriction_name.as_deref().unwrap_or_default()))].spacing(S2).wrap());
        if r.has_issues {
            let mut w = column![text(t("gems.gem_evaluator.input_warning"), FS_BODY, WARNING, Weight::Bold)].spacing(2);
            for i in &r.issues {
                w = w.push(label(t(i)).color(INK));
            }
            col = col.push(well(w));
        }
        if let Some(n) = state.next.as_ref().filter(|n| !n.per_stat.is_empty()) {
            let pick = |p: &Option<api::FocusPick>, lbl: String, gain: fn(&api::FocusPick) -> String, to: fn(&api::FocusPick) -> String| -> El<'_, Msg> {
                match p {
                    Some(p) => well(column![label(lbl), text(t(&p.stat_display_name), FS_BODY, INK, Weight::Bold), row![text(gain(p), FS_LABEL, SUCCESS, Weight::Bold), label(to(p))].spacing(S2)].spacing(2)).into(),
                    None => Space::new().into(),
                }
            };
            col = col.push(column![
                row![icon(Icon::Burst, 14.0, MUTED), text(t("gems.gem_evaluator.best_stat_to_focus_next"), FS_BODY, INK, Weight::Semibold)].spacing(S1).align_y(Alignment::Center),
                row![
                    pick(&n.best_for_quality, t("gems.gem_evaluator.biggest_quality_lift"), |p| format!("+{}%", fmt::js(p.quality_gain_percent)), |p| format!("\u{2192} {}%", fmt::fixed(p.resulting_quality_percent, 2))),
                    pick(&n.best_for_power_rank, t("gems.gem_evaluator.biggest_power_rank_lift"), |p| format!("+{} PR", fmt::js(p.pr_gain)), |p| format!("\u{2192} {}", fmt::js(p.resulting_power_rank))),
                ]
                .spacing(S2)
            ]
            .spacing(S2));
        }
        if let Some(h) = r.headline_cost.as_ref().filter(|_| r.focus_totals.any_cost()) {
            col = col.push(row![label(format!("{} ({}):", t("gems.gem_evaluator.total_to_perfect"), t(&h.label))), text(format!("{} {}", fmt::js(h.total as f64), t("gems.gem_evaluator.focuses")), FS_LABEL, INK, Weight::Bold)].spacing(S1));
        }
        col = col.push(focus_plans(&r.focus_totals, icon_path));
        let header = cells(vec![
            (into(micro(t("gems.gem_evaluator.stat"), MUTED)), 3, true),
            (into(micro(t("gems.gem_evaluator.value"), MUTED)), 2, false),
            (into(row![micro(t("gems.gem_evaluator.containers"), MUTED), help(t("gems.gem_evaluator.each_stat_starts_with_one_container_and_562286"))].spacing(S1).align_y(Alignment::Center)), 2, false),
            (into(micro(t("gems.gem_evaluator.quality"), MUTED)), 2, false),
        ]);
        let mut table = column![header, divider()].spacing(S1);
        for s in &r.stats {
            let mut q = row![body(format!("{}%", fmt::fixed(s.quality_percent, 2)))].spacing(S1).align_y(Alignment::Center);
            if !s.is_within_range {
                q = q.push(tip(icon(Icon::Warning, 14.0, WARNING), t("gems.gem_evaluator.this_stat_is_outside_the_valid_range_for_82e87b")));
            }
            table = table.push(cells(vec![(into(body(t(&s.display_name))), 3, true), (into(body(number3(s.entered_value))), 2, false), (into(body(s.containers.to_string())), 2, false), (into(q), 2, false)]));
        }
        col = col.push(table);
        let caret = if state.show_math { Icon::ChevronDown } else { Icon::ChevronRight };
        col = col.push(plain(row![icon(caret, 14.0, MUTED), text(t("gems.gem_evaluator.how_was_this_computed"), FS_BODY, INK, Weight::Semibold)].spacing(S1).align_y(Alignment::Center), Some(Msg::Math)));
        if state.show_math && std::ptr::eq(r, &e.results[0]) {
            col = col.push(Column::with_children(math_lines(r).into_iter().map(|l| into(label(l).color(INK)))).spacing(S1));
        }
        cards.push(if best { best_well(col).into() } else { card(col).into() });
    }
    cards
}

fn math_lines(r: &api::FullResult) -> Vec<String> {
    let mut lines = vec![t("gems.gem_evaluator.quality_is_the_average_of_each_stat_s_no_a6a7f0")];
    for s in &r.stats {
        lines.push(format!("{}: {} {} \u{2192} {} {}% ({}: {})", t(&s.display_name), t("gems.gem_evaluator.value_f32b67"), number3(s.entered_value), t("gems.gem_evaluator.progress"), fmt::fixed(s.progress * 100.0, 2), t("gems.gem_evaluator.containers_642b5c"), s.containers));
    }
    let tot: i64 = r.stats.iter().map(|s| s.containers).sum();
    let parts = r.stats.iter().map(|s| format!("{}%\u{00d7}{}", fmt::fixed(s.progress * 100.0, 2), s.containers)).collect::<Vec<_>>().join(" + ");
    lines.push(format!("{}: ({parts}) / {tot} = {}%", t("gems.gem_evaluator.overall"), fmt::fixed(r.quality_percent, 2)));
    lines.push(format!("{}: {} + {} + {} = {}", t("common.power_rank"), t("gems.gem_evaluator.base"), t("gems.gem_evaluator.level_increments"), t("gems.gem_evaluator.per_stat_contributions"), fmt::js(r.calculated_power_rank)));
    lines
}

pub fn view(state: &State) -> El<'_, Msg> {
    let mut main = Column::new().spacing(SURFACE_GAP).width(Length::Fill);
    main = main.push(form_panel(state));
    let results = if state.mode == Mode::Simple { simple_results(state) } else { full_results(state) };
    if let Some(c) = compare_panel(state) {
        main = main.push(c);
    }
    if results.is_empty() && !state.show_compare {
        let hint = if state.mode == Mode::Simple { t("gems.gem_evaluator.enter_power_rank_and_level_to_estimate_p_200b3f") } else { t("gems.gem_evaluator.enter_your_gem_details_and_calculate_to_da8e61") };
        main = main.push(card(container(muted(hint)).padding(S4).center_x(Length::Fill)));
    }
    for r in results {
        main = main.push(r);
    }
    row![container(history_panel(state)).width(Length::Fixed(280.0)).height(Length::Fill), scroll(container(main).padding(iced::Padding { right: 10.0, ..Default::default() })).height(Length::Fill)].spacing(SURFACE_GAP).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gems_history_hash_matches_web() {
        let p = json!({"type": 1, "tier": 4, "level": 20, "stats": [{"type": 1, "value": 2000, "extra_containers": 1}, {"type": 2, "value": 50.5, "extra_containers": 0}, {"type": 3, "value": 10, "extra_containers": 2}]});
        assert_eq!(hash(&p), "1:4:20:1:2000:1|2:50.5:0|3:10:2");
        assert_eq!(level_number("abc"), 1);
        assert_eq!(level_number("40"), 35);
        assert_eq!(level_number("12.9"), 12);
    }

    #[test]
    fn gems_evaluator_parses_live_core() {
        let call = crate::pages::gems_and_builds::tests::call;
        let full: FullEval = serde_json::from_value(call("evaluate_gem", vec![json!({"type": 2, "tier": 4, "level": 20, "stats": [{"type": 1, "value": 6000, "extra_containers": 1}, {"type": 3, "value": 120, "extra_containers": 1}, {"type": 4, "value": 30, "extra_containers": 2}]})])["data"].clone()).unwrap();
        assert!(!full.results.is_empty());
        let simple: SimpleEval = serde_json::from_value(call("evaluate_gem_simple", vec![json!({"type": 1, "tier": 4, "power_rank": 2000, "level": 20})])["data"].clone()).unwrap();
        assert!(!simple.results.is_empty());
        let g: Guess = serde_json::from_value(call("guess_gem_stats", vec![json!({"type": 1, "tier": 4, "level": 20, "stats": [{"type": 0, "value": 6000, "extra_containers": 0}, {"type": 0, "value": 120, "extra_containers": 0}, {"type": 0, "value": 30, "extra_containers": 0}]})])["data"].clone()).unwrap();
        assert_eq!(g.guessed_types.len(), 3);
    }
}
