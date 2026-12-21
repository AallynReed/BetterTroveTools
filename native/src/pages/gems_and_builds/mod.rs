//! Gems & Builds: gem builds, the Star Chart, the gem evaluator and the gem simulator, as
//! web/views/gems_and_builds.html. Each tab keeps its inputs in the web app's preference key.

mod api;
mod builds;
mod chart;
mod evaluator;
mod fmt;
mod simulator;
mod star;
mod templates;
#[cfg(test)]
mod tests;
mod ui;

use iced::widget::{column, container};
use iced::{Element, Length, Task};
use serde_json::json;

use super::{Cx, Shared};
use crate::host::Event;
use crate::i18n::t;
use crate::ui::icons::Icon;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const STATE_KEY: &str = "state_gems_and_builds";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Builds,
    StarChart,
    Evaluator,
    Simulator,
}

impl Tab {
    fn key(self) -> &'static str {
        match self {
            Tab::Builds => "gem-builds",
            Tab::StarChart => "star-chart",
            Tab::Evaluator => "gem-evaluator",
            Tab::Simulator => "gem-simulator",
        }
    }

    fn from_key(key: &str) -> Option<Tab> {
        match key.trim().replace('_', "-").as_str() {
            "gem-builds" | "builds" => Some(Tab::Builds),
            "star-chart" => Some(Tab::StarChart),
            "gem-evaluator" | "evaluator" => Some(Tab::Evaluator),
            "gem-simulator" | "simulator" => Some(Tab::Simulator),
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub struct State {
    tab: Tab,
    pinned_tab: bool,
    hydrated: bool,
    builds: builds::State,
    star: star::State,
    evaluator: evaluator::State,
    simulator: simulator::State,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(Tab),
    Builds(builds::Msg),
    Star(star::Msg),
    Evaluator(evaluator::Msg),
    Simulator(simulator::Msg),
}

fn load(state: &mut State, cx: &mut Cx) -> Task<Message> {
    match state.tab {
        Tab::Builds => builds::load(&mut state.builds, cx).map(Message::Builds),
        Tab::StarChart => star::load(&mut state.star, cx).map(Message::Star),
        Tab::Evaluator => evaluator::load(&mut state.evaluator, cx).map(Message::Evaluator),
        Tab::Simulator => simulator::load(&mut state.simulator, cx).map(Message::Simulator),
    }
}

pub fn closed(_state: &mut State, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn opened(state: &mut State, cx: &mut Cx) -> Task<Message> {
    if !state.hydrated {
        state.hydrated = true;
        if !state.pinned_tab {
            if let Some(tab) = cx.shared.settings.pref(STATE_KEY).and_then(|v| v.get("activeTab")).and_then(|v| v.as_str()).and_then(Tab::from_key) {
                state.tab = tab;
            }
        }
    }
    load(state, cx)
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

pub fn event(state: &mut State, event: &Event, cx: &mut Cx) -> Task<Message> {
    match state.tab {
        Tab::Simulator => simulator::event(&mut state.simulator, event, cx).map(Message::Simulator),
        Tab::Evaluator => evaluator::event(&mut state.evaluator, event, cx).map(Message::Evaluator),
        _ => Task::none(),
    }
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Message> {
    match message {
        Message::Tab(tab) => {
            state.tab = tab;
            cx.set_pref(STATE_KEY, json!({"activeTab": tab.key()}));
            load(state, cx)
        }
        Message::Builds(m) => builds::update(&mut state.builds, m, cx).map(Message::Builds),
        Message::Star(m) => star::update(&mut state.star, m, cx).map(Message::Star),
        Message::Evaluator(m) => evaluator::update(&mut state.evaluator, m, cx).map(Message::Evaluator),
        Message::Simulator(m) => simulator::update(&mut state.simulator, m, cx).map(Message::Simulator),
    }
}

pub fn view<'a>(state: &'a State, _shared: &'a Shared) -> Element<'a, Message> {
    let tabs = tab_bar(
        vec![
            (Tab::Builds, Some(Icon::Gem), t("gems_and_builds.gem_builds")),
            (Tab::StarChart, Some(Icon::Star), t("common.star_chart")),
            (Tab::Evaluator, Some(Icon::Search), t("common.gem_evaluator")),
            (Tab::Simulator, Some(Icon::Cubes), t("gems_and_builds.gem_simulator")),
        ],
        state.tab,
        Message::Tab,
    );
    let body = match state.tab {
        Tab::Builds => builds::view(&state.builds).map(Message::Builds),
        Tab::StarChart => star::view(&state.star).map(Message::Star),
        Tab::Evaluator => evaluator::view(&state.evaluator).map(Message::Evaluator),
        Tab::Simulator => simulator::view(&state.simulator).map(Message::Simulator),
    };
    container(column![tabs, body].spacing(SURFACE_GAP)).padding(VIEW_PADDING).width(Length::Fill).height(Length::Fill).into()
}
