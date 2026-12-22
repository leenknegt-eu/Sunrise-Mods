//! The items that place another block than their own: the vertical gearboxes
//! (`VerticalGearboxItem`), the old charged battery (`ChargedKineticBatteryItem`), and the
//! copycat box and catwalk.

use crate::engine::{
    BATTERY_MAX_LEVEL, PLACING_ITEMS, direction_offset, opposite_direction,
    special_item_placement, vertical_gearbox_axis,
};
use crate::{battery, create_kinetics, held};
use mod_api::{
    BlockFace, BlockMetadata, Direction, HostBlockStates, HostSide, InteractionResult, ItemPart, Registrar, ServerHost,
    SoundSource, UseOnEvent,
};

struct Places;

#[mod_api::sunrise_part]
impl ItemPart for Places {
    /// Asked after the clicked block had its use, as for any block item.
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                special_item_placement(event.stack.item().id(&*host)?)?;
                Some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                Some(place(host, event).unwrap_or(InteractionResult::Fail))
            }
        }
    }
}

fn place(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) -> Option<InteractionResult> {
    let item = event.stack.item().id(&*host)?.to_owned();
    let block = special_item_placement(&item)?;
    let player = host.player(event.player)?;
    let entity = player.entity();
    let level = entity.level(&*host)?;
    let free = |host: &dyn ServerHost, pos| {
        level.block_state(host, pos).and_then(|s| host.block_states().replaceable(s)) == Some(true)
    };
    let beside = |pos: [i32; 3], by: [i32; 3]| std::array::from_fn(|i| pos[i] + by[i]);
    let pos = [event.pos, beside(event.pos, event.face)]
        .into_iter()
        .find(|pos| free(&*host, *pos))?;
    let look = entity.rotation(&*host)?;
    let set = if item == battery::CHARGED {
        let sneaking = entity.is_shift_key_down(&*host) == Some(true);
        let facing = battery::facing_at(&*host, level, pos, look, sneaking);
        Some(("facing", create_kinetics::direction_name(facing)))
    } else if item.contains(":vertical_") {
        let axis = vertical_gearbox_axis(look[0], |side| {
            let at = beside(pos, direction_offset(side));
            create_kinetics::face_speed(&*host, level, at, opposite_direction(side)).is_some()
        });
        Some(("axis", axis))
    } else {
        None
    };
    let state = {
        let facts = host.block_states();
        let state = facts.default_state(host.block_key(block)?).ok()?;
        match set {
            Some((name, value)) => state.with(&facts, name, value).ok()?,
            None => state,
        }
    };
    if level.is_unobstructed(&*host, pos, state) != Ok(true) {
        return None;
    }
    let face = match Direction::ALL.into_iter().find(|d| d.normal() == event.face)? {
        Direction::Down => BlockFace::Down,
        Direction::Up => BlockFace::Up,
        Direction::North => BlockFace::North,
        Direction::South => BlockFace::South,
        Direction::West => BlockFace::West,
        Direction::East => BlockFace::East,
    };
    player.place_block(host, level, pos, state, face, true).ok()?;
    if item == battery::CHARGED {
        battery::placed(host, level, pos, BATTERY_MAX_LEVEL);
    }
    // The block is there: an item that can't be taken any more doesn't undo it.
    let _ = held::use_one(host, player, event.hand);
    let sound = host.block_states().sound(state).map(|s| {
        (s.place.as_str().to_owned(), (s.volume + 1.0) / 2.0, s.pitch * 0.8)
    });
    if let Some((sound, volume, pitch)) = sound {
        let at = crate::center(pos);
        level.play_sound(host, &sound, at, SoundSource::Blocks, volume, pitch, None);
    }
    Some(InteractionResult::Success)
}

pub fn register(r: &mut dyn Registrar) {
    for id in PLACING_ITEMS {
        let item = r.item_key(id);
        r.item_part(item, Places);
    }
}
