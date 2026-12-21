//! Build TMod, as web/views/modder_tools/build.html and web/js/modder_tools/build.js.

use std::sync::Arc;
use std::time::Duration;

use iced::widget::{button as ibutton, column, container, image, row, text_editor, Space};
use iced::{Alignment, Background, Color, Length, Shadow, Task};
use serde_json::{json, Value};

use super::api::{self, BuildFile, Conflict, Op, PickedFile, Scan, R};
use super::shared::{self, normalize_internal_path};
use super::widgets::*;
use super::{Common, Message as Page, Tab};
use crate::core;
use crate::i18n::{t, tf};
use crate::pages::Cx;
use crate::ui::icons::Icon;
use crate::ui::images;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const SOURCE_PREF: &str = "modder_build_source";
const ROW_H: f32 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Folder,
    Virtual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Output {
    #[default]
    Game,
    Ask,
}

/// The form a user fills in, kept whole so Clear fields can be undone.
#[derive(Debug, Clone)]
struct Fields {
    title: String,
    author: String,
    version: String,
    notes: String,
    tags: Vec<String>,
    subtype: String,
    preview: Option<PickedFile>,
    preview_handle: Option<image::Handle>,
    config: Option<Arc<str>>,
    config_name: String,
}

impl Default for Fields {
    fn default() -> Self {
        Fields { title: String::new(), author: String::new(), version: "1.0".into(), notes: String::new(), tags: Vec::new(), subtype: String::new(), preview: None, preview_handle: None, config: None, config_name: String::new() }
    }
}

#[derive(Debug)]
enum Undo {
    Files(Vec<BuildFile>),
    File(BuildFile),
    Clear(Box<Fields>, Vec<BuildFile>),
}

#[derive(Debug)]
pub struct State {
    f: Fields,
    notes: Area,
    output: Output,
    preview_seq: u64,
    mode: Mode,
    dir: String,
    game_types_only: bool,
    pinned: Vec<String>,
    scanning: bool,
    rescan_queued: bool,
    error: String,
    folder_files: Vec<BuildFile>,
    virtual_files: Vec<BuildFile>,
    clashes: Vec<String>,
    clashes_open: bool,
    conflicts: Vec<Conflict>,
    conflicts_open: bool,
    conflict_gen: u64,
    drop_active: bool,
    dropped: Vec<String>,
    validate: bool,
    building: bool,
    build_game: String,
    pending: Option<Value>,
    exists: bool,
    detecting: bool,
    last_output: String,
    last_game: String,
    draft: Option<(String, String)>,
    undo: Vec<(u64, Undo)>,
    next_undo: u64,
    offset: f32,
}

impl Default for State {
    fn default() -> Self {
        State {
            f: Fields::default(),
            notes: Area::new(Some(shared::NOTES_MAX)),
            output: Output::Game,
            preview_seq: 0,
            mode: Mode::Folder,
            dir: String::new(),
            game_types_only: true,
            pinned: Vec::new(),
            scanning: false,
            rescan_queued: false,
            error: String::new(),
            folder_files: Vec::new(),
            virtual_files: Vec::new(),
            clashes: Vec::new(),
            clashes_open: false,
            conflicts: Vec::new(),
            conflicts_open: false,
            conflict_gen: 0,
            drop_active: false,
            dropped: Vec::new(),
            validate: false,
            building: false,
            build_game: String::new(),
            pending: None,
            exists: false,
            detecting: false,
            last_output: String::new(),
            last_game: String::new(),
            draft: None,
            undo: Vec::new(),
            next_undo: 0,
            offset: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Title(String),
    Author(String),
    Version(String),
    Notes(text_editor::Action),
    Tag(String),
    Subtype(String),
    Output(String),
    PickPreview,
    Preview(R<Option<PickedFile>>),
    PreviewDecoded(u64, R<image::Handle>),
    RemovePreview,
    PickConfig,
    Config(R<Option<PickedFile>>),
    RemoveConfig,
    Mode(Mode),
    GameTypesOnly(bool),
    PickDir,
    Dir(R<Option<String>>),
    Rescan,
    Scanned { dir: String, manual: bool, result: R<Scan> },
    AddFiles,
    Picked(R<Vec<String>>),
    Copied(R<(u64, usize)>),
    Resolved(R<Vec<BuildFile>>),
    DropFlush,
    Detect,
    DetectChecked(R<Vec<String>>),
    Detected(Op<Vec<BuildFile>>),
    CancelDetect,
    CancelBuild,
    Ignore,
    ClearList,
    EditPath(String, String),
    CommitPath,
    Moved { old: String, internal: String, result: R<String> },
    RemoveFile(String),
    Undo(u64),
    Open(String),
    Opened(R<()>),
    ConflictTick(u64),
    Conflicts(u64, R<Vec<Conflict>>),
    ToggleClashes,
    ToggleConflicts,
    Build,
    SavePath(R<Option<String>>),
    BuildChecked(Option<String>, R<Vec<String>>),
    Built(Op<String>),
    Overwrite(bool),
    RemoveTest,
    Removed(R<()>),
    Publish,
    ClearFields,
    Scroll(f32),
}

fn wrap(m: Message) -> Page {
    Page::Build(m)
}

fn opt(s: &str) -> Option<String> {
    Some(s.to_string()).filter(|s| !s.is_empty())
}

impl State {
    fn active(&self) -> &Vec<BuildFile> {
        match self.mode {
            Mode::Folder => &self.folder_files,
            Mode::Virtual => &self.virtual_files,
        }
    }

    fn validation_error(&self) -> Option<&'static str> {
        let preview = self.f.preview.as_ref();
        shared::validate_special(self.active().iter().map(|f| f.internal_path.as_str()), preview.map_or("", |p| p.name.as_str()), preview.is_some(), self.f.config.is_some(), &self.f.title)
    }

    fn invalid(&self, field: &str) -> bool {
        if !self.validate {
            return false;
        }
        match field {
            "source" => self.mode == Mode::Folder && self.dir.is_empty(),
            "title" => self.f.title.trim().is_empty() || shared::has_illegal_title_chars(&self.f.title),
            "author" => self.f.author.trim().is_empty(),
            "version" => self.f.version.trim().is_empty(),
            "notes" => self.notes.value().trim().is_empty() || self.notes.value().trim().chars().count() > shared::NOTES_MAX,
            "tags" => self.f.tags.is_empty(),
            "files" => self.active().is_empty() || self.validation_error().is_some(),
            _ => false,
        }
    }

    fn picker_start(&self, common: &Common) -> Option<String> {
        if self.mode == Mode::Folder && !self.dir.is_empty() {
            return Some(self.dir.clone());
        }
        opt(&common.game)
    }

    fn persist(&self, cx: &mut Cx) {
        let mode = if self.mode == Mode::Virtual { "virtual" } else { "folder" };
        cx.set_pref(SOURCE_PREF, json!({ "mode": mode, "dir": self.dir, "gameTypesOnly": self.game_types_only, "pinned": self.pinned }));
    }

    fn remember_undo(&mut self, undo: Undo) -> u64 {
        self.next_undo += 1;
        self.undo.push((self.next_undo, undo));
        if self.undo.len() > 4 {
            self.undo.remove(0);
        }
        self.next_undo
    }

    /// The installed-mod conflict check, 400ms after the last change, as on the web.
    fn touch(&mut self) -> Task<Page> {
        self.conflict_gen += 1;
        let gen = self.conflict_gen;
        core::after(Duration::from_millis(400)).map(move |_| wrap(Message::ConflictTick(gen)))
    }

    fn watcher(&self, visible: bool) -> Task<Page> {
        let dir = (visible && self.mode == Mode::Folder && !self.dir.is_empty()).then(|| self.dir.clone());
        api::watch_build_source(dir).map(|_| wrap(Message::Ignore))
    }

    fn scan(&mut self, common: &Common, manual: bool) -> Task<Page> {
        if self.mode != Mode::Folder || self.dir.is_empty() {
            return Task::none();
        }
        if self.scanning || self.building {
            self.rescan_queued = true;
            return Task::none();
        }
        self.scanning = true;
        let dir = self.dir.clone();
        let mut keep: Vec<String> = self.folder_files.iter().map(|f| f.path.clone()).collect();
        keep.extend(self.pinned.iter().cloned());
        api::scan_build_source(dir.clone(), opt(&common.game), keep, self.game_types_only).map(move |result| wrap(Message::Scanned { dir: dir.clone(), manual, result }))
    }

    /// Adds files to the dropped list; the number added, 0 when the list would be invalid.
    fn merge_virtual(&mut self, files: Vec<BuildFile>, cx: &mut Cx) -> usize {
        let before = self.virtual_files.len();
        let mut next = self.virtual_files.clone();
        for f in files {
            if !next.iter().any(|e| e.path == f.path) {
                next.push(f);
            }
        }
        let preview = self.f.preview.as_ref();
        if let Some(id) = shared::validate_special(next.iter().map(|f| f.internal_path.as_str()), preview.map_or("", |p| p.name.as_str()), preview.is_some(), self.f.config.is_some(), &self.f.title) {
            cx.toast_problem(t(id));
            return 0;
        }
        self.virtual_files = next;
        self.virtual_files.len() - before
    }

    fn add_paths(&mut self, paths: Vec<String>, common: &Common, cx: &mut Cx) -> Task<Page> {
        if paths.is_empty() {
            return Task::none();
        }
        if self.mode == Mode::Folder {
            if self.dir.is_empty() {
                cx.toast_problem(t("modder_tools.pick_a_source_folder_first"));
                return Task::none();
            }
            return api::copy_into_build_source(paths, self.dir.clone()).map(|r| wrap(Message::Copied(r)));
        }
        api::resolve_build_files(paths, opt(&common.game), self.game_types_only).map(|r| wrap(Message::Resolved(r)))
    }

    fn decode_preview(&mut self) -> Task<Page> {
        self.preview_seq += 1;
        let seq = self.preview_seq;
        let Some(p) = &self.f.preview else { return Task::none() };
        let data = p.data.clone();
        core::blocking("modder-preview", move || shared::data_url_bytes(&data).and_then(|b| images::decode(&b))).map(move |r| wrap(Message::PreviewDecoded(seq, r.and_then(|x| x))))
    }

    fn payload(&self, common: &Common, output: Option<&String>) -> Value {
        let files: Vec<Value> = self.active().iter().map(|f| json!({ "internal_path": f.internal_path, "abs_path": f.path })).collect();
        let preview = self.f.preview.as_ref();
        json!({
            "gamePath": opt(&common.game),
            "outputPath": output,
            "overwrite": output.is_some(),
            "title": self.f.title.trim(),
            "author": self.f.author.trim(),
            "version": self.f.version.trim(),
            "notes": self.notes.value().trim(),
            "tags": self.f.tags,
            "subtype": self.f.subtype,
            "previewBase64": preview.map(|p| p.data.as_ref()),
            "previewName": preview.map_or("preview.png", |p| p.name.as_str()),
            "configBase64": self.f.config.as_deref(),
            "configName": if self.f.config_name.is_empty() { "config.cfg" } else { self.f.config_name.as_str() },
            "files": files,
        })
    }

    fn finish_build(&mut self, common: &Common) -> Task<Page> {
        self.building = false;
        self.pending = None;
        self.exists = false;
        if self.rescan_queued {
            self.rescan_queued = false;
            return self.scan(common, false);
        }
        Task::none()
    }

    fn commit_draft(&mut self, common: &Common, cx: &mut Cx) -> Task<Page> {
        let Some((path, value)) = self.draft.take() else { return Task::none() };
        let Some(file) = self.active().iter().find(|f| f.path == path).cloned() else { return Task::none() };
        let Some(next) = shared::clean_internal_path(&value) else {
            cx.toast_problem(t("modder_tools.that_path_is_not_valid"));
            return Task::none();
        };
        if next == file.internal_path {
            return Task::none();
        }
        let lower = next.to_lowercase();
        if self.active().iter().any(|f| f.path != file.path && f.internal_path.to_lowercase() == lower) {
            cx.toast_problem(t("modder_tools.same_file_path_added_more_than_once"));
            return Task::none();
        }
        if self.mode == Mode::Virtual {
            if let Some(f) = self.virtual_files.iter_mut().find(|f| f.path == file.path) {
                f.internal_path = next;
                f.matched = None;
            }
            return self.touch();
        }
        let old = file.path.clone();
        let _ = common;
        api::move_build_file(self.dir.clone(), file.path, next.clone()).map(move |result| wrap(Message::Moved { old: old.clone(), internal: next.clone(), result }))
    }
}

/// Restores the saved source settings, as the web reads `modder_build_source` at mount.
pub fn hydrate(state: &mut State, cx: &Cx) {
    let Some(saved) = cx.shared.settings.pref(SOURCE_PREF) else { return };
    state.mode = if saved.get("mode").and_then(Value::as_str) == Some("virtual") { Mode::Virtual } else { Mode::Folder };
    state.dir = saved.get("dir").and_then(Value::as_str).unwrap_or_default().to_string();
    state.game_types_only = saved.get("gameTypesOnly") != Some(&Value::Bool(false));
    state.pinned = saved.get("pinned").and_then(Value::as_array).into_iter().flatten().filter_map(|p| p.as_str().map(String::from)).collect();
}

/// The tab came into view: watch the folder and rescan it.
pub fn shown(state: &mut State, common: &Common) -> Task<Page> {
    let scan = state.scan(common, false);
    Task::batch([state.watcher(true), scan, state.touch()])
}

pub fn hidden(state: &mut State) -> Task<Page> {
    state.drop_active = false;
    state.watcher(false)
}

pub fn game_changed(state: &mut State, common: &Common) -> Task<Page> {
    if common.game.is_empty() && state.output == Output::Game {
        state.output = Output::Ask;
    }
    let scan = state.scan(common, false);
    Task::batch([scan, state.touch()])
}

/// `receive_build_source_changed(dir)` from core's watcher.
pub fn source_changed(state: &mut State, common: &Common, dir: &str) -> Task<Page> {
    if state.mode == Mode::Folder && dir == state.dir {
        return state.scan(common, false);
    }
    Task::none()
}

/// Escape in a path box puts back the saved path, as the web's `@keydown.esc`.
pub fn escape(state: &mut State) {
    state.draft = None;
}

pub fn hovered(state: &mut State, over: bool) {
    state.drop_active = over;
}

pub fn dropped(state: &mut State, path: String) -> Task<Page> {
    state.drop_active = false;
    let first = state.dropped.is_empty();
    state.dropped.push(path);
    if first {
        return core::after(Duration::from_millis(60)).map(|_| wrap(Message::DropFlush));
    }
    Task::none()
}

pub fn update(state: &mut State, common: &mut Common, message: Message, cx: &mut Cx) -> Task<Page> {
    match message {
        Message::Title(v) => {
            state.f.title = v;
            return state.touch();
        }
        Message::Author(v) => state.f.author = v,
        Message::Version(v) => state.f.version = v,
        Message::Notes(action) => state.notes.perform(action),
        Message::Tag(tag) => {
            if let Some(i) = state.f.tags.iter().position(|t| *t == tag) {
                state.f.tags.remove(i);
            } else {
                state.f.tags.push(tag);
            }
        }
        Message::Subtype(v) => state.f.subtype = v,
        Message::Output(v) => state.output = if v == "ask" { Output::Ask } else { Output::Game },
        Message::PickPreview => return api::ask_preview_file(state.picker_start(common)).map(|r| wrap(Message::Preview(r))),
        Message::Preview(Ok(Some(file))) => {
            let path = normalize_internal_path(&shared::preview_internal_path(&state.f.title, &file.name));
            if state.active().iter().any(|f| normalize_internal_path(&f.internal_path) == path) {
                cx.toast_problem(t("modder_tools.preview_image_path_cannot_also_be_includ_01ba5d"));
                return Task::none();
            }
            state.f.preview = Some(file);
            state.f.preview_handle = None;
            return state.decode_preview();
        }
        Message::Preview(Ok(None)) | Message::Config(Ok(None)) => {}
        Message::Preview(Err(e)) | Message::Config(Err(e)) => cx.toast_problem(e),
        Message::PreviewDecoded(seq, result) => {
            if seq == state.preview_seq {
                match result {
                    Ok(h) => state.f.preview_handle = Some(h),
                    Err(e) => cx.toast_problem(e),
                }
            }
        }
        Message::RemovePreview => {
            state.f.preview = None;
            state.f.preview_handle = None;
        }
        Message::PickConfig => return api::ask_config_file(state.picker_start(common)).map(|r| wrap(Message::Config(r))),
        Message::Config(Ok(Some(file))) => {
            state.f.config = Some(file.data);
            state.f.config_name = shared::config_display_name(&state.f.title);
        }
        Message::RemoveConfig => {
            state.f.config = None;
            state.f.config_name.clear();
        }
        Message::Mode(mode) => {
            if state.mode == mode {
                return Task::none();
            }
            let commit = state.commit_draft(common, cx);
            state.mode = mode;
            state.clashes.clear();
            state.offset = 0.0;
            state.persist(cx);
            let scan = state.scan(common, false);
            return Task::batch([commit, state.watcher(true), scan, state.touch()]);
        }
        Message::GameTypesOnly(on) => {
            state.game_types_only = on;
            state.persist(cx);
            return state.scan(common, false);
        }
        Message::PickDir => return api::ask_build_source_directory(opt(&state.dir)).map(|r| wrap(Message::Dir(r))),
        Message::Dir(Ok(Some(dir))) => {
            state.dir = dir;
            state.error.clear();
            state.folder_files.clear();
            state.clashes.clear();
            state.draft = None;
            state.persist(cx);
            let scan = state.scan(common, false);
            return Task::batch([state.watcher(true), scan, state.touch()]);
        }
        Message::Dir(Ok(None)) => {}
        Message::Dir(Err(e)) => cx.toast_problem(e),
        Message::Rescan => return state.scan(common, true),
        Message::Scanned { dir, manual, result } => {
            state.scanning = false;
            let mut tasks = Vec::new();
            if dir == state.dir {
                match result {
                    Err(e) => {
                        state.error = if e.is_empty() { t("modder_tools.could_not_read_source_folder") } else { e };
                        state.folder_files.clear();
                        state.clashes.clear();
                    }
                    Ok(scan) => {
                        state.error.clear();
                        state.folder_files = scan.files;
                        state.clashes = scan.clashes;
                        if scan.moved > 0 {
                            cx.toast(tf("modder_tools.moved_count_files_into_game_folders", &[("count", &scan.moved.to_string())]));
                        } else if manual {
                            cx.toast(tf("modder_tools.folder_rescanned_count_files", &[("count", &state.folder_files.len().to_string())]));
                        }
                    }
                }
                tasks.push(state.touch());
            }
            if state.rescan_queued {
                state.rescan_queued = false;
                tasks.push(state.scan(common, false));
            }
            return Task::batch(tasks);
        }
        Message::AddFiles => return api::ask_build_files(state.picker_start(common)).map(|r| wrap(Message::Picked(r))),
        Message::Picked(Ok(paths)) => return state.add_paths(paths, common, cx),
        Message::Picked(Err(e)) => cx.toast_problem(e),
        Message::DropFlush => {
            let paths = std::mem::take(&mut state.dropped);
            return state.add_paths(paths, common, cx);
        }
        Message::Copied(Ok((copied, skipped))) => {
            if copied > 0 {
                cx.toast(tf("modder_tools.copied_count_files_into_folder", &[("count", &copied.to_string())]));
            }
            if skipped > 0 {
                cx.toast_problem(tf("modder_tools.skipped_count_files_already_in_folder", &[("count", &skipped.to_string())]));
            }
            return state.scan(common, false);
        }
        Message::Copied(Err(e)) | Message::Resolved(Err(e)) => cx.toast_problem(if e.is_empty() { t("modder_tools.an_error_occurred_while_adding_files") } else { e }),
        Message::Resolved(Ok(files)) => {
            let added = state.merge_virtual(files, cx);
            if added > 0 {
                cx.toast(tf("modder_tools.added_count_files", &[("count", &added.to_string())]));
            } else {
                cx.toast_problem(t("modder_tools.no_new_files_to_add"));
            }
            return state.touch();
        }
        Message::Detect => {
            if common.game.is_empty() {
                cx.toast_problem(t("modder_tools.please_select_a_target_game_installation_780071"));
                return Task::none();
            }
            state.detecting = true;
            let paths: Vec<String> = state.virtual_files.iter().map(|f| f.path.clone()).collect();
            if paths.is_empty() {
                return api::detect_override_files(common.game.clone()).map(|r| wrap(Message::Detected(r)));
            }
            return api::missing_files(paths).map(|r| wrap(Message::DetectChecked(r)));
        }
        Message::DetectChecked(result) => {
            if let Ok(missing) = result {
                state.virtual_files.retain(|f| !missing.contains(&f.path));
            }
            return api::detect_override_files(common.game.clone()).map(|r| wrap(Message::Detected(r)));
        }
        Message::Detected(op) => {
            state.detecting = false;
            match op {
                Op::Cancelled => cx.toast(t("modder_tools.override_detection_cancelled")),
                Op::Done(files) => {
                    let added = state.merge_virtual(files, cx);
                    if added == 0 {
                        cx.toast_problem(t("modder_tools.no_new_override_files_found_in_the_sourc_a8f847"));
                    } else {
                        cx.toast(tf("modder_tools.count_override_file_s_successfully_detec_216c6d", &[("count", &added.to_string())]));
                    }
                }
                Op::Failed(e) => cx.toast_problem(tf("modder_tools.error_detecting_overrides_error", &[("error", &e)])),
                Op::FileExists => cx.toast_problem(t("modder_tools.error_detecting_overrides")),
            }
            return state.touch();
        }
        Message::CancelDetect => return api::cancel("detect_overrides").map(|_| wrap(Message::Ignore)),
        Message::CancelBuild => return api::cancel("build_tmod").map(|_| wrap(Message::Ignore)),
        Message::Ignore => {}
        Message::ClearList => {
            let snapshot = std::mem::take(&mut state.virtual_files);
            if !snapshot.is_empty() {
                let id = state.remember_undo(Undo::Files(snapshot));
                cx.toast_undo(t("modder_tools.file_list_cleared"), wrap(Message::Undo(id)));
            }
            return state.touch();
        }
        Message::EditPath(path, value) => {
            let mut task = Task::none();
            if state.draft.as_ref().is_some_and(|(p, _)| *p != path) {
                task = state.commit_draft(common, cx);
            }
            state.draft = Some((path, value));
            return task;
        }
        Message::CommitPath => return state.commit_draft(common, cx),
        Message::Moved { old, internal, result } => match result {
            Ok(path) => {
                state.pinned.retain(|p| *p != old);
                shared::pin(&mut state.pinned, &path, 500);
                state.persist(cx);
                if let Some(f) = state.folder_files.iter_mut().find(|f| f.path == old) {
                    f.path = path;
                    f.internal_path = internal;
                    f.matched = None;
                }
                let scan = state.scan(common, false);
                return Task::batch([scan, state.touch()]);
            }
            Err(e) => cx.toast_problem(if e.is_empty() { t("modder_tools.that_path_is_not_valid") } else { e }),
        },
        Message::RemoveFile(path) => {
            if let Some(i) = state.virtual_files.iter().position(|f| f.path == path) {
                let file = state.virtual_files.remove(i);
                let id = state.remember_undo(Undo::File(file));
                cx.toast_undo(t("modder_tools.removed_file_from_build_list"), wrap(Message::Undo(id)));
            }
            return state.touch();
        }
        Message::Undo(id) => {
            let Some(i) = state.undo.iter().position(|(u, _)| *u == id) else { return Task::none() };
            match state.undo.remove(i).1 {
                Undo::Files(files) => state.virtual_files = files,
                Undo::File(file) => {
                    if !state.virtual_files.iter().any(|f| f.path == file.path) {
                        state.virtual_files.push(file);
                    }
                }
                Undo::Clear(fields, files) => {
                    state.notes.set(&fields.notes);
                    state.f = *fields;
                    state.virtual_files = files;
                }
            }
            return state.touch();
        }
        Message::Open(path) => {
            if path.is_empty() {
                cx.toast_problem(t("common.no_path_selected"));
                return Task::none();
            }
            return api::open_path(path).map(|r| wrap(Message::Opened(r)));
        }
        Message::Opened(Ok(())) => {}
        Message::Opened(Err(e)) => cx.toast_problem(tf("common.failed_to_open_folder_error", &[("error", &e)])),
        Message::ConflictTick(gen) => {
            if gen != state.conflict_gen {
                return Task::none();
            }
            let paths: Vec<String> = state.active().iter().map(|f| f.internal_path.clone()).collect();
            if common.game.is_empty() || paths.is_empty() {
                state.conflicts.clear();
                return Task::none();
            }
            return api::find_mod_conflicts(common.game.clone(), paths, state.f.title.trim().to_string()).map(move |r| wrap(Message::Conflicts(gen, r)));
        }
        Message::Conflicts(gen, result) => {
            if gen == state.conflict_gen {
                state.conflicts = result.unwrap_or_default();
            }
        }
        Message::ToggleClashes => state.clashes_open = !state.clashes_open,
        Message::ToggleConflicts => state.conflicts_open = !state.conflicts_open,
        Message::Build => {
            if state.draft.is_some() {
                let commit = state.commit_draft(common, cx);
                if state.mode == Mode::Folder {
                    return commit.chain(Task::done(wrap(Message::Build)));
                }
                return Task::batch([commit, Task::done(wrap(Message::Build))]);
            }
            state.validate = true;
            let title = state.f.title.trim().to_string();
            let notes = state.notes.value().trim().to_string();
            let problem = if state.mode == Mode::Folder && state.dir.is_empty() {
                Some("modder_tools.pick_a_source_folder_first")
            } else if shared::has_illegal_title_chars(&title) {
                Some("modder_tools.mod_title_contains_illegal_characters_pl_768e5c")
            } else if notes.chars().count() > shared::NOTES_MAX {
                Some("modder_tools.mod_notes_cannot_exceed_220_characters")
            } else if title.is_empty() {
                Some("modder_tools.please_enter_a_mod_title")
            } else if state.f.author.trim().is_empty() {
                Some("modder_tools.please_enter_a_mod_author")
            } else if state.f.version.trim().is_empty() {
                Some("modder_tools.please_enter_a_mod_version")
            } else if notes.is_empty() {
                Some("modder_tools.please_enter_mod_notes_or_a_description")
            } else if state.f.tags.is_empty() {
                Some("modder_tools.please_select_at_least_one_tag")
            } else if state.active().is_empty() {
                Some("modder_tools.please_add_at_least_one_file_to_your_mod")
            } else {
                state.validation_error()
            };
            if let Some(id) = problem {
                cx.toast_problem(t(id));
                return Task::none();
            }
            state.build_game = if state.output == Output::Game { common.game.clone() } else { String::new() };
            if state.build_game.is_empty() {
                return api::ask_tmod_save_path(title, state.picker_start(common)).map(|r| wrap(Message::SavePath(r)));
            }
            return start_build(state, None);
        }
        Message::SavePath(Ok(Some(path))) => return start_build(state, Some(path)),
        Message::SavePath(Ok(None)) => {}
        Message::SavePath(Err(e)) => cx.toast_problem(e),
        Message::BuildChecked(output, result) => {
            if let Ok(missing) = result {
                if !missing.is_empty() {
                    if state.mode == Mode::Virtual {
                        state.virtual_files.retain(|f| !missing.contains(&f.path));
                    }
                    cx.toast_problem(tf("modder_tools.warning_count_file_s_were_missing_from_d_a16fd4", &[("count", &missing.len().to_string())]));
                    state.building = false;
                    let touch = state.touch();
                    return Task::batch([state.scan(common, false), touch]);
                }
            }
            let payload = state.payload(common, output.as_ref());
            state.pending = Some(payload.clone());
            return api::build_tmod(payload).map(|r| wrap(Message::Built(r)));
        }
        Message::Built(op) => {
            match op {
                Op::FileExists => {
                    state.exists = true;
                    return Task::none();
                }
                Op::Cancelled => cx.toast(t("modder_tools.build_cancelled")),
                Op::Done(path) => {
                    cx.toast(tf("modder_tools.tmod_successfully_built_saved_to_path", &[("path", &path)]));
                    state.last_output = path;
                    state.last_game = state.build_game.clone();
                }
                Op::Failed(e) => cx.toast_problem(tf("modder_tools.failed_to_build_tmod_error", &[("error", &e)])),
            }
            return state.finish_build(common);
        }
        Message::Overwrite(yes) => {
            state.exists = false;
            let Some(mut payload) = state.pending.take() else { return Task::none() };
            if !yes {
                cx.toast(t("modder_tools.build_cancelled"));
                return state.finish_build(common);
            }
            payload["overwrite"] = json!(true);
            state.pending = Some(payload.clone());
            return api::build_tmod(payload).map(|r| wrap(Message::Built(r)));
        }
        Message::RemoveTest => {
            if state.last_output.is_empty() || state.last_game.is_empty() {
                return Task::none();
            }
            return api::remove_built_tmod(state.last_output.clone(), state.last_game.clone()).map(|r| wrap(Message::Removed(r)));
        }
        Message::Removed(Ok(())) => {
            state.last_output.clear();
            state.last_game.clear();
            cx.toast(t("modder_tools.test_build_removed"));
            return state.touch();
        }
        Message::Removed(Err(e)) => cx.toast_problem(if e.is_empty() { t("modder_tools.could_not_remove_test_build") } else { e }),
        Message::Publish => {
            if state.last_output.is_empty() {
                return Task::none();
            }
            common.pending_steam_tmod = Some(state.last_output.clone());
            return Task::done(Page::Tab(Tab::Steam));
        }
        Message::ClearFields => {
            let mut snapshot = std::mem::take(&mut state.f);
            snapshot.notes = state.notes.value().to_string();
            let files = std::mem::take(&mut state.virtual_files);
            let had = !snapshot.title.is_empty()
                || !snapshot.author.is_empty()
                || !snapshot.notes.is_empty()
                || !snapshot.subtype.is_empty()
                || snapshot.preview.is_some()
                || snapshot.config.is_some()
                || !snapshot.tags.is_empty()
                || !files.is_empty();
            state.notes.set("");
            state.validate = false;
            state.last_output.clear();
            state.last_game.clear();
            if had {
                let id = state.remember_undo(Undo::Clear(Box::new(snapshot), files));
                cx.toast_undo(t("modder_tools.build_fields_cleared"), wrap(Message::Undo(id)));
            }
            return state.touch();
        }
        Message::Scroll(y) => state.offset = y,
    }
    Task::none()
}

fn start_build(state: &mut State, output: Option<String>) -> Task<Page> {
    state.building = true;
    let paths: Vec<String> = state.active().iter().map(|f| f.path.clone()).collect();
    if paths.is_empty() {
        return Task::done(wrap(Message::BuildChecked(output, Ok(Vec::new()))));
    }
    api::missing_files(paths).map(move |r| wrap(Message::BuildChecked(output.clone(), r)))
}

/// The overwrite question once core found a `.tmod` of that name.
pub fn dialog(state: &State) -> Option<(String, String, Page, Page)> {
    state.exists.then(|| (t("modder_tools.overwrite_existing_tmod"), t("modder_tools.a_file_with_this_name_already_exists_do_b77724"), wrap(Message::Overwrite(true)), wrap(Message::Overwrite(false))))
}

// --- View ----------------------------------------------------------------------------

fn link<'a>(caption: String, on_press: Page) -> El<'a, Page> {
    ibutton(label(caption).wrapping(iced::widget::text::Wrapping::None))
        .padding(0)
        .on_press(on_press)
        .style(|theme, status| {
            let hot = matches!(status, ibutton::Status::Hovered | ibutton::Status::Pressed);
            ibutton::Style { background: None, text_color: if hot { accent(theme) } else { MUTED }, border: border(Color::TRANSPARENT, 0.0), shadow: Shadow::default(), snap: true }
        })
        .into()
}

fn file_row<'a>(state: &'a State, common: &'a Common, file: &'a BuildFile) -> El<'a, Page> {
    let value = match &state.draft {
        Some((p, v)) if *p == file.path => v.as_str(),
        _ => file.internal_path.as_str(),
    };
    let path = file.path.clone();
    let input = field("", value, Some(move |s: String| wrap(Message::EditPath(path.clone(), s)))).on_submit(wrap(Message::CommitPath)).width(Length::Fill);
    let mut top = row![tip(input, t("modder_tools.edit_path_hint"))].spacing(S2).align_y(Alignment::Center);
    if !common.game.is_empty() && file.matched == Some(false) {
        top = top.push(tip(pill(t("modder_tools.not_a_game_file"), PillTone::Warning), t("modder_tools.not_a_game_file_hint")));
    }
    let source = tip(link(file.path.clone(), wrap(Message::Open(file.path.clone()))), t("modder_tools.click_to_open_containing_folder"));
    let mut r = row![column![top, source].spacing(2).width(Length::Fill)].spacing(S2).align_y(Alignment::Center).padding([4, 10]);
    if state.mode == Mode::Virtual {
        r = r.push(small_icon(Icon::Trash, t("modder_tools.remove_file"), wrap(Message::RemoveFile(file.path.clone())), true));
    }
    column![r, divider()].into()
}

pub fn view<'a>(state: &'a State, common: &'a Common) -> El<'a, Page> {
    let left = column![
        labeled(
            t("modder_tools.mod_preview"),
            preview_picker(state.f.preview_handle.as_ref(), wrap(Message::PickPreview), state.f.preview.is_some().then(|| wrap(Message::RemovePreview)))
        ),
        labeled(t("modder_tools.config_file_cfg"), config_row(state.f.config.is_some(), &state.f.title, wrap(Message::PickConfig), wrap(Message::RemoveConfig))),
    ]
    .spacing(S4)
    .width(Length::Fixed(300.0));

    let mut games = vec![Pick::new("", t("modder_tools.no_game_reference"))];
    games.extend(common.installs.iter().map(|g| Pick::new(g.path.clone(), tf("common.name_path", &[("name", &t(&g.name)), ("path", &g.path)]))));
    let game_row = row![
        container(pick_select(games, &common.game, Page::Game)).width(Length::Fill),
        icon_button(Icon::FolderOpen, t("common.open_selected_game_folder"), (!common.game.is_empty()).then(|| wrap(Message::Open(common.game.clone())))),
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let outputs = vec![
        Pick::new("game", if common.game.is_empty() { t("modder_tools.game_mods_folder_no_game") } else { t("modder_tools.game_mods_folder") }),
        Pick::new("ask", t("modder_tools.choose_location")),
    ];
    let output_key = if state.output == Output::Ask { "ask" } else { "game" };
    let right = column![
        row![
            container(labeled(t("modder_tools.game_layout_reference"), game_row)).width(Length::FillPortion(2)),
            container(labeled(t("modder_tools.save_built_tmod_to"), pick_select(outputs, output_key, |k| wrap(Message::Output(k))))).width(Length::FillPortion(1)),
        ]
        .spacing(CONTROL_GAP),
        row![
            container(labeled(t("modder_tools.mod_title"), field_state(&t("modder_tools.my_awesome_mod"), &state.f.title, state.invalid("title"), Some(|s| wrap(Message::Title(s)))))).width(Length::FillPortion(2)),
            container(labeled(t("modder_tools.authors"), field_state(&t("modder_tools.author_1_author_2"), &state.f.author, state.invalid("author"), Some(|s| wrap(Message::Author(s)))))).width(Length::FillPortion(2)),
            container(labeled(t("modder_tools.version"), field_state("", &state.f.version, state.invalid("version"), Some(|s| wrap(Message::Version(s)))))).width(Length::FillPortion(1)),
        ]
        .spacing(CONTROL_GAP),
    ]
    .spacing(S3)
    .width(Length::Fill);

    let notes = labeled(t("modder_tools.notes"), area(&state.notes, t("modder_tools.enter_mod_description_or_notes"), 3, state.invalid("notes"), |a| wrap(Message::Notes(a))));
    let tags = labeled(t("modder_tools.tags"), tag_picker(&state.f.tags, state.invalid("tags"), |tag| wrap(Message::Tag(tag))));
    let subtype = labeled(t("modder_tools.subtype"), pick_select(subtype_picks(), &state.f.subtype, |k| wrap(Message::Subtype(k))));

    let mut col = column![
        row![left, right].spacing(S5),
        divider(),
        notes,
        row![container(tags).width(Length::FillPortion(2)), container(subtype).width(Length::FillPortion(1))].spacing(CONTROL_GAP).align_y(Alignment::Start),
        source_section(state, common),
        file_list(state, common),
    ]
    .spacing(S4);

    if !state.clashes.is_empty() {
        let lines = state.clashes.iter().map(|p| label(p.clone()).into()).collect();
        col = col.push(problems(Icon::Warning, tf("modder_tools.count_files_not_moved_target_exists", &[("count", &state.clashes.len().to_string())]), state.clashes_open, wrap(Message::ToggleClashes), None, lines));
    }
    if !state.conflicts.is_empty() {
        let lines = state.conflicts.iter().map(|c| tip(row![body(c.name.clone()), label(format!(": {}", c.paths.join(", ")))].align_y(Alignment::Center), c.file.clone())).collect();
        col = col.push(problems(
            Icon::Warning,
            tf("modder_tools.count_installed_mods_change_same_files", &[("count", &state.conflicts.len().to_string())]),
            state.conflicts_open,
            wrap(Message::ToggleConflicts),
            Some(t("modder_tools.installed_mod_conflict_hint")),
            lines,
        ));
    }
    col = col.push(actions(state, common));
    card(col).into()
}

pub fn config_row<'a>(has: bool, title: &str, on_pick: Page, on_remove: Page) -> El<'a, Page> {
    let shown = if has { shared::config_display_name(title) } else { String::new() };
    let mut r = row![readout(&t("modder_tools.optional_ui_config_file"), &shown, false), button(Kind::Primary, Some(Icon::FolderOpen), t("common.browse"), Some(on_pick))].spacing(S2).align_y(Alignment::Center);
    if has {
        r = r.push(small_icon(Icon::Close, t("modder_tools.remove_config_file"), on_remove, true));
    }
    r.into()
}

pub fn tag_picker<'a>(selected: &'a [String], invalid: bool, f: impl Fn(String) -> Page + 'a) -> El<'a, Page> {
    let options: Vec<(String, String)> = shared::TAGS.iter().map(|t| (t.to_string(), t.to_string())).collect();
    let chips = multi_select(options, selected, f);
    if invalid {
        container(chips).padding(S1).style(|_| container::Style { border: border(DANGER, RADIUS_CONTROL), ..Default::default() }).into()
    } else {
        chips
    }
}

pub fn subtype_picks() -> Vec<Pick> {
    let mut v = vec![Pick::new("", t("modder_tools.no_subtype"))];
    v.extend(shared::SUBTYPES.iter().map(|s| Pick::new(*s, *s)));
    v
}

fn source_section<'a>(state: &'a State, common: &'a Common) -> El<'a, Page> {
    let switch = segmented(
        vec![(Mode::Folder, Some(Icon::FolderTree), t("modder_tools.source_folder")), (Mode::Virtual, Some(Icon::Paperclip), t("modder_tools.dropped_files"))],
        state.mode,
        |m| wrap(Message::Mode(m)),
    );
    let head = row![
        label(t("modder_tools.mod_files")).width(Length::Fill),
        tip(checkbox(t("modder_tools.game_file_types_only"), state.game_types_only, |on| wrap(Message::GameTypesOnly(on))), t("modder_tools.game_file_types_only_hint")),
        switch,
    ]
    .spacing(S4)
    .align_y(Alignment::Center);
    let (controls, hint): (El<'a, Page>, El<'a, Page>) = match state.mode {
        Mode::Folder => {
            let controls = row![
                iced::widget::mouse_area(readout(&t("modder_tools.pick_a_folder_with_your_mod_files"), &state.dir, state.invalid("source")))
                    .on_press(wrap(Message::PickDir))
                    .interaction(iced::mouse::Interaction::Pointer),
                button(Kind::Primary, Some(Icon::FolderOpen), t("common.browse"), Some(wrap(Message::PickDir))),
                icon_button(Icon::External, t("modder_tools.open_source_folder"), (!state.dir.is_empty()).then(|| wrap(Message::Open(state.dir.clone())))),
                icon_button(Icon::RotateLeft, t("modder_tools.rescan_folder"), (!state.dir.is_empty() && !state.scanning).then(|| wrap(Message::Rescan))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center);
            let hint: El<'a, Page> = if !state.error.is_empty() {
                note(state.error.clone(), true)
            } else if !state.dir.is_empty() {
                let text_id = if common.game.is_empty() { "modder_tools.watching_folder_no_game" } else { "modder_tools.watching_folder_auto_fix" };
                row![container(Space::new().width(8).height(8)).style(|_| container::Style { background: Some(Background::Color(SUCCESS)), border: border(SUCCESS, RADIUS_PILL), ..Default::default() }), label(t(text_id))]
                    .spacing(S2)
                    .align_y(Alignment::Center)
                    .into()
            } else {
                note(t("modder_tools.folder_mode_hint"), false)
            };
            (controls.into(), hint)
        }
        Mode::Virtual => {
            let detect: El<'a, Page> = if state.detecting {
                row![button(Kind::Secondary, Some(Icon::Search), t("modder_tools.import_game_overrides"), None), button(Kind::Ghost, Some(Icon::Close), t("common.cancel"), Some(wrap(Message::CancelDetect)))].spacing(S2).into()
            } else {
                tip(button(Kind::Secondary, Some(Icon::Search), t("modder_tools.import_game_overrides"), (!common.game.is_empty()).then(|| wrap(Message::Detect))), t("modder_tools.import_game_overrides_hint"))
            };
            let controls = row![
                button(Kind::Primary, Some(Icon::Plus), t("modder_tools.add_files"), Some(wrap(Message::AddFiles))),
                detect,
                button(Kind::Secondary, Some(Icon::Trash), t("modder_tools.clear_list"), (!state.virtual_files.is_empty()).then(|| wrap(Message::ClearList))),
            ]
            .spacing(S2)
            .align_y(Alignment::Center);
            let hint = note(t(if common.game.is_empty() { "modder_tools.virtual_mode_hint_no_game" } else { "modder_tools.virtual_mode_hint" }), false);
            (controls.into(), hint)
        }
    };
    column![head, controls, hint].spacing(S2).into()
}

fn file_list<'a>(state: &'a State, common: &'a Common) -> El<'a, Page> {
    let files = state.active();
    let mut head = row![text(t("modder_tools.file"), FS_LABEL, MUTED, iced::font::Weight::Bold)].spacing(S2).align_y(Alignment::Center).padding([8, 10]);
    if !files.is_empty() {
        head = head.push(badge(files.len().to_string(), PillTone::Neutral));
    }
    let content: El<'a, Page> = if state.drop_active {
        let caption = if state.mode == Mode::Folder { t("modder_tools.drop_to_copy_into_folder") } else { t("modder_tools.drop_to_add_files") };
        container(row![icon(Icon::Paperclip, 18.0, MUTED), body(caption)].spacing(S2).align_y(Alignment::Center)).center_x(Length::Fill).center_y(Length::Fixed(160.0)).into()
    } else if files.is_empty() {
        let caption = if state.mode == Mode::Folder && state.dir.is_empty() { t("modder_tools.no_folder_selected_drop_hint") } else { t("modder_tools.drop_files_or_folders_here") };
        container(row![icon(Icon::Paperclip, 18.0, MUTED), label(caption)].spacing(S2).align_y(Alignment::Center)).center_x(Length::Fill).center_y(Length::Fixed(120.0)).into()
    } else {
        let height = (files.len() as f32 * ROW_H).min(ROW_H * 6.0);
        container(virtual_list(files.len(), ROW_H, state.offset, move |i| file_row(state, common, &files[i]), |y| wrap(Message::Scroll(y)))).height(Length::Fixed(height)).into()
    };
    well(column![head, divider(), content], state.invalid("files"), state.drop_active)
}

fn actions<'a>(state: &'a State, common: &'a Common) -> El<'a, Page> {
    let build: El<'a, Page> = if state.building {
        row![
            container(button(Kind::Primary, Some(Icon::RotateLeft), t("modder_tools.compiling_tmod"), None)).width(Length::Fill),
            button(Kind::Ghost, Some(Icon::Close), t("common.cancel"), Some(wrap(Message::CancelBuild)))
        ]
        .spacing(S2)
        .width(Length::Fill)
        .into()
    } else {
        container(button(Kind::Primary, Some(Icon::Toolbox), t("modder_tools.build_tmod"), Some(wrap(Message::Build)))).width(Length::Fill).into()
    };
    let has_output = !state.last_output.is_empty();
    let mut r = row![build, icon_button(Icon::FolderOpen, t("modder_tools.open_built_tmod_folder"), has_output.then(|| wrap(Message::Open(state.last_output.clone()))))].spacing(CONTROL_GAP).align_y(Alignment::Center);
    if common.steam_supported {
        r = r.push(tip(button(Kind::Secondary, Some(Icon::Send), t("modder_tools.publish_build_to_workshop"), has_output.then(|| wrap(Message::Publish))), t("modder_tools.publish_build_to_workshop_hint")));
    }
    if !state.last_game.is_empty() {
        r = r.push(tip(button(Kind::Danger, Some(Icon::Trash), t("modder_tools.remove_test_build"), Some(wrap(Message::RemoveTest))), t("modder_tools.remove_test_build_hint")));
    }
    r.push(button(Kind::Secondary, Some(Icon::RotateLeft), t("modder_tools.clear_fields"), Some(wrap(Message::ClearFields)))).into()
}
