//! One frame as both back ends draw it: the visible parts with their matrices, the camera,
//! the sun, and the overlay lines. `key` changes exactly when the picture would.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::camera::{dir, invert, mul, normalize, point, Aabb, Camera, Mat4, V3};
use super::light::{Brdf, AMBIENT, SUN, SUN_DIR, SUN_SPEC};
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

/// The sun: a world direction and the three strengths the shader takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lighting {
    pub dir: V3,
    pub sun: f32,
    pub spec: f32,
    pub ambient: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting { dir: normalize(SUN_DIR), sun: SUN, spec: SUN_SPEC, ambient: AMBIENT }
    }
}

/// The Lighting control's settings: intensity 0 to 100, direction and height in degrees.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LightCtl {
    pub intensity: f32,
    pub azimuth: f32,
    pub elevation: f32,
}

impl LightCtl {
    /// `lightControlDefaults`: the settings that reproduce the default sun.
    pub fn defaults() -> LightCtl {
        let d = SUN_DIR;
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        LightCtl { intensity: 100.0, azimuth: (d[0].atan2(d[2]).to_degrees().round() + 360.0) % 360.0, elevation: (d[1] / len).asin().to_degrees().round() }
    }

    /// `applyControl`: the sun it gives up moves into the ambient term.
    pub fn lighting(&self) -> Lighting {
        let t = (self.intensity / 100.0).clamp(0.0, 1.0);
        let (e, a) = (self.elevation.to_radians(), self.azimuth.to_radians());
        Lighting { dir: [e.cos() * a.sin(), e.sin(), e.cos() * a.cos()], sun: SUN * t, spec: SUN_SPEC * t, ambient: AMBIENT + SUN * (1.0 - t) }
    }
}

#[derive(Debug, Clone)]
pub struct Scene {
    pub parts: Vec<Part>,
    pub view: Mat4,
    /// View space, unit length.
    pub sun: V3,
    pub light: Lighting,
    /// A flat backdrop in sRGB, or the default gradient.
    pub backdrop: Option<[f32; 3]>,
    /// The parts with glass or ghosts, far to near, the order they are blended in.
    pub glass: Vec<usize>,
    pub lines: Arc<Vec<Line>>,
    pub brdf: Option<Arc<Brdf>>,
    pub key: u64,
    /// The camera is being dragged: the software view may draw at half size.
    pub moving: bool,
}

impl Scene {
    #[cfg(test)]
    pub fn new(parts: Vec<Part>, camera: &Camera, lines: Arc<Vec<Line>>, brdf: Option<Arc<Brdf>>, moving: bool) -> Scene {
        Scene::lit(parts, camera, lines, brdf, moving, Lighting::default(), None)
    }

    pub fn lit(parts: Vec<Part>, camera: &Camera, lines: Arc<Vec<Line>>, brdf: Option<Arc<Brdf>>, moving: bool, light: Lighting, backdrop: Option<[f32; 3]>) -> Scene {
        let view = camera.view();
        let sun = normalize(dir(&view, normalize(light.dir)));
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
        light.dir.iter().chain([light.sun, light.spec, light.ambient].iter()).for_each(|f| f.to_bits().hash(&mut h));
        backdrop.map(|c| c.map(f32::to_bits)).hash(&mut h);
        let glass = glass_order(&parts, &view);
        Scene { parts, view, sun, light, backdrop, glass, lines, brdf, key: h.finish(), moving }
    }
}

/// Parts with glass or ghosts, furthest first by the view depth of their box's centre, as three.js
/// sorts transparent objects.
pub fn glass_order(parts: &[Part], view: &Mat4) -> Vec<usize> {
    let mut order: Vec<(usize, f32)> = parts.iter().enumerate().filter(|(_, p)| p.mesh.opaque < p.mesh.quads.len()).map(|(i, p)| (i, point(view, p.mesh.bounds.transformed(&p.model).center())[2])).collect();
    order.sort_by(|a, b| a.1.total_cmp(&b.1));
    order.into_iter().map(|(i, _)| i).collect()
}

/// `aimGuide`: five red beams from where the sun is, a head on the middle one, and a
/// diamond at the far end, drawn over everything.
pub fn guide_lines(dir: V3, center: V3, radius: f32, intensity: f32, out: &mut Vec<Line>) {
    let d = normalize(dir);
    let up = if d[1].abs() > 0.98 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
    let u = normalize(super::camera::cross(up, d));
    let v = super::camera::cross(d, u);
    let (far, near) = (radius * 2.4, radius * 0.95);
    let (off, head, mark) = (radius * 0.42, radius * 0.16, radius * 0.17);
    let at = |t: f32, ou: f32, ov: f32| -> V3 { std::array::from_fn(|k| center[k] + d[k] * t + u[k] * ou + v[k] * ov) };
    let rgba = rgba(0xff2f2f, 0.3 + 0.65 * intensity.clamp(0.0, 1.0));
    let mut seg = |a: V3, b: V3| out.push(Line { a, b, rgba, depth: false });
    for (ou, ov) in [(0.0, 0.0), (off, 0.0), (-off, 0.0), (0.0, off), (0.0, -off)] {
        seg(at(far, ou, ov), at(near, ou, ov));
    }
    let tip = at(near, 0.0, 0.0);
    seg(tip, std::array::from_fn(|k| tip[k] + d[k] * head + u[k] * head * 0.6));
    seg(tip, std::array::from_fn(|k| tip[k] + d[k] * head + v[k] * head * 0.6));
    let m = [at(far, mark, 0.0), at(far, 0.0, mark), at(far, -mark, 0.0), at(far, 0.0, -mark)];
    for k in 0..4 {
        seg(m[k], m[(k + 1) % 4]);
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
    fn the_light_control_opens_on_the_default_sun() {
        let d = LightCtl::defaults();
        assert_eq!((d.intensity, d.azimuth, d.elevation), (100.0, 52.0, 48.0));
        let l = d.lighting();
        assert!((l.sun - SUN).abs() < 1e-6 && (l.ambient - AMBIENT).abs() < 1e-6);
        let want = normalize(SUN_DIR);
        assert!((0..3).all(|k| (l.dir[k] - want[k]).abs() < 0.01), "{:?}", l.dir);
        let off = LightCtl { intensity: 0.0, ..d }.lighting();
        assert_eq!((off.sun, off.spec), (0.0, 0.0));
        assert!((off.ambient - (AMBIENT + SUN)).abs() < 1e-6);
        let mut g = Vec::new();
        guide_lines(l.dir, [0.0; 3], 1.0, 1.0, &mut g);
        assert_eq!(g.len(), 11);
        assert!(g.iter().all(|line| !line.depth));
    }

    #[test]
    fn glass_is_ordered_far_to_near() {
        use super::super::camera::{translation, Camera};
        use super::super::mesh::{build, Voxels};
        let mut v = Voxels::default();
        for (x, kind) in [(0, 1u8), (1, 0)] {
            v.x.push(x);
            v.y.push(0);
            v.z.push(0);
            v.rgb.push(0xffffff);
            v.kind.push(kind);
            v.level.push(112);
            v.spec.push(0);
            v.live.push(true);
        }
        let mesh = Arc::new(build(&v, true).0);
        let solid = { let mut s = v.clone(); s.kind = vec![0, 0]; Arc::new(build(&s, true).0) };
        let mut cam = Camera::default();
        cam.frame(&super::super::camera::Aabb { min: [-1.0; 3], max: [1.0; 3] });
        let back = cam.basis().back;
        let near = translation(back[0] * 3.0, back[1] * 3.0, back[2] * 3.0);
        let parts = vec![Part { mesh: mesh.clone(), model: near }, Part { mesh: solid, model: IDENTITY }, Part { mesh, model: IDENTITY }];
        assert_eq!(glass_order(&parts, &cam.view()), vec![2, 0]);
    }

    #[test]
    fn the_backdrop_matches_the_css() {
        assert!((backdrop(50.0, 40.0, 100.0, 100.0) - 30.0 / 255.0).abs() < 1e-6);
        assert!((backdrop(0.0, 100.0, 100.0, 100.0) - 18.0 / 255.0).abs() < 1e-6);
    }
}
