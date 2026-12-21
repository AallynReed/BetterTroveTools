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

