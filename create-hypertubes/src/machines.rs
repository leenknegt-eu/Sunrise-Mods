//! The tube machines' server ticks: the entrance's suction, the accelerator's and
//! junction's doors, and the redstone of their attachments.
//!
//! Ported from `HyperEntranceBlockEntity.tick`, `HyperAcceleratorBlockEntity.tick`,
//! `HyperJunctionBlockEntity.tick` and `ActionTubeBlockEntity`.

use crate::create_kinetics;
use crate::engine::{NEEDED_SPEED, calculate_travel_speed};
use crate::state::TubeKind;
use mod_api::{
    BlockState, BlockUpdateFlags, Direction, EntityRef, Host, HostBlockStates, LevelRef,
    ServerHost, SoundSource,
};

/// The default entity list mode is BLACKLIST (`ServerConfig`): every entity
/// travels except the two blacklisted ones. The data tag exists but is only
/// read in `TAG_ONLY` / `TAG_WITH_BLACKLIST` modes.
pub fn can_entity_travel(entity_type: &str) -> bool {
    !matches!(entity_type, "minecraft:wither" | "minecraft:ender_dragon")
}

/// One server tick of a mod tube block entity.
pub fn tick(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    level: LevelRef,
    state: BlockState,
) {
    let Some(block_id) = state.block().id(host) else {
        return;
    };
    match TubeKind::from_block_id(block_id) {
        Some(TubeKind::Entrance) => tick_entrance(host, dimension, pos, level, state),
        Some(TubeKind::Accelerator) => tick_door(host, dimension, pos, level, state, false),
        Some(TubeKind::Junction) => tick_door(host, dimension, pos, level, state, false),
        _ => {}
    }
}

/// `HyperEntranceBlockEntity.tick`.
fn tick_entrance(
    host: &mut dyn ServerHost,
    _dimension: &str,
    pos: [i32; 3],
    level: LevelRef,
    state: BlockState,
) {
    if property(state, host, "has_block_in_front") == Some("true".to_owned()) {
        return;
    }
    let speed = create_kinetics::speed(&*host, level, pos)
        .unwrap_or(0.0)
        .abs();
    let open = property(state, host, "open") == Some("true".to_owned());

    if speed < NEEDED_SPEED {
        if !open {
            return;
        }
        let _ = set_property(host, level, pos, state, "open", "false");
        play_open_close(host, level, pos, false);
        return;
    }

    let locked = property(state, host, "locked") != Some("false".to_owned());
    let center = crate::math::center(pos);
    let nearby = nearest_entity(host, level, center, 3.0, &can_entity_travel);
    let can_open = nearby.is_some_and(|entity| {
        !locked
            || entity.is_shift_key_down(&*host).unwrap_or(false)
            || crate::travel_runtime::is_travelling(entity.id())
    });

    if is_tube_closed(host, level, pos, state, can_open, open) {
        return;
    }

    let facing = facing(state, host);
    let check_pos = center.add(lower_corner(facing.opposite()));
    let in_range = nearest_entity(host, level, check_pos, 0.75, &can_entity_travel);
    let Some(in_range) = in_range else {
        return;
    };

    if !locked
        && in_range.is_shift_key_down(&*host).unwrap_or(false)
        && !crate::travel_runtime::is_travelling(in_range.id())
    {
        return;
    }

    let travel_speed = calculate_travel_speed(speed);
    if crate::travel_runtime::start_travel(host, in_range, pos, facing, travel_speed) {
        play_suction(host, level, center, 1.0, 0.8);
    }
}

/// `HyperAcceleratorBlockEntity.tick` and `HyperJunctionBlockEntity.tick`: the
/// door opens while a traveller is nearby.
fn tick_door(
    host: &mut dyn ServerHost,
    _dimension: &str,
    pos: [i32; 3],
    level: LevelRef,
    state: BlockState,
    _accelerator: bool,
) {
    let open = property(state, host, "open") == Some("true".to_owned());
    // `KineticBlockEntity.onSpeedChanged` sets ACTIVE from the needed speed.
    let speed = crate::create_kinetics::speed(&*host, level, pos)
        .unwrap_or(0.0)
        .abs();
    let active = speed >= NEEDED_SPEED;
    let mut state = state;
    if crate::blocks::property(state, &*host, "active").as_deref()
        != Some(if active { "true" } else { "false" })
        && let Some(next) = set_property(
            host,
            level,
            pos,
            state,
            "active",
            if active { "true" } else { "false" },
        )
    {
        state = next;
    }
    let center = crate::math::center(pos);
    let nearby = nearest_entity(host, level, center, 3.0, &can_entity_travel);
    let can_open = nearby.is_some_and(|entity| crate::travel_runtime::is_travelling(entity.id()));
    is_tube_closed(host, level, pos, state, can_open, open);
}

/// `TravelInteractTubeBlockEntity.isTubeClosed`.
fn is_tube_closed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    can_open: bool,
    is_open: bool,
) -> bool {
    if !can_open {
        if is_open {
            let _ = set_property(host, level, pos, state, "open", "false");
            play_open_close(host, level, pos, false);
        }
        return true;
    }
    if !is_open {
        let _ = set_property(host, level, pos, state, "open", "true");
        play_open_close(host, level, pos, true);
    }
    false
}

/// `TravelInteractTubeBlockEntity.playOpenCloseSound`: a pitch drawn from
/// `0.4 + random * 0.4`. The SDK lends no level random source here, so a
/// per-thread xorshift stands in for it.
fn play_open_close(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], open: bool) {
    let sound = if open {
        "create_hypertube:entrance_open"
    } else {
        "create_hypertube:entrance_close"
    };
    let center = crate::math::center(pos);
    let pitch = 0.4 + next_random() * 0.4;
    level.play_sound(
        host,
        sound,
        center.to_array(),
        SoundSource::Blocks,
        0.2,
        pitch,
        None,
    );
}

thread_local! {
    static RNG: std::cell::Cell<u64> = std::cell::Cell::new(seed());
}

fn seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos() as u64 ^ (duration.as_secs() << 17))
        .unwrap_or(0x9E37_79B9_7F4A_7C15)
        | 1
}

/// A uniform value in `[0, 1)`, for cosmetic variation.
fn next_random() -> f32 {
    RNG.with(|rng| {
        let mut x = rng.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        rng.set(x);
        (x >> 40) as f32 / (1u64 << 24) as f32
    })
}

/// `TubeSoundManager.playTubeSuctionSound`.
pub fn play_suction(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: crate::math::Vec3d,
    volume: f32,
    base_pitch: f32,
) {
    let pitch = base_pitch.clamp(0.65, 1.8);
    level.play_sound(
        host,
        "create_hypertube:suction",
        at.to_array(),
        SoundSource::Blocks,
        volume,
        pitch,
        None,
    );
}

/// The nearest living entity that may travel inside a box of half-size `radius`
/// around `center` (`getNearestEntity` with `TargetingConditions.forNonCombat().ignoreLineOfSight()`).
fn nearest_entity(
    host: &mut dyn ServerHost,
    level: LevelRef,
    center: crate::math::Vec3d,
    radius: f64,
    allowed: &dyn Fn(&str) -> bool,
) -> Option<EntityRef> {
    let min = [center.x - radius, center.y - radius, center.z - radius];
    let max = [center.x + radius, center.y + radius, center.z + radius];
    let mut best: Option<(EntityRef, f64)> = None;
    let mut visit = |entity: EntityRef| {
        if host.living(entity).is_none() {
            return std::ops::ControlFlow::Continue(());
        }
        let Some(kind) = entity.kind(&*host) else {
            return std::ops::ControlFlow::Continue(());
        };
        let Some(kind_id) = kind.id(&*host) else {
            return std::ops::ControlFlow::Continue(());
        };
        if !allowed(kind_id.as_str()) {
            return std::ops::ControlFlow::Continue(());
        }
        let Some(position) = entity.position(&*host) else {
            return std::ops::ControlFlow::Continue(());
        };
        let distance = crate::math::Vec3d::from_array(position).distance_to_sqr(center);
        if best.is_none_or(|(_, best_distance)| distance < best_distance) {
            best = Some((entity, distance));
        }
        std::ops::ControlFlow::Continue(())
    };
    let _ = level.visit_entities_in(&*host, min, max, &mut visit);
    best.map(|(entity, _)| entity)
}

fn lower_corner(direction: Direction) -> crate::math::Vec3d {
    crate::math::Vec3d::at_lower_corner_of(direction.normal())
}

pub fn facing(state: BlockState, host: &dyn Host) -> Direction {
    property(state, host, "facing")
        .and_then(|name| crate::math::direction_from_name(&name))
        .unwrap_or(Direction::North)
}

/// A block state property as a string, through the host's state metadata.
pub fn property(state: BlockState, host: &dyn Host, name: &str) -> Option<String> {
    crate::block_entities::property(state, host, name)
}

/// `level.setBlock(pos, state.setValue(name, value), flags)`.
pub fn set_property(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    name: &str,
    value: &str,
) -> Option<BlockState> {
    let facts = host.block_states();
    let new_state = state.with(&facts, name, value).ok()?;
    level
        .set_block(
            host,
            pos,
            new_state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .ok()?;
    Some(new_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_blacklist_matches_upstream() {
        assert!(can_entity_travel("minecraft:player"));
        assert!(can_entity_travel("minecraft:villager"));
        assert!(!can_entity_travel("minecraft:wither"));
        assert!(!can_entity_travel("minecraft:ender_dragon"));
    }

    #[test]
    fn cosmetic_random_is_in_range_and_varies() {
        let mut values = Vec::new();
        for _ in 0..8 {
            let value = next_random();
            assert!((0.0..1.0).contains(&value), "{value}");
            values.push(value);
        }
        assert!(values.windows(2).any(|pair| pair[0] != pair[1]));
    }
}
