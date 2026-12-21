//! The only way the UI reaches btt-core: every call runs on a worker thread and comes back
//! to the UI thread as a message. The typed endpoints below keep JSON out of page code.

use std::sync::mpsc;
use std::sync::OnceLock;

use iced::futures::channel::oneshot;
use iced::Task;
use serde_json::{json, Map, Value};

use crate::host::{push, Event};

/// Runs one core endpoint off the UI thread.
pub fn call(name: &'static str, args: Vec<Value>) -> Task<Result<Value, String>> {
    let (tx, rx) = oneshot::channel();
    let spawned = std::thread::Builder::new().name(format!("core-{name}")).spawn(move || {
        let _ = tx.send(run(name, args));
    });
    if let Err(e) = spawned {
        return Task::done(Err(format!("could not start a worker for {name}: {e}")));
    }
    Task::future(async move { rx.await.unwrap_or_else(|_| Err(format!("{name} stopped without an answer"))) })
}

/// Runs any slow work off the UI thread and hands its result back as a message.
pub fn blocking<T: Send + 'static>(name: &str, work: impl FnOnce() -> T + Send + 'static) -> Task<Result<T, String>> {
    let (tx, rx) = oneshot::channel();
    let spawned = std::thread::Builder::new().name(format!("work-{name}")).spawn(move || {
        let _ = tx.send(work());
    });
    if let Err(e) = spawned {
        return Task::done(Err(format!("could not start a worker for {name}: {e}")));
    }
    let name = name.to_string();
    Task::future(async move { rx.await.map_err(|_| format!("{name} stopped without an answer")) })
}

/// Finishes after `delay`, for timeouts such as toasts. Nothing runs while it waits.
pub fn after(delay: std::time::Duration) -> Task<()> {
    blocking("timer", move || std::thread::sleep(delay)).map(|_| ())
}

fn run(name: &str, args: Vec<Value>) -> Result<Value, String> {
    match btt_core::call(name, args) {
        Some(result) => result,
        None => Err(format!("No backend function named '{name}'")),
    }
}

/// The `{success, data, error}` envelope of a standardized endpoint.
pub fn envelope(v: Value) -> Result<Value, String> {
    if v.get("success") == Some(&Value::Bool(false)) {
        let error = v.get("error").and_then(Value::as_str).unwrap_or("The backend reported a failure without a message.");
        return Err(error.to_string());
    }
    Ok(v.get("data").cloned().unwrap_or(v))
}

pub fn typed<T: Send + 'static>(name: &'static str, args: Vec<Value>, parse: fn(Value) -> Result<T, String>) -> Task<Result<T, String>> {
    call(name, args).map(move |r| r.and_then(parse))
}

pub fn s(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

pub fn b(v: &Value, key: &str) -> bool {
    v.get(key).and_then(Value::as_bool).unwrap_or(false)
}

// --- Settings --------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct CustomDir {
    pub name: String,
    pub path: String,
}

/// settings.json as core returns it. Edits change only the keys they touch, so keys the
/// native UI does not model yet survive every save.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Settings {
    pub raw: Map<String, Value>,
}

pub const DEFAULT_ACCENT: &str = "#5ec6ff";

impl Settings {
    pub fn flag(&self, key: &str, default: bool) -> bool {
        self.raw.get(key).and_then(Value::as_bool).unwrap_or(default)
    }

    pub fn accent(&self) -> String {
        self.raw.get("accent_color").and_then(Value::as_str).filter(|a| !a.is_empty()).unwrap_or(DEFAULT_ACCENT).to_string()
    }

    pub fn locale(&self) -> String {
        self.raw.get("locale").and_then(Value::as_str).filter(|l| !l.is_empty()).unwrap_or("en_US").to_string()
    }

    pub fn ui_scale(&self) -> f32 {
        self.raw.get("ui_scale").and_then(Value::as_f64).unwrap_or(1.0).clamp(0.7, 1.5) as f32
    }

    pub fn font(&self) -> String {
        self.raw.get("app_font").and_then(Value::as_str).unwrap_or("system").to_string()
    }

    pub fn hardware_acceleration(&self) -> bool {
        self.flag("hardware_acceleration", true)
    }

    pub fn close_to_tray(&self) -> bool {
        self.flag("close_to_tray", true)
    }

    pub fn notifications(&self) -> Map<String, Value> {
        self.raw.get("notifications").and_then(Value::as_object).cloned().unwrap_or_default()
    }

    pub fn notifications_enabled(&self) -> bool {
        self.notifications().get("enabled") == Some(&Value::Bool(true))
    }

    pub fn pref(&self, key: &str) -> Option<&Value> {
        self.raw.get("ui_preferences").and_then(|p| p.get(key))
    }

    pub fn custom_dirs(&self) -> Vec<CustomDir> {
        self.raw
            .get("custom_directories")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|d| match d {
                Value::Object(_) => Some(CustomDir { name: s(d, "name"), path: s(d, "path") }),
                Value::String(p) => Some(CustomDir { name: String::new(), path: p.clone() }),
                _ => None,
            })
            .collect()
    }

    pub fn set(&mut self, key: &str, value: Value) {
        self.raw.insert(key.to_string(), value);
    }

    pub fn set_pref(&mut self, key: &str, value: Value) {
        let prefs = self.raw.entry("ui_preferences").or_insert_with(|| json!({}));
        if !prefs.is_object() {
            *prefs = json!({});
        }
        prefs.as_object_mut().expect("made an object above").insert(key.to_string(), value);
    }

    pub fn set_notification(&mut self, key: &str, value: Value) {
        let mut n = self.notifications();
        n.insert(key.to_string(), value);
        self.raw.insert("notifications".into(), Value::Object(n));
    }

    pub fn set_custom_dirs(&mut self, dirs: &[CustomDir]) {
        let list = dirs.iter().map(|d| json!({ "name": d.name, "path": d.path })).collect();
        self.raw.insert("custom_directories".into(), Value::Array(list));
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GameInstall {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Loaded {
    pub settings: Settings,
    pub installs: Vec<GameInstall>,
}

fn loaded(data: Value) -> Result<Loaded, String> {
    let Value::Object(mut raw) = data else { return Err("get_settings returned no settings object".into()) };
    let installs = raw
        .remove("game_installs")
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .map(|g| GameInstall { name: s(g, "name"), path: s(g, "path") })
        .collect();
    Ok(Loaded { settings: Settings { raw }, installs })
}

pub fn get_settings() -> Task<Result<Loaded, String>> {
    typed("get_settings", vec![json!(true)], |v| envelope(v).and_then(loaded))
}

/// Saves go through one worker, newest first, so an older save can never land last.
pub fn save_settings(generation: u64, settings: &Settings) {
    static SAVER: OnceLock<mpsc::Sender<(u64, Map<String, Value>)>> = OnceLock::new();
    let tx = SAVER.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(u64, Map<String, Value>)>();
        let _ = std::thread::Builder::new().name("settings-saver".into()).spawn(move || {
            while let Ok(mut job) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    job = newer;
                }
                let (generation, mut raw) = job;
                raw.remove("game_installs");
                let result = run("save_settings", vec![Value::Object(raw)]).and_then(envelope).and_then(|data| match data {
                    Value::Object(mut map) => {
                        map.remove("game_installs");
                        Ok(map)
                    }
                    _ => Err("save_settings returned no settings object".to_string()),
                });
                push(Event::SettingsSaved { generation, result });
            }
        });
        tx
    });
    let _ = tx.send((generation, settings.raw.clone()));
}

// --- About -----------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Metadata {
    pub name: String,
    pub version: String,
    pub author: String,
    pub description: String,
}

pub fn metadata() -> Task<Result<Metadata, String>> {
    typed("get_app_metadata", vec![], |v| {
        Ok(Metadata { name: s(&v, "APP_NAME"), version: s(&v, "APP_VERSION"), author: s(&v, "APP_AUTHOR"), description: s(&v, "APP_DESCRIPTION") })
    })
}

// --- Notifications ---------------------------------------------------------------------

/// Starts or stops the live-event reminders for these settings.
pub fn apply_event_notifications(settings: &Settings) -> Task<Result<bool, String>> {
    let n = settings.notifications();
    let arg = json!({ "enabled": n.get("enabled") == Some(&Value::Bool(true)), "events": n.get("events").cloned().unwrap_or_else(|| json!({})) });
    typed("apply_event_notifications", vec![arg], |v| envelope(v).map(|d| b(&d, "enabled")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Saves through core into a scratch profile and checks the native keys survive normalising.
    #[test]
    #[cfg(windows)]
    fn core_keeps_native_settings_on_save() {
        let dir = std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../target/native-tests/profile"));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("APPDATA", &dir);
        let mut s = Settings::default();
        s.set("hardware_acceleration", json!(false));
        s.set_pref("sidebar_collapsed", json!(true));
        btt_core::settings::save_settings(Value::Object(s.raw.clone())).unwrap();
        let back = btt_core::settings::read_settings_from_disk();
        assert_eq!(back.get("hardware_acceleration"), Some(&json!(false)));
        assert_eq!(back["ui_preferences"]["sidebar_collapsed"], json!(true));
        assert!(dir.join("Trove").join("ModManagerCache").join("settings.json").exists());
    }

    #[test]
    fn failed_envelopes_surface_their_error() {
        assert_eq!(envelope(json!({"success": false, "error": "nope", "data": null})), Err("nope".into()));
        assert_eq!(envelope(json!({"success": true, "data": {"a": 1}})), Ok(json!({"a": 1})));
    }

    #[test]
    fn edits_keep_unmodelled_keys() {
        let mut s = Settings { raw: json!({"notifications": {"enabled": true, "events": {"x": true}}, "ui_preferences": {"k": 1}}).as_object().unwrap().clone() };
        s.set_notification("enabled", json!(false));
        s.set_pref("sidebar_collapsed", json!(true));
        assert_eq!(s.raw["notifications"]["events"]["x"], json!(true));
        assert_eq!(s.raw["ui_preferences"]["k"], json!(1));
    }
}
