//! voxel_mesh.js: only the faces that can be seen, by the rule the catalog rasterizer uses,
//! then merged into rectangles where neighbouring faces share colour and material.
//!
//! - no neighbour: draw
//! - opaque next to opaque: cull
//! - opaque next to transparent: draw (the solid shows through the glass)
//! - transparent next to anything: cull

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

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

pub fn is_opaque(kind: u8) -> bool {
    kind == 0 || kind == 2
}

pub fn is_glass(kind: u8) -> bool {
    kind == 1 || kind == 3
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
}

impl Look {
    fn of(v: &Voxels, i: usize) -> Look {
        let kind = v.kind[i];
        let level = if is_glass(kind) { v.level[i] } else { 255 };
        let spec = if kind == 0 { v.spec[i] } else { 0 };
        Look { kind, level, spec, rgb: v.rgb[i] }
    }

    /// The material group voxel_mesh.js keys its meshes on: kind, glass level, specular.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn group(&self) -> (u8, u8, u8) {
        (self.kind, self.level, self.spec)
    }

    pub fn opacity(&self) -> f32 {
        if is_glass(self.kind) {
            (self.level as f32 / 255.0).powi(2)
        } else {
            1.0
        }
    }
}

/// One drawn vertex: 20 bytes. `info` is normal index, specular tile, flags (1 glow, 2 glass), 0.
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

/// A part's geometry: opaque quads first, then glass.
#[derive(Debug, Default)]
pub struct PartMesh {
    pub id: u64,
    pub quads: Vec<Quad>,
    pub opaque: usize,
    /// The faces before merging, as voxel_mesh.js counts them.
    pub faces: usize,
    pub dropped: usize,
    pub bounds: Aabb,
}

impl PartMesh {
    pub fn vertices(&self) -> Vec<Vertex> {
        let mut out = Vec::with_capacity(self.quads.len() * 4);
        for q in &self.quads {
            let l = q.look;
            let flags = (l.kind >= 2) as u8 | (is_glass(l.kind) as u8) << 1;
            let a = (l.opacity() * 255.0).round() as u8;
            let rgba = [(l.rgb >> 16) as u8, (l.rgb >> 8) as u8, l.rgb as u8, a];
            for c in q.corners {
                out.push(Vertex { pos: c, rgba, info: [q.face, l.spec, flags, 0] });
            }
        }
        out
    }

    pub fn indices(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.quads.len() * 6);
        for i in 0..self.quads.len() as u32 {
            let b = i * 4;
            out.extend_from_slice(&[b, b + 1, b + 2, b, b + 2, b + 3]);
        }
        out
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn triangles(&self) -> usize {
        self.quads.len() * 2
    }
}

/// Which faces of each live row are drawn, as six bits.
pub fn face_masks(v: &Voxels, at: &Occupancy) -> Vec<u8> {
    let mut masks = vec![0u8; v.len()];
    for i in (0..v.len()).filter(|&i| v.live[i]) {
        let opaque = is_opaque(v.kind[i]);
        let c = v.cell(i);
        let mut bits = 0;
        for (f, face) in FACES.iter().enumerate() {
            let nb = at.get([c[0] + face[0], c[1] + face[1], c[2] + face[2]]);
            let draw = match nb {
                None => true,
                Some(j) => opaque && !is_opaque(v.kind[j]),
            };
            if draw {
                bits |= 1 << f;
            }
        }
        masks[i] = bits;
    }
    masks
}

/// Face counts per material group, for comparing with voxel_mesh.js.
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

    // (glass?, face, plane, look, v, u): sorting puts each merge run together, opaque first.
    let mut cells: Vec<(bool, u8, i32, Look, i32, i32)> = Vec::new();
    for i in (0..v.len()).filter(|&i| masks[i] != 0) {
        let c = v.cell(i);
        let look = Look::of(v, i);
        for (f, face) in FACES.iter().enumerate() {
            if masks[i] & (1 << f) == 0 {
                continue;
            }
            let (n, ua, va) = (axis([face[0], face[1], face[2]]), axis([face[3], face[4], face[5]]), axis([face[6], face[7], face[8]]));
            cells.push((is_glass(look.kind), f as u8, c[n], look, c[va], c[ua]));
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
            if greedy {
                while let Some(j) = find(vv, u1 + 1).filter(|&j| !used[start + j]) {
                    used[start + j] = true;
                    u1 += 1;
                }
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
            mesh.quads.push(Quad { face: key.1, look: key.3, corners: [corner(ul, vl), corner(uh, vl), corner(uh, vh), corner(ul, vh)] });
            if !key.0 {
                mesh.opaque = mesh.quads.len();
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

    /// The same block scratch/mixed.js feeds voxel_mesh.js under Node; these are its counts.
    #[test]
    fn mixed_kinds_match_voxel_mesh_js() {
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
