//! One frame as both back ends draw it: the visible parts with their matrices, the camera,
//! the sun, and the overlay lines. `key` changes exactly when the picture would.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::camera::{dir, invert, mul, normalize, point, Aabb, Camera, Mat4, V3};
use super::light::{Brdf, SUN_DIR};
use super::mesh::PartMesh;

#[derive(Debug, Clone)]
pub struct Part {
    pub mesh: Arc<PartMesh>,
    pub model: Mat4,
}

/// A straight-alpha line; `depth` lines hide behind the model, the others draw over it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub a: V3,
    pub b: V3,
    pub rgba: [f32; 4],
    pub depth: bool,
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub parts: Vec<Part>,
    pub view: Mat4,
    /// View space, unit length.
    pub sun: V3,
    pub lines: Arc<Vec<Line>>,
    pub brdf: Option<Arc<Brdf>>,
    pub key: u64,
    /// The camera is being dragged: the software view may draw at half size.
    pub moving: bool,
}

impl Scene {
    pub fn new(parts: Vec<Part>, camera: &Camera, lines: Arc<Vec<Line>>, brdf: Option<Arc<Brdf>>, moving: bool) -> Scene {
        let view = camera.view();
        let sun = normalize(dir(&view, normalize(SUN_DIR)));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for p in &parts {
            p.mesh.id.hash(&mut h);
            p.model.iter().for_each(|f| f.to_bits().hash(&mut h));
        }
        view.iter().for_each(|f| f.to_bits().hash(&mut h));
        for l in lines.iter() {
            l.a.iter().chain(l.b.iter()).chain(l.rgba.iter()).for_each(|f| f.to_bits().hash(&mut h));
            l.depth.hash(&mut h);
        }
        brdf.as_ref().map(|b| Arc::as_ptr(b) as usize).hash(&mut h);
        Scene { parts, view, sun, lines, brdf, key: h.finish(), moving }
    }
}

/// Model-view, and the inverse transpose that carries normals into view space.
pub fn part_matrices(view: &Mat4, model: &Mat4) -> (Mat4, Mat4) {
    let mv = mul(view, model);
    let inv = invert(&mv).unwrap_or(super::camera::IDENTITY);
    let mut nm = [0.0f32; 16];
    for c in 0..4 {
        for r in 0..4 {
            nm[c * 4 + r] = inv[r * 4 + c];
        }
    }
    (mv, nm)
}

pub fn rgba(hex: u32, alpha: f32) -> [f32; 4] {
    [((hex >> 16) & 255) as f32 / 255.0, ((hex >> 8) & 255) as f32 / 255.0, (hex & 255) as f32 / 255.0, alpha]
}

/// Per face: its normal, then its four edges as cube corner pairs (bits x | y<<1 | z<<2).
const EDGE_FACES: [([i32; 3], [u8; 8]); 6] = [
    ([1, 0, 0], [1, 3, 3, 7, 7, 5, 5, 1]),
    ([-1, 0, 0], [0, 2, 2, 6, 6, 4, 4, 0]),
    ([0, 1, 0], [2, 3, 3, 7, 7, 6, 6, 2]),
    ([0, -1, 0], [0, 1, 1, 5, 5, 4, 4, 0]),
    ([0, 0, 1], [4, 5, 5, 7, 7, 6, 6, 4]),
    ([0, 0, -1], [0, 1, 1, 3, 3, 2, 2, 0]),
];

/// `setOverlay`: the creases of a set of cells, grown by `scale`, drawn solid in front of
/// the model and ghosted behind it.
pub fn outline(cells: &[[i32; 3]], m: &Mat4, colour: u32, scale: f32, out: &mut Vec<Line>) {
    let filled: HashSet<[i32; 3]> = cells.iter().copied().collect();
    let half = scale / 2.0;
    let mut edges: HashMap<([i32; 3], [i32; 3]), (i32, u32, [V3; 2])> = HashMap::new();
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    for &c in cells {
        if !seen.insert(c) {
            continue;
        }
        for (f, (n, e)) in EDGE_FACES.iter().enumerate() {
            if filled.contains(&[c[0] + n[0], c[1] + n[1], c[2] + n[2]]) {
                continue;
            }
            for pair in e.chunks(2) {
                let corner = |k: u8| [c[0] + (k & 1) as i32, c[1] + (k >> 1 & 1) as i32, c[2] + (k >> 2 & 1) as i32];
                let grown = |k: u8| {
                    let s = |bit: u8, v: i32| v as f32 + if k & bit != 0 { half } else { -half };
                    [s(1, c[0]), s(2, c[1]), s(4, c[2])]
                };
                let (ka, kb) = (corner(pair[0]), corner(pair[1]));
                let key = if ka < kb { (ka, kb) } else { (kb, ka) };
                match edges.get_mut(&key) {
                    Some(rec) => {
                        rec.1 += 1;
                        if rec.0 != f as i32 {
                            rec.0 = -1;
                        }
                    }
                    None => {
                        edges.insert(key, (f as i32, 1, [grown(pair[0]), grown(pair[1])]));
                        order.push(key);
                    }
                }
            }
        }
    }
    for key in order {
        let (f, n, p) = edges[&key];
        if n != 2 || f < 0 {
            let (a, b) = (point(m, p[0]), point(m, p[1]));
            out.push(Line { a, b, rgba: rgba(colour, 0.95), depth: true });
            out.push(Line { a, b, rgba: rgba(colour, 0.22), depth: false });
        }
    }
}

/// `Box3Helper` with no depth test.
pub fn box_lines(b: &Aabb, colour: u32, alpha: f32, out: &mut Vec<Line>) {
    if b.is_empty() {
        return;
    }
    let c = |k: u8| [if k & 1 != 0 { b.max[0] } else { b.min[0] }, if k & 2 != 0 { b.max[1] } else { b.min[1] }, if k & 4 != 0 { b.max[2] } else { b.min[2] }];
    for (a, z) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
        out.push(Line { a: c(a), b: c(z), rgba: rgba(colour, alpha), depth: false });
    }
}

/// The stage's backdrop: radial-gradient(circle at 50% 40%, #1e1e1e, #121212 78%), in sRGB values.
pub fn backdrop(x: f32, y: f32, w: f32, h: f32) -> f32 {
    let (cx, cy) = (0.5 * w, 0.4 * h);
    let r = (cx.max(w - cx).powi(2) + cy.max(h - cy).powi(2)).sqrt().max(1.0);
    let t = (((x - cx).powi(2) + (y - cy).powi(2)).sqrt() / r / 0.78).clamp(0.0, 1.0);
    (30.0 + (18.0 - 30.0) * t) / 255.0
}

#[cfg(test)]
mod tests {
    use super::super::camera::IDENTITY;
    use super::*;

    #[test]
    fn outlines_keep_only_creases() {
        let mut one = Vec::new();
        outline(&[[0, 0, 0]], &IDENTITY, 0xffffff, 1.0, &mut one);
        assert_eq!(one.len(), 24);
        // a flat 2x1 plate: 12 edges per cube minus the shared ones inside the top and bottom
        let mut two = Vec::new();
        outline(&[[0, 0, 0], [1, 0, 0], [0, 0, 0]], &IDENTITY, 0xffffff, 1.0, &mut two);
        assert_eq!(two.len(), 2 * 16);
    }

    #[test]
    fn the_backdrop_matches_the_css() {
        assert!((backdrop(50.0, 40.0, 100.0, 100.0) - 30.0 / 255.0).abs() < 1e-6);
        assert!((backdrop(0.0, 100.0, 100.0, 100.0) - 18.0 / 255.0).abs() < 1e-6);
    }
}
