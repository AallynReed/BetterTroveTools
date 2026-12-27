//! Trove's object lighting as the game runs it, in view space:
//!
//! lighting = sun * pow(max(N.L * 0.7 + 0.3, 0), 0.65) + brdf lobe * sun specular + ambient
//! colour   = voxel colour * mix(lighting, 1.2, glow)
//!
//! voxel.wgsl carries the same arithmetic; this copy shades the software view.

use super::camera::{add, dot, normalize, V3};

pub const SUN: f32 = 0.66;
pub const SUN_SPEC: f32 = 0.85;
pub const AMBIENT: f32 = 0.36;
pub const SUN_DIR: V3 = [0.7, 1.0, 0.55];

/// For each finish, its place in the atlas and how tight the highlight is, as the game has
/// them; the last one is for still liquids.
pub const TILES: [f32; 9] = [17.0 / 255.0 * 8.0, 57.0 / 255.0 * 8.0, 92.0 / 255.0 * 8.0, 110.0 / 255.0 * 8.0, 131.0 / 255.0 * 8.0, 187.0 / 255.0 * 8.0, 192.0 / 255.0 * 8.0, 224.0 / 255.0 * 8.0, 0.0];

/// The 4x2 atlas of baked specular lobes (textures/brdfmap.dds), rows top-down.
#[derive(Debug, Clone, PartialEq)]
pub struct Brdf {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Brdf {
    /// Bilinear with clamped edges, as the GPU sampler reads it.
    pub fn sample(&self, u: f32, v: f32) -> V3 {
        let (w, h) = (self.width as i32, self.height as i32);
        let x = u * w as f32 - 0.5;
        let y = v * h as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let px = |xi: i32, yi: i32| {
            let (xi, yi) = (xi.clamp(0, w - 1), yi.clamp(0, h - 1));
            let o = ((yi * w + xi) * 4) as usize;
            [self.rgba[o] as f32 / 255.0, self.rgba[o + 1] as f32 / 255.0, self.rgba[o + 2] as f32 / 255.0]
        };
        let (x0, y0) = (x0 as i32, y0 as i32);
        let (a, b, c, d) = (px(x0, y0), px(x0 + 1, y0), px(x0, y0 + 1), px(x0 + 1, y0 + 1));
        let mut out = [0.0; 3];
        for i in 0..3 {
            let top = a[i] + (b[i] - a[i]) * fx;
            let bottom = c[i] + (d[i] - c[i]) * fx;
            out[i] = top + (bottom - top) * fy;
        }
        out
    }
}

/// Lighting_BRDFSpecular: `tile` picks the lobe (0-3 bottom row, 4-7 top).
pub fn brdf(map: Option<&Brdf>, tile: f32, n: V3, l: V3, e: V3) -> V3 {
    let Some(map) = map else { return [0.0; 3] };
    let sel = (tile + 0.01).floor();
    let bias = tile - sel;
    let cell = [sel.rem_euclid(4.0), if 1.0 >= (tile + 0.01) / 4.0 { 1.0 } else { 0.0 }];
    let hv = normalize(add(e, l));
    let tx = ((dot(n, hv) / (1.0 - bias)) - bias / (1.0 - bias)).clamp(0.0078125, 0.9921875);
    let ty = dot(l, hv).clamp(0.00390625, 0.99609375);
    let s = map.sample((cell[0] + tx) * 0.25, (cell[1] + ty) * 0.5);
    let k = (dot(n, l) * 2.0 + 1.0).clamp(0.0, 1.0) * 1.5;
    [s[0] * k, s[1] * k, s[2] * k]
}

/// The default strengths: sun, sun specular, ambient.
#[cfg(test)]
pub const STRENGTH: [f32; 3] = [SUN, SUN_SPEC, AMBIENT];

/// The whole fragment: unit view-space normal, sun and eye; returns colour and alpha.
#[allow(clippy::too_many_arguments)]
pub fn shade(map: Option<&Brdf>, rgb: V3, n: V3, l: V3, e: V3, tile: f32, glow: bool, opacity: f32, k: [f32; 3]) -> [f32; 4] {
    let spec = brdf(map, tile, n, l, e).map(|c| c * k[1]);
    let wrap = (dot(n, l) * 0.7 + 0.3).max(0.0).powf(0.65);
    let mut out = [0.0; 4];
    for i in 0..3 {
        let lighting = k[0] * wrap + spec[i] + k[2];
        let lit = if glow { 1.2 } else { lighting };
        out[i] = rgb[i] * lit;
    }
    out[3] = spec[0].max(spec[1]).max(opacity.max(spec[2]));
    out
}

pub fn srgb_byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_face_turned_away_settles_at_the_wrap() {
        let l = normalize(SUN_DIR);
        let lit = shade(None, [1.0; 3], l, l, l, 0.0, false, 1.0, STRENGTH);
        assert!((lit[0] - (SUN + AMBIENT)).abs() < 1e-5);
        let away = shade(None, [1.0; 3], [-l[0], -l[1], -l[2]], l, l, 0.0, false, 1.0, STRENGTH);
        assert!((away[0] - AMBIENT).abs() < 1e-5);
        let side = shade(None, [0.5; 3], normalize([l[2], 0.0, -l[0]]), l, l, 0.0, false, 1.0, STRENGTH);
        assert!((side[0] - 0.5 * (SUN * 0.3f32.powf(0.65) + AMBIENT)).abs() < 1e-4);
        let glow = shade(None, [0.5; 3], l, l, l, 0.0, true, 1.0, STRENGTH);
        assert!((glow[0] - 0.6).abs() < 1e-6);
        let glass = shade(None, [1.0; 3], l, l, l, 0.0, false, 0.25, STRENGTH);
        assert_eq!(glass[3], 0.25);
    }

    #[test]
    fn tiles_pick_their_cell_of_the_atlas() {
        // the clamps are half a texel of a 128 by 256 tile, so nothing bleeds at that size
        let mut rgba = vec![0u8; 512 * 512 * 4];
        for (i, px) in rgba.chunks_mut(4).enumerate() {
            let (x, y) = (i % 512, i / 512);
            px[0] = (x / 128 + 4 * (1 - y / 256)) as u8 * 30;
            px[3] = 255;
        }
        let map = Brdf { width: 512, height: 512, rgba };
        let n = [0.0, 0.0, 1.0];
        for tile in 0..8u8 {
            let s = brdf(Some(&map), tile as f32, n, n, n);
            assert!((s[0] - (tile as f32 * 30.0 / 255.0) * 1.5).abs() < 0.02, "tile {tile}: {s:?}");
        }
    }
}
