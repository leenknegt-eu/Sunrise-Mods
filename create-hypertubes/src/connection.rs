//! Tube connections: the simple endpoint a tube is placed from, and the Bezier
//! curve between two tubes.
//!
//! Ported from upstream's `SimpleConnection` and `BezierConnection`, including
//! their NBT layout (`fromPos`/`toPos`/`tubeSegments`/`curvePoints`, stored
//! relative to the owning block with a `_version` marker in 0.6.1).

use crate::math::Vec3d;
use mod_api::{Compound, Direction, Tag};
use std::sync::atomic::{AtomicU64, Ordering};

/// Process-unique curve identity, upstream's `UUID uuid`. Not saved: a reload
/// creates a new one, as upstream's codec does not carry the UUID.
static NEXT_BEZIER_ID: AtomicU64 = AtomicU64::new(1);

fn next_bezier_id() -> u64 {
    NEXT_BEZIER_ID.fetch_add(1, Ordering::Relaxed)
}

/// A tube endpoint: the block, the face it connects on, and how far the tube
/// mouth sits from the block centre along that face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimpleConnection {
    pub pos: [i32; 3],
    pub direction: Direction,
    pub offset: f32,
}

impl SimpleConnection {
    pub fn new(pos: [i32; 3], direction: Direction, offset: f32) -> Self {
        Self {
            pos,
            direction,
            offset,
        }
    }

    /// `SimpleConnection.getOffsetCenter`: the block centre moved `offset` along
    /// the face.
    pub fn offset_center(self) -> Vec3d {
        let center = crate::math::center(self.pos);
        if self.offset == 0.0 {
            return center;
        }
        let [sx, sy, sz] = self.direction.normal();
        center.add(Vec3d::new(
            sx as f64 * self.offset as f64,
            sy as f64 * self.offset as f64,
            sz as f64 * self.offset as f64,
        ))
    }
}

/// A connection along a cubic Bezier curve, cached relative to its `from` block.
#[derive(Clone, Debug, PartialEq)]
pub struct BezierConnection {
    /// Process-unique identity, stable across clones within a path build.
    pub id: u64,
    pub from: SimpleConnection,
    pub to: Option<SimpleConnection>,
    pub tube_segments: i32,
    pub detail_level: i32,
    /// Points relative to `from.pos`, sampled at `i / detail_level`.
    pub curve_points: Vec<Vec3d>,
}

/// The upstream limits.
pub const MAX_DISTANCE: f32 = 40.0;
pub const MAX_ANGLE: f32 = 0.54;
const MAX_REASONABLE_DISTANCE: f32 = 1000.0;

impl BezierConnection {
    /// `BezierConnection.of(from, to)` / the two-argument constructor.
    pub fn new(from: SimpleConnection, to: Option<SimpleConnection>) -> Self {
        let detail_level = match to {
            Some(to) => {
                let distance =
                    crate::math::center(from.pos).distance_to(crate::math::center(to.pos));
                (distance as i32).max(3)
            }
            None => 0,
        };
        Self::with_detail(from, to, 1, detail_level)
    }

    /// The constructor that keeps an explicit detail level and recomputes points.
    pub fn with_detail(
        from: SimpleConnection,
        to: Option<SimpleConnection>,
        tube_segments: i32,
        detail_level: i32,
    ) -> Self {
        let mut connection = Self {
            id: next_bezier_id(),
            from,
            to,
            tube_segments,
            detail_level,
            curve_points: Vec::new(),
        };
        connection.curve_points = connection.calculate_relative_bezier_points();
        connection
    }

    /// The NBT constructor: cached points are kept instead of recomputed.
    pub fn from_saved(
        from: SimpleConnection,
        to: Option<SimpleConnection>,
        tube_segments: i32,
        curve_points: Vec<Vec3d>,
    ) -> Self {
        let detail_level = match to {
            Some(to) => {
                let distance =
                    crate::math::center(from.pos).distance_to(crate::math::center(to.pos));
                (distance as i32).max(3)
            }
            None => 0,
        };
        Self {
            id: next_bezier_id(),
            from,
            to,
            tube_segments,
            detail_level,
            curve_points,
        }
    }

    fn calculate_relative_bezier_points(&self) -> Vec<Vec3d> {
        let Some(to) = self.to else {
            return Vec::new();
        };
        if self.distance() >= MAX_REASONABLE_DISTANCE {
            return Vec::new();
        }
        let from_absolute = self.from.offset_center();
        let to_absolute = to.offset_center();
        let origin_absolute = Vec3d::at_lower_corner_of(self.from.pos);
        let from_relative = from_absolute.subtract(origin_absolute);
        let to_relative = to_absolute.subtract(origin_absolute);
        let distance = from_relative.distance_to(to_relative);
        let control_1 = create_first_control_point(from_relative, self.from.direction, distance);
        let control_2 = create_second_control_point(
            to_relative,
            self.from.direction,
            distance,
            Some(Vec3d::at_lower_corner_of(to.direction.normal())),
        );
        let mut points = Vec::with_capacity(self.detail_level.max(0) as usize + 1);
        for i in 0..=self.detail_level.max(0) {
            let t = i as f64 / self.detail_level.max(1) as f64;
            points.push(cubic_bezier(
                from_relative,
                control_1,
                control_2,
                to_relative,
                t,
            ));
        }
        points
    }

    /// The curve's endpoints and samples in world space, relative to `origin`.
    pub fn bezier_points(&self, origin: [i32; 3]) -> Vec<Vec3d> {
        if self.curve_points.is_empty() {
            return Vec::new();
        }
        let origin_absolute = Vec3d::at_lower_corner_of(origin);
        self.curve_points
            .iter()
            .map(|point| origin_absolute.add(*point))
            .collect()
    }

    /// `BezierConnection.getMaxAngleBezierAngle` in radians.
    pub fn max_angle(&self) -> f32 {
        let points = self.bezier_points(self.from.pos);
        if self.distance() > MAX_REASONABLE_DISTANCE || points.len() < 2 {
            return 0.0;
        }
        let from_dir = Vec3d::at_lower_corner_of(self.from.direction.normal());
        let first_segment = points[1].subtract(points[0]).normalize();
        let first_angle = acos_clamped(from_dir.dot(first_segment)) as f32;
        if first_angle >= MAX_ANGLE {
            return first_angle;
        }
        let last_segment = points[points.len() - 1]
            .subtract(points[points.len() - 2])
            .normalize();
        if let Some(to) = self.to {
            let to_dir = Vec3d::at_lower_corner_of(to.direction.normal());
            let last_angle = acos_clamped(to_dir.dot(last_segment)) as f32;
            if last_angle >= MAX_ANGLE {
                return last_angle;
            }
        }
        self.max_turn_angle(&points)
    }

    fn max_turn_angle(&self, points: &[Vec3d]) -> f32 {
        let mut max_angle = 0.0f32;
        let mut last = points[0];
        for i in 1..points.len() - 1 {
            let current = points[i];
            let next = points[i + 1];
            let v1 = current.subtract(last);
            let v2 = next.subtract(current);
            let angle = acos_clamped(v1.dot(v2) / (v1.length() * v2.length())) as f32;
            // Java's Math.max propagates NaN; keep that here.
            max_angle = if max_angle.is_nan() || angle.is_nan() {
                f32::NAN
            } else if angle > max_angle {
                angle
            } else {
                max_angle
            };
            last = current;
        }
        max_angle
    }

    pub fn is_angle_too_high(&self) -> bool {
        self.max_angle() >= MAX_ANGLE
    }

    pub fn distance(&self) -> f32 {
        let Some(to) = self.to else {
            return 0.0;
        };
        crate::math::center(self.from.pos).distance_to(crate::math::center(to.pos)) as f32
    }

    /// `BezierConnection.getValidation`, as `(valid, message key)`.
    pub fn validation(&self) -> (bool, &'static str) {
        if self.is_angle_too_high() {
            return (false, "placement.create_hypertube.angle_too_high");
        }
        if self.distance() >= MAX_DISTANCE {
            return (false, "placement.create_hypertube.distance_too_high");
        }
        if self.distance() <= 1.0 {
            return (false, "");
        }
        (true, "")
    }

    /// `BezierConnection.invert`.
    pub fn invert(&self) -> Self {
        let Some(to) = self.to else {
            return self.clone();
        };
        Self::with_detail(
            SimpleConnection::new(to.pos, to.direction.opposite(), to.offset),
            Some(SimpleConnection::new(
                self.from.pos,
                self.from.direction.opposite(),
                self.from.offset,
            )),
            self.tube_segments,
            self.detail_level,
        )
    }

    /// `BezierConnection.updateTubeSegments`: flips between the coarse and fine
    /// sampling and asks the owning block to re-send itself.
    pub fn flip_tube_segments(&mut self) {
        self.tube_segments = if self.tube_segments == 1 { 2 } else { 1 };
    }

    pub fn is_same_connection(&self, other: &Connection) -> bool {
        self.from_is(other)
            || match other {
                Connection::Bezier(other) => other.from == self.from && other.to == self.to,
                Connection::Simple(_) => false,
            }
    }

    fn from_is(&self, other: &Connection) -> bool {
        match other {
            Connection::Simple(simple) => {
                simple.pos == self.from.pos && simple.direction == self.from.direction
            }
            Connection::Bezier(other) => {
                other.from.pos == self.from.pos && other.from.direction == self.from.direction
            }
        }
    }
}

fn create_first_control_point(from: Vec3d, direction: Direction, distance: f64) -> Vec3d {
    let control_distance = distance * 0.4;
    let [sx, sy, sz] = direction.normal();
    from.add(Vec3d::new(
        sx as f64 * control_distance,
        sy as f64 * control_distance,
        sz as f64 * control_distance,
    ))
}

fn create_second_control_point(
    to: Vec3d,
    from_direction: Direction,
    distance: f64,
    final_direction: Option<Vec3d>,
) -> Vec3d {
    let control_distance = distance * 0.4;
    match final_direction {
        Some(direction) => to.subtract(direction.scale(control_distance)),
        None => {
            let opposite = from_direction.opposite();
            let [sx, sy, sz] = opposite.normal();
            to.add(Vec3d::new(
                sx as f64 * control_distance,
                sy as f64 * control_distance,
                sz as f64 * control_distance,
            ))
        }
    }
}

fn cubic_bezier(p0: Vec3d, p1: Vec3d, p2: Vec3d, p3: Vec3d, t: f64) -> Vec3d {
    let one_minus_t = 1.0 - t;
    let one_minus_t_cubed = one_minus_t * one_minus_t * one_minus_t;
    let one_minus_t_squared = one_minus_t * one_minus_t;
    let t_squared = t * t;
    let t_cubed = t_squared * t;
    Vec3d::new(
        one_minus_t_cubed * p0.x
            + 3.0 * one_minus_t_squared * t * p1.x
            + 3.0 * one_minus_t * t_squared * p2.x
            + t_cubed * p3.x,
        one_minus_t_cubed * p0.y
            + 3.0 * one_minus_t_squared * t * p1.y
            + 3.0 * one_minus_t * t_squared * p2.y
            + t_cubed * p3.y,
        one_minus_t_cubed * p0.z
            + 3.0 * one_minus_t_squared * t * p1.z
            + 3.0 * one_minus_t * t_squared * p2.z
            + t_cubed * p3.z,
    )
}

fn acos_clamped(value: f64) -> f64 {
    value.clamp(-1.0, 1.0).acos()
}

/// Either endpoint form a tube can store.
#[derive(Clone, Debug, PartialEq)]
pub enum Connection {
    Simple(SimpleConnection),
    Bezier(BezierConnection),
}

impl Connection {
    pub fn simple(pos: [i32; 3], direction: Direction, offset: f32) -> Self {
        Self::Simple(SimpleConnection::new(pos, direction, offset))
    }

    /// `IConnection.getThisEntranceConnection`: the curve this endpoint belongs
    /// to, if any.
    pub fn this_entrance_connection(&self) -> Option<&BezierConnection> {
        match self {
            Self::Simple(_) => None,
            Self::Bezier(bezier) => Some(bezier),
        }
    }

    /// `IConnection.getThisConnection`: the simple endpoint of this side.
    pub fn this_connection(&self) -> SimpleConnection {
        match self {
            Self::Simple(simple) => *simple,
            Self::Bezier(bezier) => bezier.from,
        }
    }

    pub fn is_same_connection(&self, other: &Connection) -> bool {
        match self {
            Self::Simple(simple) => match other {
                Self::Simple(other) => {
                    other.pos == simple.pos && other.direction == simple.direction
                }
                Self::Bezier(bezier) => {
                    bezier.from.pos == simple.pos && bezier.from.direction == simple.direction
                }
            },
            Self::Bezier(bezier) => bezier.is_same_connection(other),
        }
    }
}

/// `IConnection.getSameConnectionBlockPos`: the endpoint at `pos`, with the
/// direction pointing out of that block.
pub fn same_connection_block_pos(
    connection: &Connection,
    pos: [i32; 3],
) -> Option<SimpleConnection> {
    match connection {
        // Upstream resolves a simple endpoint through the far block's curve. For the
        // block that stores it, the curve starts here, so its own direction is the answer.
        Connection::Simple(simple) => (simple.pos == pos).then_some(*simple),
        Connection::Bezier(bezier) => {
            if bezier.from.pos == pos {
                Some(bezier.from)
            } else {
                let to = bezier.to?;
                (to.pos == pos)
                    .then(|| SimpleConnection::new(to.pos, to.direction.opposite(), to.offset))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// NBT, matching 0.6.1's relative format and its fallback to the old absolute one.
// ---------------------------------------------------------------------------

const CONNECTION_VERSION_SUFFIX: &str = "_version";

/// `ITubeConnectionEntity.writeConnectionRelative`: writes one connection and
/// its version marker.
pub fn write_connection_relative(
    tag: &mut Compound,
    reference: [i32; 3],
    key: &str,
    connection: Option<&Connection>,
) {
    let Some(connection) = connection else {
        return;
    };
    let value = match connection {
        Connection::Simple(simple) => encode_simple(&SimpleConnection::new(
            subtract(simple.pos, reference),
            simple.direction,
            simple.offset,
        )),
        Connection::Bezier(bezier) => {
            let from = SimpleConnection::new(
                subtract(bezier.from.pos, reference),
                bezier.from.direction,
                bezier.from.offset,
            );
            let to = bezier.to.map(|to| {
                SimpleConnection::new(subtract(to.pos, reference), to.direction, to.offset)
            });
            encode_bezier(&from, to, bezier.tube_segments, &bezier.curve_points)
        }
    };
    tag.insert(key.into(), value);
    let version_key = format!("{key}{CONNECTION_VERSION_SUFFIX}");
    tag.insert(version_key.as_str().into(), Tag::Int(1));
}

/// `ITubeConnectionEntity.getConnectionRelative`: reads one connection,
/// translating relative coordinates and upgrading the old absolute format.
pub fn read_connection_relative(
    tag: &Compound,
    key: &str,
    reference: [i32; 3],
) -> Option<Connection> {
    let value = get(tag, key)?;
    let is_new_format = get(tag, &format!("{key}{CONNECTION_VERSION_SUFFIX}")).is_some();
    if let Some(bezier) = decode_bezier(value) {
        if is_new_format {
            let from = SimpleConnection::new(
                add(bezier.from.pos, reference),
                bezier.from.direction,
                bezier.from.offset,
            );
            let to = bezier
                .to
                .map(|to| SimpleConnection::new(add(to.pos, reference), to.direction, to.offset));
            return Some(Connection::Bezier(BezierConnection::from_saved(
                from,
                to,
                bezier.tube_segments,
                bezier.curve_points,
            )));
        }
        // Old format: absolute coordinates, cached points need a full recalc.
        let from = bezier.from;
        let to = bezier.to;
        let detail = match to {
            Some(to) => {
                let distance =
                    crate::math::center(from.pos).distance_to(crate::math::center(to.pos));
                (distance as i32).max(3)
            }
            None => 0,
        };
        return Some(Connection::Bezier(BezierConnection::with_detail(
            from,
            to,
            bezier.tube_segments,
            detail,
        )));
    }
    let simple = decode_simple(value)?;
    if is_new_format {
        Some(Connection::Simple(SimpleConnection::new(
            add(simple.pos, reference),
            simple.direction,
            simple.offset,
        )))
    } else {
        Some(Connection::Simple(simple))
    }
}

fn encode_simple(simple: &SimpleConnection) -> Tag {
    Tag::compound([
        (
            "pos",
            Tag::IntArray(vec![simple.pos[0], simple.pos[1], simple.pos[2]]),
        ),
        (
            "direction",
            Tag::String(direction_name(simple.direction).into()),
        ),
        ("offset", tag_float(simple.offset)),
    ])
}

fn decode_simple(tag: &Tag) -> Option<SimpleConnection> {
    let pos = read_block_pos(tag.get("pos")?)?;
    let direction = crate::math::direction_from_name(&as_str(tag.get("direction")?)?)?;
    let offset = tag_float_value(tag.get("offset")).unwrap_or(0.0);
    Some(SimpleConnection::new(pos, direction, offset))
}

fn encode_bezier(
    from: &SimpleConnection,
    to: Option<SimpleConnection>,
    tube_segments: i32,
    curve_points: &[Vec3d],
) -> Tag {
    let mut fields = vec![
        ("fromPos", encode_simple(from)),
        ("tubeSegments", Tag::Int(tube_segments)),
        (
            "curvePoints",
            Tag::List(
                curve_points
                    .iter()
                    .map(|point| {
                        Tag::List(vec![
                            tag_double(point.x),
                            tag_double(point.y),
                            tag_double(point.z),
                        ])
                    })
                    .collect(),
            ),
        ),
    ];
    if let Some(to) = to {
        fields.insert(1, ("toPos", encode_simple(&to)));
    }
    Tag::compound(fields)
}

fn decode_bezier(tag: &Tag) -> Option<BezierConnection> {
    let from = decode_simple(tag.get("fromPos")?)?;
    let to = tag.get("toPos").and_then(decode_simple);
    let tube_segments = tag_int_value(tag.get("tubeSegments"))? as i32;
    let curve_points = match tag.get("curvePoints") {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|entry| match entry {
                Tag::List(components) if components.len() == 3 => Some(Vec3d::new(
                    tag_double_value(&components[0])?,
                    tag_double_value(&components[1])?,
                    tag_double_value(&components[2])?,
                )),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    Some(BezierConnection::from_saved(
        from,
        to,
        tube_segments,
        curve_points,
    ))
}

fn read_block_pos(tag: &Tag) -> Option<[i32; 3]> {
    match tag {
        Tag::IntArray(values) if values.len() == 3 => Some([values[0], values[1], values[2]]),
        Tag::List(values) if values.len() == 3 => Some([
            tag_int_value(Some(&values[0]))? as i32,
            tag_int_value(Some(&values[1]))? as i32,
            tag_int_value(Some(&values[2]))? as i32,
        ]),
        _ => None,
    }
}

pub fn direction_name(direction: Direction) -> &'static str {
    crate::math::direction_name(direction)
}

pub fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn subtract(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Borrow a key from a compound.
pub fn get<'a>(compound: &'a Compound, key: &str) -> Option<&'a Tag> {
    compound.get(&key.into())
}

pub fn as_str(tag: &Tag) -> Option<String> {
    match tag {
        Tag::String(value) => Some(value.to_string_lossy()),
        _ => None,
    }
}

pub fn tag_float(value: f32) -> Tag {
    Tag::Float(value.to_bits())
}

pub fn tag_double(value: f64) -> Tag {
    Tag::Double(value.to_bits())
}

/// `Tag.getAsFloat`/NbtOps number conversion.
pub fn tag_float_value(tag: Option<&Tag>) -> Option<f32> {
    Some(match tag? {
        Tag::Byte(v) => *v as f32,
        Tag::Short(v) => *v as f32,
        Tag::Int(v) => *v as f32,
        Tag::Long(v) => *v as f32,
        Tag::Float(bits) => f32::from_bits(*bits),
        Tag::Double(bits) => f64::from_bits(*bits) as f32,
        _ => return None,
    })
}

/// `Tag.getAsDouble`/NbtOps number conversion.
pub fn tag_double_value(tag: &Tag) -> Option<f64> {
    Some(match tag {
        Tag::Byte(v) => *v as f64,
        Tag::Short(v) => *v as f64,
        Tag::Int(v) => *v as f64,
        Tag::Long(v) => *v as f64,
        Tag::Float(bits) => f32::from_bits(*bits) as f64,
        Tag::Double(bits) => f64::from_bits(*bits),
        _ => return None,
    })
}

/// `Tag.getAsInt`/NbtOps number conversion.
pub fn tag_int_value(tag: Option<&Tag>) -> Option<i32> {
    Some(match tag? {
        Tag::Byte(v) => *v as i32,
        Tag::Short(v) => *v as i32,
        Tag::Int(v) => *v,
        Tag::Long(v) => *v as i32,
        Tag::Float(bits) => f32::from_bits(*bits) as i32,
        Tag::Double(bits) => f64::from_bits(*bits) as i32,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn simple(pos: [i32; 3], direction: Direction) -> SimpleConnection {
        SimpleConnection::new(pos, direction, 0.0)
    }

    #[test]
    fn bezier_starts_and_ends_at_its_endpoints() {
        let from = SimpleConnection::new([0, 64, 0], Direction::East, 0.4);
        let to = SimpleConnection::new([5, 64, 0], Direction::East, -0.3);
        let bezier = BezierConnection::new(from, Some(to));
        let points = bezier.bezier_points(from.pos);
        assert_eq!(points.len(), bezier.detail_level as usize + 1);
        assert!(points[0].subtract(from.offset_center()).length() < 1e-9);
        assert!(
            points[points.len() - 1]
                .subtract(to.offset_center())
                .length()
                < 1e-9
        );
        // A straight east-west run has no sharp turn.
        assert!(bezier.max_angle() < 0.1);
    }

    #[test]
    fn distance_is_between_block_centres() {
        let bezier = BezierConnection::new(
            simple([0, 0, 0], Direction::East),
            Some(simple([3, 4, 0], Direction::West)),
        );
        assert!((bezier.distance() - 5.0).abs() < 1e-6);
        assert_eq!(bezier.detail_level, 5);
    }

    #[test]
    fn no_target_is_invalid_and_has_no_points() {
        let bezier = BezierConnection::new(simple([0, 0, 0], Direction::East), None);
        assert_eq!(bezier.distance(), 0.0);
        assert!(bezier.curve_points.is_empty());
        assert_eq!(bezier.validation(), (false, ""));
    }

    #[test]
    fn validation_matches_upstream_limits() {
        let short = BezierConnection::new(
            simple([0, 0, 0], Direction::East),
            Some(simple([1, 0, 0], Direction::East)),
        );
        assert_eq!(short.validation(), (false, ""));

        let long = BezierConnection::new(
            simple([0, 0, 0], Direction::East),
            Some(simple([41, 0, 0], Direction::East)),
        );
        assert_eq!(
            long.validation(),
            (false, "placement.create_hypertube.distance_too_high")
        );

        let good = BezierConnection::new(
            simple([0, 0, 0], Direction::East),
            Some(simple([10, 0, 0], Direction::East)),
        );
        assert_eq!(good.validation(), (true, ""));
    }

    #[test]
    fn a_sharp_turn_is_refused() {
        // Both ends point east, so the curve has to leave and arrive eastward
        // while travelling north: a tight hairpin.
        let bezier = BezierConnection::new(
            SimpleConnection::new([0, 0, 0], Direction::East, 0.0),
            Some(SimpleConnection::new([0, 0, -3], Direction::East, 0.0)),
        );
        assert!(bezier.is_angle_too_high());
        assert_eq!(
            bezier.validation(),
            (false, "placement.create_hypertube.angle_too_high")
        );
    }

    #[test]
    fn invert_swaps_ends_and_directions() {
        let bezier = BezierConnection::new(
            SimpleConnection::new([0, 0, 0], Direction::East, 0.5),
            Some(SimpleConnection::new([4, 0, 0], Direction::West, 0.25)),
        );
        let inverted = bezier.invert();
        assert_eq!(inverted.from.pos, [4, 0, 0]);
        assert_eq!(inverted.from.direction, Direction::East);
        assert_eq!(inverted.to.unwrap().direction, Direction::West);
        assert_eq!(inverted.detail_level, bezier.detail_level);
    }

    #[test]
    fn relative_nbt_round_trips_a_bezier() {
        let reference = [10, 20, 30];
        let bezier = BezierConnection::new(
            SimpleConnection::new(canonical(reference, [2, 0, 0]), Direction::East, 0.4),
            Some(simple(canonical(reference, [-3, 1, 2]), Direction::West)),
        );
        let mut tag = Compound::new();
        write_connection_relative(
            &mut tag,
            reference,
            "Connection",
            Some(&Connection::Bezier(bezier.clone())),
        );
        let read = read_connection_relative(&tag, "Connection", reference).unwrap();
        let Connection::Bezier(read) = read else {
            panic!("expected a bezier");
        };
        assert_eq!(read.from, bezier.from);
        assert_eq!(read.to, bezier.to);
        assert_eq!(read.tube_segments, bezier.tube_segments);
        assert_eq!(read.curve_points, bezier.curve_points);
        assert!(get(&tag, "Connection_version").is_some());
    }

    #[test]
    fn relative_nbt_round_trips_a_simple_connection() {
        let reference = [1, 2, 3];
        let connection = Connection::simple([4, 5, 6], Direction::North, 0.3);
        let mut tag = Compound::new();
        write_connection_relative(&mut tag, reference, "ConnectionTo", Some(&connection));
        let read = read_connection_relative(&tag, "ConnectionTo", reference).unwrap();
        assert_eq!(read.this_connection(), connection.this_connection());
    }

    #[test]
    fn old_format_without_version_is_absolute() {
        let absolute = SimpleConnection::new([100, 64, -5], Direction::South, 0.0);
        let mut tag = Compound::new();
        tag.insert("Connection".into(), encode_simple(&absolute));
        let read = read_connection_relative(&tag, "Connection", [0, 0, 0]).unwrap();
        assert_eq!(read.this_connection(), absolute);
    }

    #[test]
    fn malformed_data_reads_as_none() {
        let mut tag = Compound::new();
        tag.insert("Connection".into(), Tag::String("nope".into()));
        assert!(read_connection_relative(&tag, "Connection", [0, 0, 0]).is_none());
        let empty = Compound::new();
        assert!(read_connection_relative(&empty, "Connection", [0, 0, 0]).is_none());
    }

    #[test]
    fn same_connection_matches_both_forms() {
        let bezier = BezierConnection::new(
            simple([0, 0, 0], Direction::East),
            Some(simple([5, 0, 0], Direction::West)),
        );
        let simple_end = Connection::Simple(bezier.from);
        assert!(Connection::Bezier(bezier.clone()).is_same_connection(&simple_end));
        assert!(simple_end.is_same_connection(&Connection::Bezier(bezier)));
    }

    fn canonical(reference: [i32; 3], relative: [i32; 3]) -> [i32; 3] {
        add(reference, relative)
    }
}
