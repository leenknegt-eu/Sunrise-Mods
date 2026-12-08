//! The Brass Drone and its Drone Controller.
//!
//! The drone is a general entity (`declare_general_entity`) ticked by `general_entity_tick`,
//! hurt by `general_entity_hurt` and drawn by a code renderer, because Sunrise has no living
//! custom entity with goals for a type a mod declares. It flies by teleporting a short step each
//! tick (nothing else moves a general row), and keeps its owner and orders in an attachment
//! that is saved with it.
//!
//! The behaviour is reconstructed from the item names alone: no upstream source or jar was
//! available to port from. A drone follows its owner (hovering above them), stays where it is, or
//! flies to a block the controller points at, and in every mode it fetches dropped items within
//! three blocks to its owner.

use mod_api::{
    AttachmentCodec, AttachmentDescriptor, AttachmentKey, BlockEntityDrawContext, Compound,
    CubeFace, EntityPart, EntityRenderState, EntityRenderer, EntitySpawn, EntityTypeKey,
    GeneralEntityCategory, GeneralEntityHurtEvent, GeneralEntityTickEvent, GeneralSavePolicy,
    Holder, ItemStack, LevelRef, PlayerRef, Registrar, ServerHost, SpawnBody, Tag,
};
use std::ops::ControlFlow;
use std::sync::RwLock;

pub const DRONE_TYPE: &str = "create_sa:brass_drone";
pub const DRONE_ITEM: &str = "create_sa:brass_drone_item";
pub const CONTROLLER: &str = "create_sa:drone_controller";
const STATE_ID: &str = "create_sa:drone";

/// How far the controller reaches drones and aims, and how far the drone fetches items.
pub const CONTROL_RANGE: f64 = 64.0;
const FETCH_RADIUS: f64 = 3.0;
const FLY_SPEED: f64 = 0.3;

static KEY: RwLock<Option<AttachmentKey<Compound>>> = RwLock::new(None);

/// What a drone is told to do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Order {
    Follow,
    Stay,
    Go([i32; 3]),
}

/// A drone's saved state: who owns it and what it was told.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DroneState {
    pub owner: u128,
    pub order: Order,
}

pub fn encode(state: DroneState) -> Compound {
    let mut c = Compound::new();
    c.insert("OwnerHi".into(), Tag::Long((state.owner >> 64) as i64));
    c.insert("OwnerLo".into(), Tag::Long(state.owner as i64));
    let (mode, target) = match state.order {
        Order::Follow => (0, [0; 3]),
        Order::Stay => (1, [0; 3]),
        Order::Go(t) => (2, t),
    };
    c.insert("Mode".into(), Tag::Int(mode));
    c.insert("Target".into(), Tag::IntArray(target.to_vec()));
    c
}

pub fn decode(data: &Compound) -> Option<DroneState> {
    let long = |k: &str| match data.get(&k.into()) {
        Some(Tag::Long(v)) => Some(*v),
        _ => None,
    };
    let owner = ((long("OwnerHi")? as u64 as u128) << 64) | (long("OwnerLo")? as u64 as u128);
    let target = match data.get(&"Target".into()) {
        Some(Tag::IntArray(t)) if t.len() == 3 => [t[0], t[1], t[2]],
        _ => [0; 3],
    };
    let order = match data.get(&"Mode".into()) {
        Some(Tag::Int(1)) => Order::Stay,
        Some(Tag::Int(2)) => Order::Go(target),
        _ => Order::Follow,
    };
    Some(DroneState { owner, order })
}

/// One step towards `goal` from `pos`: at most `speed` long, none when within `stop` of it.
pub fn step_towards(pos: [f64; 3], goal: [f64; 3], speed: f64, stop: f64) -> [f64; 3] {
    let d = [goal[0] - pos[0], goal[1] - pos[1], goal[2] - pos[2]];
    let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if dist <= stop || dist < 1e-6 {
        return [0.0; 3];
    }
    let len = speed.min(dist - stop).max(0.0);
    [d[0] / dist * len, d[1] / dist * len, d[2] / dist * len]
}

/// The point a drone hovers at for `order`, given where its owner is and where it is now.
pub fn goal_for(order: Order, owner: Option<[f64; 3]>, pos: [f64; 3]) -> ([f64; 3], f64) {
    match order {
        Order::Stay => (pos, 0.0),
        Order::Go(t) => (
            [f64::from(t[0]) + 0.5, f64::from(t[1]) + 2.0, f64::from(t[2]) + 0.5],
            0.1,
        ),
        Order::Follow => match owner {
            Some(o) => ([o[0], o[1] + 2.4, o[2]], 1.2),
            None => (pos, 0.0),
        },
    }
}

fn is_passable(block_id: &str) -> bool {
    block_id.ends_with("air") || block_id == "minecraft:water" || block_id == "minecraft:light"
}

pub fn register(r: &mut dyn Registrar) {
    let descriptor = AttachmentDescriptor::new(STATE_ID, Compound::new).serialize(AttachmentCodec {
        encode: |data, _| Ok(Some(data.clone())),
        decode: |data, _| Ok(data.clone()),
    });
    if let Ok(key) = r.register_attachment_type(descriptor)
        && let Ok(mut current) = KEY.write()
    {
        *current = Some(key);
    }
    let declared: Result<EntityTypeKey, _> = r.declare_general_entity(
        "brass_drone",
        GeneralEntityCategory::Misc,
        0.6,
        0.4,
        None,
        GeneralSavePolicy::Save,
        false,
        true,
        false,
        None,
        8,
        1,
        1,
        &[],
    );
    if let Err(e) = declared {
        log::error!("create_sa: the brass drone's entity type was refused: {e:?}");
        return;
    }
    r.entity_part(DRONE_TYPE, DronePart);
}

fn key() -> Option<AttachmentKey<Compound>> {
    KEY.read().ok().and_then(|k| k.clone())
}

pub fn read_state(host: &mut dyn ServerHost, entity: u32) -> Option<DroneState> {
    key()?
        .get_existing(host, Holder::Entity(entity), |d| d.and_then(decode))
        .ok()
        .flatten()
}

pub fn write_state(host: &mut dyn ServerHost, entity: u32, state: DroneState) {
    if let Some(key) = key() {
        let _ = key.set(host, Holder::Entity(entity), encode(state));
    }
}

/// Spawns a drone owned by `owner` at `pos`.
pub fn spawn(host: &mut dyn ServerHost, level: LevelRef, owner: PlayerRef, pos: [f64; 3]) -> bool {
    let spawn = EntitySpawn::new(SpawnBody::General);
    let Some(entity) = level.spawn_entity(host, DRONE_TYPE, pos, &spawn) else {
        return false;
    };
    write_state(
        host,
        entity.id(),
        DroneState {
            owner: owner.uuid(),
            order: Order::Follow,
        },
    );
    true
}

/// Gives the same order to every drone `player` owns within [`CONTROL_RANGE`]; returns how many.
pub fn command(host: &mut dyn ServerHost, player: PlayerRef, order: Order) -> usize {
    let ent = player.entity();
    let (Some(pos), Some(level)) = (ent.position(&*host), ent.level(&*host)) else {
        return 0;
    };
    let min = pos.map(|v| v - CONTROL_RANGE);
    let max = pos.map(|v| v + CONTROL_RANGE);
    let mut drones = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        if e.kind(&*host)
            .and_then(|k| k.id(&*host))
            .is_some_and(|n| n.as_str() == DRONE_TYPE)
        {
            drones.push(e);
        }
        ControlFlow::Continue(())
    });
    let mut told = 0;
    for drone in drones {
        let id = drone.id();
        if let Some(state) = read_state(host, id)
            && state.owner == player.uuid()
        {
            write_state(host, id, DroneState { order, ..state });
            told += 1;
        }
    }
    told
}

/// Takes a drone apart: the item drops where it hovered.
pub fn break_drone(host: &mut dyn ServerHost, entity: mod_api::EntityRef) {
    let (Some(pos), Some(level)) = (entity.position(&*host), entity.level(&*host)) else {
        return;
    };
    if let Some(id) = mod_api::Identifier::parse(DRONE_ITEM).ok()
        && let Some(key) = host.item_key(&id)
        && let Some(stack) = ItemStack::new(key, 1)
    {
        let _ = level.spawn_item(host, pos[0], pos[1], pos[2], stack, 10);
    }
    entity.discard(host);
}

struct DronePart;

#[mod_api::sunrise_part]
impl EntityPart for DronePart {
    fn general_entity_hurt(&self, event: &mut GeneralEntityHurtEvent<'_>) {
        if event.amount <= 0.0 {
            return;
        }
        let Some(handle) = event.subject.with_view(|v| v.handle()) else {
            return;
        };
        event.accepted = true;
        break_drone(event.subject.host(), handle);
    }

    fn general_entity_tick(&self, event: &mut GeneralEntityTickEvent<'_>) {
        let Some((entity, id, pos)) = event
            .subject
            .with_view(|v| (v.handle(), v.id(), v.position()))
        else {
            return;
        };
        let host = event.subject.host();
        let Some(level) = entity.level(&*host) else {
            return;
        };
        // A drone with no saved state (a summoned one) belongs to nobody and stays put.
        let state = read_state(host, id);
        let owner = state.and_then(|s| host.player(s.owner));
        let owner_pos = owner.and_then(|p| p.entity().position(&*host));
        let owner_near = owner_pos.filter(|o| {
            let d = [o[0] - pos[0], o[1] - pos[1], o[2] - pos[2]];
            d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < CONTROL_RANGE * CONTROL_RANGE
        });
        let order = state.map_or(Order::Stay, |s| s.order);
        let (goal, stop) = goal_for(order, owner_near, pos);
        let mut step = step_towards(pos, goal, FLY_SPEED, stop);
        if step != [0.0; 3] {
            let next = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
            let cell = [next[0].floor() as i32, next[1].floor() as i32, next[2].floor() as i32];
            let blocked = level
                .block_state(&*host, cell)
                .and_then(|s| s.block().id(&*host).map(|id| !is_passable(id)))
                .unwrap_or(false);
            if blocked {
                step = [0.0, FLY_SPEED, 0.0];
            }
            let yaw = (-step[0]).atan2(step[2]).to_degrees() as f32;
            let _ = entity.teleport_to(
                host,
                [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]],
                Some([yaw, 0.0]),
            );
        }
        // Fetch dropped items to the owner, a few at a time.
        let Some(owner_pos) = owner_near else {
            return;
        };
        let game_time = level.game_time(&*host).unwrap_or(0);
        if game_time % 10 != 0 {
            return;
        }
        let min = pos.map(|v| v - FETCH_RADIUS);
        let max = pos.map(|v| v + FETCH_RADIUS);
        let mut items = Vec::new();
        let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
            if items.len() < 4
                && e.kind(&*host)
                    .and_then(|k| k.id(&*host))
                    .is_some_and(|n| n.as_str() == "minecraft:item")
            {
                items.push(e);
            }
            ControlFlow::Continue(())
        });
        for item in items {
            let _ = item.teleport_to(host, owner_pos, None);
        }
    }
}

/// Draws the drone: a brass body, four arms with spinning rotors, and a lens.
pub struct DroneRenderer;

impl EntityRenderer for DroneRenderer {
    fn submit(
        &self,
        entity: &EntityRenderState,
        draw: &mut dyn BlockEntityDrawContext,
    ) -> Result<(), String> {
        let brass = Some(CubeFace::new("minecraft:block/gold_block"));
        let dark = Some(CubeFace::new("minecraft:block/iron_block"));
        draw.rotate_about([0.0, 1.0, 0.0], -entity.yaw, [0.0; 3]);
        draw.translate([0.0, 0.2 + 0.03 * (entity.age * 0.2).sin(), 0.0]);
        draw.cube([-0.2, -0.1, -0.2], [0.2, 0.1, 0.2], [brass; 6], 0xFFFFFF);
        draw.cube([-0.08, -0.06, 0.2], [0.08, 0.06, 0.26], [dark; 6], 0xFFFFFF);
        for (x, z) in [(-0.3, -0.3), (0.3, -0.3), (-0.3, 0.3), (0.3, 0.3)] {
            draw.push();
            draw.translate([x, 0.0, z]);
            draw.cube([-0.04, -0.04, -0.04], [0.04, 0.12, 0.04], [dark; 6], 0xFFFFFF);
            draw.rotate_about([0.0, 1.0, 0.0], entity.age * 45.0, [0.0, 0.0, 0.0]);
            draw.cube([-0.2, 0.12, -0.02], [0.2, 0.14, 0.02], [brass; 6], 0xFFFFFF);
            draw.pop();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_round_trips_through_its_tag() {
        for order in [Order::Follow, Order::Stay, Order::Go([-12, 70, 4096])] {
            let state = DroneState {
                owner: 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210,
                order,
            };
            assert_eq!(decode(&encode(state)), Some(state));
        }
        assert_eq!(decode(&Compound::new()), None);
    }

    #[test]
    fn steps_stop_short_of_the_goal() {
        assert_eq!(step_towards([0.0; 3], [0.0; 3], 0.3, 0.0), [0.0; 3]);
        let s = step_towards([0.0; 3], [10.0, 0.0, 0.0], 0.3, 1.0);
        assert!((s[0] - 0.3).abs() < 1e-9 && s[1] == 0.0);
        // Within `stop` it holds still; just beyond it, it closes only the gap.
        assert_eq!(step_towards([0.0; 3], [1.0, 0.0, 0.0], 0.3, 1.0), [0.0; 3]);
        let s = step_towards([0.0; 3], [1.1, 0.0, 0.0], 0.3, 1.0);
        assert!((s[0] - 0.1).abs() < 1e-9);
    }

    #[test]
    fn goals_follow_the_order() {
        let pos = [1.0, 64.0, 1.0];
        assert_eq!(goal_for(Order::Stay, Some([9.0; 3]), pos).0, pos);
        assert_eq!(goal_for(Order::Follow, None, pos).0, pos);
        assert_eq!(goal_for(Order::Follow, Some([5.0, 70.0, 5.0]), pos).0, [5.0, 72.4, 5.0]);
        assert_eq!(goal_for(Order::Go([2, 60, 3]), None, pos).0, [2.5, 62.0, 3.5]);
    }
}
