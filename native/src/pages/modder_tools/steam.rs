//! Steam Workshop publishing, as web/views/modder_tools/steam.html and web/js/modder_tools/steam.js.
//! Core runs the upload on its own thread and pushes `receive_steam_workshop_progress` frames.

use std::sync::Arc;

use iced::widget::{column, container, image, row, text_editor};
use iced::{Alignment, Background, ContentFit, Length, Task};
use serde_json::{json, Map, Value};

use super::api::{self, PickedFile, R};
use super::shared::{self, format_size};
use super::widgets::*;
use super::{Common, Message as Page};
use crate::core::{self, b, s};
use crate::i18n::{t, tf};
use crate::pages::Cx;
use crate::ui::icons::Icon;
use crate::ui::images;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const PREF_IDS: &str = "steam_workshop_items";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Account {
    pub persona: String,
    pub steam_id: String,
    pub profile_url: String,
}

fn account(v: Option<&Value>) -> Option<Account> {
    v.filter(|a| a.is_object()).map(|a| Account { persona: s(a, "persona"), steam_id: s(a, "steam_id"), profile_url: s(a, "profile_url") })
}

#[derive(Debug, Clone, Default)]
pub struct Status {
    pub supported: bool,
    pub dll_path: String,
    pub steam_running: bool,
    pub connected: bool,
    pub account: Option<Account>,
}

pub fn status(v: &Value) -> R<Status> {
    let supported = v.get("supported").and_then(Value::as_bool).ok_or("steam_workshop_status did not say whether Steam is supported")?;
    Ok(Status { supported, dll_path: s(v, "dllPath"), steam_running: b(v, "steamRunning"), connected: b(v, "connected"), account: account(v.get("account")) })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    id: String,
    title: String,
    visibility: i64,
    banned: bool,
    file_size: f64,
    preview_file_size: f64,
    updated: i64,
    url: String,
}

fn num(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn item(v: &Value) -> Item {
    let updated = v.get("time_updated").and_then(Value::as_i64).filter(|t| *t != 0).or_else(|| v.get("time_created").and_then(Value::as_i64)).unwrap_or(0);
    Item {
        id: s(v, "id"),
        title: s(v, "title"),
        visibility: v.get("visibility").and_then(Value::as_i64).unwrap_or(2),
        banned: b(v, "banned"),
        file_size: num(v, "file_size"),
        preview_file_size: num(v, "preview_file_size"),
        updated,
        url: s(v, "url"),
    }
}

#[derive(Debug, Clone)]
struct Meta {
    path: String,
    file_name: String,
    file_size: f64,
    file_count: f64,
    title: String,
    author: String,
    game_version: String,
    steam_id: String,
    preview: Option<Arc<str>>,
    preview_name: String,
    preview_size: f64,
    preview_too_large: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Matched {
    #[default]
    None,
    Embedded,
    Saved,
    Title,
    Manual,
}

/// Which workshop item a `.tmod` updates: the SteamId inside it, then the id saved for its
/// title, then an item with the same title. `None` keeps the current choice.
fn match_target(steam_id: &str, saved: Option<&str>, items: &[Item], title: &str) -> Option<(String, Matched)> {
    let embedded = steam_id.trim();
    if !embedded.is_empty() {
        return Some((embedded.to_string(), Matched::Embedded));
    }
    if let Some(id) = saved.filter(|id| items.iter().any(|i| i.id == *id)) {
        return Some((id.to_string(), Matched::Saved));
    }
    let wanted = title.trim().to_lowercase();
    items.iter().find(|i| i.title.trim().to_lowercase() == wanted).map(|i| (i.id.clone(), Matched::Title))
}

fn vis_key(v: i64) -> &'static str {
    match v {
        0 => "public",
        1 => "friends",
        _ => "private",
    }
}

#[derive(Debug, Clone, Default)]
struct Progress {
    stage: String,
    status: String,
    done: f64,
    total: f64,
}

#[derive(Debug, Clone)]
struct Outcome {
    ok: bool,
    created: bool,
    item_id: String,
    url: String,
    verified: bool,
    needs_legal: bool,
    legal_url: String,
    error: String,
}

#[derive(Debug)]
pub struct State {
    status: Status,
    connecting: bool,
    loading_items: bool,
    reading: bool,
    publishing: bool,
    items: Vec<Item>,
    items_error: String,
    meta: Option<Meta>,
    target: String,
    matched: Matched,
    title: String,
    description: Area,
    tags: String,
    visibility: i64,
    change_note: String,
    preview_path: String,
    preview_data: Option<Arc<str>>,
    preview_handle: Option<image::Handle>,
    preview_seq: u64,
    progress: Progress,
    outcome: Option<Outcome>,
}

impl Default for State {
    fn default() -> Self {
        State {
            status: Status::default(),
            connecting: false,
            loading_items: false,
            reading: false,
            publishing: false,
            items: Vec::new(),
            items_error: String::new(),
            meta: None,
            target: String::new(),
            matched: Matched::None,
            title: String::new(),
            description: Area::new(Some(8000)),
            tags: String::new(),
            visibility: 2,
            change_note: String::new(),
            preview_path: String::new(),
            preview_data: None,
            preview_handle: None,
            preview_seq: 0,
            progress: Progress::default(),
            outcome: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Status(R<Value>),
    Connect,
    Connected(R<Value>),
    Disconnect,
    Ignore,
    LoadItems,
    Items(R<Value>),
    Browse,
    Picked(R<Option<String>>),
    Read(R<Value>),
    BrowsePreview,
    PreviewPicked(R<Option<PickedFile>>),
    ClearPreview,
    PreviewDecoded(u64, R<image::Handle>),
    Target(String),
    Title(String),
    Description(text_editor::Action),
    Tags(String),
    Visibility(String),
    ChangeNote(String),
    Publish,
    ConfirmPublish,
    Published(R<Value>),
    SelectItem(String),
    ItemVisibility(String, String),
    ConfirmVisibility(String, i64),
    VisibilitySet(String, i64, R<Value>),
    Copy(String),
    Open(String),
}

fn wrap(m: Message) -> Page {
    Page::Steam(m)
}

impl State {
    pub fn apply_status(&mut self, st: Status) {
        self.status = st;
    }

    fn saved_ids(cx: &Cx) -> Map<String, Value> {
        cx.shared.settings.pref(PREF_IDS).and_then(Value::as_object).cloned().unwrap_or_default()
    }

    fn rematch(&mut self, cx: &Cx) {
        let Some(meta) = &self.meta else { return };
        if self.matched == Matched::Manual {
            return;
        }
        let saved = Self::saved_ids(cx);
        let saved = saved.get(&meta.title.trim().to_lowercase()).and_then(Value::as_str);
        if let Some((id, how)) = match_target(&meta.steam_id, saved, &self.items, &self.title) {
            self.target = id;
            self.matched = how;
        }
    }

    fn load_items(&mut self) -> Task<Page> {
        self.loading_items = true;
        self.items_error.clear();
        api::steam("steam_workshop_list_items", vec![]).map(|r| wrap(Message::Items(r)))
    }

    fn read(&mut self, path: String) -> Task<Page> {
        self.reading = true;
        api::steam("steam_workshop_read_tmod", vec![json!(path)]).map(|r| wrap(Message::Read(r)))
    }

    fn decode(&mut self) -> Task<Page> {
        self.preview_seq += 1;
        let seq = self.preview_seq;
        let data = if self.preview_path.is_empty() { self.meta.as_ref().and_then(|m| m.preview.clone()) } else { self.preview_data.clone() };
        let Some(data) = data.filter(|d| !d.is_empty()) else {
            self.preview_handle = None;
            return Task::none();
        };
        core::blocking("steam-preview", move || shared::data_url_bytes(&data).and_then(|b| images::decode(&b))).map(move |r| wrap(Message::PreviewDecoded(seq, r.and_then(|x| x))))
    }

    fn can_publish(&self) -> bool {
        self.meta.is_some() && !self.title.trim().is_empty() && self.status.connected && !self.publishing
    }
}

/// The tab came into view: take a `.tmod` Build handed over, then refresh.
pub fn shown(state: &mut State, common: &mut Common) -> Task<Page> {
    let mut tasks = vec![api::steam("steam_workshop_status", vec![]).map(|r| wrap(Message::Status(r)))];
    if let Some(path) = common.pending_steam_tmod.take() {
        tasks.push(state.read(path));
    }
    Task::batch(tasks)
}

/// One `receive_steam_workshop_progress` frame.
pub fn on_progress(state: &mut State, payload: &Value, cx: &mut Cx) -> Task<Page> {
    if !payload.is_object() {
        return Task::none();
    }
    state.progress.stage = s(payload, "stage");
    if state.progress.stage == "uploading" {
        state.progress.status = s(payload, "status");
        state.progress.done = num(payload, "done");
        state.progress.total = num(payload, "total");
    } else {
        state.progress = Progress { stage: state.progress.stage.clone(), ..Progress::default() };
    }
    if let Some(a) = account(payload.get("account")) {
        state.status.account = Some(a);
    }
    if state.progress.stage == "connected" {
        state.status.connected = true;
    }
    if !b(payload, "finished") {
        return Task::none();
    }
    state.publishing = false;
    let outcome = Outcome {
        ok: b(payload, "ok"),
        created: b(payload, "created"),
        item_id: s(payload, "itemId"),
        url: s(payload, "url"),
        verified: b(payload, "verified"),
        needs_legal: b(payload, "needsLegalAgreement"),
        legal_url: s(payload, "legalAgreementUrl"),
        error: s(payload, "error"),
    };
    let ok = outcome.ok;
    if ok {
        let title = state.title.trim().to_lowercase();
        if !title.is_empty() && !outcome.item_id.is_empty() {
            let mut map = State::saved_ids(cx);
            map.insert(title, json!(outcome.item_id));
            cx.set_pref(PREF_IDS, Value::Object(map));
        }
        state.target = outcome.item_id.clone();
        state.matched = Matched::Manual;
        cx.toast(t(if outcome.created { "steam.result_created" } else { "steam.result_updated" }));
    } else {
        cx.toast_problem(if outcome.error.is_empty() { t("steam.publish_failed") } else { outcome.error.clone() });
    }
    state.outcome = Some(outcome);
    if ok {
        return state.load_items();
    }
    Task::none()
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Page> {
    match message {
        Message::Status(Ok(v)) => {
            if let Ok(st) = status(&v) {
                let connected = st.connected;
                state.status = st;
                if connected {
                    return state.load_items();
                }
            }
        }
        Message::Status(Err(_)) | Message::Ignore => {}
        Message::Connect => {
            state.connecting = true;
            return api::steam("steam_workshop_connect", vec![]).map(|r| wrap(Message::Connected(r)));
        }
        Message::Connected(result) => {
            state.connecting = false;
            match result {
                Ok(v) => {
                    state.status.connected = true;
                    state.status.account = account(v.get("account"));
                    return state.load_items();
                }
                Err(e) => cx.toast_problem(if e.is_empty() { t("steam.connect_failed") } else { e }),
            }
        }
        Message::Disconnect => {
            state.status.connected = false;
            state.status.account = None;
            state.items.clear();
            return api::steam("steam_workshop_disconnect", vec![]).map(|_| wrap(Message::Ignore));
        }
        Message::LoadItems => return state.load_items(),
        Message::Items(result) => {
            state.loading_items = false;
            match result {
                Ok(v) => {
                    state.items = v.get("items").and_then(Value::as_array).into_iter().flatten().map(item).collect();
                    state.status.connected = true;
                    if let Some(a) = account(v.get("account")) {
                        state.status.account = Some(a);
                    }
                    state.rematch(cx);
                }
                Err(e) => state.items_error = if e.is_empty() { t("manage.load_failed") } else { e },
            }
        }
        Message::Browse => return api::ask_tmod_file().map(|r| wrap(Message::Picked(r))),
        Message::Picked(Ok(Some(path))) => return state.read(path),
        Message::Picked(Ok(None)) | Message::PreviewPicked(Ok(None)) => {}
        Message::Picked(Err(e)) | Message::PreviewPicked(Err(e)) => cx.toast_problem(e),
        Message::Read(result) => {
            state.reading = false;
            match result {
                Err(e) => cx.toast_problem(if e.is_empty() { t("steam.read_failed") } else { e }),
                Ok(d) => {
                    let preview = s(&d, "previewBase64");
                    let meta = Meta {
                        path: s(&d, "path"),
                        file_name: s(&d, "fileName"),
                        file_size: num(&d, "fileSize"),
                        file_count: num(&d, "fileCount"),
                        title: s(&d, "title"),
                        author: s(&d, "author"),
                        game_version: s(&d, "gameVersion"),
                        steam_id: s(&d, "steamId"),
                        preview: (!preview.is_empty()).then(|| Arc::from(preview)),
                        preview_name: s(&d, "previewName"),
                        preview_size: num(&d, "previewSize"),
                        preview_too_large: b(&d, "previewTooLarge"),
                    };
                    state.title = meta.title.clone();
                    state.description.set(&s(&d, "description"));
                    state.tags = d.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>().join(", ");
                    state.preview_path.clear();
                    state.preview_data = None;
                    state.target.clear();
                    state.change_note.clear();
                    state.matched = Matched::None;
                    state.outcome = None;
                    state.progress = Progress::default();
                    state.meta = Some(meta);
                    state.rematch(cx);
                    return state.decode();
                }
            }
        }
        Message::BrowsePreview => return api::ask_preview_file(None).map(|r| wrap(Message::PreviewPicked(r))),
        Message::PreviewPicked(Ok(Some(file))) => {
            if file.path.is_empty() {
                return Task::none();
            }
            state.preview_path = file.path;
            state.preview_data = Some(file.data);
            return state.decode();
        }
        Message::ClearPreview => {
            state.preview_path.clear();
            state.preview_data = None;
            return state.decode();
        }
        Message::PreviewDecoded(seq, result) => {
            if seq == state.preview_seq {
                state.preview_handle = result.ok();
            }
        }
        Message::Target(id) => {
            state.target = id;
            state.matched = Matched::Manual;
        }
        Message::Title(v) => state.title = v.chars().take(128).collect(),
        Message::Description(a) => state.description.perform(a),
        Message::Tags(v) => state.tags = v,
        Message::Visibility(v) => state.visibility = v.parse().unwrap_or(2),
        Message::ChangeNote(v) => state.change_note = v.chars().take(500).collect(),
        Message::Publish => {
            if !state.can_publish() {
                return Task::none();
            }
            let Some(meta) = &state.meta else { return Task::none() };
            let tags = shared::split_list(&state.tags, ',');
            let account = state.status.account.clone().unwrap_or_default();
            let or_q = |s: &str| if s.is_empty() { "?".to_string() } else { s.to_string() };
            let existing = state.items.iter().find(|i| i.id == state.target);
            let mut lines = vec![
                tf("steam.confirm_account", &[("persona", &or_q(&account.persona)), ("id", &or_q(&account.steam_id))]),
                if state.target.is_empty() {
                    t("steam.confirm_create")
                } else {
                    tf("steam.confirm_update", &[("title", existing.map_or(state.target.as_str(), |i| i.title.as_str())), ("id", &state.target)])
                },
                tf("steam.confirm_title", &[("title", state.title.trim())]),
                tf("steam.confirm_visibility", &[("visibility", &t(&format!("steam.vis_{}", vis_key(state.visibility))))]),
                tf("steam.confirm_content", &[("file", &meta.file_name), ("size", &format_size(meta.file_size))]),
                tf("steam.confirm_tags", &[("tags", &if tags.is_empty() { t("steam.no_tags") } else { tags.join(", ") })]),
            ];
            if state.visibility == 0 {
                lines.push(t("steam.confirm_public_warning"));
            }
            let (title, confirm) = if state.target.is_empty() { ("steam.confirm_title_new", "steam.publish_new") } else { ("steam.confirm_title_update", "steam.update_item") };
            cx.confirm(t(title), lines.join("\n"), t(confirm), state.visibility == 0, wrap(Message::ConfirmPublish));
        }
        Message::ConfirmPublish => {
            let Some(meta) = &state.meta else { return Task::none() };
            let payload = json!({
                "tmodPath": meta.path,
                "title": state.title.trim(),
                "description": state.description.value(),
                "tags": shared::split_list(&state.tags, ','),
                "visibility": state.visibility,
                "changeNote": state.change_note,
                "itemId": state.target,
                "previewPath": state.preview_path,
            });
            state.publishing = true;
            state.outcome = None;
            state.progress = Progress { stage: "starting".into(), ..Progress::default() };
            return api::steam("steam_workshop_publish", vec![payload]).map(|r| wrap(Message::Published(r)));
        }
        Message::Published(result) => {
            if let Err(e) = result {
                state.publishing = false;
                state.progress.stage.clear();
                cx.toast_problem(if e.is_empty() { t("steam.publish_failed") } else { e });
            }
        }
        Message::SelectItem(id) => {
            state.target = id;
            state.matched = Matched::Manual;
        }
        Message::ItemVisibility(id, v) => {
            let value: i64 = v.parse().unwrap_or(2);
            let Some(it) = state.items.iter().find(|i| i.id == id) else { return Task::none() };
            if it.visibility == value {
                return Task::none();
            }
            let body_text = tf("steam.confirm_visibility_body", &[("title", &it.title), ("visibility", &t(&format!("steam.vis_{}", vis_key(value))))]);
            cx.confirm(t("steam.confirm_visibility_title"), body_text, t("common.confirm"), value == 0, wrap(Message::ConfirmVisibility(id, value)));
        }
        Message::ConfirmVisibility(id, value) => {
            let key = id.clone();
            return api::steam("steam_workshop_set_visibility", vec![json!(id), json!(value)]).map(move |r| wrap(Message::VisibilitySet(key.clone(), value, r)));
        }
        Message::VisibilitySet(id, value, result) => match result {
            Ok(_) => {
                if let Some(it) = state.items.iter_mut().find(|i| i.id == id) {
                    it.visibility = value;
                }
                cx.toast(t("manage.saved"));
            }
            Err(e) => cx.toast_problem(if e.is_empty() { t("manage.save_failed") } else { e }),
        },
        Message::Copy(text_value) => cx.copy(text_value),
        Message::Open(url) => {
            if !url.is_empty() {
                cx.open_url(url);
            }
        }
    }
    Task::none()
}

// --- View ----------------------------------------------------------------------------

fn vis_picks() -> Vec<Pick> {
    vec![Pick::new("2", t("steam.vis_private")), Pick::new("1", t("steam.vis_friends")), Pick::new("0", t("steam.vis_public"))]
}

fn date(unix: i64) -> String {
    if unix == 0 {
        return "-".into();
    }
    chrono::DateTime::from_timestamp(unix, 0).map(|d| d.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()).unwrap_or_else(|| "-".into())
}

pub fn view<'a>(state: &'a State, _common: &'a Common) -> El<'a, Page> {
    if !state.status.supported {
        return card(column![heading(t("steam.title")), label(t("steam.windows_only"))].spacing(S2)).into();
    }
    let st = &state.status;
    let who: El<'a, Page> = match (&st.account, st.connected) {
        (Some(a), true) => column![
            micro(t("steam.publishing_as"), MUTED),
            heading(a.persona.clone()),
            row![label(a.steam_id.clone()), small_icon(Icon::Copy, t("native.modder_tools.copy"), wrap(Message::Copy(a.steam_id.clone())), false)].spacing(S1).align_y(Alignment::Center)
        ]
        .spacing(2)
        .into(),
        _ => column![micro(t("steam.not_connected"), MUTED), heading(t("steam.connect_prompt")), label(t(if st.steam_running { "steam.steam_running" } else { "steam.steam_not_running" }))].spacing(2).into(),
    };
    let actions: El<'a, Page> = if st.connected {
        row![
            button(Kind::Secondary, Some(Icon::External), t("steam.open_profile"), Some(wrap(Message::Open(st.account.as_ref().map(|a| a.profile_url.clone()).unwrap_or_default())))),
            button(Kind::Secondary, Some(Icon::SignOut), t("steam.disconnect"), (!state.publishing).then(|| wrap(Message::Disconnect))),
        ]
        .spacing(S2)
        .into()
    } else {
        button(Kind::Primary, Some(Icon::Send), t("steam.connect"), (!state.connecting && !st.dll_path.is_empty()).then(|| wrap(Message::Connect)))
    };
    let account_card = card(row![icon(Icon::Send, 28.0, if st.connected { SUCCESS } else { MUTED }), container(who).width(Length::Fill), actions].spacing(S4).align_y(Alignment::Center));
    let mut col = column![account_card].spacing(SURFACE_GAP);
    if st.dll_path.is_empty() {
        col = col.push(notice(Icon::Warning, t("steam.no_steam_install"), WARNING));
    } else if st.connected {
        col = col.push(notice(Icon::Info, t("steam.presence_notice"), MUTED));
    }
    let layout = row![container(form(state)).width(Length::FillPortion(3)), container(items(state)).width(Length::FillPortion(2))].spacing(SURFACE_GAP).align_y(Alignment::Start);
    col.push(layout).into()
}

fn form(state: &State) -> El<'_, Page> {
    let source = row![
        readout(&t("modder_tools.select_a_tmod_file"), state.meta.as_ref().map_or("", |m| m.file_name.as_str()), false),
        button(Kind::Primary, Some(Icon::FolderOpen), t("common.browse"), (!state.reading).then(|| wrap(Message::Browse)))
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let mut col = column![heading(t("steam.upload_title")), label(t("steam.upload_help")), labeled(t("steam.source_tmod"), source)].spacing(S4);
    if let Some(meta) = &state.meta {
        let picture: El<'_, Page> = match &state.preview_handle {
            Some(h) => image(h.clone()).width(140).height(140).content_fit(ContentFit::Contain).into(),
            None => container(column![icon(Icon::Image, 24.0, MUTED), label(t("steam.no_preview"))].spacing(S1).align_x(Alignment::Center)).center_x(140).center_y(140).into(),
        };
        let preview_label = if !state.preview_path.is_empty() {
            t("steam.preview_replaced")
        } else if meta.preview_size <= 0.0 {
            t("steam.no_preview")
        } else {
            format!("{} ({})", meta.preview_name, format_size(meta.preview_size))
        };
        let fact = |k: &str, v: String| -> El<'_, Page> { row![label(t(k)).width(120), body(v)].spacing(S2).into() };
        let mut facts = column![
            fact("steam.field_author", if meta.author.is_empty() { "-".into() } else { meta.author.clone() }),
            fact("steam.field_files", (meta.file_count as i64).to_string()),
            fact("steam.field_size", format_size(meta.file_size)),
        ]
        .spacing(S1);
        if !meta.game_version.is_empty() {
            facts = facts.push(fact("steam.field_game_version", meta.game_version.clone()));
        }
        facts = facts.push(fact("steam.field_preview", preview_label));
        let well_box = container(picture).style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() });
        col = col.push(row![well_box, facts].spacing(S4).align_y(Alignment::Center)).push(notice(Icon::Info, t("steam.read_from_tmod"), MUTED));
        if state.preview_path.is_empty() {
            if meta.preview_too_large {
                col = col.push(notice(Icon::Warning, t("steam.preview_too_large"), WARNING));
            } else if meta.preview_size <= 0.0 {
                col = col.push(notice(Icon::Warning, t("steam.preview_missing"), WARNING));
            }
        }
        let shown_name = state.preview_path.rsplit(['/', '\\']).next().unwrap_or_default();
        let mut preview_row = row![readout(&t("steam.preview_override_placeholder"), shown_name, false), button(Kind::Secondary, Some(Icon::Image), t("common.browse"), Some(wrap(Message::BrowsePreview)))].spacing(S2).align_y(Alignment::Center);
        if !state.preview_path.is_empty() {
            preview_row = preview_row.push(icon_button(Icon::Close, t("common.clear"), Some(wrap(Message::ClearPreview))));
        }
        col = col.push(labeled(t("steam.preview_override"), preview_row));

        let mut targets = vec![Pick::new("", t("steam.target_new"))];
        targets.extend(state.items.iter().map(|i| Pick::new(i.id.clone(), format!("{} - {}", i.title, i.id))));
        if !state.target.is_empty() && !state.items.iter().any(|i| i.id == state.target) {
            targets.push(Pick::new(state.target.clone(), state.target.clone()));
        }
        let name = state.items.iter().find(|i| i.id == state.target).map_or(state.target.as_str(), |i| i.title.as_str());
        let hint = if state.target.is_empty() {
            t("steam.target_new_hint")
        } else {
            let id = match state.matched {
                Matched::Embedded => "steam.matched_embedded",
                Matched::Saved => "steam.matched_saved",
                Matched::Title => "steam.matched_title",
                _ => "steam.target_update_hint",
            };
            tf(id, &[("title", name)])
        };
        col = col.push(labeled(t("steam.field_target"), column![pick_select(targets, &state.target, |k| wrap(Message::Target(k))), label(hint)].spacing(S1)));
        col = col.push(labeled(t("steam.field_title"), field("", &state.title, Some(|v| wrap(Message::Title(v))))));
        col = col.push(labeled(t("steam.field_description"), area(&state.description, String::new(), 5, false, |a| wrap(Message::Description(a)))));
        col = col.push(labeled(t("steam.field_tags"), column![field(&t("steam.tags_placeholder"), &state.tags, Some(|v| wrap(Message::Tags(v)))), label(t("steam.tags_hint"))].spacing(S1)));
        col = col.push(
            row![
                labeled(t("steam.field_visibility"), pick_select(vis_picks(), &state.visibility.to_string(), |k| wrap(Message::Visibility(k)))),
                labeled(t("steam.field_change_note"), field(&t("steam.change_note_placeholder"), &state.change_note, Some(|v| wrap(Message::ChangeNote(v))))),
            ]
            .spacing(CONTROL_GAP),
        );
        let publish: El<'_, Page> = if state.publishing {
            button(Kind::Primary, Some(Icon::RotateLeft), t("steam.publishing"), None)
        } else {
            button(Kind::Primary, Some(Icon::Send), t(if state.target.is_empty() { "steam.publish_new" } else { "steam.update_item" }), state.can_publish().then(|| wrap(Message::Publish)))
        };
        col = col.push(publish);
    }
    if !state.progress.stage.is_empty() {
        let p = &state.progress;
        let stage = if p.stage == "uploading" && !p.status.is_empty() { format!("steam.stage_{}", p.status) } else { format!("steam.stage_{}", p.stage) };
        let (glyph, tone) = match p.stage.as_str() {
            "error" => (Icon::Warning, DANGER_INK),
            "done" => (Icon::CircleCheck, SUCCESS),
            _ => (Icon::RotateLeft, MUTED),
        };
        let mut pcol = column![row![icon(glyph, 16.0, tone), body(t(&stage))].spacing(S2).align_y(Alignment::Center)].spacing(S2);
        if p.total > 0.0 {
            pcol = pcol.push(progress((p.done / p.total) as f32)).push(label(format!("{} / {}", format_size(p.done), format_size(p.total))));
        }
        col = col.push(pcol);
    }
    if let Some(o) = &state.outcome {
        col = col.push(outcome(o));
    }
    card(col).into()
}

fn outcome(o: &Outcome) -> El<'_, Page> {
    if !o.ok {
        return column![row![icon(Icon::Warning, 16.0, DANGER_INK), heading(t("steam.result_failed"))].spacing(S2).align_y(Alignment::Center), body(o.error.clone())].spacing(S2).into();
    }
    let mut col = column![
        row![icon(Icon::CircleCheck, 16.0, SUCCESS), heading(t(if o.created { "steam.result_created" } else { "steam.result_updated" }))].spacing(S2).align_y(Alignment::Center),
        row![label(t("steam.result_id")), body(o.item_id.clone()), small_icon(Icon::Copy, t("native.modder_tools.copy"), wrap(Message::Copy(o.item_id.clone())), false)].spacing(S2).align_y(Alignment::Center),
        notice(if o.verified { Icon::CircleCheck } else { Icon::Warning }, t(if o.verified { "steam.verified" } else { "steam.not_verified" }), if o.verified { SUCCESS } else { WARNING }),
    ]
    .spacing(S2);
    if o.needs_legal {
        col = col.push(row![notice(Icon::Warning, t("steam.legal_agreement"), WARNING), button(Kind::Ghost, None, t("steam.legal_agreement_open"), Some(wrap(Message::Open(o.legal_url.clone()))))].spacing(S2).align_y(Alignment::Center));
    }
    col.push(button(Kind::Primary, Some(Icon::External), t("steam.open_item"), Some(wrap(Message::Open(o.url.clone()))))).into()
}

fn items(state: &State) -> El<'_, Page> {
    let head = row![heading(t("steam.your_items")).width(Length::Fill), icon_button(Icon::RotateLeft, t("manage.refresh"), (!state.loading_items && state.status.connected).then(|| wrap(Message::LoadItems)))].align_y(Alignment::Center);
    let mut col = column![head, label(t("steam.your_items_help"))].spacing(S3);
    if !state.status.connected {
        col = col.push(empty_state(Icon::Send, t("steam.not_connected"), t("steam.connect_to_list"), None));
    } else if state.loading_items {
        col = col.push(loading_state(t("manage.loading")));
    } else if !state.items_error.is_empty() {
        col = col.push(notice(Icon::Warning, state.items_error.clone(), DANGER_INK));
    } else if state.items.is_empty() {
        col = col.push(label(t("steam.no_items")));
    } else {
        for it in &state.items {
            let selected = it.id == state.target;
            let mut top = row![body(it.title.clone()).width(Length::Fill), pill(t(&format!("steam.vis_{}", vis_key(it.visibility))), if it.visibility == 0 { PillTone::Success } else { PillTone::Neutral })].spacing(S2).align_y(Alignment::Center);
            if it.banned {
                top = top.push(pill(t("steam.banned"), PillTone::Danger));
            }
            let meta = label(format!("{}  |  {}  |  {}", format_size(it.file_size), format_size(it.preview_file_size), date(it.updated)));
            let id = it.id.clone();
            let acts = row![
                button(Kind::Secondary, Some(Icon::Send), t("steam.update_this"), Some(wrap(Message::SelectItem(it.id.clone())))),
                container(pick_select(vis_picks(), &it.visibility.to_string(), move |k| wrap(Message::ItemVisibility(id.clone(), k)))).width(150),
                icon_button(Icon::External, t("steam.open_item"), Some(wrap(Message::Open(it.url.clone())))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center);
            col = col.push(
                container(column![top, meta, acts].spacing(S2))
                    .padding(S3)
                    .width(Length::Fill)
                    .style(move |theme| container::Style { background: Some(Background::Color(PAGE)), border: border(if selected { accent(theme) } else { HAIRLINE }, RADIUS_CONTROL), ..Default::default() }),
            );
        }
    }
    col = col.push(notice(Icon::Info, t("steam.no_delete"), MUTED));
    card(col).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(id: &str, title: &str) -> Item {
        Item { id: id.into(), title: title.into(), visibility: 2, banned: false, file_size: 0.0, preview_file_size: 0.0, updated: 0, url: String::new() }
    }

    #[test]
    fn targets_match_in_trust_order() {
        let items = [it("1", "My Mod"), it("2", "Other")];
        assert_eq!(match_target(" 99 ", Some("2"), &items, "My Mod"), Some(("99".into(), Matched::Embedded)));
        assert_eq!(match_target("", Some("2"), &items, "My Mod"), Some(("2".into(), Matched::Saved)));
        assert_eq!(match_target("", Some("7"), &items, " my mod "), Some(("1".into(), Matched::Title)));
        assert_eq!(match_target("", None, &items, "nope"), None);
        assert_eq!(vis_key(0), "public");
        assert_eq!(vis_key(5), "private");
    }
}
