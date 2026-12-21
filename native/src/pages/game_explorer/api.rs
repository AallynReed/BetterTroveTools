//! Game Explorer's endpoints: core/src/file_manager, one typed function per command.

use std::sync::Arc;
use std::time::Instant;

use iced::Task;
use serde_json::{json, Value};

use super::tree::{Bits, Tree};
use crate::core::{blocking, call, envelope, s, typed};

#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub name: String,
    pub path: String,
}

/// A long operation either finishes or was cancelled through `cancel_file_manager_operation`.
#[derive(Debug, Clone, PartialEq)]
pub enum Done<T> {
    Finished(T),
    Cancelled,
}

/// The cancel flag rides on a failed envelope, so it is read before `envelope` turns that into an error.
pub(super) fn finished(v: Value) -> Result<Done<Value>, String> {
    let flag = |o: Option<&Value>| o.and_then(|d| d.get("cancelled")).and_then(Value::as_bool) == Some(true);
    if flag(Some(&v)) || flag(v.get("data")) {
        return Ok(Done::Cancelled);
    }
    envelope(v).map(Done::Finished)
}

fn installs(v: Value) -> Result<Vec<Install>, String> {
    let failed = v.get("success") == Some(&Value::Bool(false));
    let data = envelope(v.clone()).unwrap_or(Value::Null);
    let list = match data.get("paths").or_else(|| v.get("paths")) {
        Some(Value::Array(list)) => list.clone(),
        _ if failed => return Err(s(&v, "error")),
        _ => return Err("get_detected_game_paths returned no paths list".into()),
    };
    list.iter()
        .map(|g| match g.get("path").and_then(Value::as_str) {
            Some(path) => Ok(Install { name: s(g, "name"), path: path.to_string() }),
            None => Err("a detected game had no path".to_string()),
        })
        .collect()
}

pub fn detected_game_paths() -> Task<Result<Vec<Install>, String>> {
    typed("get_detected_game_paths", vec![], installs)
}

pub fn open_path_in_explorer(path: String) -> Task<Result<(), String>> {
    typed("open_path_in_explorer", vec![json!(path)], |v| envelope(v).map(|_| ()))
}

pub fn cancel(operation: &'static str) -> Task<Result<(), String>> {
    typed("cancel_file_manager_operation", vec![json!(operation)], |v| envelope(v).map(|_| ()))
}

/// A parsed tree and what it cost, for the load log.
#[derive(Debug, Clone)]
pub struct LoadedTree {
    pub tree: Arc<Tree>,
    pub from_cache: bool,
    pub bytes: usize,
    pub read_ms: u128,
    pub parse_ms: u128,
}

fn cache_name(data: &Value) -> Result<String, String> {
    let file = data.get("cached_file").and_then(Value::as_str).ok_or("load_entire_game_tree returned no cached_file")?;
    file.strip_prefix("/api/cache/").map(str::to_string).ok_or_else(|| format!("unexpected tree cache location {file}"))
}

fn read_tree(name: String, from_cache: bool) -> Result<LoadedTree, String> {
    let started = Instant::now();
    let resp = btt_core::routes::handle(&btt_core::routes::Request { method: "GET".into(), path: format!("/api/cache/{name}"), ..Default::default() });
    if resp.status != 200 {
        return Err(crate::i18n::t("file_manager.failed_to_read_archive_cache_file"));
    }
    let read_ms = started.elapsed().as_millis();
    let started = Instant::now();
    let tree = Tree::parse(&resp.body)?;
    Ok(LoadedTree { tree: Arc::new(tree), from_cache, bytes: resp.body.len(), read_ms, parse_ms: started.elapsed().as_millis() })
}

/// `load_entire_game_tree`, then the tree file it wrote, parsed off the UI thread.
pub fn load_tree(game: String) -> Task<Result<Done<LoadedTree>, String>> {
    call("load_entire_game_tree", vec![json!(game)]).then(|r| match r.and_then(finished) {
        Ok(Done::Finished(data)) => match cache_name(&data) {
            Ok(name) => {
                let from_cache = data.get("from_cache").and_then(Value::as_bool) == Some(true);
                blocking("read-tree", move || read_tree(name, from_cache)).map(|r| r.and_then(|t| t).map(Done::Finished))
            }
            Err(e) => Task::done(Err(e)),
        },
        Ok(Done::Cancelled) => Task::done(Ok(Done::Cancelled)),
        Err(e) => Task::done(Err(e)),
    })
}

/// The picked folder; `None` when the dialog was closed.
pub fn ask_extraction_directory() -> Task<Result<Option<String>, String>> {
    typed("ask_extraction_directory", vec![], |v| {
        let data = envelope(v)?;
        match data.get("value") {
            Some(Value::String(p)) if !p.is_empty() => Ok(Some(p.clone())),
            Some(Value::String(_)) => Ok(None),
            _ => Err("ask_extraction_directory returned no folder".into()),
        }
    })
}

/// The `mass_extract_files` list: one entry per ticked file, sorted by index then archive.
pub fn extraction_list(tree: &Tree, selected: &Bits) -> Vec<Value> {
    let mut picked: Vec<u32> = selected.ones().collect();
    picked.sort_by(|&a, &b| {
        let (fa, fb) = (&tree.files[a as usize], &tree.files[b as usize]);
        tree.tfis[fa.tfi as usize].cmp(&tree.tfis[fb.tfi as usize]).then(fa.archive.cmp(&fb.archive))
    });
    picked
        .into_iter()
        .map(|i| {
            let f = &tree.files[i as usize];
            json!({ "tfi": &*tree.tfis[f.tfi as usize], "archive": f.archive, "offset": f.offset, "size": f.size, "filepath": tree.path(i) })
        })
        .collect()
}

pub fn mass_extract(dest: String, tree: Arc<Tree>, selected: Bits) -> Task<Result<Done<()>, String>> {
    blocking("extract-list", move || extraction_list(&tree, &selected)).then(move |list| match list {
        Ok(list) => typed("mass_extract_files", vec![json!(dest), Value::Array(list)], |v| finished(v).map(|d| match d {
            Done::Finished(_) => Done::Finished(()),
            Done::Cancelled => Done::Cancelled,
        })),
        Err(e) => Task::done(Err(e)),
    })
}

/// One file through a save dialog. `None` when the dialog was closed.
pub fn extract_file(tree: &Tree, file: u32) -> Task<Result<Option<String>, String>> {
    let f = &tree.files[file as usize];
    let args = vec![json!(&*tree.tfis[f.tfi as usize]), json!(f.archive), json!(f.offset), json!(f.size), json!(&*f.name)];
    typed("extract_file_to_disk", args, |v| {
        if v.get("canceled").and_then(Value::as_bool) == Some(true) {
            return Ok(None);
        }
        let data = envelope(v)?;
        Ok(Some(s(&data, "saved_to")))
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackingDir {
    pub name: String,
    pub path: String,
    pub last_used: String,
}

fn tracking_dirs(v: Value) -> Result<(Vec<TrackingDir>, String), String> {
    let data = envelope(v)?;
    let Some(Value::Array(list)) = data.get("directories") else { return Err("get_tracking_directories returned no directories".into()) };
    let dirs = list.iter().map(|d| TrackingDir { name: s(d, "name"), path: s(d, "path"), last_used: s(d, "last_used") }).collect();
    Ok((dirs, s(&data, "last_used")))
}

pub fn tracking_directories() -> Task<Result<(Vec<TrackingDir>, String), String>> {
    typed("get_tracking_directories", vec![], tracking_dirs)
}

pub fn save_tracking_directory(name: String, path: String) -> Task<Result<(), String>> {
    typed("save_tracking_directory", vec![json!(name), json!(path)], |v| envelope(v).map(|_| ()))
}

pub fn set_last_tracking_directory(path: String) -> Task<Result<(), String>> {
    typed("set_last_tracking_directory", vec![json!(path)], |v| envelope(v).map(|_| ()))
}

/// `None` when the folder picker was closed.
pub fn select_tracking_directory() -> Task<Result<Option<String>, String>> {
    typed("select_tracking_directory", vec![], picked)
}

fn picked(v: Value) -> Result<Option<String>, String> {
    if v.get("success") == Some(&Value::Bool(false)) && v.get("error").is_none_or(Value::is_null) {
        return Ok(None);
    }
    let data = envelope(v)?;
    Ok(data.get("path").and_then(Value::as_str).filter(|p| !p.is_empty()).map(str::to_string))
}

#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    None { problem: Option<String> },
    Baseline { last_scan: String, game_path: String },
}

fn status(v: Value) -> Result<Status, String> {
    let data = envelope(v)?;
    match data.get("exists").and_then(Value::as_bool) {
        Some(true) => Ok(Status::Baseline { last_scan: s(&data, "last_scan"), game_path: s(&data, "game_path") }),
        Some(false) => Ok(Status::None { problem: data.get("error").and_then(Value::as_str).map(str::to_string) }),
        None => Err("get_tracking_status returned no exists flag".into()),
    }
}

pub fn tracking_status(dir: String) -> Task<Result<Status, String>> {
    typed("get_tracking_status", vec![json!(dir)], status)
}

pub fn build_baseline(game: String, dir: String) -> Task<Result<Done<()>, String>> {
    typed("build_baseline_cache", vec![json!(game), json!(dir)], |v| {
        finished(v).map(|d| match d {
            Done::Finished(_) => Done::Finished(()),
            Done::Cancelled => Done::Cancelled,
        })
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScanDetails {
    pub added: u64,
    pub changed: u64,
    pub removed: u64,
    pub folder: Option<String>,
}

fn scan_details(data: Value) -> Result<ScanDetails, String> {
    let d = data.get("details").ok_or("scan_and_extract_updates returned no details")?;
    let n = |k: &str| d.get(k).and_then(Value::as_u64).ok_or_else(|| format!("scan details had no {k} count"));
    Ok(ScanDetails { added: n("added")?, changed: n("changed")?, removed: n("removed")?, folder: d.get("folder").and_then(Value::as_str).map(str::to_string) })
}

pub fn scan_updates(game: String, dir: String, catalog: bool) -> Task<Result<Done<ScanDetails>, String>> {
    typed("scan_and_extract_updates", vec![json!(game), json!(dir), json!(catalog)], |v| match finished(v)? {
        Done::Finished(data) => scan_details(data).map(Done::Finished),
        Done::Cancelled => Ok(Done::Cancelled),
    })
}

/// One `update_progress_ui(current, total, filename, status, eta, elapsed)` push.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Progress {
    pub current: u64,
    pub total: u64,
    pub filename: String,
    pub status: String,
    pub eta: Option<i64>,
    pub elapsed: Option<i64>,
}

/// `eta` and `elapsed` are a whole number of seconds or `""` when not known yet.
pub fn progress(args: &[Value]) -> Result<Progress, String> {
    let count = |i: usize| args.get(i).and_then(Value::as_u64).ok_or_else(|| format!("update_progress_ui: argument {i} is not a count"));
    let secs = |i: usize| match args.get(i) {
        Some(Value::Number(n)) => n.as_f64().map(|f| f as i64),
        _ => None,
    };
    Ok(Progress { current: count(0)?, total: count(1)?, filename: args.get(2).and_then(Value::as_str).unwrap_or_default().to_string(), status: args.get(3).and_then(Value::as_str).unwrap_or_default().to_string(), eta: secs(4), elapsed: secs(5) })
}

#[cfg(test)]
mod tests {
    use super::*;
    use btt_core::response::normalize;

    #[test]
    fn cancelled_runs_are_not_errors() {
        let v = normalize(json!({ "success": false, "cancelled": true, "error": "Operation cancelled by user." }));
        assert_eq!(finished(v), Ok(Done::Cancelled));
        let v = normalize(json!({ "success": false, "error": "Game path does not exist." }));
        assert_eq!(finished(v), Err("Game path does not exist.".into()));
        let v = normalize(json!({ "success": true, "cached_file": "/api/cache/temp_tree.json", "from_cache": true }));
        let Ok(Done::Finished(data)) = finished(v) else { panic!() };
        assert_eq!(cache_name(&data), Ok("temp_tree.json".into()));
        assert!(cache_name(&json!({})).is_err());
    }

    #[test]
    fn detected_installs() {
        let v = normalize(json!({ "paths": [{ "name": "Glyph", "path": "C:\\Trove", "is_steam": false }] }));
        assert_eq!(installs(v), Ok(vec![Install { name: "Glyph".into(), path: "C:\\Trove".into() }]));
        assert!(installs(normalize(json!({ "paths": [{ "name": "x" }] }))).is_err());
    }

    #[test]
    fn closed_dialogs_are_none() {
        assert_eq!(picked(normalize(json!({ "success": false }))), Ok(None));
        assert_eq!(picked(normalize(json!({ "success": true, "path": "S:/x" }))), Ok(Some("S:/x".into())));
        let data = envelope(normalize(Value::String(String::new()))).unwrap();
        assert_eq!(data.get("value"), Some(&json!("")));
    }

    #[test]
    fn tracking_answers() {
        let v = normalize(json!({ "success": true, "directories": [{ "name": "Live", "path": "S:/t", "last_used": "2026-01-02T03:04:05.000000Z" }], "last_used": "S:/t" }));
        let (dirs, last) = tracking_dirs(v).unwrap();
        assert_eq!((dirs[0].name.as_str(), last.as_str()), ("Live", "S:/t"));
        assert_eq!(status(normalize(json!({ "exists": false }))), Ok(Status::None { problem: None }));
        let st = status(normalize(json!({ "exists": true, "last_scan": "2026-01-02T03:04:05Z", "game_path": "C:/T" }))).unwrap();
        assert_eq!(st, Status::Baseline { last_scan: "2026-01-02T03:04:05Z".into(), game_path: "C:/T".into() });
        let d = scan_details(json!({ "details": { "added": 1, "changed": 0, "removed": 2, "folder": null } })).unwrap();
        assert_eq!((d.added, d.removed, d.folder), (1, 2, None));
    }

    #[test]
    fn progress_pushes() {
        let p = progress(&[json!(3), json!(9), json!("archive1.tfa"), json!("Extracting..."), json!(12), json!(4)]).unwrap();
        assert_eq!((p.current, p.total, p.eta, p.elapsed), (3, 9, Some(12), Some(4)));
        let p = progress(&[json!(1), json!(1), json!("Generating Blueprint Previews..."), json!("Cataloging..."), json!(""), json!("")]).unwrap();
        assert_eq!((p.eta, p.elapsed, p.status.as_str()), (None, None, "Cataloging..."));
        assert!(progress(&[json!("x")]).is_err());
    }

    #[test]
    fn extraction_list_sorts_by_index_then_archive() {
        let json = r#"{"children":{},"files":[
            {"name":"b","size":1,"archive_index":2,"offset":0,"tfi_parent":"C:\\T\\b\\index.tfi"},
            {"name":"a","size":2,"archive_index":3,"offset":7,"tfi_parent":"C:\\T\\a\\index.tfi"},
            {"name":"c","size":3,"archive_index":1,"offset":9,"tfi_parent":"C:\\T\\a\\index.tfi"}]}"#;
        let t = Tree::parse(json.as_bytes()).unwrap();
        let mut bits = Bits::new(3);
        bits.set_range(0..3, true);
        let list = extraction_list(&t, &bits);
        let names: Vec<&str> = list.iter().map(|v| v["filepath"].as_str().unwrap()).collect();
        assert_eq!(names, ["c", "a", "b"]);
        assert_eq!(list[0], json!({ "tfi": "C:\\T\\a\\index.tfi", "archive": 1, "offset": 9, "size": 3, "filepath": "c" }));
    }
}
