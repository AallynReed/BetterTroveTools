//! Edit TMod, as web/views/modder_tools/edit_tmod.html and web/js/modder_tools/edit_tmod.js.
//! The archive's files stay in memory as data URLs behind `Arc`s, so snapshots for undo
//! and "restore original" share them instead of copying.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use iced::widget::{column, container, image, row, text_editor, Space};
use iced::{Alignment, Length, Task};
use serde_json::{json, Value};

use super::api::{self, Added, Loaded, Op, PickedFile, R};
use super::build::{config_row, subtype_picks, tag_picker};
use super::shared::{self, normalize_internal_path as key_of};
use super::widgets::*;
use super::{Common, Message as Page};
use crate::core;
use crate::i18n::{t, tf};
use crate::pages::Cx;
use crate::ui::icons::Icon;
use crate::ui::images;
use crate::ui::theme::*;
use crate::ui::widgets::*;

const ROW_H: f32 = 52.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Archive,
    Disk,
    Tmod,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EditFile {
    internal_path: String,
    name: String,
    source: Source,
    path: String,
    imported_from: String,
    data: Arc<str>,
    removed: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Snap {
    loaded: bool,
    tmod_path: String,
    file_name: String,
    title: String,
    author: String,
    version: String,
    notes: String,
    tags: Vec<String>,
    subtype: String,
    files: Vec<EditFile>,
    preview: Option<Arc<str>>,
    preview_name: String,
    config: Option<Arc<str>>,
    config_name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Author,
    Version,
    Notes,
    Tags,
    Subtype,
    Preview,
    Config,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Replace,
    Keep,
    ReplaceAll,
}

#[derive(Debug)]
enum Undo {
    Session(Box<Snap>),
    Preview(Option<Arc<str>>, String),
    Config(Option<Arc<str>>, String),
    Files(Vec<EditFile>),
    FileAt(usize, EditFile),
}

#[derive(Debug)]
struct Import {
    source: String,
    previous: Vec<EditFile>,
    merged: Vec<EditFile>,
    queue: VecDeque<EditFile>,
    replace_all: bool,
    current: Option<(usize, EditFile)>,
}

#[derive(Debug)]
pub struct State {
    cur: Snap,
    notes: Area,
    original: Option<Snap>,
    previous: Option<Snap>,
    prior: bool,
    preview_handle: Option<image::Handle>,
    preview_seq: u64,
    validate: bool,
    loading: bool,
    saving: bool,
    exists: bool,
    pending: Option<Value>,
    missing: HashSet<String>,
    missing_gen: u64,
    selected: HashSet<String>,
    import: Option<Import>,
    undo: Vec<(u64, Undo)>,
    next_undo: u64,
    offset: f32,
}

impl Default for State {
    fn default() -> Self {
        State {
            cur: Snap { version: "1.0".into(), ..Snap::default() },
            notes: Area::new(Some(shared::NOTES_MAX)),
            original: None,
            previous: None,
            prior: false,
            preview_handle: None,
            preview_seq: 0,
            validate: false,
            loading: false,
            saving: false,
            exists: false,
            pending: None,
            missing: HashSet::new(),
            missing_gen: 0,
            selected: HashSet::new(),
            import: None,
            undo: Vec::new(),
            next_undo: 0,
            offset: 0.0,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Browse,
    Picked(R<Option<String>>),
    Loaded(R<Loaded>),
    Title(String),
    Author(String),
    Version(String),
    Notes(text_editor::Action),
    Tag(String),
    Subtype(String),
    Restore(Field),
    PickPreview,
    Preview(R<Option<PickedFile>>),
    PreviewDecoded(u64, R<image::Handle>),
    RemovePreview,
    PickConfig,
    Config(R<Option<PickedFile>>),
    RemoveConfig,
    AddFiles,
    Added(R<Added>),
    AddFromTmod,
    ImportPicked(R<Option<String>>),
    ImportLoaded(String, R<Loaded>),
    Conflict(Choice),
    Replace(String),
    Replaced(String, R<Option<PickedFile>>),
    RestoreOriginal(String),
    RestoreRemoved(String),
    Remove(String),
    MissingTick(u64),
    Missing(u64, R<Vec<String>>),
    Select(String),
    SelectAll,
    ExtractSelected,
    ExtractDest(R<Option<String>>),
    Extracted(R<(u64, usize)>),
    Save,
    Saved(Op<(String, String)>),
    Overwrite(bool),
    Cancel,
    Ignore,
    Undo(u64),
    Scroll(f32),
}

fn wrap(m: Message) -> Page {
    Page::EditTmod(m)
}

fn active(files: &[EditFile]) -> impl Iterator<Item = &EditFile> {
    files.iter().filter(|f| !f.removed)
}

fn validation(files: &[EditFile], cur: &Snap) -> Option<&'static str> {
    shared::validate_special(active(files).map(|f| f.internal_path.as_str()), &cur.preview_name, cur.preview.is_some(), cur.config.is_some(), &cur.title)
}

fn data_url(v: &str) -> Option<Arc<str>> {
    (!v.is_empty()).then(|| Arc::from(v))
}

impl State {
    fn snapshot(&self) -> Snap {
        let mut s = self.cur.clone();
        s.notes = self.notes.value().to_string();
        s
    }

    fn apply(&mut self, snap: Snap) -> Task<Page> {
        self.notes.set(&snap.notes);
        self.cur = snap;
        self.preview_handle = None;
        Task::batch([self.decode_preview(), self.touch()])
    }

    fn remember(&mut self, undo: Undo) -> u64 {
        self.next_undo += 1;
        self.undo.push((self.next_undo, undo));
        if self.undo.len() > 4 {
            self.undo.remove(0);
        }
        self.next_undo
    }

    fn index(&self, key: &str) -> Option<usize> {
        self.cur.files.iter().position(|f| key_of(&f.internal_path) == key)
    }

    fn original_file(&self, key: &str) -> Option<&EditFile> {
        self.original.as_ref()?.files.iter().find(|f| key_of(&f.internal_path) == key)
    }

    fn changed(&self, field: Field) -> bool {
        let Some(o) = &self.original else { return false };
        match field {
            Field::Title => self.cur.title != o.title,
            Field::Author => self.cur.author != o.author,
            Field::Version => self.cur.version != o.version,
            Field::Notes => self.notes.value() != o.notes,
            Field::Tags => self.cur.tags != o.tags,
            Field::Subtype => self.cur.subtype != o.subtype,
            Field::Preview => self.cur.preview != o.preview || self.cur.preview_name != o.preview_name,
            Field::Config => self.cur.config != o.config || self.cur.config_name != o.config_name,
        }
    }

    fn invalid(&self, field: &str) -> bool {
        if !self.validate {
            return false;
        }
        let notes = self.notes.value().trim();
        match field {
            "source" => self.cur.tmod_path.is_empty() || !self.cur.loaded,
            "title" => self.cur.title.trim().is_empty() || shared::has_illegal_title_chars(&self.cur.title),
            "author" => self.cur.author.trim().is_empty(),
            "version" => self.cur.version.trim().is_empty(),
            "notes" => notes.is_empty() || notes.chars().count() > shared::NOTES_MAX,
            "tags" => self.cur.tags.is_empty(),
            "files" => active(&self.cur.files).next().is_none() || validation(&self.cur.files, &self.cur).is_some(),
            _ => false,
        }
    }

    fn decode_preview(&mut self) -> Task<Page> {
        self.preview_seq += 1;
        let seq = self.preview_seq;
        let Some(data) = self.cur.preview.clone() else {
            self.preview_handle = None;
            return Task::none();
        };
        core::blocking("modder-edit-preview", move || shared::data_url_bytes(&data).and_then(|b| images::decode(&b))).map(move |r| wrap(Message::PreviewDecoded(seq, r.and_then(|x| x))))
    }

    /// The not-in-game check, 300ms after the last change.
    fn touch(&mut self) -> Task<Page> {
        self.missing_gen += 1;
        let gen = self.missing_gen;
        core::after(Duration::from_millis(300)).map(move |_| wrap(Message::MissingTick(gen)))
    }

    fn load(&mut self, cx: &mut Cx) -> Task<Page> {
        self.validate = true;
        if self.cur.tmod_path.is_empty() {
            cx.toast_problem(t("modder_tools.please_select_a_source_tmod_file"));
            return Task::none();
        }
        self.loading = true;
        api::load_tmod_for_edit(self.cur.tmod_path.clone()).map(|r| wrap(Message::Loaded(r)))
    }

    fn reset(&mut self) {
        let path = std::mem::take(&mut self.cur.tmod_path);
        self.cur = Snap { tmod_path: path, version: "1.0".into(), ..Snap::default() };
        self.notes.set("");
        self.preview_handle = None;
    }

    /// Works through an import, stopping at the next file that is already in the archive.
    fn step_import(&mut self, cx: &mut Cx) -> Task<Page> {
        let Some(mut imp) = self.import.take() else { return Task::none() };
        while let Some(file) = imp.queue.pop_front() {
            match imp.merged.iter().position(|f| key_of(&f.internal_path) == key_of(&file.internal_path)) {
                Some(i) if imp.replace_all => imp.merged[i] = file,
                Some(i) => {
                    imp.current = Some((i, file));
                    self.import = Some(imp);
                    return Task::none();
                }
                None => imp.merged.push(file),
            }
        }
        if let Some(id) = validation(&imp.merged, &self.cur) {
            cx.toast_problem(t(id));
            return Task::none();
        }
        self.cur.files = imp.merged;
        let undo = self.remember(Undo::Files(imp.previous));
        cx.toast_undo(t("modder_tools.imported_files_from_another_tmod_restore_37f81b"), wrap(Message::Undo(undo)));
        self.touch()
    }
}

pub fn game_changed(state: &mut State) -> Task<Page> {
    state.touch()
}

fn loaded_files(files: Vec<api::LoadedFile>, source: Source, from: &str) -> Vec<EditFile> {
    files
        .into_iter()
        .map(|f| {
            let name = if f.name.is_empty() { f.internal_path.rsplit('/').next().unwrap_or_default().to_string() } else { f.name };
            let src = match (source, f.source.as_str()) {
                (Source::Tmod, _) => Source::Tmod,
                (_, "disk") => Source::Disk,
                (_, "tmod") => Source::Tmod,
                _ => Source::Archive,
            };
            EditFile { internal_path: f.internal_path, name, source: src, path: if source == Source::Tmod { String::new() } else { f.path }, imported_from: from.to_string(), data: f.data, removed: false }
        })
        .collect()
}

pub fn update(state: &mut State, common: &mut Common, message: Message, cx: &mut Cx) -> Task<Page> {
    match message {
        Message::Browse => return api::ask_tmod_file().map(|r| wrap(Message::Picked(r))),
        Message::Picked(Ok(Some(file))) => {
            let has = state.cur.loaded || !state.cur.tmod_path.is_empty() || !state.cur.title.is_empty() || !state.cur.files.is_empty();
            state.prior = has;
            if has {
                state.previous = Some(state.snapshot());
            }
            state.reset();
            if state.cur.tmod_path != file {
                state.selected.clear();
            }
            state.cur.tmod_path = file;
            return state.load(cx);
        }
        Message::Picked(Ok(None)) | Message::Ignore => {}
        Message::Picked(Err(e)) => cx.toast_problem(e),
        Message::Loaded(result) => {
            state.loading = false;
            let prior = std::mem::take(&mut state.prior);
            match result {
                Err(e) => cx.toast_problem(tf("modder_tools.failed_to_load_tmod_error", &[("error", &e)])),
                Ok(d) => {
                    let snap = Snap {
                        loaded: true,
                        tmod_path: if d.tmod_path.is_empty() { state.cur.tmod_path.clone() } else { d.tmod_path },
                        file_name: d.file_name,
                        title: d.title,
                        author: d.author,
                        version: if d.version.is_empty() { "1.0".into() } else { d.version },
                        notes: d.notes,
                        tags: d.tags,
                        subtype: d.subtype,
                        files: loaded_files(d.files, Source::Archive, ""),
                        preview: data_url(&d.preview),
                        preview_name: d.preview_name,
                        config: data_url(&d.config),
                        config_name: d.config_name,
                    };
                    state.original = Some(snap.clone());
                    let task = state.apply(snap);
                    cx.toast(t("modder_tools.tmod_loaded_into_memory_and_ready_to_edi_fd4dba"));
                    if prior {
                        if let Some(prev) = state.previous.clone() {
                            let id = state.remember(Undo::Session(Box::new(prev)));
                            cx.toast_undo(t("modder_tools.loaded_a_new_tmod_restore_previous_in_me_60035d"), wrap(Message::Undo(id)));
                        }
                    }
                    return task;
                }
            }
        }
        Message::Title(v) => state.cur.title = v,
        Message::Author(v) => state.cur.author = v,
        Message::Version(v) => state.cur.version = v,
        Message::Notes(a) => state.notes.perform(a),
        Message::Tag(tag) => {
            if let Some(i) = state.cur.tags.iter().position(|t| *t == tag) {
                state.cur.tags.remove(i);
            } else {
                state.cur.tags.push(tag);
            }
        }
        Message::Subtype(v) => state.cur.subtype = v,
        Message::Restore(field) => {
            let Some(o) = state.original.clone() else { return Task::none() };
            let mut task = Task::none();
            match field {
                Field::Title => state.cur.title = o.title,
                Field::Author => state.cur.author = o.author,
                Field::Version => state.cur.version = o.version,
                Field::Notes => state.notes.set(&o.notes),
                Field::Tags => state.cur.tags = o.tags,
                Field::Subtype => state.cur.subtype = o.subtype,
                Field::Preview => {
                    state.cur.preview = o.preview;
                    state.cur.preview_name = o.preview_name;
                    task = state.decode_preview();
                }
                Field::Config => {
                    state.cur.config = o.config;
                    state.cur.config_name = o.config_name;
                }
            }
            cx.toast(t("modder_tools.field_restored"));
            return task;
        }
        Message::PickPreview => {
            if common.game.is_empty() {
                cx.toast_problem(t("modder_tools.please_select_a_target_game_installation_780071"));
                return Task::none();
            }
            return api::ask_preview_file(Some(common.game.clone())).map(|r| wrap(Message::Preview(r)));
        }
        Message::Preview(Ok(Some(file))) => {
            let path = key_of(&shared::preview_internal_path(&state.cur.title, &file.name));
            if state.cur.files.iter().any(|f| key_of(&f.internal_path) == path) {
                cx.toast_problem(t("modder_tools.preview_image_path_cannot_also_be_includ_01ba5d"));
                return Task::none();
            }
            let undo = Undo::Preview(state.cur.preview.take(), std::mem::take(&mut state.cur.preview_name));
            state.cur.preview = Some(file.data);
            state.cur.preview_name = file.name;
            let id = state.remember(undo);
            cx.toast_undo(t("modder_tools.preview_updated_restore_previous_preview"), wrap(Message::Undo(id)));
            return state.decode_preview();
        }
        Message::Preview(Ok(None)) | Message::Config(Ok(None)) | Message::Replaced(_, Ok(None)) | Message::ImportPicked(Ok(None)) | Message::ExtractDest(Ok(None)) => {}
        Message::Preview(Err(e)) | Message::Config(Err(e)) | Message::Replaced(_, Err(e)) | Message::ImportPicked(Err(e)) | Message::ExtractDest(Err(e)) => cx.toast_problem(e),
        Message::PreviewDecoded(seq, result) => {
            if seq == state.preview_seq {
                match result {
                    Ok(h) => state.preview_handle = Some(h),
                    Err(e) => cx.toast_problem(e),
                }
            }
        }
        Message::RemovePreview => {
            state.cur.preview = None;
            state.cur.preview_name.clear();
            state.preview_handle = None;
        }
        Message::PickConfig => {
            if common.game.is_empty() {
                cx.toast_problem(t("modder_tools.please_select_a_target_game_installation_780071"));
                return Task::none();
            }
            return api::ask_config_file(Some(common.game.clone())).map(|r| wrap(Message::Config(r)));
        }
        Message::Config(Ok(Some(file))) => {
            let undo = Undo::Config(state.cur.config.take(), std::mem::take(&mut state.cur.config_name));
            state.cur.config = Some(file.data);
            state.cur.config_name = shared::config_display_name(&state.cur.title);
            let id = state.remember(undo);
            cx.toast_undo(t("modder_tools.config_updated_restore_previous_config"), wrap(Message::Undo(id)));
        }
        Message::RemoveConfig => {
            state.cur.config = None;
            state.cur.config_name.clear();
        }
        Message::AddFiles => {
            if common.game.is_empty() {
                cx.toast_problem(t("modder_tools.please_select_a_target_game_installation_780071"));
                return Task::none();
            }
            return api::ask_add_files(common.game.clone()).map(|r| wrap(Message::Added(r)));
        }
        Message::Added(Ok(added)) => {
            if added.rejected > 0 {
                cx.toast_problem(tf("modder_tools.denied_count_file_s_selected_files_must_6dca21", &[("count", &added.rejected.to_string())]));
            }
            if added.rejected_cfg > 0 {
                cx.toast_problem(tf("modder_tools.denied_count_file_s_cfg_files_must_be_ad_7eabd1", &[("count", &added.rejected_cfg.to_string())]));
            }
            if added.files.is_empty() {
                return Task::none();
            }
            let previous = state.cur.files.clone();
            let mut merged = state.cur.files.clone();
            for (path, internal) in added.files {
                let next = EditFile { name: internal.rsplit('/').next().unwrap_or_default().to_string(), internal_path: internal, source: Source::Disk, path, imported_from: String::new(), data: Arc::from(""), removed: false };
                match merged.iter().position(|f| key_of(&f.internal_path) == key_of(&next.internal_path)) {
                    Some(i) => merged[i] = next,
                    None => merged.push(next),
                }
            }
            if let Some(id) = validation(&merged, &state.cur) {
                cx.toast_problem(t(id));
                return Task::none();
            }
            state.cur.files = merged;
            let id = state.remember(Undo::Files(previous));
            cx.toast_undo(t("modder_tools.file_list_updated_restore_previous_file_f38f25"), wrap(Message::Undo(id)));
            return state.touch();
        }
        Message::Added(Err(e)) => cx.toast_problem(if e.is_empty() { t("modder_tools.an_unexpected_error_occurred_while_addin_86eef6") } else { e }),
        Message::AddFromTmod => {
            if !state.cur.loaded || state.cur.tmod_path.is_empty() {
                cx.toast_problem(t("modder_tools.please_load_a_tmod_first"));
                return Task::none();
            }
            return api::ask_tmod_file().map(|r| wrap(Message::ImportPicked(r)));
        }
        Message::ImportPicked(Ok(Some(source))) => {
            let path = source.clone();
            return api::load_tmod_for_edit(source).map(move |r| wrap(Message::ImportLoaded(path.clone(), r)));
        }
        Message::ImportLoaded(source, Err(e)) => {
            let _ = source;
            cx.toast_problem(tf("modder_tools.failed_to_read_source_tmod_error", &[("error", &e)]));
        }
        Message::ImportLoaded(source, Ok(d)) => {
            let imported = loaded_files(d.files, Source::Tmod, &source);
            if imported.is_empty() {
                cx.toast_problem(t("modder_tools.the_selected_tmod_has_no_regular_archive_bcf2ca"));
                return Task::none();
            }
            state.import = Some(Import { source, previous: state.cur.files.clone(), merged: state.cur.files.clone(), queue: imported.into(), replace_all: false, current: None });
            return state.step_import(cx);
        }
        Message::Conflict(choice) => {
            if let Some(imp) = state.import.as_mut() {
                if let Some((i, file)) = imp.current.take() {
                    match choice {
                        Choice::Keep => {}
                        Choice::Replace => imp.merged[i] = file,
                        Choice::ReplaceAll => {
                            imp.replace_all = true;
                            imp.merged[i] = file;
                        }
                    }
                }
            }
            return state.step_import(cx);
        }
        Message::Replace(key) => {
            let start = (!common.game.is_empty()).then(|| common.game.clone());
            return api::ask_import_file(start).map(move |r| wrap(Message::Replaced(key.clone(), r)));
        }
        Message::Replaced(key, Ok(Some(file))) => {
            let Some(i) = state.index(&key) else { return Task::none() };
            let previous = state.cur.files[i].clone();
            let f = &mut state.cur.files[i];
            f.source = Source::Disk;
            f.path = file.path;
            f.data = file.data;
            f.removed = false;
            let id = state.remember(Undo::FileAt(i, previous));
            cx.toast_undo(t("modder_tools.file_replaced_restore_previous_file_data"), wrap(Message::Undo(id)));
        }
        Message::RestoreOriginal(key) => {
            let (Some(original), Some(i)) = (state.original_file(&key).cloned(), state.index(&key)) else { return Task::none() };
            state.cur.files[i] = EditFile { removed: false, ..original };
            cx.toast(t("modder_tools.original_file_restored_from_loaded_archi_0ae641"));
        }
        Message::RestoreRemoved(key) => {
            let Some(i) = state.index(&key) else { return Task::none() };
            state.cur.files[i].removed = false;
            cx.toast(t("modder_tools.file_restored_to_in_memory_build"));
            return state.touch();
        }
        Message::Remove(key) => {
            for f in state.cur.files.iter_mut().filter(|f| key_of(&f.internal_path) == key) {
                f.removed = true;
            }
            return state.touch();
        }
        Message::MissingTick(gen) => {
            if gen != state.missing_gen {
                return Task::none();
            }
            let paths: Vec<String> = active(&state.cur.files).map(|f| f.internal_path.clone()).collect();
            if common.game.is_empty() || paths.is_empty() {
                state.missing.clear();
                return Task::none();
            }
            return api::check_game_paths(common.game.clone(), paths).map(move |r| wrap(Message::Missing(gen, r)));
        }
        Message::Missing(gen, result) => {
            if gen == state.missing_gen {
                state.missing = result.unwrap_or_default().iter().map(|p| key_of(p)).collect();
            }
        }
        Message::Select(key) => {
            if !state.selected.remove(&key) {
                state.selected.insert(key);
            }
        }
        Message::SelectAll => {
            let keys: Vec<String> = active(&state.cur.files).map(|f| key_of(&f.internal_path)).collect();
            if !keys.is_empty() && keys.iter().all(|k| state.selected.contains(k)) {
                state.selected.clear();
            } else {
                state.selected = keys.into_iter().collect();
            }
        }
        Message::ExtractSelected => {
            if selected(state).next().is_none() {
                return Task::none();
            }
            return api::ask_extract_destination().map(|r| wrap(Message::ExtractDest(r)));
        }
        Message::ExtractDest(Ok(Some(dest))) => {
            let files: Vec<Value> = selected(state).map(|f| json!({ "internal_path": f.internal_path, "data": f.data.as_ref(), "path": f.path })).collect();
            if files.is_empty() {
                return Task::none();
            }
            return api::extract_edit_files(dest, files).map(|r| wrap(Message::Extracted(r)));
        }
        Message::Extracted(Ok((count, skipped))) => {
            cx.toast(tf("modder_tools.extracted_count_files", &[("count", &count.to_string())]));
            if skipped > 0 {
                cx.toast_problem(tf("modder_tools.skipped_count_unsafe_paths", &[("count", &skipped.to_string())]));
            }
        }
        Message::Extracted(Err(e)) => cx.toast_problem(if e.is_empty() { t("modder_tools.could_not_extract_files") } else { e }),
        Message::Save => {
            state.validate = true;
            let title = state.cur.title.trim().to_string();
            let notes = state.notes.value().trim().to_string();
            let problem = if !state.cur.loaded || state.cur.tmod_path.is_empty() {
                Some("modder_tools.please_load_a_tmod_first")
            } else if shared::has_illegal_title_chars(&title) {
                Some("modder_tools.mod_title_contains_illegal_characters_pl_768e5c")
            } else if title.is_empty() {
                Some("modder_tools.please_enter_a_mod_title")
            } else if state.cur.author.trim().is_empty() {
                Some("modder_tools.please_enter_a_mod_author")
            } else if state.cur.version.trim().is_empty() {
                Some("modder_tools.please_enter_a_mod_version")
            } else if notes.is_empty() {
                Some("modder_tools.please_enter_mod_notes_or_a_description")
            } else if notes.chars().count() > shared::NOTES_MAX {
                Some("modder_tools.mod_notes_cannot_exceed_220_characters")
            } else if state.cur.tags.is_empty() {
                Some("modder_tools.please_select_at_least_one_tag")
            } else if active(&state.cur.files).next().is_none() {
                Some("modder_tools.please_keep_at_least_one_file_in_your_mo_a6ee09")
            } else {
                validation(&state.cur.files, &state.cur)
            };
            if let Some(id) = problem {
                cx.toast_problem(t(id));
                return Task::none();
            }
            let files: Vec<Value> = active(&state.cur.files)
                .map(|f| {
                    let name = if f.name.is_empty() { f.internal_path.rsplit('/').next().unwrap_or_default() } else { f.name.as_str() };
                    json!({ "internal_path": f.internal_path, "name": name, "path": f.path, "data": f.data.as_ref() })
                })
                .collect();
            let payload = json!({
                "tmodPath": state.cur.tmod_path,
                "title": title,
                "author": state.cur.author.trim(),
                "version": state.cur.version.trim(),
                "notes": notes,
                "tags": state.cur.tags,
                "subtype": state.cur.subtype,
                "previewBase64": state.cur.preview.as_deref(),
                "previewName": if state.cur.preview_name.is_empty() { "preview.png" } else { state.cur.preview_name.as_str() },
                "configBase64": state.cur.config.as_deref(),
                "files": files,
            });
            state.saving = true;
            state.pending = Some(payload.clone());
            return api::save_tmod_in_place(payload).map(|r| wrap(Message::Saved(r)));
        }
        Message::Saved(op) => {
            match op {
                Op::FileExists => {
                    state.exists = true;
                    return Task::none();
                }
                Op::Cancelled => cx.toast(t("modder_tools.tmod_compile_cancelled")),
                Op::Done((path, file_name)) => {
                    if !path.is_empty() {
                        state.cur.tmod_path = path.clone();
                    }
                    if !file_name.is_empty() {
                        state.cur.file_name = file_name;
                    }
                    cx.toast(tf("modder_tools.tmod_successfully_compiled_in_place_save_04c434", &[("path", &path)]));
                    state.saving = false;
                    state.pending = None;
                    return state.load(cx);
                }
                Op::Failed(e) => cx.toast_problem(tf("modder_tools.failed_to_compile_tmod_error", &[("error", &e)])),
            }
            state.saving = false;
            state.pending = None;
        }
        Message::Overwrite(yes) => {
            state.exists = false;
            let Some(mut payload) = state.pending.take() else { return Task::none() };
            if !yes {
                state.saving = false;
                cx.toast(t("modder_tools.tmod_compile_cancelled"));
                return Task::none();
            }
            payload["overwrite"] = json!(true);
            state.pending = Some(payload.clone());
            return api::save_tmod_in_place(payload).map(|r| wrap(Message::Saved(r)));
        }
        Message::Cancel => return api::cancel("build_tmod").map(|_| wrap(Message::Ignore)),
        Message::Undo(id) => {
            let Some(i) = state.undo.iter().position(|(u, _)| *u == id) else { return Task::none() };
            match state.undo.remove(i).1 {
                Undo::Session(snap) => {
                    let task = state.apply(*snap);
                    cx.toast(t("modder_tools.previous_edit_tmod_session_restored"));
                    return task;
                }
                Undo::Preview(data, name) => {
                    state.cur.preview = data;
                    state.cur.preview_name = name;
                    return state.decode_preview();
                }
                Undo::Config(data, name) => {
                    state.cur.config = data;
                    state.cur.config_name = name;
                }
                Undo::Files(files) => {
                    state.cur.files = files;
                    return state.touch();
                }
                Undo::FileAt(i, file) => {
                    if i < state.cur.files.len() {
                        state.cur.files[i] = file;
                    }
                }
            }
        }
        Message::Scroll(y) => state.offset = y,
    }
    Task::none()
}

fn selected(state: &State) -> impl Iterator<Item = &EditFile> {
    active(&state.cur.files).filter(|f| state.selected.contains(&key_of(&f.internal_path)))
}

/// The overwrite question, or the add-from-TMod conflict with its three answers.
pub fn dialog(state: &State) -> Option<(El<'_, Page>, Page)> {
    if state.exists {
        let actions = vec![
            button(Kind::Ghost, None, t("common.cancel"), Some(wrap(Message::Overwrite(false)))),
            button(Kind::Danger, None, t("common.overwrite"), Some(wrap(Message::Overwrite(true)))),
        ];
        let card = crate::ui::widgets::dialog(t("modder_tools.overwrite_existing_tmod"), Some(Icon::Warning), body(t("modder_tools.a_file_with_the_title_based_file_name_al_bd480d")).color(MUTED), actions, wrap(Message::Overwrite(false)), 460.0);
        return Some((card, wrap(Message::Overwrite(false))));
    }
    let imp = state.import.as_ref()?;
    let (_, file) = imp.current.as_ref()?;
    let text_value = tf("modder_tools.a_file_already_exists_at_path_keep_the_c_04ce6f", &[("path", &file.internal_path), ("source", &imp.source)]);
    let actions = vec![
        button(Kind::Ghost, None, t("modder_tools.keep_current"), Some(wrap(Message::Conflict(Choice::Keep)))),
        button(Kind::Secondary, None, t("modder_tools.replace_all_remaining"), Some(wrap(Message::Conflict(Choice::ReplaceAll)))),
        button(Kind::Danger, None, t("modder_tools.replace"), Some(wrap(Message::Conflict(Choice::Replace)))),
    ];
    let card = crate::ui::widgets::dialog(t("modder_tools.file_conflict"), Some(Icon::Warning), body(text_value).color(MUTED), actions, wrap(Message::Conflict(Choice::Keep)), 520.0);
    Some((card, wrap(Message::Conflict(Choice::Keep))))
}

// --- View ----------------------------------------------------------------------------

fn restore(state: &State, field: Field, tip_id: &str) -> Option<(Icon, String, Page)> {
    state.changed(field).then(|| (Icon::RotateLeft, t(tip_id), wrap(Message::Restore(field))))
}

pub fn view<'a>(state: &'a State, common: &'a Common) -> El<'a, Page> {
    let source = row![
        readout(&t("modder_tools.select_a_tmod_file"), &state.cur.tmod_path, state.invalid("source")),
        button(Kind::Primary, Some(Icon::FolderOpen), t("common.browse"), (!state.loading).then(|| wrap(Message::Browse)))
    ]
    .spacing(S2)
    .align_y(Alignment::Center);
    let mut col = column![
        heading(t("modder_tools.edit_an_existing_tmod_in_place")),
        label(t("modder_tools.load_a_tmod_into_memory_update_its_metad_086325")),
        labeled(t("modder_tools.source_tmod_file"), source),
    ]
    .spacing(S4);
    if state.loading {
        col = col.push(loading_state(t("native.loading")));
    }
    if !state.cur.loaded {
        return card(col).into();
    }

    let left = column![
        labeled_with(
            t("modder_tools.mod_preview"),
            restore(state, Field::Preview, "modder_tools.restore_original_preview"),
            preview_picker(state.preview_handle.as_ref(), wrap(Message::PickPreview), state.cur.preview.is_some().then(|| wrap(Message::RemovePreview)))
        ),
        labeled_with(
            t("modder_tools.config_file_cfg"),
            restore(state, Field::Config, "modder_tools.restore_original_config"),
            config_row(state.cur.config.is_some(), &state.cur.title, wrap(Message::PickConfig), wrap(Message::RemoveConfig))
        ),
    ]
    .spacing(S4)
    .width(Length::Fixed(300.0));

    let text_field = |caption: &str, tip_id: &str, f: Field, placeholder: &str, value: &'a str, invalid: bool, on: fn(String) -> Message| {
        labeled_with(t(caption), restore(state, f, tip_id), field_state(&t(placeholder), value, invalid, Some(move |s| wrap(on(s)))))
    };
    let right = column![
        labeled(t("modder_tools.loaded_archive"), readout("", &state.cur.file_name, state.invalid("source"))),
        row![
            container(text_field("modder_tools.mod_title", "modder_tools.restore_original_title", Field::Title, "modder_tools.my_awesome_mod", &state.cur.title, state.invalid("title"), Message::Title)).width(Length::FillPortion(2)),
            container(text_field("modder_tools.authors", "modder_tools.restore_original_authors", Field::Author, "modder_tools.author_1_author_2", &state.cur.author, state.invalid("author"), Message::Author)).width(Length::FillPortion(2)),
            container(text_field("modder_tools.version", "modder_tools.restore_original_version", Field::Version, "", &state.cur.version, state.invalid("version"), Message::Version)).width(Length::FillPortion(1)),
        ]
        .spacing(CONTROL_GAP),
        labeled_with(
            t("modder_tools.notes"),
            restore(state, Field::Notes, "modder_tools.restore_original_notes"),
            area(&state.notes, t("modder_tools.enter_mod_description_or_notes"), 3, state.invalid("notes"), |a| wrap(Message::Notes(a)))
        ),
        row![
            container(labeled_with(t("modder_tools.tags"), restore(state, Field::Tags, "modder_tools.restore_original_tags"), tag_picker(&state.cur.tags, state.invalid("tags"), |tag| wrap(Message::Tag(tag))))).width(Length::FillPortion(2)),
            container(labeled_with(t("modder_tools.subtype"), restore(state, Field::Subtype, "modder_tools.restore_original_subtype"), pick_select(subtype_picks(), &state.cur.subtype, |k| wrap(Message::Subtype(k))))).width(Length::FillPortion(1)),
        ]
        .spacing(CONTROL_GAP),
    ]
    .spacing(S3)
    .width(Length::Fill);

    let count = selected(state).count();
    let toolbar = row![
        label(t("modder_tools.archive_files")).width(Length::Fill),
        button(Kind::Primary, Some(Icon::Plus), t("modder_tools.add_file"), Some(wrap(Message::AddFiles))),
        button(Kind::Secondary, Some(Icon::Paperclip), t("modder_tools.add_from_tmod"), Some(wrap(Message::AddFromTmod))),
        tip(button(Kind::Secondary, Some(Icon::FolderOpen), tf("modder_tools.extract_selected_count", &[("count", &count.to_string())]), (count > 0).then(|| wrap(Message::ExtractSelected))), t("modder_tools.extract_selected_hint")),
    ]
    .spacing(S2)
    .align_y(Alignment::Center);

    let save: El<'a, Page> = if state.saving {
        row![container(button(Kind::Primary, Some(Icon::RotateLeft), t("modder_tools.compiling_tmod"), None)).width(Length::Fill), button(Kind::Ghost, Some(Icon::Close), t("common.cancel"), Some(wrap(Message::Cancel)))].spacing(S2).into()
    } else {
        container(button(Kind::Primary, Some(Icon::Check), t("modder_tools.compile_tmod_in_place"), Some(wrap(Message::Save)))).width(Length::Fill).into()
    };

    col = col.push(row![left, right].spacing(S5)).push(divider()).push(toolbar).push(files_table(state, common)).push(save);
    card(col).into()
}

fn files_table<'a>(state: &'a State, common: &'a Common) -> El<'a, Page> {
    let files = &state.cur.files;
    let all = active(files).next().is_some() && active(files).all(|f| state.selected.contains(&key_of(&f.internal_path)));
    let head = row![
        container(tip(checkbox(String::new(), all, |_| wrap(Message::SelectAll)), t("modder_tools.select_all_files"))).width(28),
        text(t("modder_tools.file"), FS_LABEL, MUTED, iced::font::Weight::Bold).width(Length::Fill),
        text(t("common.source"), FS_LABEL, MUTED, iced::font::Weight::Bold).width(180),
        Space::new().width(96),
    ]
    .spacing(S2)
    .align_y(Alignment::Center)
    .padding([8, 10]);
    let body_el: El<'a, Page> = if files.is_empty() {
        container(label(t("modder_tools.no_files_in_this_archive"))).padding(S3).center_x(Length::Fill).into()
    } else {
        let order: Vec<usize> = (0..files.len()).filter(|&i| !files[i].removed).chain((0..files.len()).filter(|&i| files[i].removed)).collect();
        let height = (files.len() as f32 * ROW_H).min(280.0);
        container(virtual_list(order.len(), ROW_H, state.offset, move |i| file_row(state, common, &files[order[i]]), |y| wrap(Message::Scroll(y)))).height(Length::Fixed(height)).into()
    };
    well(column![head, divider(), body_el], state.invalid("files"), false)
}

fn file_row<'a>(state: &'a State, common: &'a Common, file: &'a EditFile) -> El<'a, Page> {
    let key = key_of(&file.internal_path);
    let removed = file.removed;
    let check: El<'a, Page> = if removed {
        Space::new().width(16).into()
    } else {
        let k = key.clone();
        checkbox(String::new(), state.selected.contains(&key), move |_| wrap(Message::Select(k.clone())))
    };
    let ink = if removed { PLACEHOLDER } else { INK };
    let mut top = row![body(file.internal_path.clone()).color(ink)].spacing(S2).align_y(Alignment::Center);
    if !common.game.is_empty() && !removed && state.missing.contains(&key) {
        top = top.push(tip(pill(t("modder_tools.not_a_game_file"), PillTone::Warning), t("modder_tools.not_a_game_file_hint")));
    }
    let origin = if !file.path.is_empty() {
        file.path.clone()
    } else if !file.imported_from.is_empty() {
        file.imported_from.clone()
    } else {
        t("modder_tools.embedded_in_archive_memory")
    };
    let source = if removed {
        t("modder_tools.removed_from_in_memory_build")
    } else {
        match file.source {
            Source::Disk => t("modder_tools.replacement_from_disk"),
            Source::Tmod => t("modder_tools.imported_from_another_tmod"),
            Source::Archive => t("modder_tools.original_archive_data"),
        }
    };
    let mut acts = row![].spacing(S1).align_y(Alignment::Center);
    if removed {
        acts = acts.push(small_icon(Icon::RotateLeft, t("modder_tools.restore_file"), wrap(Message::RestoreRemoved(key.clone())), false));
    } else {
        acts = acts.push(small_icon(Icon::Copy, t("modder_tools.replace_file"), wrap(Message::Replace(key.clone())), false));
        if state.original_file(&key).is_some_and(|o| o != file) {
            acts = acts.push(small_icon(Icon::RotateLeft, t("modder_tools.restore_original_file"), wrap(Message::RestoreOriginal(key.clone())), false));
        }
        acts = acts.push(small_icon(Icon::Trash, t("modder_tools.remove_file"), wrap(Message::Remove(key)), true));
    }
    column![
        row![
            container(check).width(28),
            column![top, label(origin).wrapping(iced::widget::text::Wrapping::None)].spacing(2).width(Length::Fill).clip(true),
            label(source).width(180),
            container(acts).width(96).align_x(Alignment::End),
        ]
        .spacing(S2)
        .align_y(Alignment::Center)
        .padding([4, 10]),
        divider()
    ]
    .into()
}
