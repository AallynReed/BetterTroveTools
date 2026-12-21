//! The Steam Workshop catalog for a Steam install, as in web/js/mod_manager/steam.js.

use iced::widget::{column, container, row, Space};
use iced::{Alignment, ContentFit, Element, Length, Size, Task};
use serde_json::{json, Value};

use super::api::{self, WorkshopItem};
use super::installed::url_component;
use super::logic;
use super::widgets::{self, btn, ibtn, link, pick};
use super::{Message, State as Page};
use crate::host::Event;
use crate::i18n::{t, tf};
use crate::pages::{Cx, Shared};
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

const PREF: &str = "state_steam_workshop";
const GRID: &str = "mm-steam-grid";
const PER_PAGE: usize = 24;
const CELL: Size = Size { width: 240.0, height: 310.0 };
const GAP: f32 = 12.0;
const ITEM_URL: &str = "https://steamcommunity.com/sharedfiles/filedetails/?id=";

#[derive(Debug, Default)]
pub struct State {
    loaded_for: Option<String>,
    items: Vec<WorkshopItem>,
    order: Vec<usize>,
    loading: bool,
    refreshing: bool,
    error: Option<String>,
    query: String,
    sort: String,
    page: usize,
    at: Scroll,
    generation: u64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(u64, Result<Vec<WorkshopItem>, String>),
    Refresh,
    Query(String),
    Sort(Choice),
    Page(i64),
    Scrolled(Scroll),
    Subscribe(String),
    Subscribed(String, Result<(), api::Problem>),
    Open(String),
    Author(String),
}

fn m(x: Msg) -> Message {
    Message::Steam(x)
}

impl State {
    pub fn install_changed(&mut self) {
        self.loaded_for = None;
    }

    fn reorder(&mut self) {
        self.order = logic::workshop_order(&self.items, &self.query, &self.sort);
        let max = self.max_pages();
        self.page = self.page.clamp(1, max);
    }

    fn max_pages(&self) -> usize {
        self.order.len().div_ceil(PER_PAGE).max(1)
    }

    fn paged(&self) -> &[usize] {
        let start = ((self.page.max(1) - 1) * PER_PAGE).min(self.order.len());
        &self.order[start..(start + PER_PAGE).min(self.order.len())]
    }
}

pub fn restore(page: &mut Page, shared: &Shared) {
    let saved = super::pref_obj(shared, PREF);
    let st = &mut page.steam;
    st.query = saved.get("searchQuery").and_then(Value::as_str).unwrap_or_default().to_string();
    st.sort = saved.get("selectedSort").and_then(Value::as_str).filter(|v| !v.is_empty()).unwrap_or("popular").to_string();
    st.page = 1;
}

fn persist(st: &State, cx: &mut Cx) {
    cx.set_pref(PREF, json!({ "searchQuery": st.query, "selectedSort": st.sort }));
}

fn load(page: &mut Page, force: bool) -> Task<Message> {
    let Some(game) = page.steam_install().map(str::to_string) else { return Task::none() };
    let st = &mut page.steam;
    st.loaded_for = Some(game.clone());
    st.error = None;
    if st.items.is_empty() {
        st.loading = true;
    }
    st.generation += 1;
    let generation = st.generation;
    api::workshop_catalog(game, force).map(move |r| m(Msg::Loaded(generation, r)))
}

/// The tab came on screen: load the catalog for the current Steam install once.
pub fn activate(page: &mut Page) -> Task<Message> {
    let want = page.steam_install().map(str::to_string);
    if want.is_some() && page.steam.loaded_for != want {
        return load(page, false);
    }
    Task::none()
}

pub fn event(_page: &mut Page, _event: &Event, _cx: &mut Cx) -> Task<Message> {
    Task::none()
}

pub fn update(page: &mut Page, msg: Msg, cx: &mut Cx) -> Task<Message> {
    let st = &mut page.steam;
    match msg {
        Msg::Loaded(generation, r) => {
            if generation != st.generation {
                return Task::none();
            }
            st.loading = false;
            st.refreshing = false;
            match r {
                Ok(items) => {
                    let busy: Vec<String> = st.items.iter().filter(|i| i.subscribing).map(|i| i.id.clone()).collect();
                    st.items = items;
                    for i in st.items.iter_mut() {
                        i.subscribing = busy.contains(&i.id);
                    }
                }
                Err(_) => st.error = Some(t("steam_workshop.unavailable")),
            }
            st.reorder();
        }
        Msg::Refresh => {
            if st.loading || st.refreshing {
                return Task::none();
            }
            st.refreshing = true;
            return load(page, true);
        }
        Msg::Query(q) => {
            st.query = q;
            st.page = 1;
            st.reorder();
            persist(st, cx);
            st.at = Scroll::default();
            return scroll_to_y(GRID, 0.0);
        }
        Msg::Sort(c) => {
            st.sort = c.key;
            st.page = 1;
            st.reorder();
            persist(st, cx);
            st.at = Scroll::default();
            return scroll_to_y(GRID, 0.0);
        }
        Msg::Page(p) => {
            st.page = (p.max(1) as usize).min(st.max_pages());
            st.at = Scroll::default();
            return scroll_to_y(GRID, 0.0);
        }
        Msg::Scrolled(at) => st.at = at,
        Msg::Subscribe(id) => {
            let Some(item) = st.items.iter_mut().find(|i| i.id == id) else { return Task::none() };
            if item.subscribing || item.installed {
                return Task::none();
            }
            item.subscribing = true;
            return api::subscribe(id.clone()).map(move |r| m(Msg::Subscribed(id.clone(), r)));
        }
        Msg::Subscribed(id, r) => {
            let Some(item) = st.items.iter_mut().find(|i| i.id == id) else { return Task::none() };
            item.subscribing = false;
            match r {
                Ok(()) => {
                    item.installed = true;
                    cx.toast(tf("steam_workshop.subscribed_name", &[("name", &item.title)]));
                }
                Err(p) if p.code == "STEAM_UNAVAILABLE" => cx.toast_problem(t("mod_manager.unsubscribe_steam_unavailable")),
                Err(p) => {
                    let e = if p.error.is_empty() { t("common.unknown_error_occurred") } else { p.error };
                    cx.toast_problem(tf("steam_workshop.subscribe_failed_error", &[("error", &e)]));
                }
            }
        }
        Msg::Open(id) => cx.open_url(format!("{ITEM_URL}{}", url_component(&id))),
        Msg::Author(creator) => cx.open_url(format!("https://steamcommunity.com/profiles/{}/myworkshopfiles/?appid=304050", url_component(&creator))),
    }
    Task::none()
}

pub fn view<'a>(page: &'a Page) -> Element<'a, Message> {
    let st = &page.steam;
    let head = row![muted(t("steam_workshop.intro")).width(Length::Fill), ibtn(Kind::Secondary, Icon::Refresh, t("manage.refresh"), (!st.loading && !st.refreshing).then(|| m(Msg::Refresh)))]
        .spacing(S4)
        .align_y(Alignment::Center);
    let sorts = vec![
        Choice::new("popular", t("steam_workshop.sort_popular")),
        Choice::new("new", t("modpacks.sort_new")),
        Choice::new("updated", t("steam_workshop.sort_updated")),
        Choice::new("name", t("file_manager.name")),
    ];
    let bar = row![
        container(search_field(&t("common.search_by_name_author_or_id"), &st.query, |q| m(Msg::Query(q)))).width(Length::Fill),
        pick(sorts, &st.sort, Length::Fixed(200.0), |c| m(Msg::Sort(c)))
    ]
    .spacing(CONTROL_GAP)
    .align_y(Alignment::Center);

    let body: Element<'a, Message> = if st.loading {
        loading_state(t("steam_workshop.loading"))
    } else if let Some(e) = &st.error {
        widgets::state_line(e.clone(), true)
    } else if st.items.is_empty() {
        widgets::state_line(t("steam_workshop.unavailable"), false)
    } else if st.order.is_empty() {
        widgets::state_line(t("common.no_mods_found_matching_your_search"), false)
    } else {
        let paged = st.paged();
        virtual_grid_flat(Grid::new(GRID, CELL, GAP), paged.len(), st.at, move |i| card(&st.items[paged[i]]), |at| m(Msg::Scrolled(at)))
    };
    let mut col = column![head, bar, container(body).height(Length::Fill).width(Length::Fill)].spacing(S3).height(Length::Fill);
    if st.max_pages() > 1 && !st.loading {
        col = col.push(widgets::pager(st.page as i64, st.max_pages() as i64, false, |p| m(Msg::Page(p))));
    }
    col.into()
}

fn card<'a>(item: &'a WorkshopItem) -> Element<'a, Message> {
    let id = || item.id.clone();
    let author = if item.creator_name.is_empty() { item.creator.clone() } else { item.creator_name.clone() };
    let title = container(tip(link(item.title.clone(), FS_BODY, true, Some(m(Msg::Open(id())))), t("steam_workshop.open_on_steam"))).width(Length::Fill).clip(true);
    let by = container(tip(link(author.clone(), FS_LABEL, false, Some(m(Msg::Author(item.creator.clone())))), tf("steam_workshop.view_author", &[("author", &author)]))).clip(true);
    let src = if item.preview_url.is_empty() { Src::Bundled("assets/images/no_preview.png".into()) } else { Src::Remote(item.preview_url.clone()) };
    let picture = iced::widget::button(container(images::image_fit(&src, 214.0, 140.0, ContentFit::Contain)).center_x(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .on_press(m(Msg::Open(id())))
        .style(|_, _| iced::widget::button::Style { background: Some(iced::Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
    let stats = row![
        tip(row![widgets::glyph(Icon::User, 13.0, |_| MUTED), label(logic::format_count(item.subscriptions))].spacing(S1).align_y(Alignment::Center), t("steam_workshop.subscribers")),
        tip(row![widgets::glyph(Icon::Star, 13.0, |_| WARNING), label(logic::format_count(item.favorites))].spacing(S1).align_y(Alignment::Center), t("steam_workshop.favorites")),
    ]
    .spacing(S3);
    let (caption, g, kind, enabled) = if item.subscribing {
        (t("steam_workshop.subscribing"), Icon::Refresh, Kind::Secondary, false)
    } else if item.installed {
        (t("steam_workshop.subscribed"), Icon::Check, Kind::Secondary, false)
    } else {
        (t("steam_workshop.subscribe"), Icon::Steam, Kind::Primary, true)
    };
    let action = btn(kind, Some(g), caption, None, enabled.then(|| m(Msg::Subscribe(id()))));
    let col = column![title, by, Space::new().height(4), tip(picture, t("steam_workshop.open_on_steam")), stats, Space::new().height(Length::Fill), action].spacing(S2);
    widgets::tile(col, widgets::Edge::None, false)
}
