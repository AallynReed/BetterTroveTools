//! Gem Builds: web/views/gems_and_builds/gem_builds.html and js/gems_and_builds/gem_builds.js.
//! Core ranks the builds; this tab keeps the inputs, debounces them and shows the table.

use std::time::Duration;

use iced::font::Weight;
use iced::widget::{column, container, row, Column, Space};
use iced::{Alignment, Background, Length, Task};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::api::{self, Build, ChartSummary, HealthPlan, HealthRow, Named, TroveClass};
use super::fmt;
use super::ui::*;
use crate::core::after;
use crate::i18n::t;
use crate::pages::{Cx, MenuItem};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const PREF_KEY: &str = "state_gem_builds";
const PER_PAGE: usize = 15;
const HP_PER_PAGE: usize = 10;
const DEBOUNCE: Duration = Duration::from_millis(300);
const CSV_NAME: &str = "gem_builds_export.csv";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub character: String,
    pub subclass: String,
    pub build_type: String,
    pub ally: String,
    pub ally_buff: bool,
    pub food: String,
    pub light: f64,
    pub critical_damage_count: f64,
    pub berserker_battler: bool,
    pub litany: bool,
    pub subclass_active: bool,
    pub no_face: bool,
    pub star_chart: String,
    #[serde(rename = "scTemplate")]
    pub sc_template: String,
    pub bounty_hunt: bool,
    pub high_precision: bool,
    pub weapon_ch: bool,
    pub ring_ch: bool,
    pub hat_health: bool,
    pub face_health: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            character: "Boomeranger".into(),
            subclass: "Knight".into(),
            build_type: "Light".into(),
            ally: "boot_clown".into(),
            ally_buff: true,
            food: String::new(),
            light: 0.0,
            critical_damage_count: 3.0,
            berserker_battler: false,
            litany: false,
            subclass_active: false,
            no_face: false,
            star_chart: String::new(),
            sc_template: String::new(),
            bounty_hunt: true,
            high_precision: false,
            weapon_ch: false,
            ring_ch: false,
            hat_health: false,
            face_health: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct State {
    pub cfg: Config,
    modifiers_open: bool,
    tips_dismissed: bool,
    loaded: bool,
    classes: Vec<TroveClass>,
    foods: Vec<Named>,
    allies: Vec<Named>,
    pub templates: Vec<(String, String)>,
    summary: Option<Result<ChartSummary, ()>>,
    parse_seq: u64,
    builds: Vec<Build>,
    page: usize,
    calculating: bool,
    calc_seq: u64,
    error: Option<String>,
    health: Option<HealthPlan>,
    hp_page: usize,
    hp_calculating: bool,
    hp_seq: u64,
    exported: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Result<(Vec<TroveClass>, Vec<Named>, Vec<Named>, Vec<(String, String)>), String>),
    Templates(Result<Vec<(String, String)>, String>),
    Character(String),
    Subclass(String),
    BuildType(String),
    Food(String),
    Ally(String),
    Flag(Flag, bool),
    Light(f64),
    CritRolls(f32),
    Code(String),
    Template(String),
    Parsed(u64, Result<ChartSummary, String>),
    Modifiers,
    DismissTips,
    Fire(u64),
    Calculated(u64, Result<Vec<Build>, String>),
    FireHealth(u64),
    Health(u64, Result<HealthPlan, String>),
    Page(isize),
    HpPage(isize),
    Copy(String, &'static str),
    Menu(usize),
    CopyStats(usize),
    Export,
    Exported(Result<api::Saved, String>),
    ShowExport,
    Shown(Result<(), String>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flag {
    AllyBuff,
    NoFace,
    Berserker,
    Litany,
    SubclassActive,
    BountyHunt,
    HighPrecision,
    WeaponCh,
    RingCh,
    HatHealth,
    FaceHealth,
}

impl State {
    fn flag(&mut self, f: Flag) -> &mut bool {
        let c = &mut self.cfg;
        match f {
            Flag::AllyBuff => &mut c.ally_buff,
            Flag::NoFace => &mut c.no_face,
            Flag::Berserker => &mut c.berserker_battler,
            Flag::Litany => &mut c.litany,
            Flag::SubclassActive => &mut c.subclass_active,
            Flag::BountyHunt => &mut c.bounty_hunt,
            Flag::HighPrecision => &mut c.high_precision,
            Flag::WeaponCh => &mut c.weapon_ch,
            Flag::RingCh => &mut c.ring_ch,
            Flag::HatHealth => &mut c.hat_health,
            Flag::FaceHealth => &mut c.face_health,
        }
    }

    fn hp(&self) -> bool {
        self.cfg.high_precision
    }

    fn bounty(&self) -> Option<api::Bounty> {
        match &self.summary {
            Some(Ok(s)) => s.bounty.filter(|b| b.available),
            _ => None,
        }
    }

    fn bounty_active(&self) -> bool {
        self.bounty().is_some() && self.cfg.bounty_hunt
    }

    fn health_applies(&self) -> bool {
        self.cfg.build_type != "Health"
    }

    fn persist(&self, cx: &mut Cx) {
        let config = serde_json::to_value(&self.cfg).unwrap_or_default();
        cx.set_pref(PREF_KEY, json!({"config": config, "ui": {"modifiersOpen": self.modifiers_open, "tipsDismissed": self.tips_dismissed}}));
    }

    fn restore(&mut self, saved: &Value) {
        let config = saved.get("config").filter(|c| c.is_object()).unwrap_or(saved);
        let mut merged = serde_json::to_value(&self.cfg).unwrap_or_default();
        if let (Some(m), Some(src)) = (merged.as_object_mut(), config.as_object()) {
            for (k, v) in src {
                if m.contains_key(k) && !v.is_null() {
                    let mut trial = m.clone();
                    trial.insert(k.clone(), v.clone());
                    if serde_json::from_value::<Config>(Value::Object(trial)).is_ok() {
                        m.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        if let Ok(c) = serde_json::from_value(merged) {
            self.cfg = c;
        }
        if let Some(ui) = saved.get("ui") {
            if let Some(b) = ui.get("modifiersOpen").and_then(Value::as_bool) {
                self.modifiers_open = b;
            }
            if let Some(b) = ui.get("tipsDismissed").and_then(Value::as_bool) {
                self.tips_dismissed = b;
            }
        }
    }

    fn build_config(&self) -> Value {
        let c = &self.cfg;
        json!({
            "character": c.character, "subclass": c.subclass, "build_type": c.build_type, "ally": c.ally, "ally_buff": c.ally_buff,
            "high_precision": c.high_precision, "food": c.food, "light": fmt::json(c.light), "critical_damage_count": fmt::json(c.critical_damage_count),
            "berserker_battler": c.berserker_battler, "litany": c.litany, "subclass_active": c.subclass_active, "no_face": c.no_face,
            "star_chart": c.star_chart, "bounty_hunt": self.bounty_active(),
        })
    }

    fn health_config(&self) -> Value {
        let c = &self.cfg;
        let chart = if c.star_chart.is_empty() { Value::Null } else { json!(c.star_chart) };
        json!({"character": c.character, "star_chart": chart, "weapon_ch": c.weapon_ch, "ring_ch": c.ring_ch, "hat_health": c.hat_health, "face_health": c.face_health, "high_precision": c.high_precision})
    }

    /// Schedules a recalculation 300ms out; a newer change replaces it.
    fn schedule(&mut self) -> Task<Msg> {
        self.calc_seq += 1;
        let seq = self.calc_seq;
        let mut tasks = vec![after(DEBOUNCE).map(move |_| Msg::Fire(seq))];
        if self.health_applies() {
            self.hp_seq += 1;
            let hseq = self.hp_seq;
            tasks.push(after(DEBOUNCE).map(move |_| Msg::FireHealth(hseq)));
        }
        Task::batch(tasks)
    }

    fn sync_template(&mut self) {
        let code = &self.cfg.star_chart;
        self.cfg.sc_template = self.templates.iter().find(|(_, c)| !code.is_empty() && c == code).map(|(_, c)| c.clone()).unwrap_or_default();
    }

    fn parse(&mut self) -> Task<Msg> {
        self.parse_seq += 1;
        let seq = self.parse_seq;
        if self.cfg.star_chart.is_empty() {
            self.summary = None;
            return Task::none();
        }
        api::parse_code(self.cfg.star_chart.clone()).map(move |r| Msg::Parsed(seq, r))
    }

    /// Picks another class when character and subclass would be the same.
    fn other_class(&self, not: &str) -> Option<String> {
        self.classes.iter().find(|c| c.value != not).map(|c| c.value.clone())
    }
}

pub fn load(state: &mut State, cx: &Cx) -> Task<Msg> {
    if state.loaded {
        return api::templates().map(Msg::Templates);
    }
    state.loaded = true;
    if let Some(saved) = cx.shared.settings.pref(PREF_KEY) {
        state.restore(&saved.clone());
    }
    let all = Task::batch([api::classes().map(|r| r.map(Part::Classes)), api::foods().map(|r| r.map(Part::Foods)), api::allies().map(|r| r.map(Part::Allies)), api::templates().map(|r| r.map(Part::Templates))]);
    let parts = all.collect().map(|parts: Vec<Result<Part, String>>| {
        let (mut c, mut f, mut a, mut t) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for p in parts {
            match p? {
                Part::Classes(x) => c = x,
                Part::Foods(x) => f = x,
                Part::Allies(x) => a = x,
                Part::Templates(x) => t = x,
            }
        }
        Ok((c, f, a, t))
    });
    Task::batch([parts.map(Msg::Loaded), state.parse()])
}

enum Part {
    Classes(Vec<TroveClass>),
    Foods(Vec<Named>),
    Allies(Vec<Named>),
    Templates(Vec<(String, String)>),
}

pub fn update(state: &mut State, msg: Msg, cx: &mut Cx) -> Task<Msg> {
    let mut task = Task::none();
    match msg {
        Msg::Loaded(Ok((classes, foods, allies, templates))) => {
            state.classes = classes;
            state.foods = foods;
            state.allies = allies;
            state.templates = templates;
            if !state.allies.iter().any(|a| a.key == state.cfg.ally) {
                state.cfg.ally = "boot_clown".into();
            }
            state.sync_template();
            state.persist(cx);
            return state.schedule();
        }
        Msg::Loaded(Err(e)) => {
            cx.toast_problem(e);
            return Task::none();
        }
        Msg::Templates(Err(e)) => {
            cx.toast_problem(e);
            return Task::none();
        }
        Msg::Templates(Ok(list)) => {
            state.templates = list;
            state.sync_template();
            return Task::none();
        }
        Msg::Character(v) => {
            if v == state.cfg.subclass {
                if let Some(o) = state.other_class(&v) {
                    state.cfg.subclass = o;
                }
            }
            state.cfg.character = v;
        }
        Msg::Subclass(v) => {
            if v == state.cfg.character {
                if let Some(o) = state.other_class(&v) {
                    state.cfg.character = o;
                }
            }
            state.cfg.subclass = v;
        }
        Msg::BuildType(v) => state.cfg.build_type = v,
        Msg::Food(v) => state.cfg.food = v,
        Msg::Ally(v) => state.cfg.ally = v,
        Msg::Flag(f, on) => *state.flag(f) = on,
        Msg::Light(v) => state.cfg.light = v,
        Msg::CritRolls(v) => state.cfg.critical_damage_count = f64::from(v).round(),
        Msg::Code(code) => {
            state.cfg.star_chart = code;
            state.sync_template();
            task = state.parse();
        }
        Msg::Template(code) => {
            state.cfg.sc_template = code.clone();
            state.cfg.star_chart = code;
            state.sync_template();
            task = state.parse();
        }
        Msg::Parsed(seq, r) => {
            if seq != state.parse_seq {
                return Task::none();
            }
            let before = state.bounty_active();
            state.summary = Some(r.map_err(|_| ()));
            if state.bounty_active() == before {
                return Task::none();
            }
        }
        Msg::Modifiers => {
            state.modifiers_open = !state.modifiers_open;
            state.persist(cx);
            return Task::none();
        }
        Msg::DismissTips => {
            state.tips_dismissed = true;
            state.persist(cx);
            return Task::none();
        }
        Msg::Fire(seq) => {
            if seq != state.calc_seq {
                return Task::none();
            }
            state.calculating = true;
            return api::calculate_builds(state.build_config()).map(move |r| Msg::Calculated(seq, r));
        }
        Msg::Calculated(seq, r) => {
            if seq == state.calc_seq {
                state.calculating = false;
                state.page = 0;
                match r {
                    Ok(b) => {
                        state.builds = b;
                        state.error = None;
                    }
                    Err(e) => {
                        state.builds.clear();
                        state.error = Some(e);
                    }
                }
            }
            return Task::none();
        }
        Msg::FireHealth(seq) => {
            if seq != state.hp_seq || !state.health_applies() {
                return Task::none();
            }
            state.hp_calculating = true;
            return api::optimize_health(state.health_config()).map(move |r| Msg::Health(seq, r));
        }
        Msg::Health(seq, r) => {
            if seq == state.hp_seq {
                state.hp_calculating = false;
                state.hp_page = 0;
                state.health = r.ok();
            }
            return Task::none();
        }
        Msg::Page(d) => {
            let max = pages(state.builds.len(), PER_PAGE);
            state.page = (state.page as isize + d).clamp(0, max as isize - 1) as usize;
            return Task::none();
        }
        Msg::HpPage(d) => {
            let max = pages(state.health.as_ref().map_or(0, |h| h.results.len()), HP_PER_PAGE);
            state.hp_page = (state.hp_page as isize + d).clamp(0, max as isize - 1) as usize;
            return Task::none();
        }
        Msg::Copy(text_, toast) => {
            cx.toast(t(toast));
            return iced::clipboard::write(text_);
        }
        Msg::Menu(i) => {
            if let Some(b) = state.builds.get(i) {
                let wrap = |m: Msg| super::Message::Builds(m);
                cx.menu(vec![
                    MenuItem::new(t("native.gems.copy_build_layout"), wrap(Msg::Copy(fmt_layout(&b.layout), "gems.gem_builds.copied_build_layout_to_clipboard"))).icon(Icon::Copy),
                    MenuItem::new(t("native.gems.copy_coefficient"), wrap(Msg::Copy(fmt::js(b.coefficient), "gems.gem_builds.copied_coefficient_to_clipboard"))).icon(Icon::Copy),
                    MenuItem::new(t("native.gems.copy_all_stats"), wrap(Msg::CopyStats(i))).icon(Icon::List),
                    MenuItem::new(t("native.gems.export_all_to_csv"), wrap(Msg::Export)).icon(Icon::Download),
                ]);
            }
            return Task::none();
        }
        Msg::CopyStats(i) => {
            let Some(b) = state.builds.get(i) else { return Task::none() };
            let hp = state.hp();
            let class_bonus = if b.class_bonus != 0.0 { format!(" + {}%", fmt::js(b.class_bonus)) } else { String::new() };
            let lines = [
                format!("{}: #{}", t("gems.gem_builds.build_rank"), b.rank),
                format!("{}: {}", t("gems.gem_builds.build"), fmt_layout(&b.layout)),
                format!("{}: {}", t("common.light"), fmt::num(b.light, hp)),
                format!("{}: {}", t("gems.gem_builds.base_dmg"), fmt::int(b.base_dmg, hp)),
                format!("{}: {}%{class_bonus}", t("gems.gem_builds.bonus_dmg"), fmt::dec(b.bonus_dmg, 2, hp)),
                format!("{}: {}%", t("gems.gem_builds.crit_dmg"), fmt::dec(b.crit_dmg, 1, hp)),
                format!("{}: {}", t("gems.gem_builds.total_dmg"), fmt::int(b.total_dmg, hp)),
                format!("{}: {}", t("gems.gem_builds.coefficient"), fmt::num(b.coefficient, hp)),
            ];
            cx.toast(t("gems.gem_builds.copied_all_stats_to_clipboard"));
            return iced::clipboard::write(lines.join("\n"));
        }
        Msg::Export => {
            if state.builds.is_empty() {
                cx.toast_problem(t("gems.gem_builds.no_builds_available_to_export"));
                return Task::none();
            }
            return api::save_csv(csv(&state.builds, state.hp()), CSV_NAME).map(Msg::Exported);
        }
        Msg::Exported(r) => {
            match r {
                Ok(api::Saved::To(path)) => {
                    cx.toast(t("gems.gem_builds.builds_exported_saved_to_path").replace("{path}", &path));
                    state.exported = Some(path);
                }
                Ok(api::Saved::Canceled) => {}
                Ok(api::Saved::Failed { error }) => cx.toast_problem(if error.is_empty() { t("gems.gem_builds.export_csv_failed") } else { error }),
                Err(e) => cx.toast_problem(e),
            }
            return Task::none();
        }
        Msg::ShowExport => return state.exported.clone().map_or_else(Task::none, |p| api::show_in_folder(p).map(Msg::Shown)),
        Msg::Shown(r) => {
            if let Err(e) = r {
                cx.toast_problem(e);
            }
            return Task::none();
        }
    }
    state.persist(cx);
    Task::batch([task, state.schedule()])
}

fn pages(n: usize, per: usize) -> usize {
    n.div_ceil(per).max(1)
}

// --- Text the web builds in JS ----------------------------------------------------------------

/// `fmtLayout`: "9/0/0/18 + 3/0/0/1/1/4" reads "9/0 0/18 + 3/0/0 1/1/4".
pub fn fmt_layout(layout: &str) -> String {
    layout
        .split(" + ")
        .map(|seg| {
            let p: Vec<&str> = seg.trim().split('/').collect();
            match p.len() {
                4 => format!("{}/{} {}/{}", p[0], p[1], p[2], p[3]),
                6 => format!("{} {}", p[..3].join("/"), p[3..].join("/")),
                _ => p.join("/"),
            }
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

pub struct Group {
    pub plus: bool,
    pub code: String,
    pub name: String,
    pub stats: Vec<String>,
    pub values: Vec<String>,
}

/// `layoutGroups`: each gem group with the stats its numbers land on.
pub fn layout_groups(layout: &str, health: bool) -> Vec<Group> {
    let stats = if health {
        [t("gems.gem_builds.stat_health"), t("gems.gem_builds.stat_health_pct"), t("common.light")]
    } else {
        [t("gems.gem_builds.stat_damage"), t("gems.gem_builds.stat_crit_damage"), t("common.light")]
    };
    let names = ["empowered", "lesser", "cosmic_empowered", "cosmic_lesser"];
    let mut groups = Vec::new();
    for (s, seg) in layout.split(" + ").enumerate() {
        let p: Vec<String> = seg.trim().split('/').map(str::to_string).collect();
        let half = p.len() / 2;
        for (h, nums) in [p[..half].to_vec(), p[half..].to_vec()].into_iter().enumerate() {
            let name = names.get(s * 2 + h).map(|n| t(&format!("gems.gem_builds.group_{n}"))).unwrap_or_else(|| t("gems.gem_builds.group_undefined"));
            groups.push(Group { plus: s > 0 && h == 0, code: nums.join("/"), name, stats: stats.iter().take(nums.len()).cloned().collect(), values: nums });
        }
    }
    groups
}

fn gap_pct(best: f64, other: f64) -> f64 {
    ((best - other) / best) * 100.0
}

fn tradeoff(builds: &[Build], b: &Build, hp: bool) -> String {
    let Some(best) = builds.first() else { return t("gems.gem_builds.best_overall_coefficient_for_this_setup") };
    if b.rank == 1 {
        return t("gems.gem_builds.best_overall_coefficient_for_this_setup");
    }
    let gap = fmt::dec(gap_pct(best.coefficient, b.coefficient), 3, hp);
    let light = b.light - best.light;
    let crit = b.crit_dmg - best.crit_dmg;
    let damage = if hp { b.total_dmg - best.total_dmg } else { fmt::js_round(b.total_dmg - best.total_dmg) };
    let mut parts = Vec::new();
    if light > 0.0 {
        parts.push(t("gems.gem_builds.gains_value_light").replace("{value}", &fmt::num(light, hp)));
    }
    if crit > 0.0 {
        parts.push(t("gems.gem_builds.gains_value_crit_damage").replace("{value}", &fmt::dec(crit, 1, hp)));
    }
    if damage > 0.0 {
        parts.push(t("gems.gem_builds.gains_value_total_damage").replace("{value}", &fmt::num(damage, hp)));
    }
    if light < 0.0 {
        parts.push(t("gems.gem_builds.gives_up_value_light").replace("{value}", &fmt::num(light.abs(), hp)));
    }
    if crit < 0.0 {
        parts.push(t("gems.gem_builds.gives_up_value_crit_damage").replace("{value}", &fmt::dec(crit.abs(), 1, hp)));
    }
    let text_ = if parts.is_empty() { t("gems.gem_builds.changes_the_stat_spread_without_a_major_309ba4") } else { parts.into_iter().take(2).collect::<Vec<_>>().join(", ") };
    t("gems.gem_builds.this_build_is_value_behind_the_best_but_00d201").replacen("{value}", &gap, 1).replacen("{tradeoff}", &text_, 1)
}

fn headline(builds: &[Build], b: &Build, hp: bool) -> String {
    if b.rank == 1 {
        if let Some(second) = builds.get(1) {
            let edge = fmt::dec(((b.coefficient - second.coefficient) / second.coefficient) * 100.0, 3, hp);
            return t("gems.gem_builds.highest_coefficient_for_your_current_set_ea1fda").replacen("{value}", &edge, 1);
        }
        return t("gems.gem_builds.highest_coefficient_for_your_current_set_d2b906");
    }
    tradeoff(builds, b, hp)
}

fn csv(builds: &[Build], hp: bool) -> String {
    let mut out = String::from("Rank,Build Layout,Light,Base Dmg,Bonus Dmg (%),Total Dmg,Crit Dmg (%),Crit Dmg Bonus (%),Coefficient\n");
    let cell = |v: f64| fmt::js(if hp { v } else { fmt::js_round(v) });
    for b in builds {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{}\n",
            b.rank,
            b.layout,
            fmt::js(b.light),
            cell(b.base_dmg),
            fmt::dec(b.bonus_dmg, 2, hp),
            cell(b.total_dmg),
            fmt::dec(b.crit_dmg, 1, hp),
            fmt::dec(b.crit_bonus, 1, hp),
            fmt::js(b.coefficient)
        ));
    }
    out
}

// --- View --------------------------------------------------------------------------------

fn class_paths(classes: &[TroveClass], value: &str) -> Vec<String> {
    match classes.iter().find(|c| c.value == value) {
        Some(c) => {
            let slug = c.name.to_lowercase().replace(' ', "_");
            vec![format!("assets/images/classes/{slug}.png"), format!("assets/images/classes/icons/{slug}.png"), "assets/images/no_preview.png".into()]
        }
        None => vec!["assets/images/no_preview.png".into()],
    }
}

fn class_picker<'a>(state: &'a State, cap: String, value: &str, f: fn(String) -> Msg) -> El<'a, Msg> {
    let options = state.classes.iter().map(|c| Choice::new(c.value.clone(), t(&c.name))).collect();
    labelled(label(cap).into(), row![picture(&class_paths(&state.classes, value), 28.0, 28.0), choose(options, value, f)].spacing(S2).align_y(Alignment::Center))
}

fn check<'a>(caption_: String, on: bool, f: Flag, hint: Option<String>) -> El<'a, Msg> {
    let mut r = row![checkbox(caption_, on, move |v| Msg::Flag(f, v))].spacing(S2).align_y(Alignment::Center);
    if let Some(h) = hint {
        r = r.push(help(h));
    }
    r.into()
}

fn config_panel(state: &State) -> El<'_, Msg> {
    let c = &state.cfg;
    let character = column![
        head(Icon::User, t("gems.gem_builds.character")),
        class_picker(state, t("gems.gem_builds.class"), &c.character, Msg::Character),
        class_picker(state, t("gems.gem_builds.subclass"), &c.subclass, Msg::Subclass),
    ]
    .spacing(CONTROL_GAP);

    let goals = vec![Choice::new("Light", t("common.light")), Choice::new("Farm", t("gems.gem_builds.farm")), Choice::new("Health", t("common.health"))];
    let mut foods = vec![Choice::new("", t("common.none"))];
    foods.extend(state.foods.iter().map(|f| Choice::new(f.key.clone(), t(f.name.as_deref().unwrap_or(&f.key)))));
    let mut allies = vec![Choice::new("boot_clown", t("common.none"))];
    allies.extend(state.allies.iter().filter(|a| a.key != "boot_clown").map(|a| Choice::new(a.key.clone(), t(a.name.as_deref().unwrap_or(&a.key)))));
    let mut gear = column![
        head(Icon::Crown, t("gems.gem_builds.build_gear")),
        labelled(caption(t("gems.gem_builds.build_goal"), Some(t("gems.gem_builds.choose_what_you_want_to_optimize_for_lig_b193c0"))), choose(goals, &c.build_type, Msg::BuildType)),
        labelled(label(t("gems.gem_builds.food")).into(), choose(foods, &c.food, Msg::Food)),
        labelled(label(t("gems.gem_builds.ally")).into(), choose(allies, &c.ally, Msg::Ally)),
        check(t("gems.gem_builds.blessing_of_the_lilypad"), c.ally_buff, Flag::AllyBuff, Some(t("gems.gem_builds.the_ally_buff_applied_on_top_of_your_lev_73283d"))),
    ]
    .spacing(CONTROL_GAP);
    if c.build_type == "Farm" {
        gear = gear.push(labelled(caption(t("gems.gem_builds.current_base_light"), Some(t("gems.gem_builds.only_used_for_farm_builds_enter_your_cur_990e1f"))), number_field(c.light, -1e9, 1e9, Msg::Light)));
    }
    if c.build_type != "Health" {
        let cap = row![label(t("gems.gem_builds.gear_crit_damage_rolls")), help(t("gems.gem_builds.how_many_of_your_gear_rolls_are_crit_dam_f442e1")), Space::new().width(Length::Fill), text(fmt::js(c.critical_damage_count), FS_LABEL, INK, Weight::Bold)]
            .spacing(S1)
            .align_y(Alignment::Center);
        gear = gear.push(labelled(cap.into(), slider(0.0..=3.0, c.critical_damage_count as f32, 1.0, Msg::CritRolls)));
        gear = gear.push(check(t("gems.gem_builds.face_slot_has_no_damage_stat"), c.no_face, Flag::NoFace, Some(t("gems.gem_builds.simulates_a_face_slot_without_damage_sta_9b332f"))));
    }

    let mut templates = vec![Choice::new("", t("common.load_saved_star_chart"))];
    templates.extend(state.templates.iter().map(|(n, code)| Choice::new(code.clone(), n.clone())));
    let mut chart = column![
        head(Icon::Star, t("common.star_chart")),
        caption(t("gems.gem_builds.star_chart_build_code"), Some(t("gems.gem_builds.paste_your_saved_star_chart_code_here_th_ce37eb"))),
        choose(templates, &c.sc_template, Msg::Template),
        field(&t("gems.gem_builds.e_g_y29tymf0lmeky29t"), &c.star_chart, Some(Msg::Code)).width(Length::Fill),
    ]
    .spacing(CONTROL_GAP);
    if let Some(summary) = &state.summary {
        chart = chart.push(chart_summary(state, summary));
    }

    let caret = if state.modifiers_open { Icon::ChevronDown } else { Icon::ChevronRight };
    let mut modifiers = column![row![
        plain(row![icon(Icon::Sliders, 16.0, MUTED), heading(t("gems.gem_builds.advanced_buffs_toggles")), icon(caret, 14.0, MUTED)].spacing(S2).align_y(Alignment::Center), Some(Msg::Modifiers)),
        help(t("gems.gem_builds.extra_toggles_for_temporary_buffs_and_ni_5f516b")),
    ]
    .spacing(S2)
    .align_y(Alignment::Center)]
    .spacing(CONTROL_GAP);
    if state.modifiers_open {
        modifiers = modifiers.push(label(t("gems.gem_builds.only_turn_these_on_if_they_are_active_in_926b9b")));
        modifiers = modifiers.push(check(t("gems.gem_builds.berserker_battler"), c.berserker_battler, Flag::Berserker, Some(t("gems.gem_builds.treats_berserker_battler_as_active_while_1a800b"))));
        modifiers = modifiers.push(check(t("gems.gem_builds.enlightened_litany"), c.litany, Flag::Litany, Some(t("gems.gem_builds.adds_the_light_from_enlightened_also_cal_4082d5"))));
        modifiers = modifiers.push(check(t("gems.gem_builds.subclass_active"), c.subclass_active, Flag::SubclassActive, Some(t("gems.gem_builds.includes_the_passive_stats_from_your_cho_76a69d"))));
    }

    card(column![character, divider(), gear, divider(), chart, divider(), modifiers].spacing(S4)).into()
}

fn chart_summary<'a>(state: &'a State, summary: &'a Result<ChartSummary, ()>) -> El<'a, Msg> {
    let s = match summary {
        Err(()) => return row![icon(Icon::Warning, 14.0, DANGER_INK), danger_text(t("common.invalid_build_code"))].spacing(S1).align_y(Alignment::Center).into(),
        Ok(s) => s,
    };
    let mut col = column![head(Icon::Star, t("gems.gem_builds.star_chart_loaded")), label(t("gems.gem_builds.count_nodes_detected").replace("{count}", &s.paths.to_string())).color(INK)].spacing(S2);
    let allowed = ["Physical Damage", "Magic Damage", "Critical Damage", "Critical Hit", "Light"];
    let shown: Vec<_> = allowed.iter().filter_map(|k| s.stats.iter().find(|(n, _)| n == k)).collect();
    if !shown.is_empty() {
        col = col.push(divider());
        for (name, v) in shown {
            let mut parts = String::new();
            if v.flat > 0.0 {
                parts.push_str(&format!("+{}", fmt::js(v.flat)));
            }
            if v.flat > 0.0 && v.pct > 0.0 {
                parts.push_str(" / ");
            }
            if v.pct > 0.0 {
                parts.push_str(&format!("+{}%", fmt::js(v.pct)));
            }
            col = col.push(row![text(format!("{}:", t(name)), FS_LABEL, INK, Weight::Bold), label(parts).style(|theme: &iced::Theme| iced::widget::text::Style { color: Some(accent(theme)) })].spacing(S1));
        }
    }
    if let Some(b) = state.bounty() {
        col = col.push(divider());
        let pct = fmt::js(b.physical.max(b.magic));
        col = col.push(checkbox(format!("{}  +{pct}% {}", t("gems.gem_builds.bounty_hunt"), t("gems.gem_builds.physical_and_magic_damage")), state.cfg.bounty_hunt, |v| Msg::Flag(Flag::BountyHunt, v)));
        col = col.push(label(t("gems.gem_builds.the_4_hour_buff_from_a_sundered_uplands_21319a")));
    }
    well(col).into()
}

fn layout_card<'a>(state: &'a State, b: &'a Build) -> El<'a, Msg> {
    let hp = state.hp();
    let health = state.cfg.build_type == "Health";
    let mut groups = row![].spacing(S4).align_y(Alignment::End);
    for g in layout_groups(&b.layout, health) {
        let code = if g.plus { format!("+ {}", g.code) } else { g.code.clone() };
        groups = groups.push(column![text(code, FS_TITLE, INK, Weight::Bold).line_height(1.1), label(format!("{} {}", g.name, g.stats.join(" / ")))].spacing(2));
    }
    let layout = tip(plain(groups.wrap(), Some(Msg::Copy(fmt_layout(&b.layout), "gems.gem_builds.copied_build_layout_to_clipboard"))), t("gems.gem_builds.click_to_copy"));
    let copy = column![micro(t("gems.gem_builds.top_build"), MUTED), layout, label(t("gems.gem_builds.layout_legend")), body(headline(&state.builds, b, hp)).color(MUTED)].spacing(S2).width(Length::Fill);
    let mut stats = row![stat(t("gems.gem_builds.coefficient"), fmt::num(b.coefficient, hp)), stat(t("common.light"), fmt::num(b.light, hp)), stat(t("gems.gem_builds.crit_dmg"), format!("{}%", fmt::dec(b.crit_dmg, 1, hp)))].spacing(S2);
    if let Some(second) = state.builds.get(1) {
        stats = stats.push(stat(t("gems.gem_builds.lead_vs_2"), format!("+{}%", fmt::dec(((b.coefficient - second.coefficient) / second.coefficient) * 100.0, 3, hp))));
    }
    best_well(column![copy, stats.wrap()].spacing(S3)).into()
}

fn tips_card<'a>() -> El<'a, Msg> {
    let bullets = ["gems.gem_builds.right_click_any_build_row_to_copy_the_la_a33153", "gems.gem_builds.star_chart_bonuses_can_change_the_winnin_d046d4", "gems.gem_builds.farm_builds_use_your_current_base_light_ec5d9f"];
    let mut col = column![row![icon(Icon::Sun, 14.0, WARNING), text(t("gems.gem_builds.quick_tips"), FS_LABEL, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center)].spacing(S1).width(Length::Fill);
    for b in bullets {
        col = col.push(label(format!("\u{2022} {}", t(b))));
    }
    well(row![col, icon_button(Icon::Close, t("gems.gem_builds.hide_tips"), Some(Msg::DismissTips))].spacing(S2).align_y(Alignment::Start)).into()
}

fn build_tooltip<'a>(state: &'a State, b: &'a Build) -> El<'a, Msg> {
    let hp = state.hp();
    let line = |k: String, v: String| -> El<'a, Msg> { row![text(format!("{k}:"), FS_LABEL, INK, Weight::Bold), Space::new().width(Length::Fill), label(v).color(INK)].spacing(S3).into() };
    let mut col = column![heading(t("gems.gem_builds.build_rank_details").replace("{rank}", &b.rank.to_string())), label(tradeoff(&state.builds, b, hp))].spacing(S1).width(300);
    for g in layout_groups(&b.layout, state.cfg.build_type == "Health") {
        let v = g.values.iter().zip(&g.stats).map(|(n, s)| format!("{n} {s}")).collect::<Vec<_>>().join(" \u{00b7} ");
        col = col.push(line(g.name, v));
    }
    let class_bonus = if b.class_bonus != 0.0 { format!(" + {}%", fmt::js(b.class_bonus)) } else { String::new() };
    col = col.push(divider());
    col = col.push(line(t("common.light"), fmt::num(b.light, hp)));
    col = col.push(line(t("gems.gem_builds.base_dmg"), fmt::int(b.base_dmg, hp)));
    col = col.push(line(t("gems.gem_builds.bonus_dmg"), format!("{}%{class_bonus}", fmt::dec(b.bonus_dmg, 2, hp))));
    col = col.push(line(t("gems.gem_builds.crit_dmg"), format!("{}%", fmt::dec(b.crit_dmg, 1, hp))));
    col = col.push(divider());
    col = col.push(line(t("gems.gem_builds.total_dmg"), fmt::int(b.total_dmg, hp)));
    col = col.push(line(t("gems.gem_builds.coefficient"), fmt::num(b.coefficient, hp)));
    col.into()
}

fn accent_text<'a>(s: String) -> iced::widget::Text<'a> {
    label(s).style(|theme: &iced::Theme| iced::widget::text::Style { color: Some(accent(theme)) })
}

fn row_box<'a>(content: El<'a, Msg>, best: bool) -> El<'a, Msg> {
    container(content)
        .padding([6, 8])
        .width(Length::Fill)
        .style(move |theme| container::Style {
            background: best.then(|| Background::Color(alpha(accent(theme), 0.10))),
            border: border(if best { alpha(accent(theme), 0.35) } else { iced::Color::TRANSPARENT }, RADIUS_CONTROL),
            ..Default::default()
        })
        .into()
}

pub fn pager<'a, M: Clone + 'a>(page: usize, max: usize, f: fn(isize) -> M) -> El<'a, M> {
    row![
        step_button(true, (page > 0).then(|| f(-1))),
        label(format!("{} {} / {}", t("common.page"), page + 1, max)).color(INK),
        step_button(false, (page + 1 < max).then(|| f(1))),
    ]
    .spacing(S2)
    .align_y(Alignment::Center)
    .into()
}

fn results_panel(state: &State) -> El<'_, Msg> {
    let hp = state.hp();
    let mut col = Column::new().spacing(S4).width(Length::Fill);
    if let Some(top) = state.builds.first() {
        col = col.push(layout_card(state, top));
    }
    if !state.tips_dismissed {
        col = col.push(tips_card());
    }
    let mut chips = row![chip(Some(Icon::List), format!("{}: {}", t("gems.gem_builds.builds"), state.builds.len()))].spacing(S2);
    if let Some(best) = state.builds.first() {
        chips = chips.push(chip(Some(Icon::Crown), format!("{}: {}", t("gems.gem_builds.best_coeff"), fmt::num(best.coefficient, false))));
    }
    chips = chips.push(chip(Some(Icon::Gem), t(&state.cfg.build_type)));
    let busy = if state.calculating { row![icon(Icon::RotateLeft, 14.0, WARNING), label(t("gems.gem_builds.calculating")).color(WARNING)] } else { row![icon(Icon::CircleCheck, 14.0, SUCCESS), label(t("common.ready")).color(SUCCESS)] };
    let precision = tip(checkbox(t("gems.gem_builds.high_precision_decimals"), state.cfg.high_precision, |v| Msg::Flag(Flag::HighPrecision, v)), t("gems.gem_builds.shows_up_to_8_decimals_on_every_number_i_75304e"));
    col = col.push(row![chips.wrap(), Space::new().width(Length::Fill), precision, busy.spacing(S1).align_y(Alignment::Center)].spacing(S3).align_y(Alignment::Center));

    let legend = match state.builds.first() {
        Some(b) => {
            let parts: Vec<String> = layout_groups(&b.layout, state.cfg.build_type == "Health").iter().map(|g| format!("{}{} ({})", if g.plus { "+ " } else { "" }, g.name, g.stats.join(" / "))).collect();
            format!("{} {}", t("gems.gem_builds.layout_legend"), parts.join(", "))
        }
        None => t("gems.gem_builds.boosts_placed_on_each_stat_by_gem_group_c77e54"),
    };
    let header = cells(vec![
        (into(micro(t("#"), MUTED)), 1, false),
        (into(row![micro(t("gems.gem_builds.build"), MUTED), help(legend)].spacing(S1).align_y(Alignment::Center)), 5, true),
        (into(micro(t("common.light"), MUTED)), 2, false),
        (into(micro(t("gems.gem_builds.base_dmg"), MUTED)), 3, false),
        (into(micro(t("gems.gem_builds.bonus_dmg"), MUTED)), 4, false),
        (into(micro(t("gems.gem_builds.total_dmg"), MUTED)), 4, false),
        (into(micro(t("gems.gem_builds.crit_dmg"), MUTED)), 4, false),
        (into(micro(t("gems.gem_builds.coefficient"), MUTED)), 4, false),
        (into(micro(t("gems.gem_builds.diff"), MUTED)), 3, false),
    ]);
    let mut table = column![row_box(header, false), divider()].spacing(2);
    if state.calculating {
        table = table.push(loading_state(t("gems.gem_builds.crunching_math")));
    } else if let Some(e) = &state.error {
        table = table.push(container(danger_text(e.clone())).padding(S4).center_x(Length::Fill));
    } else if state.builds.is_empty() {
        table = table.push(container(muted(t("gems.gem_builds.no_builds_generated_check_your_config"))).padding(S4).center_x(Length::Fill));
    } else {
        let best = state.builds[0].coefficient;
        let start = state.page * PER_PAGE;
        for (i, b) in state.builds.iter().enumerate().skip(start).take(PER_PAGE) {
            let bonus: El<'_, Msg> = if b.class_bonus != 0.0 { row![body(format!("{}%", fmt::dec(b.bonus_dmg, 2, hp))), accent_text(format!(" + {}%", fmt::js(b.class_bonus)))].align_y(Alignment::Center).into() } else { body(format!("{}%", fmt::dec(b.bonus_dmg, 2, hp))).into() };
            let crit: El<'_, Msg> = if b.crit_bonus != 0.0 { row![body(format!("{}%", fmt::dec(b.crit_dmg, 1, hp))), accent_text(format!(" + {}%", fmt::dec(b.crit_bonus, 1, hp)))].align_y(Alignment::Center).into() } else { body(format!("{}%", fmt::dec(b.crit_dmg, 1, hp))).into() };
            let diff: El<'_, Msg> = if b.rank == 1 { accent_text(t("gems.gem_builds.best")).font(weight(Weight::Bold)).into() } else { danger_text(format!("-{}%", fmt::dec(gap_pct(best, b.coefficient), 3, hp))).into() };
            let layout = tip(plain(body(fmt_layout(&b.layout)), Some(Msg::Copy(fmt_layout(&b.layout), "gems.gem_builds.copied_build_layout_to_clipboard"))), t("gems.gem_builds.click_to_copy"));
            let line = cells(vec![
                (into(body(b.rank.to_string())), 1, false),
                (layout, 5, true),
                (into(body(fmt::num(b.light, hp))), 2, false),
                (into(body(fmt::int(b.base_dmg, hp))), 3, false),
                (bonus, 4, false),
                (into(body(fmt::int(b.total_dmg, hp))), 4, false),
                (crit, 4, false),
                (into(body(fmt::num(b.coefficient, hp)).font(weight(Weight::Bold))), 4, false),
                (diff, 3, false),
            ]);
            table = table.push(context_area(hover(row_box(line, b.rank == 1), build_tooltip(state, b)), Msg::Menu(i)));
        }
    }
    let max = pages(state.builds.len(), PER_PAGE);
    let mut footer = row![tip(button(Kind::Secondary, Some(Icon::Download), t("common.export"), Some(Msg::Export)), t("gems.gem_builds.export_to_csv"))].spacing(S2).align_y(Alignment::Center);
    if state.exported.is_some() {
        footer = footer.push(button(Kind::Ghost, Some(Icon::FolderOpen), t("common.open_folder"), Some(Msg::ShowExport)));
    }
    let footer = footer.push(Space::new().width(Length::Fill)).push(pager(state.page, max, Msg::Page));
    col = col.push(column![table, footer].spacing(S3));
    let mut out = column![card(col)].spacing(SURFACE_GAP);
    if state.health_applies() && !state.builds.is_empty() {
        out = out.push(health_panel(state));
    }
    out.into()
}

fn hp_gems(r: &HealthRow, key: usize) -> String {
    let pick = |s: &api::Split| [s.critical_hit, s.maximum_health, s.maximum_health_per][key];
    let mut parts = Vec::new();
    if pick(&r.empowered) != 0.0 {
        parts.push(format!("{} {}", fmt::js(pick(&r.empowered)), t("gems.gem_builds.group_empowered")));
    }
    if pick(&r.lesser) != 0.0 {
        parts.push(format!("{} {}", fmt::js(pick(&r.lesser)), t("gems.gem_builds.group_lesser")));
    }
    parts.join(" \u{00b7} ")
}

fn health_panel(state: &State) -> El<'_, Msg> {
    let hp = state.hp();
    let c = &state.cfg;
    let head_ = column![
        head(Icon::Heart, t("gems.gem_builds.health_optimizer")),
        row![label(t("gems.gem_builds.health_optimizer_lead")), help(t("gems.gem_builds.health_optimizer_help"))].spacing(S1).align_y(Alignment::Center),
    ]
    .spacing(S1);
    let gear = column![
        micro(t("gems.gem_builds.your_gear"), MUTED),
        wrap(vec![
            check(t("gems.gem_builds.critical_hit_on_weapon"), c.weapon_ch, Flag::WeaponCh, None),
            check(t("gems.gem_builds.critical_hit_on_ring"), c.ring_ch, Flag::RingCh, None),
            check(t("gems.gem_builds.max_health_pct_on_hat"), c.hat_health, Flag::HatHealth, None),
            check(t("gems.gem_builds.max_health_pct_on_face"), c.face_health, Flag::FaceHealth, None),
        ]),
    ]
    .spacing(S2);
    let mut col = column![head_, gear].spacing(S3);
    let results = state.health.as_ref().map(|h| h.results.as_slice()).unwrap_or_default();
    if let Some(best) = results.first() {
        let keys = ["gems.gem_builds.stat_crit_hit", "gems.gem_builds.stat_max_health", "gems.gem_builds.stat_max_health_pct"];
        let mut split = column![].spacing(S1).width(Length::Fill);
        for (k, id) in keys.iter().enumerate() {
            let gems = hp_gems(best, k);
            if !gems.is_empty() {
                split = split.push(row![text(t(id), FS_BODY, INK, Weight::Bold), Space::new().width(Length::Fill), body(gems)].spacing(S3));
            }
        }
        if let Some(base) = state.health.as_ref().and_then(|h| h.base) {
            split = split.push(body(t("gems.gem_builds.before_gems_you_have_n_critical_hit").replace("{n}", &fmt::num(base.critical_hit, hp))).color(MUTED));
        }
        let stats = row![
            stat(t("gems.gem_builds.max_health"), fmt::int(best.health, hp)),
            stat(t("gems.gem_builds.crit_hit"), format!("{}%", fmt::num(best.critical_hit, hp))),
            stat(t("gems.gem_builds.flat_health"), fmt::int(best.maximum_health, hp)),
            stat(t("gems.gem_builds.health_pct"), format!("{}%", fmt::num(best.maximum_health_per, hp))),
        ]
        .spacing(S2);
        col = col.push(best_well(column![split, stats.wrap()].spacing(S3)));
    }
    let header = cells(vec![
        (into(micro(t("#"), MUTED)), 1, false),
        (into(row![micro(t("gems.gem_builds.spare_stat"), MUTED), help(t("gems.gem_builds.spare_stat_help"))].spacing(S1).align_y(Alignment::Center)), 3, true),
        (into(micro(t("gems.gem_builds.crit_hit"), MUTED)), 2, false),
        (into(micro(t("gems.gem_builds.flat_health"), MUTED)), 2, false),
        (into(micro(t("gems.gem_builds.health_pct"), MUTED)), 2, false),
        (into(micro(t("gems.gem_builds.max_health"), MUTED)), 2, false),
        (into(micro(t("gems.gem_builds.diff"), MUTED)), 2, false),
    ]);
    let mut table = column![row_box(header, false), divider()].spacing(2);
    if state.hp_calculating && results.is_empty() {
        table = table.push(loading_state(t("gems.gem_builds.crunching_math")));
    } else if results.is_empty() {
        table = table.push(container(muted(t("gems.gem_builds.no_split_reaches_100_critical_hit"))).padding(S4).center_x(Length::Fill));
    } else {
        let best = results[0].health;
        for r in results.iter().skip(state.hp_page * HP_PER_PAGE).take(HP_PER_PAGE) {
            let diff: El<'_, Msg> = if r.rank == 1 { accent_text(t("gems.gem_builds.best")).font(weight(Weight::Bold)).into() } else { danger_text(format!("-{}%", fmt::dec(gap_pct(best, r.health), 3, hp))).into() };
            let line = cells(vec![
                (into(body(r.rank.to_string())), 1, false),
                (into(body(r.layout.clone())), 3, true),
                (into(body(format!("{}%", fmt::num(r.critical_hit, hp)))), 2, false),
                (into(body(fmt::int(r.maximum_health, hp))), 2, false),
                (into(body(format!("{}%", fmt::num(r.maximum_health_per, hp)))), 2, false),
                (into(body(fmt::int(r.health, hp)).font(weight(Weight::Bold))), 2, false),
                (diff, 2, false),
            ]);
            table = table.push(row_box(line, r.rank == 1));
        }
    }
    let max = pages(results.len(), HP_PER_PAGE);
    let footer = row![label(t("gems.gem_builds.assumes_every_dragon_full_mastery_and_a_club")).width(Length::Fill), pager(state.hp_page, max, Msg::HpPage)].spacing(S3).align_y(Alignment::Center);
    card(col.push(column![table, footer].spacing(S3))).into()
}

pub fn view(state: &State) -> El<'_, Msg> {
    row![
        container(scroll(container(config_panel(state)).padding(iced::Padding { right: 10.0, ..Default::default() }))).width(Length::Fixed(360.0)).height(Length::Fill),
        container(scroll(container(results_panel(state)).padding(iced::Padding { right: 10.0, ..Default::default() }))).width(Length::Fill).height(Length::Fill),
    ]
    .spacing(SURFACE_GAP)
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gems_layout_text_matches_web() {
        assert_eq!(fmt_layout("9/0/0/18 + 3/0/0/1/1/4"), "9/0 0/18 + 3/0/0 1/1/4");
        assert_eq!(fmt_layout("9/0/2/16"), "9/0 2/16");
        crate::i18n::set_language("en_US");
        let g = layout_groups("9/0/0/18 + 3/0/0/1/1/4", false);
        assert_eq!(g.len(), 4);
        assert_eq!((g[2].plus, g[2].code.as_str(), g[2].stats.len()), (true, "3/0/0", 3));
        assert_eq!(g[0].code, "9/0");
    }

    #[test]
    fn gems_builds_parse_live_core() {
        let cfg = State::default().build_config();
        let v = crate::pages::gems_and_builds::tests::call("calculate_gem_builds", vec![cfg]);
        let builds: Vec<Build> = serde_json::from_value(v["data"]["builds"].clone()).unwrap();
        assert!(builds.len() > 15);
        let h = crate::pages::gems_and_builds::tests::call("optimize_gem_health", vec![State::default().health_config()]);
        let plan: HealthPlan = serde_json::from_value(h["data"].clone()).unwrap();
        assert!(!plan.results.is_empty());
        for hp in [false, true] {
            let text_ = csv(&builds, hp);
            assert!(text_.starts_with("Rank,Build Layout,"));
            assert!(text_.lines().all(|l| l.split(',').count() == 9), "{hp}");
        }
    }
}
