//! Codexes' endpoints: `get_<codex>_data` and the `/api/cache` file it points at, the cache
//! clears, detected installs, and opening a folder. Parsing happens on the worker.

use std::sync::Arc;

use iced::Task;
use serde_json::{json, Value};

use super::model::{ingest, Data, Options, Row};
use crate::core::{blocking, call, envelope, s, typed};

#[derive(Debug, Clone)]
pub struct Loaded {
    pub rows: Arc<Vec<Row>>,
    pub options: Arc<Options>,
    /// `game-cache`, `game-cache-stale` or `game-live`.
    pub source: String,
    pub age_seconds: Option<f64>,
    pub lang: String,
}

pub fn load(data: Data, force: bool, game_path: String, lang: String) -> Task<Result<Loaded, String>> {
    call(data.endpoint(), vec![json!(force), json!(game_path)]).then(move |resp| match resp {
        Err(e) => Task::done(Err(e)),
        Ok(resp) => {
            let lang = lang.clone();
            blocking("codex-ingest", move || read(data, resp, lang)).map(|r| r.and_then(|inner| inner))
        }
    })
}

fn read(data: Data, resp: Value, lang: String) -> Result<Loaded, String> {
    if resp.get("success") == Some(&Value::Bool(false)) {
        let error = resp.get("error").and_then(Value::as_str).map(str::to_string);
        return Err(error.unwrap_or_else(|| format!("Failed to retrieve {} data from backend", data.singular())));
    }
    let meta = resp.pointer("/meta/cache");
    let url = [resp.get("cache_file"), meta.and_then(|m| m.get("cache_url"))].into_iter().flatten().filter_map(Value::as_str).map(str::trim).find(|u| !u.is_empty()).map(str::to_string);
    let payload = match url {
        Some(url) => {
            let path = url.split('?').next().unwrap_or(&url).to_string();
            let r = btt_core::routes::handle(&btt_core::routes::Request { method: "GET".into(), path, ..Default::default() });
            if r.status != 200 {
                return Err(format!("Failed to load {} cache file ({})", data.singular(), r.status));
            }
            serde_json::from_slice::<Value>(&r.body).map_err(|e| format!("The {} cache file is not valid JSON: {e}", data.singular()))?
        }
        None => match resp.get("data") {
            Some(d) if d.is_object() => d.clone(),
            _ => resp.clone(),
        },
    };
    let (rows, options) = ingest(data, payload)?;
    Ok(Loaded {
        rows: Arc::new(rows),
        options: Arc::new(options),
        source: s(&resp, "source"),
        age_seconds: meta.and_then(|m| m.get("age_seconds")).and_then(Value::as_f64),
        lang,
    })
}

pub fn clear(data: Data) -> Task<Result<(), String>> {
    typed(data.clear_endpoint(), vec![], |v| envelope(v).map(|_| ()))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Install {
    pub name: String,
    pub path: String,
}

/// `get_detected_game_paths(force_refresh)`.
pub fn installs(force: bool) -> Task<Result<Vec<Install>, String>> {
    typed("get_detected_game_paths", vec![json!(force)], |v| {
        let data = envelope(v)?;
        let paths = data.get("paths").and_then(Value::as_array).ok_or("get_detected_game_paths returned no paths list")?;
        Ok(paths.iter().map(|p| Install { name: s(p, "name"), path: s(p, "path") }).collect())
    })
}

pub fn open_folder(path: String) -> Task<Result<(), String>> {
    typed("open_path_in_explorer", vec![json!(path)], |v| {
        if v.get("success") == Some(&Value::Bool(true)) {
            Ok(())
        } else {
            Err(s(&v, "error"))
        }
    })
}

/// Asks where to save and writes the file; `None` when the dialog was cancelled.
pub fn save_csv(default_name: String, text: impl FnOnce() -> String + Send + 'static) -> Task<Result<Option<String>, String>> {
    blocking("codex-export", move || {
        let dialog = btt_core::Dialog::new("Export CSV").default_name(&default_name).filter("CSV", &["csv"]);
        let Some(path) = crate::host::file_dialog(dialog).save_file() else { return Ok(None) };
        std::fs::write(&path, text()).map_err(|e| e.to_string())?;
        Ok(Some(path.file_name().map_or(default_name, |n| n.to_string_lossy().into_owned())))
    })
    .map(|r| r.and_then(|inner| inner))
}
