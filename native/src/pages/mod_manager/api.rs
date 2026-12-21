//! Mod Manager's endpoints: one typed function per core command, built on `crate::core`.

use std::collections::HashMap;

use base64::Engine;
use iced::widget::image::Handle;
use iced::Task;
use serde_json::{json, Value};

use crate::core::{b, blocking, call, s};

/// A failed answer, keeping the code and data some views need.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Problem {
    pub error: String,
    pub code: String,
    pub data: Value,
}

impl From<String> for Problem {
    fn from(error: String) -> Self {
        Problem { error, ..Default::default() }
    }
}

/// `{success, code, data, error}` (or a bare `{success, error}`) into data or a problem.
fn reply(v: Value) -> Result<Value, Problem> {
    let code = s(&v, "code");
    if v.get("success") == Some(&Value::Bool(false)) {
        let error = s(&v, "error");
        let error = if error.is_empty() { "The backend reported a failure without a message.".to_string() } else { error };
        return Err(Problem { error, code, data: v.get("data").cloned().unwrap_or(Value::Null) });
    }
    if v.get("success") != Some(&Value::Bool(true)) {
        return Err(Problem { error: "The backend's answer had no success flag.".into(), code, data: Value::Null });
    }
    Ok(v.get("data").cloned().filter(|d| !d.is_null()).unwrap_or(v))
}

fn ask<T: Send + 'static>(name: &'static str, args: Vec<Value>, parse: fn(Value) -> Result<T, String>) -> Task<Result<T, String>> {
    call(name, args).map(move |r| r.and_then(|v| reply(v).map_err(|p| p.error)).and_then(parse))
}

fn ask_coded<T: Send + 'static>(name: &'static str, args: Vec<Value>, parse: fn(Value) -> Result<T, String>) -> Task<Result<T, Problem>> {
    call(name, args).map(move |r| r.map_err(Problem::from).and_then(reply).and_then(|v| parse(v).map_err(Problem::from)))
}

fn unit(_: Value) -> Result<(), String> {
    Ok(())
}

fn need_str(v: &Value, key: &str, what: &str) -> Result<String, String> {
    match v.get(key) {
        Some(Value::String(x)) => Ok(x.clone()),
        Some(Value::Number(n)) => Ok(n.to_string()),
        _ => Err(format!("{what} had no '{key}'.")),
    }
}

fn list<'a>(v: &'a Value, key: &str, what: &str) -> Result<&'a Vec<Value>, String> {
    v.get(key).and_then(Value::as_array).ok_or_else(|| format!("{what} had no '{key}' list."))
}

fn num(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(x)) => x.trim().parse().unwrap_or(0.0),
        Some(Value::Bool(true)) => 1.0,
        _ => 0.0,
    }
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).collect()).unwrap_or_default()
}

fn opt_str(v: &Value, key: &str) -> Option<String> {
    Some(s(v, key)).filter(|x| !x.is_empty())
}

// --- Installs ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Game {
    pub name: String,
    pub path: String,
    pub is_steam: bool,
}

pub fn detected_games() -> Task<Result<Vec<Game>, String>> {
    ask("get_detected_game_paths", vec![], |d| {
        list(&d, "paths", "The detected installs")?
            .iter()
            .map(|g| Ok(Game { name: need_str(g, "name", "A detected install")?, path: need_str(g, "path", "A detected install")?, is_steam: b(g, "is_steam") }))
            .collect()
    })
}

pub fn open_folder(path: String) -> Task<Result<(), String>> {
    ask("open_path_in_explorer", vec![json!(path)], unit)
}

pub fn watch_install(path: String) -> Task<Result<(), String>> {
    ask("set_watched_install", vec![json!(path)], unit)
}

// --- My Mods -----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub name: String,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Note {
    pub version: String,
    pub title: String,
    pub date: String,
    pub notes: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Notes {
    pub entries: Vec<Note>,
    pub total: usize,
}

fn notes(v: &Value) -> Option<Notes> {
    let entries: Vec<Note> = v
        .get("entries")?
        .as_array()?
        .iter()
        .map(|e| Note { version: s(e, "version"), title: s(e, "title"), date: s(e, "date"), notes: s(e, "notes") })
        .collect();
    let total = v.get("total").and_then(Value::as_u64).map(|t| t as usize).unwrap_or(entries.len());
    Some(Notes { entries, total })
}

#[derive(Debug, Clone, PartialEq)]
pub struct HubLink {
    pub r: String,
    pub handle: Option<String>,
    pub branch: Option<String>,
    pub page_url: Option<String>,
}

/// One installed mod: the scan's fields plus what enrichment and running actions add.
#[derive(Debug, Clone)]
pub struct InstalledMod {
    pub name: String,
    pub author: String,
    pub author_id: String,
    pub version: String,
    pub enabled: bool,
    pub disabled_by_trove: bool,
    pub path: String,
    pub workshop: bool,
    pub locked: bool,
    pub has_conflicts: bool,
    pub conflicts_with: Vec<Conflict>,
    pub thumb: Option<Handle>,
    pub image: Option<std::sync::Arc<String>>,
    pub has_update: bool,
    pub notes: Option<Notes>,
    pub ts_url: Option<String>,
    pub hub: Option<HubLink>,
    pub beta: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Installed {
    pub mods: Vec<InstalledMod>,
    pub read_only_configs: Vec<String>,
    pub unreadable: Vec<String>,
}

const THUMB_EDGE: u32 = 480;

fn decode_b64(data: &str) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD.decode(data.trim()).map_err(|e| e.to_string())
}

/// Decodes a base64 preview and scales it down to `edge`.
pub fn decode_preview(data: &str, edge: u32) -> Result<Handle, String> {
    let raw = decode_b64(data)?;
    let img = image::load_from_memory(&raw).map_err(|e| e.to_string())?;
    let img = if img.width() > edge || img.height() > edge { img.thumbnail(edge, edge) } else { img };
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(Handle::from_rgba(w, h, rgba.into_raw()))
}

pub fn full_preview(data: std::sync::Arc<String>) -> Task<Result<Handle, String>> {
    blocking("mod-preview", move || decode_preview(&data, 1024)).map(|r| r.and_then(|x| x))
}

fn installed_mod(m: &Value, thumbs: bool) -> Result<InstalledMod, String> {
    let what = "An installed mod";
    let status = need_str(m, "status", what)?;
    let image = opt_str(m, "image").map(std::sync::Arc::new);
    let thumb = match (&image, thumbs) {
        (Some(data), true) => decode_preview(data, THUMB_EDGE).ok(),
        _ => None,
    };
    let conflicts_with = m
        .get("conflicts_with")
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|c| Conflict { name: s(c, "name"), enabled: b(c, "enabled") }).collect())
        .unwrap_or_default();
    Ok(InstalledMod {
        name: need_str(m, "name", what)?,
        author: need_str(m, "author", what)?,
        author_id: s(m, "author_id"),
        version: s(m, "version"),
        enabled: status == "enabled",
        disabled_by_trove: b(m, "disabled_by_trove"),
        path: need_str(m, "path", what)?,
        workshop: b(m, "workshop"),
        locked: b(m, "locked"),
        has_conflicts: b(m, "has_conflicts"),
        conflicts_with,
        thumb,
        image,
        has_update: false,
        notes: None,
        ts_url: None,
        hub: None,
        beta: false,
    })
}

/// Scans the install, then reads the list core cached and decodes the previews, all off the UI thread.
pub fn installed_mods(game: String, auto_fix: bool, thumbs: bool) -> Task<Result<Installed, String>> {
    blocking("installed-mods", move || -> Result<Installed, String> {
        let v = btt_core::call("get_installed_mods", vec![json!(game), json!(auto_fix), json!(true)]).ok_or("No backend function named 'get_installed_mods'")??;
        let d = reply(v).map_err(|p| p.error)?;
        let path = need_str(&d, "cached_file", "The installed mods answer")?;
        let resp = btt_core::routes::handle(&btt_core::routes::Request { method: "GET".into(), path, ..Default::default() });
        if resp.status != 200 {
            return Err(format!("The installed mods list answered {}.", resp.status));
        }
        let data: Value = serde_json::from_slice(&resp.body).map_err(|e| e.to_string())?;
        let mods = list(&data, "mods", "The installed mods list")?.iter().map(|m| installed_mod(m, thumbs)).collect::<Result<Vec<_>, _>>()?;
        let unreadable = d.get("unreadable").and_then(Value::as_array).map(|a| a.iter().map(|u| s(u, "file")).collect()).unwrap_or_default();
        Ok(Installed { mods, read_only_configs: strings(&d, "read_only_configs"), unreadable })
    })
    .map(|r| r.and_then(|x| x))
}

#[derive(Debug, Clone)]
pub struct HubState {
    pub link: HubLink,
    pub beta: bool,
    pub has_update: bool,
    pub notes: Option<Notes>,
}

pub fn hub_states(game: String, force: bool) -> Task<Result<HashMap<String, HubState>, String>> {
    ask("get_mods_hub_install_states", vec![json!(game), json!(force)], |d| {
        let states = d.get("states").and_then(Value::as_object).ok_or("The Mods Hub states had no 'states'.")?;
        Ok(states
            .iter()
            .map(|(path, st)| {
                let link = HubLink { r: s(st, "ref"), handle: opt_str(st, "handle"), branch: opt_str(st, "branch"), page_url: opt_str(st, "page_url") };
                (path.clone(), HubState { link, beta: b(st, "is_beta"), has_update: b(st, "has_update"), notes: st.get("changes").and_then(notes) })
            })
            .collect())
    })
}

pub fn mod_urls(game: String) -> Task<Result<HashMap<String, String>, String>> {
    ask("get_mod_urls", vec![json!(game)], |d| {
        let urls = d.get("urls").and_then(Value::as_object).ok_or("The mod links had no 'urls'.")?;
        Ok(urls.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())).filter(|(_, v)| !v.is_empty()).collect())
    })
}

#[derive(Debug, Clone, Default)]
pub struct Updates {
    pub updates: HashMap<String, bool>,
    pub changes: HashMap<String, Notes>,
}

pub fn mod_updates(game: String, force: bool) -> Task<Result<Updates, String>> {
    ask("check_mod_updates", vec![json!(game), json!(force)], |d| {
        let updates = d.get("updates").and_then(Value::as_object).ok_or("The update check had no 'updates'.")?;
        let changes = d.get("changes").and_then(Value::as_object).cloned().unwrap_or_default();
        Ok(Updates {
            updates: updates.iter().map(|(k, v)| (k.clone(), v.as_bool().unwrap_or(false))).collect(),
            changes: changes.iter().filter_map(|(k, v)| notes(v).map(|n| (k.clone(), n))).collect(),
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toggled {
    pub enabled: bool,
    pub disabled_by_trove: bool,
    pub new_path: Option<String>,
}

fn toggled(d: Value) -> Result<Toggled, String> {
    let status = need_str(&d, "status", "The toggle answer")?;
    Ok(Toggled { enabled: status == "enabled", disabled_by_trove: b(&d, "disabled_by_trove"), new_path: opt_str(&d, "new_path") })
}

pub fn toggle_mod(game: String, path: String) -> Task<Result<Toggled, String>> {
    ask("toggle_mod", vec![json!(game), json!(path)], toggled)
}

pub fn reenable_mod(game: String, path: String) -> Task<Result<Toggled, String>> {
    ask("reenable_mod", vec![json!(game), json!(path)], toggled)
}

#[derive(Debug, Clone, Default)]
pub struct Bulk {
    pub moved: Vec<(String, String)>,
    pub failed: Vec<String>,
}

pub fn set_mods_enabled(game: String, paths: Vec<String>, on: bool) -> Task<Result<Bulk, String>> {
    ask("set_mods_enabled", vec![json!(game), json!(paths), json!(on)], |d| {
        let moved = d.get("paths").and_then(Value::as_object).map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or_default().to_string())).collect()).unwrap_or_default();
        let failed = d.get("failed").and_then(Value::as_array).map(|a| a.iter().map(|f| s(f, "path")).collect()).unwrap_or_default();
        Ok(Bulk { moved, failed })
    })
}

pub fn set_lock(game: String, path: String, locked: bool) -> Task<Result<(), String>> {
    ask("set_mod_update_lock", vec![json!(game), json!(path), json!(locked)], unit)
}

/// The undo token, when core kept the file in its trash.
fn undo_token(d: Value) -> Result<Option<String>, String> {
    Ok(opt_str(&d, "undo_token"))
}

pub fn delete_mod(game: String, path: String) -> Task<Result<Option<String>, String>> {
    ask("delete_mod", vec![json!(game), json!(path)], undo_token)
}

pub fn undo_delete(tokens: Vec<String>) -> Task<Result<usize, String>> {
    blocking("undo-delete", move || {
        tokens
            .iter()
            .filter(|t| btt_core::call("undo_delete_mod", vec![json!(t)]).and_then(Result::ok).map(|v| reply(v).is_err()).unwrap_or(true))
            .count()
    })
}

pub fn unsubscribe(game: String, path: String) -> Task<Result<(), Problem>> {
    ask_coded("unsubscribe_workshop_mod", vec![json!(game), json!(path)], unit)
}

pub fn perform_update(game: String, path: String) -> Task<Result<(), String>> {
    ask("perform_mod_update", vec![json!(game), json!(path)], unit)
}

pub fn install_hub_sync(game: String, r: String, branch: Option<String>) -> Task<Result<(), String>> {
    ask("install_mods_hub_mod_sync", vec![json!(game), json!(r), json!(branch)], unit)
}

pub fn fix_names(game: String) -> Task<Result<i64, String>> {
    ask("fix_mod_names", vec![json!(game)], |d| Ok(num(&d, "fixed_count") as i64))
}

pub fn clear_mod_manager_cache() -> Task<Result<(), String>> {
    ask("clear_mod_manager_cache", vec![], unit)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PackInstall {
    pub installed: i64,
    pub quarantined: usize,
}

fn pack_install(d: &Value) -> PackInstall {
    PackInstall { installed: num(d, "installed") as i64, quarantined: d.get("quarantined").and_then(Value::as_array).map(Vec::len).unwrap_or(0) }
}

/// `None` when the file dialog was closed.
pub fn import_tpack(game: String) -> Task<Result<Option<PackInstall>, String>> {
    ask("import_tpack_file", vec![json!(game)], |d| Ok(if b(&d, "cancelled") { None } else { Some(pack_install(&d)) }))
}

// --- Profiles ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub mod_count: i64,
}

pub fn profiles() -> Task<Result<Vec<Profile>, String>> {
    ask("list_profiles", vec![], |d| {
        list(&d, "profiles", "The profiles")?
            .iter()
            .map(|p| Ok(Profile { id: need_str(p, "id", "A profile")?, name: s(p, "display_name"), mod_count: num(p, "mod_count") as i64 }))
            .collect()
    })
}

/// `(checked, number of outdated mods)`.
pub fn check_profile(id: String) -> Task<Result<(bool, usize), String>> {
    ask("check_profile_updates", vec![json!(id)], |d| Ok((b(&d, "checked"), d.get("updates").and_then(Value::as_array).map(Vec::len).unwrap_or(0))))
}

fn now_ms() -> Value {
    json!(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0))
}

pub fn update_profile(id: String) -> Task<Result<(), String>> {
    ask("update_profile_file", vec![json!(id), now_ms()], unit)
}

/// `(installed, disabled)`.
pub fn apply_profile(game: String, id: String) -> Task<Result<(i64, i64), String>> {
    ask("apply_profile", vec![json!(game), json!(id)], |d| Ok((num(&d, "installed") as i64, num(&d, "disabled") as i64)))
}

pub fn rename_profile(id: String, name: String) -> Task<Result<(), String>> {
    ask("rename_profile", vec![json!(id), json!(name), now_ms()], unit)
}

pub fn delete_profile(id: String) -> Task<Result<(), String>> {
    ask("delete_profile", vec![json!(id)], unit)
}

pub fn save_pack_as_profile(handle: Value, slug: Value, variant: Value, name: String) -> Task<Result<(), String>> {
    ask("save_modpack_as_profile", vec![handle, slug, variant, json!(name), now_ms()], unit)
}

// --- Share codes -------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Share {
    pub code: String,
    pub count: usize,
    pub unshareable: Vec<String>,
    pub error: Option<String>,
}

pub fn create_share_code(game: String) -> Task<Result<Share, String>> {
    call("create_mod_share_code", vec![json!(game)]).map(|r| {
        r.map(|v| match reply(v) {
            Ok(d) => Share { code: s(&d, "code"), count: d.get("mods").and_then(Value::as_array).map(Vec::len).unwrap_or(0), unshareable: strings(&d, "unshareable"), error: None },
            Err(p) => Share { unshareable: strings(&p.data, "unshareable"), error: Some(p.error), ..Default::default() },
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShareEntry {
    pub source: String,
    pub id: Value,
    pub branch: Value,
    pub name: String,
    pub author: String,
    pub available: bool,
    pub installed: bool,
    pub selected: bool,
}

pub fn read_share_code(game: String, text: String) -> Task<Result<Vec<ShareEntry>, String>> {
    ask("read_mod_share_code", vec![json!(game), json!(text)], |d| {
        Ok(list(&d, "entries", "The share code")?
            .iter()
            .map(|e| {
                let (available, installed) = (b(e, "available"), b(e, "installed"));
                ShareEntry {
                    source: s(e, "source"),
                    id: e.get("id").cloned().unwrap_or(Value::Null),
                    branch: e.get("branch").cloned().unwrap_or(Value::Null),
                    name: s(e, "name"),
                    author: s(e, "author"),
                    available,
                    installed,
                    selected: available && !installed,
                }
            })
            .collect())
    })
}

pub fn install_shared(game: String, e: &ShareEntry) -> Task<Result<(), String>> {
    ask("install_shared_mod", vec![json!(game), json!({ "source": e.source, "id": e.id, "branch": e.branch })], unit)
}

// --- Mods Hub ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub branch: String,
    pub tag: String,
    pub title: String,
    pub format: String,
    pub size: f64,
}

pub fn hub_variants(r: String) -> Task<Result<Vec<Variant>, String>> {
    ask("get_mods_hub_variants", vec![json!(r)], |d| {
        Ok(list(&d, "variants", "The variants")?
            .iter()
            .map(|v| Variant { branch: s(v, "branch"), tag: s(v, "tag"), title: s(v, "title"), format: s(v, "format"), size: num(v, "size") })
            .collect())
    })
}

/// A browse card from the Mods Hub, Modpacks or Trovesaurus.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub key: String,
    pub id: Value,
    pub handle: Value,
    pub slug: Value,
    pub name: String,
    pub author: String,
    pub author_id: String,
    pub image: String,
    pub page_url: String,
    pub tags: Vec<String>,
    pub beta: bool,
    pub downloads: f64,
    pub stars: f64,
    pub mod_count: f64,
    pub variant_count: f64,
    pub default_variant: Value,
    pub installed: bool,
    pub needs_update: bool,
    pub installed_branch: Option<String>,
    pub installing: bool,
    pub deleting: bool,
}

fn card(m: &Value, key: &str, stars: &str) -> Result<Card, String> {
    let get = |k: &str| m.get(k).cloned().unwrap_or(Value::Null);
    let tags = match m.get("tags") {
        Some(Value::Array(a)) => a.iter().map(|t| t.as_str().map(str::to_string).unwrap_or_else(|| s(t, "name"))).filter(|t| !t.is_empty()).collect(),
        _ => Vec::new(),
    };
    Ok(Card {
        key: need_str(m, key, "A listed mod")?,
        id: get("id"),
        handle: get("handle"),
        slug: get("slug"),
        name: need_str(m, "name", "A listed mod")?,
        author: s(m, "author"),
        author_id: s(m, "author_id"),
        image: s(m, "image"),
        page_url: s(m, "page_url"),
        tags,
        beta: b(m, "is_beta"),
        downloads: num(m, "downloads"),
        stars: num(m, stars),
        mod_count: num(m, "mod_count"),
        variant_count: num(m, "variant_count"),
        default_variant: get("default_variant"),
        installed: b(m, "is_installed"),
        needs_update: b(m, "needs_update"),
        installed_branch: opt_str(m, "installed_branch"),
        installing: false,
        deleting: false,
    })
}

/// A listing core pushed back: `receive_mods_hub_mods`, `receive_modpacks`, `receive_trovesaurus_mods`.
#[derive(Debug, Clone)]
pub struct Listing {
    pub token: Value,
    pub result: Result<(Vec<Card>, i64, i64), String>,
}

pub fn listing(v: &Value, items: &str, key: &str, stars: &str) -> Listing {
    let token = v.get("request_token").cloned().unwrap_or(Value::Null);
    let result = if b(v, "success") {
        list(v, items, "The listing").and_then(|a| a.iter().map(|m| card(m, key, stars)).collect::<Result<Vec<_>, _>>()).map(|cards| (cards, num(v, "page").max(1.0) as i64, num(v, "max_pages").max(1.0) as i64))
    } else {
        let e = s(v, "error");
        Err(if e.is_empty() { crate::i18n::t("common.unknown_error_occurred") } else { e })
    };
    Listing { token, result }
}

/// An install core pushed back, keyed by the mod's ref or id.
#[derive(Debug, Clone)]
pub struct InstallResult {
    pub key: String,
    pub branch: Option<String>,
    pub result: Result<(), String>,
}

pub fn install_result(v: &Value, key: &str) -> InstallResult {
    let result = if b(v, "success") {
        Ok(())
    } else {
        let e = s(v, "error");
        Err(if e.is_empty() { crate::i18n::t("common.unknown_error_occurred") } else { e })
    };
    InstallResult { key: s(v, key).trim().to_string(), branch: opt_str(v, "branch"), result }
}

pub fn hub_mods(page: i64, query: String, tag: String, sort: String, game: String, token: u64, force: bool) -> Task<Result<(), String>> {
    call("get_mods_hub_mods", vec![json!(page), json!(query), json!(tag), json!(sort), json!(game), json!(token), json!(force)]).map(|r| r.map(|_| ()))
}

pub fn install_hub(game: String, r: String, branch: Option<String>) -> Task<Result<(), String>> {
    call("install_mods_hub_mod", vec![json!(game), json!(r), json!(branch)]).map(|r| r.map(|_| ()))
}

pub fn delete_hub_installed(game: String, r: String) -> Task<Result<Option<String>, String>> {
    ask("delete_mods_hub_installed_mod", vec![json!(game), json!(r)], undo_token)
}

pub fn hub_categories() -> Task<Result<Vec<String>, String>> {
    ask("get_mods_hub_categories", vec![], |d| {
        Ok(d.get("categories").and_then(Value::as_array).map(|a| a.iter().map(|c| c.as_str().map(str::to_string).unwrap_or_else(|| s(c, "name"))).filter(|c| !c.is_empty()).collect()).unwrap_or_default())
    })
}

pub fn clear_hub_cache() -> Task<Result<(), String>> {
    ask("clear_mods_hub_cache", vec![], unit)
}

// --- Modpacks ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct PackVariant {
    pub name: Value,
    pub label: String,
    pub mod_count: i64,
    pub available_count: i64,
}

pub fn modpacks(page: i64, query: String, sort: String, token: u64) -> Task<Result<(), String>> {
    call("get_modpacks", vec![json!(page), json!(query), json!(sort), json!(token)]).map(|r| r.map(|_| ()))
}

pub fn pack_variants(handle: Value, slug: Value) -> Task<Result<Vec<PackVariant>, String>> {
    ask("get_modpack_variants", vec![handle, slug], |d| {
        Ok(list(&d, "variants", "The modpack variants")?
            .iter()
            .map(|v| PackVariant { name: v.get("name").cloned().unwrap_or(Value::Null), label: s(v, "label"), mod_count: num(v, "mod_count") as i64, available_count: num(v, "available_count") as i64 })
            .collect())
    })
}

pub fn install_modpack(game: String, handle: Value, slug: Value, variant: Value) -> Task<Result<PackInstall, String>> {
    ask("install_modpack", vec![json!(game), handle, slug, variant], |d| Ok(pack_install(&d)))
}

// --- Trovesaurus -------------------------------------------------------------------------

pub fn trovesaurus_mods(page: i64, query: String, category: String, sort: String, game: String, token: u64, force: bool) -> Task<Result<(), String>> {
    call("get_trovesaurus_mods", vec![json!(page), json!(query), json!(category), json!(sort), json!(game), json!(token), json!(force)]).map(|r| r.map(|_| ()))
}

pub fn install_trovesaurus(game: String, id: Value) -> Task<Result<(), String>> {
    call("install_trovesaurus_mod", vec![json!(game), id]).map(|r| r.map(|_| ()))
}

pub fn delete_trovesaurus_installed(game: String, id: Value) -> Task<Result<Option<String>, String>> {
    ask("delete_trovesaurus_installed_mod", vec![json!(game), id], undo_token)
}

pub fn clear_trovesaurus_cache() -> Task<Result<(), String>> {
    ask("clear_trovesaurus_cache", vec![], unit)
}

// --- Steam Workshop ----------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct WorkshopItem {
    pub id: String,
    pub title: String,
    pub creator: String,
    pub creator_name: String,
    pub preview_url: String,
    pub subscriptions: f64,
    pub favorites: f64,
    pub created: f64,
    pub updated: f64,
    pub installed: bool,
    pub subscribing: bool,
}

pub fn workshop_catalog(game: String, force: bool) -> Task<Result<Vec<WorkshopItem>, String>> {
    ask("get_steam_workshop_catalog", vec![json!(game), json!(force)], |d| {
        list(&d, "items", "The Steam Workshop list")?
            .iter()
            .map(|i| {
                Ok(WorkshopItem {
                    id: need_str(i, "published_file_id", "A Workshop item")?,
                    title: s(i, "title"),
                    creator: s(i, "creator"),
                    creator_name: s(i, "creator_name"),
                    preview_url: s(i, "preview_url"),
                    subscriptions: num(i, "subscriptions"),
                    favorites: num(i, "favorites"),
                    created: num(i, "created"),
                    updated: num(i, "updated"),
                    installed: b(i, "installed"),
                    subscribing: false,
                })
            })
            .collect()
    })
}

pub fn subscribe(id: String) -> Task<Result<(), Problem>> {
    ask_coded("subscribe_workshop_item", vec![json!(id)], unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_keep_code_and_data() {
        let p = reply(json!({"success": false, "code": "STEAM_UNAVAILABLE", "error": "no", "data": {"unshareable": ["A"]}})).unwrap_err();
        assert_eq!((p.code.as_str(), p.error.as_str()), ("STEAM_UNAVAILABLE", "no"));
        assert_eq!(strings(&p.data, "unshareable"), vec!["A".to_string()]);
        assert_eq!(reply(json!({"success": true, "data": {"x": 1}})).unwrap(), json!({"x": 1}));
        assert!(reply(json!({"x": 1})).is_err());
    }

    #[test]
    fn listings_decode_and_flag_problems() {
        let v = json!({"success": true, "page": 2, "max_pages": 5, "request_token": 7, "mods": [{"ref": "a/b", "name": "B", "author": "A", "downloads": 3, "stars": "4", "tags": ["x"], "is_installed": true}]});
        let l = listing(&v, "mods", "ref", "stars");
        let (cards, page, max) = l.result.unwrap();
        assert_eq!((page, max, cards[0].stars, cards[0].installed), (2, 5, 4.0, true));
        assert_eq!(l.token, json!(7));
        let bad = listing(&json!({"success": true, "mods": [{"name": "no ref"}]}), "mods", "ref", "stars");
        assert!(bad.result.is_err());
    }
}
