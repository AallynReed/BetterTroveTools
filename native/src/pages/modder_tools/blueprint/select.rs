//! editor.js's selection mask, click scopes, slice and Box tool, kept apart from the UI.

use std::collections::HashSet;

use super::camera::{mul, project, Mat4};
use super::doc::{Doc, Paint, Rec};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Grab {
    Voxel,
    #[default]
    Connected,
    Colour,
    ColourConnected,
    Material,
}

impl Grab {
    pub const ALL: [Grab; 5] = [Grab::Voxel, Grab::Connected, Grab::Colour, Grab::ColourConnected, Grab::Material];
    pub fn key(self) -> &'static str {
        match self {
            Grab::Voxel => "voxel",
            Grab::Connected => "connected",
            Grab::Colour => "colour",
            Grab::ColourConnected => "colour_connected",
            Grab::Material => "material",
        }
    }
}

/// How far one paint or erase click spreads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Voxel,
    Colour,
    Material,
}

impl Scope {
    pub const ALL: [Scope; 3] = [Scope::Voxel, Scope::Colour, Scope::Material];
    pub fn key(self) -> &'static str {
        match self {
            Scope::Voxel => "voxel",
            Scope::Colour => "colour",
            Scope::Material => "material",
        }
    }
}

/// What a paint click applies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Change {
    #[default]
    Both,
    Colour,
    Material,
}

impl Change {
    pub const ALL: [Change; 3] = [Change::Both, Change::Colour, Change::Material];
    pub fn key(self) -> &'static str {
        match self {
            Change::Both => "both",
            Change::Colour => "colour",
            Change::Material => "material",
        }
    }
    pub fn parts(self, p: Paint) -> (Option<u32>, Option<(u16, u8)>) {
        let colour = matches!(self, Change::Both | Change::Colour).then_some(p.rgb);
        let material = matches!(self, Change::Both | Change::Material).then_some((p.t, p.w));
        (colour, material)
    }
}

const NEIGHBOURS: [[i32; 3]; 6] = [[1, 0, 0], [-1, 0, 0], [0, 1, 0], [0, -1, 0], [0, 0, 1], [0, 0, -1]];

fn live_rows(d: &Doc) -> impl Iterator<Item = usize> + '_ {
    (0..d.vox.len()).filter(|&i| d.vox.live[i])
}

/// Face-joined flood from `i` over live voxels that `same(j)` accepts.
fn flood(d: &Doc, i: usize, same: impl Fn(usize) -> bool) -> HashSet<usize> {
    let mut out = HashSet::from([i]);
    let mut queue = vec![i];
    while let Some(c) = queue.pop() {
        let p = d.cell(c);
        for n in NEIGHBOURS {
            let Some(j) = d.row_at([p[0] + n[0], p[1] + n[1], p[2] + n[2]]) else { continue };
            if out.contains(&j) || !same(j) {
                continue;
            }
            out.insert(j);
            queue.push(j);
        }
    }
    out
}

/// `grabFrom`: the rows a Select click on `i` gathers.
pub fn grab(d: &Doc, i: usize, g: Grab) -> HashSet<usize> {
    let rgb = d.vox.rgb[i];
    let (t, w) = (d.t[i], d.w[i]);
    match g {
        Grab::Voxel => HashSet::from([i]),
        Grab::Connected => flood(d, i, |_| true),
        Grab::ColourConnected => flood(d, i, |j| d.vox.rgb[j] == rgb),
        Grab::Colour => live_rows(d).filter(|&j| d.vox.rgb[j] == rgb).collect(),
        Grab::Material => live_rows(d).filter(|&j| d.t[j] == t && d.w[j] == w).collect(),
    }
}

/// `targetsFor`: the rows a paint or erase click on `i` acts on.
pub fn targets(d: &Doc, i: usize, s: Scope) -> Vec<usize> {
    let rgb = d.vox.rgb[i];
    let (t, w) = (d.t[i], d.w[i]);
    match s {
        Scope::Voxel => vec![i],
        Scope::Colour => live_rows(d).filter(|&j| d.vox.rgb[j] == rgb).collect(),
        Scope::Material => live_rows(d).filter(|&j| d.t[j] == t && d.w[j] == w).collect(),
    }
}

/// The selection: the rows the tools may touch, or with `out` the only ones they must leave.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mask {
    pub rows: HashSet<usize>,
    pub out: bool,
}

impl Mask {
    pub fn allowed(&self, i: usize) -> bool {
        self.rows.is_empty() || self.rows.contains(&i) != self.out
    }

    /// Drops erased rows; false when nothing is left.
    pub fn prune(&mut self, d: &Doc) -> bool {
        self.rows.retain(|&i| i < d.vox.len() && d.vox.live[i]);
        !self.rows.is_empty()
    }
}

/// Whether a mask leaves `i` alone.
pub fn allowed(mask: Option<&Mask>, i: usize) -> bool {
    mask.is_none_or(|m| m.allowed(i))
}

/// `shiftSelection`: moves (or with `copy` duplicates) rows by a whole voxel as one batch,
/// and returns where they now are.
pub fn shift(d: &mut Doc, rows: &HashSet<usize>, delta: [i32; 3], copy: bool, batch: &mut Vec<Rec>) -> HashSet<usize> {
    let mut list: Vec<usize> = rows.iter().copied().filter(|&i| d.vox.live[i]).collect();
    list.sort_unstable();
    let moved = |c: [i32; 3]| [c[0] + delta[0], c[1] + delta[1], c[2] + delta[2]];
    let landing: HashSet<[i32; 3]> = list.iter().map(|&i| moved(d.cell(i))).collect();
    let carried: Vec<([i32; 3], Paint)> = list.iter().map(|&i| (moved(d.cell(i)), Paint { rgb: d.vox.rgb[i], t: d.t[i], w: d.w[i] })).collect();
    if !copy {
        for &i in &list {
            if !landing.contains(&d.cell(i)) {
                d.erase(i, batch);
            }
        }
    }
    carried.into_iter().map(|(c, p)| d.add(c, p, batch)).collect()
}

/// The slice view: one layer of the part across `axis`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slice {
    pub on: bool,
    pub axis: usize,
    pub at: i32,
}

impl Default for Slice {
    fn default() -> Self {
        Slice { on: false, axis: 1, at: 0 }
    }
}

impl Slice {
    pub fn max(&self, size: [i32; 3]) -> i32 {
        (size[self.axis] - 1).max(0)
    }

    /// `setSlice`: turning it on or changing axis lands mid-model; `at` is then clamped.
    pub fn set(&mut self, size: [i32; 3], on: Option<bool>, axis: Option<usize>, at: Option<i32>) {
        let moved = axis.is_some_and(|a| a != self.axis);
        let turned_on = on == Some(true) && !self.on;
        if let Some(a) = axis {
            self.axis = a;
        }
        if let Some(o) = on {
            self.on = o;
        }
        if moved || turned_on {
            self.at = self.max(size) / 2;
        }
        if let Some(a) = at {
            self.at = a;
        }
        self.at = self.at.clamp(0, self.max(size));
    }

    pub fn key(&self) -> Option<(usize, i32)> {
        self.on.then_some((self.axis, self.at))
    }

    pub fn keeps(&self, c: [i32; 3]) -> bool {
        !self.on || c[self.axis] == self.at
    }
}

/// `rectPick`: every live voxel whose centre projects inside the screen rectangle, through
/// the model rather than only its visible shell.
pub fn rect(d: &Doc, model: &Mat4, view_proj: &Mat4, w: f32, h: f32, a: (f32, f32), b: (f32, f32), slice: &Slice) -> Vec<usize> {
    let (lx, hx) = (a.0.min(b.0), a.0.max(b.0));
    let (ly, hy) = (a.1.min(b.1), a.1.max(b.1));
    let m = mul(view_proj, model);
    live_rows(d)
        .filter(|&i| slice.keeps(d.cell(i)))
        .filter(|&i| {
            let c = d.cell(i);
            let (ndc, cw) = project(&m, [c[0] as f32, c[1] as f32, c[2] as f32]);
            if cw <= 0.0 || !(0.0..=1.0).contains(&ndc[2]) {
                return false;
            }
            let (sx, sy) = ((ndc[0] + 1.0) * 0.5 * w, (1.0 - ndc[1]) * 0.5 * h);
            sx >= lx && sx <= hx && sy >= ly && sy <= hy
        })
        .collect()
}

/// The Box tool's drag: the corners, the axis the rectangle is flat against, and where a
/// fill lands from it (one off the face, or in the slice).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoxDrag {
    pub from: Option<[i32; 3]>,
    pub to: Option<[i32; 3]>,
    pub plane: Option<usize>,
    pub lift: [i32; 3],
}

fn normal_axis(n: [i32; 3]) -> usize {
    if n[0] != 0 {
        0
    } else if n[1] != 0 {
        1
    } else {
        2
    }
}

impl BoxDrag {
    /// One hit of the drag; false when it was on another face and ignored.
    pub fn hit(&mut self, cell: [i32; 3], normal: [i32; 3], slice: &Slice) -> bool {
        if slice.on {
            self.plane = Some(slice.axis);
            self.lift = [0; 3];
        } else if self.plane.is_none() {
            self.plane = Some(normal_axis(normal));
            self.lift = normal;
        } else if self.plane != Some(normal_axis(normal)) || self.lift != normal {
            return false;
        }
        if self.from.is_none() {
            self.from = Some(cell);
        }
        self.to = Some(cell);
        true
    }

    /// `boxCells`: the rectangle on its plane, clamped to the grid.
    pub fn cells(&self, size: [i32; 3]) -> Vec<[i32; 3]> {
        let (Some(from), Some(to), Some(plane)) = (self.from, self.to, self.plane) else { return Vec::new() };
        let free: Vec<usize> = (0..3).filter(|&a| a != plane).collect();
        let (a0, a1) = (free[0], free[1]);
        let lo0 = from[a0].min(to[a0]).max(0);
        let hi0 = from[a0].max(to[a0]).min(size[a0] - 1);
        let lo1 = from[a1].min(to[a1]).max(0);
        let hi1 = from[a1].max(to[a1]).min(size[a1] - 1);
        let mut out = Vec::new();
        for p in lo0..=hi0 {
            for q in lo1..=hi1 {
                let mut c = from;
                c[a0] = p;
                c[a1] = q;
                out.push(c);
            }
        }
        out
    }

    /// Where the preview is drawn, and its outline scale.
    pub fn preview(&self, size: [i32; 3], fill: bool) -> (Vec<[i32; 3]>, f32) {
        let n = if fill { self.lift } else { [0; 3] };
        let cells = self.cells(size).into_iter().map(|c| [c[0] + n[0], c[1] + n[1], c[2] + n[2]]).collect();
        (cells, if fill && n != [0; 3] { 1.02 } else { 1.08 })
    }
}

/// `commitBox` as one batch: how many voxels changed and how many were skipped.
pub fn apply_box(d: &mut Doc, b: &BoxDrag, fill: bool, paint: Paint, mask: Option<&Mask>, batch: &mut Vec<Rec>) -> (usize, usize) {
    let (mut done, mut refused) = (0, 0);
    for c in b.cells(d.size) {
        if fill {
            let v = [c[0] + b.lift[0], c[1] + b.lift[1], c[2] + b.lift[2]];
            if v.iter().any(|&k| k < 0) {
                refused += 1;
                continue;
            }
            d.add(v, paint, batch);
            done += 1;
        } else if let Some(i) = d.row_at(c) {
            if !allowed(mask, i) {
                refused += 1;
            } else if d.erase(i, batch) {
                done += 1;
            }
        }
    }
    (done, refused)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::api::Upload;
    use super::*;
    use serde_json::json;
    use std::sync::Arc;

    /// A 3 by 1 by 2 plate: the bottom row red, red, blue; the top row one red over x = 0, and a loose green at x = 5.
    pub fn plate() -> Doc {
        let p = json!({
            "name": "p.blueprint", "size": [6, 2, 1], "version": 5,
            "x": [0, 1, 2, 0, 5], "y": [0, 0, 0, 1, 0], "z": [0, 0, 0, 0, 0],
            "rgb": [0xff0000, 0xff0000, 0x0000ff, 0xff0000, 0x00ff00],
            "kind": [0, 0, 0, 0, 0], "level": [255, 255, 255, 255, 255], "spec": [0, 0, 0, 0, 0],
            "type": [21, 21, 21, 21, 18], "w": [0, 0, 2, 0, 0],
            "edit": [1, 1, 1, 1, 1], "paint": [1, 1, 1, 1, 1],
            "palette": {"types": []}, "transforms": [{"op": "rotate_y", "label": "Rotate on Y"}],
        });
        Doc::from_payload(Upload { name: "p.blueprint".into(), bytes: Arc::new(vec![]) }, &p, String::new(), None)
    }

    fn set(v: &[usize]) -> HashSet<usize> {
        v.iter().copied().collect()
    }

    #[test]
    fn grabs_follow_joins_colours_and_materials() {
        let d = plate();
        assert_eq!(grab(&d, 0, Grab::Voxel), set(&[0]));
        assert_eq!(grab(&d, 0, Grab::Connected), set(&[0, 1, 2, 3]));
        assert_eq!(grab(&d, 0, Grab::ColourConnected), set(&[0, 1, 3]));
        assert_eq!(grab(&d, 2, Grab::Colour), set(&[2]));
        assert_eq!(grab(&d, 0, Grab::Material), set(&[0, 1, 3]));
        assert_eq!(targets(&d, 1, Scope::Colour), vec![0, 1, 3]);
        assert_eq!(d.transforms, vec![("rotate_y".to_string(), "Rotate on Y".to_string())]);
    }

    #[test]
    fn a_mask_and_its_inverse() {
        let mut m = Mask { rows: set(&[1, 2]), out: false };
        assert!(m.allowed(1) && !m.allowed(0));
        m.out = true;
        assert!(!m.allowed(1) && m.allowed(0));
        assert!(allowed(None, 7));
        let mut d = plate();
        let mut b = Vec::new();
        d.erase(1, &mut b);
        d.erase(2, &mut b);
        assert!(!m.prune(&d));
    }

    #[test]
    fn shifting_moves_or_copies_in_one_undo() {
        let mut d = plate();
        let mut b = Vec::new();
        let now = shift(&mut d, &set(&[0, 1]), [0, 0, 1], false, &mut b);
        d.commit(b);
        assert_eq!(now.len(), 2);
        assert_eq!(d.row_at([0, 0, 0]), None);
        assert!(d.row_at([0, 0, 1]).is_some() && d.row_at([1, 0, 1]).is_some());
        assert_eq!(d.vox.rgb[d.row_at([1, 0, 1]).unwrap()], 0xff0000);
        d.undo();
        assert_eq!(d.row_at([0, 0, 0]), Some(0));
        assert_eq!(d.row_at([0, 0, 1]), None);
        // a move by one along its own row keeps the cell it lands on
        let mut b = Vec::new();
        shift(&mut d, &set(&[0, 1]), [1, 0, 0], false, &mut b);
        d.commit(b);
        assert_eq!(d.row_at([0, 0, 0]), None);
        assert_eq!(d.vox.rgb[d.row_at([2, 0, 0]).unwrap()], 0xff0000);
        let mut b = Vec::new();
        shift(&mut d, &set(&[4]), [0, 1, 0], true, &mut b);
        d.commit(b);
        assert!(d.row_at([5, 0, 0]).is_some() && d.row_at([5, 1, 0]).is_some());
    }

    #[test]
    fn slices_land_mid_model_and_clamp() {
        let mut s = Slice::default();
        s.set([6, 9, 1], Some(true), None, None);
        assert_eq!((s.on, s.axis, s.at), (true, 1, 4));
        s.set([6, 9, 1], None, None, Some(40));
        assert_eq!(s.at, 8);
        s.set([6, 9, 1], None, Some(0), None);
        assert_eq!(s.at, 2);
        assert!(s.keeps([2, 7, 0]) && !s.keeps([3, 7, 0]));
        let d = plate();
        let v = d.sliced(Some((1, 1)));
        assert_eq!(v.live, vec![false, false, false, true, false]);
    }

    #[test]
    fn a_box_stays_on_its_face_and_inside_the_grid() {
        let off = Slice::default();
        let mut b = BoxDrag::default();
        assert!(b.hit([0, 0, 0], [0, 0, 1], &off));
        assert!(!b.hit([3, 0, 0], [0, 1, 0], &off));
        assert!(b.hit([9, 1, 0], [0, 0, 1], &off));
        assert_eq!(b.cells([6, 2, 1]).len(), 12);
        let (cells, scale) = b.preview([6, 2, 1], true);
        assert_eq!((cells[0], scale), ([0, 0, 1], 1.02));
        let mut d = plate();
        let mut batch = Vec::new();
        let (done, refused) = apply_box(&mut d, &b, true, Paint { rgb: 1, t: 21, w: 0 }, None, &mut batch);
        assert_eq!((done, refused), (12, 0));
        let mut clear = BoxDrag::default();
        clear.hit([0, 0, 0], [0, 0, 1], &off);
        clear.hit([2, 0, 0], [0, 0, 1], &off);
        let mask = Mask { rows: set(&[0]), out: false };
        let mut batch = Vec::new();
        assert_eq!(apply_box(&mut d, &clear, false, Paint { rgb: 1, t: 21, w: 0 }, Some(&mask), &mut batch), (1, 2));
        let sliced = Slice { on: true, axis: 2, at: 0 };
        let mut s = BoxDrag::default();
        s.hit([0, 0, 0], [0, 1, 0], &sliced);
        assert!(s.hit([1, 1, 0], [1, 0, 0], &sliced));
        assert_eq!((s.plane, s.lift), (Some(2), [0; 3]));
    }

    #[test]
    fn a_marquee_catches_what_projects_inside_it() {
        use super::super::camera::{perspective, Aabb, Camera, IDENTITY};
        let d = plate();
        let mut cam = Camera::default();
        cam.frame(&Aabb { min: [-0.5; 3], max: [5.5, 1.5, 0.5] });
        let vp = mul(&perspective(1.0), &cam.view());
        let all = rect(&d, &IDENTITY, &vp, 100.0, 100.0, (0.0, 0.0), (100.0, 100.0), &Slice::default());
        assert_eq!(all.len(), 5);
        let none = rect(&d, &IDENTITY, &vp, 100.0, 100.0, (0.0, 0.0), (1.0, 1.0), &Slice::default());
        assert!(none.is_empty());
        let layer = rect(&d, &IDENTITY, &vp, 100.0, 100.0, (0.0, 0.0), (100.0, 100.0), &Slice { on: true, axis: 1, at: 1 });
        assert_eq!(layer, vec![3]);
    }
}
