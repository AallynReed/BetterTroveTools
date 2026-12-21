//! The Mods and Modpacks management tabs, as web/js/modder_tools/manage_mods.js and
//! manage_modpacks.js. Both share the list, details, banner and collaborators; mods add
//! releases and modpacks add variants with their mod lists.

use iced::widget::{column, container, row, text_editor};
use iced::{Alignment, Background, ContentFit, Length, Task};
use serde_json::{json, Value};

use super::api::{self, R};
use super::shared::split_list;
use super::widgets::*;
use super::Message as Page;
use crate::core::{b, s};
use crate::i18n::t;
use crate::pages::Cx;
use crate::ui::icons::Icon;
use crate::ui::images::{self, Src};
use crate::ui::theme::*;
use crate::ui::widgets::*;

const IMAGE_BASE: &str = "https://api.aallyn.net/v1/mods/hub/image/";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hub {
    #[default]
    Mods,
    Modpacks,
}

impl Hub {
    fn ep(self, mods: &'static str, packs: &'static str) -> &'static str {
        if self == Hub::Mods { mods } else { packs }
    }

    fn studio(self) -> &'static str {
        self.ep("https://trove.aallyn.net/mods/", "https://trove.aallyn.net/modpacks/")
    }
}

fn wrap(kind: Hub, m: Message) -> Page {
    match kind {
        Hub::Mods => Page::ManageMods(m),
        Hub::Modpacks => Page::ManageModpacks(m),
    }
}

fn int(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(Value::as_i64).unwrap_or(0)
}

fn list(v: &Value, key: &str) -> Vec<Value> {
    v.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    list(v, key).iter().filter_map(|x| x.as_str().map(String::from)).collect()
}

#[derive(Debug, Clone, PartialEq)]
struct Item {
    handle: String,
    slug: String,
    title: String,
    summary: String,
    visibility: String,
    banner: String,
    collaborator: bool,
    releases_only: bool,
    downloads: i64,
    stars: i64,
    mods: i64,
    variants: i64,
}

fn banner_of(v: &Value) -> String {
    let sha = Some(s(v, "banner_sha")).filter(|x| !x.is_empty()).unwrap_or_else(|| s(v, "preview_sha"));
    if sha.is_empty() { String::new() } else { format!("{IMAGE_BASE}{sha}") }
}

fn item(v: &Value) -> Item {
    Item {
        handle: s(v, "handle"),
        slug: s(v, "slug"),
        title: s(v, "title"),
        summary: s(v, "summary"),
        visibility: s(v, "visibility"),
        banner: banner_of(v),
        collaborator: b(v, "is_collaborator"),
        releases_only: s(v, "mode") == "releases",
        downloads: int(v, "download_count"),
        stars: int(v, "star_count"),
        mods: int(v, "mod_count"),
        variants: int(v, "variant_count"),
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Release {
    id: Value,
    tag: String,
    status: String,
    branch: String,
    downloads: i64,
}

#[derive(Debug, Clone, PartialEq)]
struct Collaborator {
    id: Value,
    username: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Entry {
    custom: bool,
    custom_sha: Value,
    custom_filename: Value,
    handle: String,
    slug: String,
    title: String,
    author: String,
    branch: String,
    version: String,
    locked: bool,
    locked_tag: String,
    available: bool,
}

fn entry(v: &Value) -> Entry {
    Entry {
        custom: b(v, "custom"),
        custom_sha: v.get("custom_sha").cloned().unwrap_or(Value::Null),
        custom_filename: v.get("custom_filename").cloned().unwrap_or(Value::Null),
        handle: s(v, "handle"),
        slug: s(v, "slug"),
        title: s(v, "title"),
        author: s(v, "author"),
        branch: s(v, "branch"),
        version: s(v, "version"),
        locked: b(v, "version_locked"),
        locked_tag: s(v, "locked_tag"),
        available: v.get("available") != Some(&Value::Bool(false)),
    }
}

/// The entries as `site_modpack_set_entries` takes them.
fn entries_payload(entries: &[Entry]) -> Value {
    Value::Array(
        entries
            .iter()
            .map(|e| {
                if e.custom {
                    json!({ "custom_sha": e.custom_sha, "custom_filename": e.custom_filename, "title": e.title, "author": e.author })
                } else {
                    let tag = (e.locked && !e.locked_tag.is_empty()).then(|| e.locked_tag.clone());
                    json!({ "handle": e.handle, "slug": e.slug, "branch": if e.branch.is_empty() { "main" } else { e.branch.as_str() }, "version_locked": e.locked, "locked_tag": tag })
                }
            })
            .collect(),
    )
}

#[derive(Debug, Clone, PartialEq)]
struct Variant {
    name: String,
    label: String,
    entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq)]
struct Hit {
    handle: String,
    slug: String,
    title: String,
    author: String,
}

#[derive(Debug, Default)]
struct Detail {
    title: String,
    banner: String,
    primary_owner: bool,
    branches: Vec<String>,
    default_branch: String,
    releases: Vec<Release>,
    collaborators: Vec<Collaborator>,
    variants: Vec<Variant>,
    default_variant: String,
}

#[derive(Debug)]
struct Form {
    title: String,
    summary: String,
    description: Area,
    tags: String,
    visibility: String,
    discord: String,
    website: String,
    donations: Area,
}

impl Default for Form {
    fn default() -> Self {
        Form { title: String::new(), summary: String::new(), description: Area::new(None), tags: String::new(), visibility: "draft".into(), discord: String::new(), website: String::new(), donations: Area::new(None) }
    }
}

#[derive(Debug)]
struct ReleaseForm {
    tag: String,
    branch: String,
    status: String,
    title: String,
    changelog: Area,
}

impl Default for ReleaseForm {
    fn default() -> Self {
        ReleaseForm { tag: String::new(), branch: "main".into(), status: "published".into(), title: String::new(), changelog: Area::new(None) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VariantMode {
    New,
    Rename,
}

#[derive(Debug, Default)]
pub struct State {
    kind: Hub,
    editing: bool,
    loading: bool,
    error: String,
    items: Vec<Item>,
    busy: bool,
    create_open: bool,
    create_title: String,
    create_vis: String,
    target: (String, String, String),
    detail: Detail,
    detail_loading: bool,
    detail_error: String,
    form: Form,
    saving: bool,
    banner_busy: bool,
    rel: ReleaseForm,
    rel_busy: bool,
    collab: String,
    collab_busy: bool,
    variant: String,
    working: Vec<Entry>,
    saving_entries: bool,
    variant_edit: Option<(VariantMode, String)>,
    query: String,
    searching: bool,
    hits: Vec<Hit>,
}

impl State {
    pub fn new(kind: Hub) -> Self {
        State { kind, create_vis: "draft".into(), ..State::default() }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Load,
    Loaded(R<Value>),
    ToggleCreate,
    CreateTitle(String),
    CreateVis(String),
    Create,
    Created(R<Value>),
    Delete(String, String, String),
    ConfirmDelete(String, String),
    Deleted(R<Value>),
    Studio(String, String),
    Edit(String, String, String),
    Back,
    Detail(R<Value>),
    Title(String),
    Summary(String),
    Description(text_editor::Action),
    Tags(String),
    Visibility(String),
    Discord(String),
    Website(String),
    Donations(text_editor::Action),
    Save,
    Saved(R<Value>),
    Banner,
    BannerDone(R<Value>),
    RelTag(String),
    RelBranch(String),
    RelStatus(String),
    RelTitle(String),
    RelChangelog(text_editor::Action),
    Upload,
    Uploaded(R<Value>),
    ToggleRelease(usize),
    ReleaseToggled(usize, String, R<Value>),
    DeleteRelease(usize),
    ConfirmDeleteRelease(Value),
    ReleaseDeleted(R<Value>),
    CollabName(String),
    AddCollab,
    CollabDone(bool, R<Value>),
    RemoveCollab(Value),
    PickVariant(String),
    SetDefault,
    EditVariant(Option<VariantMode>),
    VariantValue(String),
    ConfirmVariant,
    DeleteVariant,
    ConfirmDeleteVariant,
    VariantDone(bool, R<Value>),
    VariantDeleted(R<Value>),
    Move(usize, bool),
    RemoveEntry(usize),
    Lock(usize, bool),
    LockTag(usize, String),
    SaveEntries,
    EntriesSaved(R<Value>),
    Query(String),
    Search,
    Searched(R<Value>),
    AddEntry(usize),
}

fn problem(cx: &mut Cx, e: String, fallback: &str) {
    cx.toast_problem(if e.is_empty() { t(fallback) } else { e });
}

impl State {
    fn m(&self, msg: Message) -> Page {
        wrap(self.kind, msg)
    }

    fn call(&self, name: &'static str, args: Vec<Value>, f: impl Fn(R<Value>) -> Message + Send + 'static) -> Task<Page> {
        let kind = self.kind;
        api::site(name, args).map(move |r| wrap(kind, f(r)))
    }

    fn target_args(&self) -> Vec<Value> {
        vec![json!(self.target.0), json!(self.target.1)]
    }

    fn load(&mut self) -> Task<Page> {
        self.loading = true;
        self.error.clear();
        self.call(self.kind.ep("site_mods_list", "site_modpacks_list"), vec![], Message::Loaded)
    }

    fn load_detail(&mut self) -> Task<Page> {
        self.detail_loading = true;
        self.detail_error.clear();
        self.call(self.kind.ep("site_mod_detail", "site_modpack_detail"), self.target_args(), Message::Detail)
    }

    fn current_variant(&self) -> Option<&Variant> {
        self.detail.variants.iter().find(|v| v.name == self.variant)
    }

    fn sync_working(&mut self) {
        self.working = self.current_variant().map(|v| v.entries.clone()).unwrap_or_default();
    }

    fn apply(&mut self, d: &Value) {
        let variants: Vec<Variant> = list(d, "variants").iter().map(|v| Variant { name: s(v, "name"), label: s(v, "label"), entries: list(v, "entries").iter().map(entry).collect() }).collect();
        let branches: Vec<String> = list(d, "branches").iter().map(|x| s(x, "name")).collect();
        self.detail = Detail {
            title: s(d, "title"),
            banner: Some(s(d, "banner_sha")).filter(|x| !x.is_empty()).map(|sha| format!("{IMAGE_BASE}{sha}")).unwrap_or_default(),
            primary_owner: b(d, "is_primary_owner"),
            default_branch: s(d, "default_branch"),
            branches,
            releases: list(d, "releases").iter().map(|r| Release { id: r.get("id").cloned().unwrap_or(Value::Null), tag: s(r, "tag"), status: s(r, "status"), branch: s(r, "branch"), downloads: int(r, "download_count") }).collect(),
            collaborators: list(d, "collaborators").iter().map(|c| Collaborator { id: c.get("id").cloned().unwrap_or(Value::Null), username: s(c, "username") }).collect(),
            default_variant: s(d, "default_variant"),
            variants,
        };
        self.form.title = s(d, "title");
        self.form.summary = s(d, "summary");
        self.form.description.set(&s(d, "description"));
        self.form.tags = strings(d, "tags").join(", ");
        self.form.visibility = Some(s(d, "visibility")).filter(|v| !v.is_empty()).unwrap_or_else(|| "draft".into());
        self.form.discord = s(d, "discord_url");
        self.form.website = s(d, "website_url");
        self.form.donations.set(&strings(d, "donation_urls").join("\n"));
        self.rel.branch = Some(self.detail.default_branch.clone()).filter(|x| !x.is_empty()).or_else(|| self.detail.branches.first().cloned()).unwrap_or_else(|| "main".into());
        if self.current_variant().is_none() {
            self.variant = Some(self.detail.default_variant.clone()).filter(|x| !x.is_empty()).or_else(|| self.detail.variants.first().map(|v| v.name.clone())).unwrap_or_default();
        }
        self.sync_working();
    }
}

/// The tab came into view; the list refreshes, an open editor stays as it is.
pub fn shown(state: &mut State) -> Task<Page> {
    if state.editing {
        return Task::none();
    }
    state.load()
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Page> {
    match message {
        Message::Load => return state.load(),
        Message::Loaded(r) => {
            state.loading = false;
            match r {
                Ok(d) => state.items = list(&d, "items").iter().map(item).collect(),
                Err(e) => state.error = if e.is_empty() { t("manage.load_failed") } else { e },
            }
        }
        Message::ToggleCreate => state.create_open = !state.create_open,
        Message::CreateTitle(v) => state.create_title = v.chars().take(120).collect(),
        Message::CreateVis(v) => state.create_vis = v,
        Message::Create => {
            let title = state.create_title.trim().to_string();
            if title.is_empty() || state.busy {
                return Task::none();
            }
            state.busy = true;
            return state.call(state.kind.ep("site_mod_create", "site_modpack_create"), vec![json!(title), json!(state.create_vis)], Message::Created);
        }
        Message::Created(r) => {
            state.busy = false;
            match r {
                Ok(_) => {
                    cx.toast(t("manage.created"));
                    state.create_title.clear();
                    state.create_open = false;
                    return state.load();
                }
                Err(e) => problem(cx, e, "manage.create_failed"),
            }
        }
        Message::Delete(handle, slug, title) => {
            let (title_id, body_id) = if state.kind == Hub::Mods { ("manage.delete_mod", "manage.delete_mod_confirm") } else { ("manage.delete_modpack", "manage.delete_modpack_confirm") };
            cx.confirm(t(title_id), t(body_id).replace("{title}", &title), t("manage.delete"), true, state.m(Message::ConfirmDelete(handle, slug)));
        }
        Message::ConfirmDelete(handle, slug) => return state.call(state.kind.ep("site_mod_delete", "site_modpack_delete"), vec![json!(handle), json!(slug)], Message::Deleted),
        Message::Deleted(r) => match r {
            Ok(_) => {
                cx.toast(t("manage.deleted"));
                return state.load();
            }
            Err(e) => problem(cx, e, "manage.delete_failed"),
        },
        Message::Studio(handle, slug) => cx.open_url(format!("{}{handle}/{slug}", state.kind.studio())),
        Message::Edit(handle, slug, title) => {
            state.target = (handle, slug, title);
            state.detail = Detail::default();
            state.variant.clear();
            state.hits.clear();
            state.variant_edit = None;
            state.editing = true;
            return state.load_detail();
        }
        Message::Back => {
            state.editing = false;
            return state.load();
        }
        Message::Detail(r) => {
            state.detail_loading = false;
            match r {
                Ok(d) => state.apply(&d),
                Err(e) => state.detail_error = if e.is_empty() { t("manage.load_failed") } else { e },
            }
        }
        Message::Title(v) => state.form.title = v.chars().take(120).collect(),
        Message::Summary(v) => state.form.summary = v.chars().take(280).collect(),
        Message::Description(a) => state.form.description.perform(a),
        Message::Tags(v) => state.form.tags = v,
        Message::Visibility(v) => state.form.visibility = v,
        Message::Discord(v) => state.form.discord = v,
        Message::Website(v) => state.form.website = v,
        Message::Donations(a) => state.form.donations.perform(a),
        Message::Save => {
            if state.saving || state.form.title.trim().is_empty() {
                return Task::none();
            }
            state.saving = true;
            let f = &state.form;
            let patch = json!({
                "title": f.title.trim(),
                "summary": f.summary,
                "description": f.description.value(),
                "visibility": f.visibility,
                "tags": split_list(&f.tags, ','),
                "discord_url": f.discord,
                "website_url": f.website,
                "donation_urls": split_list(f.donations.value(), '\n'),
            });
            let mut args = state.target_args();
            args.push(patch);
            return state.call(state.kind.ep("site_mod_update", "site_modpack_update"), args, Message::Saved);
        }
        Message::Saved(r) => {
            state.saving = false;
            match r {
                Ok(d) => {
                    cx.toast(t("manage.saved"));
                    state.apply(&d);
                }
                Err(e) => problem(cx, e, "manage.save_failed"),
            }
        }
        Message::Banner => {
            if state.banner_busy {
                return Task::none();
            }
            state.banner_busy = true;
            return state.call(state.kind.ep("site_mod_banner_upload", "site_modpack_banner_upload"), state.target_args(), Message::BannerDone);
        }
        Message::BannerDone(r) => {
            state.banner_busy = false;
            match r {
                Ok(d) if b(&d, "cancelled") => {}
                Ok(d) => {
                    state.detail.banner = format!("{IMAGE_BASE}{}", s(&d, "banner_sha"));
                    cx.toast(t("manage.banner_updated"));
                }
                Err(e) => problem(cx, e, "manage.save_failed"),
            }
        }
        Message::RelTag(v) => state.rel.tag = v.chars().take(60).collect(),
        Message::RelBranch(v) => state.rel.branch = v,
        Message::RelStatus(v) => state.rel.status = v,
        Message::RelTitle(v) => state.rel.title = v.chars().take(160).collect(),
        Message::RelChangelog(a) => state.rel.changelog.perform(a),
        Message::Upload => {
            let tag = state.rel.tag.trim().to_string();
            if state.rel_busy || tag.is_empty() {
                return Task::none();
            }
            state.rel_busy = true;
            let mut args = state.target_args();
            args.push(json!({ "tag": tag, "branch": state.rel.branch, "status": state.rel.status, "title": state.rel.title, "changelog": state.rel.changelog.value() }));
            return state.call("site_mod_release_upload", args, Message::Uploaded);
        }
        Message::Uploaded(r) => {
            state.rel_busy = false;
            match r {
                Ok(d) if b(&d, "cancelled") => {}
                Ok(_) => {
                    cx.toast(t("manage.release_uploaded"));
                    state.rel.tag.clear();
                    state.rel.title.clear();
                    state.rel.changelog.set("");
                    return state.load_detail();
                }
                Err(e) => problem(cx, e, "manage.upload_failed"),
            }
        }
        Message::ToggleRelease(i) => {
            let Some(r) = state.detail.releases.get(i) else { return Task::none() };
            let status = if r.status == "published" { "draft" } else { "published" }.to_string();
            let next = status.clone();
            return state.call("site_mod_release_update", vec![r.id.clone(), json!({ "status": status })], move |res| Message::ReleaseToggled(i, next.clone(), res));
        }
        Message::ReleaseToggled(i, status, r) => match r {
            Ok(_) => {
                if let Some(rel) = state.detail.releases.get_mut(i) {
                    rel.status = status;
                }
                cx.toast(t("manage.saved"));
            }
            Err(e) => problem(cx, e, "manage.save_failed"),
        },
        Message::DeleteRelease(i) => {
            let Some(r) = state.detail.releases.get(i) else { return Task::none() };
            cx.confirm(t("manage.delete_release"), t("manage.delete_release_confirm").replace("{tag}", &r.tag), t("manage.delete"), true, state.m(Message::ConfirmDeleteRelease(r.id.clone())));
        }
        Message::ConfirmDeleteRelease(id) => return state.call("site_mod_release_delete", vec![id], Message::ReleaseDeleted),
        Message::ReleaseDeleted(r) => match r {
            Ok(_) => {
                cx.toast(t("manage.deleted"));
                return state.load_detail();
            }
            Err(e) => problem(cx, e, "manage.delete_failed"),
        },
        Message::CollabName(v) => state.collab = v,
        Message::AddCollab => {
            let name = state.collab.trim().to_string();
            if name.is_empty() || state.collab_busy {
                return Task::none();
            }
            state.collab_busy = true;
            let mut args = state.target_args();
            args.push(json!(name));
            return state.call(state.kind.ep("site_mod_collaborator_add", "site_modpack_collaborator_add"), args, |r| Message::CollabDone(true, r));
        }
        Message::RemoveCollab(id) => {
            let mut args = state.target_args();
            args.push(id);
            return state.call(state.kind.ep("site_mod_collaborator_remove", "site_modpack_collaborator_remove"), args, |r| Message::CollabDone(false, r));
        }
        Message::CollabDone(added, r) => {
            if added {
                state.collab_busy = false;
            }
            match r {
                Ok(d) => {
                    state.apply(&d);
                    if added {
                        state.collab.clear();
                        cx.toast(t("manage.saved"));
                    }
                }
                Err(e) => problem(cx, e, "manage.save_failed"),
            }
        }
        Message::PickVariant(name) => {
            state.variant = name;
            state.sync_working();
        }
        Message::SetDefault => {
            let mut args = state.target_args();
            args.push(json!({ "default_variant": state.variant }));
            return state.call("site_modpack_update", args, |r| Message::VariantDone(false, r));
        }
        Message::EditVariant(mode) => {
            state.variant_edit = mode.map(|m| {
                let value = match m {
                    VariantMode::New => String::new(),
                    VariantMode::Rename => state.current_variant().map(|v| if v.label.is_empty() { v.name.clone() } else { v.label.clone() }).unwrap_or_default(),
                };
                (m, value)
            });
        }
        Message::VariantValue(v) => {
            if let Some((_, value)) = state.variant_edit.as_mut() {
                *value = v;
            }
        }
        Message::ConfirmVariant => {
            let Some((mode, value)) = &state.variant_edit else { return Task::none() };
            let value = value.trim().to_string();
            if value.is_empty() {
                return Task::none();
            }
            let mut args = state.target_args();
            let name = match mode {
                VariantMode::New => {
                    args.push(json!(value));
                    args.push(if state.variant.is_empty() { Value::Null } else { json!(state.variant) });
                    "site_modpack_variant_create"
                }
                VariantMode::Rename => {
                    args.push(json!(state.variant));
                    args.push(json!(value));
                    "site_modpack_variant_update"
                }
            };
            return state.call(name, args, |r| Message::VariantDone(true, r));
        }
        Message::DeleteVariant => {
            if state.detail.variants.len() <= 1 {
                return Task::none();
            }
            cx.confirm(t("manage.delete_variant"), t("manage.delete_variant_confirm").replace("{name}", &state.variant), t("manage.delete"), true, state.m(Message::ConfirmDeleteVariant));
        }
        Message::ConfirmDeleteVariant => {
            let mut args = state.target_args();
            args.push(json!(state.variant));
            return state.call("site_modpack_variant_delete", args, Message::VariantDeleted);
        }
        Message::VariantDeleted(r) => match r {
            Ok(d) => {
                state.variant.clear();
                state.apply(&d);
                cx.toast(t("manage.deleted"));
            }
            Err(e) => problem(cx, e, "manage.delete_failed"),
        },
        Message::VariantDone(close, r) => match r {
            Ok(d) => {
                if close {
                    state.variant_edit = None;
                }
                state.apply(&d);
                cx.toast(t("manage.saved"));
            }
            Err(e) => problem(cx, e, "manage.save_failed"),
        },
        Message::Move(i, up) => {
            let j = if up { i.checked_sub(1) } else { Some(i + 1) };
            if let Some(j) = j.filter(|j| *j < state.working.len()) {
                state.working.swap(i, j);
            }
        }
        Message::RemoveEntry(i) => {
            if i < state.working.len() {
                state.working.remove(i);
            }
        }
        Message::Lock(i, on) => {
            if let Some(e) = state.working.get_mut(i) {
                e.locked = on;
            }
        }
        Message::LockTag(i, v) => {
            if let Some(e) = state.working.get_mut(i) {
                e.locked_tag = v;
            }
        }
        Message::SaveEntries => {
            if state.saving_entries {
                return Task::none();
            }
            state.saving_entries = true;
            let mut args = state.target_args();
            args.push(json!(state.variant));
            args.push(entries_payload(&state.working));
            return state.call("site_modpack_set_entries", args, Message::EntriesSaved);
        }
        Message::EntriesSaved(r) => {
            state.saving_entries = false;
            match r {
                Ok(d) => {
                    state.apply(&d);
                    cx.toast(t("manage.mod_list_saved"));
                }
                Err(e) => problem(cx, e, "manage.save_failed"),
            }
        }
        Message::Query(v) => state.query = v,
        Message::Search => {
            if state.searching {
                return Task::none();
            }
            state.searching = true;
            return state.call("site_hub_search", vec![json!(state.query), json!(20)], Message::Searched);
        }
        Message::Searched(r) => {
            state.searching = false;
            match r {
                Ok(d) => {
                    state.hits = list(&d, "items")
                        .iter()
                        .map(|h| Hit { handle: s(h, "handle"), slug: s(h, "slug"), title: s(h, "title"), author: Some(s(h, "author")).filter(|a| !a.is_empty()).unwrap_or_else(|| s(h, "owner_username")) })
                        .collect()
                }
                Err(e) => problem(cx, e, "manage.load_failed"),
            }
        }
        Message::AddEntry(i) => {
            let Some(h) = state.hits.get(i).cloned() else { return Task::none() };
            if has_entry(&state.working, &h) {
                return Task::none();
            }
            state.working.push(Entry {
                custom: false,
                custom_sha: Value::Null,
                custom_filename: Value::Null,
                handle: h.handle,
                slug: h.slug,
                title: h.title,
                author: h.author,
                branch: "main".into(),
                version: String::new(),
                locked: false,
                locked_tag: String::new(),
                available: true,
            });
        }
    }
    Task::none()
}

fn has_entry(entries: &[Entry], h: &Hit) -> bool {
    entries.iter().any(|e| !e.custom && e.handle == h.handle && e.slug == h.slug)
}

// --- View ----------------------------------------------------------------------------

fn vis_picks() -> Vec<Pick> {
    ["draft", "unlisted", "public"].iter().map(|v| Pick::new(*v, t(&format!("manage.vis_{v}")))).collect()
}

fn vis_tone(v: &str) -> PillTone {
    match v {
        "public" => PillTone::Success,
        "unlisted" => PillTone::Warning,
        _ => PillTone::Neutral,
    }
}

fn thumb<'a>(url: &str, glyph: Icon, w: f32, h: f32) -> El<'a, Page> {
    let inner: El<'a, Page> = if url.is_empty() { container(icon(glyph, 24.0, MUTED)).center_x(w).center_y(h).into() } else { images::image_fit(&Src::Remote(url.to_string()), w, h, ContentFit::Cover) };
    container(inner).width(w).height(h).clip(true).style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() }).into()
}

pub fn view(state: &State) -> El<'_, Page> {
    if state.editing { editor(state) } else { list_view(state) }
}

fn list_view(state: &State) -> El<'_, Page> {
    let m = |msg| state.m(msg);
    let mods = state.kind == Hub::Mods;
    let head = row![
        column![heading(t(if mods { "manage.mods_title" } else { "manage.modpacks_title" })), label(t(if mods { "manage.mods_help" } else { "manage.modpacks_help" }))].spacing(S1).width(Length::Fill),
        button(Kind::Secondary, Some(Icon::RotateLeft), t("manage.refresh"), (!state.loading).then(|| m(Message::Load))),
        button(Kind::Primary, Some(Icon::Plus), t(if mods { "manage.new_mod" } else { "manage.new_modpack" }), Some(m(Message::ToggleCreate))),
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let mut col = column![head].spacing(S4);
    if state.create_open {
        let kind = state.kind;
        col = col.push(
            row![
                field(&t("manage.title_placeholder"), &state.create_title, Some(move |v| wrap(kind, Message::CreateTitle(v)))).on_submit(m(Message::Create)).width(Length::Fill),
                container(pick_select(vis_picks(), &state.create_vis, move |v| wrap(kind, Message::CreateVis(v)))).width(180),
                button(Kind::Primary, Some(Icon::Check), t("manage.create"), (!state.busy && !state.create_title.trim().is_empty()).then(|| m(Message::Create))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center),
        );
    }
    if state.loading {
        col = col.push(loading_state(t("manage.loading")));
    } else if !state.error.is_empty() {
        col = col.push(notice(Icon::Warning, state.error.clone(), DANGER_INK));
    } else if state.items.is_empty() {
        col = col.push(container(muted(t(if mods { "manage.no_mods" } else { "manage.no_modpacks" }))).padding(S4).center_x(Length::Fill));
    } else {
        for it in &state.items {
            let mut top = row![body(it.title.clone()), pill(t(&format!("manage.vis_{}", it.visibility)), vis_tone(&it.visibility))].spacing(S2).align_y(Alignment::Center);
            if it.collaborator {
                top = top.push(pill(t("manage.collaborator"), PillTone::Accent));
            }
            if it.releases_only {
                top = top.push(pill(t("manage.releases_only"), PillTone::Neutral));
            }
            let stats = if mods {
                format!("{}: {}  |  {}: {}", t("common.downloads"), it.downloads, t("mods_hub.stars"), it.stars)
            } else {
                format!("{}  |  {}  |  {}: {}", t("manage.mods_count").replace("{n}", &it.mods.to_string()), t("manage.variants_count").replace("{n}", &it.variants.to_string()), t("common.downloads"), it.downloads)
            };
            let summary = if it.summary.is_empty() { t("manage.no_summary") } else { it.summary.clone() };
            let acts = row![
                button(Kind::Primary, Some(Icon::Sliders), t("manage.manage"), Some(m(Message::Edit(it.handle.clone(), it.slug.clone(), it.title.clone())))),
                icon_button(Icon::External, t("manage.open_studio"), Some(m(Message::Studio(it.handle.clone(), it.slug.clone())))),
                small_icon(Icon::Trash, t("manage.delete"), m(Message::Delete(it.handle.clone(), it.slug.clone(), it.title.clone())), true),
            ]
            .spacing(S2)
            .align_y(Alignment::Center);
            let open = m(Message::Edit(it.handle.clone(), it.slug.clone(), it.title.clone()));
            let content = card(row![thumb(&it.banner, if mods { Icon::Cubes } else { Icon::List }, 96.0, 64.0), column![top, label(summary), label(stats)].spacing(S1).width(Length::Fill), acts].spacing(S4).align_y(Alignment::Center));
            col = col.push(iced::widget::mouse_area(content).on_press(open).interaction(iced::mouse::Interaction::Pointer));
        }
    }
    col.into()
}


fn editor(state: &State) -> El<'_, Page> {
    let m = |msg| state.m(msg);
    let kind = state.kind;
    let name = if state.detail.title.is_empty() { state.target.2.clone() } else { state.detail.title.clone() };
    let bar = row![
        button(Kind::Secondary, Some(Icon::RotateLeft), t("manage.back"), Some(m(Message::Back))),
        container(heading(name)).width(Length::Fill),
        button(Kind::Secondary, Some(Icon::External), t("manage.open_studio"), Some(m(Message::Studio(state.target.0.clone(), state.target.1.clone())))),
    ]
    .spacing(S3)
    .align_y(Alignment::Center);
    let mut col = column![bar].spacing(SURFACE_GAP);
    if state.detail_loading {
        return col.push(loading_state(t("manage.loading"))).into();
    }
    if !state.detail_error.is_empty() {
        return col.push(notice(Icon::Warning, state.detail_error.clone(), DANGER_INK)).into();
    }
    let f = &state.form;
    let details = column![
        heading(t("manage.sec_details")),
        labeled(t("manage.field_title"), field("", &f.title, Some(move |v| wrap(kind, Message::Title(v))))),
        labeled(t("manage.field_summary"), field("", &f.summary, Some(move |v| wrap(kind, Message::Summary(v))))),
        labeled(t("manage.field_description"), area(&f.description, t("manage.markdown_ok"), 5, false, move |a| wrap(kind, Message::Description(a)))),
        row![
            labeled(t("manage.field_tags"), field(&t("manage.tags_placeholder"), &f.tags, Some(move |v| wrap(kind, Message::Tags(v))))),
            labeled(t("manage.field_visibility"), pick_select(vis_picks(), &f.visibility, move |v| wrap(kind, Message::Visibility(v)))),
        ]
        .spacing(CONTROL_GAP),
        row![
            labeled(t("manage.field_discord"), field("https://discord.gg/...", &f.discord, Some(move |v| wrap(kind, Message::Discord(v))))),
            labeled(t("manage.field_website"), field("https://...", &f.website, Some(move |v| wrap(kind, Message::Website(v))))),
        ]
        .spacing(CONTROL_GAP),
        labeled(t("manage.field_donations"), area(&f.donations, t("manage.one_url_per_line"), 2, false, move |a| wrap(kind, Message::Donations(a)))),
        button(Kind::Primary, if state.saving { Some(Icon::RotateLeft) } else { None }, t("manage.save_details"), (!state.saving && !f.title.trim().is_empty()).then(|| m(Message::Save))),
    ]
    .spacing(S3);
    col = col.push(card(details));

    let banner: El<'_, Page> = if state.detail.banner.is_empty() { container(muted(t("manage.no_banner"))).center_x(320).center_y(120).into() } else { thumb(&state.detail.banner, Icon::Image, 320.0, 120.0) };
    col = col.push(card(column![heading(t("manage.sec_banner")), row![banner, button(Kind::Secondary, Some(Icon::Image), t("manage.upload_banner"), (!state.banner_busy).then(|| m(Message::Banner)))].spacing(S4).align_y(Alignment::Center)].spacing(S3)));

    col = col.push(card(if kind == Hub::Mods { releases(state) } else { variants(state) }));
    col.push(card(collaborators(state))).into()
}

fn releases(state: &State) -> El<'_, Page> {
    let m = |msg| state.m(msg);
    let kind = state.kind;
    let r = &state.rel;
    let branches: Vec<Pick> = state.detail.branches.iter().map(|b| Pick::new(b.clone(), b.clone())).collect();
    let statuses = vec![Pick::new("published", t("manage.status_published")), Pick::new("draft", t("manage.status_draft"))];
    let mut col = column![
        heading(t("manage.sec_releases")),
        row![
            labeled(t("manage.field_tag"), field(&t("manage.tag_placeholder"), &r.tag, Some(move |v| wrap(kind, Message::RelTag(v))))),
            labeled(t("manage.field_branch"), pick_select(branches, &r.branch, move |v| wrap(kind, Message::RelBranch(v)))),
            labeled(t("manage.field_status"), pick_select(statuses, &r.status, move |v| wrap(kind, Message::RelStatus(v)))),
        ]
        .spacing(CONTROL_GAP),
        labeled(t("manage.field_rel_title"), field("", &r.title, Some(move |v| wrap(kind, Message::RelTitle(v))))),
        labeled(t("manage.field_changelog"), area(&r.changelog, String::new(), 2, false, move |a| wrap(kind, Message::RelChangelog(a)))),
        button(Kind::Primary, Some(if state.rel_busy { Icon::RotateLeft } else { Icon::Send }), t("manage.upload_release"), (!state.rel_busy && !r.tag.trim().is_empty()).then(|| m(Message::Upload))),
        divider(),
    ]
    .spacing(S3);
    if state.detail.releases.is_empty() {
        col = col.push(muted(t("manage.no_releases")));
    }
    for (i, rel) in state.detail.releases.iter().enumerate() {
        let published = rel.status == "published";
        col = col.push(
            row![
                body(rel.tag.clone()),
                pill(t(&format!("manage.status_{}", rel.status)), if published { PillTone::Success } else { PillTone::Neutral }),
                label(format!("{}  |  {}: {}", rel.branch, t("common.downloads"), rel.downloads)).width(Length::Fill),
                small_icon(if published { Icon::Close } else { Icon::Check }, t(if published { "manage.unpublish" } else { "manage.publish" }), m(Message::ToggleRelease(i)), false),
                small_icon(Icon::Trash, t("manage.delete"), m(Message::DeleteRelease(i)), true),
            ]
            .spacing(S2)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

fn variants(state: &State) -> El<'_, Page> {
    let m = |msg| state.m(msg);
    let kind = state.kind;
    let d = &state.detail;
    let picks: Vec<Pick> = d.variants.iter().map(|v| Pick::new(v.name.clone(), format!("{}{}", if v.label.is_empty() { &v.name } else { &v.label }, if v.name == d.default_variant { " \u{2605}" } else { "" }))).collect();
    let bar = row![
        container(pick_select(picks, &state.variant, move |v| wrap(kind, Message::PickVariant(v)))).width(Length::Fill),
        icon_button(Icon::Star, t("manage.set_default"), (state.variant != d.default_variant).then(|| m(Message::SetDefault))),
        icon_button(Icon::Pen, t("manage.rename"), Some(m(Message::EditVariant(Some(VariantMode::Rename))))),
        icon_button(Icon::Plus, t("manage.new_variant"), Some(m(Message::EditVariant(Some(VariantMode::New))))),
        icon_button(Icon::Trash, t("manage.delete"), (d.variants.len() > 1).then(|| m(Message::DeleteVariant))),
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let mut col = column![heading(t("manage.sec_variants")), bar].spacing(S3);
    if let Some((mode, value)) = &state.variant_edit {
        let placeholder = t(if *mode == VariantMode::New { "manage.variant_name" } else { "manage.variant_label" });
        col = col.push(
            row![
                field(&placeholder, value, Some(move |v| wrap(kind, Message::VariantValue(v)))).on_submit(m(Message::ConfirmVariant)).width(Length::Fill),
                button(Kind::Primary, Some(Icon::Check), t("manage.save"), (!value.trim().is_empty()).then(|| m(Message::ConfirmVariant))),
                button(Kind::Secondary, None, t("common.cancel"), Some(m(Message::EditVariant(None)))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center),
        );
    }
    if state.working.is_empty() {
        col = col.push(muted(t("manage.empty_variant")));
    }
    let last = state.working.len().saturating_sub(1);
    for (i, e) in state.working.iter().enumerate() {
        let name = if e.title.is_empty() { format!("{}/{}", e.handle, e.slug) } else { e.title.clone() };
        let mut main = row![body(name).color(if e.available { INK } else { MUTED })].spacing(S2).align_y(Alignment::Center);
        if e.custom {
            main = main.push(pill(t("manage.uploaded"), PillTone::Neutral));
        }
        if !e.available {
            main = main.push(pill(t("manage.unavailable"), PillTone::Warning));
        }
        if !e.custom {
            main = main.push(label(e.author.clone()));
        }
        let mut r = row![container(main).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
        if !e.custom {
            r = r.push(checkbox(t("manage.lock"), e.locked, move |on| wrap(kind, Message::Lock(i, on))));
            if e.locked {
                let placeholder = if e.version.is_empty() { t("manage.tag_placeholder") } else { e.version.clone() };
                r = r.push(container(field(&placeholder, &e.locked_tag, Some(move |v| wrap(kind, Message::LockTag(i, v))))).width(140));
            }
        }
        r = r
            .push(button(Kind::Ghost, None, t("manage.move_up"), (i > 0).then(|| m(Message::Move(i, true)))))
            .push(button(Kind::Ghost, None, t("manage.move_down"), (i < last).then(|| m(Message::Move(i, false)))))
            .push(small_icon(Icon::Close, t("manage.remove"), m(Message::RemoveEntry(i)), true));
        col = col.push(container(r).padding([4, 8]).style(|_| container::Style { background: Some(Background::Color(PAGE)), border: border(HAIRLINE, RADIUS_CONTROL), ..Default::default() }));
    }
    col = col.push(button(Kind::Primary, if state.saving_entries { Some(Icon::RotateLeft) } else { None }, t("manage.save_mod_list"), (!state.saving_entries).then(|| m(Message::SaveEntries))));
    col = col.push(divider()).push(heading(t("manage.add_mod"))).push(
        row![
            field(&t("mods_hub.search_placeholder"), &state.query, Some(move |v| wrap(kind, Message::Query(v)))).on_submit(m(Message::Search)).width(Length::Fill),
            button(Kind::Secondary, Some(Icon::Search), t("manage.search"), (!state.searching).then(|| m(Message::Search))),
        ]
        .spacing(S2)
        .align_y(Alignment::Center),
    );
    for (i, h) in state.hits.iter().enumerate() {
        col = col.push(row![body(h.title.clone()), label(h.author.clone()).width(Length::Fill), icon_button(Icon::Plus, t("manage.add"), (!has_entry(&state.working, h)).then(|| m(Message::AddEntry(i))))].spacing(S2).align_y(Alignment::Center));
    }
    col.into()
}

fn collaborators(state: &State) -> El<'_, Page> {
    let m = |msg| state.m(msg);
    let kind = state.kind;
    let d = &state.detail;
    let mut col = column![heading(t("manage.sec_collaborators"))].spacing(S3);
    if d.collaborators.is_empty() {
        col = col.push(muted(t("manage.no_collaborators")));
    }
    for c in &d.collaborators {
        let mut r = row![icon(Icon::User, 14.0, MUTED), body(c.username.clone()).width(Length::Fill)].spacing(S2).align_y(Alignment::Center);
        if d.primary_owner {
            r = r.push(small_icon(Icon::Close, t("manage.remove"), m(Message::RemoveCollab(c.id.clone())), true));
        }
        col = col.push(r);
    }
    if d.primary_owner {
        col = col.push(
            row![
                field(&t("manage.collab_username"), &state.collab, Some(move |v| wrap(kind, Message::CollabName(v)))).on_submit(m(Message::AddCollab)).width(Length::Fill),
                button(Kind::Secondary, Some(Icon::Plus), t("manage.add"), (!state.collab_busy && !state.collab.trim().is_empty()).then(|| m(Message::AddCollab))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center),
        );
    }
    col.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_payload_matches_the_web() {
        let mut e = entry(&json!({"handle": "h", "slug": "s", "title": "T", "version_locked": true, "locked_tag": ""}));
        let p = entries_payload(std::slice::from_ref(&e));
        assert_eq!(p[0], json!({"handle": "h", "slug": "s", "branch": "main", "version_locked": true, "locked_tag": null}));
        e.locked_tag = "v1".into();
        e.locked = false;
        assert_eq!(entries_payload(&[e])[0]["locked_tag"], Value::Null);
        let c = entry(&json!({"custom": true, "custom_sha": "abc", "custom_filename": "f.tmod", "title": "C"}));
        assert_eq!(entries_payload(&[c])[0], json!({"custom_sha": "abc", "custom_filename": "f.tmod", "title": "C", "author": ""}));
        assert_eq!(banner_of(&json!({"preview_sha": "p"})), format!("{IMAGE_BASE}p"));
    }
}
