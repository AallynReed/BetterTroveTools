//! Settings' endpoints: the movable folders, folder pickers and the notification test.

use iced::Task;
use serde_json::{json, Value};

use crate::core::{b, envelope, s, typed};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folder {
    pub supported: bool,
    pub current: String,
    pub default: String,
    pub custom: String,
    pub from_env: bool,
    pub env_var: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Folders {
    pub data_dir: Folder,
    pub mod_cfgs: Folder,
}

fn folders(data: Value) -> Result<Folders, String> {
    let folder = |v: &Value| Folder {
        supported: b(v, "supported"),
        current: s(v, "current"),
        default: s(v, "default"),
        custom: s(v, "override"),
        from_env: b(v, "from_env"),
        env_var: s(v, "env_var"),
    };
    match (data.get("data_dir"), data.get("mod_cfgs")) {
        (Some(d), Some(m)) => Ok(Folders { data_dir: folder(d), mod_cfgs: folder(m) }),
        _ => Err("the folder settings were missing from the backend's answer".into()),
    }
}

pub fn folder_settings() -> Task<Result<Folders, String>> {
    typed("get_folder_settings", vec![], |v| envelope(v).and_then(folders))
}

pub fn set_data_dir(path: String) -> Task<Result<Folders, String>> {
    typed("set_data_dir", vec![json!(path)], |v| envelope(v).and_then(folders))
}

pub fn set_mod_cfgs_path(path: String) -> Task<Result<Folders, String>> {
    typed("set_mod_cfgs_path", vec![json!(path)], |v| envelope(v).and_then(folders))
}

/// A picked folder, `None` when the dialog was closed.
fn picked(v: Value) -> Result<Option<String>, String> {
    if b(&v, "success") {
        return Ok(Some(s(&v, "path")));
    }
    if b(&v, "canceled") {
        return Ok(None);
    }
    Err(v.get("error").and_then(Value::as_str).unwrap_or("The folder could not be used.").to_string())
}

pub fn browse_for_folder(title: String) -> Task<Result<Option<String>, String>> {
    typed("browse_for_folder", vec![json!(title)], picked)
}

pub fn browse_for_game_dir() -> Task<Result<Option<String>, String>> {
    typed("browse_for_game_dir", vec![], picked)
}

pub fn notify_desktop(title: String, body: String) -> Task<Result<bool, String>> {
    typed("notify_desktop", vec![json!(title), json!(body), Value::Null, json!(false)], |v| envelope(v).map(|d| b(&d, "shown")))
}

pub fn notifications_available() -> Task<Result<bool, String>> {
    typed("desktop_notifications_available", vec![], |v| envelope(v).map(|d| b(&d, "available")))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub name: String,
    pub path: String,
}

/// Glyph and Steam installs only, as the web's repair picker listed them.
fn installs(v: Value) -> Result<Vec<Install>, String> {
    let data = envelope(v)?;
    let paths = data.get("paths").and_then(Value::as_array).ok_or("the game paths were missing from the backend's answer")?;
    Ok(paths.iter().filter(|g| b(g, "is_steam") || b(g, "is_glyph")).map(|g| Install { name: s(g, "name"), path: s(g, "path") }).collect())
}

pub fn repair_installs() -> Task<Result<Vec<Install>, String>> {
    typed("get_detected_game_paths", vec![json!(true)], installs)
}

/// Why a repair did not start: a known code, or core's own message.
#[derive(Debug, Clone, PartialEq)]
pub enum StartError {
    Code(String),
    Other(String),
}

fn started(v: Value) -> Result<(), StartError> {
    if v.get("success") == Some(&Value::Bool(false)) {
        let code = s(&v, "code");
        let error = s(&v, "error");
        return Err(match code.as_str() {
            "GAME_RUNNING" | "BUSY" | "NOT_AN_INSTALL" => StartError::Code(code),
            _ => StartError::Other(error),
        });
    }
    Ok(())
}

pub fn repair_game_install(path: String, deep: bool) -> Task<Result<(), StartError>> {
    crate::core::call("repair_game_install", vec![json!(path), json!(deep)]).map(|r| r.map_err(StartError::Other).and_then(started))
}

pub fn cancel_game_repair() -> Task<Result<Value, String>> {
    crate::core::call("cancel_game_repair", vec![])
}

pub const REPAIR_PROGRESS: &str = "receive_game_repair_progress";

/// One `receive_game_repair_progress` push. A failed run sends only `stage` and `error`.
#[derive(Debug, Clone, Default, PartialEq, serde::Deserialize)]
#[serde(default)]
pub struct Progress {
    pub stage: String,
    pub checked: u64,
    pub total: u64,
    pub repaired: u64,
    pub failed: u64,
    pub errors: Vec<String>,
    pub error: Option<String>,
    pub cancelled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_failures_keep_their_code() {
        assert_eq!(started(json!({"success": false, "code": "GAME_RUNNING", "error": "Close Trove before repairing it."})), Err(StartError::Code("GAME_RUNNING".into())));
        assert_eq!(started(json!({"success": false, "code": "ERROR", "error": "boom"})), Err(StartError::Other("boom".into())));
        assert_eq!(started(json!({"success": true, "data": {"started": true}})), Ok(()));
    }

    #[test]
    fn installs_keep_glyph_and_steam_only() {
        let v = json!({"success": true, "data": {"paths": [
            {"name": "Glyph", "path": "a", "is_glyph": true, "is_steam": false},
            {"name": "Steam", "path": "b", "is_glyph": false, "is_steam": true},
            {"name": "(Custom) x", "path": "c", "is_glyph": false, "is_steam": false}
        ]}});
        let names: Vec<String> = installs(v).unwrap().into_iter().map(|i| i.name).collect();
        assert_eq!(names, ["Glyph", "Steam"]);
    }

    #[test]
    fn progress_pushes_decode() {
        let done: Progress = serde_json::from_value(json!({"stage": "done", "error": "offline"})).unwrap();
        assert_eq!((done.stage.as_str(), done.error.as_deref(), done.total), ("done", Some("offline"), 0));
        let p: Progress = serde_json::from_value(json!({"stage": "progress", "checked": 5, "total": 10, "repaired": 1, "failed": 0})).unwrap();
        assert_eq!((p.checked, p.total, p.repaired), (5, 10, 1));
        let full: Progress = serde_json::from_value(json!({"stage": "done", "version": "V1", "total": 3, "checked": 3, "repaired": 0, "failed": 1, "errors": ["a: x"], "cancelled": false})).unwrap();
        assert_eq!(full.errors, ["a: x"]);
    }
}

