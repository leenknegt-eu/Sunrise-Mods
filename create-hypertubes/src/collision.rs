//! The volume a tube curve occupies: turned into the `tube_path` filler blocks
//! (upstream `TubeFiller`) and into their collision boxes (upstream
//! `TubeCollision`).
//!
//! Everything here is pure: the level-facing half lives in [`crate::blocks`] and
//! [`crate::block_entities`].

use crate::math::Vec3d;
use std::collections::BTreeSet;

/// Upstream `TubeCollision.TUBE_HALF`: the tube's half-width.
pub const TUBE_HALF: f64 = 0.5;
const STEP: f64 = 0.25;

/// A polyline through sampled Bezier points, with cumulative lengths.
#[derive(Clone, Debug)]
pub struct Polyline {
    points: Vec<Vec3d>,
    cumulative: Vec<f64>,
    length: f64,
}

impl Polyline {
    pub fn of(points: Vec<Vec3d>) -> Self {
        let mut cumulative = vec![0.0; points.len()];
        let mut total = 0.0;
        for i in 1..points.len() {
            total += points[i].distance_to(points[i - 1]);
            cumulative[i] = total;
        }
        Self {
            points,
            cumulative,
            length: total,
        }
    }

    pub fn length(&self) -> f64 {
        self.length
    }

    /// `Polyline.positionAt`: the point `d` blocks along the path.
    pub fn position_at(&self, d: f64) -> Vec3d {
        if d <= 0.0 {
            return self.points[0];
        }
        if d >= self.length {
            return self.points[self.points.len() - 1];
        }
        let i = self.segment_index(d);
        let seg_start = self.cumulative[i];
        let seg_length = self.cumulative[i + 1] - seg_start;
        let t = if seg_length < 1.0e-9 {
            0.0
        } else {
            (d - seg_start) / seg_length
        };
        self.points[i].lerp(self.points[i + 1], t)
    }

    /// `Polyline.tangentAt`: a forward difference normalised.
    pub fn tangent_at(&self, d: f64) -> Vec3d {
        let h = 0.05;
        let a = self.position_at((d - h).max(0.0));
        let b = self.position_at((d + h).min(self.length));
        let tangent = b.subtract(a);
        if tangent.length_squared() < 1.0e-9 {
            Vec3d::new(0.0, 0.0, 1.0)
        } else {
            tangent.normalize()
        }
    }

    fn segment_index(&self, d: f64) -> usize {
        let mut lo = 0usize;
        let mut hi = self.points.len() - 1;
        while lo < hi {
            let mid = (lo + hi) >> 1;
            if self.cumulative[mid + 1] < d {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo.min(self.points.len() - 2)
    }
}

fn steps(path: &Polyline) -> usize {
    ((path.length() / STEP).round() as usize).max(1)
}

fn distance(path: &Polyline, index: usize, steps: usize) -> f64 {
    path.length() * index as f64 / steps as f64
}

fn floor_i32(value: f64) -> i32 {
    if value.is_nan() {
        return 0;
    }
    let floored = value.floor();
    if floored >= i32::MAX as f64 {
        i32::MAX
    } else if floored <= i32::MIN as f64 {
        i32::MIN
    } else {
        floored as i32
    }
}

fn containing(point: Vec3d) -> [i32; 3] {
    [floor_i32(point.x), floor_i32(point.y), floor_i32(point.z)]
}

/// `TubeCollision.occupied`: blocks the centre line crosses, endpoints excluded.
pub fn occupied(points: &[Vec3d]) -> Vec<[i32; 3]> {
    if points.len() < 2 {
        return Vec::new();
    }
    let path = Polyline::of(points.to_vec());
    let mut crossed = Vec::new();
    let mut seen = BTreeSet::new();
    let steps = steps(&path);
    for i in 0..=steps {
        let pos = containing(path.position_at(distance(&path, i, steps)));
        if seen.insert(pos) {
            crossed.push(pos);
        }
    }
    let first = containing(points[0]);
    let last = containing(points[points.len() - 1]);
    crossed.retain(|pos| *pos != first && *pos != last);
    crossed
}

/// `TubeCollision.occupiedVolume`: blocks the swept tube volume overlaps,
/// endpoints excluded.
pub fn occupied_volume(points: &[Vec3d]) -> Vec<[i32; 3]> {
    if points.len() < 2 {
        return Vec::new();
    }
    let path = Polyline::of(points.to_vec());
    let mut crossed = Vec::new();
    let mut seen = BTreeSet::new();
    let steps = steps(&path);
    for i in 0..steps {
        let bounds = segment_box(
            &path,
            distance(&path, i, steps),
            distance(&path, i + 1, steps),
        );
        add_blocks_overlapping(&mut seen, bounds);
    }
    let first = containing(points[0]);
    let last = containing(points[points.len() - 1]);
    crossed.extend(seen.into_iter().filter(|pos| *pos != first && *pos != last));
    crossed
}

/// Which curve of a list owns `filler`: the first whose swept volume contains
/// it, else the first curve (upstream `TubeFiller.ownerBezier`'s fallback).
pub fn owning_curve(curves: &[Vec<Vec3d>], filler: [i32; 3]) -> Option<usize> {
    let mut fallback = None;
    for (index, points) in curves.iter().enumerate() {
        fallback.get_or_insert(index);
        if occupied_volume(points).contains(&filler) {
            return Some(index);
        }
    }
    fallback
}

fn add_blocks_overlapping(out: &mut BTreeSet<[i32; 3]>, bounds: [f64; 6]) {
    let x0 = floor_i32(bounds[0]);
    let x1 = floor_i32(bounds[3] - 1.0e-6);
    let y0 = floor_i32(bounds[1]);
    let y1 = floor_i32(bounds[4] - 1.0e-6);
    let z0 = floor_i32(bounds[2]);
    let z1 = floor_i32(bounds[5] - 1.0e-6);
    for x in x0..=x1 {
        for y in y0..=y1 {
            for z in z0..=z1 {
                out.insert([x, y, z]);
            }
        }
    }
}

/// `TubeCollision.crossSectionCorners`: the four corners of the tube's square
/// cross-section at `distance` along the path.
pub fn cross_section_corners(path: &Polyline, distance: f64) -> [Vec3d; 4] {
    let centre = path.position_at(distance);
    let tangent = path.tangent_at(distance);
    let up = up_orthogonal_to(tangent);
    let right = up.cross(tangent);
    let side = right.scale(TUBE_HALF);
    let vert = up.scale(TUBE_HALF);
    [
        centre.add(side).add(vert),
        centre.subtract(side).add(vert),
        centre.subtract(side).subtract(vert),
        centre.add(side).subtract(vert),
    ]
}

/// `TubeCollision.boxes`: the part of the swept volume inside block `pos`, as
/// block-local boxes.
pub fn boxes(points: &[Vec3d], pos: [i32; 3]) -> Vec<[f64; 6]> {
    if points.len() < 2 {
        return Vec::new();
    }
    let path = Polyline::of(points.to_vec());
    let steps = steps(&path);
    let mut out = Vec::new();
    for i in 0..steps {
        let from = distance(&path, i, steps);
        let to = distance(&path, i + 1, steps);
        if let Some(local) = clip_to_block(segment_box(&path, from, to), pos) {
            out.push(local);
        }
    }
    out
}

fn segment_box(path: &Polyline, from: f64, to: f64) -> [f64; 6] {
    let mut extent = [
        f64::INFINITY,
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    expand_cross_section(&mut extent, path, from);
    expand_cross_section(&mut extent, path, to);
    extent
}

fn expand_cross_section(extent: &mut [f64; 6], path: &Polyline, distance: f64) {
    let centre = path.position_at(distance);
    let tangent = path.tangent_at(distance);
    let up = up_orthogonal_to(tangent);
    let right = up.cross(tangent);
    for side in [-1.0, 1.0] {
        let across = centre.add(right.scale(side * TUBE_HALF));
        expand_point(extent, across.add(up.scale(TUBE_HALF)));
        expand_point(extent, across.subtract(up.scale(TUBE_HALF)));
    }
}

fn expand_point(extent: &mut [f64; 6], point: Vec3d) {
    extent[0] = extent[0].min(point.x);
    extent[1] = extent[1].min(point.y);
    extent[2] = extent[2].min(point.z);
    extent[3] = extent[3].max(point.x);
    extent[4] = extent[4].max(point.y);
    extent[5] = extent[5].max(point.z);
}

fn clip_to_block(world: [f64; 6], pos: [i32; 3]) -> Option<[f64; 6]> {
    let [px, py, pz] = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
    let min_x = world[0].max(px);
    let min_y = world[1].max(py);
    let min_z = world[2].max(pz);
    let max_x = world[3].min(px + 1.0);
    let max_y = world[4].min(py + 1.0);
    let max_z = world[5].min(pz + 1.0);
    if min_x >= max_x || min_y >= max_y || min_z >= max_z {
        return None;
    }
    Some([
        min_x - px,
        min_y - py,
        min_z - pz,
        max_x - px,
        max_y - py,
        max_z - pz,
    ])
}

fn up_orthogonal_to(tangent: Vec3d) -> Vec3d {
    let up = Vec3d::new(0.0, 1.0, 0.0).subtract(tangent.scale(tangent.y));
    if up.length_squared() < 1.0e-6 {
        Vec3d::new(0.0, 0.0, 1.0)
    } else {
        up.normalize()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(from: [f64; 3], to: [f64; 3], samples: usize) -> Vec<Vec3d> {
        let from = Vec3d::from_array(from);
        let to = Vec3d::from_array(to);
        (0..=samples)
            .map(|i| from.lerp(to, i as f64 / samples as f64))
            .collect()
    }

    #[test]
    fn polyline_length_and_position() {
        let path = Polyline::of(vec![
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(3.0, 0.0, 0.0),
            Vec3d::new(3.0, 4.0, 0.0),
        ]);
        assert_eq!(path.length(), 7.0);
        assert_eq!(path.position_at(0.0), Vec3d::new(0.0, 0.0, 0.0));
        assert_eq!(path.position_at(3.0), Vec3d::new(3.0, 0.0, 0.0));
        assert_eq!(path.position_at(5.0), Vec3d::new(3.0, 2.0, 0.0));
        assert_eq!(path.position_at(99.0), Vec3d::new(3.0, 4.0, 0.0));
        assert_eq!(path.tangent_at(3.5), Vec3d::new(0.0, 1.0, 0.0));
    }

    #[test]
    fn a_straight_line_occupies_the_blocks_it_crosses() {
        let points = line([0.5, 0.5, 0.5], [3.5, 0.5, 0.5], 10);
        let blocks = occupied(&points);
        // Both endpoint blocks are left out, as upstream removes them.
        assert_eq!(blocks, vec![[1, 0, 0], [2, 0, 0]]);
    }

    #[test]
    fn occupied_volume_is_wider_than_the_centre_line() {
        // Along the x axis the tube is 1 block wide in y and z, so a line at
        // y = 0.5, z = 0.5 still touches only row 0, but a line near y = 0.99
        // reaches row 1.
        let near_edge = line([0.5, 0.99, 0.5], [3.5, 0.99, 0.5], 10);
        let volume = occupied_volume(&near_edge);
        assert!(volume.contains(&[1, 1, 0]));
        let centre = line([0.5, 0.5, 0.5], [3.5, 0.5, 0.5], 10);
        let volume = occupied_volume(&centre);
        assert!(volume.contains(&[1, 0, 0]));
        assert!(!volume.contains(&[1, 1, 0]));
    }

    #[test]
    fn boxes_stay_inside_their_block() {
        let points = line([0.5, 0.5, 0.5], [3.5, 0.5, 0.5], 10);
        for block in occupied_volume(&points) {
            for b in boxes(&points, block) {
                for v in b {
                    assert!((0.0..=1.0).contains(&v), "box {b:?} escaped {block:?}");
                }
            }
        }
        // A block the path misses has no boxes.
        assert!(boxes(&points, [50, 50, 50]).is_empty());
    }

    #[test]
    fn cross_section_corners_are_square_and_perpendicular() {
        let path = Polyline::of(line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0], 10));
        let corners = cross_section_corners(&path, 5.0);
        let tangent = path.tangent_at(5.0);
        assert!((corners[0].distance_to(corners[1]) - 1.0).abs() < 1e-9);
        assert!((corners[1].distance_to(corners[2]) - 1.0).abs() < 1e-9);
        for corner in corners {
            assert!((corner.subtract(path.position_at(5.0)).dot(tangent)).abs() < 1e-9);
        }
    }

    #[test]
    fn a_vertical_run_uses_a_fallback_up_vector() {
        let points = line([0.5, 0.5, 0.5], [0.5, 5.5, 0.5], 10);
        let blocks = occupied_volume(&points);
        assert!(blocks.contains(&[0, 2, 0]));
    }

    #[test]
    fn owning_curve_prefers_the_curve_through_the_filler() {
        let first = line([0.0, 0.5, 0.5], [10.0, 0.5, 0.5], 10);
        let second = line([0.0, 5.5, 0.5], [10.0, 5.5, 0.5], 10);
        let curves = vec![first.clone(), second.clone()];
        assert_eq!(owning_curve(&curves, [5, 5, 0]), Some(1));
        assert_eq!(owning_curve(&curves, [5, 0, 0]), Some(0));
        // A filler no curve reaches falls back to the first.
        assert_eq!(owning_curve(&curves, [5, 20, 0]), Some(0));
        assert_eq!(owning_curve(&[], [0, 0, 0]), None);
    }

    #[test]
    fn too_few_points_occupy_nothing() {
        assert!(occupied(&[]).is_empty());
        assert!(occupied_volume(&[Vec3d::ZERO]).is_empty());
        assert!(boxes(&[], [0, 0, 0]).is_empty());
    }
}
