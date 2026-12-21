//! Modder Tools' endpoints: one typed function per core command, built on `crate::core::call`.

use std::sync::Arc;

use iced::Task;
use serde_json::{json, Value};

use crate::core::{b, call, envelope, s, typed};

pub type R<T> = Result<T, String>;

fn strings(v: Option<&Value>) -> Vec<String> {
    v.and_then(Value::as_array).into_iter().flatten().map(|x| match x {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }).collect()
}

fn list<'a>(v: &'a Value, key: &str) -> R<&'a Vec<Value>> {
    v.get(key).and_then(Value::as_array).ok_or_else(|| format!("the backend's answer had no '{key}' list"))
}

/// A long running operation: it can be cancelled, and a save can find a file in the way.
#[derive(Debug, Clone)]
pub enum Op<T> {
    Done(T),
    FileExists,
    Cancelled,
    Failed(String),
}

fn op<T>(v: Value, done: fn(&Value) -> R<T>) -> Op<T> {
    if b(&v, "success") {
        return match done(&v) {
            Ok(t) => Op::Done(t),
            Err(e) => Op::Failed(e),
        };
    }
    if b(&v, "cancelled") {
        return Op::Cancelled;
    }
    if s(&v, "code") == "FILE_EXISTS" {
        return Op::FileExists;
    }
    Op::Failed(match s(&v, "error") {
        e if e.is_empty() => "The backend reported a failure without a message.".into(),
        e => e,
    })
}

fn op_call<T: Send + 'static>(name: &'static str, args: Vec<Value>, done: fn(&Value) -> R<T>) -> Task<Op<T>> {
    call(name, args).map(move |r| match r {
        Ok(v) => op(v, done),
        Err(e) => Op::Failed(e),
    })
}

// --- Shared ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub name: String,
    pub path: String,
}

pub fn detected_game_paths() -> Task<R<Vec<Install>>> {
    typed("get_detected_game_paths", vec![], |v| {
        let data = envelope(v)?;
        Ok(list(&data, "paths")?.iter().map(|p| Install { name: s(p, "name"), path: s(p, "path") }).collect())
    })
}

pub fn open_path(path: String) -> Task<R<()>> {
    typed("open_path_in_explorer", vec![json!(path)], |v| envelope(v).map(|_| ()))
}

pub fn signed_in() -> Task<R<bool>> {
    typed("site_auth_me", vec![], |v| envelope(v).map(|d| b(&d, "authenticated")))
}

pub fn cancel(operation: &'static str) -> Task<R<()>> {
    typed("cancel_modder_tools_operation", vec![json!(operation)], |v| envelope(v).map(|_| ()))
}

/// A path from an `ask_*` dialog wrapped in the standard envelope; `None` when closed.
fn picked_value(v: Value) -> R<Option<String>> {
    let data = envelope(v)?;
    Ok(Some(s(&data, "value")).filter(|p| !p.is_empty()))
}

/// A path from a raw dialog endpoint, which answers with the bare string.
fn picked_raw(v: Value) -> R<Option<String>> {
    match v {
        Value::String(p) if !p.is_empty() => Ok(Some(p)),
        Value::String(_) | Value::Null => Ok(None),
        other => Err(format!("the dialog returned {other} instead of a path")),
    }
}

pub fn ask_tmod_file() -> Task<R<Option<String>>> {
    typed("ask_tmod_file", vec![], picked_value)
}

pub fn ask_extract_destination() -> Task<R<Option<String>>> {
    typed("ask_extract_destination", vec![], picked_value)
}

pub fn ask_build_source_directory(start: Option<String>) -> Task<R<Option<String>>> {
    typed("ask_build_source_directory", vec![json!(start)], picked_raw)
}

pub fn ask_tmod_save_path(title: String, start: Option<String>) -> Task<R<Option<String>>> {
    typed("ask_tmod_save_path", vec![json!(title), json!(start)], picked_raw)
}

pub fn ask_build_files(start: Option<String>) -> Task<R<Vec<String>>> {
    typed("ask_build_files", vec![json!(start)], |v| match v {
        Value::Array(_) => Ok(strings(Some(&v))),
        Value::Null => Ok(Vec::new()),
        other => Err(format!("the dialog returned {other} instead of a file list")),
    })
}

/// A picked file read into a data URL, as `ask_preview_file` and friends return it.
#[derive(Debug, Clone)]
pub struct PickedFile {
    pub name: String,
    pub path: String,
    pub data: Arc<str>,
}

fn picked_file(v: Value) -> R<Option<PickedFile>> {
    let data = envelope(v)?;
    match data.get("file") {
        Some(f) if f.is_object() => Ok(Some(PickedFile { name: s(f, "name"), path: s(f, "path"), data: Arc::from(s(f, "data")) })),
        _ => Ok(None),
    }
}

pub fn ask_preview_file(start: Option<String>) -> Task<R<Option<PickedFile>>> {
    typed("ask_preview_file", vec![json!(start)], picked_file)
}

pub fn ask_config_file(start: Option<String>) -> Task<R<Option<PickedFile>>> {
    typed("ask_config_file", vec![json!(start)], picked_file)
}

pub fn ask_import_file(start: Option<String>) -> Task<R<Option<PickedFile>>> {
    typed("ask_import_file", vec![json!(start)], picked_file)
}

pub fn missing_files(paths: Vec<String>) -> Task<R<Vec<String>>> {
    typed("get_missing_files", vec![json!(paths)], |v| envelope(v).map(|d| strings(d.get("missing"))))
}

// --- Build ----------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct BuildFile {
    pub path: String,
    pub internal_path: String,
    /// `None` once the user retyped the path: the web drops the flag then.
    pub matched: Option<bool>,
}

fn build_files(v: &Value) -> R<Vec<BuildFile>> {
    Ok(list(v, "files")?
        .iter()
        .map(|f| BuildFile { path: s(f, "path"), internal_path: s(f, "internal_path"), matched: f.get("matched").and_then(Value::as_bool) })
        .collect())
}

#[derive(Debug, Clone)]
pub struct Scan {
    pub files: Vec<BuildFile>,
    pub moved: u64,
    pub clashes: Vec<String>,
}

pub fn scan_build_source(dir: String, game: Option<String>, keep: Vec<String>, game_types_only: bool) -> Task<R<Scan>> {
    typed("scan_build_source", vec![json!(dir), json!(game), json!(true), json!(keep), json!(game_types_only)], |v| {
        let d = envelope(v)?;
        Ok(Scan { files: build_files(&d)?, moved: d.get("moved").and_then(Value::as_u64).unwrap_or(0), clashes: strings(d.get("clashes")) })
    })
}

pub fn watch_build_source(dir: Option<String>) -> Task<R<()>> {
    typed("watch_build_source", vec![json!(dir)], |v| envelope(v).map(|_| ()))
}

pub fn resolve_build_files(paths: Vec<String>, game: Option<String>, game_types_only: bool) -> Task<R<Vec<BuildFile>>> {
    typed("resolve_build_files", vec![json!(paths), json!(game), json!(game_types_only)], |v| envelope(v).and_then(|d| build_files(&d)))
}

pub fn copy_into_build_source(paths: Vec<String>, dir: String) -> Task<R<(u64, usize)>> {
    typed("copy_into_build_source", vec![json!(paths), json!(dir)], |v| {
        let d = envelope(v)?;
        Ok((d.get("copied").and_then(Value::as_u64).unwrap_or(0), strings(d.get("skipped")).len()))
    })
}

pub fn move_build_file(dir: String, file: String, internal: String) -> Task<R<String>> {
    typed("move_build_file", vec![json!(dir), json!(file), json!(internal)], |v| {
        let d = envelope(v)?;
        Some(s(&d, "path")).filter(|p| !p.is_empty()).ok_or_else(|| "the backend did not say where the file went".to_string())
    })
}

#[derive(Debug, Clone)]
pub struct Conflict {
    pub name: String,
    pub file: String,
    pub paths: Vec<String>,
}

pub fn find_mod_conflicts(game: String, paths: Vec<String>, title: String) -> Task<R<Vec<Conflict>>> {
    typed("find_mod_conflicts", vec![json!(game), json!(paths), json!(title)], |v| {
        let d = envelope(v)?;
        Ok(list(&d, "conflicts")?.iter().map(|c| Conflict { name: s(c, "name"), file: s(c, "file"), paths: strings(c.get("paths")) }).collect())
    })
}

pub fn remove_built_tmod(path: String, game: String) -> Task<R<()>> {
    typed("remove_built_tmod", vec![json!(path), json!(game)], |v| envelope(v).map(|_| ()))
}

pub fn detect_override_files(game: String) -> Task<Op<Vec<BuildFile>>> {
    op_call("detect_override_files", vec![json!(game)], |v| {
        Ok(list(v, "files")?.iter().map(|f| BuildFile { path: s(f, "path"), internal_path: s(f, "internal_path"), matched: None }).collect())
    })
}

pub fn build_tmod(payload: Value) -> Task<Op<String>> {
    op_call("build_tmod", vec![payload], |v| Ok(s(v, "path")))
}

// --- Extract and Edit -------------------------------------------------------------------

pub fn extract_tmod(source: String, dest: String) -> Task<Op<u64>> {
    op_call("extract_tmod", vec![json!(source), json!(dest)], |v| Ok(v.get("count").and_then(Value::as_u64).unwrap_or(0)))
}

#[derive(Debug, Clone)]
pub struct Loaded {
    pub tmod_path: String,
    pub file_name: String,
    pub title: String,
    pub author: String,
    pub version: String,
    pub notes: String,
    pub tags: Vec<String>,
    pub subtype: String,
    pub preview: String,
    pub preview_name: String,
    pub config: String,
    pub config_name: String,
    pub files: Vec<LoadedFile>,
}

#[derive(Debug, Clone)]
pub struct LoadedFile {
    pub internal_path: String,
    pub name: String,
    pub source: String,
    pub path: String,
    pub data: Arc<str>,
}

pub fn load_tmod_for_edit(path: String) -> Task<R<Loaded>> {
    typed("load_tmod_for_edit", vec![json!(path)], |v| {
        let d = envelope(v)?;
        let files = list(&d, "files")?
            .iter()
            .map(|f| LoadedFile { internal_path: s(f, "internal_path"), name: s(f, "name"), source: s(f, "source"), path: s(f, "path"), data: Arc::from(s(f, "data")) })
            .collect();
        Ok(Loaded {
            tmod_path: s(&d, "tmodPath"),
            file_name: s(&d, "fileName"),
            title: s(&d, "title"),
            author: s(&d, "author"),
            version: s(&d, "version"),
            notes: s(&d, "notes"),
            tags: strings(d.get("tags")),
            subtype: s(&d, "subtype"),
            preview: s(&d, "previewBase64"),
            preview_name: s(&d, "previewName"),
            config: s(&d, "configBase64"),
            config_name: s(&d, "configName"),
            files,
        })
    })
}

#[derive(Debug, Clone)]
pub struct Added {
    pub files: Vec<(String, String)>,
    pub rejected: usize,
    pub rejected_cfg: usize,
}

/// `ask_add_files(gamePath)`: picked files placed under the game, as `(path, internal_path)`.
pub fn ask_add_files(game: String) -> Task<R<Added>> {
    typed("ask_add_files", vec![json!(game)], |v| {
        let d = envelope(v)?;
        Ok(Added {
            files: list(&d, "files")?.iter().map(|f| (s(f, "path"), s(f, "internal_path"))).collect(),
            rejected: strings(d.get("rejected")).len(),
            rejected_cfg: strings(d.get("rejected_cfg")).len(),
        })
    })
}

pub fn check_game_paths(game: String, paths: Vec<String>) -> Task<R<Vec<String>>> {
    typed("check_game_paths", vec![json!(game), json!(paths)], |v| envelope(v).map(|d| strings(d.get("missing"))))
}

pub fn extract_edit_files(dest: String, files: Vec<Value>) -> Task<R<(u64, usize)>> {
    typed("extract_edit_files", vec![json!(dest), Value::Array(files)], |v| {
        let d = envelope(v)?;
        Ok((d.get("count").and_then(Value::as_u64).unwrap_or(0), strings(d.get("skipped")).len()))
    })
}

pub fn save_tmod_in_place(payload: Value) -> Task<Op<(String, String)>> {
    op_call("save_tmod_in_place", vec![payload], |v| Ok((s(v, "path"), s(v, "fileName"))))
}

// --- Steam ------------------------------------------------------------------------------

pub fn steam(name: &'static str, args: Vec<Value>) -> Task<R<Value>> {
    typed(name, args, envelope)
}

// --- Trovesaurus management -------------------------------------------------------------

pub fn site(name: &'static str, args: Vec<Value>) -> Task<R<Value>> {
    typed(name, args, envelope)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn op_results_keep_code_and_cancel() {
        let exists = btt_core::response::normalize(json!({"success": false, "code": "FILE_EXISTS", "error": "x", "path": "p"}));
        assert!(matches!(op(exists, |_| Ok(())), Op::FileExists));
        let cancelled = btt_core::response::normalize(json!({"success": false, "cancelled": true, "error": "Operation cancelled by user."}));
        assert!(matches!(op(cancelled, |_| Ok(())), Op::Cancelled));
        let done = btt_core::response::normalize(json!({"success": true, "path": "C:/m.tmod"}));
        assert!(matches!(op(done, |v| Ok(s(v, "path"))), Op::Done(p) if p == "C:/m.tmod"));
    }

    #[test]
    fn dialog_answers() {
        assert_eq!(picked_value(btt_core::response::normalize(json!(""))).unwrap(), None);
        assert_eq!(picked_value(btt_core::response::normalize(json!("C:/a.tmod"))).unwrap(), Some("C:/a.tmod".into()));
        assert_eq!(picked_raw(json!("")).unwrap(), None);
    }
}
