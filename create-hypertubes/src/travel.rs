//! The travel path through a tube network and the mover that walks an entity
//! along it.
//!
//! Ported from upstream's `TravelPathData` and `TravelPathMover`. The path is
//! built by walking tube blocks from an entrance, following tube connections and
//! Bezier curves; the mover advances a fixed distance per tick, handles action
//! points and ends at a junction or exit.

use crate::connection::{Connection, SimpleConnection};
use crate::engine::{JunctionState, default_junction_direction};
use crate::math::{Vec3d, center, nearest_direction};
use mod_api::Direction;
use std::collections::BTreeSet;

/// What the path builder can ask of a level. Implemented for the live game in
/// [`crate::travel_runtime`] and by an in-memory world in the tests.
pub trait TubeWorld {
    /// The block id at `pos`, when loaded.
    fn block_id(&self, pos: [i32; 3]) -> Option<String>;
    /// `ITubeConnection.getConnectedFaces` for a tube block's state.
    fn connected_faces(&self, pos: [i32; 3]) -> Vec<Direction>;
    /// `ITubeConnection.canTravelConnect(level, pos, facing)`.
    fn can_travel_connect(&self, pos: [i32; 3], facing: Direction) -> bool;
    /// The stored connections of the block entity at `pos`.
    fn connections(&self, pos: [i32; 3]) -> Vec<Connection>;
    /// `ITubeConnectionEntity.isConnected`.
    fn is_connected(&self, pos: [i32; 3]) -> bool;
    /// A block with an action (`ITubeActionPoint`, or any tube attachment).
    fn is_action_point(&self, pos: [i32; 3]) -> bool;
    /// `ITubeConnectionEntity.getConnectionInDirection`.
    fn connection_in_direction(&self, pos: [i32; 3], direction: Direction) -> Option<Connection>;
    /// `ITubeConnectionEntity.getThisConnectionFrom`.
    fn this_connection_from(&self, pos: [i32; 3], simple: SimpleConnection) -> Option<Connection>;
    /// `Some(connection count)` when `pos` is a junction block with its block entity.
    fn junction_connection_count(&self, pos: [i32; 3]) -> Option<usize>;
    /// `ITubeConnectionEntity.getExitDirection`.
    fn exit_direction(&self, pos: [i32; 3], junction_direction: Option<Direction>)
    -> Option<Vec3d>;
    /// The junction's state, for steering.
    fn junction_state(&self, pos: [i32; 3]) -> Option<JunctionState>;
}

/// The path a traveller takes: sampled points, the blocks they pass, action
/// points and how the path ends.
#[derive(Clone, Debug, Default)]
pub struct TravelPathData {
    pub travel_points: Vec<Vec3d>,
    bezier_connections: Vec<u64>,
    block_connections: Vec<[i32; 3]>,
    pub action_points: BTreeSet<[i32; 3]>,
    pub finish_with_junction: bool,
    pub junction_direction: Option<Direction>,
}

impl TravelPathData {
    /// `new TravelPathData(facingDirection, level, entrancePos)`.
    pub fn build(world: &dyn TubeWorld, entrance_pos: [i32; 3], facing: Direction) -> Self {
        let mut data = Self::default();
        data.travel_points.push(center(entrance_pos));
        data.block_connections.push(entrance_pos);
        let first_pipe = crate::math::relative(entrance_pos, facing);
        data.travel_points.push(center(first_pipe));
        data.block_connections.push(first_pipe);
        data.walk(world, entrance_pos, true, facing);
        data.walk(world, first_pipe, false, facing);
        data.check_and_remove_near_points();
        data
    }

    pub fn last_block_pos(&self) -> Option<[i32; 3]> {
        self.block_connections.last().copied()
    }

    /// `getEndDirection`: the exit direction of the last block entity.
    pub fn end_direction(&self, world: &dyn TubeWorld) -> Option<Vec3d> {
        let last = self.last_block_pos()?;
        world.exit_direction(last, self.junction_direction)
    }

    fn check_and_remove_near_points(&mut self) {
        if self.travel_points.len() < 2 {
            return;
        }
        let mut last_point = self.travel_points[0];
        let mut i = 1;
        while i < self.travel_points.len() {
            let current = self.travel_points[i];
            // Upstream compares distanceToSqr against 0.8 (not 0.8 squared).
            if last_point.distance_to_sqr(current) < 0.8 {
                self.travel_points.remove(i);
                continue;
            }
            last_point = current;
            i += 1;
        }
    }

    /// `addTravelPoint(pos, level, entrance, connectingFrom)`, iterative where the
    /// Java recurses only in tail position.
    fn walk(
        &mut self,
        world: &dyn TubeWorld,
        start: [i32; 3],
        entrance: bool,
        connecting_from: Direction,
    ) {
        let mut pos = start;
        let mut entrance = entrance;
        // Java's `connectingFrom` is nullable and only a junction reads it.
        let mut connecting_from = Some(connecting_from);
        loop {
            if world.is_action_point(pos) {
                self.action_points.insert(pos);
            }

            if let Some(count) = world.junction_connection_count(pos)
                && !entrance
            {
                if count > 2 {
                    self.junction_direction = connecting_from;
                    self.block_connections.push(pos);
                    self.travel_points.push(center(pos));
                    self.finish_with_junction = true;
                    return;
                }
                if count == 1 {
                    self.junction_direction = connecting_from;
                }
            }

            if let Some((next, next_entrance, next_connecting)) =
                self.add_curved_travel_point(world, pos, entrance, connecting_from)
            {
                pos = next;
                entrance = next_entrance;
                connecting_from = next_connecting;
                continue;
            }

            let Some(block) = world.block_id(pos) else {
                return;
            };
            if !is_tube_connection(&block) {
                return;
            }
            let connected_faces = world.connected_faces(pos);
            let mut advanced = false;
            for direction in connected_faces {
                let next_pipe = crate::math::relative(pos, direction);
                if self.block_connections.contains(&next_pipe) {
                    continue;
                }
                let Some(next_block) = world.block_id(next_pipe) else {
                    continue;
                };
                if !is_tube_connection(&next_block) {
                    continue;
                }
                if !world.can_travel_connect(next_pipe, direction) && !world.is_connected(next_pipe)
                {
                    continue;
                }
                self.travel_points.push(center(next_pipe));
                self.block_connections.push(next_pipe);
                pos = next_pipe;
                entrance = false;
                connecting_from = Some(direction);
                advanced = true;
                break;
            }
            if !advanced {
                return;
            }
        }
    }

    /// `addCurvedTravelPoint`: follows a Bezier connection out of `pos`, returning
    /// the block it lands on and whether that block is an entrance.
    fn add_curved_travel_point(
        &mut self,
        world: &dyn TubeWorld,
        pos: [i32; 3],
        entrance: bool,
        facing: Option<Direction>,
    ) -> Option<([i32; 3], bool, Option<Direction>)> {
        let mut connections = world.connections(pos);
        if entrance {
            match facing.and_then(|facing| world.connection_in_direction(pos, facing)) {
                Some(connection) => connections = vec![connection],
                None => {}
            }
        }
        for connection in connections {
            let (bezier, inverse, current_from_pos) = match &connection {
                Connection::Simple(simple) => {
                    let Some(from_tube_connection) = world.this_connection_from(pos, *simple)
                    else {
                        continue;
                    };
                    let Connection::Bezier(bezier) = from_tube_connection else {
                        continue;
                    };
                    (bezier, true, simple.pos)
                }
                Connection::Bezier(bezier) => (bezier.clone(), false, pos),
            };
            if self.bezier_connections.contains(&bezier.id) {
                continue;
            }
            let mut bezier_points = bezier.bezier_points(current_from_pos);
            if inverse {
                bezier_points.reverse();
            }
            let mut entrance_direction = None;
            if bezier_points.len() >= 2 {
                let second_to_last = bezier_points[bezier_points.len() - 2];
                let last = bezier_points[bezier_points.len() - 1];
                let arrival = last.subtract(second_to_last);
                if arrival.length_squared() > 0.01 {
                    entrance_direction = Some(nearest_direction(arrival));
                }
            }
            bezier_points.pop();
            if !bezier_points.is_empty() {
                bezier_points.remove(0);
            }
            self.travel_points.extend(bezier_points);
            self.bezier_connections.push(bezier.id);

            let stored_from = bezier.from.pos;
            let Some(to_connection) = bezier.to else {
                continue;
            };
            let stored_to = to_connection.pos;
            let offset = [
                stored_to[0] - stored_from[0],
                stored_to[1] - stored_from[1],
                stored_to[2] - stored_from[2],
            ];
            let current_to_pos = [
                current_from_pos[0] + offset[0],
                current_from_pos[1] + offset[1],
                current_from_pos[2] + offset[2],
            ];
            let (to_pos_final, from_pos_final) = if inverse {
                (current_from_pos, current_to_pos)
            } else {
                (current_to_pos, current_from_pos)
            };
            if !self.block_connections.contains(&from_pos_final) {
                self.block_connections.push(from_pos_final);
                if world.is_action_point(from_pos_final) {
                    self.action_points.insert(from_pos_final);
                }
            }
            if !self.block_connections.contains(&to_pos_final) {
                self.block_connections.push(to_pos_final);
                if world.is_action_point(to_pos_final) {
                    self.action_points.insert(to_pos_final);
                }
            }
            return Some((to_pos_final, false, entrance_direction));
        }
        None
    }
}

/// The four tube blocks are `ITubeConnection`s; the filler is not.
pub fn is_tube_connection(block_id: &str) -> bool {
    matches!(
        block_id,
        "create_hypertube:hypertube"
            | "create_hypertube:hypertube_entrance"
            | "create_hypertube:hypertube_accelerator"
            | "create_hypertube:hypertube_junction"
    )
}

/// What one tick of the mover did.
#[derive(Clone, Debug, PartialEq)]
pub enum TickOutcome {
    Move {
        pos: Vec3d,
        direction: Vec3d,
        segment: usize,
    },
    Finish {
        forced: bool,
    },
}

/// A tick's action points (to run before the move) and its outcome.
#[derive(Clone, Debug, PartialEq)]
pub struct TickResult {
    pub actions: Vec<[i32; 3]>,
    pub outcome: TickOutcome,
}

/// The junction data a mover keeps.
#[derive(Clone, Copy, Debug, Default)]
pub struct JunctionTravel {
    pub is_junction: bool,
    pub junction_direction: Option<Direction>,
    pub chosen_direction: Option<Direction>,
}

/// `TravelPathMover`: advances an entity along a path at a fixed speed.
#[derive(Clone, Debug)]
pub struct TravelPathMover {
    pub path_points: Vec<Vec3d>,
    pub action_points: BTreeSet<[i32; 3]>,
    active_action_points: BTreeSet<[i32; 3]>,
    pub travel_speed: f32,
    pub last_pos: [i32; 3],
    pub junction: JunctionTravel,
    current_segment: usize,
    current_start: Vec3d,
    current_end: Vec3d,
    total_distance: f64,
    traveled: f64,
    finished: bool,
    last_direction: Vec3d,
}

impl TravelPathMover {
    /// The constructor, given the entity's start position, the junction state
    /// (when the path ends at one) and the exit direction.
    pub fn new(
        mut data: TravelPathData,
        entrance_pos: [i32; 3],
        entity_pos: Vec3d,
        travel_speed: f32,
        junction_state: Option<JunctionState>,
        end_direction: Option<Vec3d>,
    ) -> Option<Self> {
        let last_pos = data.last_block_pos()?;
        let mut active_action_points = BTreeSet::new();
        active_action_points.insert(entrance_pos);
        data.action_points.insert(last_pos);
        let path_points = std::mem::take(&mut data.travel_points);
        let action_points = std::mem::take(&mut data.action_points);

        let mut mover = Self {
            current_start: entity_pos,
            current_end: path_points
                .first()
                .copied()?
                .subtract(Vec3d::new(0.0, 0.25, 0.0)),
            path_points,
            action_points,
            active_action_points,
            travel_speed,
            last_pos,
            junction: JunctionTravel {
                is_junction: data.finish_with_junction,
                junction_direction: data.junction_direction,
                chosen_direction: None,
            },
            current_segment: 0,
            total_distance: 0.0,
            traveled: 0.0,
            finished: false,
            last_direction: Vec3d::ZERO,
        };

        let path_length = mover.path_length();
        if mover.current_start.distance_to_sqr(mover.current_end) > path_length * path_length {
            mover.current_start = mover.current_end;
        }
        mover.total_distance = mover.current_start.distance_to(mover.current_end);
        mover.traveled = 0.0;

        if mover.junction.is_junction {
            mover.junction.chosen_direction =
                resolve_default_direction(junction_state, mover.junction.junction_direction);
            return Some(mover);
        }
        mover.last_direction = match end_direction {
            Some(direction) => direction,
            None => {
                if mover.path_points.len() < 2 {
                    Vec3d::new(0.0, 0.0, 1.0)
                } else {
                    let last = mover.path_points[mover.path_points.len() - 1];
                    let previous = mover.path_points[mover.path_points.len() - 2];
                    last.subtract(previous).normalize()
                }
            }
        };
        let last = *mover.path_points.last()?;
        mover.path_points.push(last.add(mover.last_direction));
        Some(mover)
    }

    fn path_length(&self) -> f64 {
        let mut length = 0.0;
        for i in 1..self.path_points.len() {
            length += self.path_points[i - 1].distance_to(self.path_points[i]);
        }
        length
    }

    /// `tickEntity` without the entity side effects: drains actions, advances the
    /// path and returns where the entity should be.
    pub fn tick(&mut self) -> TickResult {
        let actions: Vec<[i32; 3]> = self.active_action_points.iter().copied().collect();
        for action in &actions {
            self.active_action_points.remove(action);
            self.action_points.remove(action);
        }

        if self.finished {
            return TickResult {
                actions,
                outcome: TickOutcome::Finish { forced: false },
            };
        }

        let mut remaining = self.travel_speed as f64;
        while remaining >= self.total_distance - self.traveled {
            remaining -= self.total_distance - self.traveled;
            self.current_segment += 1;
            if self.current_segment >= self.path_points.len() {
                return TickResult {
                    actions,
                    outcome: TickOutcome::Finish { forced: false },
                };
            }
            self.current_start = self.current_end;
            self.current_end =
                self.path_points[self.current_segment].subtract(Vec3d::new(0.0, 0.25, 0.0));
            self.total_distance = self.current_start.distance_to(self.current_end);
            self.traveled = 0.0;
        }
        self.traveled += remaining;

        let t = if self.total_distance == 0.0 {
            0.0
        } else {
            self.traveled / self.total_distance
        };
        let pos = self.current_start.lerp(self.current_end, t);
        let direction = self.current_end.subtract(self.current_start).normalize();

        TickResult {
            actions,
            outcome: TickOutcome::Move {
                pos,
                direction,
                segment: self.current_segment,
            },
        }
    }

    /// `handleActionPoint`: the client reported reaching a point.
    pub fn handle_action_point(&mut self, action: [i32; 3]) {
        if self.action_points.remove(&action) {
            self.active_action_points.insert(action);
        }
    }

    /// `setChosenDirection`: a traveller steered at a junction.
    pub fn set_chosen_direction(&mut self, direction: Direction) {
        self.junction.chosen_direction = Some(direction);
        self.last_direction = Vec3d::at_lower_corner_of(direction.normal());
        if self.path_points.len() >= 2 {
            self.path_points.pop();
            if let Some(last) = self.path_points.last().copied() {
                self.path_points.push(last.add(self.last_direction));
            }
        }
    }

    pub fn last_direction(&self) -> Vec3d {
        self.last_direction
    }

    pub fn set_travel_speed(&mut self, speed: f32) {
        self.travel_speed = speed;
    }
}

/// `resolveDefaultDirection`: RIGHT first, then the next move direction.
pub fn resolve_default_direction(
    junction: Option<JunctionState>,
    junction_direction: Option<Direction>,
) -> Option<Direction> {
    let (Some(junction), Some(junction_direction)) = (junction, junction_direction) else {
        return Some(Direction::North);
    };
    default_junction_direction(junction, junction_direction)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connection::BezierConnection;
    use crate::engine::JunctionMode;
    use std::collections::HashMap;

    #[derive(Default)]
    struct TestWorld {
        blocks: HashMap<[i32; 3], String>,
        connections: HashMap<[i32; 3], Vec<Connection>>,
        connected_faces: HashMap<[i32; 3], Vec<Direction>>,
        junctions: HashMap<[i32; 3], JunctionState>,
        actions: BTreeSet<[i32; 3]>,
    }

    impl TestWorld {
        fn tube(mut self, pos: [i32; 3], id: &str) -> Self {
            self.blocks.insert(pos, format!("create_hypertube:{id}"));
            self.connected_faces
                .insert(pos, vec![Direction::North, Direction::South]);
            self
        }
        fn entrance(mut self, pos: [i32; 3], facing: Direction) -> Self {
            self.blocks
                .insert(pos, "create_hypertube:hypertube_entrance".into());
            self.connected_faces.insert(pos, vec![facing.opposite()]);
            self
        }
        fn junction(mut self, pos: [i32; 3], facing: Direction) -> Self {
            self.blocks
                .insert(pos, "create_hypertube:hypertube_junction".into());
            self.connected_faces.insert(
                pos,
                vec![
                    crate::math::clockwise(facing),
                    crate::math::counter_clockwise(facing),
                    facing,
                ],
            );
            self.junctions.insert(
                pos,
                JunctionState {
                    mode: JunctionMode::Automatic,
                    facing,
                },
            );
            self
        }
        fn connection(mut self, pos: [i32; 3], connection: Connection) -> Self {
            self.connections.entry(pos).or_default().push(connection);
            self
        }
        fn action(mut self, pos: [i32; 3]) -> Self {
            self.actions.insert(pos);
            self
        }
    }

    impl TubeWorld for TestWorld {
        fn block_id(&self, pos: [i32; 3]) -> Option<String> {
            self.blocks.get(&pos).cloned()
        }
        fn connected_faces(&self, pos: [i32; 3]) -> Vec<Direction> {
            self.connected_faces.get(&pos).cloned().unwrap_or_default()
        }
        fn can_travel_connect(&self, pos: [i32; 3], facing: Direction) -> bool {
            let Some(block) = self.block_id(pos) else {
                return false;
            };
            if !is_tube_connection(&block) {
                return false;
            }
            let other = crate::math::relative(pos, facing);
            let Some(other_block) = self.block_id(other) else {
                return false;
            };
            if !is_tube_connection(&other_block) {
                return false;
            }
            let faces = self.connected_faces(other);
            faces.is_empty() || faces.contains(&facing)
        }
        fn connections(&self, pos: [i32; 3]) -> Vec<Connection> {
            self.connections.get(&pos).cloned().unwrap_or_default()
        }
        fn is_connected(&self, pos: [i32; 3]) -> bool {
            !self.connections(pos).is_empty()
        }
        fn is_action_point(&self, pos: [i32; 3]) -> bool {
            self.actions.contains(&pos)
                || self.block_id(pos).as_deref() == Some("create_hypertube:hypertube_accelerator")
        }
        fn connection_in_direction(
            &self,
            pos: [i32; 3],
            direction: Direction,
        ) -> Option<Connection> {
            self.connections(pos).into_iter().find(|connection| {
                connection.this_connection().pos == pos
                    && connection.this_connection().direction == direction
            })
        }
        fn this_connection_from(
            &self,
            _pos: [i32; 3],
            simple: SimpleConnection,
        ) -> Option<Connection> {
            for connections in self.connections.values() {
                for connection in connections {
                    if let Connection::Bezier(bezier) = connection
                        && bezier.from.pos == simple.pos
                        && bezier.from.direction == simple.direction
                    {
                        return Some(connection.clone());
                    }
                }
            }
            None
        }
        fn junction_connection_count(&self, pos: [i32; 3]) -> Option<usize> {
            if self.junctions.contains_key(&pos) {
                Some(self.connections(pos).len())
            } else {
                None
            }
        }
        fn exit_direction(
            &self,
            pos: [i32; 3],
            _junction_direction: Option<Direction>,
        ) -> Option<Vec3d> {
            let connection = self.connections(pos).into_iter().next()?;
            Some(Vec3d::at_lower_corner_of(
                connection.this_connection().direction.opposite().normal(),
            ))
        }
        fn junction_state(&self, pos: [i32; 3]) -> Option<JunctionState> {
            self.junctions.get(&pos).copied()
        }
    }

    #[test]
    fn a_straight_line_of_tubes_builds_a_path() {
        let world = TestWorld::default()
            .entrance([0, 0, 0], Direction::South)
            .tube([0, 0, 1], "hypertube")
            .tube([0, 0, 2], "hypertube")
            .tube([0, 0, 3], "hypertube");
        let path = TravelPathData::build(&world, [0, 0, 0], Direction::South);
        let blocks: Vec<[i32; 3]> = path.block_connections.clone();
        // The dead-end tube at [0, 0, 3] is not entered: upstream skips a next pipe
        // that cannot continue in this direction and has no connection.
        assert_eq!(blocks, vec![[0, 0, 0], [0, 0, 1], [0, 0, 2]]);
        assert!(path.travel_points.len() >= 3);
        assert!(!path.finish_with_junction);
        assert_eq!(path.last_block_pos(), Some([0, 0, 2]));
    }

    #[test]
    fn a_bezier_connection_is_followed_to_its_far_end() {
        let from = SimpleConnection::new([0, 0, 1], Direction::East, 0.0);
        let to = SimpleConnection::new([5, 0, 1], Direction::East, 0.0);
        let bezier = BezierConnection::new(from, Some(to));
        let world = TestWorld::default()
            .entrance([0, 0, 0], Direction::South)
            .tube([0, 0, 1], "hypertube")
            .tube([5, 0, 1], "hypertube")
            .connection([0, 0, 1], Connection::Bezier(bezier))
            .connection([5, 0, 1], Connection::Simple(from));
        let path = TravelPathData::build(&world, [0, 0, 0], Direction::South);
        assert!(path.block_connections.contains(&[5, 0, 1]));
        assert!(path.travel_points.len() > 4);
    }

    #[test]
    fn a_three_way_junction_ends_the_path() {
        let junction_pos = [0, 0, 2];
        let world = TestWorld::default()
            .entrance([0, 0, 0], Direction::South)
            .tube([0, 0, 1], "hypertube")
            .junction(junction_pos, Direction::North)
            .connection(
                junction_pos,
                Connection::simple([0, 0, 1], Direction::North, 0.0),
            )
            .connection(
                junction_pos,
                Connection::simple([0, 0, 3], Direction::South, 0.0),
            )
            .connection(
                junction_pos,
                Connection::simple([1, 0, 2], Direction::West, 0.0),
            );
        let path = TravelPathData::build(&world, [0, 0, 0], Direction::South);
        assert!(path.finish_with_junction);
        assert_eq!(path.junction_direction, Some(Direction::South));
        assert_eq!(path.last_block_pos(), Some(junction_pos));
    }

    #[test]
    fn action_points_are_collected() {
        let world = TestWorld::default()
            .entrance([0, 0, 0], Direction::South)
            .tube([0, 0, 1], "hypertube")
            .action([0, 0, 1]);
        let path = TravelPathData::build(&world, [0, 0, 0], Direction::South);
        assert!(path.action_points.contains(&[0, 0, 1]));
    }

    #[test]
    fn near_points_are_dropped() {
        let mut data = TravelPathData {
            travel_points: vec![
                Vec3d::new(0.0, 0.0, 0.0),
                Vec3d::new(0.1, 0.0, 0.0),
                Vec3d::new(2.0, 0.0, 0.0),
            ],
            ..Default::default()
        };
        data.check_and_remove_near_points();
        assert_eq!(data.travel_points.len(), 2);
        assert_eq!(data.travel_points[1], Vec3d::new(2.0, 0.0, 0.0));
    }

    fn straight_path() -> TravelPathData {
        TravelPathData {
            travel_points: vec![
                Vec3d::new(0.5, 0.5, 0.5),
                Vec3d::new(0.5, 0.5, 1.5),
                Vec3d::new(0.5, 0.5, 2.5),
            ],
            block_connections: vec![[0, 0, 0], [0, 0, 1], [0, 0, 2]],
            ..Default::default()
        }
    }

    #[test]
    fn mover_advances_at_its_speed() {
        let mut mover = TravelPathMover::new(
            straight_path(),
            [0, 0, 0],
            Vec3d::new(0.5, 0.5, 0.5),
            0.5,
            None,
            Some(Vec3d::new(0.0, 0.0, 1.0)),
        )
        .unwrap();
        let first = mover.tick();
        let TickOutcome::Move { pos, .. } = first.outcome else {
            panic!("expected a move");
        };
        // 0.5 blocks/tick: 0.25 to the first path point, then 0.25 into the next.
        assert!((pos.z - 0.75).abs() < 1e-9);
        let second = mover.tick();
        let TickOutcome::Move { pos, .. } = second.outcome else {
            panic!("expected a move");
        };
        assert!((pos.z - 1.25).abs() < 1e-9);
    }

    #[test]
    fn mover_finishes_at_the_end() {
        let mut mover = TravelPathMover::new(
            straight_path(),
            [0, 0, 0],
            Vec3d::new(0.5, 0.5, 0.5),
            1.0,
            None,
            Some(Vec3d::new(0.0, 0.0, 1.0)),
        )
        .unwrap();
        let mut ticks = 0;
        loop {
            ticks += 1;
            if let TickOutcome::Finish { forced } = mover.tick().outcome {
                assert!(!forced);
                break;
            }
            assert!(ticks < 20, "never finished");
        }
    }

    #[test]
    fn travel_speed_changes_and_actions_activate() {
        let mut data = straight_path();
        data.action_points.insert([0, 0, 1]);
        let mut mover = TravelPathMover::new(
            data,
            [0, 0, 0],
            Vec3d::new(0.5, 0.5, 0.5),
            0.5,
            None,
            Some(Vec3d::new(0.0, 0.0, 1.0)),
        )
        .unwrap();
        mover.set_travel_speed(0.75);
        assert_eq!(mover.travel_speed, 0.75);
        // The entrance is active from the start.
        assert_eq!(mover.tick().actions, vec![[0, 0, 0]]);
        // A reached action point activates for the next tick, as the client's
        // packet does.
        mover.handle_action_point([0, 0, 1]);
        assert!(mover.tick().actions.contains(&[0, 0, 1]));
        // It is consumed once.
        assert!(!mover.tick().actions.contains(&[0, 0, 1]));
    }

    #[test]
    fn junction_default_and_steering() {
        let junction = JunctionState {
            mode: JunctionMode::Automatic,
            facing: Direction::North,
        };
        let mut data = TravelPathData {
            travel_points: vec![Vec3d::new(0.5, 0.5, 0.5), Vec3d::new(0.5, 0.5, 1.5)],
            block_connections: vec![[0, 0, 0], [0, 0, 1]],
            finish_with_junction: true,
            junction_direction: Some(Direction::North),
            ..Default::default()
        };
        data.action_points.insert([0, 0, 1]);
        let mover = TravelPathMover::new(
            data,
            [0, 0, 0],
            Vec3d::new(0.5, 0.5, 0.5),
            0.5,
            Some(junction),
            None,
        )
        .unwrap();
        assert_eq!(mover.junction.chosen_direction, Some(Direction::East));
    }

    #[test]
    fn chosen_direction_rewrites_the_last_point() {
        let junction = JunctionState {
            mode: JunctionMode::Automatic,
            facing: Direction::North,
        };
        let data = TravelPathData {
            travel_points: vec![Vec3d::new(0.5, 0.5, 0.5), Vec3d::new(0.5, 0.5, 1.5)],
            block_connections: vec![[0, 0, 0], [0, 0, 1]],
            finish_with_junction: true,
            junction_direction: Some(Direction::North),
            ..Default::default()
        };
        let mut mover = TravelPathMover::new(
            data,
            [0, 0, 0],
            Vec3d::new(0.5, 0.5, 0.5),
            0.5,
            Some(junction),
            None,
        )
        .unwrap();
        mover.set_chosen_direction(Direction::West);
        let after = *mover.path_points.last().unwrap();
        assert_eq!(mover.junction.chosen_direction, Some(Direction::West));
        // The junction's last point is replaced with the previous point plus the
        // chosen direction.
        assert!((after.x - (-0.5)).abs() < 1e-9);
        assert!((after.z - 0.5).abs() < 1e-9);
    }
}
