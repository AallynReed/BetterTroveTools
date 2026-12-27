//! One open blueprint as editor.js keeps it: the inspect payload's arrays, the pristine
//! copy the save diff is taken against, live flags, and its own undo history. A model is a
//! list of these plus the rig that places them.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use btt_core::blueprint::kinds;
use serde_json::{json, Value};

use super::api::Upload;
use super::camera::{mul, scaling, translation, Aabb, Mat4, V3, IDENTITY};
use super::mesh::{self, Occupancy, PartMesh, Voxels};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Finish {
    pub w: u8,
    pub label: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Material {
    pub t: u16,
    pub label: String,
    pub class: String,
    pub options: Vec<Finish>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Stats {
    pub voxels: i64,
    pub locked: i64,
    pub procedural: i64,
    pub placeholders: i64,
    pub entities: i64,
}

/// One line of "Materials used": a row to read the label from, how many, up to three colours.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialRow {
    pub row: usize,
    pub count: usize,
    pub colours: Vec<u32>,
    pub distinct: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rec {
    pub row: usize,
    pub rgb: u32,
    pub t: u16,
    pub w: u8,
    pub live: bool,
    pub added: bool,
    look: [u8; 3],
}

static DOC_IDS: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paint {
    pub rgb: u32,
    pub t: u16,
    pub w: u8,
}

#[derive(Debug)]
pub struct Doc {
    pub id: u64,
    pub name: String,
    /// Where the part lives in its mod; empty for a lone blueprint.
    pub path: String,
    pub ap: Option<String>,
    pub upload: Upload,
    pub size: [i32; 3],
    pub attachment: Option<[i32; 3]>,
    pub origin: [i32; 3],
    pub vox: Voxels,
    pub t: Vec<u16>,
    pub w: Vec<u8>,
    pub edit: Vec<bool>,
    pub paint: Vec<bool>,
    base_rgb: Vec<u32>,
    base_t: Vec<u16>,
    base_w: Vec<u8>,
    base_look: Vec<[u8; 3]>,
    /// Row to index in the file, or -1 for a voxel the user placed.
    orig: Vec<i64>,
    pub materials: Vec<(u16, u8, String)>,
    pub palette: Arc<Vec<Material>>,
    pub stats: Stats,
    pub occ: Occupancy,
    pub bounds: Aabb,
    pub mesh: Option<Arc<PartMesh>>,
    /// Bumped by every edit; the mesh is current when `meshed == revision`.
    pub revision: u64,
    pub meshed: u64,
    pub history: Vec<Vec<Rec>>,
    pub redo: Vec<Vec<Rec>>,
    pub visible: bool,
    pub mov: [i32; 3],
    pub row: V3,
    /// The slice the current mesh was built with.
    pub meshed_slice: Option<(usize, i32)>,
    pub version: i64,
    /// `(op, label)` from the payload, as `/transform` names them.
    pub transforms: Vec<(String, String)>,
    pub align_modes: Vec<(String, String)>,
    pub creation_types: Vec<String>,
    /// Its bytes are no longer the archive's copy, so a model save posts them.
    pub replaced: bool,
    pub added: bool,
    pub locked: bool,
    /// Layer stack: how it lines up with the anchor, and the nudge on top.
    pub mode: String,
    pub offset: [i32; 3],
    /// Every row by its cell, erased ones too, so an add can revive a row.
    cells: HashMap<[i32; 3], usize>,
    summary: std::sync::Mutex<Option<(u64, Arc<Summary>)>>,
}

/// What the panels show about a part, worked out once per revision rather than every frame.
#[derive(Debug)]
pub struct Summary {
    pub edits: usize,
    pub live: usize,
    pub colours: Vec<u32>,
    pub materials: Vec<MaterialRow>,
}

fn ints(v: &Value, key: &str) -> Vec<i64> {
    v.get(key).and_then(Value::as_array).map(|a| a.iter().map(|x| x.as_i64().unwrap_or(0)).collect()).unwrap_or_default()
}

fn triple(v: &Value, key: &str) -> Option<[i32; 3]> {
    let a = ints(v, key);
    (a.len() == 3).then(|| [a[0] as i32, a[1] as i32, a[2] as i32])
}

fn palette_of(v: &Value) -> Vec<Material> {
    let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    v.get("palette")
        .and_then(|p| p.get("types"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| Material {
            t: p.get("type").and_then(Value::as_u64).unwrap_or(0) as u16,
            label: s(p, "label"),
            class: s(p, "class"),
            options: p.get("options").and_then(Value::as_array).into_iter().flatten().map(|o| Finish { w: o.get("w").and_then(Value::as_u64).unwrap_or(0) as u8, label: s(o, "label") }).collect(),
        })
        .collect()
}

/// The kind, level and finish that the game draws a voxel with its own colour in.
pub fn look_of(rgb: u32, t: u16, w: u8) -> [u8; 3] {
    let (_, _, _, kind, level, spec) = kinds::look((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, w, t);
    [kind, level, spec]
}

impl Doc {
    /// From an inspect payload, off the UI thread.
    pub fn from_payload(upload: Upload, p: &Value, path: String, ap: Option<String>) -> Doc {
        let x: Vec<i32> = ints(p, "x").into_iter().map(|v| v as i32).collect();
        let n = x.len();
        let narrow = |k: &str| -> Vec<u8> { ints(p, k).into_iter().map(|v| v.clamp(0, 255) as u8).collect() };
        let rgb: Vec<u32> = ints(p, "rgb").into_iter().map(|v| v as u32).collect();
        let t: Vec<u16> = ints(p, "type").into_iter().map(|v| v as u16).collect();
        let w = narrow("w");
        let flags = |k: &str| -> Vec<bool> { ints(p, k).into_iter().map(|v| v != 0).collect() };
        let vox = Voxels { x, y: ints(p, "y").into_iter().map(|v| v as i32).collect(), z: ints(p, "z").into_iter().map(|v| v as i32).collect(), rgb: rgb.clone(), kind: narrow("kind"), level: narrow("level"), spec: narrow("spec"), live: vec![true; n] };
        let stats_v = p.get("stats").cloned().unwrap_or(Value::Null);
        let stat = |k: &str| stats_v.get(k).and_then(Value::as_i64).unwrap_or(0);
        let materials = p
            .get("materials")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|m| (m.get("type").and_then(Value::as_u64).unwrap_or(0) as u16, m.get("w").and_then(Value::as_u64).unwrap_or(0) as u8, m.get("label").and_then(Value::as_str).unwrap_or("").to_string()))
            .collect();
        let occ = Occupancy::build(&vox);
        let pairs = |k: &str, a: &str, b: &str| -> Vec<(String, String)> {
            let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
            p.get(k).and_then(Value::as_array).into_iter().flatten().map(|o| (s(o, a), s(o, b))).collect()
        };
        let transforms = pairs("transforms", "op", "label");
        let align_modes = pairs("align_modes", "mode", "label");
        let creation_types = p.get("creation_types").and_then(Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(String::from)).collect();
        let mut cells = HashMap::with_capacity(n);
        let mut bounds = Aabb::default();
        for i in 0..n {
            cells.insert([vox.x[i], vox.y[i], vox.z[i]], i);
            bounds.add([vox.x[i] as f32 - 0.5, vox.y[i] as f32 - 0.5, vox.z[i] as f32 - 0.5]);
            bounds.add([vox.x[i] as f32 + 0.5, vox.y[i] as f32 + 0.5, vox.z[i] as f32 + 0.5]);
        }
        Doc {
            id: DOC_IDS.fetch_add(1, Ordering::Relaxed),
            name: p.get("name").and_then(Value::as_str).unwrap_or(&upload.name).to_string(),
            path,
            ap,
            upload,
            size: triple(p, "size").unwrap_or([0; 3]),
            attachment: triple(p, "attachment"),
            origin: triple(p, "origin").unwrap_or([0; 3]),
            base_rgb: rgb,
            base_t: t.clone(),
            base_w: w.clone(),
            base_look: (0..n).map(|i| [vox.kind[i], vox.level[i], vox.spec[i]]).collect(),
            t,
            w,
            edit: flags("edit"),
            paint: flags("paint"),
            orig: (0..n as i64).collect(),
            materials,
            palette: Arc::new(palette_of(p)),
            stats: Stats { voxels: stat("voxels"), locked: stat("locked"), procedural: stat("procedural"), placeholders: stat("placeholders"), entities: stat("entities") },
            occ,
            bounds,
            mesh: None,
            revision: 1,
            meshed: 0,
            history: Vec::new(),
            redo: Vec::new(),
            vox,
            visible: true,
            mov: [0; 3],
            summary: Default::default(),
            row: [0.0; 3],
            meshed_slice: None,
            version: p.get("version").and_then(Value::as_i64).unwrap_or(0),
            transforms,
            align_modes,
            creation_types,
            replaced: false,
            added: false,
            locked: false,
            mode: "attachment".into(),
            offset: [0; 3],
            cells,
        }
    }

    /// The voxels with everything outside the slice switched off, for the mesher.
    pub fn sliced(&self, slice: Option<(usize, i32)>) -> Voxels {
        let mut v = self.vox.clone();
        if let Some((axis, at)) = slice {
            let coord = [&v.x, &v.y, &v.z][axis].clone();
            for (live, c) in v.live.iter_mut().zip(coord) {
                *live = *live && c == at;
            }
        }
        v
    }

    /// Meshes the current voxels; safe on a worker.
    pub fn remesh(vox: &Voxels) -> Arc<PartMesh> {
        Arc::new(mesh::build(vox, true).0)
    }

    pub fn live_count(&self) -> usize {
        self.vox.live.iter().filter(|l| **l).count()
    }

    pub fn row_at(&self, c: [i32; 3]) -> Option<usize> {
        self.occ.get(c)
    }

    /// `label(i)`: the palette's name for the material, with its finish.
    pub fn label(&self, i: usize) -> String {
        let (t, w) = (self.t[i], self.w[i]);
        match self.palette.iter().find(|p| p.t == t) {
            Some(p) => match p.options.iter().find(|o| o.w == w) {
                Some(o) => format!("{} \u{b7} {}", p.label, o.label),
                None => p.label.clone(),
            },
            None => self.materials.iter().find(|m| m.0 == t && m.1 == w).map(|m| m.2.clone()).unwrap_or_else(|| crate::i18n::tf("native.blueprint.unknown_type", &[("type", &t.to_string())])),
        }
    }

    fn look(&self, i: usize) -> [u8; 3] {
        [self.vox.kind[i], self.vox.level[i], self.vox.spec[i]]
    }

    fn set_look(&mut self, i: usize, look: [u8; 3]) {
        [self.vox.kind[i], self.vox.level[i], self.vox.spec[i]] = look;
    }

    /// After a change, which only voxels that show their own colour can have.
    fn reshade(&mut self, i: usize) {
        self.set_look(i, look_of(self.vox.rgb[i], self.t[i], self.w[i]));
    }

    fn rec(&self, i: usize) -> Rec {
        Rec { row: i, rgb: self.vox.rgb[i], t: self.t[i], w: self.w[i], live: self.vox.live[i], added: false, look: self.look(i) }
    }

    /// Paints what this voxel allows: its colour unless the game tints it, its material
    /// unless the palette doesn't know it. False when it took neither.
    pub fn apply(&mut self, i: usize, rgb: Option<u32>, material: Option<(u16, u8)>, batch: &mut Vec<Rec>) -> bool {
        let colour = rgb.filter(|_| self.paint[i]);
        let mat = material.filter(|_| self.edit[i]);
        if colour.is_none() && mat.is_none() {
            return false;
        }
        if colour.is_none_or(|c| c == self.vox.rgb[i]) && mat.is_none_or(|(t, w)| t == self.t[i] && w == self.w[i]) {
            return true;
        }
        batch.push(self.rec(i));
        if let Some(c) = colour {
            self.vox.rgb[i] = c;
        }
        if let Some((t, w)) = mat {
            self.t[i] = t;
            self.w[i] = w;
        }
        self.reshade(i);
        true
    }

    pub fn erase(&mut self, i: usize, batch: &mut Vec<Rec>) -> bool {
        if !self.vox.live[i] {
            return false;
        }
        batch.push(self.rec(i));
        self.vox.live[i] = false;
        self.occ.set(self.cell(i), None);
        true
    }

    pub fn cell(&self, i: usize) -> [i32; 3] {
        [self.vox.x[i], self.vox.y[i], self.vox.z[i]]
    }

    /// A new voxel, or an erased row at that cell brought back: two rows on one cell would save twice.
    pub fn add(&mut self, c: [i32; 3], p: Paint, batch: &mut Vec<Rec>) -> usize {
        if let Some(&i) = self.cells.get(&c) {
            batch.push(self.rec(i));
            self.vox.live[i] = true;
            self.vox.rgb[i] = p.rgb;
            self.t[i] = p.t;
            self.w[i] = p.w;
            self.reshade(i);
            self.occ.set(c, Some(i));
            return i;
        }
        let i = self.vox.len();
        self.vox.x.push(c[0]);
        self.vox.y.push(c[1]);
        self.vox.z.push(c[2]);
        self.vox.rgb.push(p.rgb);
        self.vox.kind.push(0);
        self.vox.level.push(255);
        self.vox.spec.push(0);
        self.vox.live.push(true);
        self.t.push(p.t);
        self.w.push(p.w);
        self.edit.push(true);
        self.paint.push(true);
        self.orig.push(-1);
        self.cells.insert(c, i);
        self.reshade(i);
        self.occ.set(c, Some(i));
        self.bounds.add([c[0] as f32 - 0.5, c[1] as f32 - 0.5, c[2] as f32 - 0.5]);
        self.bounds.add([c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5]);
        batch.push(Rec { row: i, rgb: 0, t: 0, w: 0, live: false, added: true, look: [0; 3] });
        i
    }

    pub fn commit(&mut self, batch: Vec<Rec>) {
        if batch.is_empty() {
            return;
        }
        self.history.push(batch);
        self.redo.clear();
        self.revision += 1;
    }

    /// Adds a stroke's records to the last entry instead of starting a new one.
    pub fn extend_last(&mut self, batch: Vec<Rec>) {
        if batch.is_empty() {
            return;
        }
        match self.history.last_mut() {
            Some(last) => last.extend(batch),
            None => self.history.push(batch),
        }
        self.redo.clear();
        self.revision += 1;
    }

    fn snapshot(&self, batch: &[Rec]) -> Vec<Rec> {
        batch.iter().map(|r| Rec { added: false, ..self.rec(r.row) }).collect()
    }

    /// Backwards, so a row a stroke touched twice ends on the state before the stroke.
    fn apply_batch(&mut self, batch: &[Rec]) {
        for r in batch.iter().rev() {
            let i = r.row;
            if r.added {
                self.vox.live[i] = false;
            } else {
                self.vox.rgb[i] = r.rgb;
                self.t[i] = r.t;
                self.w[i] = r.w;
                self.vox.live[i] = r.live;
                self.set_look(i, r.look);
            }
            let c = self.cell(i);
            if self.vox.live[i] {
                self.occ.set(c, Some(i));
            } else if self.occ.get(c) == Some(i) {
                self.occ.set(c, None);
            }
        }
        self.revision += 1;
    }

    pub fn undo(&mut self) -> bool {
        let Some(batch) = self.history.pop() else { return false };
        let snap = self.snapshot(&batch);
        self.redo.push(snap);
        self.apply_batch(&batch);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(batch) = self.redo.pop() else { return false };
        let snap = self.snapshot(&batch);
        self.history.push(snap);
        self.apply_batch(&batch);
        true
    }

    pub fn revert(&mut self) {
        for i in 0..self.vox.len() {
            let o = self.orig[i];
            let c = self.cell(i);
            if o < 0 {
                self.vox.live[i] = false;
                if self.occ.get(c) == Some(i) {
                    self.occ.set(c, None);
                }
                continue;
            }
            let o = o as usize;
            self.vox.rgb[i] = self.base_rgb[o];
            self.t[i] = self.base_t[o];
            self.w[i] = self.base_w[o];
            self.vox.live[i] = true;
            self.set_look(i, self.base_look[o]);
            self.occ.set(c, Some(i));
        }
        self.history.clear();
        self.redo.clear();
        self.revision += 1;
    }

    /// The save payload, derived rather than journalled: every row against the file it came from.
    pub fn edit_list(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for i in 0..self.vox.len() {
            let o = self.orig[i];
            if o < 0 {
                if self.vox.live[i] {
                    out.push(json!({"add": self.cell(i), "type": self.t[i], "w": self.w[i], "rgb": self.vox.rgb[i]}));
                }
                continue;
            }
            if !self.vox.live[i] {
                out.push(json!({"i": o, "del": true}));
                continue;
            }
            let o = o as usize;
            let mut e = serde_json::Map::new();
            if self.t[i] != self.base_t[o] || self.w[i] != self.base_w[o] {
                e.insert("type".into(), json!(self.t[i]));
                e.insert("w".into(), json!(self.w[i]));
            }
            if self.vox.rgb[i] != self.base_rgb[o] {
                e.insert("rgb".into(), json!(self.vox.rgb[i]));
            }
            if !e.is_empty() {
                e.insert("i".into(), json!(o));
                out.push(Value::Object(e));
            }
        }
        out
    }

    pub fn dirty(&self) -> bool {
        self.summary().edits > 0
    }

    pub fn summary(&self) -> Arc<Summary> {
        let mut memo = self.summary.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((rev, s)) = memo.as_ref() {
            if *rev == self.revision {
                return s.clone();
            }
        }
        let s = Arc::new(Summary { edits: self.edit_list().len(), live: self.live_count(), colours: self.colours(16), materials: self.material_rows() });
        *memo = Some((self.revision, s.clone()));
        s
    }

    /// Every distinct (type, w) still in the model, largest first, with up to three of its colours.
    pub fn material_rows(&self) -> Vec<MaterialRow> {
        let mut rows: Vec<MaterialRow> = Vec::new();
        let mut at: HashMap<(u16, u8), usize> = HashMap::new();
        let mut colours: Vec<std::collections::HashSet<u32>> = Vec::new();
        for i in (0..self.vox.len()).filter(|&i| self.vox.live[i]) {
            let c = self.vox.rgb[i];
            let j = *at.entry((self.t[i], self.w[i])).or_insert_with(|| {
                rows.push(MaterialRow { row: i, count: 0, colours: Vec::new(), distinct: 0 });
                colours.push(Default::default());
                rows.len() - 1
            });
            rows[j].count += 1;
            if colours[j].insert(c) {
                rows[j].distinct += 1;
                if rows[j].colours.len() < 3 {
                    rows[j].colours.push(c);
                }
            }
        }
        rows.sort_by(|a, b| b.count.cmp(&a.count));
        rows
    }

    /// The colours in the model, most used first.
    pub fn colours(&self, max: usize) -> Vec<u32> {
        let mut count: HashMap<u32, usize> = HashMap::new();
        for i in (0..self.vox.len()).filter(|&i| self.vox.live[i]) {
            *count.entry(self.vox.rgb[i]).or_default() += 1;
        }
        let mut v: Vec<(u32, usize)> = count.into_iter().collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v.into_iter().take(max).map(|c| c.0).collect()
    }
}

// --- placing a model's parts on its rig ----------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rig {
    pub name: String,
    pub voxel_scale: f32,
    pub rest: HashMap<String, Mat4>,
    pub scales: HashMap<String, f32>,
    pub animations: Vec<String>,
}

impl Rig {
    pub fn from_value(v: &Value) -> Option<Rig> {
        let name = v.get("name")?.as_str()?.to_string();
        let rest = v
            .get("rest")
            .and_then(Value::as_object)
            .map(|o| {
                o.iter()
                    .filter_map(|(k, m)| {
                        let a: Vec<f32> = m.as_array()?.iter().map(|x| x.as_f64().unwrap_or(0.0) as f32).collect();
                        (a.len() == 16).then(|| (k.clone(), a.try_into().unwrap()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let scales = v.get("scales").and_then(Value::as_object).map(|o| o.iter().map(|(k, s)| (k.clone(), s.as_f64().unwrap_or(1.0) as f32)).collect()).unwrap_or_default();
        let animations = v.get("animations").and_then(Value::as_array).map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect()).unwrap_or_default();
        Some(Rig { name, voxel_scale: v.get("voxel_scale").and_then(Value::as_f64).unwrap_or(1.0) as f32, rest, scales, animations })
    }
}

pub fn placed_on(rig: Option<&Rig>, d: &Doc) -> bool {
    matches!((rig, &d.ap), (Some(r), Some(ap)) if r.rest.contains_key(ap))
}

/// The frame change: the part's origin plus how far it was slid along its bone.
pub fn frame_of(d: &Doc) -> Mat4 {
    translation((d.origin[0] + d.mov[0]) as f32, (d.origin[1] + d.mov[1]) as f32, (d.origin[2] + d.mov[2]) as f32)
}

pub fn part_scale(rig: &Rig, ap: &str) -> f32 {
    rig.voxel_scale * rig.scales.get(ap).copied().unwrap_or(1.0)
}

pub fn place_matrix(rig: Option<&Rig>, d: &Doc) -> Mat4 {
    let vs = rig.map(|r| r.voxel_scale).unwrap_or(1.0);
    match (rig, &d.ap) {
        (Some(r), Some(ap)) if r.rest.contains_key(ap) => mul(&r.rest[ap], &scaling(part_scale(r, ap))),
        _ => mul(&translation(d.row[0], d.row[1], d.row[2]), &scaling(vs)),
    }
}

/// Where a part sits; a lone blueprint stays in its own grid.
pub fn matrix_for(project: bool, rig: Option<&Rig>, d: &Doc) -> Mat4 {
    if !project {
        return IDENTITY;
    }
    mul(&place_matrix(rig, d), &frame_of(d))
}

/// `layoutUnplaced`: parts with no bone go in a row beside the ones that have one.
pub fn layout_unplaced(rig: Option<&Rig>, docs: &mut [Doc]) {
    let vs = rig.map(|r| r.voxel_scale).unwrap_or(1.0);
    let mut placed_box = Aabb::default();
    for d in docs.iter().filter(|d| placed_on(rig, d)) {
        let m = matrix_for(true, rig, d);
        let s = d.size;
        let local = Aabb { min: [0.0; 3], max: [(s[0] - 1) as f32, (s[1] - 1) as f32, (s[2] - 1) as f32] };
        placed_box.union(&local.transformed(&m));
    }
    let placed = !placed_box.is_empty();
    let gap = if placed { (placed_box.max[0] - placed_box.min[0]) * 0.12 } else { 0.0 } + vs * 2.0;
    let mut x = if placed { placed_box.max[0] + gap } else { 0.0 };
    let y = if placed { placed_box.min[1] } else { 0.0 };
    let z = if placed { (placed_box.min[2] + placed_box.max[2]) / 2.0 } else { 0.0 };
    for d in docs.iter_mut() {
        if placed_on(rig, d) {
            d.row = [0.0; 3];
            continue;
        }
        let (s, o) = (d.size, d.origin);
        d.row = [x - o[0] as f32 * vs, y - o[1] as f32 * vs, z - (s[2] as f32 * vs) / 2.0 - o[2] as f32 * vs];
        x += s[0] as f32 * vs + gap;
    }
}

/// What a list of parts calls each one: the shared creature prefix dropped at an underscore.
pub fn part_prefix(names: &[String]) -> usize {
    if names.len() < 2 {
        return 0;
    }
    let stems: Vec<Vec<char>> = names.iter().map(|n| strip_ext(n).chars().collect()).collect();
    let first = &stems[0];
    let mut i = 0;
    while i < first.len() && stems.iter().all(|s| s.get(i) == Some(&first[i])) {
        i += 1;
    }
    let cut = first[..i].iter().rposition(|&c| c == '_').map(|p| p + 1).unwrap_or(0);
    if cut > 3 && stems.iter().all(|s| s.len() > cut) {
        cut
    } else {
        0
    }
}

pub fn strip_ext(name: &str) -> &str {
    if name.to_ascii_lowercase().ends_with(".blueprint") {
        &name[..name.len() - ".blueprint".len()]
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn payload() -> Value {
        json!({
            "name": "t.blueprint", "count": 3, "size": [3, 1, 1], "version": 5, "attachment": [1, 0, 0], "origin": [-1, 0, 0],
            "x": [0, 1, 2], "y": [0, 0, 0], "z": [0, 0, 0], "rgb": [0xff0000, 0x00ff00, 0x0000ff],
            "kind": [0, 0, 1], "level": [255, 255, 112], "spec": [0, 2, 0], "type": [21, 21, 18], "w": [0, 2, 3],
            "edit": [1, 1, 1], "paint": [1, 0, 1],
            "materials": [{"type": 21, "w": 0, "count": 1, "label": "Solid - Rough"}],
            "stats": {"voxels": 3, "locked": 0, "procedural": 0, "placeholders": 0, "entities": 0},
            "palette": {"types": [{"type": 21, "label": "Solid", "class": "solid", "options": [{"w": 0, "label": "Rough"}, {"w": 2, "label": "Metal"}]}]}
        })
    }

    fn doc() -> Doc {
        Doc::from_payload(Upload { name: "t.blueprint".into(), bytes: Arc::new(vec![]) }, &payload(), String::new(), None)
    }

    #[test]
    fn parses_labels_and_reshades() {
        let d = doc();
        assert_eq!(d.vox.len(), 3);
        assert_eq!(d.label(1), "Solid \u{b7} Metal");
        assert_eq!(d.row_at([2, 0, 0]), Some(2));
        assert_eq!(look_of(0, 18, 3), [1, 112, 0]);
        assert_eq!(look_of(0, 56, 9), [3, 48, 0]);
        assert_eq!(look_of(0, 21, 5), [0, 255, 5]);
    }

    #[test]
    fn a_liquid_keeps_its_height_when_brought_back() {
        let mut d = doc();
        d.set_look(0, [kinds::LIQUID, 128, 7]);
        d.t[0] = 67;
        let mut batch = Vec::new();
        d.erase(0, &mut batch);
        d.add(d.cell(0), Paint { rgb: 1, t: 21, w: 0 }, &mut batch);
        d.commit(batch);
        assert_eq!(d.look(0), [kinds::SOLID, 255, 0]);
        d.undo();
        assert_eq!((d.look(0), d.t[0], d.vox.live[0]), ([kinds::LIQUID, 128, 7], 67, true));
    }

    #[test]
    fn edits_round_trip_through_undo_and_the_edit_list() {
        let mut d = doc();
        let mut b = Vec::new();
        assert!(d.apply(0, Some(0x123456), Some((21, 2)), &mut b));
        // row 1 refuses colour but takes the material
        assert!(d.apply(1, Some(0x111111), Some((21, 0)), &mut b));
        assert!(d.erase(2, &mut b));
        let added = d.add([5, 0, 0], Paint { rgb: 7, t: 21, w: 1 }, &mut b);
        d.commit(b);
        assert_eq!(d.vox.rgb[1], 0x00ff00);
        assert_eq!(d.vox.spec[0], 2);
        assert_eq!(d.row_at([2, 0, 0]), None);
        let list = d.edit_list();
        assert_eq!(list, vec![json!({"i": 0, "type": 21, "w": 2, "rgb": 0x123456}), json!({"i": 1, "type": 21, "w": 0}), json!({"i": 2, "del": true}), json!({"add": [5, 0, 0], "type": 21, "w": 1, "rgb": 7})]);
        assert!(d.undo());
        assert!(d.edit_list().is_empty());
        assert!(!d.vox.live[added]);
        assert_eq!(d.row_at([2, 0, 0]), Some(2));
        assert!(d.redo());
        assert_eq!(d.edit_list().len(), 4);
        d.revert();
        assert!(d.edit_list().is_empty() && d.history.is_empty());
    }

    #[test]
    fn a_stroke_undoes_to_where_it_started() {
        let mut d = doc();
        let mut b = Vec::new();
        d.apply(0, Some(1), None, &mut b);
        d.commit(b);
        let mut b = Vec::new();
        d.apply(0, Some(2), None, &mut b);
        d.extend_last(b);
        assert_eq!(d.history.len(), 1);
        d.undo();
        assert_eq!(d.vox.rgb[0], 0xff0000);
    }

    #[test]
    fn prefixes_cut_at_an_underscore() {
        let names: Vec<String> = ["c_mt_raptor_body.blueprint", "c_mt_raptor_l_foot.blueprint"].iter().map(|s| s.to_string()).collect();
        assert_eq!(part_prefix(&names), "c_mt_raptor_".len());
        assert_eq!(part_prefix(&names[..1]), 0);
    }

    #[test]
    fn unplaced_parts_line_up_beside_the_placed_ones() {
        let rig = Rig { name: "r".into(), voxel_scale: 0.5, rest: HashMap::from([("head".to_string(), IDENTITY)]), ..Default::default() };
        let mut a = doc();
        a.ap = Some("head".into());
        let b = doc();
        let mut docs = vec![a, b];
        layout_unplaced(Some(&rig), &mut docs);
        // placed: x from (-1)*0.5 to (-1+2)*0.5, so 1 wide; gap 0.12 + 1
        assert!((docs[1].row[0] - (0.5 + 1.12 + 0.5)).abs() < 1e-5, "{:?}", docs[1].row);
        assert_eq!(docs[0].row, [0.0; 3]);
        let m = matrix_for(true, Some(&rig), &docs[0]);
        assert_eq!(super::super::camera::point(&m, [1.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    }
}
