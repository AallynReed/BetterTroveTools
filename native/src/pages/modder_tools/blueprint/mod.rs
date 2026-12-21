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
mod select;
mod soft;
mod stack;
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
use scene::{LightCtl, Line, Part, Scene};
use select::{BoxDrag, Change, Grab, Mask, Scope, Slice};
use stage::{Drag, Input, Left, Nav};

pub use view::view;

/// The web's caps: one blueprint, and a whole model.
const EDITOR_VOXEL_CAP: usize = 150_000;

const ATTACH_COLOUR: u32 = 0xff3fd5;
const PART_BOX: u32 = 0x8b95a5;
const ACTIVE_BOX: u32 = 0x58a6ff;
const PART_BOX_OPACITY: f32 = 0.3;
const HOVER_COLOUR: u32 = 0xffffff;
const SELECT_COLOUR: u32 = 0x58a6ff;
const BOX_COLOUR: u32 = 0x6ee7a8;
const LAYER_BOX: u32 = 0x6e7785;
/// Outlining more cells than this would cost more lines than the picture is worth.
const OUTLINE_CAP: usize = 20_000;
const MAX_SWATCHES: usize = 24;
const DEFAULT_BACKDROP: u32 = 0x121212;
const PREF_NAV: &str = "blueprint_nav";
const PREF_LIGHT: &str = "blueprint_light";
const PREF_BG: &str = "blueprint_backdrop";
const PREF_SWATCHES: &str = "blueprint_swatches";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Backdrop {
    #[default]
    Default,
    None,
    Colour,
}

impl Backdrop {
    pub const ALL: [Backdrop; 3] = [Backdrop::Default, Backdrop::None, Backdrop::Colour];
    pub fn key(self) -> &'static str {
        match self {
            Backdrop::Default => "default",
            Backdrop::None => "none",
            Backdrop::Colour => "color",
        }
    }
}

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
    Move,
    Select,
    Box,
}

impl Tool {
    pub const ORDER: [Tool; 7] = [Tool::Paint, Tool::Pick, Tool::Add, Tool::Erase, Tool::Move, Tool::Select, Tool::Box];
    pub fn key(self) -> &'static str {
        match self {
            Tool::Paint => "paint",
            Tool::Pick => "pick",
            Tool::Add => "add",
            Tool::Erase => "erase",
            Tool::Move => "move",
            Tool::Select => "select",
            Tool::Box => "box",
        }
    }
    pub fn shortcut(self) -> &'static str {
        match self {
            Tool::Paint => "B",
            Tool::Pick => "I",
            Tool::Add => "A",
            Tool::Erase => "E",
            Tool::Move => "V",
            Tool::Select => "S",
            Tool::Box => "R",
        }
    }
}

/// The Check it over panel: the kind picked, the last report and whether edits outdated it.
#[derive(Debug, Default)]
struct Checkup {
    kind: String,
    report: Option<Value>,
    stale: bool,
    shown: HashSet<usize>,
    running: bool,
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
    note: Option<String>,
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
    grab: Grab,
    scope: Scope,
    change: Change,
    mask: Mask,
    copy_behind: bool,
    /// The voxel the Selected panel describes.
    selected: Option<usize>,
    slice: Slice,
    boxd: Option<BoxDrag>,
    box_clear: bool,
    anchor: usize,
    history: stack::History,
    /// A Move drag: the world motion not yet a whole voxel, and what it has moved so far.
    move_acc: [f32; 3],
    moved: [i32; 3],
    nav: Nav,
    light: Option<LightCtl>,
    light_open: bool,
    backdrop: Backdrop,
    backdrop_rgb: u32,
    backdrop_hex: String,
    swatches: Vec<u32>,
    prefs: bool,
    check: Checkup,
    controls: bool,
}

#[derive(Debug)]
struct StrokeState {
    first: bool,
    last: Option<[i32; 3]>,
    normal: Option<[i32; 3]>,
    /// Alt was held when it began: the stroke picks rather than uses the tool.
    alt: bool,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenBlueprint,
    OpenModel,
    Picked(R<Vec<PathBuf>>),
    Opened(R<Take<Loaded>>),
    Meshed(u64, u64, Option<(usize, i32)>, Take<Arc<PartMesh>>),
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
    Grab(Grab),
    Scope(Scope),
    Change(Change),
    SelOut(bool),
    SelClear,
    Nudge(usize, i32),
    CopyBehind(bool),
    Slice(Option<usize>),
    SliceAt(i32),
    BoxClear(bool),
    Transform(String),
    Replaced(u64, String, R<Take<Doc>>),
    AddLayer,
    AddPart,
    MoreFiles(bool, R<Vec<PathBuf>>),
    Joined(bool, R<Vec<Take<Doc>>>),
    RemoveDoc(usize),
    Reorder(usize, bool),
    Anchor(usize),
    Align(String),
    Offset(usize, i32),
    Union,
    Unioned(R<api::Reply>),
    Lock(usize),
    Attach(String),
    MovePart(usize, i32),
    SavePart,
    ImportQb,
    QbPicked(R<Vec<PathBuf>>),
    Imported(String, R<api::Reply>),
    ExportQb,
    Exported(R<(api::Reply, Option<String>)>),
    CheckKind(String),
    RunCheck,
    Checked(R<Value>),
    Finding(usize),
    LightOpen(bool),
    LightSet(usize, f32),
    LightReset,
    Backdrop(Backdrop),
    BackdropHex(String),
    Snapshot,
    Wrote(R<Option<String>>),
    SaveSwatch,
    RemoveSwatch(u32),
    ApplyRow(usize),
    Nav(Nav),
    Controls(bool),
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
        self.docs.iter().any(|d| d.dirty() || d.mov != [0; 3] || d.replaced)
    }

    /// `inModelView`: the whole model is showing, so Ctrl+Z belongs to the model.
    fn model_view(&self) -> bool {
        self.project && !self.isolate
    }

    fn stacked(&self) -> bool {
        !self.project && self.docs.len() > 1
    }

    fn left_mode(&self) -> Left {
        if !self.tool_live() {
            return Left::Orbit;
        }
        match self.tool {
            Some(Tool::Move) => Left::Move,
            Some(Tool::Select) => Left::Marquee,
            Some(_) => Left::Stroke,
            None => Left::Orbit,
        }
    }

    fn clear_selection(&mut self) {
        self.mask = Mask::default();
    }

    fn prune(&mut self) {
        if let Some(d) = self.docs.get(self.active) {
            if !self.mask.prune(d) {
                self.mask.out = false;
            }
        }
        if self.selected.is_some_and(|i| self.doc().is_none_or(|d| i >= d.vox.len() || !d.vox.live[i])) {
            self.selected = None;
        }
    }

    /// `setActive`: a new part or layer drops the selection and any box in progress.
    fn set_active(&mut self, i: usize) {
        if i >= self.docs.len() {
            return;
        }
        self.active = i;
        self.hover = None;
        self.selected = None;
        self.boxd = None;
        self.clear_selection();
        let size = self.docs[i].size;
        self.slice.set(size, None, None, None);
    }

    fn part_name(&self, i: usize) -> String {
        let cut = doc::part_prefix(&self.docs.iter().map(|d| d.name.clone()).collect::<Vec<_>>());
        let n = &self.docs[i].name;
        if !self.project {
            return n.clone();
        }
        doc::strip_ext(n).get(cut..).filter(|s| !s.is_empty()).unwrap_or(n).replace('_', " ")
    }

    /// The model's history gets one entry per stroke on a part while the whole model shows.
    fn log_edit(&mut self) {
        if self.model_view() {
            if let Some(d) = self.doc() {
                let id = d.id;
                self.history.push(stack::Entry::Edit(id));
            }
        }
    }

    fn commit(&mut self, batch: Vec<doc::Rec>) -> bool {
        let Some(d) = self.docs.get_mut(self.active) else { return false };
        if batch.is_empty() {
            return false;
        }
        d.commit(batch);
        self.log_edit();
        self.check.stale = self.check.report.is_some();
        true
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
        if self.stacked() {
            let t = stack::placement(&self.docs, self.anchor, i).unwrap_or([0; 3]);
            return camera::translation(t[0] as f32, t[1] as f32, t[2] as f32);
        }
        doc::matrix_for(self.project, rig, d)
    }

    fn shown(&self, i: usize) -> bool {
        if i == self.active {
            return true;
        }
        if self.stacked() && stack::placement(&self.docs, self.anchor, i).is_none() {
            return false;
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
        let matrix = self.matrix(self.active);
        let target = pick::Target { occ: &d.occ, bounds: d.bounds, matrix, only: self.slice.key() };
        pick::pick(&[target], o, dir).or_else(|| self.slice.key().and_then(|(axis, at)| pick::plane(&matrix, o, dir, axis, at)))
    }

    /// Which shown part is under the cursor, for picking the part to work on.
    fn part_at(&self, p: Point) -> Option<usize> {
        if self.size.width < 1.0 || self.anim.on {
            return None;
        }
        let (o, dir) = self.camera.ray(p.x, p.y, self.size.width, self.size.height);
        let ids: Vec<usize> = (0..self.docs.len()).filter(|&i| self.shown(i)).collect();
        let targets: Vec<pick::Target> = ids.iter().map(|&i| pick::Target { occ: &self.docs[i].occ, bounds: self.docs[i].bounds, matrix: self.matrix(i), only: None }).collect();
        pick::pick(&targets, o, dir).map(|h| ids[h.part])
    }

    fn in_grid(&self, c: [i32; 3]) -> bool {
        self.doc().is_some_and(|d| (0..3).all(|a| c[a] >= 0 && c[a] < d.size[a]))
    }

    fn lighting(&self) -> scene::Lighting {
        self.light.map(|l| l.lighting()).unwrap_or_default()
    }

    fn backdrop_colour(&self) -> Option<[f32; 3]> {
        let c = match self.backdrop {
            Backdrop::Default => return None,
            Backdrop::None => DEFAULT_BACKDROP,
            Backdrop::Colour => self.backdrop_rgb,
        };
        Some([(c >> 16) as u8, (c >> 8) as u8, c as u8].map(|b| b as f32 / 255.0))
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
            let b = mesh.bounds.transformed(&model);
            if self.project && self.docs.len() > 1 {
                if i == self.active {
                    scene::box_lines(&b, ACTIVE_BOX, 0.75, &mut lines);
                } else {
                    scene::box_lines(&b, PART_BOX, PART_BOX_OPACITY, &mut lines);
                }
            } else if self.stacked() && i != self.active {
                scene::box_lines(&b, LAYER_BOX, 0.9, &mut lines);
            }
            parts.push(Part { mesh, model });
        }
        let m = self.matrix(self.active);
        if let (true, Some(a)) = (self.show_attach, self.doc().and_then(|d| d.attachment)) {
            scene::outline(&[a], &m, ATTACH_COLOUR, 1.25, &mut lines);
        }
        if let Some(d) = self.doc() {
            if !self.mask.rows.is_empty() {
                let cells: Vec<[i32; 3]> = self.mask.rows.iter().filter(|&&i| i < d.vox.len() && d.vox.live[i]).take(OUTLINE_CAP).map(|&i| d.cell(i)).collect();
                scene::outline(&cells, &m, SELECT_COLOUR, 1.04, &mut lines);
            }
            if let Some(b) = &self.boxd {
                let (cells, scale) = b.preview(d.size, !self.box_clear);
                scene::outline(&cells[..cells.len().min(OUTLINE_CAP)], &m, BOX_COLOUR, scale, &mut lines);
            }
        }
        if let Some(report) = self.check.report.as_ref() {
            let anchor = self.matrix(self.anchor.min(self.docs.len() - 1));
            for (k, f) in report.get("findings").and_then(Value::as_array).into_iter().flatten().enumerate() {
                if !self.check.shown.contains(&k) {
                    continue;
                }
                let colour = match f.get("level").and_then(Value::as_str) {
                    Some("error") => 0xff5555,
                    Some("warning") => 0xffc857,
                    _ => 0x58a6ff,
                };
                let cells: Vec<[i32; 3]> = f.get("voxels").and_then(Value::as_array).into_iter().flatten().take(OUTLINE_CAP).filter_map(|v| {
                    let a = v.as_array()?;
                    Some([a.first()?.as_i64()? as i32, a.get(1)?.as_i64()? as i32, a.get(2)?.as_i64()? as i32])
                }).collect();
                scene::outline(&cells, &anchor, colour, 1.1, &mut lines);
            }
        }
        if let Some(h) = self.hover.filter(|_| self.tool_live() && !matches!(self.tool, Some(Tool::Move))) {
            let add = matches!(self.tool, Some(Tool::Add)) && !h.on_plane;
            let cell = if add { [h.cell[0] + h.normal[0], h.cell[1] + h.normal[1], h.cell[2] + h.normal[2]] } else { h.cell };
            if !h.on_plane || self.in_grid(cell) {
                scene::outline(&[cell], &m, HOVER_COLOUR, 1.06, &mut lines);
            }
        }
        let light = self.lighting();
        if self.light_open {
            let mut all = Aabb::default();
            for i in (0..self.docs.len()).filter(|&i| self.shown(i)) {
                all.union(&self.world_box(i));
            }
            let c = all.center();
            let s = camera::sub(all.max, all.min);
            let r = (0.5 * camera::dot(s, s).sqrt()).max(0.5);
            scene::guide_lines(light.dir, c, r, self.light.map(|l| l.intensity / 100.0).unwrap_or(1.0), &mut lines);
        }
        let moving = matches!(self.drag, Some((Drag::Orbit | Drag::Pan | Drag::Dolly, _))) || self.anim.playing;
        self.scene = Some(Arc::new(Scene::lit(parts, &self.camera, Arc::new(lines), self.brdf.clone(), moving, light, self.backdrop_colour())));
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
        for (i, d) in self.docs.iter().enumerate() {
            let slice = if i == self.active { self.slice.key() } else { None };
            if (d.meshed == d.revision && d.meshed_slice == slice) || self.meshing.contains(&d.id) {
                continue;
            }
            self.meshing.insert(d.id);
            let (id, rev, vox) = (d.id, d.revision, d.sliced(slice));
            tasks.push(blocking("bp-mesh", move || Doc::remesh(&vox)).map(move |r| match r {
                Ok(m) => wrap(Message::Meshed(id, rev, slice, Take::new(m))),
                Err(_) => wrap(Message::Meshed(id, rev, slice, Take(Arc::new(Mutex::new(None))))),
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
            Some(t) if !alt => t,
            _ if alt => Tool::Pick,
            _ => return,
        };
        if matches!(tool, Tool::Move | Tool::Select) {
            return;
        }
        let Some(stroke) = self.stroke.as_mut() else { return };
        if tool == Tool::Box {
            let slice = self.slice;
            let b = self.boxd.get_or_insert_with(BoxDrag::default);
            b.hit(hit.cell, hit.normal, &slice);
            return;
        }
        let add = tool == Tool::Add && !hit.on_plane;
        let target = if add { [hit.cell[0] + hit.normal[0], hit.cell[1] + hit.normal[1], hit.cell[2] + hit.normal[2]] } else { hit.cell };
        if stroke.last == Some(target) {
            return;
        }
        if add {
            if stroke.normal.is_some_and(|n| n != hit.normal) {
                return;
            }
            stroke.normal = Some(hit.normal);
        }
        stroke.last = Some(target);
        let first = stroke.first;
        let paint = self.paint;
        if hit.on_plane {
            if tool != Tool::Add || !self.in_grid(hit.cell) {
                return;
            }
        } else if tool == Tool::Add && self.slice.on && hit.normal[self.slice.axis] != 0 {
            self.status = Some(t("native.blueprint.slice_out"));
            return;
        }
        let scope = self.scope;
        let (colour, material) = self.change.parts(paint);
        let mask = self.mask.clone();
        let masked = !mask.rows.is_empty();
        let Some(d) = self.docs.get_mut(self.active) else { return };
        let row = d.row_at(hit.cell);
        if tool == Tool::Pick {
            let Some(i) = row else { return };
            self.paint.rgb = d.vox.rgb[i];
            if d.edit[i] {
                self.paint.t = d.t[i];
                self.paint.w = d.w[i];
            }
            self.hex = format!("#{:06X}", self.paint.rgb);
            let label = if d.edit[i] { format!(" \u{b7} {}", d.label(i)) } else { String::new() };
            let mut s = tf("native.blueprint.picked", &[("colour", &self.hex), ("material", &label)]);
            if !d.edit[i] {
                s.push_str(&t("native.blueprint.picked_colour_only"));
            }
            self.status = Some(s);
            self.selected = Some(i);
            return;
        }
        let mut batch = Vec::new();
        let mut refused = 0;
        match tool {
            Tool::Add => {
                if d.live_count() >= EDITOR_VOXEL_CAP {
                    cx.toast_problem(t("native.blueprint.too_many"));
                    return;
                }
                let at = if hit.on_plane { hit.cell } else { target };
                let i = d.add(at, paint, &mut batch);
                self.selected = Some(i);
            }
            Tool::Paint | Tool::Erase => {
                let Some(i) = row else { return };
                let targets: Vec<usize> = select::targets(d, i, scope).into_iter().filter(|&j| mask.allowed(j)).collect();
                if targets.is_empty() {
                    if masked {
                        self.status = Some(t("native.blueprint.outside_selection"));
                    }
                    return;
                }
                if tool == Tool::Erase {
                    for j in targets {
                        d.erase(j, &mut batch);
                    }
                    self.selected = None;
                } else {
                    self.selected = Some(i);
                    if colour.is_none() && material.is_none() {
                        return;
                    }
                    for j in targets {
                        if !d.apply(j, colour, material, &mut batch) {
                            refused += 1;
                        }
                    }
                }
            }
            _ => {}
        }
        if !batch.is_empty() {
            if first {
                self.commit(batch);
            } else if let Some(d) = self.docs.get_mut(self.active) {
                d.extend_last(batch);
            }
            if let Some(s) = self.stroke.as_mut() {
                s.first = false;
            }
            if tool == Tool::Erase {
                self.prune();
            }
        }
        if refused > 0 {
            self.status = Some(tn("native.blueprint.refused", refused, &[]));
        }
    }

    /// A Select click: gather from the voxel, adding to the selection with Shift.
    fn select_at(&mut self, p: Point, mods: Modifiers) {
        let Some(h) = self.pick_at(p).filter(|h| !h.on_plane) else {
            if mods.is_empty() {
                self.clear_selection();
            }
            return;
        };
        let Some(d) = self.doc() else { return };
        let Some(i) = d.row_at(h.cell) else { return };
        let got = select::grab(d, i, self.grab);
        if mods.shift() && !self.mask.rows.is_empty() {
            self.mask.rows.extend(got);
        } else {
            self.mask.rows = got;
        }
        self.selected = Some(i);
    }

    /// `onRect`: Shift adds, Ctrl takes away, a plain empty box clears.
    fn marquee(&mut self, a: Point, b: Point, mods: Modifiers) {
        let Some(d) = self.doc() else { return };
        let aspect = self.size.width.max(1.0) / self.size.height.max(1.0);
        let vp = mul(&camera::perspective(aspect), &self.camera.view());
        let caught = select::rect(d, &self.matrix(self.active), &vp, self.size.width, self.size.height, (a.x, a.y), (b.x, b.y), &self.slice);
        if caught.is_empty() {
            if mods.is_empty() {
                self.clear_selection();
            }
            let mut s = t("native.blueprint.marquee_none");
            if self.slice.on {
                s.push(' ');
                s.push_str(&t("native.blueprint.marquee_slice"));
            }
            self.status = Some(s);
            return;
        }
        let n = caught.len() as i64;
        let key = if mods.control() {
            for i in &caught {
                self.mask.rows.remove(i);
            }
            if self.mask.rows.is_empty() {
                self.mask.out = false;
            }
            "native.blueprint.marquee_removed"
        } else if mods.shift() {
            self.mask.rows.extend(caught);
            "native.blueprint.marquee_added"
        } else {
            self.mask.rows = caught.into_iter().collect();
            "native.blueprint.marquee_caught"
        };
        let total = self.mask.rows.len().to_string();
        self.status = Some(tn(key, n, &[("total", &total)]));
    }

    /// `commitBox`, when the drag lets go.
    fn finish_box(&mut self) {
        let Some(b) = self.boxd.take() else { return };
        let fill = !self.box_clear;
        let (paint, mask) = (self.paint, self.mask.clone());
        let Some(d) = self.docs.get_mut(self.active) else { return };
        if b.cells(d.size).is_empty() {
            return;
        }
        if fill && d.live_count() + b.cells(d.size).len() > EDITOR_VOXEL_CAP {
            self.status = Some(t("native.blueprint.too_many"));
            return;
        }
        let mut batch = Vec::new();
        let (done, skipped) = select::apply_box(d, &b, fill, paint, (!mask.rows.is_empty()).then_some(&mask), &mut batch);
        self.commit(batch);
        self.prune();
        self.status = Some(if done == 0 {
            t(if fill { "native.blueprint.box_none_fill" } else { "native.blueprint.box_none_clear" })
        } else {
            let mut s = tn(if fill { "native.blueprint.box_placed" } else { "native.blueprint.box_cleared" }, done as i64, &[]);
            if skipped > 0 {
                s.push_str(&tn("native.blueprint.box_skipped", skipped as i64, &[]));
            }
            s.push('.');
            s
        });
    }

    /// One whole-voxel step of the Move tool along the screen, for the active doc.
    fn move_by(&mut self, dx: f32, dy: f32) {
        let b = self.camera.basis();
        let s = 2.0 * self.camera.radius * (camera::FOV_DEG.to_radians() / 2.0).tan() / self.size.height.max(1.0);
        let world: [f32; 3] = std::array::from_fn(|k| (b.right[k] * dx - b.up[k] * dy) * s);
        let local = if self.project {
            let m = doc::place_matrix(self.rig.as_ref(), &self.docs[self.active]);
            camera::invert(&m).map(|inv| camera::dir(&inv, world)).unwrap_or(world)
        } else {
            world
        };
        for k in 0..3 {
            self.move_acc[k] += local[k];
        }
        let step: [i32; 3] = std::array::from_fn(|k| self.move_acc[k].round() as i32);
        if step == [0; 3] {
            return;
        }
        for k in 0..3 {
            self.move_acc[k] -= step[k] as f32;
            self.moved[k] += step[k];
        }
        let d = &mut self.docs[self.active];
        if self.project {
            d.mov = std::array::from_fn(|k| d.mov[k] + step[k]);
        } else {
            d.offset = std::array::from_fn(|k| d.offset[k] + step[k]);
        }
    }

    /// Why Move can't move this doc, if it can't.
    fn move_refusal(&self) -> Option<String> {
        let d = self.doc()?;
        if self.project && d.locked {
            return Some(tf("native.blueprint.part_locked", &[("name", &self.part_name(self.active))]));
        }
        if !self.project && self.active == self.anchor {
            return Some(t("native.blueprint.hint_move_anchor"));
        }
        None
    }

    /// Middle-click or Shift-click: work on the part under the cursor.
    fn choose_part(&mut self, p: Point, isolate: bool) {
        if !self.project || self.docs.len() < 2 {
            return;
        }
        let Some(i) = self.part_at(p) else { return };
        if i != self.active {
            self.set_active(i);
            self.status = Some(tf("native.blueprint.now_editing", &[("name", &self.part_name(i))]));
        }
        if isolate {
            self.isolate = true;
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
                let tool_ok = self.tool_live() || (mods.alt() && self.tool.is_none());
                let mode = match mode {
                    Drag::Tool if hit.is_none() || !tool_ok => Drag::Orbit,
                    Drag::Move if !self.tool_live() => Drag::Orbit,
                    m => m,
                };
                self.drag = Some((mode, p));
                if mode == Drag::Pan {
                    self.pan_depth = hit.map(|h| {
                        let (o, d) = self.camera.ray(p.x, p.y, self.size.width, self.size.height);
                        self.camera.depth_of([o[0] + d[0] * h.t, o[1] + d[1] * h.t, o[2] + d[2] * h.t])
                    });
                }
                if mode == Drag::Move {
                    self.move_acc = [0.0; 3];
                    self.moved = [0; 3];
                    if let Some(why) = self.move_refusal() {
                        self.status = Some(why);
                        self.drag = None;
                    }
                }
                if mode == Drag::Tool {
                    self.stroke = Some(StrokeState { first: true, last: None, normal: None, alt: mods.alt() });
                    if self.tool == Some(Tool::Box) {
                        self.boxd = Some(BoxDrag::default());
                    }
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
                    Drag::Dolly => self.camera.zoom(((dy - dx) * 0.005).exp()),
                    Drag::Move => self.move_by(dx, dy),
                    Drag::Marquee => {}
                    Drag::Tool => {
                        let hit = self.pick_at(p);
                        self.hover = hit;
                        let alt = self.stroke.as_ref().is_some_and(|s| s.alt);
                        if let Some(h) = hit {
                            self.apply_tool(h, alt, cx);
                        }
                    }
                }
            }
            Input::End(p, _moved) => {
                let mode = self.drag.take().map(|d| d.0);
                self.pan_depth = None;
                self.stroke = None;
                if mode == Some(Drag::Tool) && self.boxd.is_some() {
                    self.finish_box();
                }
                if mode == Some(Drag::Move) && self.moved != [0; 3] {
                    if self.project {
                        if self.model_view() {
                            let id = self.docs[self.active].id;
                            self.history.push(stack::Entry::Move(id, self.moved));
                        }
                    }
                    self.check.stale = self.check.report.is_some();
                    self.moved = [0; 3];
                }
                self.hover = if self.cursor.is_some() { self.pick_at(p) } else { None };
            }
            Input::Click(p, mods) => {
                if self.tool == Some(Tool::Select) && self.tool_live() {
                    self.select_at(p, mods);
                } else if mods.shift() {
                    self.choose_part(p, false);
                }
            }
            Input::Middle(p) => self.choose_part(p, false),
            Input::Double(p) => self.choose_part(p, true),
            Input::Rect(a, b, mods) => {
                if self.tool == Some(Tool::Select) && self.tool_live() {
                    self.marquee(a, b, mods);
                }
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
        self.anchor = 0;
        self.history = stack::History::default();
        self.check.report = None;
        self.check.shown.clear();
        self.check.stale = false;
        self.slice.on = false;
        self.set_active(0);
        if self.project {
            for d in &mut self.docs {
                d.locked = true;
            }
        }
        self.status = (!l.skipped.is_empty()).then(|| tn("native.blueprint.skipped", l.skipped.len() as i64, &[("names", &l.skipped.join(", "))])).or(l.note);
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

fn doc_of(up: Upload) -> R<Doc> {
    let v = api::inspect_now(&up)?;
    let mut d = Doc::from_payload(up, &v, String::new(), None);
    d.mesh = Some(Doc::remesh(&d.vox));
    d.meshed = d.revision;
    Ok(d)
}

fn load_blueprint(up: Upload) -> R<Loaded> {
    let d = doc_of(up)?;
    Ok(Loaded { name: d.name.clone(), docs: vec![d], rig: None, project: false, archive: None, source: String::new(), skipped: Vec::new(), note: None })
}

/// Blueprints that join what is open: layers of a stack, or parts of a model.
fn join(ups: Vec<Upload>, part: bool) -> Task<Page> {
    blocking("bp-join", move || ups.into_iter().map(|u| doc_of(u).map(Take::new)).collect::<R<Vec<_>>>()).map(move |r| wrap(Message::Joined(part, r.and_then(|x| x))))
}

fn pick_more(part: bool) -> Task<Page> {
    let title = t(if part { "native.blueprint.add_part" } else { "native.blueprint.add_layer" });
    blocking("bp-pick", move || {
        let d = btt_core::Dialog::new(&title).filter("Blueprint", &["blueprint"]);
        crate::host::file_dialog(d).pick_files().unwrap_or_default()
    })
    .map(move |r| wrap(Message::MoreFiles(part, r)))
}

/// Writes through the Save As dialog; `None` when cancelled.
/// Debug builds with `BTT_BLUEPRINT_SAVE_DIR` write there instead, so a script can check the file.
fn write_bytes(name: &str, bytes: &[u8]) -> R<Option<String>> {
    if let Some(dir) = debug_env("BTT_BLUEPRINT_SAVE_DIR") {
        let path = PathBuf::from(dir).join(name);
        std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
        return Ok(Some(path.display().to_string()));
    }
    api::write_now(name, bytes)
}

/// `#rrggbb` as a number.
fn rgb_of(s: &str) -> Option<u32> {
    let h = s.trim().trim_start_matches('#');
    (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten()
}

/// The snapshot's file name, as viewer_stage.js slugs it.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let s: String = out.trim_matches('-').chars().take(60).collect();
    if s.is_empty() {
        "model".into()
    } else {
        s
    }
}

/// importQb's summary as one sentence.
fn qb_note(s: &Value) -> String {
    let mut bits = Vec::new();
    let maps: Vec<String> = s.get("maps").and_then(Value::as_array).into_iter().flatten().filter_map(|m| m.as_str().map(String::from)).collect();
    if maps.is_empty() {
        bits.push(t("native.blueprint.qb_no_maps"));
    } else {
        bits.push(tn("native.blueprint.qb_maps", maps.len() as i64, &[("maps", &maps.join(", "))]));
    }
    bits.push(t(match s.get("attachment_source").and_then(Value::as_str) {
        Some("marker") => "native.blueprint.qb_marker",
        Some("offset") => "native.blueprint.qb_offset",
        _ => "native.blueprint.qb_centred",
    }));
    let n = |k: &str| s.get(k).and_then(Value::as_i64).unwrap_or(0);
    let lossy = n("unknown_type") + n("unknown_alpha") + n("unknown_specular");
    if lossy > 0 {
        bits.push(tn("native.blueprint.qb_lossy", lossy, &[]));
    }
    tf("native.blueprint.compiled", &[("what", &bits.join("; "))])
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
        note: None,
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
    if state.docs.is_empty() {
        return Task::none();
    }
    let Key::Character(c) = key else { return Task::none() };
    let c = c.to_lowercase();
    let pick = |tool: Tool| if state.tool == Some(tool) { Task::none() } else { Task::done(wrap(Message::Tool(tool))) };
    let m = if mods.command() {
        match c.as_str() {
            "z" if mods.shift() => Message::Redo,
            "z" => Message::Undo,
            "y" => Message::Redo,
            "s" if state.dirty() && state.loading.is_none() => Message::Save,
            _ => return Task::none(),
        }
    } else {
        let by_key = Tool::ORDER.into_iter().find(|t| t.shortcut().eq_ignore_ascii_case(&c));
        let by_digit = c.parse::<usize>().ok().filter(|n| (1..=7).contains(n)).map(|n| Tool::ORDER[n - 1]);
        if let Some(tool) = by_key.or(by_digit).or((c == "m").then_some(Tool::Select)) {
            return pick(tool);
        }
        match c.as_str() {
            "[" if state.slice.on => Message::SliceAt(state.slice.at - 1),
            "]" if state.slice.on => Message::SliceAt(state.slice.at + 1),
            _ => return Task::none(),
        }
    };
    Task::done(wrap(m))
}

pub fn update(state: &mut State, message: Message, cx: &mut Cx) -> Task<Page> {
    state.software = matches!(cx.shared.renderer, Some(crate::gpu::Renderer::Software));
    state.ui_scale = cx.shared.settings.ui_scale() as f32;
    state.load_prefs(cx);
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
        Message::Meshed(id, rev, slice, m) => {
            state.meshing.remove(&id);
            if let (Some(d), Some(m)) = (state.docs.iter_mut().find(|d| d.id == id), m.take()) {
                if rev >= d.meshed {
                    d.mesh = Some(m);
                    d.meshed = rev;
                    d.meshed_slice = slice;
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
        Message::Tool(tool) => {
            state.tool = if state.tool == Some(tool) { None } else { Some(tool) };
            state.boxd = None;
        }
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
                state.paint.w = 0;
            }
        }
        Message::Finish(k) => state.paint.w = k.parse().unwrap_or(state.paint.w),
        Message::Isolate(on) => state.isolate = on,
        Message::ShowAttach(on) => state.show_attach = on,
        Message::Active(i) => state.set_active(i),
        Message::Visible(i, on) => {
            if let Some(d) = state.docs.get_mut(i) {
                d.visible = on;
            }
        }
        Message::Undo | Message::Redo => {
            let back = matches!(message, Message::Undo);
            if state.model_view() {
                let done = if back { state.history.undo(&mut state.docs) } else { state.history.redo(&mut state.docs) };
                state.status = done.map(|d| match d {
                    stack::Done::Edit(i) => tf(if back { "native.blueprint.undone_on" } else { "native.blueprint.redone_on" }, &[("name", &state.part_name(i))]),
                    stack::Done::Move => t(if back { "native.blueprint.move_undone" } else { "native.blueprint.move_redone" }),
                    stack::Done::Ap(i, ap) => {
                        doc::layout_unplaced(state.rig.as_ref(), &mut state.docs);
                        match ap {
                            Some(a) => tf("native.blueprint.put_back_on", &[("name", &state.part_name(i)), ("ap", &a.replace('_', " "))]),
                            None => tf("native.blueprint.put_back_beside", &[("name", &state.part_name(i))]),
                        }
                    }
                });
            } else if let Some(d) = state.docs.get_mut(state.active) {
                if back {
                    d.undo();
                } else {
                    d.redo();
                }
            }
            state.prune();
            state.check.stale = state.check.report.is_some();
        }
        Message::Revert => {
            for d in &mut state.docs {
                d.revert();
                d.mov = [0; 3];
            }
            state.history = stack::History::default();
            state.prune();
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
                ["tool", k] => {
                    if let Some(tool) = Tool::ORDER.into_iter().find(|t| t.key() == *k).filter(|t| state.tool != Some(*t)) {
                        tasks.push(Task::done(wrap(Message::Tool(tool))));
                    }
                }
                ["drag", x0, y0, x1, y1, rest @ ..] => {
                    let (a, b) = (at(x0, y0), at(x1, y1));
                    let mods = match rest {
                        ["shift"] => Modifiers::SHIFT,
                        ["ctrl"] => Modifiers::CTRL,
                        _ => Modifiers::empty(),
                    };
                    let mode = match state.left_mode() {
                        Left::Marquee => Drag::Marquee,
                        Left::Move => Drag::Move,
                        Left::Stroke => Drag::Tool,
                        Left::Orbit => Drag::Orbit,
                    };
                    tasks.push(Task::done(wrap(Message::Stage(Input::Begin(mode, a, mods)))));
                    for k in 1..=8 {
                        let f = k as f32 / 8.0;
                        tasks.push(Task::done(wrap(Message::Stage(Input::Move(Point::new(a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f))))));
                    }
                    tasks.push(Task::done(wrap(Message::Stage(Input::End(b, true)))));
                    if mode == Drag::Marquee {
                        tasks.push(Task::done(wrap(Message::Stage(Input::Rect(a, b, mods)))));
                    }
                }
                ["select", x, y, rest @ ..] => {
                    let mods = if rest == ["shift"] { Modifiers::SHIFT } else { Modifiers::empty() };
                    tasks.push(Task::done(wrap(Message::Stage(Input::Click(at(x, y), mods)))));
                }
                ["grab", k] => {
                    if let Some(g) = Grab::ALL.into_iter().find(|g| g.key() == *k) {
                        tasks.push(Task::done(wrap(Message::Grab(g))));
                    }
                }
                ["scope", k] => {
                    if let Some(s) = Scope::ALL.into_iter().find(|s| s.key() == *k) {
                        tasks.push(Task::done(wrap(Message::Scope(s))));
                    }
                }
                ["nudge", axis, dir] => tasks.push(Task::done(wrap(Message::Nudge(axis.parse().unwrap_or(0), dir.parse().unwrap_or(1))))),
                ["slice", "off"] => tasks.push(Task::done(wrap(Message::Slice(None)))),
                ["slice", a] => tasks.push(Task::done(wrap(Message::Slice(["x", "y", "z"].iter().position(|x| x == a))))),
                ["slicestep", n] => tasks.push(Task::done(wrap(Message::SliceAt(state.slice.at + n.parse::<i32>().unwrap_or(1))))),
                ["boxclear", on] => tasks.push(Task::done(wrap(Message::BoxClear(*on == "on")))),
                ["xform", op] => tasks.push(Task::done(wrap(Message::Transform(op.to_string())))),
                ["light", "open"] => tasks.push(Task::done(wrap(Message::LightOpen(true)))),
                ["light", "close"] => tasks.push(Task::done(wrap(Message::LightOpen(false)))),
                ["light", i, a, e] => {
                    for (k, v) in [i, a, e].iter().enumerate() {
                        tasks.push(Task::done(wrap(Message::LightSet(k, v.parse().unwrap_or(0.0)))));
                    }
                }
                ["backdrop", k] => {
                    if let Some(b) = Backdrop::ALL.into_iter().find(|b| b.key() == *k) {
                        tasks.push(Task::done(wrap(Message::Backdrop(b))));
                    }
                }
                ["redo"] => tasks.push(Task::done(wrap(Message::Redo))),
                ["part", n] => tasks.push(Task::done(wrap(Message::Active(n.parse().unwrap_or(0))))),
                ["isolate", on] => tasks.push(Task::done(wrap(Message::Isolate(*on == "on")))),
                ["unlock", n] => tasks.push(Task::done(wrap(Message::Lock(n.parse().unwrap_or(0))))),
                ["movepart", axis, dir] => tasks.push(Task::done(wrap(Message::MovePart(axis.parse().unwrap_or(0), dir.parse().unwrap_or(1))))),
                ["layer", ..] => {
                    let ups: R<Vec<Upload>> = step["layer ".len()..].split('|').map(|p| api::read_file(PathBuf::from(p.trim()))).collect();
                    match ups {
                        Ok(u) => tasks.push(join(u, false)),
                        Err(e) => crate::log::warn("blueprint", e),
                    }
                }
                ["qb", ..] => tasks.push(state.import_qb(step["qb ".len()..].split('|').map(|p| PathBuf::from(p.trim())).collect())),
                ["check", k] => {
                    tasks.push(Task::done(wrap(Message::CheckKind(k.to_string()))));
                    tasks.push(Task::done(wrap(Message::RunCheck)));
                }
                ["finding", n] => tasks.push(Task::done(wrap(Message::Finding(n.parse().unwrap_or(0))))),
                ["union"] => tasks.push(Task::done(wrap(Message::Union))),
                ["snapshot"] => tasks.push(Task::done(wrap(Message::Snapshot))),
                ["exportqb"] => tasks.push(Task::done(wrap(Message::ExportQb))),
                ["save"] => tasks.push(Task::done(wrap(Message::Save))),
                ["status"] => crate::log::info("blueprint", format!("status: {:?}", state.status)),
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
            crate::log::info(
                "blueprint",
                format!(
                    "script: {step} -> hover {:?}, edits {}, selected {}, slice {:?}, active {}, status {:?}",
                    state.hover.map(|h| h.cell),
                    state.docs.iter().map(|d| d.edit_list().len()).sum::<usize>(),
                    state.mask.rows.len(),
                    state.slice.key(),
                    state.active,
                    state.status
                ),
            );
            let rest = rest.to_vec();
            let pause = match words.as_slice() {
                ["wait", s] => s.parse::<u64>().unwrap_or(1) * 1000,
                _ => 400,
            };
            tasks.push(blocking("bp-script", move || std::thread::sleep(std::time::Duration::from_millis(pause))).map(move |_| wrap(Message::Script(rest.clone()))));
            return Task::batch(tasks);
        }
        Message::Grab(g) => state.grab = g,
        Message::Scope(s) => state.scope = s,
        Message::Change(c) => state.change = c,
        Message::SelOut(out) => state.mask.out = out,
        Message::SelClear => state.clear_selection(),
        Message::CopyBehind(on) => state.copy_behind = on,
        Message::Nudge(axis, dir) => {
            let rows = state.mask.rows.clone();
            let copy = state.copy_behind;
            let mut delta = [0; 3];
            delta[axis] = dir;
            let Some(d) = state.docs.get_mut(state.active) else { return Task::none() };
            let mut batch = Vec::new();
            let now = select::shift(d, &rows, delta, copy, &mut batch);
            let n = now.len() as i64;
            state.commit(batch);
            state.mask.rows = now;
            state.selected = None;
            state.status = Some(tn(if copy { "native.blueprint.copied_n" } else { "native.blueprint.moved_n" }, n, &[]));
        }
        Message::Slice(axis) => {
            let Some(size) = state.doc().map(|d| d.size) else { return Task::none() };
            match axis {
                None => state.slice.set(size, Some(false), None, None),
                Some(a) => state.slice.set(size, Some(true), Some(a), None),
            }
            state.boxd = None;
            state.hover = None;
        }
        Message::SliceAt(at) => {
            let Some(size) = state.doc().map(|d| d.size) else { return Task::none() };
            state.slice.set(size, None, None, Some(at));
            state.boxd = None;
            state.hover = None;
        }
        Message::BoxClear(on) => state.box_clear = on,
        Message::Transform(op) => {
            let Some(d) = state.doc() else { return Task::none() };
            let label = d.transforms.iter().find(|(o, _)| *o == op).map(|(_, l)| l.clone()).unwrap_or_else(|| op.clone());
            let parts = vec![api::Part::File("file", d.upload.clone()), api::Part::Text("edits", Value::Array(d.edit_list()).to_string()), api::Part::Text("ops", json!([op]).to_string())];
            let (id, name) = (d.id, d.upload.name.clone());
            state.status = Some(t("native.blueprint.turning"));
            return blocking("bp-transform", move || -> R<(Doc, String)> {
                let r = api::transform_now(&parts)?;
                let s = &r.summary;
                let mut bits = vec![label.to_lowercase()];
                let size = |k: &str| s.get(k).and_then(Value::as_array).map(|a| a.iter().map(|v| v.to_string()).collect::<Vec<_>>());
                if let (Some(a), Some(b)) = (size("size_before"), size("size_after")) {
                    if a != b {
                        bits.push(tf("native.blueprint.turned_size", &[("size", &b.join("\u{d7}"))]));
                    }
                }
                if s.get("attachment").is_some_and(|v| !v.is_null() && v != &Value::Bool(false)) {
                    bits.push(t("native.blueprint.turned_attachment"));
                }
                if let Some(n) = s.get("entities").and_then(Value::as_i64).filter(|n| *n > 0) {
                    bits.push(tn("native.blueprint.turned_entities", n, &[]));
                }
                let d = doc_of(Upload { name, bytes: r.body })?;
                Ok((d, tf("native.blueprint.turned", &[("what", &bits.join(" \u{b7} "))])))
            })
            .map(move |r| match r.and_then(|x| x) {
                Ok((d, note)) => wrap(Message::Replaced(id, note, Ok(Take::new(d)))),
                Err(e) => wrap(Message::Replaced(id, String::new(), Err(e))),
            });
        }
        Message::Replaced(id, note, r) => match r.map(|x| x.take()) {
            Ok(Some(mut new)) => {
                let Some(i) = state.docs.iter().position(|d| d.id == id) else { return Task::none() };
                let old = &state.docs[i];
                new.path = old.path.clone();
                new.ap = old.ap.clone();
                new.added = old.added;
                new.row = old.row;
                new.mov = old.mov;
                new.locked = old.locked;
                new.mode = old.mode.clone();
                new.offset = old.offset;
                new.visible = old.visible;
                new.replaced = state.project;
                state.docs[i] = new;
                state.set_active(i);
                state.status = Some(note);
                if !state.project && state.docs.len() == 1 {
                    state.frame_all();
                }
            }
            Ok(None) => {}
            Err(e) => state.status = Some(e),
        },
        Message::AddLayer => return pick_more(false),
        Message::AddPart => return pick_more(true),
        Message::MoreFiles(part, Ok(paths)) if !paths.is_empty() => {
            let ups: R<Vec<Upload>> = paths.into_iter().map(api::read_file).collect();
            let ups = match ups {
                Ok(u) => u,
                Err(e) => {
                    state.status = Some(e);
                    return Task::none();
                }
            };
            return join(ups, part);
        }
        Message::MoreFiles(_, Ok(_)) => {}
        Message::MoreFiles(_, Err(e)) => state.status = Some(e),
        Message::Joined(part, r) => match r {
            Ok(list) => {
                for d in list.into_iter().filter_map(|d| d.take()) {
                    let name = d.name.clone();
                    if part {
                        if state.docs.len() >= stack::MAX_PARTS {
                            state.status = Some(t("native.blueprint.parts_full"));
                            break;
                        }
                        let mut d = d;
                        d.added = true;
                        d.locked = false;
                        state.docs.push(d);
                        doc::layout_unplaced(state.rig.as_ref(), &mut state.docs);
                        let i = state.docs.len() - 1;
                        state.set_active(i);
                        state.status = Some(tf(if state.rig.is_some() { "native.blueprint.part_in" } else { "native.blueprint.part_in_norig" }, &[("name", &name)]));
                    } else {
                        if state.docs.len() >= stack::MAX_LAYERS {
                            state.status = Some(t("native.blueprint.layers_full"));
                            break;
                        }
                        let mut d = d;
                        let both = state.docs.get(state.anchor).is_some_and(|a| a.attachment.is_some()) && d.attachment.is_some();
                        d.mode = if both { "attachment" } else { "centre" }.into();
                        state.docs.push(d);
                        let i = state.docs.len() - 1;
                        state.set_active(i);
                        state.status = Some(tf("native.blueprint.layered_in", &[("name", &name)]));
                    }
                }
            }
            Err(e) => state.status = Some(e),
        },
        Message::RemoveDoc(i) => {
            if i >= state.docs.len() || state.docs.len() < 2 {
                return Task::none();
            }
            if !state.project && i == state.anchor {
                state.status = Some(t("native.blueprint.anchor_stays"));
                return Task::none();
            }
            state.docs.remove(i);
            if state.anchor > i {
                state.anchor -= 1;
            }
            let next = if state.active > i { state.active - 1 } else { state.active.min(state.docs.len() - 1) };
            state.set_active(next);
            state.history.undo.retain(|e| !matches!(e, stack::Entry::Edit(id) | stack::Entry::Move(id, _) | stack::Entry::Ap(id, _, _) if !state.docs.iter().any(|d| d.id == *id)));
        }
        Message::Reorder(i, up) => {
            stack::reorder(&mut state.docs, &mut state.anchor, &mut state.active, i, up);
        }
        Message::Anchor(i) => {
            stack::set_anchor(&mut state.docs, &mut state.anchor, i);
        }
        Message::Align(mode) => {
            if let Some(d) = state.docs.get_mut(state.active) {
                d.mode = mode;
                d.offset = [0; 3];
            }
        }
        Message::Offset(axis, dir) => {
            if state.active != state.anchor {
                if let Some(d) = state.docs.get_mut(state.active) {
                    d.offset[axis] += dir;
                }
            }
        }
        Message::Union => {
            if !state.stacked() {
                return Task::none();
            }
            state.status = Some(t("native.blueprint.unioning"));
            return api::flatten(state.form()).map(|r| wrap(Message::Unioned(r)));
        }
        Message::Unioned(r) => match r {
            Ok(reply) => {
                let s = &reply.summary;
                let n = |k: &str| s.get(k).and_then(Value::as_i64).unwrap_or(0);
                let mut bits = vec![tf("native.blueprint.union_from", &[("voxels", &n("voxels").to_string()), ("models", &(n("layers") + 1).to_string())])];
                if n("hidden") > 0 {
                    bits.push(tn("native.blueprint.union_hidden", n("hidden"), &[]));
                }
                if let Some(e) = s.get("entities").filter(|v| v.as_i64().is_none_or(|x| x > 0)).filter(|v| !v.is_null()) {
                    bits.push(e.as_str().map(String::from).unwrap_or_else(|| e.to_string()));
                }
                let note = tf("native.blueprint.unioned", &[("what", &bits.join(" \u{b7} "))]);
                let name = state.docs[state.anchor].upload.name.clone();
                let up = Upload { name, bytes: reply.body };
                return blocking("bp-open", move || load_blueprint(up)).map(move |r| wrap(Message::Opened(r.and_then(|x| x).map(|mut l| {
                    l.note = Some(note.clone());
                    Take::new(l)
                }))));
            }
            Err(e) => state.status = Some(e),
        },
        Message::Lock(i) => {
            if let Some(d) = state.docs.get_mut(i) {
                d.locked = !d.locked;
                if !d.locked {
                    state.status = Some(tf("native.blueprint.unlocked", &[("name", &state.part_name(i))]));
                }
            }
        }
        Message::Attach(ap) => {
            let ap = Some(ap).filter(|a| !a.is_empty());
            let Some(d) = state.docs.get_mut(state.active) else { return Task::none() };
            if d.ap == ap {
                return Task::none();
            }
            let (id, was) = (d.id, d.ap.clone());
            d.ap = ap.clone();
            d.mov = [0; 3];
            doc::layout_unplaced(state.rig.as_ref(), &mut state.docs);
            state.history.push(stack::Entry::Ap(id, was, ap));
        }
        Message::MovePart(axis, dir) => {
            if let Some(why) = state.move_refusal() {
                state.status = Some(why);
                return Task::none();
            }
            let d = &mut state.docs[state.active];
            d.mov[axis] += dir;
            let id = d.id;
            let mut delta = [0; 3];
            delta[axis] = dir;
            if state.model_view() {
                state.history.push(stack::Entry::Move(id, delta));
            }
        }
        Message::SavePart => {
            let Some(d) = state.doc() else { return Task::none() };
            if state.loading.is_some() {
                return Task::none();
            }
            let parts = vec![api::Part::File("file", d.upload.clone()), api::Part::Text("edits", Value::Array(d.edit_list()).to_string())];
            let name = d.upload.name.clone();
            state.loading = Some(t("native.blueprint.saving"));
            return api::save(parts, name).map(|r| wrap(Message::Saved(r)));
        }
        Message::ImportQb => {
            let title = t("native.blueprint.import_qb");
            return blocking("bp-pick", move || {
                let d = btt_core::Dialog::new(&title).filter("Qubicle", &["qb"]);
                crate::host::file_dialog(d).pick_files().unwrap_or_default()
            })
            .map(|r| wrap(Message::QbPicked(r)));
        }
        Message::QbPicked(Ok(paths)) if !paths.is_empty() => return state.import_qb(paths),
        Message::QbPicked(Ok(_)) => {}
        Message::QbPicked(Err(e)) => state.status = Some(e),
        Message::Imported(stem, r) => match r {
            Ok(reply) => {
                let note = qb_note(&reply.summary);
                let up = Upload { name: format!("{stem}.blueprint"), bytes: reply.body };
                if state.project {
                    return join(vec![up], true);
                }
                return blocking("bp-open", move || load_blueprint(up)).map(move |r| wrap(Message::Opened(r.and_then(|x| x).map(|mut l| {
                    l.note = Some(note.clone());
                    Take::new(l)
                }))));
            }
            Err(e) => state.status = Some(e),
        },
        Message::ExportQb => {
            if state.docs.is_empty() {
                return Task::none();
            }
            state.status = Some(t("native.blueprint.exporting_qb"));
            let parts = state.form();
            return blocking("bp-export", move || -> R<(api::Reply, Option<String>)> {
                let r = api::export_qb_now(&parts)?;
                let name = r.name.clone().unwrap_or_else(|| "model_qb.zip".into());
                let path = write_bytes(&name, &r.body)?;
                Ok((r, path))
            })
            .map(|r| wrap(Message::Exported(r.and_then(|x| x))));
        }
        Message::Exported(r) => match r {
            Ok((_, None)) => state.status = None,
            Ok((reply, Some(_))) => {
                state.status = Some(if reply.notes.is_empty() { t("native.blueprint.exported_qb") } else { tf("native.blueprint.exported_qb_notes", &[("notes", &reply.notes.join(" "))]) });
            }
            Err(e) => state.status = Some(e),
        },
        Message::CheckKind(k) => {
            state.check.kind = k;
            state.check.stale = state.check.report.is_some();
        }
        Message::RunCheck => {
            if state.docs.is_empty() || state.check.running {
                return Task::none();
            }
            state.check.running = true;
            state.status = Some(t("native.blueprint.checking"));
            let mut parts = state.form();
            let kind = if state.check.kind.is_empty() { "other".to_string() } else { state.check.kind.clone() };
            parts.insert(2, api::Part::Text("kind", kind));
            return api::check(parts).map(|r| wrap(Message::Checked(r)));
        }
        Message::Checked(r) => {
            state.check.running = false;
            match r {
                Ok(v) => {
                    state.check.report = Some(v);
                    state.check.stale = false;
                    state.check.shown.clear();
                    state.status = None;
                }
                Err(e) => state.status = Some(e),
            }
        }
        Message::Finding(k) => {
            if !state.check.shown.remove(&k) {
                state.check.shown.insert(k);
            }
        }
        Message::LightOpen(on) => state.light_open = on,
        Message::LightSet(which, v) => {
            let mut l = state.light.unwrap_or_else(LightCtl::defaults);
            match which {
                0 => l.intensity = v,
                1 => l.azimuth = v,
                _ => l.elevation = v,
            }
            state.light = Some(l);
            cx.set_pref(PREF_LIGHT, json!({"intensity": l.intensity, "azimuth": l.azimuth, "elevation": l.elevation}));
        }
        Message::LightReset => {
            state.light = None;
            cx.set_pref(PREF_LIGHT, Value::Null);
        }
        Message::Backdrop(b) => {
            state.backdrop = b;
            cx.set_pref(PREF_BG, json!({"mode": b.key(), "color": format!("#{:06x}", state.backdrop_rgb)}));
        }
        Message::BackdropHex(s) => {
            if let Some(rgb) = rgb_of(&s) {
                state.backdrop_rgb = rgb;
                cx.set_pref(PREF_BG, json!({"mode": state.backdrop.key(), "color": format!("#{rgb:06x}")}));
            }
            state.backdrop_hex = s;
        }
        Message::Snapshot => {
            let keep = (state.light_open, state.hover.take());
            state.light_open = false;
            state.refresh();
            let shot = state.scene.clone();
            (state.light_open, state.hover) = keep;
            state.refresh();
            let Some(shot) = shot else { return Task::none() };
            let clear = state.backdrop == Backdrop::None;
            let (w, h) = ((state.size.width * state.ui_scale.max(1.0)).round().max(16.0) as u32, (state.size.height * state.ui_scale.max(1.0)).round().max(16.0) as u32);
            let name = format!("{}.png", slug(&state.model_title()));
            return blocking("bp-snapshot", move || -> R<Option<String>> {
                let p = soft::render_on(&shot, w, h, clear);
                let img = image::RgbaImage::from_raw(p.width, p.height, p.rgba).ok_or("The picture couldn't be made.")?;
                let mut png = Vec::new();
                img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
                write_bytes(&name, &png)
            })
            .map(|r| wrap(Message::Wrote(r.and_then(|x| x))));
        }
        Message::Wrote(r) => match r {
            Ok(Some(p)) => cx.toast(tf("native.blueprint.saved", &[("path", &p)])),
            Ok(None) => {}
            Err(e) => cx.toast_problem(e),
        },
        Message::SaveSwatch => {
            let c = state.paint.rgb;
            if state.swatches.contains(&c) {
                state.status = Some(tf("native.blueprint.swatch_dupe", &[("hex", &format!("#{c:06X}"))]));
                return Task::none();
            }
            state.swatches.push(c);
            if state.swatches.len() > MAX_SWATCHES {
                state.swatches.remove(0);
            }
            cx.set_pref(PREF_SWATCHES, json!(state.swatches.iter().map(|c| format!("#{c:06x}")).collect::<Vec<_>>()));
        }
        Message::RemoveSwatch(c) => {
            state.swatches.retain(|x| *x != c);
            cx.set_pref(PREF_SWATCHES, json!(state.swatches.iter().map(|c| format!("#{c:06x}")).collect::<Vec<_>>()));
        }
        Message::ApplyRow(k) => {
            let (colour, material) = state.change.parts(state.paint);
            let mask = state.mask.clone();
            let Some(d) = state.docs.get_mut(state.active) else { return Task::none() };
            let summary = d.summary();
            let Some(row) = summary.materials.get(k) else { return Task::none() };
            let (t0, w0) = (d.t[row.row], d.w[row.row]);
            let mut batch = Vec::new();
            let mut masked = 0;
            for i in 0..d.vox.len() {
                if !d.vox.live[i] || d.t[i] != t0 || d.w[i] != w0 {
                    continue;
                }
                if !mask.allowed(i) {
                    masked += 1;
                    continue;
                }
                d.apply(i, colour, material, &mut batch);
            }
            state.commit(batch);
            state.status = (masked > 0).then(|| tn("native.blueprint.left_alone", masked, &[]));
        }
        Message::Nav(n) => {
            state.nav = n;
            cx.set_pref(PREF_NAV, json!(n.key()));
        }
        Message::Controls(on) => state.controls = on,
        Message::Close => {
            let keep = (state.brdf.clone(), state.brdf_asked, state.software, state.ui_scale, state.auto_opened);
            *state = State::default();
            (state.brdf, state.brdf_asked, state.software, state.ui_scale, state.auto_opened) = keep;
            state.load_prefs(cx);
            return Task::none();
        }
    }
    state.after()
}

impl State {
    /// `anchorParts` and `stackParts`: the anchor (in a model, the part being edited) and the other layers.
    fn form(&self) -> Vec<api::Part> {
        let a = if self.project { self.active } else { self.anchor };
        let d = &self.docs[a];
        let mut parts = vec![api::Part::File("file", d.upload.clone()), api::Part::Text("edits", Value::Array(d.edit_list()).to_string())];
        if self.stacked() {
            for (i, o) in self.docs.iter().enumerate() {
                if i != self.anchor {
                    parts.push(api::Part::File("layers", o.upload.clone()));
                }
            }
            parts.push(api::Part::Text("stack", stack::spec(&self.docs, self.anchor).to_string()));
            parts.push(api::Part::Text("anchor_at", self.anchor.to_string()));
        }
        parts
    }

    fn model_title(&self) -> String {
        self.docs.first().map(|d| d.name.clone()).unwrap_or_default()
    }

    fn import_qb(&mut self, paths: Vec<PathBuf>) -> Task<Page> {
        let is_qb = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("qb"));
        if paths.iter().any(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("qbcl"))) && !paths.iter().any(is_qb) {
            self.status = Some(t("native.blueprint.qbcl"));
            return Task::none();
        }
        let picked: Vec<PathBuf> = paths.into_iter().filter(is_qb).collect();
        if picked.is_empty() {
            self.status = Some(t("native.blueprint.qb_pick"));
            return Task::none();
        }
        if picked.len() > 4 {
            self.status = Some(t("native.blueprint.qb_too_many"));
            return Task::none();
        }
        let ups: R<Vec<Upload>> = picked.into_iter().map(api::read_file).collect();
        let ups = match ups {
            Ok(u) => u,
            Err(e) => {
                self.status = Some(e);
                return Task::none();
            }
        };
        let map = |n: &str| {
            let l = n.to_lowercase();
            ["_a.qb", "_s.qb", "_t.qb"].iter().any(|s| l.ends_with(s))
        };
        let base = ups.iter().find(|u| !map(&u.name)).unwrap_or(&ups[0]);
        let stem = base.name.get(..base.name.len().saturating_sub(3)).unwrap_or(&base.name).to_string();
        self.status = Some(tn("native.blueprint.compiling_qb", ups.len() as i64, &[]));
        let parts: Vec<api::Part> = ups.into_iter().map(|u| api::Part::File("files", u)).collect();
        api::import_qb(parts).map(move |r| wrap(Message::Imported(stem.clone(), r)))
    }

    fn load_prefs(&mut self, cx: &Cx) {
        if self.prefs {
            return;
        }
        self.prefs = true;
        let p = |k: &str| cx.shared.settings.pref(k).cloned();
        if let Some(n) = p(PREF_NAV).and_then(|v| v.as_str().map(Nav::from_key)) {
            self.nav = n;
        }
        if let Some(v) = p(PREF_LIGHT).filter(|v| v.is_object()) {
            let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|x| x as f32);
            if let (Some(intensity), Some(azimuth), Some(elevation)) = (f("intensity"), f("azimuth"), f("elevation")) {
                self.light = Some(LightCtl { intensity: intensity.clamp(0.0, 100.0), azimuth: azimuth.clamp(0.0, 360.0), elevation: elevation.clamp(-90.0, 90.0) });
            }
        }
        self.backdrop_rgb = DEFAULT_BACKDROP;
        if let Some(v) = p(PREF_BG) {
            if let Some(c) = v.get("color").and_then(Value::as_str).and_then(rgb_of) {
                self.backdrop_rgb = c;
            }
            self.backdrop = Backdrop::ALL.into_iter().find(|b| v.get("mode").and_then(Value::as_str) == Some(b.key())).unwrap_or_default();
        }
        self.backdrop_hex = format!("#{:06x}", self.backdrop_rgb);
        self.swatches = p(PREF_SWATCHES).and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|c| c.as_str().and_then(rgb_of)).take(MAX_SWATCHES).collect();
    }
}

fn save(state: &mut State) -> Task<Page> {
    if state.docs.is_empty() || state.loading.is_some() {
        return Task::none();
    }
    state.loading = Some(t("native.blueprint.saving"));
    if !state.project {
        let name = state.docs[state.anchor].upload.name.clone();
        return api::save(state.form(), name).map(|r| wrap(Message::Saved(r)));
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
        if archive.is_none() || d.path.is_empty() || d.replaced {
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
        if h.on_plane {
            return self.in_grid(h.cell).then(|| tf("native.blueprint.hover_empty", &[("x", &h.cell[0].to_string()), ("y", &h.cell[1].to_string()), ("z", &h.cell[2].to_string())]));
        }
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
    /// the Save button does, reopen the result and find the paint. Needs
    /// `BTT_TROVE_BLUEPRINTS` set to an extracted blueprints folder.
    #[test]
    #[ignore]
    fn model_edits_survive_a_save() {
        let Some(dir) = std::env::var_os("BTT_TROVE_BLUEPRINTS") else { return };
        let Ok(list) = std::fs::read_dir(dir) else { return };
        let mut ups: Vec<Upload> = list.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().starts_with("c_c_raptor_baby_")).filter_map(|e| api::read_file(e.path()).ok()).collect();
        ups.sort_by(|a, b| a.name.cmp(&b.name));
        if ups.is_empty() {
            return;
        }
        if std::env::var_os("BTT_DATA_DIR").is_none() {
            std::env::set_var("BTT_DATA_DIR", std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/native-tests/blueprint"));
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

    #[test]
    fn a_turned_part_posts_its_own_bytes() {
        let mut docs = vec![select::tests::plate(), select::tests::plate()];
        for (i, d) in docs.iter_mut().enumerate() {
            d.path = format!("blueprints/p{i}.blueprint");
        }
        docs[1].replaced = true;
        let archive = Some(Upload { name: "m.tmod".into(), bytes: Arc::new(vec![1]) });
        let state = State { docs, project: true, archive, ..Default::default() };
        let (_, files, edits, _) = model_save_request(&state);
        assert_eq!(files.iter().map(|f| f.1.as_str()).collect::<Vec<_>>(), vec!["blueprints/p1.blueprint"]);
        assert!(edits.as_object().unwrap().is_empty());
    }

    #[test]
    fn snapshot_names_follow_the_web() {
        assert_eq!(slug("c_c_Raptor.blueprint"), "c-c-raptor-blueprint");
        assert_eq!(slug("  !! "), "model");
        assert_eq!(slug(&"a".repeat(80)).len(), 60);
        assert_eq!(rgb_of("#12aB34"), Some(0x12ab34));
        assert_eq!(rgb_of("12345"), None);
    }

    #[test]
    fn the_stack_form_posts_the_anchor_and_the_rest() {
        let mut state = State { docs: vec![select::tests::plate(), select::tests::plate(), select::tests::plate()], anchor: 1, ..Default::default() };
        state.docs[0].mode = "corner".into();
        let parts = state.form();
        let names: Vec<&str> = parts.iter().map(|p| match p {
            api::Part::Text(k, _) | api::Part::File(k, _) => *k,
        }).collect();
        assert_eq!(names, vec!["file", "edits", "layers", "layers", "stack", "anchor_at"]);
        let api::Part::Text(_, spec) = &parts[4] else { panic!() };
        assert_eq!(serde_json::from_str::<Value>(spec).unwrap().as_array().unwrap().len(), 2);
        let api::Part::Text(_, at) = &parts[5] else { panic!() };
        assert_eq!(at, "1");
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
