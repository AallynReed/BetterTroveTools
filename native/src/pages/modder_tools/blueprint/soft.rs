//! The processor view: the same scene rasterized on a worker. Opaque faces go into a depth
//! buffer and a face buffer first, then every covered pixel is shaded once with light.rs. The
//! nearest glass goes over that the same way, then the ghosts and the lines.

use super::camera::{perspective, point, Mat4, V3, NEAR};
use super::light::{shade, srgb_byte, TILES};
use super::mesh::{Quad, FACES};
use super::scene::{backdrop, part_matrices, Scene};

/// The biggest picture this draws, in pixels: 32 bytes each, so at most 64 MB of buffers.
pub const MAX_PIXELS: u32 = 2 << 20;

pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub key: u64,
    pub ms: f32,
    pub triangles: usize,
}

struct Raster {
    w: i32,
    h: i32,
    depth: Vec<f32>,
    face: Vec<u32>,
    /// How dark the corners make each pixel of its face.
    dark: Vec<f32>,
    color: Vec<[f32; 4]>,
}

/// A clipped corner in screen space: x, y in pixels, z in 0..1, its shade and the shade's weight.
#[derive(Clone, Copy)]
struct Sv {
    x: f32,
    y: f32,
    z: f32,
    dark: f32,
    weight: f32,
}

fn to_screen(proj: &Mat4, (v, dark): (V3, f32), w: f32, h: f32) -> Sv {
    let x = proj[0] * v[0] + proj[4] * v[1] + proj[8] * v[2] + proj[12];
    let y = proj[1] * v[0] + proj[5] * v[1] + proj[9] * v[2] + proj[13];
    let z = proj[2] * v[0] + proj[6] * v[1] + proj[10] * v[2] + proj[14];
    let cw = proj[3] * v[0] + proj[7] * v[1] + proj[11] * v[2] + proj[15];
    Sv { x: (x / cw * 0.5 + 0.5) * w, y: (0.5 - y / cw * 0.5) * h, z: z / cw, dark, weight: 1.0 / cw }
}

/// Keeps the part of a polygon in front of the near plane (view space looks down -z).
fn clip_near(poly: &[(V3, f32)]) -> Vec<(V3, f32)> {
    let lim = -NEAR * 1.0001;
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let ((a, da), (b, db)) = (poly[i], poly[(i + 1) % poly.len()]);
        let (ina, inb) = (a[2] <= lim, b[2] <= lim);
        if ina {
            out.push((a, da));
        }
        if ina != inb {
            let t = (lim - a[2]) / (b[2] - a[2]);
            out.push(([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, lim], da + (db - da) * t));
        }
    }
    out
}

/// Calls `hit(index, z, shade)` for every pixel centre of a `w` by `h` picture inside the triangle.
fn triangle(w: i32, h: i32, a: Sv, b: Sv, c: Sv, mut hit: impl FnMut(usize, f32, f32)) {
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() < 1e-9 {
            return;
        }
        let x0 = a.x.min(b.x).min(c.x).floor().max(0.0) as i32;
        let x1 = (a.x.max(b.x).max(c.x).ceil() as i32).min(w - 1);
        let y0 = a.y.min(b.y).min(c.y).floor().max(0.0) as i32;
        let y1 = (a.y.max(b.y).max(c.y).ceil() as i32).min(h - 1);
        let inv = 1.0 / area;
        for y in y0..=y1 {
            let py = y as f32 + 0.5;
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let w0 = ((b.x - px) * (c.y - py) - (b.y - py) * (c.x - px)) * inv;
                let w1 = ((c.x - px) * (a.y - py) - (c.y - py) * (a.x - px)) * inv;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let z = w0 * a.z + w1 * b.z + w2 * c.z;
                let k = [w0 * a.weight, w1 * b.weight, w2 * c.weight];
                let dark = (k[0] * a.dark + k[1] * b.dark + k[2] * c.dark) / (k[0] + k[1] + k[2]);
                hit((y * w + x) as usize, z, dark);
            }
        }
    }

/// Near-clips and fans a polygon in view space; the number of triangles drawn.
fn polygon(w: i32, h: i32, proj: &Mat4, poly: &[(V3, f32)], hit: &mut impl FnMut(usize, f32, f32)) -> usize {
        let poly = clip_near(poly);
        if poly.len() < 3 {
            return 0;
        }
        let s: Vec<Sv> = poly.iter().map(|&v| to_screen(proj, v, w as f32, h as f32)).collect();
        for i in 1..s.len() - 1 {
            triangle(w, h, s[0], s[i], s[i + 1], &mut *hit);
        }
        s.len() - 2
}

struct PartView {
    mv: Mat4,
    normals: [V3; 6],
}

fn view_normals(nm: &Mat4) -> [V3; 6] {
    let mut out = [[0.0; 3]; 6];
    for (f, face) in FACES.iter().enumerate() {
        let n = [face[0] as f32, face[1] as f32, face[2] as f32];
        out[f] = super::camera::normalize(super::camera::dir(nm, n));
    }
    out
}

/// The corners in view space with their shades, from the one the square is cut at.
fn facing(q: &Quad, pv: &PartView) -> Option<[(V3, f32); 4]> {
    let c: [(V3, f32); 4] = std::array::from_fn(|k| {
        let k = (k + q.look.cut()) % 4;
        (point(&pv.mv, q.corners[k]), q.look.shades[k] as f32)
    });
    let n = pv.normals[q.face as usize];
    // the eye is the origin: a face whose front points away from it can't be seen
    (super::camera::dot(n, c[0].0.map(|v| -v)) >= 0.0).then_some(c)
}

pub fn render(scene: &Scene, w: u32, h: u32) -> Picture {
    render_on(scene, w, h, false)
}

/// With `clear`, nothing is drawn behind the model and the picture keeps its alpha.
pub fn render_on(scene: &Scene, w: u32, h: u32, clear: bool) -> Picture {
    let t0 = std::time::Instant::now();
    let (w, h) = fit(w, h);
    let n = (w * h) as usize;
    let mut r = Raster { w: w as i32, h: h as i32, depth: vec![1.0; n], face: vec![0; n], dark: vec![0.0; n], color: vec![[0.0; 4]; n] };
    let proj = perspective(w as f32 / h as f32);
    let views: Vec<PartView> = scene
        .parts
        .iter()
        .map(|p| {
            let (mv, nm) = part_matrices(&scene.view, &p.model);
            PartView { mv, normals: view_normals(&nm) }
        })
        .collect();
    let mut triangles = 0;

    let t = (super::camera::FOV_DEG.to_radians() / 2.0).tan();
    let aspect = w as f32 / h as f32;
    let eye_of = |i: usize| {
        let (x, y) = ((i % w as usize) as f32 + 0.5, (i / w as usize) as f32 + 0.5);
        let d = [(x / w as f32 * 2.0 - 1.0) * t * aspect, (1.0 - y / h as f32 * 2.0) * t, -1.0];
        super::camera::normalize([-d[0], -d[1], -d[2]])
    };
    let brdf = scene.brdf.as_deref();
    let k = [scene.light.sun, scene.light.spec, scene.light.ambient];
    let paint = |q: &Quad, pi: usize, i: usize, dark: f32| {
        let l = q.look;
        let rgb = [16, 8, 0].map(|bit| ((l.rgb >> bit) & 255) as f32 / 255.0 * (1.0 - 0.075 * dark));
        shade(brdf, rgb, views[pi].normals[q.face as usize], scene.sun, eye_of(i), TILES[l.tile() as usize], l.glows(), l.opacity(), k)
    };
    for glass in [false, true] {
        r.face.fill(0);
        for (pi, part) in scene.parts.iter().enumerate() {
            let m = &part.mesh;
            let range = if glass { m.opaque..m.glass } else { 0..m.opaque };
            for (qi, q) in m.quads[range.clone()].iter().enumerate() {
                let Some(c) = facing(q, &views[pi]) else { continue };
                let id = ((pi as u32) << 20 | (range.start + qi) as u32) + 1;
                let (depth, face, darks) = (&mut r.depth, &mut r.face, &mut r.dark);
                let mut hit = |i: usize, z: f32, dark: f32| {
                    if z >= 0.0 && z < depth[i] {
                        depth[i] = z;
                        face[i] = id;
                        darks[i] = dark;
                    }
                };
                triangles += polygon(r.w, r.h, &proj, &c, &mut hit);
            }
        }
        for i in (0..n).filter(|&i| r.face[i] != 0) {
            let id = r.face[i] - 1;
            let pi = (id >> 20) as usize;
            let c = paint(&scene.parts[pi].mesh.quads[(id & 0xfffff) as usize], pi, i, r.dark[i]);
            if glass {
                blend(&mut r.color[i], c);
            } else {
                r.color[i] = [c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0), 1.0];
            }
        }
    }

    for &pi in &scene.glass {
        let m = &scene.parts[pi].mesh;
        for q in &m.quads[m.glass..] {
            let Some(c) = facing(q, &views[pi]) else { continue };
            let (depth, color) = (&r.depth, &mut r.color);
            let mut hit = |i: usize, z: f32, dark: f32| {
                if z >= 0.0 && z <= depth[i] {
                    blend(&mut color[i], paint(q, pi, i, dark));
                }
            };
            triangles += polygon(r.w, r.h, &proj, &c, &mut hit);
        }
    }

    for pass in [false, true] {
        for line in scene.lines.iter().filter(|l| l.depth == pass) {
            draw_line(&mut r, &proj, &scene.view, line, pass);
        }
    }

    let mut rgba = vec![0u8; n * 4];
    for i in 0..n {
        let (x, y) = ((i % w as usize) as f32 + 0.5, (i / w as usize) as f32 + 0.5);
        let c = r.color[i];
        if clear {
            let a = c[3].clamp(0.0, 1.0);
            for k in 0..3 {
                rgba[i * 4 + k] = srgb_byte(if a > 0.0 { c[k] / a } else { 0.0 });
            }
            rgba[i * 4 + 3] = srgb_byte(a);
            continue;
        }
        let bg = match scene.backdrop {
            Some(flat) => flat,
            None => [backdrop(x, y, w as f32, h as f32); 3],
        };
        for k in 0..3 {
            rgba[i * 4 + k] = srgb_byte(c[k] + bg[k] * (1.0 - c[3]));
        }
        rgba[i * 4 + 3] = 255;
    }
    Picture { width: w, height: h, rgba, key: scene.key, ms: t0.elapsed().as_secs_f32() * 1e3, triangles }
}

/// Premultiplied accumulation of a straight-alpha source, as the glass pipeline blends.
fn blend(dst: &mut [f32; 4], s: [f32; 4]) {
    let a = s[3].clamp(0.0, 1.0);
    for k in 0..3 {
        dst[k] = s[k].clamp(0.0, 1.0) * a + dst[k] * (1.0 - a);
    }
    dst[3] = a + dst[3] * (1.0 - a);
}

fn draw_line(r: &mut Raster, proj: &Mat4, view: &Mat4, l: &super::scene::Line, depth_test: bool) {
    let seg = clip_near(&[(point(view, l.a), 0.0), (point(view, l.b), 0.0)]);
    if seg.len() < 2 {
        return;
    }
    let (a, b) = (to_screen(proj, seg[0], r.w as f32, r.h as f32), to_screen(proj, seg[1], r.w as f32, r.h as f32));
    let steps = (b.x - a.x).abs().max((b.y - a.y).abs()).ceil().max(1.0) as i32;
    if steps > 16384 {
        return;
    }
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let (x, y) = ((a.x + (b.x - a.x) * t).floor() as i32, (a.y + (b.y - a.y) * t).floor() as i32);
        if x < 0 || y < 0 || x >= r.w || y >= r.h {
            continue;
        }
        let i = (y * r.w + x) as usize;
        let z = a.z + (b.z - a.z) * t;
        if depth_test && z > r.depth[i] + 2e-5 {
            continue;
        }
        blend(&mut r.color[i], l.rgba);
    }
}

/// Shrinks a size to the pixel budget, keeping its shape.
pub fn fit(w: u32, h: u32) -> (u32, u32) {
    let (w, h) = (w.max(1), h.max(1));
    let px = w as u64 * h as u64;
    if px <= MAX_PIXELS as u64 {
        return (w, h);
    }
    let k = (MAX_PIXELS as f64 / px as f64).sqrt();
    (((w as f64 * k) as u32).max(1), ((h as f64 * k) as u32).max(1))
}

#[cfg(test)]
mod tests {
    use super::super::camera::{Aabb, Camera};
    use super::super::mesh::{build, Voxels};
    use super::super::scene::{Part, Scene};
    use super::*;
    use std::sync::Arc;

    fn cube() -> Voxels {
        let mut v = Voxels::default();
        for x in 0..3 {
            for y in 0..3 {
                for z in 0..3 {
                    v.x.push(x);
                    v.y.push(y);
                    v.z.push(z);
                    v.rgb.push(0xff0000);
                    v.kind.push(0);
                    v.level.push(255);
                    v.spec.push(0);
                    v.live.push(true);
                }
            }
        }
        v
    }

    #[test]
    fn a_cube_covers_the_middle_and_shades_its_three_faces_apart() {
        let mesh = Arc::new(build(&cube(), true).0);
        let mut cam = Camera::default();
        cam.frame(&Aabb { min: [-0.5; 3], max: [2.5; 3] });
        let scene = Scene::new(vec![Part { mesh, model: super::super::camera::IDENTITY }], &cam, Arc::new(Vec::new()), None, false);
        let pic = render(&scene, 160, 100);
        let at = |x: u32, y: u32| {
            let o = ((y * 160 + x) * 4) as usize;
            [pic.rgba[o], pic.rgba[o + 1], pic.rgba[o + 2]]
        };
        assert_eq!(at(0, 0), [srgb_byte(backdrop(0.5, 0.5, 160.0, 100.0)); 3]);
        let centre = at(80, 50);
        assert!(centre[0] > 100 && centre[1] < 10, "{centre:?}");
        // the top is brighter than the sides: three distinct reds around the middle
        let mut reds: Vec<u8> = (0..100).flat_map(|y| (0..160).map(move |x| (x, y))).map(|(x, y)| at(x, y)).filter(|c| c[1] < 10 && c[0] > 60).map(|c| c[0]).collect();
        reds.sort();
        reds.dedup();
        assert!(reds.len() >= 3, "{reds:?}");
        // three visible faces after merging, two triangles each
        assert_eq!(pic.triangles, 6);
    }

    #[test]
    fn backdrops_and_the_clear_snapshot() {
        use super::super::scene::LightCtl;
        let mesh = Arc::new(build(&cube(), true).0);
        let mut cam = Camera::default();
        cam.frame(&Aabb { min: [-0.5; 3], max: [2.5; 3] });
        let part = || vec![Part { mesh: mesh.clone(), model: super::super::camera::IDENTITY }];
        let flat = Scene::lit(part(), &cam, Arc::new(Vec::new()), None, false, Default::default(), Some([0.2, 0.4, 0.6]));
        let pic = render(&flat, 160, 100);
        assert_eq!(&pic.rgba[..4], &[51, 102, 153, 255]);
        let clear = render_on(&flat, 160, 100, true);
        assert_eq!(clear.rgba[3], 0);
        let o = ((50 * 160 + 80) * 4) as usize;
        assert_eq!(clear.rgba[o + 3], 255);
        assert_eq!(&clear.rgba[o..o + 3], &pic.rgba[o..o + 3]);
        let dim = Scene::lit(part(), &cam, Arc::new(Vec::new()), None, false, LightCtl { intensity: 0.0, ..LightCtl::defaults() }.lighting(), None);
        let flat_lit = render(&dim, 160, 100);
        let reds: std::collections::HashSet<u8> = (0..100 * 160).map(|i| &flat_lit.rgba[i * 4..i * 4 + 3]).filter(|c| c[1] < 10 && c[0] > 60).map(|c| c[0]).collect();
        // with the sun off every face gets the same light
        assert_eq!(reds.len(), 1, "{reds:?}");
    }

    #[test]
    fn near_clipping_keeps_the_front_part() {
        let quad = [([-1.0, -1.0, -2.0], 0.0), ([1.0, -1.0, -2.0], 0.0), ([1.0, 1.0, 0.5], 1.0), ([-1.0, 1.0, 0.5], 1.0)];
        let c = clip_near(&quad);
        assert_eq!(c.len(), 4);
        assert!(c.iter().all(|v| v.0[2] <= -NEAR && v.1 < 1.0));
        assert_eq!(fit(4096, 4096), (1448, 1448));
    }
}
