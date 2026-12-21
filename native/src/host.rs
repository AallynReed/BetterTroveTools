//! `btt_core::Host` for the native shell, and the sink that carries core's pushes to the UI thread.
//!
//! Core threads push [`Event`]s into `PENDING`. The first push into an empty queue wakes the
//! iced runtime once through [`subscription`]; the UI thread then takes the whole queue in order.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::time::Duration;

use btt_core::{Dialog, Host};
use iced::futures::channel::mpsc;
use iced::Subscription;
use parking_lot::Mutex;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// Something core or the system asked of the UI.
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub enum Event {
    /// `add_external_request(label, url)`, remembered under `rid`.
    RequestStarted { rid: String, label: String, url: String },
    /// `remove_external_request({"$rid": rid}, ok)`.
    RequestFinished { rid: String, ok: bool },
    /// A `btt://` link from a second launch or core's `handle_deep_link`.
    DeepLink(String),
    /// Any other page call core makes (`receive_*` and friends), with `{"$rid": id}`
    /// arguments resolved to the id. Match it with [`Event::js_arg`] or [`Event::js_args`].
    Js { name: String, args: Vec<Value> },
    /// A file is dragged over the window; sent to the current page only.
    FileHovered(PathBuf),
    /// A file was dropped on the window; sent to the current page only, once per file.
    FileDropped(PathBuf),
    /// The drag left the window without a drop.
    FilesHoveredLeft,
    /// A key press no widget took, sent to the current page only. `typing` is true while a
    /// text field has focus, so shortcuts such as arrows and Ctrl+A can leave it alone.
    Key { key: iced::keyboard::Key, modifiers: iced::keyboard::Modifiers, typing: bool },
    /// Remote or bundled images finished loading; the view redraws.
    ImagesReady,
    Tray(TrayAction),
    RemindersActive(bool),
    /// Another launch asked this copy to show its window.
    Show,
    Quit,
    SettingsSaved { generation: u64, result: Result<serde_json::Map<String, Value>, String> },
}

#[allow(dead_code)]
impl Event {
    /// The arguments of core's `name(...)` push, if this is one.
    pub fn js(&self, name: &str) -> Option<&[Value]> {
        match self {
            Event::Js { name: n, args } if n == name => Some(args),
            _ => None,
        }
    }

    /// The first argument of `name(...)`, deserialized into `T`.
    pub fn js_arg<T: DeserializeOwned>(&self, name: &str) -> Option<Result<T, String>> {
        let args = self.js(name)?;
        let first = args.first().cloned().unwrap_or(Value::Null);
        Some(serde_json::from_value(first).map_err(|e| format!("{name}: {e}")))
    }

    /// All arguments of `name(...)` as one value: a tuple `(A, B)` or a struct read from the array.
    pub fn js_args<T: DeserializeOwned>(&self, name: &str) -> Option<Result<T, String>> {
        let args = self.js(name)?;
        Some(serde_json::from_value(Value::Array(args.to_vec())).map_err(|e| format!("{name}: {e}")))
    }

    /// The pressed key as a lower-case character with its modifiers, for shortcut matching.
    pub fn key_char(&self) -> Option<(char, iced::keyboard::Modifiers, bool)> {
        let Event::Key { key, modifiers, typing } = self else { return None };
        match key.as_ref() {
            iced::keyboard::Key::Character(c) => c.chars().next().map(|c| (c.to_ascii_lowercase(), *modifiers, *typing)),
            _ => None,
        }
    }

    /// The pressed named key (arrows, Escape, Enter) with its modifiers.
    pub fn key_named(&self) -> Option<(iced::keyboard::key::Named, iced::keyboard::Modifiers, bool)> {
        let Event::Key { key, modifiers, typing } = self else { return None };
        match key {
            iced::keyboard::Key::Named(n) => Some((*n, *modifiers, *typing)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrayAction {
    Open,
    Quit,
}

static PENDING: Mutex<Vec<Event>> = Mutex::new(Vec::new());
static WAKER: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);

pub fn push(event: Event) {
    let first = {
        let mut pending = PENDING.lock();
        pending.push(event);
        pending.len() == 1
    };
    if first {
        wake();
    }
}

fn wake() {
    if let Some(waker) = WAKER.lock().as_mut() {
        // A full channel already holds a wake.
        let _ = waker.try_send(());
    }
}

/// Everything pushed since the last drain, oldest first.
pub fn drain() -> Vec<Event> {
    std::mem::take(&mut *PENDING.lock())
}

/// Yields `()` whenever the queue went from empty to not empty.
pub fn subscription() -> Subscription<()> {
    Subscription::run(|| {
        iced::stream::channel(1, async |sender: mpsc::Sender<()>| {
            *WAKER.lock() = Some(sender);
            if !PENDING.lock().is_empty() {
                wake();
            }
            std::future::pending::<()>().await;
        })
    })
}

/// The open window's native handle, so dialogs sit on top of it.
static PARENT: AtomicIsize = AtomicIsize::new(0);

pub fn set_parent(handle: isize) {
    PARENT.store(handle, Ordering::SeqCst);
}

pub struct NativeHost;

static READY: AtomicBool = AtomicBool::new(false);

/// The UI can take pushes; core waits for this before some launch work.
pub fn set_ready() {
    READY.store(true, Ordering::SeqCst);
}


fn resolve_rid(v: Value) -> Value {
    match v {
        Value::Object(map) if map.len() == 1 && map.contains_key("$rid") => map.get("$rid").cloned().unwrap_or(Value::Null),
        other => other,
    }
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn parse(name: &str, args: Vec<Value>, keep: Option<&str>) -> Event {
    let args: Vec<Value> = args.into_iter().map(resolve_rid).collect();
    match (name, keep) {
        ("add_external_request", Some(rid)) => Event::RequestStarted { rid: rid.to_string(), label: text(args.first()), url: text(args.get(1)) },
        ("remove_external_request", _) => Event::RequestFinished { rid: text(args.first()), ok: args.get(1).and_then(Value::as_bool).unwrap_or(false) },
        ("handle_deep_link", _) => Event::DeepLink(text(args.first())),
        _ => Event::Js { name: name.to_string(), args },
    }
}

#[cfg(windows)]
struct Parent(isize);

#[cfg(windows)]
impl raw_window_handle::HasWindowHandle for Parent {
    fn window_handle(&self) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        let hwnd = std::num::NonZeroIsize::new(self.0).ok_or(raw_window_handle::HandleError::Unavailable)?;
        let raw = raw_window_handle::RawWindowHandle::Win32(raw_window_handle::Win32WindowHandle::new(hwnd));
        Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(raw) })
    }
}

#[cfg(windows)]
impl raw_window_handle::HasDisplayHandle for Parent {
    fn display_handle(&self) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Ok(raw_window_handle::DisplayHandle::windows())
    }
}

/// A native file dialog over the app window. Blocking: call it from a worker (`core::blocking`).
pub fn file_dialog(d: Dialog) -> rfd::FileDialog {
    let mut b = rfd::FileDialog::new().set_title(&d.title);
    if let Some(dir) = d.initial_dir {
        b = b.set_directory(dir);
    }
    if let Some(name) = d.default_name {
        b = b.set_file_name(name);
    }
    for f in &d.filters {
        b = b.add_filter(&f.name, &f.extensions);
    }
    #[cfg(windows)]
    {
        let parent = PARENT.load(Ordering::SeqCst);
        if parent != 0 {
            b = b.set_parent(&Parent(parent));
        }
    }
    b
}

impl Host for NativeHost {
    fn call_js(&self, name: &str, args: Vec<Value>, keep: Option<&str>) {
        push(parse(name, args, keep));
    }

    fn page_ready(&self) -> bool {
        READY.load(Ordering::SeqCst)
    }

    fn pick_folder(&self, dialog: Dialog) -> Option<PathBuf> {
        file_dialog(dialog).pick_folder()
    }

    fn pick_file(&self, dialog: Dialog) -> Option<PathBuf> {
        file_dialog(dialog).pick_file()
    }

    fn pick_files(&self, dialog: Dialog) -> Vec<PathBuf> {
        file_dialog(dialog).pick_files().unwrap_or_default()
    }

    fn save_file(&self, dialog: Dialog) -> Option<PathBuf> {
        file_dialog(dialog).save_file()
    }

    fn notify(&self, title: &str, body: &str) -> bool {
        crate::tray::notify(title, body)
    }

    fn notifications_available(&self) -> bool {
        crate::tray::notifications_available()
    }

    fn set_reminders_active(&self, active: bool) {
        push(Event::RemindersActive(active));
    }

    fn exit_after(&self, delay_secs: f64) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs_f64(delay_secs.max(0.0)));
            push(Event::Quit);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn request_log_pairs_by_rid() {
        match parse("add_external_request", vec![json!("Kiwi API"), json!("https://x")], Some("r7")) {
            Event::RequestStarted { rid, label, url } => assert_eq!((rid.as_str(), label.as_str(), url.as_str()), ("r7", "Kiwi API", "https://x")),
            other => panic!("{other:?}"),
        }
        match parse("remove_external_request", vec![json!({"$rid": "r7"}), json!(true)], None) {
            Event::RequestFinished { rid, ok } => assert_eq!((rid.as_str(), ok), ("r7", true)),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn pushed_calls_decode_by_name() {
        let e = parse("receive_progress", vec![json!({"done": 3, "total": 9}), json!("Extracting")], None);
        #[derive(serde::Deserialize)]
        struct Progress {
            done: u32,
            total: u32,
        }
        let p: Progress = e.js_arg("receive_progress").unwrap().unwrap();
        assert_eq!((p.done, p.total), (3, 9));
        let (_, label): (Value, String) = e.js_args("receive_progress").unwrap().unwrap();
        assert_eq!(label, "Extracting");
        assert!(e.js_arg::<Value>("receive_other").is_none());
    }
}
