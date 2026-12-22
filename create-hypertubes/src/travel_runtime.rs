//! The travel runtime: starting a trip at a tube, moving an entity along its
//! path each tick, action points, junction continuation and the exit.
//!
//! Ported from `TravelManager`, with the client-side mover folded into the
//! server-side one: the SDK's host owns the entity, so the same path data drives
//! it directly (the client only receives position updates).

use crate::block_entities::{server_tube, tube_payload, with_server};
use crate::connection::{Connection, SimpleConnection};
use crate::engine::{
    DEFAULT_AFTER_TUBE_CAMERA, DEFAULT_TRAVEL_TIME, JunctionState, calculate_travel_speed,
    rotation_for_direction,
};
use crate::machines;
use crate::math::{Vec3d, center, containing, relative};
use crate::state::AttachmentKind;
use crate::travel::{TickOutcome, TravelPathData, TravelPathMover, TubeWorld};
use mod_api::{
    Compound, Direction, EntityRef, Host, LevelRef, ServerHost, Tag, Text, TickPriority,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};

/// Where a traveller is in its trip.
#[derive(Clone, Debug)]
struct ActiveTravel {
    uuid: u128,
    entity: EntityRef,
    dimension: String,
    mover: TravelPathMover,
}

/// Upstream's per-entity persistent travel memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastTravel {
    /// The wall-clock time the tube stays "just used", as upstream stores it
    /// (`System.currentTimeMillis() + 2000`).
    pub time: i64,
    pub pos: [i32; 3],
    pub speed: f32,
}

thread_local! {
    static ACTIVE: RefCell<HashMap<u32, ActiveTravel>> = RefCell::new(HashMap::new());
    static TRAVELLING: RefCell<HashSet<u32>> = RefCell::new(HashSet::new());
    static TRAVELLING_UUIDS: RefCell<HashSet<u128>> = RefCell::new(HashSet::new());
    static LAST_TRAVEL: RefCell<HashMap<u128, LastTravel>> = RefCell::new(HashMap::new());
    /// Entities whose next hit is shrugged off, and until when (`hypertube_immunity`).
    static IMMUNE: RefCell<HashMap<u32, i64>> = RefCell::new(HashMap::new());
}

/// Wall-clock milliseconds, as upstream's `System.currentTimeMillis`.
fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or(0)
}

/// Whether an entity (by network id) is travelling right now.
pub fn is_travelling(entity_id: u32) -> bool {
    TRAVELLING.with_borrow(|set| set.contains(&entity_id))
}

/// Whether a player (by UUID) is travelling right now.
pub fn is_travelling_uuid(uuid: u128) -> bool {
    TRAVELLING_UUIDS.with_borrow(|set| set.contains(&uuid))
}

/// Whether a hit on an entity does nothing: while it travels, and once within two seconds of
/// leaving a tube. Any hit after the trip uses that up, a late one too.
pub fn shrugs_off_damage(entity_id: u32) -> bool {
    is_travelling(entity_id)
        || IMMUNE
            .with_borrow_mut(|map| map.remove(&entity_id))
            .is_some_and(|until| until >= now_ms())
}

fn grant_immunity(entity_id: u32, now: i64) {
    IMMUNE.with_borrow_mut(|map| {
        map.retain(|_, until| *until >= now);
        map.insert(entity_id, now + DEFAULT_TRAVEL_TIME);
    });
}

/// Clear every trip, as a server stop does.
pub fn clear_all() {
    ACTIVE.with_borrow_mut(HashMap::clear);
    TRAVELLING.with_borrow_mut(HashSet::clear);
    TRAVELLING_UUIDS.with_borrow_mut(HashSet::clear);
    LAST_TRAVEL.with_borrow_mut(HashMap::clear);
    IMMUNE.with_borrow_mut(HashMap::clear);
}

/// `tryStartTravel`'s cooldown and speed boost, without the level.
///
/// `None` means the tube refuses the traveller: the same tube was used within
/// the last two seconds. Otherwise `Some(speed)`, boosted by the previous trip
/// when it ended less than 1.5 s ago.
pub fn speed_after_last(
    base_speed: f32,
    last: Option<LastTravel>,
    now: i64,
    is_junction: bool,
    pos: [i32; 3],
) -> Option<f32> {
    if let Some(last) = last
        && !is_junction
        && last.pos == pos
        && last.time > now
    {
        return None;
    }
    let mut speed = base_speed;
    if let Some(last) = last
        && last.time - DEFAULT_AFTER_TUBE_CAMERA > now
        && !is_junction
    {
        speed += last.speed;
    }
    Some(speed)
}

/// `TravelManager.tryStartTravel`.
pub fn start_travel(
    host: &mut dyn ServerHost,
    entity: EntityRef,
    block_pos: [i32; 3],
    facing: Direction,
    speed: f32,
) -> bool {
    let Some(living) = host.living(entity) else {
        return false;
    };
    let Some(uuid) = entity.uuid(host) else {
        return false;
    };
    let Some(level) = entity.level(&*host) else {
        return false;
    };
    let Some(dimension) = level.dimension().id(&*host).map(str::to_owned) else {
        return false;
    };
    let Some(position) = entity.position(&*host) else {
        return false;
    };
    let is_junction = level
        .block(&*host, block_pos)
        .and_then(|block| block.id(&*host))
        .is_some_and(|id| id == "create_hypertube:hypertube_junction");

    if is_travelling(entity.id()) && !is_junction {
        return false;
    }
    if let Some(player) = living.player(&*host)
        && player.is_spectator(&*host) == Some(true)
    {
        return false;
    }

    let now = now_ms();
    let last = LAST_TRAVEL.with_borrow(|map| map.get(&uuid).copied());
    let Some(speed) = speed_after_last(speed, last, now, is_junction, block_pos) else {
        return false;
    };

    let world = HostTubeWorld {
        host: &*host,
        level,
        dimension: dimension.clone(),
    };
    let data = TravelPathData::build(&world, block_pos, facing);
    if data.travel_points.len() < 3 {
        if let Some(player) = living.player(&*host) {
            let _ = player.action_bar(
                host,
                Text::translate("hypertube.travel.too_short", Vec::new()),
            );
        }
        return false;
    }

    let junction_state = world.junction_state(block_pos);
    let end_direction = data.end_direction(&world);
    let Some(mover) = TravelPathMover::new(
        data,
        block_pos,
        Vec3d::from_array(position),
        speed,
        junction_state,
        end_direction,
    ) else {
        return false;
    };

    ACTIVE.with_borrow_mut(|map| {
        map.insert(
            entity.id(),
            ActiveTravel {
                uuid,
                entity,
                dimension,
                mover,
            },
        );
    });
    TRAVELLING.with_borrow_mut(|set| {
        set.insert(entity.id());
    });
    TRAVELLING_UUIDS.with_borrow_mut(|set| {
        set.insert(uuid);
    });
    true
}

/// One entity tick: advance a trip if this entity has one. Returns whether it
/// was travelling.
pub fn tick_entity(host: &mut dyn ServerHost, entity: EntityRef) -> bool {
    let id = entity.id();
    let Some(mut active) = ACTIVE.with_borrow_mut(|map| map.remove(&id)) else {
        return false;
    };

    let alive = entity.is_alive(&*host).unwrap_or(true);
    let spectator = host
        .living(entity)
        .and_then(|living| living.player(&*host))
        .and_then(|player| player.is_spectator(&*host))
        .unwrap_or(false);
    if !alive || spectator {
        finish_travel(host, active, true);
        return true;
    }

    let result = active.mover.tick();
    for action in result.actions {
        run_action(host, &active.dimension, action, &mut active.mover, entity);
    }
    match result.outcome {
        TickOutcome::Move { pos, direction, .. } => {
            // The client sends an action-point packet only for a block that is
            // an `ITubeActionPoint` (the accelerator); the entrance starts active.
            if let Some(level) = entity.level(&*host)
                && let Some(state) = level.block_state(&*host, containing(pos))
                && state.block().id(&*host) == Some("create_hypertube:hypertube_accelerator")
            {
                active.mover.handle_action_point(containing(pos));
            }
            let (yaw, pitch) = rotation_for_direction(direction);
            entity.teleport_to(host, pos.to_array(), Some([yaw, pitch]));
            reset_fall_distance(host, entity);
        }
        TickOutcome::Finish { forced } => {
            finish_travel(host, active, forced);
            return true;
        }
    }
    ACTIVE.with_borrow_mut(|map| {
        map.insert(id, active);
    });
    true
}

fn reset_fall_distance(host: &mut dyn ServerHost, entity: EntityRef) {
    let mut nbt = Compound::new();
    nbt.insert("FallDistance".into(), Tag::Float(0.0f32.to_bits()));
    entity.merge_nbt(host, nbt);
}

/// Run one action point: the block's own action, then its attachments'.
fn run_action(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    mover: &mut TravelPathMover,
    entity: EntityRef,
) {
    let Some(level) = entity.level(&*host) else {
        return;
    };
    let Some(block_id) = level
        .block(&*host, pos)
        .and_then(|block| block.id(&*host).map(str::to_owned))
    else {
        return;
    };
    if block_id == "create_hypertube:hypertube_accelerator" {
        accelerator_action(host, level, pos, mover, entity);
    }
    let attachments = with_server(dimension, pos, |stored| {
        stored.as_tube().map(|tube| {
            tube.attachment_directions()
                .into_iter()
                .filter_map(|direction| tube.attachment(direction))
                .collect::<Vec<_>>()
        })
    })
    .flatten()
    .unwrap_or_default();
    for attachment in attachments {
        if attachment == AttachmentKind::TubeScanner {
            scanner_action(host, level, pos, entity);
        }
    }
}

/// `HyperAcceleratorBlock.handleTravelPath`.
fn accelerator_action(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    mover: &mut TravelPathMover,
    entity: EntityRef,
) {
    let speed = crate::create_kinetics::speed(&*host, level, pos)
        .unwrap_or(0.0)
        .abs();
    let boost = calculate_travel_speed(speed) / 2.0;
    let state = level.block_state(&*host, pos);
    let accelerate = state
        .and_then(|state| machines::property(state, &*host, "accelerate"))
        .is_some_and(|value| value == "true");
    let new_speed = (mover.travel_speed + if accelerate { boost } else { -boost }).max(0.4333);
    mover.set_travel_speed(new_speed);
    let at = entity
        .position(&*host)
        .map(Vec3d::from_array)
        .unwrap_or_else(|| center(pos));
    machines::play_suction(host, level, at, 0.5, new_speed.min(1.6));
}

/// `TubeScannerAttachment.getActionPoint`: powers the block the scanner sits on.
fn scanner_action(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], entity: EntityRef) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(current) =
        machines::property(state, &*host, "power").and_then(|value| value.parse::<i32>().ok())
    else {
        return;
    };
    let is_baby = host
        .living(entity)
        .and_then(|living| living.baby(&*host))
        .unwrap_or(false);
    let new_power = if is_baby { 8 } else { 15 };
    if new_power < current {
        return;
    }
    if new_power != current {
        machines::set_property(host, level, pos, state, "power", &new_power.to_string());
    }
    let block = state.block();
    let _ = level.schedule_block_tick(host, pos, block, 20, TickPriority::Normal);
    let _ = level.update_neighbors(host, pos, state, mod_api::NeighbourUpdate::Neighbours);
}

/// `TravelManager.finishTravel`.
fn finish_travel(host: &mut dyn ServerHost, active: ActiveTravel, forced: bool) {
    let id = active.entity.id();
    TRAVELLING.with_borrow_mut(|set| {
        set.remove(&id);
    });
    TRAVELLING_UUIDS.with_borrow_mut(|set| {
        set.remove(&active.uuid);
    });

    let now = now_ms();
    LAST_TRAVEL.with_borrow_mut(|map| {
        map.insert(
            active.uuid,
            LastTravel {
                time: now + DEFAULT_TRAVEL_TIME,
                pos: active.mover.last_pos,
                speed: active.mover.travel_speed,
            },
        );
    });

    grant_immunity(id, now);

    let entity = active.entity;
    let Some(level) = entity.level(&*host) else {
        return;
    };

    if !forced && active.mover.junction.is_junction {
        let chosen = active
            .mover
            .junction
            .chosen_direction
            .unwrap_or(Direction::North);
        if start_travel(
            host,
            entity,
            active.mover.last_pos,
            chosen,
            active.mover.travel_speed,
        ) {
            machines::play_suction(host, level, center(active.mover.last_pos), 0.5, 1.2);
            return;
        }
        return;
    }

    let mut last_dir = active.mover.last_direction();
    let mut exit_pos = center(active.mover.last_pos);
    if let Some(state) = level.block_state(&*host, active.mover.last_pos)
        && state.block().id(&*host) == Some("create_hypertube:hypertube_entrance")
    {
        let facing = machines::facing(state, &*host);
        exit_pos = center(relative(active.mover.last_pos, facing.opposite()));
    }

    if forced {
        let rotation = entity.rotation(&*host).unwrap_or([0.0, 0.0]);
        let (yaw, pitch) = (rotation[0], rotation[1]);
        let rad_yaw = (yaw as f64).to_radians();
        let rad_pitch = (pitch as f64).to_radians();
        last_dir = Vec3d::new(
            -rad_yaw.sin() * rad_pitch.cos(),
            -rad_pitch.sin(),
            rad_yaw.cos() * rad_pitch.cos(),
        )
        .normalize();
        exit_pos = entity
            .position(&*host)
            .map(Vec3d::from_array)
            .unwrap_or(exit_pos);
    }

    exit_pos = exit_pos.add(last_dir.scale(0.5));
    entity.teleport_to(host, exit_pos.to_array(), None);

    let motion = last_dir.scale(f64::from(active.mover.travel_speed.max(1.0)));
    let mut nbt = Compound::new();
    nbt.insert(
        "Motion".into(),
        Tag::List(vec![
            Tag::Double(motion.x.to_bits()),
            Tag::Double(motion.y.to_bits()),
            Tag::Double(motion.z.to_bits()),
        ]),
    );
    entity.merge_nbt(host, nbt);
    let _ = entity.sync_velocity(host);

    if let Some(living) = host.living(entity)
        && living.player(&*host).is_some()
    {
        living.start_gliding(host);
    }
    machines::play_suction(host, level, exit_pos, 1.0, 0.8);
}

/// A player left the server (`PlayerSyncEvents.onPlayerLogout`): end their trip.
pub fn player_logged_out(host: &mut dyn ServerHost, uuid: u128) {
    let active = ACTIVE.with_borrow_mut(|map| {
        let id = map
            .values()
            .find(|active| active.uuid == uuid)
            .map(|active| active.entity.id())?;
        map.remove(&id)
    });
    if let Some(active) = active {
        finish_travel(host, active, true);
    }
    TRAVELLING_UUIDS.with_borrow_mut(|set| {
        set.remove(&uuid);
    });
}

/// `TravelManager.entityTick`'s server half.
pub fn entity_tick(host: &mut dyn ServerHost, entity: EntityRef, kind: &str) {
    if is_travelling(entity.id()) {
        if !tick_entity(host, entity) {
            // A trip with no mover can no longer finish; drop its marks.
            TRAVELLING.with_borrow_mut(|set| {
                set.remove(&entity.id());
            });
        }
        return;
    }
    let _ = kind;
}

/// `EntityEvent.Size`: a traveller's box is 0.5 by 0.5 (`EntityDimensions.fixed`).
pub fn entity_size(entity: EntityRef, size: &mut [f32; 3]) {
    if !is_travelling(entity.id()) {
        return;
    }
    *size = [0.5, 0.5, 0.5 * 0.85];
}

/// A TubeWorld over the live level and the block entity state table.
pub struct HostTubeWorld<'a> {
    pub host: &'a dyn Host,
    pub level: LevelRef,
    pub dimension: String,
}

impl HostTubeWorld<'_> {
    fn block_id(&self, pos: [i32; 3]) -> Option<String> {
        self.level
            .block(self.host, pos)?
            .id(self.host)
            .map(str::to_owned)
    }

    fn state_property(&self, pos: [i32; 3], name: &str) -> Option<String> {
        machines::property(self.level.block_state(self.host, pos)?, self.host, name)
    }

    fn base_connected_faces(&self, pos: [i32; 3]) -> Vec<Direction> {
        let Some(block) = self.block_id(pos) else {
            return Vec::new();
        };
        let facing = self
            .state_property(pos, "facing")
            .and_then(|name| crate::math::direction_from_name(&name))
            .unwrap_or(Direction::North);
        match block.as_str() {
            "create_hypertube:hypertube" => {
                if self.state_property(pos, "connected").as_deref() != Some("true") {
                    return Vec::new();
                }
                let mut faces = Vec::new();
                if self.state_property(pos, "north_south").as_deref() == Some("true") {
                    faces.extend([Direction::North, Direction::South]);
                }
                if self.state_property(pos, "east_west").as_deref() == Some("true") {
                    faces.extend([Direction::East, Direction::West]);
                }
                if self.state_property(pos, "up_down").as_deref() == Some("true") {
                    faces.extend([Direction::Up, Direction::Down]);
                }
                faces
            }
            "create_hypertube:hypertube_entrance" => vec![facing.opposite()],
            "create_hypertube:hypertube_accelerator" => {
                vec![facing.opposite(), facing]
            }
            "create_hypertube:hypertube_junction" => vec![
                crate::math::clockwise(facing),
                crate::math::counter_clockwise(facing),
                facing,
            ],
            _ => Vec::new(),
        }
    }
}

impl TubeWorld for HostTubeWorld<'_> {
    fn block_id(&self, pos: [i32; 3]) -> Option<String> {
        HostTubeWorld::block_id(self, pos)
    }

    fn connected_faces(&self, pos: [i32; 3]) -> Vec<Direction> {
        self.base_connected_faces(pos)
    }

    fn can_travel_connect(&self, pos: [i32; 3], facing: Direction) -> bool {
        let other = relative(pos, facing);
        let Some(other_id) = HostTubeWorld::block_id(self, other) else {
            return false;
        };
        if !crate::travel::is_tube_connection(&other_id) {
            return false;
        }
        let faces = self.base_connected_faces(other);
        faces.is_empty() || faces.contains(&facing)
    }

    fn connections(&self, pos: [i32; 3]) -> Vec<Connection> {
        server_tube(&self.dimension, pos)
            .map(|tube| tube.connections())
            .unwrap_or_default()
    }

    fn is_connected(&self, pos: [i32; 3]) -> bool {
        server_tube(&self.dimension, pos).is_some_and(|tube| tube.is_connected())
    }

    fn is_action_point(&self, pos: [i32; 3]) -> bool {
        if HostTubeWorld::block_id(self, pos).as_deref()
            == Some("create_hypertube:hypertube_accelerator")
        {
            return true;
        }
        server_tube(&self.dimension, pos).is_some_and(|tube| tube.has_any_attachment())
    }

    fn connection_in_direction(&self, pos: [i32; 3], direction: Direction) -> Option<Connection> {
        server_tube(&self.dimension, pos)?.connection_in_direction(pos, direction)
    }

    fn this_connection_from(&self, pos: [i32; 3], simple: SimpleConnection) -> Option<Connection> {
        server_tube(&self.dimension, pos)?.this_connection_from(simple)
    }

    fn junction_connection_count(&self, pos: [i32; 3]) -> Option<usize> {
        if HostTubeWorld::block_id(self, pos).as_deref()
            != Some("create_hypertube:hypertube_junction")
        {
            return None;
        }
        Some(
            server_tube(&self.dimension, pos)
                .map(|tube| tube.connections().len())
                .unwrap_or(0),
        )
    }

    fn exit_direction(
        &self,
        pos: [i32; 3],
        junction_direction: Option<Direction>,
    ) -> Option<Vec3d> {
        if HostTubeWorld::block_id(self, pos).as_deref()
            == Some("create_hypertube:hypertube_entrance")
        {
            let facing = self
                .state_property(pos, "facing")
                .and_then(|name| crate::math::direction_from_name(&name))
                .unwrap_or(Direction::North);
            return Some(Vec3d::at_lower_corner_of(facing.opposite().normal()));
        }
        let facing = self
            .state_property(pos, "facing")
            .and_then(|name| crate::math::direction_from_name(&name));
        server_tube(&self.dimension, pos)?.exit_direction(pos, facing, junction_direction)
    }

    fn junction_state(&self, pos: [i32; 3]) -> Option<JunctionState> {
        if HostTubeWorld::block_id(self, pos).as_deref()
            != Some("create_hypertube:hypertube_junction")
        {
            return None;
        }
        let facing = self
            .state_property(pos, "facing")
            .and_then(|name| crate::math::direction_from_name(&name))
            .unwrap_or(Direction::North);
        let mode = self
            .state_property(pos, "junction_mode")
            .and_then(|name| crate::engine::JunctionMode::from_name(&name))
            .unwrap_or(crate::engine::JunctionMode::Automatic);
        Some(JunctionState { mode, facing })
    }
}

/// Merge a changed tube into its block entity.
pub fn persist_tube(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tube: &crate::state::TubeState,
) {
    let payload = tube_payload(pos, tube);
    crate::block_entities::replace_in_block_entity(host, level, pos, tube.kind, payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAST: LastTravel = LastTravel {
        time: 10_000,
        pos: [1, 2, 3],
        speed: 0.5,
    };

    #[test]
    fn same_tube_is_refused_within_two_seconds() {
        assert_eq!(
            speed_after_last(1.0, Some(LAST), 9_000, false, LAST.pos),
            None
        );
        assert_eq!(
            speed_after_last(1.0, Some(LAST), 9_000, true, LAST.pos),
            Some(1.0)
        );
        // Another tube is not on cooldown (and not in the boost window at 9000).
        assert_eq!(
            speed_after_last(1.0, Some(LAST), 9_000, false, [0, 0, 0]),
            Some(1.0)
        );
    }

    #[test]
    fn a_recent_trip_boosts_the_next_speed() {
        // time - 1500 = 8500 > now: the boost applies.
        assert_eq!(
            speed_after_last(1.0, Some(LAST), 8_000, false, [0, 0, 0]),
            Some(1.5)
        );
        // After that window the boost is gone.
        assert_eq!(
            speed_after_last(1.0, Some(LAST), 8_600, false, [0, 0, 0]),
            Some(1.0)
        );
        // Junctions never boost.
        assert_eq!(
            speed_after_last(1.0, Some(LAST), 8_000, true, [0, 0, 0]),
            Some(1.0)
        );
    }

    #[test]
    fn a_traveller_takes_no_damage_and_one_hit_after_the_trip_does_nothing() {
        TRAVELLING.with_borrow_mut(|set| set.insert(7));
        assert!(shrugs_off_damage(7));
        assert!(shrugs_off_damage(7));
        TRAVELLING.with_borrow_mut(|set| set.remove(&7));
        assert!(!shrugs_off_damage(7));

        grant_immunity(7, now_ms());
        assert!(!shrugs_off_damage(8));
        assert!(shrugs_off_damage(7));
        assert!(!shrugs_off_damage(7), "only the first hit");

        // The two seconds are over: the hit counts.
        grant_immunity(7, now_ms() - DEFAULT_TRAVEL_TIME - 1);
        assert!(!shrugs_off_damage(7));
        clear_all();
    }

    #[test]
    fn no_last_trip_keeps_the_speed() {
        assert_eq!(speed_after_last(0.7, None, 5, false, [0; 3]), Some(0.7));
    }
}
