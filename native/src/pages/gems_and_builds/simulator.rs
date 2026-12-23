//! The gem simulator: web/views/gems_and_builds/gem_simulator.html and js/gems_and_builds/gem_simulator.js.
//! The web drags gems between slots; here a gem is picked up with Move and placed with a click.

use iced::font::Weight;
use iced::widget::{column, container, row, stack, Column, Row, Space};
use iced::{Alignment, Background, Color, Length, Task};
use serde_json::{json, Map, Value};

use super::api::{self, Lookups};
use super::fmt;
use super::ui::*;
use crate::host::Event;
use crate::i18n::t;
use crate::pages::{Cx, MenuItem};
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const INVENTORY: usize = 104;
const EQUIPPED: usize = 12;
const SLOT: f32 = 52.0;
const EQUIPPED_WIDTH: f32 = 300.0;
/// Three slots, the divider and their gaps fill a framed row.
const EQUIPPED_SLOT: f32 = (EQUIPPED_WIDTH - 2.0 * SURFACE_PADDING - 2.0 * S2 - 3.0 * S2 - 1.0) / 3.0;
const INVENTORY_COLUMNS: f32 = 6.0;
const NARROW: f32 = 1000.0;
const NARROW_COLUMNS: f32 = 3.0;

/// Element hues from the game, used only to tell the rows apart as the web does.
fn element_color(name: &str) -> Color {
    let rgb = match name {
        "Fire" => 0xe57373,
        "Water" => 0x64b5f6,
        "Air" => 0xfff59d,
        "Cosmic" => 0x4db6ac,
        _ => 0x888888,
    };
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

/// `formatGemName`: underscores to spaces, each word capitalised.
fn gem_name(name: &str) -> String {
    name.replace('_', " ")
        .split(' ')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pane {
    Inventory,
    Equipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Augment(i64),
    Spark,
    Flare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Busy {
    Generating,
    Leveling,
    Acting,
    Syncing,
}

#[derive(Debug)]
pub struct State {
    started: bool,
    ready: bool,
    load_error: Option<String>,
    lookups: Lookups,
    inventory: Vec<Value>,
    equipped: Vec<Value>,
    toggles: Map<String, Value>,
    selected: Option<Value>,
    source: Option<(Pane, usize)>,
    stat_idx: usize,
    action: Option<Action>,
    busy: Option<Busy>,
    /// The gem being moved: `None` source means the detached selected gem.
    moving: Option<Option<(Pane, usize)>>,
    c_type: String,
    c_tier: String,
    c_element: String,
    c_restriction: String,
    c_level: f32,
    c_augment: f32,
    c_random: bool,
    saving: bool,
    pending: Option<Value>,
}

impl Default for State {
    fn default() -> Self {
        State {
            started: false,
            ready: false,
            load_error: None,
            lookups: Lookups::default(),
            inventory: vec![Value::Null; INVENTORY],
            equipped: vec![Value::Null; EQUIPPED],
            toggles: Map::new(),
            selected: None,
            source: None,
            stat_idx: 0,
            action: None,
            busy: None,
            moving: None,
            c_type: String::new(),
            c_tier: String::new(),
            c_element: String::new(),
            c_restriction: String::new(),
            c_level: 1.0,
            c_augment: 0.0,
            c_random: true,
            saving: false,
            pending: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    Lookups(Result<Lookups, String>),
    Storage(Result<Value, String>),
    Saved(Result<(), String>),
    Toggle(i64, bool),
    Select(Pane, usize),
    Menu(Pane, usize),
    Move(Option<(Pane, usize)>),
    CancelMove,
    Place(Pane, usize),
    /// A gem dragged from a slot, or from the big slot when `None`, dropped on a slot or on
    /// Trash when the target is `None`.
    Drop(Option<(Pane, usize)>, Option<(Pane, usize)>),
    Trash,
    TrashAt(Pane, usize),
    Trashed(Option<(Pane, usize)>),
    CType(String),
    CTier(String),
    CElement(String),
    CRestriction(String),
    CLevel(f32),
    CAugment(f32),
    CRandom(bool),
    Generate,
    Generated(Result<Value, String>),
    StatIdx(usize),
    Action(Action),
    LevelUp,
    DoAction,
    /// The id of the gem that was sent, then the reply.
    Updated(&'static str, Value, Result<Value, String>),
    RetryLoad,
    AddToInventory,
    Sync,
    Synced(Result<(Vec<Value>, Vec<Value>), String>),
}

fn num(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn same(a: &Value, b: &Value) -> bool {
    !a.is_null() && !b.is_null() && a.get("id") == b.get("id")
}

/// `getStatName`: the stat's name from `stat_values`, or "Stat n".
fn stat_name(gem: &Value, i: usize) -> String {
    gem["stat_values"][i].as_object().and_then(|m| m.keys().next().cloned()).unwrap_or_else(|| format!("Stat {}", i + 1))
}

fn stat_value(gem: &Value, i: usize) -> Option<f64> {
    gem["stat_values"][i].as_object().and_then(|m| m.values().next()).and_then(Value::as_f64)
}

fn rgb(rgb: u32) -> Color {
    Color::from_rgb8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

impl State {
    fn rows(&self) -> Vec<(i64, String, Color, [(i64, usize); 3])> {
        self.lookups.elements.iter().enumerate().map(|(r, (name, id))| (*id, t(&gem_name(name)), element_color(&gem_name(name)), [(1, r * 3), (1, r * 3 + 1), (2, r * 3 + 2)])).collect()
    }

    fn type_name(&self, id: &Value) -> String {
        let s = id.as_i64().map(|i| i.to_string()).unwrap_or_else(|| id.as_str().unwrap_or_default().to_string());
        match self.lookups.types.iter().find(|(k, v)| v.to_string() == s || *k == s) {
            Some((k, _)) => t(&gem_name(k)),
            None => s,
        }
    }

    fn tier_name(&self, id: &Value) -> String {
        let s = id.as_i64().map(|i| i.to_string()).unwrap_or_default();
        match self.lookups.tiers.iter().find(|(_, v)| v.to_string() == s) {
            Some((k, _)) => t(&gem_name(k)),
            None => s,
        }
    }

    fn element_name(&self, id: i64) -> String {
        Lookups::name(&self.lookups.elements, id).map(gem_name).unwrap_or_else(|| "Unknown".into())
    }

    fn slot_of(&self, idx: usize) -> Option<(i64, i64)> {
        self.rows().into_iter().find_map(|(el, _, _, slots)| slots.iter().find(|(_, i)| *i == idx).map(|(ty, _)| (el, *ty)))
    }

    /// `validateEquip`.
    fn validate(&self, gem: &Value, idx: usize) -> Result<(), String> {
        let (el, ty) = match self.slot_of(idx) {
            Some(s) => (Some(s.0), Some(s.1)),
            None => (None, None),
        };
        let gem_el = gem["element"].as_i64();
        if gem_el != el || gem["type"].as_i64() != ty {
            return Err(if gem_el != el {
                t("gems.gem_simulator.requires_element").replace("{element}", &el.map(|e| self.element_name(e)).unwrap_or_else(|| "Unknown".into()))
            } else {
                t("gems.gem_simulator.requires_type_gem").replace("{type}", &ty.map(|v| self.type_name(&json!(v))).unwrap_or_default())
            });
        }
        let ability = &gem["ability"];
        if !ability.is_null() && ability != &json!(0) && ability != &json!("") && ability != &json!(false) {
            if self.equipped.iter().enumerate().any(|(i, g)| !g.is_null() && i != idx && g["ability"].to_string() == ability.to_string()) {
                return Err(t("gems.gem_simulator.cannot_equip_multiple_empowered_gems_wit_a8e37a"));
            }
        }
        Ok(())
    }

    fn pane(&mut self, p: Pane) -> &mut Vec<Value> {
        match p {
            Pane::Inventory => &mut self.inventory,
            Pane::Equipped => &mut self.equipped,
        }
    }

    fn at(&self, p: Pane, i: usize) -> &Value {
        let list = match p {
            Pane::Inventory => &self.inventory,
            Pane::Equipped => &self.equipped,
        };
        list.get(i).unwrap_or(&Value::Null)
    }

    fn set(&mut self, p: Pane, i: usize, v: Value) {
        if let Some(slot) = self.pane(p).get_mut(i) {
            *slot = v;
        }
    }

    fn after_swap(&mut self, a: (Pane, usize), gem_a: &Value, b: (Pane, usize), gem_b: &Value) {
        if let Some(sel) = &self.selected {
            if same(sel, gem_b) {
                self.source = Some(b);
            }
            if same(sel, gem_a) {
                self.source = Some(a);
            }
        }
    }

    /// `onDropInventory` and `onDropEquipped`, with `from` the picked gem's slot.
    fn place(&mut self, from: Option<(Pane, usize)>, to: (Pane, usize)) -> Result<bool, String> {
        let (source, dragged) = match from {
            Some(s) => (Some(s), self.at(s.0, s.1).clone()),
            None => (self.source, self.selected.clone().unwrap_or(Value::Null)),
        };
        let detached = from.is_none() && self.source.is_none();
        if dragged.is_null() || source == Some(to) {
            return Ok(false);
        }
        let target = self.at(to.0, to.1).clone();
        if to.0 == Pane::Equipped {
            self.validate(&dragged, to.1)?;
        }
        match source {
            Some(src) if !detached => {
                if to.0 == Pane::Inventory && src.0 == Pane::Equipped && !target.is_null() {
                    self.validate(&target, src.1)?;
                }
                self.set(src.0, src.1, target.clone());
                self.set(to.0, to.1, dragged.clone());
                self.after_swap(src, &target, to, &dragged);
            }
            _ => {
                self.set(to.0, to.1, dragged.clone());
                if target.is_null() {
                    self.selected = Some(dragged);
                    self.source = Some(to);
                } else {
                    self.selected = Some(target);
                    self.source = None;
                }
            }
        }
        Ok(true)
    }

    fn snapshot(&self) -> Value {
        json!({"inventory": self.inventory, "equipped": self.equipped, "toggles": self.toggles})
    }

    /// The web saves on every change; saves here run one at a time, newest last.
    fn save(&mut self) -> Task<Msg> {
        let snap = self.snapshot();
        if self.saving {
            self.pending = Some(snap);
            return Task::none();
        }
        self.saving = true;
        api::save_storage(snap).map(Msg::Saved)
    }

    fn select(&mut self, gem: Value, source: Option<(Pane, usize)>) {
        if self.selected.as_ref().is_some_and(|s| s.get("id") != gem.get("id")) {
            self.action = None;
            self.stat_idx = 0;
        }
        self.selected = Some(gem);
        self.source = source;
    }

    fn locate(&self, id: &Value) -> Option<(Pane, usize)> {
        if id.is_null() {
            return None;
        }
        [Pane::Inventory, Pane::Equipped].into_iter().find_map(|p| {
            let list = match p {
                Pane::Inventory => &self.inventory,
                Pane::Equipped => &self.equipped,
            };
            list.iter().position(|g| g.get("id") == Some(id)).map(|i| (p, i))
        })
    }

    /// Puts an upgraded gem back where the gem with `id` now is; the selection may have moved on.
    fn write_back(&mut self, id: &Value, gem: Value) -> Task<Msg> {
        if !id.is_null() && self.selected.as_ref().is_some_and(|s| s.get("id") == Some(id)) {
            self.selected = Some(gem.clone());
        }
        if let Some((p, i)) = self.locate(id) {
            self.set(p, i, gem);
            return self.save();
        }
        Task::none()
    }

    fn in_storage(&self) -> bool {
        let Some(sel) = &self.selected else { return true };
        if sel.get("id").is_none_or(|v| v.is_null() || v == &json!("") || v == &json!(0)) {
            return true;
        }
        self.inventory.iter().chain(&self.equipped).any(|g| same(g, sel))
    }

    fn totals(&self) -> (f64, Vec<(String, f64)>) {
        let mut totals: Vec<(String, f64)> = Vec::new();
        let mut pr = 0.0;
        for g in self.equipped.iter().filter(|g| !g.is_null() && g.as_object().is_some()) {
            let key = match &g["element"] {
                Value::Number(n) => n.to_string(),
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            let buff = self.toggles.get(&key).is_some_and(|v| match v {
                Value::Bool(b) => *b,
                Value::Null => false,
                Value::Number(n) => n.as_f64() != Some(0.0),
                Value::String(s) => !s.is_empty(),
                _ => true,
            });
            let n = g["stats"].as_array().map_or(0, Vec::len);
            for i in 0..n {
                let name = stat_name(g, i);
                let v = stat_value(g, i).unwrap_or(f64::NAN);
                let add = if buff { v * 1.10 } else { v };
                match totals.iter_mut().find(|(k, _)| *k == name) {
                    Some(e) => e.1 += add,
                    None => totals.push((name, add)),
                }
            }
            let p = num(&g["power_rank"]);
            pr += if buff { p * 1.10 } else { p };
        }
        totals.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        totals.retain(|(_, v)| *v > 0.0);
        (fmt::js_round(pr), totals)
    }
}

pub fn load(state: &mut State, _cx: &Cx) -> Task<Msg> {
    if state.started {
        return Task::none();
    }
    state.started = true;
    api::lookups().map(Msg::Lookups)
}

pub fn event(_state: &mut State, _event: &Event, _cx: &mut Cx) -> Task<Msg> {
    Task::none()
}

fn wrap_msg(m: Msg) -> super::Message {
    super::Message::Simulator(m)
}

pub fn update(state: &mut State, msg: Msg, cx: &mut Cx) -> Task<Msg> {
    match msg {
        Msg::Lookups(r) => {
            match r {
                Ok(l) => state.lookups = l,
                Err(e) => cx.toast_problem(e),
            }
            return api::load_storage().map(Msg::Storage);
        }
        Msg::Storage(r) => {
            let data = match r {
                Ok(data) => data,
                Err(e) => {
                    state.load_error = Some(e);
                    return Task::none();
                }
            };
            state.ready = true;
            {
                {
                    if let Some(inv) = data["inventory"].as_array().filter(|a| !a.is_empty()) {
                        state.inventory = inv.iter().take(INVENTORY).cloned().collect();
                    }
                    if let Some(eq) = data["equipped"].as_array().filter(|a| !a.is_empty()) {
                        state.equipped = eq.clone();
                    }
                    if let Some(tg) = data["toggles"].as_object() {
                        for (k, v) in tg {
                            state.toggles.insert(k.clone(), v.clone());
                        }
                    }
                }
            }
            let missing: Vec<String> = state.lookups.elements.iter().map(|(_, id)| id.to_string()).filter(|k| !state.toggles.contains_key(k)).collect();
            if !missing.is_empty() {
                for k in missing {
                    state.toggles.insert(k, Value::Bool(true));
                }
                return state.save();
            }
        }
        Msg::RetryLoad => {
            state.load_error = None;
            return api::load_storage().map(Msg::Storage);
        }
        Msg::Saved(r) => {
            state.saving = false;
            if let Err(e) = r {
                cx.toast_problem(e);
            }
            if let Some(snap) = state.pending.take() {
                state.saving = true;
                return api::save_storage(snap).map(Msg::Saved);
            }
        }
        Msg::Toggle(id, on) => {
            state.toggles.insert(id.to_string(), Value::Bool(on));
            return state.save();
        }
        Msg::Select(p, i) => {
            let g = state.at(p, i).clone();
            if !g.is_null() {
                state.select(g, Some((p, i)));
            }
        }
        Msg::Menu(p, i) => {
            if state.at(p, i).is_null() {
                return Task::none();
            }
            cx.menu(vec![
                MenuItem::new(t("native.gems.select_gem"), wrap_msg(Msg::Select(p, i))).icon(Icon::Check),
                MenuItem::new(t("native.gems.move_gem"), wrap_msg(Msg::Move(Some((p, i))))).icon(Icon::Sliders),
                MenuItem::separator(),
                MenuItem::new(t("gems.gem_simulator.trash_gem"), wrap_msg(Msg::TrashAt(p, i))).icon(Icon::Trash).danger(),
            ]);
        }
        Msg::Move(from) => {
            if from.is_some_and(|(p, i)| state.at(p, i).is_null()) || (from.is_none() && state.selected.is_none()) {
                return Task::none();
            }
            state.moving = Some(from);
        }
        Msg::CancelMove => state.moving = None,
        Msg::Drop(from, to) => {
            if from.is_some_and(|(p, i)| state.at(p, i).is_null()) || (from.is_none() && state.selected.is_none()) {
                return Task::none();
            }
            state.moving = Some(from);
            let task = update(state, to.map_or(Msg::Trash, |(p, i)| Msg::Place(p, i)), cx);
            state.moving = None;
            return task;
        }
        Msg::Place(p, i) => {
            let Some(from) = state.moving else {
                return update(state, Msg::Select(p, i), cx);
            };
            match state.place(from, (p, i)) {
                Ok(changed) => {
                    state.moving = None;
                    if changed {
                        return state.save();
                    }
                }
                Err(e) => cx.toast_problem(e),
            }
        }
        Msg::Trash => {
            if let Some(from) = state.moving {
                let gem = match from {
                    Some((p, i)) => state.at(p, i).clone(),
                    None => state.selected.clone().unwrap_or(Value::Null),
                };
                state.moving = None;
                if gem.is_null() {
                    return Task::none();
                }
                let target = from.or(state.source);
                cx.confirm(t("gems.gem_simulator.trash_gem"), t("gems.gem_simulator.are_you_sure_you_want_to_permanently_del_c3cfbb"), t("common.delete"), true, wrap_msg(Msg::Trashed(target)));
                return Task::none();
            }
            if state.selected.is_none() {
                cx.toast_problem(t("gems.gem_simulator.no_gem_selected_to_trash"));
                return Task::none();
            }
            cx.confirm(t("gems.gem_simulator.trash_gem"), t("gems.gem_simulator.are_you_sure_you_want_to_permanently_del_5d2ff5"), t("common.delete"), true, wrap_msg(Msg::Trashed(None)));
        }
        Msg::TrashAt(p, i) => {
            cx.confirm(t("gems.gem_simulator.trash_gem"), t("gems.gem_simulator.are_you_sure_you_want_to_permanently_del_c3cfbb"), t("common.delete"), true, wrap_msg(Msg::Trashed(Some((p, i)))));
        }
        Msg::Trashed(at) => {
            let slot = at.or(state.source);
            let gem = slot.map(|(p, i)| state.at(p, i).clone());
            if let Some((p, i)) = slot {
                state.set(p, i, Value::Null);
            }
            let clears = match (&state.selected, &gem) {
                (Some(_), _) if at.is_none() => true,
                (Some(sel), Some(g)) => same(sel, g),
                _ => false,
            };
            if clears {
                state.selected = None;
                state.source = None;
            }
            cx.toast(t("gems.gem_simulator.gem_deleted"));
            return state.save();
        }
        Msg::CType(v) => state.c_type = v,
        Msg::CTier(v) => state.c_tier = v,
        Msg::CElement(v) => state.c_element = v,
        Msg::CRestriction(v) => state.c_restriction = v,
        Msg::CLevel(v) => state.c_level = v.round(),
        Msg::CAugment(v) => state.c_augment = v.round(),
        Msg::CRandom(b) => state.c_random = b,
        Msg::Generate => {
            if state.busy.is_some() {
                return Task::none();
            }
            let mut body = Map::new();
            let int = |s: &str| s.parse::<i64>().ok();
            if let Some(v) = int(&state.c_type) {
                body.insert("type".into(), json!(v));
            }
            if let Some(v) = int(&state.c_tier) {
                body.insert("tier".into(), json!(v));
            }
            if let Some(v) = int(&state.c_element) {
                body.insert("element".into(), json!(v));
            }
            if state.c_type == "1" {
                if let Some(v) = int(&state.c_restriction) {
                    body.insert("restriction".into(), json!(v));
                }
            }
            body.insert("level".into(), json!(state.c_level as i64));
            if !state.c_random {
                body.insert("augmentation".into(), fmt::json(f64::from(state.c_augment) / 100.0));
            }
            state.busy = Some(Busy::Generating);
            return api::create_gem(Value::Object(body)).map(Msg::Generated);
        }
        Msg::Generated(r) => {
            state.busy = None;
            match r {
                Ok(g) => {
                    state.select(g, None);
                }
                Err(e) => cx.toast_problem(t("gems.gem_simulator.could_not_generate_gem_error").replace("{error}", &e)),
            }
        }
        Msg::StatIdx(i) => state.stat_idx = i,
        Msg::Action(a) => state.action = Some(a),
        Msg::LevelUp => {
            let Some(g) = state.selected.clone() else { return Task::none() };
            if state.busy.is_some() {
                return Task::none();
            }
            state.busy = Some(Busy::Leveling);
            let id = g["id"].clone();
            return api::level_up(g).map(move |r| Msg::Updated("gems.gem_simulator.could_not_level_up_gem_error", id.clone(), r));
        }
        Msg::DoAction => {
            let (Some(g), Some(a)) = (state.selected.clone(), state.action) else { return Task::none() };
            if state.busy.is_some() {
                return Task::none();
            }
            let Some(stat) = g["stats"][state.stat_idx]["type"].as_i64() else {
                cx.toast_problem(t("gems.gem_simulator.action_failed_error").replace("{error}", &t("common.unknown_error")));
                return Task::none();
            };
            state.busy = Some(Busy::Acting);
            let id = g["id"].clone();
            let task = match a {
                Action::Augment(id) => api::augment(g, stat, id),
                Action::Spark => api::spark(g, stat),
                Action::Flare => api::flare(g, stat),
            };
            return task.map(move |r| Msg::Updated("gems.gem_simulator.action_failed_error", id.clone(), r));
        }
        Msg::Updated(error_key, id, r) => {
            state.busy = None;
            match r {
                Ok(g) => return state.write_back(&id, g),
                Err(e) => cx.toast_problem(t(error_key).replace("{error}", &e)),
            }
        }
        Msg::AddToInventory => {
            let Some(sel) = state.selected.clone() else { return Task::none() };
            match state.inventory.iter().position(Value::is_null) {
                Some(i) => {
                    state.inventory[i] = sel;
                    return state.save();
                }
                None => cx.toast_problem(t("gems.gem_simulator.inventory_is_full")),
            }
        }
        Msg::Sync => {
            if state.busy.is_some() {
                return Task::none();
            }
            state.busy = Some(Busy::Syncing);
            let (inv, eq) = (state.inventory.clone(), state.equipped.clone());
            let inv_task = if inv.is_empty() { Task::done(Ok(inv.clone())) } else { api::mass_update(inv.clone()) };
            return inv_task.then(move |a| {
                let a = a.unwrap_or_else(|_| inv.clone());
                let eq2 = eq.clone();
                let eq_task = if eq.is_empty() { Task::done(Ok(eq.clone())) } else { api::mass_update(eq.clone()) };
                eq_task.map(move |b| Ok((a.clone(), b.unwrap_or_else(|_| eq2.clone()))))
            }).map(Msg::Synced);
        }
        Msg::Synced(r) => {
            state.busy = None;
            if let Ok((inv, eq)) = r {
                state.inventory = inv;
                state.equipped = eq;
                if let Some((p, i)) = state.source {
                    let g = state.at(p, i).clone();
                    if state.selected.as_ref().is_some_and(|s| same(s, &g)) {
                        state.selected = Some(g);
                    } else {
                        state.selected = None;
                        state.source = None;
                    }
                }
                cx.toast(t("gems.gem_simulator.gems_synced_with_backend"));
                return state.save();
            }
        }
    }
    Task::none()
}

// --- View --------------------------------------------------------------------------------

fn badge_style(_: &iced::Theme) -> container::Style {
    container::Style { background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.6))), border: border(Color::TRANSPARENT, 4.0), ..Default::default() }
}

fn gem_face<'a>(gem: &Value, size: f32) -> El<'a, Msg> {
    let tier = format!("assets/gems/gem_tiers/{}.png", fmt::js(num(&gem["tier"])));
    let img = format!("assets/gems/gem_types/{}/elements/{}.png", fmt::js(num(&gem["type"])), fmt::js(num(&gem["element"])));
    let small = (size * 0.2).max(FS_MICRO);
    let level = container(container(text(format!("Lv.{}", fmt::js(num(&gem["level"]))), small, INK, Weight::Bold)).padding([0, 3]).style(badge_style)).align_left(Length::Fill).align_top(Length::Fill).padding(1);
    let power = container(container(text(gem["power_rank"].as_f64().map(fmt::js).unwrap_or_default(), small, INK, Weight::Bold)).padding([0, 3]).style(badge_style)).align_right(Length::Fill).align_bottom(Length::Fill).padding(1);
    stack![picture(&[tier], size, size), container(picture(&[img], size * 0.8, size * 0.8)).center(Length::Fixed(size)), level, power].width(size).height(size).into()
}

fn tooltip_card<'a>(state: &State, gem: &Value) -> El<'a, Msg> {
    let name = gem["gem_name"].as_str().filter(|s| !s.is_empty()).map(t).unwrap_or_else(|| format!("({})", t("gems.gem_simulator.unnamed_gem")));
    let line = |k: String, v: String| -> El<'a, Msg> { row![label(k), Space::new().width(Length::Fill), text(v, FS_LABEL, INK, Weight::Bold)].spacing(S3).into() };
    let quality = if gem.get("quality").is_some() { format!("{}%", fmt::fixed(num(&gem["quality"]) * 100.0, 1)) } else { "0.0%".into() };
    let mut col = column![
        text(name, FS_BODY, INK, Weight::Bold),
        line(t("gems.gem_simulator.power_rank"), gem["power_rank"].as_f64().map(fmt::js).unwrap_or_default()),
        line(t("gems.gem_simulator.level"), fmt::js(num(&gem["level"]))),
        line(t("gems.gem_simulator.type"), state.type_name(&gem["type"])),
        line(t("gems.gem_simulator.tier"), state.tier_name(&gem["tier"])),
        line(t("gems.gem_simulator.quality"), quality),
        divider(),
    ]
    .spacing(2)
    .width(240);
    for (i, s) in gem["stats"].as_array().into_iter().flatten().enumerate() {
        let v = stat_value(gem, i).map(|v| fmt::fixed(v, 2)).unwrap_or_else(|| "0.00".into());
        col = col.push(line(format!("{} ({}%)", t(&stat_name(gem, i)), fmt::fixed(num(&s["augmentation_progress"]) * 100.0, 1)), v));
    }
    col.into()
}

fn slot_box<'a>(content: El<'a, Msg>, size: f32, tone: Option<Color>, hint: bool, selected: bool) -> El<'a, Msg> {
    container(content)
        .center(Length::Fixed(size))
        .style(move |theme| {
            let color = if selected {
                accent(theme)
            } else if hint {
                SUCCESS
            } else {
                tone.unwrap_or(HAIRLINE)
            };
            container::Style { background: Some(Background::Color(PAGE)), border: border(color, RADIUS_CONTROL), ..Default::default() }
        })
        .into()
}

fn slot<'a>(state: &'a State, pane: Pane, idx: usize, placeholder: Option<String>) -> El<'a, Msg> {
    let size = match pane {
        Pane::Inventory => SLOT,
        Pane::Equipped => EQUIPPED_SLOT,
    };
    let gem = state.at(pane, idx);
    let selected = state.source == Some((pane, idx)) && state.selected.is_some();
    let picked = state.moving == Some(Some((pane, idx)));
    let hint = pane == Pane::Equipped
        && match state.moving {
            Some(from) => {
                let g = match from {
                    Some((p, i)) => state.at(p, i),
                    None => state.selected.as_ref().unwrap_or(&Value::Null),
                };
                !g.is_null() && state.validate(g, idx).is_ok()
            }
            None => false,
        };
    let inner: El<'a, Msg> = if gem.is_null() {
        match placeholder {
            Some(p) => tip(container(picture(&[p], size * 0.6, size * 0.6)).style(|_| container::Style { text_color: None, ..Default::default() }).padding(0), t("gems.gem_simulator.expected_slot_gem")),
            None => Space::new().width(size).height(size).into(),
        }
    } else {
        hover(gem_face(gem, size - 4.0), tooltip_card(state, gem))
    };
    let boxed = slot_box(inner, size, picked.then_some(WARNING), hint, selected);
    let clickable = plain(boxed, Some(Msg::Place(pane, idx)));
    let area = context_area(clickable, Msg::Menu(pane, idx));
    let dropped = move |key, _| from_key(key).filter(|f| *f != Some((pane, idx))).map(|f| Msg::Drop(f, Some((pane, idx))));
    if gem.is_null() {
        crate::ui::drag::target(area, dropped).into()
    } else {
        crate::ui::drag::source(area, drag_key(Some((pane, idx)))).on_drop(dropped).into()
    }
}

const BIG_SLOT_KEY: usize = usize::MAX;

fn drag_key(from: Option<(Pane, usize)>) -> usize {
    match from {
        Some((Pane::Inventory, i)) => i,
        Some((Pane::Equipped, i)) => 1 << 20 | i,
        None => BIG_SLOT_KEY,
    }
}

fn from_key(key: usize) -> Option<Option<(Pane, usize)>> {
    match key {
        BIG_SLOT_KEY => Some(None),
        k if k & (1 << 20) != 0 => Some(Some((Pane::Equipped, k & !(1 << 20)))),
        k if k < 1 << 20 => Some(Some((Pane::Inventory, k))),
        _ => None,
    }
}

fn equipped_panel(state: &State) -> El<'_, Msg> {
    let mut col = column![heading(t("gems.gem_simulator.equipped_gems_stats"))].spacing(S3);
    for (el, name, color, slots) in state.rows() {
        let mut r = row![].spacing(S2).align_y(Alignment::Center);
        for (k, (ty, idx)) in slots.iter().enumerate() {
            r = r.push(slot(state, Pane::Equipped, *idx, Some(format!("assets/gems/gem_types/{ty}/elements/{el}.png"))));
            if k == 1 {
                r = r.push(container(Space::new().width(1).height(EQUIPPED_SLOT - 10.0)).style(move |_| container::Style { background: Some(Background::Color(alpha(color, 0.6))), ..Default::default() }));
            }
        }
        let framed = container(r).padding(S2).width(Length::Fill).style(move |_| container::Style { border: border(alpha(color, 0.7), RADIUS_CONTROL), ..Default::default() });
        let on = state.toggles.get(&el.to_string()).and_then(Value::as_bool).unwrap_or(false);
        let head = row![text(name, FS_LABEL, color, Weight::Bold), Space::new().width(Length::Fill), toggle(on, move |b| Msg::Toggle(el, b))].align_y(Alignment::Center);
        col = col.push(column![head, framed].spacing(S1));
    }
    let (pr, totals) = state.totals();
    let mut grid = Column::new().spacing(S2);
    for pair in totals.chunks(2) {
        let mut r = row![].spacing(S3);
        for (name, v) in pair {
            r = r.push(column![label(t(name)), text(fmt::stat(*v), FS_BODY, INK, Weight::Bold)].width(Length::Fill));
        }
        if pair.len() == 1 {
            r = r.push(Space::new().width(Length::Fill));
        }
        grid = grid.push(r);
    }
    let total = text(t("gems.gem_simulator.total_power_rank_pr").replace("{pr}", &fmt::js(pr)), FS_HEADING, INK, Weight::Bold).style(|theme: &iced::Theme| iced::widget::text::Style { color: Some(accent(theme)) });
    col = col.push(well(column![container(total).center_x(Length::Fill)].spacing(S2).extend((!totals.is_empty()).then(|| [divider(), grid.into()]).into_iter().flatten())));
    scroll_card(col, None, None)
}

fn lookup_options(table: &[(String, i64)]) -> Vec<Choice> {
    let mut v = vec![Choice::new("", format!("({})", t("common.none")))];
    v.extend(table.iter().map(|(n, id)| Choice::new(id.to_string(), gem_name(n))));
    v
}

fn forge_panel(state: &State) -> El<'_, Msg> {
    let l = &state.lookups;
    let restriction: El<'_, Msg> = if state.c_type == "1" { choice_select(lookup_options(&l.restrictions), &state.c_restriction, Length::Fill, Msg::CRestriction) } else { field(&format!("({})", t("common.none")), "", None::<fn(String) -> Msg>).into() };
    let form = column![
        row![labelled(label(t("common.type")).into(), choice_select(lookup_options(&l.types), &state.c_type, Length::Fill, Msg::CType)), labelled(label(t("common.tier")).into(), choice_select(lookup_options(&l.tiers), &state.c_tier, Length::Fill, Msg::CTier))].spacing(CONTROL_GAP),
        row![labelled(label(t("common.element")).into(), choice_select(lookup_options(&l.elements), &state.c_element, Length::Fill, Msg::CElement)), labelled(label(t("common.restriction")).into(), restriction)].spacing(CONTROL_GAP),
        row![
            labelled(row![label(t("common.level")), Space::new().width(Length::Fill), text(fmt::js(f64::from(state.c_level)), FS_LABEL, INK, Weight::Bold)].into(), slider(1.0..=35.0, state.c_level, 1.0, Msg::CLevel)),
            labelled(row![label(t("gems.gem_simulator.augment")), help(t("gems.gem_simulator.how_far_the_generated_gem_s_stats_are_al_ed1cc0")), Space::new().width(Length::Fill), text(fmt::js(f64::from(state.c_augment)), FS_LABEL, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center).into(), slider(0.0..=100.0, state.c_augment, 1.0, Msg::CAugment)),
        ]
        .spacing(CONTROL_GAP),
        row![
            checkbox(t("gems.gem_simulator.random_augment"), state.c_random, Msg::CRandom),
            button(Kind::Primary, None, if state.busy == Some(Busy::Generating) { "\u{2026}".into() } else { t("gems.gem_simulator.generate_random_gem") }, state.busy.is_none().then_some(Msg::Generate)),
        ]
        .spacing(S4)
        .align_y(Alignment::Center)
        .wrap(),
    ]
    .spacing(CONTROL_GAP);
    let mut col = column![heading(t("gems.gem_simulator.gem_forge")), form, divider()].spacing(S3);
    match &state.selected {
        None => col = col.push(container(muted(t("gems.gem_simulator.select_a_gem_to_view_details"))).padding(S4).center_x(Length::Fill)),
        Some(g) => col = col.push(details(state, g)),
    }
    let trash_button = tip(button(Kind::Danger, Some(Icon::Trash), t("gems.gem_simulator.trash"), Some(Msg::Trash)), t("gems.gem_simulator.click_to_delete_selected_gem_or_drag_a_g_7dbcf1"));
    let trash = row![crate::ui::drag::target(trash_button, |key, _| from_key(key).map(|f| Msg::Drop(f, None)))]
    .spacing(S2)
    .align_y(Alignment::Center);
    col = col.push(divider()).push(trash);
    scroll_card(col, None, None)
}

fn bar_color(v: f64) -> Color {
    if v < 0.33 {
        rgb(0xd32f2f)
    } else if v < 0.66 {
        rgb(0xfbc02d)
    } else {
        rgb(0x34d058)
    }
}

fn details<'a>(state: &'a State, g: &'a Value) -> El<'a, Msg> {
    let name = g["gem_name"].as_str().filter(|s| !s.is_empty()).map(t).unwrap_or_else(|| format!("({})", t("gems.gem_simulator.unnamed_gem")));
    let info = column![
        row![label(t("gems.gem_simulator.power")), text(g["power_rank"].as_f64().map(fmt::js).unwrap_or_default(), FS_BODY, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center),
        row![label(t("gems.gem_simulator.level")), text(fmt::js(num(&g["level"])), FS_BODY, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center),
        row![label(t("gems.gem_simulator.type")), text(state.type_name(&g["type"]), FS_BODY, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center),
        row![label(t("gems.gem_simulator.tier")), text(state.tier_name(&g["tier"]), FS_BODY, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center),
        row![label(t("gems.gem_simulator.quality")), text(format!("{}%", fmt::fixed(num(&g["quality"]) * 100.0, 1)), FS_BODY, INK, Weight::Bold)].spacing(S1).align_y(Alignment::Center),
    ]
    .spacing(2);
    let mut col = column![container(text(name, FS_HEADING, INK, Weight::Bold)).center_x(Length::Fill), row![crate::ui::drag::source(gem_face(g, 88.0), BIG_SLOT_KEY), well(info)].spacing(S3).align_y(Alignment::Center)].spacing(S3);
    for (i, s) in g["stats"].as_array().into_iter().flatten().enumerate() {
        let v = stat_value(g, i).map(|v| fmt::fixed(v, 2)).unwrap_or_else(|| "NaN".into());
        let head_ = row![text(v, FS_BODY, INK, Weight::Bold), label(t(&stat_name(g, i))), Space::new().width(Length::Fill), label(format!("{}%", fmt::fixed(num(&s["augmentation_progress"]) * 100.0, 1))).color(INK)].spacing(S1).align_y(Alignment::Center);
        let mut chips = Row::new().spacing(S2);
        for c in s["containers"].as_array().into_iter().flatten() {
            let value = num(&c["value"]);
            let fill = (value as f32).clamp(0.0, 1.0);
            let color = bar_color(value);
            let share = ((fill * 1000.0) as u16).clamp(1, 999);
            let filled = container(Space::new()).width(Length::FillPortion(share)).height(4).style(move |_| container::Style { background: Some(Background::Color(color)), border: border(color, 2.0), ..Default::default() });
            let bar = container(row![filled, Space::new().width(Length::FillPortion(1000 - share))])
                .width(Length::Fill)
                .style(|_| container::Style { background: Some(Background::Color(RAISED)), border: border(Color::TRANSPARENT, 2.0), ..Default::default() });
            chips = chips.push(column![label(format!("{}%", fmt::fixed(num(&c["real_value"]) * 100.0, 0))).color(INK), bar].spacing(2).width(56));
        }
        let on = state.stat_idx == i;
        let block = container(column![head_, chips].spacing(S2)).padding(S2).width(Length::Fill).style(move |theme| container::Style { background: Some(Background::Color(PAGE)), border: border(if on { accent(theme) } else { HAIRLINE }, RADIUS_CONTROL), ..Default::default() });
        col = col.push(plain(block, Some(Msg::StatIdx(i))).width(Length::Fill));
    }
    let mut actions = Row::new().spacing(S2).align_y(Alignment::Center);
    for (_, id) in &state.lookups.augment_types {
        actions = actions.push(action_square(state, Action::Augment(*id), format!("assets/gems/augments/{id}.png")));
    }
    actions = actions.push(container(Space::new().width(1).height(28)).style(|_| container::Style { background: Some(Background::Color(HAIRLINE)), ..Default::default() }));
    actions = actions.push(action_square(state, Action::Spark, "assets/gems/modifiers/spark.png".into()));
    actions = actions.push(action_square(state, Action::Flare, "assets/gems/modifiers/flare.png".into()));
    let max = g["is_max_level"].as_bool().unwrap_or(false);
    let level_caption = if state.busy == Some(Busy::Leveling) { "\u{2026}".into() } else if max { t("gems.gem_simulator.max_level") } else { t("gems.gem_simulator.level_up") };
    let action_caption = if state.busy == Some(Busy::Acting) {
        "\u{2026}".into()
    } else {
        t(match state.action {
            None => "native.gems.action",
            Some(Action::Spark) => "native.gems.change_stat",
            Some(Action::Flare) => "native.gems.move_boost",
            Some(Action::Augment(_)) => "native.gems.augment_stat",
        })
    };
    col = col.push(actions);
    col = col.push(row![
        button(Kind::Secondary, None, level_caption, (!max && state.busy.is_none()).then_some(Msg::LevelUp)),
        button(Kind::Secondary, None, action_caption, (state.action.is_some() && state.busy.is_none()).then_some(Msg::DoAction)),
    ]
    .spacing(S2));
    let mut tail = row![].spacing(S2).align_y(Alignment::Center);
    if !state.in_storage() {
        tail = tail.push(button(Kind::Primary, Some(Icon::Plus), t("gems.gem_simulator.add_to_inventory"), Some(Msg::AddToInventory)));
    }
    tail = tail.push(button(Kind::Secondary, Some(Icon::Sliders), t("native.gems.move_gem"), Some(Msg::Move(state.source))));
    col = col.push(tail);
    col.into()
}

fn action_square<'a>(state: &State, a: Action, img: String) -> El<'a, Msg> {
    let on = state.action == Some(a);
    plain(
        container(picture(&[img], 30.0, 30.0)).center(Length::Fixed(40.0)).style(move |theme| container::Style { background: Some(Background::Color(if on { alpha(accent(theme), 0.16) } else { PAGE })), border: border(if on { accent(theme) } else { HAIRLINE }, RADIUS_CONTROL), ..Default::default() }),
        Some(Msg::Action(a)),
    )
    .into()
}

fn inventory_panel(state: &State) -> El<'_, Msg> {
    let slots: Vec<El<'_, Msg>> = (0..state.inventory.len()).map(|i| slot(state, Pane::Inventory, i, None)).collect();
    let grid = Row::with_children(slots).spacing(S1).wrap();
    let sync = button(Kind::Primary, None, if state.busy == Some(Busy::Syncing) { "\u{2026}".into() } else { t("gems.gem_simulator.sync_inventory_bases") }, state.busy.is_none().then_some(Msg::Sync));
    scroll_card(grid, Some(sync), Some(t("gems.gem_simulator.inventory")))
}

pub fn view(state: &State) -> El<'_, Msg> {
    if let Some(e) = &state.load_error {
        return empty_state(Icon::Info, t("native.gems.storage_failed"), e.clone(), Some(button(Kind::Secondary, Some(Icon::RotateLeft), t("common.retry"), Some(Msg::RetryLoad))));
    }
    if !state.ready {
        return loading_state(t("native.loading"));
    }
    let mut page = column![].spacing(S3).height(Length::Fill);
    if state.moving.is_some() {
        page = page.push(well(row![icon(Icon::Info, 14.0, MUTED), body(t("native.gems.place_gem_hint")).width(Length::Fill), button(Kind::Ghost, None, t("common.cancel"), Some(Msg::CancelMove))].spacing(S2).align_y(Alignment::Center)));
    }
    page.push(iced::widget::responsive(move |size| {
        let columns = if size.width < NARROW { NARROW_COLUMNS } else { INVENTORY_COLUMNS };
        row![
            container(equipped_panel(state)).width(Length::Fixed(EQUIPPED_WIDTH)).height(Length::Fill),
            container(forge_panel(state)).width(Length::Fill).height(Length::Fill),
            container(inventory_panel(state)).width(Length::Fixed(columns * (SLOT + S1) - S1 + 2.0 * SURFACE_PADDING)).height(Length::Fill),
        ]
        .spacing(SURFACE_GAP)
        .height(Length::Fill)
        .into()
    }))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gem(id: &str, element: i64, kind: i64, ability: Value) -> Value {
        json!({"id": id, "element": element, "type": kind, "ability": ability, "stats": [], "stat_values": [], "power_rank": 100})
    }

    fn state() -> State {
        let mut s = State::default();
        s.lookups.elements = vec![("Water".into(), 1), ("Fire".into(), 2), ("Air".into(), 3), ("Cosmic".into(), 4)];
        s.lookups.types = vec![("Lesser".into(), 1), ("Empowered".into(), 2)];
        s
    }

    #[test]
    fn gems_simulator_upgrade_follows_its_gem() {
        let mut s = state();
        s.inventory[0] = gem("a", 1, 1, Value::Null);
        s.inventory[1] = gem("b", 2, 1, Value::Null);
        s.select(s.inventory[1].clone(), Some((Pane::Inventory, 1)));
        let mut upgraded = gem("a", 1, 1, Value::Null);
        upgraded["power_rank"] = json!(200);
        let _ = s.write_back(&json!("a"), upgraded);
        assert_eq!(s.inventory[0]["power_rank"], json!(200));
        assert_eq!(s.inventory[1]["power_rank"], json!(100));
        assert_eq!(s.selected.as_ref().unwrap()["id"], json!("b"));
    }

    #[test]
    fn gems_simulator_swaps_like_web() {
        let mut s = state();
        s.inventory[0] = gem("a", 1, 1, Value::Null);
        s.inventory[1] = gem("b", 2, 2, json!(5));
        assert!(s.place(Some((Pane::Inventory, 0)), (Pane::Equipped, 2)).is_err());
        assert!(s.place(Some((Pane::Inventory, 0)), (Pane::Equipped, 1)).unwrap());
        assert!(s.inventory[0].is_null() && s.equipped[1]["id"] == "a");
        assert!(s.place(Some((Pane::Inventory, 1)), (Pane::Equipped, 5)).unwrap());
        s.inventory[2] = gem("c", 2, 2, json!(5));
        assert!(s.place(Some((Pane::Inventory, 2)), (Pane::Equipped, 5)).is_ok());
        s.inventory[3] = gem("d", 3, 2, json!(5));
        assert!(s.place(Some((Pane::Inventory, 3)), (Pane::Equipped, 8)).is_err());
        assert!(s.place(Some((Pane::Equipped, 1)), (Pane::Inventory, 1)).unwrap());
        assert!(s.equipped[1].is_null() || s.equipped[1]["id"] != "a");
    }

    #[test]
    fn gems_simulator_totals_like_web() {
        let mut s = state();
        s.equipped[0] = json!({"id": "x", "element": 1, "type": 1, "power_rank": 101, "stats": [{}, {}], "stat_values": [{"Physical Damage": 10.004}, {"Light": 5}]});
        s.equipped[3] = json!({"id": "y", "element": 2, "type": 1, "power_rank": 99, "stats": [{}], "stat_values": [{"Critical Damage": 2.5}]});
        s.toggles.insert("1".into(), json!(true));
        let (pr, totals) = s.totals();
        assert_eq!(pr, fmt::js_round(101.0 * 1.10 + 99.0));
        assert_eq!(totals.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), vec!["Critical Damage", "Light", "Physical Damage"]);
        assert_eq!(gem_name("RADIANT_gem"), "Radiant Gem");
    }
}
