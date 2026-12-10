//! Small vector and direction helpers shared by the port.
//!
//! These mirror the Java operations the upstream mod performs with
//! `net.minecraft.world.phys.Vec3` and `net.minecraft.core.Direction`, including
//! Java's floating-point edge cases (`Math.max` propagating NaN, `Vec3.normalize`
//! zeroing tiny vectors).

use mod_api::Direction;

/// A 3D vector with the subset of vanilla `Vec3` the port uses.
#[derive(Clone, Copy, Debug, Default)]
pub struct Vec3d {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl PartialEq for Vec3d {
    fn eq(&self, other: &Self) -> bool {
        // Java Vec3.equals compares each component with Double.compare.
        self.x.total_cmp(&other.x) == std::cmp::Ordering::Equal
            && self.y.total_cmp(&other.y) == std::cmp::Ordering::Equal
            && self.z.total_cmp(&other.z) == std::cmp::Ordering::Equal
    }
}

impl Vec3d {
    pub const ZERO: Self = Self::new(0.0, 0.0, 0.0);

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn from_array([x, y, z]: [f64; 3]) -> Self {
        Self::new(x, y, z)
    }

    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    pub fn at_lower_corner_of(pos: [i32; 3]) -> Self {
        Self::new(pos[0] as f64, pos[1] as f64, pos[2] as f64)
    }

    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    pub fn subtract(self, other: Self) -> Self {
        self.add(other.reverse())
    }

    pub fn scale(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }

    pub fn reverse(self) -> Self {
        self.scale(-1.0)
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn length_squared(self) -> f64 {
        self.dot(self)
    }

    pub fn length(self) -> f64 {
        self.length_squared().sqrt()
    }

    pub fn distance_to(self, other: Self) -> f64 {
        self.subtract(other).length()
    }

    pub fn distance_to_sqr(self, other: Self) -> f64 {
        self.subtract(other).length_squared()
    }

    /// `Vec3.normalize`: the zero vector below Java's `1.0E-4` length.
    pub fn normalize(self) -> Self {
        let length = self.length();
        if length < 1.0e-4 {
            Self::ZERO
        } else {
            self.scale(1.0 / length)
        }
    }

    pub fn lerp(self, other: Self, t: f64) -> Self {
        Self::new(
            lerp(t, self.x, other.x),
            lerp(t, self.y, other.y),
            lerp(t, self.z, other.z),
        )
    }
}

/// `Mth.lerp(delta, start, end)`.
pub fn lerp(delta: f64, start: f64, end: f64) -> f64 {
    start + delta * (end - start)
}

/// Java's `Math.max`, which propagates NaN (Rust's `f64::max` does not).
pub fn java_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a >= b {
        a
    } else {
        b
    }
}

/// `Direction.getClockWise` for a horizontal direction; vertical directions are
/// unchanged, as in vanilla.
pub fn clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        other => other,
    }
}

/// `Direction.getCounterClockWise` for a horizontal direction.
pub fn counter_clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::West,
        Direction::West => Direction::South,
        Direction::South => Direction::East,
        Direction::East => Direction::North,
        other => other,
    }
}

/// The direction's index in `Direction.values()` order.
pub fn direction_index(direction: Direction) -> usize {
    match direction {
        Direction::Down => 0,
        Direction::Up => 1,
        Direction::North => 2,
        Direction::South => 3,
        Direction::West => 4,
        Direction::East => 5,
    }
}

/// The direction at `Direction.values()` index.
pub fn direction_from_index(index: usize) -> Option<Direction> {
    Direction::ALL.get(index).copied()
}

/// The direction's vanilla serialized name (`Direction.getSerializedName`).
pub fn direction_name(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// Parse a vanilla direction name, case-insensitive as `Direction.byName` is.
pub fn direction_from_name(name: &str) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|direction| direction_name(*direction).eq_ignore_ascii_case(name))
}

/// `Direction.fromYRot`: the horizontal facing of a yaw, in vanilla's
/// south, west, north, east order.
pub fn horizontal_facing(yaw: f32) -> Direction {
    let index = ((yaw as f64 / 90.0 + 0.5).floor() as i32) & 3;
    match index {
        0 => Direction::South,
        1 => Direction::West,
        2 => Direction::North,
        _ => Direction::East,
    }
}

/// `BlockPos.relative(direction)`.
pub fn relative(pos: [i32; 3], direction: Direction) -> [i32; 3] {
    let [dx, dy, dz] = direction.normal();
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

/// `BlockPos.getCenter`.
pub fn center(pos: [i32; 3]) -> Vec3d {
    Vec3d::new(
        pos[0] as f64 + 0.5,
        pos[1] as f64 + 0.5,
        pos[2] as f64 + 0.5,
    )
}

/// `BlockPos.containing(Vec3)`.
pub fn containing(v: Vec3d) -> [i32; 3] {
    [floor_i32(v.x), floor_i32(v.y), floor_i32(v.z)]
}

/// `Mth.floor` to i32, saturating where Java would overflow.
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

/// `Direction.getNearest(x, y, z)`: the direction whose axis dot product is
/// largest. Vanilla starts from `NORTH` and `Float.MIN_VALUE` (the smallest
/// positive subnormal), so a zero vector answers `NORTH` and exact ties keep the
/// earlier direction in `Direction.values()` order.
pub fn nearest_direction(v: Vec3d) -> Direction {
    let x = v.x as f32;
    let y = v.y as f32;
    let z = v.z as f32;
    let mut direction = Direction::North;
    let mut best = f32::from_bits(1);
    for candidate in Direction::ALL {
        let [nx, ny, nz] = candidate.normal().map(|n| n as f32);
        let dot = x * nx + y * ny + z * nz;
        if dot > best {
            best = dot;
            direction = candidate;
        }
    }
    direction
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_max_propagates_nan() {
        assert!(java_max(f64::NAN, 1.0).is_nan());
        assert!(java_max(1.0, f64::NAN).is_nan());
        assert_eq!(java_max(2.0, 1.0), 2.0);
    }

    #[test]
    fn normalize_matches_java_threshold() {
        assert_eq!(Vec3d::new(1.0e-5, 0.0, 0.0).normalize(), Vec3d::ZERO);
        let unit = Vec3d::new(3.0, 4.0, 0.0).normalize();
        assert!((unit.x - 0.6).abs() < 1e-12);
        assert!((unit.y - 0.8).abs() < 1e-12);
    }

    #[test]
    fn clockwise_cycles_horizontals_and_keeps_verticals() {
        let mut d = Direction::North;
        for _ in 0..4 {
            d = clockwise(d);
        }
        assert_eq!(d, Direction::North);
        assert_eq!(clockwise(Direction::North), Direction::East);
        assert_eq!(clockwise(Direction::East), Direction::South);
        assert_eq!(clockwise(Direction::Up), Direction::Up);
        assert_eq!(counter_clockwise(Direction::North), Direction::West);
    }

    #[test]
    fn horizontal_facing_matches_vanilla() {
        assert_eq!(horizontal_facing(0.0), Direction::South);
        assert_eq!(horizontal_facing(90.0), Direction::West);
        assert_eq!(horizontal_facing(180.0), Direction::North);
        assert_eq!(horizontal_facing(-90.0), Direction::East);
        assert_eq!(horizontal_facing(360.0), Direction::South);
    }

    #[test]
    fn names_round_trip() {
        for direction in Direction::ALL {
            assert_eq!(
                direction_from_name(direction_name(direction)),
                Some(direction)
            );
        }
        assert_eq!(direction_from_name("NORTH"), Some(Direction::North));
        assert_eq!(direction_from_name("nowhere"), None);
    }

    #[test]
    fn containing_floors_like_block_pos() {
        assert_eq!(containing(Vec3d::new(0.9, -0.1, -1.0)), [0, -1, -1]);
        assert_eq!(containing(Vec3d::new(1.0, 2.0, 3.0)), [1, 2, 3]);
    }

    #[test]
    fn nearest_direction_picks_the_dominant_axis() {
        assert_eq!(
            nearest_direction(Vec3d::new(2.0, 0.1, 0.1)),
            Direction::East
        );
        assert_eq!(
            nearest_direction(Vec3d::new(-0.1, -2.0, 0.1)),
            Direction::Down
        );
        assert_eq!(
            nearest_direction(Vec3d::new(0.1, 0.1, 2.0)),
            Direction::South
        );
        assert_eq!(
            nearest_direction(Vec3d::new(0.0, 0.0, -1.0)),
            Direction::North
        );
        // Vanilla's loop starts at NORTH and Float.MIN_VALUE: zero stays NORTH.
        assert_eq!(nearest_direction(Vec3d::ZERO), Direction::North);
        // An exact tie keeps the earlier direction in Direction.values() order.
        assert_eq!(nearest_direction(Vec3d::new(1.0, 1.0, 0.0)), Direction::Up);
    }
}
