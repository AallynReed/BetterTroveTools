//! The Blueprint Editor tab, as web/views/modder_tools/qb_editor.html and
//! web/js/modder_tools/blueprint_editor: open a blueprint or a whole model, look at it,
//! paint, pick, add and erase voxels, play the rig's clips, and save.

mod anim;
mod api;
mod camera;
mod doc;
mod gpu;
mod light;
mod mesh;
mod pick;
mod scene;
mod soft;
mod stage;
mod view;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use base64::Engine;
use iced::keyboard::{Key, Modifiers};
use iced::widget::image::Handle;
use iced::{Point, Size, Task};
use parking_lot::Mutex;
use serde_json::{json, Value};

use super::Message as Page;
use crate::core::blocking;
use crate::i18n::{t, tf, tn};
use crate::pages::Cx;
use api::{Upload, R};
use camera::{compose, mul, scaling, Aabb, Camera, Mat4};
use doc::{Doc, Paint, Rig};
use light::Brdf;
use mesh::PartMesh;
use scene::{Line, Part, Scene};
use stage::{Drag, Input};

pub use view::view;

/// The web's caps: one blueprint, and a whole model.
const EDITOR_VOXEL_CAP: usize = 150_000;

const ATTACH_COLOUR: u32 = 0xff3fd5;
const PART_BOX: u32 = 0x8b95a5;
const ACTIVE_BOX: u32 = 0x58a6ff;
const PART_BOX_OPACITY: f32 = 0.3;
const HOVER_COLOUR: u32 = 0xffffff;

/// A value handed through a `Clone` message exactly once.
pub struct Take<T>(Arc<Mutex<Option<T>>>);

impl<T> Clone for Take<T> {
    fn clone(&self) -> Self {
        Take(self.0.clone())
    }
}

impl<T> std::fmt::Debug for Take<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Take")
    }
}

impl<T> Take<T> {
    fn new(v: T) -> Self {
        Take(Arc::new(Mutex::new(Some(v))))
    }
    fn take(&self) -> Option<T> {
        self.0.lock().take()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Paint,
    Pick,
    Add,
    Erase,
}

#[derive(Debug)]
pub struct Loaded {
    docs: Vec<Doc>,
    rig: Option<Rig>,
    project: bool,
    archive: Option<Upload>,
    name: String,
    source: String,
    skipped: Vec<String>,
}

#[derive(Debug, Default)]
struct Anim {
    on: bool,
    graph: Option<Option<Value>>,
    programs: Vec<anim::Program>,
    group: String,
    current: Option<String>,
    loading: Option<String>,
    loaded: HashMap<String, Arc<anim::Clip>>,
    timeline: Option<anim::Timeline>,
    playing: bool,
    t: f32,
    last: Option<Instant>,
}

#[derive(Debug, Default)]
struct Soft {
    busy: bool,
    gen: u64,
    picture: Option<(Handle, u64, (u32, u32))>,
    ms: f32,
}

#[derive(Debug, Default)]
pub struct State {
    docs: Vec<Doc>,
    active: usize,
    project: bool,
    rig: Option<Rig>,
    archive: Option<Upload>,
    model_name: String,
    source: String,
    loading: Option<String>,
    problem: Option<String>,
    status: Option<String>,
    camera: Camera,
    size: Size,
    drag: Option<(Drag, Point)>,
    pan_depth: Option<f32>,
    stroke: Option<StrokeState>,
    cursor: Option<Point>,
    hover: Option<pick::Hit>,
    tool: Option<Tool>,
    paint: Paint,
    hex: String,
    isolate: bool,
    show_attach: bool,
    brdf: Option<Arc<Brdf>>,
    brdf_asked: bool,
    meshing: HashSet<u64>,
    scene: Option<Arc<Scene>>,
    anim: Anim,
    soft: Soft,
    software: bool,
    ui_scale: f32,
    search: String,
    kind: String,
    found: Option<api::Search>,
    searching: bool,
    drops: Vec<PathBuf>,
    auto_opened: bool,
    scripted: bool,
}

#[derive(Debug)]
struct StrokeState {
    first: bool,
    last: Option<[i32; 3]>,
    normal: Option<[i32; 3]>,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenBlueprint,
    OpenModel,
    Picked(R<Vec<PathBuf>>),
    Opened(R<Take<Loaded>>),
    Meshed(u64, u64, Take<Arc<PartMesh>>),
    Brdf(R<Option<Brdf>>),
    Stage(Input),
    Tool(Tool),
    Hex(String),
    Swatch(u32),
    Material(String),
    Finish(String),
    Isolate(bool),
    ShowAttach(bool),
    Active(usize),
    Visible(usize, bool),
    Undo,
    Redo,
    Revert,
    Save,
    Saved(R<api::Saved>),
    Animate(bool),
    Graph(R<Option<Value>>),
    Group(String),
    Program(Option<String>),
    Clips(String, R<Vec<(String, Vec<u8>)>>),
    PlayPause,
    Scrub(f32),
    Rendered(u64, Take<soft::Picture>),
    Search(String),
    Kind(String),
    Find,
    Found(R<api::Search>),
    OpenGame(String),
    DropFlush,
    Close,
    Script(Vec<String>),
}

fn wrap(m: Message) -> Page {
    Page::Blueprint(m)
}

impl State {
    fn doc(&self) -> Option<&Doc> {
        self.docs.get(self.active)
    }

    fn tool_live(&self) -> bool {
        self.tool.is_some() && !self.anim.on && self.doc().is_some()
    }

    fn dirty(&self) -> bool {
        self.docs.iter().any(|d| d.dirty())
    }

    /// Where part `i` is drawn right now: the rig's rest pose, or the clip's pose while one plays.
    fn matrix(&self, i: usize) -> Mat4 {
        let d = &self.docs[i];
        let rig = self.rig.as_ref();
        if let (Some(tl), Some(r), Some(ap)) = (self.anim.timeline.as_ref().filter(|_| self.anim.on), rig, d.ap.as_ref()) {
            if doc::placed_on(rig, d) {
                let at = anim::frame_at(tl, self.anim.t);
                if let Some(pose) = anim::sample(tl, &at, ap) {
                    return mul(&mul(&compose(pose.p, pose.q), &scaling(doc::part_scale(r, ap))), &doc::frame_of(d));
                }
            }
        }
        doc::matrix_for(self.project, rig, d)
    }

    fn shown(&self, i: usize) -> bool {
        if i == self.active {
            return true;
        }
        self.docs[i].visible && !self.isolate
    }

    fn world_box(&self, i: usize) -> Aabb {
        let d = &self.docs[i];
        d.mesh.as_ref().map(|m| m.bounds).unwrap_or(d.bounds).transformed(&self.matrix(i))
    }

    fn frame_all(&mut self) {
        let mut b = Aabb::default();
        for i in 0..self.docs.len() {
            if self.shown(i) {
                b.union(&self.world_box(i));
            }
        }
        self.camera.frame(&b);
    }

    fn pick_at(&self, p: Point) -> Option<pick::Hit> {
        let d = self.doc()?;
        if self.size.width < 1.0 || self.anim.on {
            return None;
        }
        let (o, dir) = self.camera.ray(p.x, p.y, self.size.width, self.size.height);
        let target = pick::Target { occ: &d.occ, bounds: d.bounds, matrix: self.matrix(self.active) };
        pick::pick(&[target], o, dir)
    }

    /// Rebuilds the frame the stage shows; both back ends read it.
    fn refresh(&mut self) {
        if self.docs.is_empty() {
            self.scene = None;
            return;
        }
        let mut parts = Vec::new();
        let mut lines: Vec<Line> = Vec::new();
        for i in 0..self.docs.len() {
            if !self.shown(i) {
                continue;
            }
            let Some(mesh) = self.docs[i].mesh.clone() else { continue };
            let model = self.matrix(i);
            if self.project && self.docs.len() > 1 {
                let b = mesh.bounds.transformed(&model);
                if i == self.active {
                    scene::box_lines(&b, ACTIVE_BOX, 0.75, &mut lines);
                } else {
                    scene::box_lines(&b, PART_BOX, PART_BOX_OPACITY, &mut lines);
                }
            }
            parts.push(Part { mesh, model });
        }
        let m = self.matrix(self.active);
        if let (true, Some(a)) = (self.show_attach, self.doc().and_then(|d| d.attachment)) {
            scene::outline(&[a], &m, ATTACH_COLOUR, 1.25, &mut lines);
        }
        if let Some(h) = self.hover.filter(|_| self.tool_live()) {
            let cell = if self.tool == Some(Tool::Add) { [h.cell[0] + h.normal[0], h.cell[1] + h.normal[1], h.cell[2] + h.normal[2]] } else { h.cell };
            scene::outline(&[cell], &m, HOVER_COLOUR, 1.06, &mut lines);
        }
        let moving = matches!(self.drag, Some((Drag::Orbit | Drag::Pan, _))) || self.anim.playing;
        self.scene = Some(Arc::new(Scene::new(parts, &self.camera, Arc::new(lines), self.brdf.clone(), moving)));
    }

    /// The processor view: start a picture of the current frame unless one is drawing.
    fn kick_soft(&mut self) -> Task<Page> {
        if !self.software || self.soft.busy {
            return Task::none();
        }
        let Some(scene) = self.scene.clone() else { return Task::none() };
        let s = self.ui_scale.max(0.5) * if scene.moving { 0.5 } else { 1.0 };
        let size = ((self.size.width * s).round().max(1.0) as u32, (self.size.height * s).round().max(1.0) as u32);
        if self.size.width < 2.0 || self.soft.picture.as_ref().is_some_and(|p| p.1 == scene.key && p.2 == size) {
            return Task::none();
        }
        self.soft.busy = true;
        self.soft.gen += 1;
        let gen = self.soft.gen;
        blocking("bp-soft", move || soft::render(&scene, size.0, size.1)).map(move |r| match r {
            Ok(p) => wrap(Message::Rendered(gen, Take::new(p))),
            Err(_) => wrap(Message::Rendered(gen, Take(Arc::new(Mutex::new(None))))),
        })
    }

    /// Meshes every part whose voxels changed since its mesh, one worker per part.
    fn remesh(&mut self) -> Task<Page> {
        let mut tasks = Vec::new();
        for d in &self.docs {
            if d.meshed == d.revision || self.meshing.contains(&d.id) {
                continue;
            }
            self.meshing.insert(d.id);
            let (id, rev, vox) = (d.id, d.revision, d.vox.clone());
            tasks.push(blocking("bp-mesh", move || Doc::remesh(&vox)).map(move |r| match r {
                Ok(m) => wrap(Message::Meshed(id, rev, Take::new(m))),
                Err(_) => wrap(Message::Meshed(id, rev, Take(Arc::new(Mutex::new(None))))),
            }));
        }
        Task::batch(tasks)
    }

    fn after(&mut self) -> Task<Page> {
        let mesh = self.remesh();
        self.refresh();
        Task::batch([mesh, self.kick_soft()])
    }

    fn apply_tool(&mut self, hit: pick::Hit, alt: bool, cx: &mut Cx) {
        let tool = match self.tool {
            Some(t) => t,
            None if alt => Tool::Pick,
            None => return,
        };
        let Some(stroke) = self.stroke.as_mut() else { return };
        let target = if tool == Tool::Add { [hit.cell[0] + hit.normal[0], hit.cell[1] + hit.normal[1], hit.cell[2] + hit.normal[2]] } else { hit.cell };
        if stroke.last == Some(target) {
            return;
        }
        if tool == Tool::Add {
            if stroke.normal.is_some_and(|n| n != hit.normal) {
                return;
            }
            stroke.normal = Some(hit.normal);
        }
        stroke.last = Some(target);
        let first = stroke.first;
        let paint = self.paint;
        let Some(d) = self.docs.get_mut(self.active) else { return };
        let Some(i) = d.row_at(hit.cell) else { return };
        if tool == Tool::Pick || alt {
            self.paint.rgb = d.vox.rgb[i];
            if d.edit[i] {
                self.paint.t = d.t[i];
                self.paint.w = d.w[i];
            }
            self.hex = format!("#{:06X}", self.paint.rgb);
            let label = if d.edit[i] { format!(" \u{b7} {}", d.label(i)) } else { String::new() };
            self.status = Some(tf("native.blueprint.picked", &[("colour", &self.hex), ("material", &label)]));
            return;
        }
        let mut batch = Vec::new();
        let mut refused = 0;
        match tool {
            Tool::Paint => {
                if !d.apply(i, Some(paint.rgb), Some((paint.t, paint.w)), &mut batch) {
                    refused += 1;
                }
            }
            Tool::Erase => {
                d.erase(i, &mut batch);
            }
            Tool::Add => {
                if d.live_count() >= EDITOR_VOXEL_CAP {
                    cx.toast_problem(t("native.blueprint.too_many"));
                    return;
                }
                d.add(target, paint, &mut batch);
            }
            Tool::Pick => {}
        }
        if !batch.is_empty() {
            if first {
                d.commit(batch);
            } else {
                d.extend_last(batch);
            }
            if let Some(s) = self.stroke.as_mut() {
                s.first = false;
            }
        }
        if refused > 0 {
            self.status = Some(tn("native.blueprint.refused", refused, &[]));
        }
    }

    fn stage(&mut self, input: Input, cx: &mut Cx) -> Task<Page> {
        match input {
            Input::Size(s) => {
                self.size = s;
            }
            Input::Hover(p) => {
                self.cursor = p;
                let hit = p.and_then(|p| self.pick_at(p));
                if hit.map(|h| (h.cell, h.normal)) == self.hover.map(|h| (h.cell, h.normal)) {
                    return Task::none();
                }
                self.hover = hit;
            }
            Input::Begin(mode, p, mods) => {
                self.cursor = Some(p);
                let hit = self.pick_at(p);
                let mode = if mode == Drag::Tool && (hit.is_none() || !(self.tool_live() || mods.alt())) { Drag::Orbit } else { mode };
                self.drag = Some((mode, p));
                if mode == Drag::Pan {
                    self.pan_depth = hit.map(|h| {
                        let (o, d) = self.camera.ray(p.x, p.y, self.size.width, self.size.height);
                        self.camera.depth_of([o[0] + d[0] * h.t, o[1] + d[1] * h.t, o[2] + d[2] * h.t])
                    });
                }
                if mode == Drag::Tool {
                    self.stroke = Some(StrokeState { first: true, last: None, normal: None });
                    if let Some(h) = hit {
                        self.apply_tool(h, mods.alt(), cx);
                    }
                }
            }
            Input::Move(p) => {
                let Some((mode, last)) = self.drag else { return Task::none() };
                let (dx, dy) = (p.x - last.x, p.y - last.y);
                self.drag = Some((mode, p));
                self.cursor = Some(p);
                match mode {
                    Drag::Orbit => self.camera.orbit(dx, dy),
                    Drag::Pan => self.camera.pan(dx, dy, self.size.height, self.pan_depth),
                    Drag::Tool => {
                        let hit = self.pick_at(p);
                        self.hover = hit;
                        if let Some(h) = hit {
                            self.apply_tool(h, false, cx);
                        }
                    }
                }
            }
            Input::End(p, _moved) => {
                self.drag = None;
                self.pan_depth = None;
                self.stroke = None;
                self.hover = if self.cursor.is_some() { self.pick_at(p) } else { None };
            }
            Input::Wheel(lines) => self.camera.wheel(lines),
            Input::Tick(now) => {
                if !self.anim.playing {
                    return Task::none();
                }
                let dt = self.anim.last.map(|l| now.saturating_duration_since(l).as_secs_f32()).unwrap_or(0.0);
                self.anim.last = Some(now);
                if let Some(tl) = &self.anim.timeline {
                    self.anim.t = (self.anim.t + dt.min(0.25)) % tl.total.max(1e-3);
                }
            }
        }
        self.after()
    }

    fn take_loaded(&mut self, l: Loaded) {
        self.docs = l.docs;
        self.active = 0;
        self.project = l.project;
        self.rig = l.rig;
        self.archive = l.archive;
        self.model_name = l.name;
        self.source = l.source;
        self.hover = None;
        self.isolate = false;
        self.anim = Anim::default();
        self.soft.picture = None;
        self.status = (!l.skipped.is_empty()).then(|| tn("native.blueprint.skipped", l.skipped.len() as i64, &[("names", &l.skipped.join(", "))]));
        self.camera = Camera::default();
        self.frame_all();
    }

    fn open_paths(&mut self, paths: Vec<PathBuf>) -> Task<Page> {
        let is = |p: &PathBuf, ext: &str| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
        let archive = paths.iter().find(|p| is(p, "tmod") || is(p, "zip")).cloned();
        let blueprints: Vec<PathBuf> = paths.iter().filter(|p| is(p, "blueprint")).cloned().collect();
        let job: Box<dyn FnOnce() -> R<Loaded> + Send> = if let Some(a) = archive {
            Box::new(move || load_model(vec![api::read_file(a)?], true))
        } else if blueprints.len() > 1 {
            Box::new(move || load_model(blueprints.into_iter().map(api::read_file).collect::<R<Vec<_>>>()?, false))
        } else if let Some(b) = blueprints.into_iter().next() {
            Box::new(move || load_blueprint(api::read_file(b)?))
        } else {
            self.problem = Some(t("native.blueprint.not_a_blueprint"));
            return Task::none();
        };
        self.loading = Some(t("native.blueprint.opening"));
        self.problem = None;
        blocking("bp-open", job).map(|r| wrap(Message::Opened(r.and_then(|x| x).map(Take::new))))
    }

    fn want_brdf(&mut self) -> Task<Page> {
        if self.brdf_asked {
            return Task::none();
        }
        self.brdf_asked = true;
        api::brdf().map(|r| wrap(Message::Brdf(r)))
    }

    fn play(&mut self, key: Option<String>) -> Task<Page> {
        self.anim.current = key.clone();
        self.anim.timeline = None;
        self.anim.playing = false;
        self.anim.last = None;
        self.anim.t = 0.0;
        let (Some(key), Some(rig)) = (key, self.rig.as_ref()) else { return Task::none() };
        let Some(p) = self.anim.programs.iter().find(|p| p.key == key) else { return Task::none() };
        let missing: Vec<String> = p.clips.iter().filter(|c| !self.anim.loaded.contains_key(*c)).cloned().collect();
        if missing.is_empty() {
            self.anim.timeline = anim::timeline(p, &self.anim.loaded);
            self.anim.playing = self.anim.timeline.is_some();
            return Task::none();
        }
        self.anim.loading = Some(key.clone());
        api::clips(rig.name.clone(), missing).map(move |r| wrap(Message::Clips(key.clone(), r)))
    }

    fn debug_open(&mut self) -> Task<Page> {
        if !cfg!(debug_assertions) || self.auto_opened {
            return Task::none();
        }
        self.auto_opened = true;
        let Some(spec) = debug_env("BTT_BLUEPRINT_OPEN") else {
            self.scripted = true;
            return debug_script();
        };
        if let Some(prefab) = spec.strip_prefix("game:") {
            return self.open_game(prefab.to_string());
        }
        self.open_paths(spec.split(';').map(PathBuf::from).collect())
    }

    fn open_game(&mut self, prefab: String) -> Task<Page> {
        self.loading = Some(t("native.blueprint.opening"));
        self.problem = None;
        blocking("bp-game", move || -> R<Loaded> {
            let v = api::game_model_now(&prefab)?;
            project_from(&v, None)
        })
        .map(|r| wrap(Message::Opened(r.and_then(|x| x).map(Take::new))))
    }
}

fn debug_env(name: &str) -> Option<String> {
    if cfg!(debug_assertions) {
        std::env::var(name).ok().filter(|v| !v.is_empty())
    } else {
        None
    }
}

/// Debug builds: `BTT_BLUEPRINT_SCRIPT`, stage input steps split by `;` with points as
/// fractions of the stage, played a step at a time once a model opens.
fn debug_script() -> Task<Page> {
    let Some(s) = debug_env("BTT_BLUEPRINT_SCRIPT") else { return Task::none() };
    let steps: Vec<String> = s.split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    blocking("bp-script", || std::thread::sleep(std::time::Duration::from_millis(1500))).map(move |_| wrap(Message::Script(steps.clone())))
}

fn load_blueprint(up: Upload) -> R<Loaded> {
    let v = api::inspect_now(&up)?;
    let mut d = Doc::from_payload(up, &v, String::new(), None);
    d.mesh = Some(Doc::remesh(&d.vox));
    d.meshed = d.revision;
    Ok(Loaded { name: d.name.clone(), docs: vec![d], rig: None, project: false, archive: None, source: String::new(), skipped: Vec::new() })
}

fn load_model(files: Vec<Upload>, archive: bool) -> R<Loaded> {
    let v = api::open_model_now(&files, archive)?;
    project_from(&v, archive.then(|| files[0].clone()))
}

fn project_from(v: &Value, archive: Option<Upload>) -> R<Loaded> {
    let rig = v.get("rig").and_then(Rig::from_value);
    let mut docs = Vec::new();
    for p in v.get("parts").and_then(Value::as_array).into_iter().flatten() {
        let s = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let bytes = base64::engine::general_purpose::STANDARD.decode(s("blueprint")).map_err(|e| e.to_string())?;
        let name = p.get("name").and_then(Value::as_str).map(String::from).unwrap_or_else(|| s("path").rsplit('/').next().unwrap_or("part.blueprint").to_string());
        let up = Upload { name, bytes: Arc::new(bytes) };
        let ap = p.get("ap").and_then(Value::as_str).filter(|a| !a.is_empty()).map(String::from);
        let mut d = Doc::from_payload(up, p.get("model").unwrap_or(&Value::Null), s("path"), ap);
        d.mesh = Some(Doc::remesh(&d.vox));
        d.meshed = d.revision;
        docs.push(d);
    }
    if docs.is_empty() {
        return Err(t("native.blueprint.no_parts"));
    }
    doc::layout_unplaced(rig.as_ref(), &mut docs);
    let skipped = v.get("skipped").and_then(Value::as_array).into_iter().flatten().filter_map(|s| s.as_str().or_else(|| s.get("name").and_then(Value::as_str)).map(String::from)).collect();
    Ok(Loaded {
        docs,
        rig,
        project: true,
        archive,
        name: v.get("name").and_then(Value::as_str).unwrap_or("model").to_string(),
        source: v.get("source").and_then(Value::as_str).unwrap_or("").to_string(),
        skipped,
    })
}

fn pick_paths(model: bool) -> Task<Page> {
    let title = t(if model { "native.blueprint.open_model" } else { "native.blueprint.open_blueprint" });
    blocking("bp-pick", move || {
        let d = btt_core::Dialog::new(&title);
        if model {
            let d = d.filter("Trove model", &["tmod", "zip", "blueprint"]);
            crate::host::file_dialog(d).pick_files().unwrap_or_default()
        } else {
            let d = d.filter("Blueprint", &["blueprint"]);
            crate::host::file_dialog(d).pick_file().into_iter().collect()
        }
    })
    .map(|r| wrap(Message::Picked(r)))
}

pub fn shown(state: &mut State) -> Task<Page> {
    Task::batch([state.want_brdf(), state.debug_open()])
}

pub fn dropped(state: &mut State, path: PathBuf) -> Task<Page> {
    let first = state.drops.is_empty();
    state.drops.push(path);
    if !first {
        return Task::none();
    }
    blocking("bp-drop", || std::thread::sleep(std::time::Duration::from_millis(120))).map(|_| wrap(Message::DropFlush))
}

pub fn key(state: &mut State, key: &Key, mods: Modifiers) -> Task<Page> {
    let Key::Character(c) = key else { return Task::none() };
    let c = c.to_lowercase();
    let m = if mods.command() {
        match c.as_str() {
            "z" if mods.shift() => Message::Redo,
            "z" => Message::Undo,
            "y" => Message::Redo,
            "s" if state.docs.iter().any(|d| d.dirty()) && state.loading.is_none() => Message::Save,
            _ => return Task::none(),
        }
    } else {
        match c.as_str() {
            "b" => Message::Tool(Tool::Paint),
            "i" => Message::Tool(Tool::Pick),
            "a" => Message::Tool(Tool::Add),
            "e" => Message::Tool(Tool::Erase),
            _ => return Task::none(),
        }
    };
    Task::done(wrap(m))
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Page> {
    state.software = matches!(cx.shared.renderer, Some(crate::gpu::Renderer::Software));
    state.ui_scale = cx.shared.settings.ui_scale() as f32;
    match message {
        Message::OpenBlueprint => return pick_paths(false),
        Message::OpenModel => return pick_paths(true),
        Message::Picked(Ok(paths)) if !paths.is_empty() => return state.open_paths(paths),
        Message::Picked(Ok(_)) => {}
        Message::Picked(Err(e)) => cx.toast_problem(e),
        Message::DropFlush => {
            let paths = std::mem::take(&mut state.drops);
            if state.dirty() {
                cx.toast_problem(t("native.blueprint.unsaved_drop"));
                return Task::none();
            }
            return state.open_paths(paths);
        }
        Message::Opened(r) => {
            state.loading = None;
            match r.map(|t| t.take()) {
                Ok(Some(l)) => {
                    state.take_loaded(l);
                    let auto = debug_env("BTT_BLUEPRINT_PLAY").filter(|_| state.rig.as_ref().is_some_and(|r| !r.animations.is_empty()));
                    let play = if auto.is_some() { Task::done(wrap(Message::Animate(true))) } else { Task::none() };
                    let script = if debug_env("BTT_BLUEPRINT_OPEN").is_some() && !state.scripted { state.scripted = true; debug_script() } else { Task::none() };
                    return Task::batch([state.want_brdf(), state.after(), play, script]);
                }
                Ok(None) => {}
                Err(e) => state.problem = Some(e),
            }
        }
        Message::Meshed(id, rev, m) => {
            state.meshing.remove(&id);
            if let (Some(d), Some(m)) = (state.docs.iter_mut().find(|d| d.id == id), m.take()) {
                if rev > d.meshed {
                    d.mesh = Some(m);
                    d.meshed = rev;
                }
            }
            return state.after();
        }
        Message::Brdf(r) => {
            match &r {
                Ok(Some(b)) => crate::log::info("blueprint", format!("specular map {}x{}", b.width, b.height)),
                Ok(None) => crate::log::info("blueprint", "no specular map: highlights are off"),
                Err(e) => crate::log::warn("blueprint", format!("specular map: {e}")),
            }
            state.brdf = r.ok().flatten().map(Arc::new);
            return state.after();
        }
        Message::Stage(input) => return state.stage(input, cx),
        Message::Tool(tool) => state.tool = if state.tool == Some(tool) { None } else { Some(tool) },
        Message::Hex(s) => {
            if let Some(c) = crate::ui::theme::parse_hex(&s) {
                state.paint.rgb = ((c.r * 255.0).round() as u32) << 16 | ((c.g * 255.0).round() as u32) << 8 | (c.b * 255.0).round() as u32;
            }
            state.hex = s;
        }
        Message::Swatch(rgb) => {
            state.paint.rgb = rgb;
            state.hex = format!("#{rgb:06X}");
        }
        Message::Material(k) => {
            if let Ok(t) = k.parse::<u16>() {
                state.paint.t = t;
                let w = state.doc().and_then(|d| d.palette.iter().find(|p| p.t == t).and_then(|p| p.options.first().map(|o| o.w)));
                state.paint.w = w.unwrap_or(0);
            }
        }
        Message::Finish(k) => state.paint.w = k.parse().unwrap_or(state.paint.w),
        Message::Isolate(on) => state.isolate = on,
        Message::ShowAttach(on) => state.show_attach = on,
        Message::Active(i) if i < state.docs.len() => {
            state.active = i;
            state.hover = None;
        }
        Message::Active(_) => {}
        Message::Visible(i, on) => {
            if let Some(d) = state.docs.get_mut(i) {
                d.visible = on;
            }
        }
        Message::Undo => {
            if let Some(d) = state.docs.get_mut(state.active) {
                d.undo();
            }
        }
        Message::Redo => {
            if let Some(d) = state.docs.get_mut(state.active) {
                d.redo();
            }
        }
        Message::Revert => {
            for d in &mut state.docs {
                d.revert();
            }
        }
        Message::Save => return save(state),
        Message::Saved(r) => {
            state.loading = None;
            match r {
                Ok(s) => {
                    if let Some(p) = s.path {
                        let mut text = tf("native.blueprint.saved", &[("path", &p)]);
                        if s.ignored > 0 {
                            text.push(' ');
                            text.push_str(&tn("native.blueprint.saved_ignored", s.ignored, &[]));
                        }
                        cx.toast(text);
                    }
                }
                Err(e) => cx.toast_problem(e),
            }
        }
        Message::Animate(on) => {
            state.anim.on = on;
            state.hover = None;
            if !on {
                state.anim.playing = false;
                state.anim.timeline = None;
                state.anim.current = None;
            } else if state.anim.graph.is_none() {
                if let Some(r) = &state.rig {
                    return api::graph(r.name.clone()).map(|r| wrap(Message::Graph(r)));
                }
            }
        }
        Message::Graph(r) => {
            let g = r.ok().flatten();
            let names = state.rig.as_ref().map(|r| r.animations.clone()).unwrap_or_default();
            state.anim.programs = anim::programs(&names, g.as_ref());
            if let Some(dir) = debug_env("BTT_BLUEPRINT_DUMP") {
                let _ = std::fs::write(format!("{dir}/rig.json"), serde_json::json!({ "names": names, "graph": g }).to_string());
            }
            state.anim.graph = Some(g);
            if let Some(want) = debug_env("BTT_BLUEPRINT_PLAY") {
                let key = state.anim.programs.iter().find(|p| p.key.contains(&want)).map(|p| p.key.clone());
                return Task::done(wrap(Message::Program(key)));
            }
        }
        Message::Group(g) => state.anim.group = g,
        Message::Program(k) => {
            let task = state.play(k);
            return Task::batch([task, state.after()]);
        }
        Message::Clips(key, r) => {
            if state.anim.loading.as_ref() == Some(&key) {
                state.anim.loading = None;
            }
            match r {
                Ok(list) => {
                    for (n, bytes) in list {
                        if let Some(dir) = debug_env("BTT_BLUEPRINT_DUMP") {
                            let _ = std::fs::write(format!("{dir}/{n}.tanim"), &bytes);
                        }
                        match anim::decode(&bytes) {
                            Ok(c) => {
                                state.anim.loaded.insert(n, Arc::new(c));
                            }
                            Err(e) => cx.toast_problem(e),
                        }
                    }
                    if state.anim.current.as_ref() == Some(&key) {
                        let task = state.play(Some(key));
                        return Task::batch([task, state.after()]);
                    }
                }
                Err(e) => cx.toast_problem(e),
            }
        }
        Message::PlayPause => {
            if state.anim.timeline.is_some() {
                state.anim.playing = !state.anim.playing;
                state.anim.last = None;
            }
        }
        Message::Scrub(t) => {
            state.anim.playing = false;
            state.anim.last = None;
            state.anim.t = t;
        }
        Message::Rendered(gen, p) => {
            state.soft.busy = false;
            if let (true, Some(p)) = (gen == state.soft.gen, p.take()) {
                state.soft.ms = p.ms;
                if cfg!(debug_assertions) && std::env::var("BTT_BLUEPRINT_TIMING").is_ok() {
                    crate::log::info("blueprint", format!("software frame {}x{} in {:.1} ms, {} triangles", p.width, p.height, p.ms, p.triangles));
                }
                state.soft.picture = Some((Handle::from_rgba(p.width, p.height, p.rgba), p.key, (p.width, p.height)));
            }
            return state.kick_soft();
        }
        Message::Search(q) => state.search = q,
        Message::Kind(k) => state.kind = k,
        Message::Find => {
            state.searching = true;
            return api::search(state.search.clone(), state.kind.clone()).map(|r| wrap(Message::Found(r)));
        }
        Message::Found(r) => {
            state.searching = false;
            let again = matches!(r, Ok(api::Search::Indexing));
            match r {
                Ok(s) => state.found = Some(s),
                Err(e) => state.found = Some(api::Search::Failed(e)),
            }
            if again {
                state.searching = true;
                return blocking("bp-search-wait", || std::thread::sleep(std::time::Duration::from_millis(1500))).map(|_| wrap(Message::Find));
            }
        }
        Message::OpenGame(prefab) => return state.open_game(prefab),
        Message::Script(steps) => {
            let Some((step, rest)) = steps.split_first() else { return Task::none() };
            let at = |x: &str, y: &str| Point::new(x.parse::<f32>().unwrap_or(0.5) * state.size.width, y.parse::<f32>().unwrap_or(0.5) * state.size.height);
            let words: Vec<&str> = step.split_whitespace().collect();
            let mut tasks = vec![];
            match words.as_slice() {
                ["tool", "paint"] => tasks.push(Task::done(wrap(Message::Tool(Tool::Paint)))),
                ["tool", "add"] => tasks.push(Task::done(wrap(Message::Tool(Tool::Add)))),
                ["tool", "erase"] => tasks.push(Task::done(wrap(Message::Tool(Tool::Erase)))),
                ["hover", x, y] => tasks.push(Task::done(wrap(Message::Stage(Input::Hover(Some(at(x, y))))))),
                ["click", x, y] => {
                    let p = at(x, y);
                    tasks.push(Task::done(wrap(Message::Stage(Input::Begin(Drag::Tool, p, Modifiers::empty())))));
                    tasks.push(Task::done(wrap(Message::Stage(Input::End(p, false)))));
                    tasks.push(Task::done(wrap(Message::Stage(Input::Hover(Some(p))))));
                }
                ["orbit", dx, dy] => {
                    let p = Point::new(state.size.width / 2.0, state.size.height / 2.0);
                    let q = Point::new(p.x + dx.parse::<f32>().unwrap_or(0.0), p.y + dy.parse::<f32>().unwrap_or(0.0));
                    tasks.push(Task::done(wrap(Message::Stage(Input::Begin(Drag::Orbit, p, Modifiers::empty())))));
                    tasks.push(Task::done(wrap(Message::Stage(Input::Move(q)))));
                    tasks.push(Task::done(wrap(Message::Stage(Input::End(q, true)))));
                }
                ["wheel", n] => tasks.push(Task::done(wrap(Message::Stage(Input::Wheel(n.parse().unwrap_or(1.0)))))),
                ["undo"] => tasks.push(Task::done(wrap(Message::Undo))),
                ["search", q @ ..] => {
                    tasks.push(Task::done(wrap(Message::Search(q.join(" ")))));
                    tasks.push(Task::done(wrap(Message::Find)));
                }
                ["wait", _] => {}
                ["kind", k] => tasks.push(Task::done(wrap(Message::Kind(k.to_string())))),
                ["open", n] => {
                    if let Some(api::Search::Items(items, _)) = &state.found {
                        if let Some(f) = items.get(n.parse::<usize>().unwrap_or(0)) {
                            tasks.push(Task::done(wrap(Message::OpenGame(f.path.clone()))));
                        }
                    }
                }
                ["drop", ..] => {
                    for path in step["drop ".len()..].split('|') {
                        tasks.push(dropped(state, PathBuf::from(path.trim())));
                    }
                }
                ["material", t, w] => {
                    state.paint.t = t.parse().unwrap_or(state.paint.t);
                    state.paint.w = w.parse().unwrap_or(state.paint.w);
                }
                ["colour", c] => tasks.push(Task::done(wrap(Message::Hex(c.to_string())))),
                _ => crate::log::warn("blueprint", format!("script step not understood: {step}")),
            }
            crate::log::info("blueprint", format!("script: {step} -> hover {:?}, edits {}", state.hover.map(|h| h.cell), state.docs.iter().map(|d| d.edit_list().len()).sum::<usize>()));
            let rest = rest.to_vec();
            let pause = match words.as_slice() {
                ["wait", s] => s.parse::<u64>().unwrap_or(1) * 1000,
                _ => 400,
            };
            tasks.push(blocking("bp-script", move || std::thread::sleep(std::time::Duration::from_millis(pause))).map(move |_| wrap(Message::Script(rest.clone()))));
            return Task::batch(tasks);
        }
        Message::Close => {
            let keep = (state.brdf.clone(), state.brdf_asked, state.software, state.ui_scale, state.auto_opened);
            *state = State::default();
            (state.brdf, state.brdf_asked, state.software, state.ui_scale, state.auto_opened) = keep;
            return Task::none();
        }
    }
    state.after()
}

fn save(state: &mut State) -> Task<Page> {
    if state.docs.is_empty() || state.loading.is_some() {
        return Task::none();
    }
    state.loading = Some(t("native.blueprint.saving"));
    if !state.project {
        let d = &state.docs[0];
        return api::save(d.upload.clone(), Value::Array(d.edit_list())).map(|r| wrap(Message::Saved(r)));
    }
    let (archive, files, edits, moves) = model_save_request(state);
    api::save_model(archive, files, edits, moves, state.model_name.clone()).map(|r| wrap(Message::Saved(r)))
}

/// saveModel's form: the archive again if there was one, the parts it lacks, and edits and moves keyed by path.
fn model_save_request(state: &State) -> (Option<Upload>, Vec<(Upload, String)>, Value, Value) {
    let archive = state.archive.clone();
    let path_of = |d: &Doc| if !d.path.is_empty() { d.path.clone() } else if archive.is_some() { format!("blueprints/{}", d.upload.name) } else { d.upload.name.clone() };
    let mut files = Vec::new();
    let mut edits = serde_json::Map::new();
    let mut moves = serde_json::Map::new();
    for d in &state.docs {
        if archive.is_none() || d.path.is_empty() {
            files.push((d.upload.clone(), path_of(d)));
        }
        let list = d.edit_list();
        if !list.is_empty() {
            edits.insert(path_of(d), Value::Array(list));
        }
        if d.mov != [0; 3] {
            moves.insert(path_of(d), json!(d.mov));
        }
    }
    (archive, files, Value::Object(edits), Value::Object(moves))
}

impl State {
    fn hover_text(&self) -> Option<String> {
        let h = self.hover?;
        let d = self.doc()?;
        let i = d.row_at(h.cell)?;
        Some(format!("{}, {}, {} \u{b7} {}", h.cell[0], h.cell[1], h.cell[2], d.label(i)))
    }

    fn picture(&self) -> Option<&Handle> {
        self.soft.picture.as_ref().map(|p| &p.0)
    }
}

impl Default for Paint {
    fn default() -> Self {
        Paint { rgb: 0xff6b6b, t: 21, w: 0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The twelve loose raptor parts as a model: paint one, save through `/model-save` the way
    /// the Save button does, reopen the result and find the paint. Skipped without a game install.
    #[test]
    fn model_edits_survive_a_save() {
        let dir = std::path::Path::new("C:/Program Files (x86)/Glyph/Games/Trove/Live/extracted/blueprints");
        let Ok(list) = std::fs::read_dir(dir) else { return };
        let mut ups: Vec<Upload> = list.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("c_c_raptor_baby_")).filter_map(|e| api::read_file(e.path()).ok()).collect();
        ups.sort_by(|a, b| a.name.cmp(&b.name));
        if ups.is_empty() {
            return;
        }
        if std::env::var_os("BTT_DATA_DIR").is_none() {
            std::env::set_var("BTT_DATA_DIR", r"S:\Claude Work\BetterTroveTools\native-ui\blueprint\test-profile");
        }
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
        btt_core::init(Box::new(crate::host::NativeHost), root, true, None);
        let Loaded { docs, rig, archive, name, .. } = load_model(ups, false).unwrap();
        let mut state = State { docs, rig, project: true, archive, model_name: name, ..Default::default() };
        let target = state.docs.iter().position(|d| d.vox.len() > 4).unwrap();
        let d = &mut state.docs[target];
        let mut b = Vec::new();
        assert!(d.apply(2, Some(0x13579b), None, &mut b));
        d.commit(b);
        let part = d.upload.name.clone();
        let (archive, files, edits, moves) = model_save_request(&state);
        assert_eq!(files.len(), state.docs.len());
        assert_eq!(edits.as_object().unwrap().len(), 1);
        let (bytes, out, _) = api::save_model_now(archive.as_ref(), &files, &edits, &moves, &state.model_name).unwrap();
        assert!(out.ends_with(".zip"), "{out}");
        let back = load_model(vec![Upload { name: out, bytes: Arc::new(bytes) }], true).unwrap();
        assert_eq!(back.docs.len(), state.docs.len());
        let saved = back.docs.iter().find(|d| d.upload.name == part).unwrap();
        assert!(saved.vox.rgb.contains(&0x13579b));
        assert!(back.docs.iter().filter(|d| d.upload.name != part).all(|d| !d.vox.rgb.contains(&0x13579b)));
    }

    /// `BTT_BP_MEASURE=<blueprint>;<out dir>`: inspects, meshes and times a real blueprint, and
    /// writes the payload and the face counts for the Node comparison.
    #[test]
    #[ignore]
    fn measure() {
        let Ok(spec) = std::env::var("BTT_BP_MEASURE") else { return };
        let (file, out) = spec.split_once(';').unwrap();
        let up = api::read_file(file.into()).unwrap();
        let t0 = std::time::Instant::now();
        let payload = api::inspect_now(&up).unwrap();
        let inspect_ms = t0.elapsed().as_secs_f64() * 1e3;
        let d = doc::Doc::from_payload(up, &payload, String::new(), None);
        let t1 = std::time::Instant::now();
        let (m, occ) = mesh::build(&d.vox, true);
        let mesh_ms = t1.elapsed().as_secs_f64() * 1e3;
        let masks = mesh::face_masks(&d.vox, &occ);
        let groups: Vec<String> = mesh::group_counts(&d.vox, &masks).iter().map(|((k, l, s), n)| format!("{k}:{l}:{s}={n}")).collect();
        let mesh = Arc::new(m);
        let mut cam = Camera::default();
        cam.frame(&mesh.bounds);
        let scene = Scene::new(vec![Part { mesh: mesh.clone(), model: camera::IDENTITY }], &cam, Arc::new(Vec::new()), None, false);
        let pic = soft::render(&scene, 1280, 800);
        let half = soft::render(&scene, 640, 400);
        let report = format!(
            "voxels {} faces {} quads {} triangles {} dropped {} occupancy_bytes {} inspect_ms {inspect_ms:.1} mesh_ms {mesh_ms:.1} soft_1280x800_ms {:.1} soft_640x400_ms {:.1}\ngroups {}\n",
            d.vox.len(),
            mesh.faces,
            mesh.quads.len(),
            mesh.triangles(),
            mesh.dropped,
            occ.bytes(),
            pic.ms,
            half.ms,
            groups.join(" ")
        );
        print!("{report}");
        std::fs::write(format!("{out}/payload.json"), payload.to_string()).unwrap();
        std::fs::write(format!("{out}/rust.txt"), report).unwrap();
        image::RgbaImage::from_raw(pic.width, pic.height, pic.rgba).unwrap().save(format!("{out}/soft.png")).unwrap();
    }
}
