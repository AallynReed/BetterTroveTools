//! Which voxel is under the cursor: the ray is taken into each part's own grid and walked
//! cell by cell until it enters an occupied one. The first occupied cell is always entered
//! through a drawn face, so this agrees with raycasting the mesh, and the face it came in
//! through is the normal an Add builds out from.

use super::camera::{dir, invert, point, Aabb, Mat4, V3};
use super::mesh::Occupancy;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub part: usize,
    pub cell: [i32; 3],
    pub normal: [i32; 3],
    /// Along the world ray, comparable between parts.
    pub t: f32,
    /// An empty cell of the slice's bare plane, not a voxel.
    pub on_plane: bool,
}

/// `castPlane`: where the ray crosses the slice plane in the part's grid, facing the camera.
pub fn plane(matrix: &Mat4, origin: V3, d: V3, axis: usize, at: i32) -> Option<Hit> {
    let inv = invert(matrix)?;
    let (o, d) = (point(&inv, origin), dir(&inv, d));
    if d[axis].abs() < 1e-9 {
        return None;
    }
    let t = (at as f32 - o[axis]) / d[axis];
    if t < 0.0 {
        return None;
    }
    let mut cell = [0; 3];
    for a in 0..3 {
        cell[a] = if a == axis { at } else { (o[a] + d[a] * t).round() as i32 };
    }
    let mut normal = [0; 3];
    normal[axis] = if d[axis] > 0.0 { -1 } else { 1 };
    let world = super::camera::sub(point(matrix, std::array::from_fn(|k| o[k] + d[k] * t)), origin);
    Some(Hit { part: 0, cell, normal, t: super::camera::dot(world, world).sqrt(), on_plane: true })
}

pub struct Target<'a> {
    pub occ: &'a Occupancy,
    /// The voxels' own box, in the part's grid (voxel centres plus and minus half).
    pub bounds: Aabb,
    pub matrix: Mat4,
    /// Only cells with this coordinate on this axis count: the slice.
    pub only: Option<(usize, i32)>,
}

/// The nearest hit over every target.
pub fn pick(targets: &[Target], origin: V3, d: V3) -> Option<Hit> {
    let mut best: Option<Hit> = None;
    for (i, tg) in targets.iter().enumerate() {
        let Some(inv) = invert(&tg.matrix) else { continue };
        if let Some((cell, normal, t)) = walk(tg.occ, &tg.bounds, point(&inv, origin), dir(&inv, d), tg.only) {
            if best.is_none_or(|b| t < b.t) {
                best = Some(Hit { part: i, cell, normal, t, on_plane: false });
            }
        }
    }
    best
}

/// Amanatides and Woo through cells `floor(p + 0.5)`.
pub fn walk(occ: &Occupancy, bounds: &Aabb, o: V3, d: V3, only: Option<(usize, i32)>) -> Option<([i32; 3], [i32; 3], f32)> {
    if bounds.is_empty() {
        return None;
    }
    let (mut t0, mut t1) = (0.0f32, f32::INFINITY);
    let mut enter_axis = None;
    for a in 0..3 {
        if d[a].abs() < 1e-12 {
            if o[a] < bounds.min[a] || o[a] > bounds.max[a] {
                return None;
            }
            continue;
        }
        let (mut lo, mut hi) = ((bounds.min[a] - o[a]) / d[a], (bounds.max[a] - o[a]) / d[a]);
        if lo > hi {
            std::mem::swap(&mut lo, &mut hi);
        }
        if lo > t0 {
            t0 = lo;
            enter_axis = Some(a);
        }
        t1 = t1.min(hi);
    }
    if t0 > t1 {
        return None;
    }
    let p = [o[0] + d[0] * t0, o[1] + d[1] * t0, o[2] + d[2] * t0];
    let mut cell = [0i32; 3];
    let mut step = [0i32; 3];
    let mut next = [f32::INFINITY; 3];
    let mut delta = [f32::INFINITY; 3];
    for a in 0..3 {
        let q = p[a] + 0.5;
        let mut c = q.floor() as i32;
        if Some(a) == enter_axis && d[a] < 0.0 && (q - q.round()).abs() < 1e-4 {
            c = q.round() as i32 - 1;
        }
        cell[a] = c;
        if d[a] > 0.0 {
            step[a] = 1;
            next[a] = t0 + ((c as f32 + 0.5) - p[a]) / d[a];
            delta[a] = 1.0 / d[a];
        } else if d[a] < 0.0 {
            step[a] = -1;
            next[a] = t0 + ((c as f32 - 0.5) - p[a]) / d[a];
            delta[a] = -1.0 / d[a];
        }
    }
    let mut normal = [0i32; 3];
    if let Some(a) = enter_axis {
        normal[a] = -step[a];
    }
    let mut t = t0;
    for _ in 0..20_000 {
        if t > t1 + 1e-4 {
            return None;
        }
        if occ.get(cell).is_some() && only.is_none_or(|(a, v)| cell[a] == v) {
            return Some((cell, normal, t));
        }
        let a = if next[0] < next[1] && next[0] < next[2] { 0 } else if next[1] < next[2] { 1 } else { 2 };
        if !next[a].is_finite() {
            return None;
        }
        t = next[a];
        next[a] += delta[a];
        cell[a] += step[a];
        normal = [0; 3];
        normal[a] = -step[a];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::camera::{mul, scaling, translation, IDENTITY};
    use super::super::mesh::{Occupancy, Voxels};
    use super::*;

    fn occ(cells: &[[i32; 3]]) -> (Occupancy, Aabb) {
        let mut v = Voxels::default();
        let mut b = Aabb::default();
        for c in cells {
            v.x.push(c[0]);
            v.y.push(c[1]);
            v.z.push(c[2]);
            v.rgb.push(0);
            v.kind.push(0);
            v.level.push(255);
            v.spec.push(0);
            v.live.push(true);
            b.add([c[0] as f32 - 0.5, c[1] as f32 - 0.5, c[2] as f32 - 0.5]);
            b.add([c[0] as f32 + 0.5, c[1] as f32 + 0.5, c[2] as f32 + 0.5]);
        }
        (Occupancy::build(&v), b)
    }

    #[test]
    fn straight_on_hits_the_near_face() {
        let (o, b) = occ(&[[0, 0, 0], [1, 0, 0], [2, 0, 0]]);
        let hit = walk(&o, &b, [-10.0, 0.1, 0.2], [1.0, 0.0, 0.0], None).unwrap();
        assert_eq!(hit.0, [0, 0, 0]);
        assert_eq!(hit.1, [-1, 0, 0]);
        assert!((hit.2 - 9.5).abs() < 1e-5);
        let back = walk(&o, &b, [10.0, 0.1, 0.2], [-1.0, 0.0, 0.0], None).unwrap();
        assert_eq!((back.0, back.1), ([2, 0, 0], [1, 0, 0]));
    }

    #[test]
    fn walks_through_gaps_and_misses() {
        let (o, b) = occ(&[[0, 0, 0], [3, 3, 0]]);
        let d = super::super::camera::normalize([1.0, 1.0, 0.0]);
        let hit = walk(&o, &b, [1.0, 1.0, 0.0], d, None).unwrap();
        assert_eq!(hit.0, [3, 3, 0]);
        assert!(walk(&o, &b, [0.0, 0.0, 5.0], [1.0, 0.0, 0.0], None).is_none());
    }

    #[test]
    fn diagonal_from_above_enters_the_top_face() {
        let (o, b) = occ(&[[0, 0, 0], [1, 0, 0], [0, 0, 1], [1, 0, 1]]);
        let d = super::super::camera::normalize([0.3, -1.0, 0.2]);
        let hit = walk(&o, &b, [0.0, 3.0, 0.0], d, None).unwrap();
        assert_eq!(hit.1, [0, 1, 0]);
        assert_eq!(hit.0[1], 0);
    }

    #[test]
    fn a_slice_hides_cells_and_its_plane_catches_the_rest() {
        let (o, b) = occ(&[[0, 0, 0], [1, 0, 0], [2, 0, 0]]);
        let hit = walk(&o, &b, [-10.0, 0.1, 0.2], [1.0, 0.0, 0.0], Some((0, 2))).unwrap();
        assert_eq!(hit.0, [2, 0, 0]);
        let p = plane(&IDENTITY, [4.2, 10.0, -0.8], [0.0, -1.0, 0.0], 1, 3).unwrap();
        assert_eq!((p.cell, p.normal, p.on_plane), ([4, 3, -1], [0, 1, 0], true));
        assert!((p.t - 7.0).abs() < 1e-5);
        assert!(plane(&IDENTITY, [0.0, 10.0, 0.0], [0.0, 1.0, 0.0], 1, 3).is_none());
    }

    #[test]
    fn nearest_part_wins_through_its_matrix() {
        let (a, ab) = occ(&[[0, 0, 0]]);
        let (b, bb) = occ(&[[0, 0, 0]]);
        let near = Target { occ: &b, bounds: bb, matrix: mul(&translation(0.0, 0.0, 5.0), &scaling(0.5)), only: None };
        let far = Target { occ: &a, bounds: ab, matrix: IDENTITY, only: None };
        let hit = pick(&[far, near], [0.0, 0.0, 20.0], [0.0, 0.0, -1.0]).unwrap();
        assert_eq!(hit.part, 1);
        assert!((hit.t - 14.75).abs() < 1e-4, "{}", hit.t);
        assert_eq!(hit.normal, [0, 0, 1]);
    }
}
