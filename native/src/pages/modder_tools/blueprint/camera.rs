//! The turntable camera of web/js/modder_tools/blueprint_editor/voxel_scene.js, and the
//! small column-major matrix maths every back end shares.

pub type V3 = [f32; 3];
pub type Mat4 = [f32; 16];

pub const IDENTITY: Mat4 = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

pub const FOV_DEG: f32 = 42.0;
pub const NEAR: f32 = 0.1;
pub const FAR: f32 = 8000.0;

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn normalize(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 {
        scale(a, 1.0 / l)
    } else {
        a
    }
}

pub fn mul(a: &Mat4, b: &Mat4) -> Mat4 {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            o[c * 4 + r] = (0..4).map(|k| a[k * 4 + r] * b[c * 4 + k]).sum();
        }
    }
    o
}

pub fn point(m: &Mat4, p: V3) -> V3 {
    [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]]
}

pub fn dir(m: &Mat4, p: V3) -> V3 {
    [m[0] * p[0] + m[4] * p[1] + m[8] * p[2], m[1] * p[0] + m[5] * p[1] + m[9] * p[2], m[2] * p[0] + m[6] * p[1] + m[10] * p[2]]
}

/// `point` followed by the perspective divide; `w` is returned for clipping.
#[cfg_attr(not(test), allow(dead_code))]
pub fn project(m: &Mat4, p: V3) -> ([f32; 3], f32) {
    let x = m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12];
    let y = m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13];
    let z = m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14];
    let w = m[3] * p[0] + m[7] * p[1] + m[11] * p[2] + m[15];
    ([x / w, y / w, z / w], w)
}

pub fn scaling(s: f32) -> Mat4 {
    [s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, s, 0.0, 0.0, 0.0, 0.0, 1.0]
}

pub fn translation(x: f32, y: f32, z: f32) -> Mat4 {
    [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
}

/// Position plus quaternion `xyzw`, as three.js composes them.
pub fn compose(p: V3, q: [f32; 4]) -> Mat4 {
    let [x, y, z, w] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let (xx, xy, xz) = (x * x2, x * y2, x * z2);
    let (yy, yz, zz) = (y * y2, y * z2, z * z2);
    let (wx, wy, wz) = (w * x2, w * y2, w * z2);
    [1.0 - (yy + zz), xy + wz, xz - wy, 0.0, xy - wz, 1.0 - (xx + zz), yz + wx, 0.0, xz + wy, yz - wx, 1.0 - (xx + yy), 0.0, p[0], p[1], p[2], 1.0]
}

pub fn invert(m: &Mat4) -> Option<Mat4> {
    let mut inv = [0.0f32; 16];
    inv[0] = m[5] * m[10] * m[15] - m[5] * m[11] * m[14] - m[9] * m[6] * m[15] + m[9] * m[7] * m[14] + m[13] * m[6] * m[11] - m[13] * m[7] * m[10];
    inv[4] = -m[4] * m[10] * m[15] + m[4] * m[11] * m[14] + m[8] * m[6] * m[15] - m[8] * m[7] * m[14] - m[12] * m[6] * m[11] + m[12] * m[7] * m[10];
    inv[8] = m[4] * m[9] * m[15] - m[4] * m[11] * m[13] - m[8] * m[5] * m[15] + m[8] * m[7] * m[13] + m[12] * m[5] * m[11] - m[12] * m[7] * m[9];
    inv[12] = -m[4] * m[9] * m[14] + m[4] * m[10] * m[13] + m[8] * m[5] * m[14] - m[8] * m[6] * m[13] - m[12] * m[5] * m[10] + m[12] * m[6] * m[9];
    inv[1] = -m[1] * m[10] * m[15] + m[1] * m[11] * m[14] + m[9] * m[2] * m[15] - m[9] * m[3] * m[14] - m[13] * m[2] * m[11] + m[13] * m[3] * m[10];
    inv[5] = m[0] * m[10] * m[15] - m[0] * m[11] * m[14] - m[8] * m[2] * m[15] + m[8] * m[3] * m[14] + m[12] * m[2] * m[11] - m[12] * m[3] * m[10];
    inv[9] = -m[0] * m[9] * m[15] + m[0] * m[11] * m[13] + m[8] * m[1] * m[15] - m[8] * m[3] * m[13] - m[12] * m[1] * m[11] + m[12] * m[3] * m[9];
    inv[13] = m[0] * m[9] * m[14] - m[0] * m[10] * m[13] - m[8] * m[1] * m[14] + m[8] * m[2] * m[13] + m[12] * m[1] * m[10] - m[12] * m[2] * m[9];
    inv[2] = m[1] * m[6] * m[15] - m[1] * m[7] * m[14] - m[5] * m[2] * m[15] + m[5] * m[3] * m[14] + m[13] * m[2] * m[7] - m[13] * m[3] * m[6];
    inv[6] = -m[0] * m[6] * m[15] + m[0] * m[7] * m[14] + m[4] * m[2] * m[15] - m[4] * m[3] * m[14] - m[12] * m[2] * m[7] + m[12] * m[3] * m[6];
    inv[10] = m[0] * m[5] * m[15] - m[0] * m[7] * m[13] - m[4] * m[1] * m[15] + m[4] * m[3] * m[13] + m[12] * m[1] * m[7] - m[12] * m[3] * m[5];
    inv[14] = -m[0] * m[5] * m[14] + m[0] * m[6] * m[13] + m[4] * m[1] * m[14] - m[4] * m[2] * m[13] - m[12] * m[1] * m[6] + m[12] * m[2] * m[5];
    inv[3] = -m[1] * m[6] * m[11] + m[1] * m[7] * m[10] + m[5] * m[2] * m[11] - m[5] * m[3] * m[10] - m[9] * m[2] * m[7] + m[9] * m[3] * m[6];
    inv[7] = m[0] * m[6] * m[11] - m[0] * m[7] * m[10] - m[4] * m[2] * m[11] + m[4] * m[3] * m[10] + m[8] * m[2] * m[7] - m[8] * m[3] * m[6];
    inv[11] = -m[0] * m[5] * m[11] + m[0] * m[7] * m[9] + m[4] * m[1] * m[11] - m[4] * m[3] * m[9] - m[8] * m[1] * m[7] + m[8] * m[3] * m[5];
    inv[15] = m[0] * m[5] * m[10] - m[0] * m[6] * m[9] - m[4] * m[1] * m[10] + m[4] * m[2] * m[9] + m[8] * m[1] * m[6] - m[8] * m[2] * m[5];
    let det = m[0] * inv[0] + m[1] * inv[4] + m[2] * inv[8] + m[3] * inv[12];
    if det.abs() < 1e-20 {
        return None;
    }
    let d = 1.0 / det;
    Some(inv.map(|v| v * d))
}

/// A 0..1 depth perspective, as wgpu clips; x and y match three.js.
pub fn perspective(aspect: f32) -> Mat4 {
    let f = 1.0 / (FOV_DEG.to_radians() / 2.0).tan();
    let mut m = [0.0; 16];
    m[0] = f / aspect;
    m[5] = f;
    m[10] = FAR / (NEAR - FAR);
    m[11] = -1.0;
    m[14] = NEAR * FAR / (NEAR - FAR);
    m
}

/// A world box, empty until something is added.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Aabb {
    pub min: V3,
    pub max: V3,
}

impl Default for Aabb {
    fn default() -> Self {
        Aabb { min: [f32::INFINITY; 3], max: [f32::NEG_INFINITY; 3] }
    }
}

impl Aabb {
    pub fn is_empty(&self) -> bool {
        self.min[0] > self.max[0]
    }

    pub fn add(&mut self, p: V3) {
        for i in 0..3 {
            self.min[i] = self.min[i].min(p[i]);
            self.max[i] = self.max[i].max(p[i]);
        }
    }

    pub fn union(&mut self, o: &Aabb) {
        if !o.is_empty() {
            self.add(o.min);
            self.add(o.max);
        }
    }

    /// This box as `m` places it, boxed again.
    pub fn transformed(&self, m: &Mat4) -> Aabb {
        let mut out = Aabb::default();
        if self.is_empty() {
            return out;
        }
        for c in 0..8 {
            let p = [if c & 1 == 0 { self.min[0] } else { self.max[0] }, if c & 2 == 0 { self.min[1] } else { self.max[1] }, if c & 4 == 0 { self.min[2] } else { self.max[2] }];
            out.add(point(m, p));
        }
        out
    }

    pub fn center(&self) -> V3 {
        scale(add(self.min, self.max), 0.5)
    }

    pub fn size(&self) -> V3 {
        sub(self.max, self.min)
    }
}

/// The view: a pivot the model spins about, spherical angles, and a pan kept in camera space
/// so the model holds its place on screen while it turns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub pivot: V3,
    pub radius: f32,
    pub theta: f32,
    pub phi: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub model_r: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { pivot: [0.0; 3], radius: 2.1, theta: std::f32::consts::PI * 0.27, phi: std::f32::consts::PI * 0.36, pan_x: 0.0, pan_y: 0.0, model_r: 1.0 }
    }
}

pub struct Basis {
    pub eye: V3,
    pub right: V3,
    pub up: V3,
    /// From the target towards the eye.
    pub back: V3,
}

impl Camera {
    /// Frames a box the way `rebuild(.., false)` and `frameAll` do, keeping the angles.
    pub fn frame(&mut self, b: &Aabb) {
        let size = b.size();
        let r = size[0].max(size[1]).max(size[2]);
        self.model_r = if r > 0.0 && r.is_finite() { r } else { 1.0 };
        self.pivot = if b.is_empty() { [0.0; 3] } else { b.center() };
        self.radius = self.model_r * 2.1;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
    }

    pub fn basis(&self) -> Basis {
        let (t, p) = (self.theta, self.phi);
        let back = [p.sin() * t.sin(), p.cos(), p.sin() * t.cos()];
        let right = normalize(cross([0.0, 1.0, 0.0], back));
        let up = cross(back, right);
        let target = add(add(self.pivot, scale(right, self.pan_x)), scale(up, self.pan_y));
        Basis { eye: add(target, scale(back, self.radius)), right, up, back }
    }

    /// The world to view matrix of a camera at `eye` looking at `target`, up +Y.
    pub fn view(&self) -> Mat4 {
        let b = self.basis();
        let (x, y, z, e) = (b.right, b.up, b.back, b.eye);
        [x[0], y[0], z[0], 0.0, x[1], y[1], z[1], 0.0, x[2], y[2], z[2], 0.0, -dot(x, e), -dot(y, e), -dot(z, e), 1.0]
    }

    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.theta -= dx * 0.01;
        self.phi = (self.phi - dy * 0.01).clamp(0.04, std::f32::consts::PI - 0.04);
    }

    /// `depth`: how far in front of the camera the grabbed point is; the radius if nothing was grabbed.
    pub fn pan(&mut self, dx: f32, dy: f32, height: f32, depth: Option<f32>) {
        let d = depth.unwrap_or(self.radius).max(1e-6);
        let s = 2.0 * d * (FOV_DEG.to_radians() / 2.0).tan() / height.max(1.0);
        self.pan_x -= dx * s;
        self.pan_y += dy * s;
    }

    pub fn zoom(&mut self, f: f32) {
        self.radius = (self.radius * f).clamp(self.model_r * 0.2, self.model_r * 9.0);
    }

    /// One wheel notch; positive is towards the user, which zooms in.
    pub fn wheel(&mut self, lines: f32) {
        if lines != 0.0 {
            self.zoom(if lines < 0.0 { 1.12 } else { 0.89 });
        }
    }

    /// The world ray under a point of a `w` by `h` stage: origin and unit direction.
    pub fn ray(&self, px: f32, py: f32, w: f32, h: f32) -> (V3, V3) {
        let b = self.basis();
        let nx = (px / w.max(1.0)) * 2.0 - 1.0;
        let ny = -(py / h.max(1.0)) * 2.0 + 1.0;
        let t = (FOV_DEG.to_radians() / 2.0).tan();
        let aspect = w.max(1.0) / h.max(1.0);
        let d = add(add(scale(b.right, nx * t * aspect), scale(b.up, ny * t)), scale(b.back, -1.0));
        (b.eye, normalize(d))
    }

    /// How far along the view direction a world point is.
    pub fn depth_of(&self, p: V3) -> f32 {
        let b = self.basis();
        dot(sub(p, b.eye), scale(b.back, -1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3 * (1.0 + b.abs())
    }

    #[test]
    fn inverse_round_trips() {
        let m = mul(&compose([1.0, 2.0, 3.0], normalize4([0.2, 0.3, 0.1, 0.9])), &scaling(0.25));
        let i = invert(&m).unwrap();
        let id = mul(&m, &i);
        for (a, b) in id.iter().zip(IDENTITY.iter()) {
            assert!(close(*a, *b), "{id:?}");
        }
    }

    fn normalize4(q: [f32; 4]) -> [f32; 4] {
        let l = q.iter().map(|v| v * v).sum::<f32>().sqrt();
        q.map(|v| v / l)
    }

    #[test]
    fn default_camera_matches_three() {
        let mut c = Camera::default();
        let b = Aabb { min: [-0.5, -0.5, -0.5], max: [9.5, 5.5, 3.5] };
        c.frame(&b);
        assert!(close(c.radius, 21.0));
        let e = c.basis().eye;
        let want = [4.5 + 21.0 * (0.36f32 * std::f32::consts::PI).sin() * (0.27f32 * std::f32::consts::PI).sin(), 2.5 + 21.0 * (0.36f32 * std::f32::consts::PI).cos(), 1.5 + 21.0 * (0.36f32 * std::f32::consts::PI).sin() * (0.27f32 * std::f32::consts::PI).cos()];
        for i in 0..3 {
            assert!(close(e[i], want[i]), "{e:?} {want:?}");
        }
        let v = c.view();
        let p = point(&v, c.pivot);
        assert!(p[0].abs() < 1e-4 && p[1].abs() < 1e-4 && close(p[2], -21.0));
    }

    /// Numbers printed by three.min.js under Node for the same orbited, panned camera.
    #[test]
    fn agrees_with_three() {
        let mut c = Camera { pivot: [4.5, 2.5, 1.5], radius: 21.0, ..Camera::default() };
        c.orbit(37.0, -12.0);
        c.pan_x = 1.25;
        c.pan_y = -0.75;
        let e = c.basis().eye;
        for (a, b) in e.iter().zip([14.89259, 8.3904, 18.83269]) {
            assert!(close(*a, b), "{e:?}");
        }
        let vp = mul(&perspective(800.0 / 500.0), &c.view());
        for (p, want) in [([0.0, 0.0, 0.0], [-0.29645, -0.05763]), ([9.0, 5.0, 3.0], [0.19699, 0.31497]), ([-2.0, 7.0, 1.0], [-0.48395, 0.69578])] {
            let (ndc, _) = project(&vp, p);
            assert!((ndc[0] - want[0]).abs() < 1e-4 && (ndc[1] - want[1]).abs() < 1e-4, "{p:?} {ndc:?}");
        }
        let (_, d) = c.ray(520.0, 362.5, 800.0, 500.0);
        for (a, b) in d.iter().zip([-0.24074, -0.46381, -0.8526]) {
            assert!((a - b).abs() < 1e-4, "{d:?}");
        }
    }

    #[test]
    fn centre_ray_hits_the_pivot() {
        let mut c = Camera::default();
        c.frame(&Aabb { min: [0.0; 3], max: [2.0; 3] });
        c.orbit(37.0, -12.0);
        let (o, d) = c.ray(400.0, 250.0, 800.0, 500.0);
        let to = sub(c.pivot, o);
        let along = dot(to, d);
        let miss = sub(to, scale(d, along));
        assert!(dot(miss, miss).sqrt() < 1e-4);
        assert!(close(c.depth_of(c.pivot), c.radius));
    }

    #[test]
    fn ray_lands_where_the_projection_puts_the_point() {
        let mut c = Camera::default();
        c.frame(&Aabb { min: [-3.0, 0.0, -1.0], max: [5.0, 4.0, 2.0] });
        c.orbit(-80.0, 30.0);
        c.pan(15.0, -9.0, 500.0, None);
        let (w, h) = (900.0, 500.0);
        let vp = mul(&perspective(w / h), &c.view());
        let target = [2.0, 3.0, 1.5];
        let (ndc, _) = project(&vp, target);
        assert!((0.0..=1.0).contains(&ndc[2]));
        let (px, py) = ((ndc[0] + 1.0) / 2.0 * w, (1.0 - ndc[1]) / 2.0 * h);
        let (o, d) = c.ray(px, py, w, h);
        let to = sub(target, o);
        let miss = sub(to, scale(d, dot(to, d)));
        assert!(dot(miss, miss).sqrt() < 1e-3, "{miss:?}");
    }

    #[test]
    fn zoom_and_phi_clamp() {
        let mut c = Camera::default();
        c.frame(&Aabb { min: [0.0; 3], max: [1.0; 3] });
        for _ in 0..100 {
            c.wheel(1.0);
        }
        assert!(close(c.radius, 0.2));
        for _ in 0..100 {
            c.wheel(-1.0);
        }
        assert!(close(c.radius, 9.0));
        c.orbit(0.0, 10000.0);
        assert!(close(c.phi, 0.04));
    }
}
