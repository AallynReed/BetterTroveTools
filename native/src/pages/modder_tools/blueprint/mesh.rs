//! Only the faces that can be seen, by the game's rules, then merged into rectangles where
//! neighbouring faces share colour, material and corner shades.
//!
//! - next to a solid or glowing block: cull
//! - glass next to its own kind: cull
//! - next to anything else: draw
//!
//! Liquids have rules of their own. Blocks that the game never draws hide nothing and are only
//! shown as ghosts.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

use btt_core::blueprint::kinds::{GLASS, GLOW, GLOW_GLASS, LIQUID, SOLID, UNDRAWN};

use super::camera::Aabb;

/// Normal, then tangents u and v with u x v = n, so p0..p3 wind counter-clockwise from outside.
pub const FACES: [[i32; 9]; 6] = [
    [1, 0, 0, 0, 1, 0, 0, 0, 1],
    [-1, 0, 0, 0, 0, 1, 0, 1, 0],
    [0, 1, 0, 0, 0, 1, 1, 0, 0],
    [0, -1, 0, 1, 0, 0, 0, 0, 1],
    [0, 0, 1, 1, 0, 0, 0, 1, 0],
    [0, 0, -1, 0, 1, 0, 1, 0, 0],
];

/// Faces past this are dropped, so one model can never take more than about 62 MB of
/// vertex and index data (104 bytes a quad).
pub const MAX_QUADS: usize = 600_000;
/// A dense occupancy grid up to this many cells (16 MB); a sparser model uses a map.
const MAX_GRID_CELLS: usize = 4 << 20;

const TOP: usize = 2;
const BOTTOM: usize = 3;
/// How much of a face's height is drawn, in halves: only liquids have less than all.
const FULL: [u8; 2] = [0, 2];

pub fn is_opaque(kind: u8) -> bool {
    kind == SOLID || kind == GLOW
}

pub fn is_glass(kind: u8) -> bool {
    kind == GLASS || kind == GLOW_GLASS
}

/// One voxel set as the mesher reads it, in the blueprint's own grid.
#[derive(Debug, Clone, Default)]
pub struct Voxels {
    pub x: Vec<i32>,
    pub y: Vec<i32>,
    pub z: Vec<i32>,
    pub rgb: Vec<u32>,
    pub kind: Vec<u8>,
    pub level: Vec<u8>,
    pub spec: Vec<u8>,
    /// Rows that are erased stay in place and are skipped.
    pub live: Vec<bool>,
}

impl Voxels {
    pub fn len(&self) -> usize {
        self.x.len()
    }

    fn cell(&self, i: usize) -> [i32; 3] {
        [self.x[i], self.y[i], self.z[i]]
    }
}

/// Which row sits in each cell: a dense grid over the model's box, plus a map for cells
/// added outside it later.
#[derive(Debug, Clone, Default)]
pub struct Occupancy {
    min: [i32; 3],
    dims: [i32; 3],
    grid: Vec<u32>,
    extra: HashMap<[i32; 3], u32>,
}

impl Occupancy {
    pub fn build(v: &Voxels) -> Occupancy {
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for i in (0..v.len()).filter(|&i| v.live[i]) {
            let c = v.cell(i);
            for a in 0..3 {
                lo[a] = lo[a].min(c[a]);
                hi[a] = hi[a].max(c[a]);
            }
        }
        let mut o = Occupancy::default();
        if lo[0] <= hi[0] {
            let dims = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
            let cells = dims.iter().map(|&d| d as usize).product::<usize>();
            if cells <= MAX_GRID_CELLS {
                o.min = lo;
                o.dims = dims;
                o.grid = vec![0; cells];
            }
        }
        for i in (0..v.len()).filter(|&i| v.live[i]) {
            o.set(v.cell(i), Some(i));
        }
        o
    }

    fn slot(&self, c: [i32; 3]) -> Option<usize> {
        let (x, y, z) = (c[0] - self.min[0], c[1] - self.min[1], c[2] - self.min[2]);
        if self.grid.is_empty() || x < 0 || y < 0 || z < 0 || x >= self.dims[0] || y >= self.dims[1] || z >= self.dims[2] {
            return None;
        }
        Some(((x * self.dims[1] + y) * self.dims[2] + z) as usize)
    }

    pub fn get(&self, c: [i32; 3]) -> Option<usize> {
        let raw = match self.slot(c) {
            Some(s) => self.grid[s],
            None => self.extra.get(&c).copied().unwrap_or(0),
        };
        (raw > 0).then(|| raw as usize - 1)
    }

    pub fn set(&mut self, c: [i32; 3], row: Option<usize>) {
        let raw = row.map(|r| r as u32 + 1).unwrap_or(0);
        match self.slot(c) {
            Some(s) => self.grid[s] = raw,
            None if raw == 0 => {
                self.extra.remove(&c);
            }
            None => {
                self.extra.insert(c, raw);
            }
        }
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn bytes(&self) -> usize {
        self.grid.len() * 4 + self.extra.len() * 24
    }
}

/// What one face draws as. Faces only merge when all of this matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Look {
    pub kind: u8,
    pub level: u8,
    pub spec: u8,
    pub rgb: u32,
    /// How dark each corner is, 0 to 4.
    pub shades: [u8; 4],
    pub span: [u8; 2],
}

impl Look {
    fn of(v: &Voxels, i: usize) -> Look {
        let kind = v.kind[i];
        let level = if is_glass(kind) { v.level[i] } else { 255 };
        let spec = if kind == SOLID || kind == LIQUID { v.spec[i] } else { 0 };
        Look { kind, level, spec, rgb: v.rgb[i], shades: [0; 4], span: FULL }
    }

    /// The material: kind, glass level, finish.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn group(&self) -> (u8, u8, u8) {
        (self.kind, self.level, self.spec)
    }

    pub fn opacity(&self) -> f32 {
        if is_glass(self.kind) {
            self.level as f32 / 255.0
        } else if self.kind == UNDRAWN {
            0.35
        } else {
            1.0
        }
    }

    pub fn glows(&self) -> bool {
        self.kind == GLOW || self.kind == GLOW_GLASS
    }

    /// The highlight, as an index into `light::TILES`.
    pub fn tile(&self) -> u8 {
        match self.kind {
            GLASS | GLOW_GLASS => 2,
            LIQUID if self.spec == 0 => 8,
            _ => self.spec,
        }
    }

    /// Solids, then glass, then ghosts.
    fn stage(&self) -> u8 {
        is_glass(self.kind) as u8 + 2 * (self.kind == UNDRAWN) as u8
    }

    /// The corner that both triangles of the square start from: it is cut between its two
    /// brighter corners.
    pub fn cut(&self) -> usize {
        let s = self.shades;
        (s[1] + s[3] < s[0] + s[2]) as usize
    }
}

/// One drawn vertex: 20 bytes. `info` is normal index, specular tile, glow, corner shade.
#[derive(Debug, Clone, Copy, PartialEq)]
#[repr(C)]
pub struct Vertex {
    pub pos: [f32; 3],
    pub rgba: [u8; 4],
    pub info: [u8; 4],
}

/// A face rectangle in the part's own grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub face: u8,
    pub look: Look,
    /// p0..p3, counter-clockwise from outside.
    pub corners: [[f32; 3]; 4],
}

static MESH_IDS: AtomicU64 = AtomicU64::new(1);

/// A part's geometry: opaque quads first, then glass, then ghosts.
#[derive(Debug, Default)]
pub struct PartMesh {
    pub id: u64,
    pub quads: Vec<Quad>,
    pub opaque: usize,
    /// Where the glass ends.
    pub glass: usize,
    /// The faces before merging.
    pub faces: usize,
    pub dropped: usize,
    pub bounds: Aabb,
}

impl PartMesh {
    pub fn vertices(&self) -> Vec<Vertex> {
        let mut out = Vec::with_capacity(self.quads.len() * 4);
        for q in &self.quads {
            let l = q.look;
            let a = (l.opacity() * 255.0).round() as u8;
            let rgba = [(l.rgb >> 16) as u8, (l.rgb >> 8) as u8, l.rgb as u8, a];
            for (c, shade) in q.corners.into_iter().zip(l.shades) {
                out.push(Vertex { pos: c, rgba, info: [q.face, l.tile(), l.glows() as u8, shade] });
            }
        }
        out
    }

    pub fn indices(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.quads.len() * 6);
        for (i, q) in self.quads.iter().enumerate() {
            let (b, c) = (i as u32 * 4, q.look.cut() as u32);
            out.extend_from_slice(&[b + c, b + c + 1, b + c + 2, b + c, b + c + 2, b + (c + 3) % 4]);
        }
        out
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn triangles(&self) -> usize {
        self.quads.len() * 2
    }
}

fn along(c: [i32; 3], d: &[i32], by: i32) -> [i32; 3] {
    [c[0] + d[0] * by, c[1] + d[1] * by, c[2] + d[2] * by]
}

/// Liquids are half as high as other blocks, unless they are marked or lie under another liquid.
fn is_high(v: &Voxels, at: &Occupancy, i: usize) -> bool {
    v.level[i] == 255 || at.get(along(v.cell(i), &FACES[TOP], 1)).is_some_and(|j| v.kind[j] == LIQUID && v.rgb[j] != v.rgb[i])
}

/// The part of a face that is drawn, or `None` where it isn't seen.
fn face_span(v: &Voxels, at: &Occupancy, i: usize, f: usize) -> Option<[u8; 2]> {
    let kind = v.kind[i];
    let near = at.get(along(v.cell(i), &FACES[f], 1));
    let near_kind = near.map(|j| v.kind[j]);
    if kind != LIQUID {
        let hidden = near_kind.is_some_and(|k| is_opaque(k) || (k == kind && (is_glass(k) || k == UNDRAWN)));
        return (!hidden).then_some(FULL);
    }
    let high = is_high(v, at, i);
    let side = f != TOP && f != BOTTOM;
    if let Some(j) = near.filter(|&j| v.kind[j] == LIQUID && v.rgb[j] == v.rgb[i]) {
        return (high && side && v.level[j] != 255).then_some([1, 2]);
    }
    if near_kind.is_some_and(|k| is_opaque(k) || k == GLASS) && (f != TOP || high) {
        return None;
    }
    Some([0, if high { 2 } else { 1 }])
}

/// A corner is as dark as the solid blocks in front of it say: the two beside it, the one
/// across and the face's own.
fn corner_shade(v: &Voxels, at: &Occupancy, c: [i32; 3], face: &[i32; 9], su: i32, sv: i32) -> u8 {
    let solid = |c: [i32; 3]| at.get(c).is_some_and(|j| is_opaque(v.kind[j])) as u8;
    let front = along(c, face, 1);
    let (u, w) = (along(front, &face[3..], su), along(front, &face[6..], sv));
    let (a, b) = (solid(u), solid(w));
    if a + b == 2 {
        return 4;
    }
    a + b + solid(along(u, &face[6..], sv)) + solid(front)
}

/// Which faces of each live row are drawn, as six bits.
pub fn face_masks(v: &Voxels, at: &Occupancy) -> Vec<u8> {
    let mut masks = vec![0u8; v.len()];
    for i in (0..v.len()).filter(|&i| v.live[i]) {
        for f in 0..6 {
            masks[i] |= (face_span(v, at, i, f).is_some() as u8) << f;
        }
    }
    masks
}

/// Face counts per material.
#[cfg_attr(not(test), allow(dead_code))]
pub fn group_counts(v: &Voxels, masks: &[u8]) -> Vec<((u8, u8, u8), usize)> {
    let mut counts: HashMap<(u8, u8, u8), usize> = HashMap::new();
    for i in (0..v.len()).filter(|&i| v.live[i]) {
        let n = masks[i].count_ones() as usize;
        if n > 0 {
            *counts.entry(Look::of(v, i).group()).or_default() += n;
        }
    }
    let mut out: Vec<_> = counts.into_iter().collect();
    out.sort();
    out
}

fn axis(v: [i32; 3]) -> usize {
    v.iter().position(|&c| c != 0).unwrap_or(0)
}

/// Culls, merges, and returns the mesh with the occupancy it was built from.
pub fn build(v: &Voxels, greedy: bool) -> (PartMesh, Occupancy) {
    let at = Occupancy::build(v);
    let masks = face_masks(v, &at);
    let mut mesh = PartMesh { id: MESH_IDS.fetch_add(1, Ordering::Relaxed), ..Default::default() };

    // (stage, face, plane, look, v, u): sorting puts each merge run together, opaque first.
    let mut cells: Vec<(u8, u8, i32, Look, i32, i32)> = Vec::new();
    for i in (0..v.len()).filter(|&i| masks[i] != 0) {
        let c = v.cell(i);
        let look = Look::of(v, i);
        for (f, face) in FACES.iter().enumerate() {
            if masks[i] & (1 << f) == 0 {
                continue;
            }
            let (n, ua, va) = (axis([face[0], face[1], face[2]]), axis([face[3], face[4], face[5]]), axis([face[6], face[7], face[8]]));
            let shades = [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(su, sv)| corner_shade(v, &at, c, face, su, sv));
            let look = Look { shades, span: face_span(v, &at, i, f).unwrap_or(FULL), ..look };
            cells.push((look.stage(), f as u8, c[n], look, c[va], c[ua]));
            mesh.bounds.add([c[0] as f32 - 0.5, c[1] as f32 - 0.5, c[2] as f32 - 0.5]);
            mesh.bounds.add([c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5]);
        }
    }
    mesh.faces = cells.len();
    cells.sort_unstable_by(|a, b| (a.0, a.1, a.2, a.3, a.4, a.5).cmp(&(b.0, b.1, b.2, b.3, b.4, b.5)));

    let mut used = vec![false; cells.len()];
    let mut start = 0;
    while start < cells.len() {
        let key = (cells[start].0, cells[start].1, cells[start].2, cells[start].3);
        let mut end = start;
        while end < cells.len() && (cells[end].0, cells[end].1, cells[end].2, cells[end].3) == key {
            end += 1;
        }
        let run = &cells[start..end];
        let find = |vv: i32, uu: i32| run.binary_search_by(|c| (c.4, c.5).cmp(&(vv, uu))).ok();
        for k in 0..run.len() {
            if used[start + k] {
                continue;
            }
            let (vv, u0) = (run[k].4, run[k].5);
            let (mut u1, mut v1) = (u0, vv);
            used[start + k] = true;
            // Along a side only faces whose shades don't change that way can be joined.
            let [s0, s1, s2, s3] = key.3.shades;
            let whole = greedy && key.3.kind != LIQUID;
            if whole && s0 == s1 && s3 == s2 {
                while let Some(j) = find(vv, u1 + 1).filter(|&j| !used[start + j]) {
                    used[start + j] = true;
                    u1 += 1;
                }
            }
            if whole && s0 == s3 && s1 == s2 {
                'grow: loop {
                    let row: Vec<usize> = (u0..=u1).filter_map(|u| find(v1 + 1, u).filter(|&j| !used[start + j])).collect();
                    if row.len() != (u1 - u0 + 1) as usize {
                        break 'grow;
                    }
                    for j in row {
                        used[start + j] = true;
                    }
                    v1 += 1;
                }
            }
            if mesh.quads.len() >= MAX_QUADS {
                mesh.dropped += 1;
                continue;
            }
            let face = FACES[key.1 as usize];
            let (n, ua, va) = (axis([face[0], face[1], face[2]]), axis([face[3], face[4], face[5]]), axis([face[6], face[7], face[8]]));
            let corner = |u: f32, w: f32| {
                let mut p = [0.0f32; 3];
                p[n] = key.2 as f32 + face[n] as f32 * 0.5;
                p[ua] = u;
                p[va] = w;
                p
            };
            let (ul, uh, vl, vh) = (u0 as f32 - 0.5, u1 as f32 + 0.5, vv as f32 - 0.5, v1 as f32 + 0.5);
            let mut corners = [corner(ul, vl), corner(uh, vl), corner(uh, vh), corner(ul, vh)];
            if key.3.span != FULL {
                let y = if n == 1 { key.2 } else if ua == 1 { u0 } else { vv } as f32;
                for p in &mut corners {
                    p[1] = y - 0.5 + key.3.span[(p[1] > y) as usize] as f32 / 2.0;
                }
            }
            mesh.quads.push(Quad { face: key.1, look: key.3, corners });
            if key.0 == 0 {
                mesh.opaque = mesh.quads.len();
            }
            if key.0 <= 1 {
                mesh.glass = mesh.quads.len();
            }
        }
        start = end;
    }
    (mesh, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(cells: &[([i32; 3], u8)]) -> Voxels {
        let mut v = Voxels::default();
        for &(c, kind) in cells {
            v.x.push(c[0]);
            v.y.push(c[1]);
            v.z.push(c[2]);
            v.rgb.push(0x808080);
            v.kind.push(kind);
            v.level.push(if is_glass(kind) { 112 } else { 255 });
            v.spec.push(0);
            v.live.push(true);
        }
        v
    }

    #[test]
    fn face_rules() {
        assert_eq!(build(&model(&[([0, 0, 0], 0)]), false).0.faces, 6);
        assert_eq!(build(&model(&[([0, 0, 0], 0), ([1, 0, 0], 0)]), false).0.faces, 10);
        // the solid keeps the face it shows through the glass; the glass drops it
        let (m, _) = build(&model(&[([0, 0, 0], 0), ([1, 0, 0], 1)]), false);
        assert_eq!(m.faces, 11);
        assert_eq!(m.opaque, 6);
        assert_eq!(build(&model(&[([0, 0, 0], 1), ([1, 0, 0], 1)]), false).0.faces, 10);
        // glow is opaque, glow-glass is glass
        assert_eq!(build(&model(&[([0, 0, 0], 2), ([1, 0, 0], 3)]), false).0.faces, 11);
        // glass is joined only with its own kind
        assert_eq!(build(&model(&[([0, 0, 0], 1), ([1, 0, 0], 3)]), false).0.faces, 12);
        // a block that is never drawn hides nothing, and its ghost comes last
        let (m, _) = build(&model(&[([0, 0, 0], 0), ([1, 0, 0], UNDRAWN)]), false);
        assert_eq!((m.faces, m.opaque, m.glass), (11, 6, 6));
    }

    #[test]
    fn liquids_are_half_as_high() {
        let top = |v: &Voxels| build(v, true).0.quads.iter().filter(|q| q.face == 2).map(|q| q.corners[0][1]).collect::<Vec<_>>();
        let mut v = model(&[([0, 0, 0], LIQUID)]);
        v.level[0] = 128;
        assert_eq!(top(&v), [0.0]);
        v.level[0] = 255;
        assert_eq!(top(&v), [0.5]);
    }

    #[test]
    fn corners_get_darker_where_solid_blocks_meet() {
        let top = |cells: &[([i32; 3], u8)]| build(&model(cells), false).0.quads.iter().find(|q| q.face == 2 && q.corners[0][1] == 0.5).unwrap().look;
        assert_eq!(top(&[([0, 0, 0], 0)]).shades, [0; 4]);
        // the corners go up z first, then x
        assert_eq!(top(&[([0, 0, 0], 0), ([1, 1, 0], 0)]).shades, [0, 0, 1, 1]);
        let corner = top(&[([0, 0, 0], 0), ([1, 1, 0], 0), ([0, 1, 1], 0)]);
        assert_eq!((corner.shades, corner.cut()), ([0, 1, 4, 1], 1));
        assert_eq!(top(&[([0, 0, 0], 0), ([1, 1, 0], 1)]).shades, [0; 4]);
    }

    #[test]
    fn a_cube_merges_to_six_quads() {
        let mut cells = Vec::new();
        for x in 0..3 {
            for y in 0..3 {
                for z in 0..3 {
                    cells.push(([x, y, z], 0));
                }
            }
        }
        let v = model(&cells);
        let (flat, _) = build(&v, false);
        assert_eq!(flat.faces, 54);
        assert_eq!(flat.quads.len(), 54);
        let (merged, _) = build(&v, true);
        assert_eq!(merged.quads.len(), 6);
        assert_eq!(merged.bounds, Aabb { min: [-0.5; 3], max: [2.5; 3] });
        let area: f32 = merged.quads.iter().map(|q| quad_area(q)).sum();
        assert!((area - 54.0).abs() < 1e-4);
    }

    fn quad_area(q: &Quad) -> f32 {
        use super::super::camera::{cross, dot, sub};
        let c = cross(sub(q.corners[1], q.corners[0]), sub(q.corners[3], q.corners[0]));
        dot(c, c).sqrt()
    }

    #[test]
    fn colours_do_not_merge_and_winding_faces_out() {
        let mut v = model(&[([0, 0, 0], 0), ([1, 0, 0], 0)]);
        v.rgb[1] = 0xff0000;
        let (m, _) = build(&v, true);
        assert_eq!(m.quads.len(), 10);
        use super::super::camera::{cross, dot, sub};
        for q in &m.quads {
            let f = FACES[q.face as usize];
            let n = cross(sub(q.corners[1], q.corners[0]), sub(q.corners[2], q.corners[0]));
            assert!(dot(n, [f[0] as f32, f[1] as f32, f[2] as f32]) > 0.0);
        }
    }

    #[test]
    fn erased_rows_are_skipped_and_occupancy_grows() {
        let mut v = model(&[([0, 0, 0], 0), ([1, 0, 0], 0), ([2, 0, 0], 0)]);
        v.live[1] = false;
        let (m, mut at) = build(&v, false);
        assert_eq!(m.faces, 12);
        assert_eq!(at.get([1, 0, 0]), None);
        assert_eq!(at.get([2, 0, 0]), Some(2));
        at.set([9, 9, 9], Some(7));
        assert_eq!(at.get([9, 9, 9]), Some(7));
        at.set([9, 9, 9], None);
        assert_eq!(at.get([9, 9, 9]), None);
    }

    #[test]
    fn group_counts_split_by_material() {
        let mut v = model(&[([0, 0, 0], 0), ([1, 0, 0], 0), ([5, 0, 0], 1)]);
        v.spec[1] = 3;
        let at = Occupancy::build(&v);
        let masks = face_masks(&v, &at);
        assert_eq!(group_counts(&v, &masks), vec![((0, 255, 0), 5), ((0, 255, 3), 5), ((1, 112, 0), 6)]);
    }

    #[test]
    fn mixed_kinds_are_counted_by_material() {
        let mut v = Voxels::default();
        for x in 0..4 {
            for y in 0..3 {
                for z in 0..3 {
                    let kind = ((x * 7 + y * 3 + z) % 4) as u8;
                    v.x.push(x);
                    v.y.push(y);
                    v.z.push(z);
                    v.rgb.push(0x808080);
                    v.kind.push(kind);
                    v.level.push(if is_glass(kind) { (16 + 32 * ((x + z) % 3)) as u8 } else { 255 });
                    v.spec.push(if kind == 0 { ((y % 2) * 5) as u8 } else { 0 });
                    v.live.push(true);
                }
            }
        }
        let at = Occupancy::build(&v);
        let masks = face_masks(&v, &at);
        let want = vec![((0, 255, 0), 36), ((0, 255, 5), 18), ((1, 16, 0), 6), ((1, 48, 0), 5), ((1, 80, 0), 6), ((2, 255, 0), 54), ((3, 16, 0), 8), ((3, 48, 0), 5), ((3, 80, 0), 3)];
        assert_eq!(group_counts(&v, &masks), want);
        let (m, _) = build(&v, true);
        assert_eq!(m.faces, want.iter().map(|g| g.1).sum::<usize>());
        assert!(m.quads[..m.opaque].iter().all(|q| !is_glass(q.look.kind)) && m.quads[m.opaque..].iter().all(|q| is_glass(q.look.kind)));
    }
}
