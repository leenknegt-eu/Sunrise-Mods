//! Moving entities along a walkway: upstream's `WalkwayMovementHandler`, as pure math that
//! answers the actions the block entity tick applies to the entity.
//!
//! The entity's live attributes (position, velocity, rotation) come in as values, and the
//! result is a list of [`Action`]s run against it in order.

use crate::blocks::{self, Axis, Slope, direction_offset};
use mod_api::Direction;

/// A 3-vector of the math, in blocks (or blocks per tick for a movement).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl V3 {
    pub const ZERO: Self = Self { x: 0.0, y: 0.0, z: 0.0 };

    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn of(v: [f64; 3]) -> Self {
        Self::new(v[0], v[1], v[2])
    }

    pub fn to_array(self) -> [f64; 3] {
        [self.x, self.y, self.z]
    }

    pub fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y, self.z + other.z)
    }

    pub fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    pub fn multiply(self, other: Self) -> Self {
        Self::new(self.x * other.x, self.y * other.y, self.z * other.z)
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn length_sqr(self) -> f64 {
        self.dot(self)
    }

    pub fn length(self) -> f64 {
        self.length_sqr().sqrt()
    }

    pub fn normalize(self) -> Self {
        let len = self.length();
        if len < 1.0e-4 {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }
}

/// One write the transport makes to the entity, in upstream's order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// `Entity.move(SELF, delta)`: move with collision.
    Move(V3),
    /// `Entity.setDeltaMovement`.
    SetDelta(V3),
    /// `Entity.setPos`.
    SetPos(V3),
    /// `Entity.setOnGround`.
    SetOnGround(bool),
    /// `entity.fallDistance = 0`.
    ResetFall,
    /// `entity.hurtMarked = true` (`sync_velocity` on a server).
    SyncVelocity,
}

/// One transport step's inputs.
#[derive(Clone, Copy, Debug)]
pub struct Transport {
    pub block_pos: [i32; 3],
    pub entity_pos: V3,
    pub facing: Direction,
    pub slope: Slope,
    pub speed: f32,
    pub moves_entities: bool,
    pub is_player: bool,
    pub is_living: bool,
    /// The entity's yaw in degrees.
    pub y_rot: f32,
    /// Living movement input (forward, strafe); unknown reads as 0.
    pub zza: f64,
    pub xxa: f64,
    /// The entity's current delta movement.
    pub delta: V3,
    /// Whether the entity is past the ending slope (`onSlope` and a walkway at or below it).
    pub past_ending_slope: bool,
    /// The entity's step height base, when it is a living non-player.
    pub step_height: Option<f64>,
}

/// What a transport step does.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub actions: Vec<Action>,
    /// The step height to restore after the move.
    pub restore_step: Option<f64>,
    /// The passenger counter upstream decrements when the way is blocked.
    pub blocked: bool,
}

fn choose(v: V3, a: Axis) -> f64 {
    match a {
        Axis::X => v.x,
        Axis::Y => v.y,
        Axis::Z => v.z,
    }
}

fn normal(d: Direction) -> V3 {
    let [x, y, z] = direction_offset(d);
    V3::new(x as f64, y as f64, z as f64)
}

/// `WalkwayBlockEntity.getWalkwayMovementSpeed`: RPM / 480.
pub fn walkway_movement_speed(speed: f32) -> f32 {
    speed / 480.0
}

/// `WalkwayMovementHandler.getWorldInput`.
pub fn world_input(y_rot: f32, xxa: f64, zza: f64) -> V3 {
    let length_sqr = xxa * xxa + zza * zza;
    if length_sqr < 1.0e-7 {
        return V3::ZERO;
    }
    let (mut x, mut z) = (xxa, zza);
    if length_sqr > 1.0 {
        let len = length_sqr.sqrt();
        x /= len;
        z /= len;
    }
    let yaw = f64::from(y_rot).to_radians();
    let (sin, cos) = yaw.sin_cos();
    V3::new(x * cos - z * sin, 0.0, z * cos + x * sin)
}

/// `WalkwayMovementHandler.applyPlayerInputCombinedMovement`.
pub fn player_input_combined(delta: V3, movement: V3, y_rot: f32, xxa: f64, zza: f64, moving_up: bool, moving_down: bool, movement_speed: f32) -> V3 {
    let horizontal_assist = movement.multiply(V3::new(1.0, 0.0, 1.0));
    let input = world_input(y_rot, xxa, zza);
    let dot = if input.length_sqr() < 1.0e-7 || horizontal_assist.length_sqr() < 1.0e-7 {
        0.0
    } else {
        input.normalize().dot(horizontal_assist.normalize())
    };
    let scale = if dot > 0.25 {
        0.2
    } else if dot < -0.25 {
        0.55
    } else {
        0.35
    };
    let mut combined = delta;
    if horizontal_assist.length_sqr() > 1.0e-7 {
        let assist_direction = horizontal_assist.normalize();
        let target_along = horizontal_assist.length() * scale;
        let current_along = delta.dot(assist_direction);
        let mut add = target_along - current_along;
        add = add.clamp(-target_along, target_along);
        combined = combined.add(assist_direction.scale(add));
    }
    let vertical = (movement.y.abs() * 0.75)
        .max(f64::from(movement_speed.abs()) * 0.5)
        .min(0.12);
    if moving_up {
        combined = V3::new(combined.x, delta.y.max(vertical), combined.z);
    }
    if moving_down {
        combined = V3::new(combined.x, delta.y.min(-vertical), combined.z);
    }
    combined
}

/// `WalkwayMovementHandler.transportEntity`, after the collided block was found to be a
/// walkway block entity of this mod. `None` when upstream returns early. `blocked` is the
/// level's entity-collision scan, asked with the final movement vector exactly as upstream's
/// `level.getEntities(entity, checkBB)` is (only for a slow walkway).
pub fn transport(t: &Transport, blocked: impl FnOnce(V3) -> bool) -> Option<Outcome> {
    let pos_y = f64::from(t.block_pos[1]);
    let entity_y = t.entity_pos.y;
    if entity_y + 0.25 < pos_y {
        return None;
    }
    if t.speed.abs() < 1.0 || !t.moves_entities {
        return None;
    }
    let movement_speed = walkway_movement_speed(t.speed);
    let walkway_axis = blocks::axis_of(t.facing);
    let movement_direction = blocks::from_axis_and_positive(walkway_axis, walkway_axis != Axis::X);
    let centering_direction = normal(blocks::clockwise(t.facing));
    let mut movement = normal(movement_direction).scale(f64::from(movement_speed));

    let diff_center = if walkway_axis == Axis::Z {
        f64::from(t.block_pos[0]) + 0.5 - t.entity_pos.x
    } else {
        f64::from(t.block_pos[2]) + 0.5 - t.entity_pos.z
    };
    if diff_center.abs() > 48.0 / 64.0 {
        return None;
    }

    let top = 15.5 / 16.0;
    let rel_y = entity_y - pos_y;
    let on_slope = t.slope == Slope::Middle
        || t.slope == Slope::Top && rel_y < top
        || t.slope == Slope::Bottom && rel_y > top;

    let movement_facing = blocks::from_axis_and_positive(blocks::axis_of(t.facing), t.speed < 0.0);
    let mut moving_down = on_slope && movement_facing != t.facing;
    let mut moving_up = on_slope && movement_facing == t.facing;
    if blocks::axis_of(t.facing) == Axis::Z {
        std::mem::swap(&mut moving_down, &mut moving_up);
    }
    if moving_up {
        movement = movement.add(V3::new(0.0, choose(movement, walkway_axis).abs(), 0.0));
    }
    if moving_down {
        movement = movement.add(V3::new(0.0, -choose(movement, walkway_axis).abs(), 0.0));
    }
    let centering = centering_direction
        .scale(diff_center * f64::from(movement_speed.abs().min(0.1)) * 4.0);
    let has_input = t.zza != 0.0 || t.xxa != 0.0;
    if !t.is_living || !has_input {
        movement = movement.add(centering);
    }

    let mut outcome = Outcome::default();

    if f64::from(movement_speed.abs()) < 0.5 && blocked(movement) {
        outcome.actions.push(Action::SetDelta(V3::ZERO));
        outcome.blocked = true;
        return Some(outcome);
    }

    outcome.actions.push(Action::ResetFall);

    if t.is_player && has_input && (moving_up || moving_down) {
        let combined = player_input_combined(t.delta, movement, t.y_rot, t.xxa, t.zza, moving_up, moving_down, movement_speed);
        outcome.actions.push(Action::SetDelta(combined));
        outcome.actions.push(Action::SetOnGround(true));
        outcome.actions.push(Action::SyncVelocity);
        return Some(outcome);
    }

    if moving_up {
        let min_velocity = 0.13f32;
        let y_movement = -(movement.y.abs().max(f64::from(min_velocity)));
        outcome.actions.push(Action::Move(V3::new(0.0, y_movement, 0.0)));
        outcome.actions.push(Action::Move(movement.multiply(V3::new(1.0, 0.0, 1.0))));
    } else if moving_down {
        outcome.actions.push(Action::Move(movement.multiply(V3::new(1.0, 0.0, 1.0))));
        outcome.actions.push(Action::Move(movement.multiply(V3::new(0.0, 1.0, 0.0))));
    } else {
        outcome.actions.push(Action::Move(movement));
    }
    outcome.actions.push(Action::SetOnGround(true));
    if t.past_ending_slope && !moving_down && movement_speed.abs() > 0.0 {
        outcome.actions.push(Action::SetPos(V3::new(
            t.entity_pos.x,
            t.entity_pos.y + movement.y,
            t.entity_pos.z,
        )));
    }
    if t.past_ending_slope {
        outcome.actions.push(Action::SetDelta(movement));
        outcome.actions.push(Action::SyncVelocity);
    }
    outcome.restore_step = t.step_height;
    Some(outcome)
}

/// `isRidingOrBeingRiddenBy`'s passenger half: whether `other` rides `me`, directly or
/// through another passenger. `vehicle_of(other)` is the entity `other` rides, if any.
pub fn rides_me(vehicle_of: impl Fn(u32) -> Vec<u32>, me: u32, mut other: u32) -> bool {
    // The chain of vehicles above `other`, walked up from it.
    for _ in 0..64 {
        let vehicles = vehicle_of(other);
        let Some(next) = vehicles.first().copied() else {
            return false;
        };
        if next == me {
            return true;
        }
        other = next;
    }
    false
}

/// `WalkwayMovementHandler.shouldIgnoreBlocking` for an entity kind: hanging entities, entities
/// pistons ignore, and passengers of `me` are not obstacles.
pub fn should_ignore_blocking(
    me: u32,
    other: u32,
    other_is_hanging: bool,
    other_piston_ignored: bool,
    vehicle_of: impl Fn(u32) -> Vec<u32>,
) -> bool {
    if other_is_hanging || other_piston_ignored {
        return true;
    }
    rides_me(vehicle_of, me, other)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transport_for(facing: Direction, slope: Slope, speed: f32) -> Transport {
        Transport {
            block_pos: [0, 64, 0],
            entity_pos: V3::new(0.5, 64.0, 0.5),
            facing,
            slope,
            speed,
            moves_entities: true,
            is_player: false,
            is_living: true,
            y_rot: 0.0,
            zza: 0.0,
            xxa: 0.0,
            delta: V3::ZERO,
            past_ending_slope: false,
            step_height: None,
        }
    }

    #[test]
    fn speed_is_rpm_over_480() {
        assert_eq!(walkway_movement_speed(480.0), 1.0);
        assert_eq!(walkway_movement_speed(-240.0), -0.5);
        assert_eq!(walkway_movement_speed(0.0), 0.0);
    }

    #[test]
    fn too_slow_or_terminal_does_not_move() {
        assert!(transport(&transport_for(Direction::East, Slope::Horizontal, 0.5), |_| false).is_none());
        let mut t = transport_for(Direction::East, Slope::Horizontal, 64.0);
        t.moves_entities = false;
        assert!(transport(&t, |_| false).is_none());
    }

    #[test]
    fn a_horizontal_walkway_moves_along_its_axis() {
        // Facing east, positive speed: movement is toward west (negative x).
        let out = transport(&transport_for(Direction::East, Slope::Horizontal, 480.0), |_| false).unwrap();
        assert_eq!(
            out.actions,
            vec![Action::ResetFall, Action::Move(V3::new(-1.0, 0.0, 0.0)), Action::SetOnGround(true)]
        );
        assert!(!out.blocked);
    }

    #[test]
    fn a_negative_speed_reverses() {
        let out = transport(&transport_for(Direction::East, Slope::Horizontal, -480.0), |_| false).unwrap();
        assert_eq!(out.actions[1], Action::Move(V3::new(1.0, 0.0, 0.0)));
    }

    #[test]
    fn a_z_facing_walkway_swaps_the_slope_directions() {
        // Facing south (z), middle slope, positive speed: after the swap the entity moves up.
        let t = transport_for(Direction::South, Slope::Middle, 480.0);
        let out = transport(&t, |_| false).unwrap();
        assert_eq!(out.actions[1], Action::Move(V3::new(0.0, -1.0, 0.0)));
        assert_eq!(out.actions[2], Action::Move(V3::new(0.0, 0.0, 1.0)));
    }

    #[test]
    fn an_escalator_moves_along_the_slope() {
        // Facing east, middle slope, positive speed: moves west and down, horizontal first.
        let t = transport_for(Direction::East, Slope::Middle, 480.0);
        let out = transport(&t, |_| false).unwrap();
        assert_eq!(out.actions[1], Action::Move(V3::new(-1.0, 0.0, 0.0)));
        assert_eq!(out.actions[2], Action::Move(V3::new(0.0, -1.0, 0.0)));
        // Negative speed moves east and up, vertical first, with the 0.13 minimum.
        let t = transport_for(Direction::East, Slope::Middle, -60.0);
        let out = transport(&t, |_| false).unwrap();
        assert_eq!(out.actions[1], Action::Move(V3::new(0.0, f64::from(-0.13f32), 0.0)));
        assert_eq!(out.actions[2], Action::Move(V3::new(0.125, 0.0, 0.0)));
    }

    #[test]
    fn the_entity_must_be_near_the_top() {
        let mut t = transport_for(Direction::East, Slope::Horizontal, 480.0);
        t.entity_pos = V3::new(0.5, 63.0, 0.5);
        assert!(transport(&t, |_| false).is_none());
    }

    #[test]
    fn the_entity_must_be_centred_across_the_walkway() {
        let mut t = transport_for(Direction::East, Slope::Horizontal, 480.0);
        t.entity_pos = V3::new(0.5, 64.0, 1.5);
        assert!(transport(&t, |_| false).is_none());
    }

    #[test]
    fn centering_pulls_a_centred_entity_nowhere_and_an_off_one_sideways() {
        let mut t = transport_for(Direction::East, Slope::Horizontal, 480.0);
        t.entity_pos = V3::new(0.5, 64.0, 0.4);
        let out = transport(&t, |_| false).unwrap();
        // Facing east: centering direction is positive along z (south). diff = 0.1.
        let move_v = match out.actions[1] {
            Action::Move(v) => v,
            other => panic!("{other:?}"),
        };
        assert!(move_v.z > 0.0, "{move_v:?}");
        assert!((move_v.z - 0.1 * 0.1 * 4.0).abs() < 1e-9);
    }

    #[test]
    fn a_blocked_slow_entity_stops() {
        let t = transport_for(Direction::East, Slope::Horizontal, 64.0);
        let out = transport(&t, |_| true).unwrap();
        assert!(out.blocked);
        assert_eq!(out.actions, vec![Action::SetDelta(V3::ZERO)]);
        // A fast walkway never scans.
        let t = transport_for(Direction::East, Slope::Horizontal, 480.0);
        let out = transport(&t, |_| panic!("not asked")).unwrap();
        assert!(!out.blocked);
    }

    #[test]
    fn the_scan_gets_the_final_movement_vector() {
        // Facing east on a middle slope, slow enough to scan: the horizontal push plus
        // the climb.
        let t = transport_for(Direction::East, Slope::Middle, 64.0);
        let mut seen = None;
        let _ = transport(&t, |movement| {
            seen = Some(movement);
            false
        });
        let seen = seen.expect("slow enough to scan");
        assert!((seen.x + 64.0 / 480.0).abs() < 1e-6 && seen.z == 0.0, "{seen:?}");
        assert!(seen.y.abs() > 0.0, "the climb is part of the vector: {seen:?}");
    }

    #[test]
    fn passengers_of_the_moving_entity_are_ignored() {
        // 7 rides 3, 9 rides 7: both are 3's passengers, directly or nested.
        let chain = |other: u32| -> Vec<u32> {
            match other {
                7 => vec![3],
                9 => vec![7, 3],
                _ => vec![],
            }
        };
        assert!(rides_me(&chain, 3, 7));
        assert!(rides_me(&chain, 3, 9));
        assert!(!rides_me(&chain, 7, 3));
        assert!(!rides_me(&chain, 3, 11));
    }

    #[test]
    fn world_input_follows_the_yaw() {
        // Facing south (yaw 0) and walking forward pushes south (+z).
        let v = world_input(0.0, 0.0, 1.0);
        assert!((v.z - 1.0).abs() < 1e-9 && v.x.abs() < 1e-9);
        // Yaw 90 (west): walking forward pushes west (-x).
        let v = world_input(90.0, 0.0, 1.0);
        assert!((v.x + 1.0).abs() < 1e-9, "{v:?}");
        assert_eq!(world_input(0.0, 0.0, 0.0), V3::ZERO);
        // Long input is normalized.
        let v = world_input(0.0, 0.0, 3.0);
        assert!((v.z - 1.0).abs() < 1e-9);
    }

    #[test]
    fn player_input_assist_keeps_the_vertical_push() {
        let movement = V3::new(-0.5, 0.0, 0.0);
        let up = player_input_combined(V3::new(0.0, 0.05, 0.0), movement, 0.0, 0.0, 1.0, true, false, 0.5);
        assert!(up.y >= 0.05 - 1e-9 && up.y <= 0.12 + 1e-9);
        let down = player_input_combined(V3::new(0.0, 0.05, 0.0), movement, 0.0, 0.0, 1.0, false, true, 0.5);
        assert!(down.y <= -0.05 + 1e-9);
        // Aligned input gets the gentle assist, opposed input the strong one.
        let aligned = player_input_combined(V3::ZERO, movement, 90.0, 0.0, 1.0, false, false, 0.5);
        let opposed = player_input_combined(V3::ZERO, movement, -90.0, 0.0, 1.0, false, false, 0.5);
        assert!(aligned.x < 0.0 && aligned.x > opposed.x, "{aligned:?} {opposed:?}");
    }
}
