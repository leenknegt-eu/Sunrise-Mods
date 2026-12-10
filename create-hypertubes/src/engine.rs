//! Pure gameplay rules shared by the blocks, the travel path and the tests:
//! junction steering, travel speed, and the tube's axis selection.

use crate::math::{Vec3d, clockwise, counter_clockwise};
use mod_api::Direction;

/// `MoveDirection`: which way a traveller wants to leave a junction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MoveDirection {
    Front,
    Left,
    Right,
    None,
}

impl MoveDirection {
    pub const VALUES: [Self; 4] = [Self::Front, Self::Left, Self::Right, Self::None];

    /// `MoveDirection.map(direction)`.
    pub fn map(self, direction: Direction) -> Direction {
        match self {
            Self::Front => direction,
            Self::Left => counter_clockwise(direction),
            Self::Right => clockwise(direction),
            Self::None => direction,
        }
    }

    /// `MoveDirection.getNext`, the cycle the default steers through.
    pub fn next(self) -> Self {
        match self {
            Self::Front => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Front,
            Self::None => Self::None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Left => "left",
            Self::Right => "right",
            Self::None => "none",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::VALUES
            .into_iter()
            .find(|direction| direction.name().eq_ignore_ascii_case(name))
    }

    /// `MoveDirection.fromDirections(from, to)`.
    pub fn from_directions(from: Direction, to: Direction) -> Self {
        for move_direction in Self::VALUES {
            if move_direction.map(from) == to {
                return move_direction;
            }
        }
        Self::None
    }
}

/// The junction block's three-way mode, upstream `JunctionMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JunctionMode {
    ForcedCenter,
    ForcedContinue,
    Automatic,
}

impl JunctionMode {
    pub const VALUES: [Self; 3] = [Self::ForcedCenter, Self::ForcedContinue, Self::Automatic];

    pub fn name(self) -> &'static str {
        match self {
            Self::ForcedCenter => "forced_center",
            Self::ForcedContinue => "forced_continue",
            Self::Automatic => "automatic",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::VALUES
            .into_iter()
            .find(|mode| mode.name().eq_ignore_ascii_case(name))
    }

    /// The next mode the wrench cycles to (`HyperJunctionBlock.onWrenched`).
    pub fn wrenched(self) -> Self {
        match self {
            Self::Automatic => Self::ForcedContinue,
            Self::ForcedContinue => Self::ForcedCenter,
            Self::ForcedCenter => Self::Automatic,
        }
    }
}

/// A junction's state the steering rules read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct JunctionState {
    pub mode: JunctionMode,
    pub facing: Direction,
}

/// `HyperJunctionBlock.getConnectedFaces(state)` for the automatic mode.
pub fn automatic_faces(facing: Direction) -> [Direction; 3] {
    [clockwise(facing), counter_clockwise(facing), facing]
}

/// `JunctionDirectionUtils.getConnectedFaces`, by state.
pub fn junction_connected_faces(
    junction: JunctionState,
    player_entrance_face: Option<Direction>,
) -> Vec<Direction> {
    match junction.mode {
        JunctionMode::ForcedContinue => match player_entrance_face {
            Some(face) if face == junction.facing => vec![counter_clockwise(junction.facing)],
            _ => vec![
                clockwise(junction.facing),
                counter_clockwise(junction.facing),
            ],
        },
        JunctionMode::ForcedCenter => match player_entrance_face {
            Some(face) if face != junction.facing => vec![junction.facing],
            _ => vec![clockwise(junction.facing)],
        },
        JunctionMode::Automatic => automatic_faces(junction.facing).to_vec(),
    }
}

fn is_valid_exit(faces: &[Direction], candidate: Direction, entrance: Direction) -> bool {
    faces
        .iter()
        .any(|face| *face == candidate && *face != entrance)
}

/// `JunctionDirectionUtils.resolveValidDirectionTuple` without the level read:
/// `(chosen direction, move direction)`, or `None` when no exit is valid.
pub fn resolve_direction(
    requested: MoveDirection,
    junction: JunctionState,
    junction_direction: Direction,
) -> Option<(Direction, MoveDirection)> {
    let mut candidate = requested.map(junction_direction);
    let entrance_face = junction_direction.opposite();
    let connected = junction_connected_faces(junction, Some(entrance_face));
    if !is_valid_exit(&connected, candidate, entrance_face) {
        if !is_valid_exit(&connected, junction_direction, entrance_face) {
            return None;
        }
        candidate = junction_direction;
    }
    Some((
        candidate,
        MoveDirection::from_directions(junction_direction, candidate),
    ))
}

/// `Rotation.rotate(Direction)` for a structure rotation.
pub fn rotate_direction(direction: Direction, rotation: mod_api::StructureRotation) -> Direction {
    use mod_api::StructureRotation;
    match rotation {
        StructureRotation::None => direction,
        StructureRotation::Clockwise90 => match direction {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            Direction::West => Direction::North,
            other => other,
        },
        StructureRotation::Clockwise180 => direction.opposite(),
        StructureRotation::Counterclockwise90 => match direction {
            Direction::North => Direction::West,
            Direction::West => Direction::South,
            Direction::South => Direction::East,
            Direction::East => Direction::North,
            other => other,
        },
        _ => direction,
    }
}

/// `Mirror.mirror(Direction)` for a structure mirror.
pub fn mirror_direction(direction: Direction, mirror: mod_api::StructureMirror) -> Direction {
    use mod_api::StructureMirror;
    match mirror {
        StructureMirror::LeftRight => match direction {
            Direction::North => Direction::South,
            Direction::South => Direction::North,
            other => other,
        },
        StructureMirror::FrontBack => match direction {
            Direction::East => Direction::West,
            Direction::West => Direction::East,
            other => other,
        },
        _ => direction,
    }
}

/// The default steering of a junction: try RIGHT, then the next move direction,
/// as `TravelPathMover.resolveDefaultDirection` does.
pub fn default_junction_direction(
    junction: JunctionState,
    junction_direction: Direction,
) -> Option<Direction> {
    let mut move_direction = MoveDirection::Right;
    loop {
        if let Some((direction, _)) =
            resolve_direction(move_direction, junction, junction_direction)
        {
            return Some(direction);
        }
        move_direction = move_direction.next();
        if move_direction == MoveDirection::Right {
            return None;
        }
    }
}

/// `TubeUtils.calculateTravelSpeed`: RPM to blocks per tick, with the default
/// speed multiplier of 1.
pub fn calculate_travel_speed(tube_speed: f32) -> f32 {
    let tube_speed = tube_speed * 1.0;
    (0.4333 * (1.0f32).min(tube_speed / 16.0)) + (tube_speed / 240.0)
}

/// `HypertubeBlock.getState`: only one axis may be on, with east-west winning
/// over up-down and both over north-south.
pub fn tube_axis_flags(directions: &[Direction], connected: bool) -> (bool, bool, bool, bool) {
    let north_south = directions
        .iter()
        .any(|d| matches!(d, Direction::North | Direction::South));
    let east_west = directions
        .iter()
        .any(|d| matches!(d, Direction::East | Direction::West));
    let up_down = directions
        .iter()
        .any(|d| matches!(d, Direction::Up | Direction::Down));
    let east_west = east_west && !north_south;
    let up_down = up_down && !north_south && !east_west;
    (
        north_south,
        east_west,
        up_down,
        connected && (north_south || east_west || up_down),
    )
}

/// `HypertubeBlock.getPlacementFacing`: the player's look direction snapped to
/// the nearest axis.
pub fn placement_facing(pitch: f32, player_direction: Direction) -> Direction {
    if pitch < -45.0 {
        Direction::Up
    } else if pitch > 45.0 {
        Direction::Down
    } else {
        player_direction
    }
}

/// `RayCastUtils.getFromPlayer`: the direction a connection endpoint takes from
/// the player's view. Unlike [`placement_facing`] the pitch signs are swapped.
pub fn connection_direction(yaw: f32, pitch: f32) -> Direction {
    if pitch < -45.0 {
        return Direction::Down;
    }
    if pitch > 45.0 {
        return Direction::Up;
    }
    crate::math::horizontal_facing(yaw).opposite()
}

/// `TravelConstants.NEEDED_SPEED`: the RPM an entrance needs to pull.
pub const NEEDED_SPEED: f32 = 16.0;
/// `TravelConstants.DEFAULT_TRAVEL_TIME` in milliseconds.
pub const DEFAULT_TRAVEL_TIME: i64 = 2000;
/// `TravelConstants.DEFAULT_AFTER_TUBE_CAMERA`.
pub const DEFAULT_AFTER_TUBE_CAMERA: i64 = 1500;

/// Direction the traveller leaves on, from a direction vector, as
/// `TravelPathMover.handleEntityDirection` turns it.
pub fn rotation_for_direction(direction: Vec3d) -> (f32, f32) {
    let yaw = (f64::atan2(-direction.x, direction.z)).to_degrees() as f32;
    let pitch = (f64::atan2(
        -direction.y,
        (direction.x * direction.x + direction.z * direction.z).sqrt(),
    ))
    .to_degrees() as f32;
    (yaw, pitch)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn move_direction_maps_and_cycles() {
        assert_eq!(MoveDirection::Front.map(Direction::North), Direction::North);
        assert_eq!(MoveDirection::Left.map(Direction::North), Direction::West);
        assert_eq!(MoveDirection::Right.map(Direction::North), Direction::East);
        assert_eq!(MoveDirection::Right.next(), MoveDirection::Front);
        assert_eq!(MoveDirection::None.next(), MoveDirection::None);
        assert_eq!(
            MoveDirection::from_directions(Direction::North, Direction::East),
            MoveDirection::Right
        );
        assert_eq!(
            MoveDirection::from_directions(Direction::North, Direction::North),
            MoveDirection::Front
        );
        for direction in MoveDirection::VALUES {
            assert_eq!(MoveDirection::from_name(direction.name()), Some(direction));
        }
    }

    #[test]
    fn junction_faces_follow_the_mode() {
        let junction = JunctionState {
            mode: JunctionMode::Automatic,
            facing: Direction::North,
        };
        assert_eq!(
            junction_connected_faces(junction, None),
            vec![Direction::East, Direction::West, Direction::North]
        );
        let forced = JunctionState {
            mode: JunctionMode::ForcedContinue,
            facing: Direction::North,
        };
        // Entering through the facing side leaves on its counter-clockwise side.
        assert_eq!(
            junction_connected_faces(forced, Some(Direction::North)),
            vec![Direction::West]
        );
        // From any other side both turns are open.
        assert_eq!(
            junction_connected_faces(forced, Some(Direction::South)),
            vec![Direction::East, Direction::West]
        );
        let centre = JunctionState {
            mode: JunctionMode::ForcedCenter,
            facing: Direction::North,
        };
        assert_eq!(
            junction_connected_faces(centre, Some(Direction::East)),
            vec![Direction::North]
        );
        assert_eq!(
            junction_connected_faces(centre, Some(Direction::North)),
            vec![Direction::East]
        );
    }

    #[test]
    fn wrench_cycles_modes() {
        assert_eq!(
            JunctionMode::Automatic.wrenched(),
            JunctionMode::ForcedContinue
        );
        assert_eq!(
            JunctionMode::ForcedContinue.wrenched(),
            JunctionMode::ForcedCenter
        );
        assert_eq!(
            JunctionMode::ForcedCenter.wrenched(),
            JunctionMode::Automatic
        );
    }

    #[test]
    fn resolve_prefers_the_requested_exit_then_straight_ahead() {
        let junction = JunctionState {
            mode: JunctionMode::Automatic,
            facing: Direction::North,
        };
        // Arriving from the south and moving north: the entrance face is the south one.
        let entry = Direction::North;
        let (chosen, moved) = resolve_direction(MoveDirection::Right, junction, entry).unwrap();
        assert_eq!(chosen, Direction::East);
        assert_eq!(moved, MoveDirection::Right);

        let (chosen, _) = resolve_direction(MoveDirection::Front, junction, entry).unwrap();
        assert_eq!(chosen, Direction::North);

        let (chosen, _) = resolve_direction(MoveDirection::Left, junction, entry).unwrap();
        assert_eq!(chosen, Direction::West);
    }

    #[test]
    fn default_direction_prefers_right() {
        let junction = JunctionState {
            mode: JunctionMode::Automatic,
            facing: Direction::North,
        };
        assert_eq!(
            default_junction_direction(junction, Direction::North),
            Some(Direction::East)
        );
    }

    #[test]
    fn structure_rotation_turns_facings() {
        use mod_api::StructureRotation;
        assert_eq!(
            rotate_direction(Direction::North, StructureRotation::Clockwise90),
            Direction::East
        );
        assert_eq!(
            rotate_direction(Direction::East, StructureRotation::Clockwise180),
            Direction::West
        );
        assert_eq!(
            rotate_direction(Direction::Up, StructureRotation::Clockwise90),
            Direction::Up
        );
        assert_eq!(
            rotate_direction(Direction::Up, StructureRotation::Clockwise180),
            Direction::Down
        );
        assert_eq!(
            rotate_direction(Direction::North, StructureRotation::Counterclockwise90),
            Direction::West
        );
    }

    #[test]
    fn structure_mirror_flips_one_axis() {
        use mod_api::StructureMirror;
        assert_eq!(
            mirror_direction(Direction::North, StructureMirror::LeftRight),
            Direction::South
        );
        assert_eq!(
            mirror_direction(Direction::East, StructureMirror::LeftRight),
            Direction::East
        );
        assert_eq!(
            mirror_direction(Direction::East, StructureMirror::FrontBack),
            Direction::West
        );
        assert_eq!(
            mirror_direction(Direction::North, StructureMirror::FrontBack),
            Direction::North
        );
    }

    #[test]
    fn travel_speed_matches_upstream_formula() {
        assert!((calculate_travel_speed(0.0) - 0.0).abs() < 1e-9);
        assert!((calculate_travel_speed(16.0) - 0.5).abs() < 1e-4);
        assert!((calculate_travel_speed(256.0) - 1.5).abs() < 1e-4);
        // Below the needed speed the first term scales linearly.
        assert!((calculate_travel_speed(8.0) - (0.4333 / 2.0 + 8.0 / 240.0)).abs() < 1e-4);
    }

    #[test]
    fn only_one_tube_axis_wins() {
        assert_eq!(
            tube_axis_flags(&[Direction::North, Direction::East], true),
            (true, false, false, true)
        );
        assert_eq!(
            tube_axis_flags(&[Direction::East, Direction::Up], true),
            (false, true, false, true)
        );
        assert_eq!(
            tube_axis_flags(&[Direction::Up], true),
            (false, false, true, true)
        );
        assert_eq!(tube_axis_flags(&[], true), (false, false, false, false));
    }

    #[test]
    fn placement_facing_snaps_pitch() {
        assert_eq!(placement_facing(-60.0, Direction::North), Direction::Up);
        assert_eq!(placement_facing(60.0, Direction::North), Direction::Down);
        assert_eq!(placement_facing(10.0, Direction::North), Direction::North);
    }

    #[test]
    fn connection_direction_swaps_pitch_and_opposes_yaw() {
        assert_eq!(connection_direction(0.0, 0.0), Direction::North);
        assert_eq!(connection_direction(90.0, 0.0), Direction::East);
        assert_eq!(connection_direction(0.0, -60.0), Direction::Down);
        assert_eq!(connection_direction(0.0, 60.0), Direction::Up);
    }

    #[test]
    fn rotation_faces_along_the_path() {
        let (yaw, pitch) = rotation_for_direction(Vec3d::new(0.0, 0.0, 1.0));
        assert!((yaw - 0.0).abs() < 1e-5);
        assert!((pitch - 0.0).abs() < 1e-5);
        let (yaw, _) = rotation_for_direction(Vec3d::new(-1.0, 0.0, 0.0));
        assert!((yaw - 90.0).abs() < 1e-5);
        let (_, pitch) = rotation_for_direction(Vec3d::new(0.0, -1.0, 0.0));
        assert!((pitch - 90.0).abs() < 1e-5);
    }
}
