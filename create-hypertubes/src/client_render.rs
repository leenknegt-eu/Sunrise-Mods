//! Client tube surface rendering through `add_section_geometry`.
//!
//! Upstream draws a textured tube around every Bezier connection from the block
//! entity renderer (`BezierTextureRenderer`). Section geometry draws the same
//! rings as part of the chunk section mesh, so the port keeps a thread-safe copy
//! of the client's tube data and marks the sections dirty when it changes.
//!
//! The ring maths is upstream's: stable perpendiculars along the curve, square
//! cross-sections at the exterior, interior and line radii, and three layers of
//! quads (exterior double-sided, interior reversed, line double-sided).

use crate::connection::{BezierConnection, Connection};
use crate::math::Vec3d;
use crate::state::Stored;
use mod_api::{ClientHost, LightLayer, SectionGeometry, SectionGeometryContext, SectionQuad};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, LazyLock, Mutex, RwLock};

/// Upstream `BezierTextureRenderer` radii.
const TUBE_RADIUS: f64 = 0.7;
const INNER_TUBE_RADIUS: f64 = 0.62;
const LINE_RADIUS: f64 = 0.69;
const SEGMENTS_AROUND: usize = 4;
const TILING_UNIT: f64 = 1.0;
const UP_ALIGNMENT_THRESHOLD: f64 = 0.999;

const TUBE_SPRITE: &str = "create_hypertube:block/tube_base_glass";
const LINE_SPRITE: &str = "create_hypertube:block/tube_base_glass_2";

/// One sampled cross-section, upstream `TubeRing`.
#[derive(Clone, Debug)]
pub struct Ring {
    pub center: Vec3d,
    pub exterior: [Vec3d; SEGMENTS_AROUND],
    pub interior: [Vec3d; SEGMENTS_AROUND],
    pub line: [Vec3d; SEGMENTS_AROUND],
    pub u: f32,
}

/// A client-side tube curve.
#[derive(Clone, Debug)]
pub struct ClientCurve {
    pub rings: Vec<Ring>,
    pub tube_segments: i32,
    pub bounds: ([f64; 3], [f64; 3]),
}

type CurveMap = HashMap<(String, [i32; 3]), Vec<Arc<ClientCurve>>>;

static CURVES: LazyLock<Mutex<CurveMap>> = LazyLock::new(|| Mutex::new(HashMap::new()));
type Snapshot = HashMap<String, Arc<Vec<Arc<ClientCurve>>>>;
static SNAPSHOT: LazyLock<RwLock<Snapshot>> = LazyLock::new(|| RwLock::new(HashMap::new()));
static CURRENT_DIMENSION: LazyLock<Mutex<Option<String>>> = LazyLock::new(|| Mutex::new(None));
static DIRTY: LazyLock<Mutex<HashSet<[i32; 3]>>> = LazyLock::new(|| Mutex::new(HashSet::new()));

/// The client level now shown.
pub fn set_current_dimension(dimension: &str) {
    let mut current = CURRENT_DIMENSION.lock().unwrap_or_else(|e| e.into_inner());
    *current = Some(dimension.to_owned());
}

/// A client level closed: forget every curve of it.
pub fn level_unloaded(dimension: &str) {
    let mut curves = CURVES.lock().unwrap_or_else(|e| e.into_inner());
    curves.retain(|(level, _), _| level != dimension);
    drop(curves);
    let mut snapshot = SNAPSHOT.write().unwrap_or_else(|e| e.into_inner());
    snapshot.remove(dimension);
    let mut current = CURRENT_DIMENSION.lock().unwrap_or_else(|e| e.into_inner());
    if current.as_deref() == Some(dimension) {
        *current = None;
    }
}

/// Everything, as a client stop does.
pub fn clear() {
    CURVES.lock().unwrap_or_else(|e| e.into_inner()).clear();
    SNAPSHOT.write().unwrap_or_else(|e| e.into_inner()).clear();
    *CURRENT_DIMENSION.lock().unwrap_or_else(|e| e.into_inner()) = None;
    DIRTY.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The client received new block entity data: rebuild this position's curves
/// and queue the sections they touch.
pub fn refresh(dimension: &str, pos: [i32; 3], stored: &Stored) {
    let new_curves = match stored {
        Stored::Tube(tube) => tube
            .connections()
            .into_iter()
            .filter_map(|connection| match connection {
                Connection::Bezier(bezier) => Some(Arc::new(ClientCurve::new(&bezier))),
                Connection::Simple(_) => None,
            })
            .filter(|curve| !curve.rings.is_empty())
            .collect::<Vec<_>>(),
        Stored::Path(_) => Vec::new(),
    };

    let mut curves = CURVES.lock().unwrap_or_else(|e| e.into_inner());
    let old = curves.insert((dimension.to_owned(), pos), new_curves.clone());
    drop(curves);

    let mut dirty = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(old) = old {
        for curve in old {
            mark_sections(&mut dirty, curve.bounds);
        }
    }
    for curve in &new_curves {
        mark_sections(&mut dirty, curve.bounds);
    }
    drop(dirty);
    rebuild_snapshot(dimension);
}

/// Forget one position's curves (its block entity went away).
pub fn forget(dimension: &str, pos: [i32; 3]) {
    let removed = CURVES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(&(dimension.to_owned(), pos));
    if let Some(removed) = removed {
        let mut dirty = DIRTY.lock().unwrap_or_else(|e| e.into_inner());
        for curve in removed {
            mark_sections(&mut dirty, curve.bounds);
        }
        drop(dirty);
        rebuild_snapshot(dimension);
    }
}

fn rebuild_snapshot(dimension: &str) {
    let curves = CURVES.lock().unwrap_or_else(|e| e.into_inner());
    let flat: Vec<Arc<ClientCurve>> = curves
        .iter()
        .filter(|((level, _), _)| level == dimension)
        .flat_map(|(_, curves)| curves.iter().cloned())
        .collect();
    drop(curves);
    let mut snapshot = SNAPSHOT.write().unwrap_or_else(|e| e.into_inner());
    snapshot.insert(dimension.to_owned(), Arc::new(flat));
}

fn mark_sections(dirty: &mut HashSet<[i32; 3]>, bounds: ([f64; 3], [f64; 3])) {
    let (min, max) = bounds;
    let lo = [
        ((min[0] - 0.75) / 16.0).floor() as i32,
        ((min[1] - 0.75) / 16.0).floor() as i32,
        ((min[2] - 0.75) / 16.0).floor() as i32,
    ];
    let hi = [
        ((max[0] + 0.75) / 16.0).floor() as i32,
        ((max[1] + 0.75) / 16.0).floor() as i32,
        ((max[2] + 0.75) / 16.0).floor() as i32,
    ];
    for x in lo[0]..=hi[0] {
        for y in lo[1]..=hi[1] {
            for z in lo[2]..=hi[2] {
                dirty.insert([x, y, z]);
            }
        }
    }
}

/// Mark the queued sections dirty on the client, once a tick.
pub fn flush_dirty(host: &mut dyn ClientHost) {
    let sections: Vec<[i32; 3]> = DIRTY
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .drain()
        .collect();
    for section in sections {
        host.set_section_dirty(section, false);
    }
}

impl ClientCurve {
    pub fn new(bezier: &BezierConnection) -> Self {
        let points = bezier.bezier_points(bezier.from.pos);
        let rings = build_rings(&points);
        let mut min = [f64::INFINITY; 3];
        let mut max = [f64::NEG_INFINITY; 3];
        for ring in &rings {
            for offset in ring.exterior.iter() {
                let p = ring.center.add(*offset);
                for axis in 0..3 {
                    min[axis] = min[axis].min(p.to_array()[axis]);
                    max[axis] = max[axis].max(p.to_array()[axis]);
                }
            }
        }
        if rings.is_empty() {
            min = [0.0; 3];
            max = [0.0; 3];
        }
        Self {
            rings,
            tube_segments: bezier.tube_segments,
            bounds: (min, max),
        }
    }
}

fn build_rings(points: &[Vec3d]) -> Vec<Ring> {
    let mut rings = Vec::with_capacity(points.len());
    let mut last_a: Option<Vec3d> = None;
    let mut last_b: Option<Vec3d> = None;
    for i in 0..points.len() {
        let current = points[i];
        let tangent = tangent(points, i);
        let (a, b) = stable_perpendiculars(tangent, last_a, last_b);
        last_a = Some(a);
        last_b = Some(b);
        rings.push(Ring {
            center: current,
            exterior: ring_offsets(a, b, TUBE_RADIUS),
            interior: ring_offsets(a, b, INNER_TUBE_RADIUS),
            line: ring_offsets(a, b, LINE_RADIUS),
            u: 0.8 / TILING_UNIT as f32,
        });
    }
    rings
}

fn tangent(points: &[Vec3d], i: usize) -> Vec3d {
    let direction = if i == points.len() - 1 {
        points[i].subtract(points[i - 1])
    } else {
        points[i + 1].subtract(points[i])
    };
    direction.normalize()
}

fn stable_perpendiculars(
    tangent: Vec3d,
    last_a: Option<Vec3d>,
    last_b: Option<Vec3d>,
) -> (Vec3d, Vec3d) {
    let up = Vec3d::new(0.0, 1.0, 0.0);
    let up_alignment = tangent.dot(up).abs();
    if up_alignment > UP_ALIGNMENT_THRESHOLD {
        match (last_a, last_b) {
            (Some(mut a), Some(mut b)) => {
                let dot_a = tangent.dot(a).abs();
                let dot_b = tangent.dot(b).abs();
                if dot_a > 0.1 || dot_b > 0.1 {
                    tan_cross(tangent, &mut a, &mut b);
                }
                (a, b)
            }
            _ => {
                let mut a = Vec3d::ZERO;
                let mut b = Vec3d::ZERO;
                tan_cross(tangent, &mut a, &mut b);
                (a, b)
            }
        }
    } else {
        let mut projected_up = up.subtract(tangent.scale(tangent.dot(up))).normalize();
        if let Some(last_a) = last_a
            && projected_up.dot(last_a) < 0.0
        {
            projected_up = projected_up.reverse();
        }
        let a = projected_up;
        let b = tangent.cross(a).normalize();
        (a, b)
    }
}

fn tan_cross(tangent: Vec3d, a: &mut Vec3d, b: &mut Vec3d) {
    let x = Vec3d::new(1.0, 0.0, 0.0);
    let z = Vec3d::new(0.0, 0.0, 1.0);
    let chosen = if tangent.dot(x).abs() < tangent.dot(z).abs() {
        x
    } else {
        z
    };
    *a = tangent.cross(chosen).normalize();
    *b = tangent.cross(*a).normalize();
}

fn ring_offsets(a: Vec3d, b: Vec3d, radius: f64) -> [Vec3d; SEGMENTS_AROUND] {
    std::array::from_fn(|j| {
        let angle = j as f64 * 2.0 * std::f64::consts::PI / SEGMENTS_AROUND as f64
            + std::f64::consts::PI / 4.0;
        a.scale(angle.cos() * radius)
            .add(b.scale(angle.sin() * radius))
    })
}

/// The section geometry renderer registered with `add_section_geometry`.
pub struct TubeSectionGeometry;

impl SectionGeometry for TubeSectionGeometry {
    fn add(&self, origin: [i32; 3], context: &mut dyn SectionGeometryContext) {
        let dimension = CURRENT_DIMENSION
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(dimension) = dimension else {
            return;
        };
        let curves = SNAPSHOT
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(&dimension)
            .cloned();
        let Some(curves) = curves else {
            return;
        };
        let section_min = origin.map(f64::from);
        let section_max = [
            f64::from(origin[0]) + 16.0,
            f64::from(origin[1]) + 16.0,
            f64::from(origin[2]) + 16.0,
        ];
        for curve in curves.iter() {
            let (min, max) = curve.bounds;
            if (0..3).any(|axis| max[axis] < section_min[axis] || min[axis] > section_max[axis]) {
                continue;
            }
            if !render_curve(curve, origin, context) {
                return;
            }
        }
    }
}

/// Emit a curve's quads into one section. Returns false once the section refuses
/// more quads.
fn render_curve(
    curve: &ClientCurve,
    origin: [i32; 3],
    context: &mut dyn SectionGeometryContext,
) -> bool {
    if curve.rings.len() < 2 {
        return true;
    }
    let segment_distance = curve.tube_segments.max(1) as usize;
    let count = curve.rings.len();
    for i in 0..count - 1 {
        let current = &curve.rings[i];
        let next = &curve.rings[i + 1];
        let delta = next.center.subtract(current.center);
        if delta.length_squared() < 1e-12 {
            continue;
        }
        let tangent = delta.normalize();
        let skip = i % segment_distance != 0 || (segment_distance > 1 && (i > count - 3 || i == 0));
        if !skip {
            // Exterior: double-sided glass.
            if !emit_ring_pair(
                context,
                current,
                next,
                &current.exterior,
                &next.exterior,
                tangent,
                TUBE_SPRITE,
                true,
                false,
                origin,
            ) {
                return false;
            }
            // Interior: reversed winding only.
            if !emit_ring_pair(
                context,
                current,
                next,
                &current.interior,
                &next.interior,
                tangent,
                TUBE_SPRITE,
                false,
                true,
                origin,
            ) {
                return false;
            }
        }
        // The line layer draws on every ring, double-sided.
        if !emit_ring_pair(
            context,
            current,
            next,
            &current.line,
            &next.line,
            tangent,
            LINE_SPRITE,
            true,
            false,
            origin,
        ) {
            return false;
        }
    }
    true
}

/// Upstream's per-side quad loop for one ring pair and one radius.
#[allow(clippy::too_many_arguments)]
fn emit_ring_pair(
    context: &mut dyn SectionGeometryContext,
    current: &Ring,
    next: &Ring,
    current_offsets: &[Vec3d; SEGMENTS_AROUND],
    next_offsets: &[Vec3d; SEGMENTS_AROUND],
    tangent: Vec3d,
    sprite: &str,
    double_sided: bool,
    invert: bool,
    origin: [i32; 3],
) -> bool {
    let u_start = current.u;
    for j in 0..SEGMENTS_AROUND {
        let next_j = (j + 1) % SEGMENTS_AROUND;
        let corner_j = next
            .center
            .add(next_offsets[j])
            .subtract(current.center.add(current_offsets[j]));
        let u_end_j = u_start + (corner_j.dot(tangent) / TILING_UNIT) as f32;
        let corner_next_j = next
            .center
            .add(next_offsets[next_j])
            .subtract(current.center.add(current_offsets[next_j]));
        let u_end_next_j = u_start + (corner_next_j.dot(tangent) / TILING_UNIT) as f32;

        if double_sided
            && !quad(
                context,
                sprite,
                [
                    current.center.add(current_offsets[next_j]),
                    next.center.add(next_offsets[next_j]),
                    next.center.add(next_offsets[j]),
                    current.center.add(current_offsets[j]),
                ],
                [
                    [u_start, 1.0],
                    [u_end_next_j, 1.0],
                    [u_end_j, 0.0],
                    [u_start, 0.0],
                ],
                origin,
            )
        {
            return false;
        }
        let (corners, uvs) = if invert {
            (
                [
                    current.center.add(current_offsets[next_j]),
                    next.center.add(next_offsets[next_j]),
                    next.center.add(next_offsets[j]),
                    current.center.add(current_offsets[j]),
                ],
                [
                    [u_start, 1.0],
                    [u_end_next_j, 1.0],
                    [u_end_j, 0.0],
                    [u_start, 0.0],
                ],
            )
        } else {
            (
                [
                    current.center.add(current_offsets[j]),
                    next.center.add(next_offsets[j]),
                    next.center.add(next_offsets[next_j]),
                    current.center.add(current_offsets[next_j]),
                ],
                [
                    [u_start, 0.0],
                    [u_end_j, 0.0],
                    [u_end_next_j, 1.0],
                    [u_start, 1.0],
                ],
            )
        };
        if !quad(context, sprite, corners, uvs, origin) {
            return false;
        }
    }
    true
}

/// Clip one world-space quad to the section and add its pieces.
fn quad(
    context: &mut dyn SectionGeometryContext,
    sprite: &str,
    corners: [Vec3d; 4],
    uvs: [[f32; 2]; 4],
    origin: [i32; 3],
) -> bool {
    let positions = corners.map(|corner| {
        [
            corner.x - f64::from(origin[0]),
            corner.y - f64::from(origin[1]),
            corner.z - f64::from(origin[2]),
        ]
    });
    for piece in clip_quad(positions, uvs) {
        let (positions, uvs) = piece;
        let center = [
            (positions[0][0] + positions[1][0] + positions[2][0] + positions[3][0]) / 4.0,
            (positions[0][1] + positions[1][1] + positions[2][1] + positions[3][1]) / 4.0,
            (positions[0][2] + positions[1][2] + positions[2][2] + positions[3][2]) / 4.0,
        ];
        let block = [
            origin[0] + center[0].floor() as i32,
            origin[1] + center[1].floor() as i32,
            origin[2] + center[2].floor() as i32,
        ];
        let light = [
            context.level().brightness(LightLayer::Sky, block) as u8,
            context.level().brightness(LightLayer::Block, block) as u8,
        ];
        let quad = SectionQuad {
            positions: positions.map(|p| {
                [
                    p[0].clamp(0.0, 16.0) as f32,
                    p[1].clamp(0.0, 16.0) as f32,
                    p[2].clamp(0.0, 16.0) as f32,
                ]
            }),
            uvs,
            color: 0xFFFF_FFFF,
            light,
            translucent: true,
        };
        if !context.add(sprite, quad) {
            return false;
        }
    }
    true
}

/// Sutherland-Hodgman against the section box, then a fan into quads.
pub fn clip_quad(
    positions: [[f64; 3]; 4],
    uvs: [[f32; 2]; 4],
) -> Vec<([[f64; 3]; 4], [[f32; 2]; 4])> {
    let mut polygon: Vec<([f64; 3], [f32; 2])> = positions.into_iter().zip(uvs).collect();
    for axis in 0..3 {
        polygon = clip_axis(polygon, axis, 0.0, true);
        polygon = clip_axis(polygon, axis, 16.0, false);
        if polygon.is_empty() {
            return Vec::new();
        }
    }
    fan_quads(&polygon)
}

fn clip_axis(
    polygon: Vec<([f64; 3], [f32; 2])>,
    axis: usize,
    bound: f64,
    keep_above: bool,
) -> Vec<([f64; 3], [f32; 2])> {
    let inside = |p: &([f64; 3], [f32; 2])| {
        if keep_above {
            p.0[axis] >= bound
        } else {
            p.0[axis] <= bound
        }
    };
    let mut out = Vec::new();
    for i in 0..polygon.len() {
        let current = polygon[i];
        let next = polygon[(i + 1) % polygon.len()];
        let current_in = inside(&current);
        let next_in = inside(&next);
        if current_in {
            out.push(current);
        }
        if current_in != next_in {
            let a = current.0[axis];
            let b = next.0[axis];
            let t = if (b - a).abs() < f64::EPSILON {
                0.0
            } else {
                ((bound - a) / (b - a)).clamp(0.0, 1.0)
            };
            let mut position = [0.0; 3];
            let mut uv = [0.0f32; 2];
            for k in 0..3 {
                position[k] = current.0[k] + (next.0[k] - current.0[k]) * t;
            }
            for k in 0..2 {
                uv[k] = current.1[k] + (next.1[k] - current.1[k]) * t as f32;
            }
            out.push((position, uv));
        }
    }
    out
}

fn fan_quads(polygon: &[([f64; 3], [f32; 2])]) -> Vec<([[f64; 3]; 4], [[f32; 2]; 4])> {
    if polygon.len() == 4 {
        return vec![(
            [polygon[0].0, polygon[1].0, polygon[2].0, polygon[3].0],
            [polygon[0].1, polygon[1].1, polygon[2].1, polygon[3].1],
        )];
    }
    if polygon.len() < 3 {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 1..polygon.len() - 1 {
        out.push((
            [
                polygon[0].0,
                polygon[i].0,
                polygon[i + 1].0,
                polygon[i + 1].0,
            ],
            [
                polygon[0].1,
                polygon[i].1,
                polygon[i + 1].1,
                polygon[i + 1].1,
            ],
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::{
        BlockAndTintGetter, BlockState, ColorResolver, Direction, FluidState, SectionQuad,
    };

    #[derive(Default)]
    struct TestLevel;

    impl BlockAndTintGetter for TestLevel {
        fn block_state(&self, _pos: [i32; 3]) -> BlockState {
            unimplemented!("the tube renderer only reads light")
        }
        fn fluid_state(&self, _pos: [i32; 3]) -> Option<FluidState> {
            None
        }
        fn brightness(&self, _layer: LightLayer, _pos: [i32; 3]) -> i32 {
            15
        }
        fn raw_brightness(&self, _pos: [i32; 3], _sky_darken: i32) -> i32 {
            15
        }
        fn can_see_sky(&self, _pos: [i32; 3]) -> bool {
            true
        }
        fn shade(&self, _face: Direction) -> f32 {
            1.0
        }
        fn block_tint(&self, _pos: [i32; 3], _resolver: ColorResolver) -> u32 {
            0xFFFF_FFFF
        }
        fn min_y(&self) -> i32 {
            -64
        }
        fn height(&self) -> i32 {
            384
        }
    }

    #[derive(Default)]
    struct TestContext {
        quads: Vec<(String, SectionQuad)>,
        level: TestLevel,
    }

    impl SectionGeometryContext for TestContext {
        fn level(&self) -> &dyn BlockAndTintGetter {
            &self.level
        }
        fn add(&mut self, sprite: &str, quad: SectionQuad) -> bool {
            self.quads.push((sprite.to_owned(), quad));
            true
        }
        fn remaining(&self) -> u32 {
            u32::MAX
        }
    }

    #[test]
    fn rings_are_square_and_perpendicular() {
        let points = vec![
            Vec3d::new(0.0, 0.0, 0.0),
            Vec3d::new(5.0, 0.0, 0.0),
            Vec3d::new(10.0, 0.0, 0.0),
        ];
        let rings = build_rings(&points);
        assert_eq!(rings.len(), 3);
        for ring in &rings {
            for offset in ring.exterior {
                assert!((offset.length() - TUBE_RADIUS).abs() < 1e-9);
                // The curve runs along x, so every offset is perpendicular to it.
                assert!(offset.x.abs() < 1e-9);
            }
        }
    }

    #[test]
    fn a_vertical_run_uses_the_tan_cross_fallback() {
        let points = vec![Vec3d::new(0.0, 0.0, 0.0), Vec3d::new(0.0, 5.0, 0.0)];
        let rings = build_rings(&points);
        assert_eq!(rings.len(), 2);
        for ring in &rings {
            for offset in ring.exterior {
                assert!((offset.length() - TUBE_RADIUS).abs() < 1e-9);
                // Perpendicular to the vertical tangent.
                assert!(offset.y.abs() < 1e-9);
            }
        }
    }

    #[test]
    fn curve_bounds_cover_the_rings() {
        let bezier = BezierConnection::new(
            crate::connection::SimpleConnection::new([0, 64, 0], Direction::East, 0.0),
            Some(crate::connection::SimpleConnection::new(
                [8, 64, 0],
                Direction::East,
                0.0,
            )),
        );
        let curve = ClientCurve::new(&bezier);
        let (min, max) = curve.bounds;
        assert!(min[0] <= 0.5 + 0.7);
        assert!(max[0] >= 7.5);
        assert!(min[1] < 64.5 && max[1] > 64.5);
    }

    #[test]
    fn a_curve_in_a_section_emits_clipped_quads() {
        let bezier = BezierConnection::new(
            crate::connection::SimpleConnection::new([0, 64, 0], Direction::East, 0.0),
            Some(crate::connection::SimpleConnection::new(
                [8, 64, 0],
                Direction::East,
                0.0,
            )),
        );
        let curve = ClientCurve::new(&bezier);
        let mut context = TestContext::default();
        assert!(render_curve(&curve, [0, 64, 0], &mut context));
        assert!(!context.quads.is_empty());
        for (sprite, quad) in &context.quads {
            assert!(sprite == TUBE_SPRITE || sprite == LINE_SPRITE, "{sprite}");
            for corner in quad.positions {
                for value in corner {
                    assert!((0.0..=16.0).contains(&value), "{corner:?}");
                }
            }
            assert!(quad.translucent);
        }
    }

    #[test]
    fn a_curve_outside_a_section_emits_nothing() {
        let bezier = BezierConnection::new(
            crate::connection::SimpleConnection::new([0, 64, 0], Direction::East, 0.0),
            Some(crate::connection::SimpleConnection::new(
                [8, 64, 0],
                Direction::East,
                0.0,
            )),
        );
        let curve = ClientCurve::new(&bezier);
        let mut context = TestContext::default();
        assert!(render_curve(&curve, [160, 64, 0], &mut context));
        assert!(context.quads.is_empty());
    }

    #[test]
    fn clipping_keeps_a_quad_inside() {
        let positions = [
            [1.0, 1.0, 1.0],
            [2.0, 1.0, 1.0],
            [2.0, 2.0, 1.0],
            [1.0, 2.0, 1.0],
        ];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let out = clip_quad(positions, uvs);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].0, positions);
        assert_eq!(out[0].1, uvs);
    }

    #[test]
    fn clipping_cuts_at_the_section_edge() {
        let positions = [
            [15.0, 1.0, 1.0],
            [17.0, 1.0, 1.0],
            [17.0, 2.0, 1.0],
            [15.0, 2.0, 1.0],
        ];
        let uvs = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let out = clip_quad(positions, uvs);
        assert!(!out.is_empty());
        for (positions, _) in &out {
            for p in positions {
                assert!(p[0] <= 16.0 + 1e-9, "{p:?} escaped");
            }
        }
        // The UV at the cut edge is interpolated halfway.
        let first = out[0];
        let max_x_uvs: Vec<[f32; 2]> = first
            .0
            .iter()
            .zip(first.1)
            .filter(|(p, _)| (p[0] - 16.0).abs() < 1e-9)
            .map(|(_, uv)| uv)
            .collect();
        assert!(!max_x_uvs.is_empty());
        for uv in max_x_uvs {
            assert!((uv[0] - 0.5).abs() < 1e-6, "uv {uv:?}");
        }
    }

    #[test]
    fn a_quad_outside_clips_away() {
        let positions = [
            [20.0, 1.0, 1.0],
            [21.0, 1.0, 1.0],
            [21.0, 2.0, 1.0],
            [20.0, 2.0, 1.0],
        ];
        let uvs = [[0.0; 2]; 4];
        assert!(clip_quad(positions, uvs).is_empty());
    }

    #[test]
    fn dirty_sections_cover_a_curve() {
        let mut dirty = HashSet::new();
        // A curve from x 7 to x 9 lies in section 0 only.
        mark_sections(&mut dirty, ([7.0, 7.0, 7.0], [9.0, 9.0, 9.0]));
        assert_eq!(dirty, HashSet::from([[0, 0, 0]]));
        dirty.clear();
        // Crossing x = 16 touches both sections.
        mark_sections(&mut dirty, ([15.0, 1.0, 1.0], [17.0, 1.0, 1.0]));
        assert_eq!(dirty, HashSet::from([[0, 0, 0], [1, 0, 0]]));
    }
}
