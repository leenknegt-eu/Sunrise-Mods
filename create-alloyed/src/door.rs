//! The Steel Door opens by hand.
//!
//! Upstream's `SteelDoorBlock` is a vanilla `DoorBlock` whose block set is
//! `FLIMSY_STEEL` (openable by hand) or, for the locked door, `STEEL` (not).
//! The port declares both on `minecraft:iron_door`, which is not openable by
//! hand; this Part gives the plain steel door back its hand opening, and the
//! locked door keeps the template's rule: redstone only.

use mod_api::{
    BlockPart, BlockUpdateFlags, Hand, HostBlockStates, HostSide, InteractionResult, Registrar, UseWithoutItemEvent,
};

pub const OPEN_DOOR: &str = "alloyed:steel_door";

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(OPEN_DOOR);
    r.block_part(key, SteelDoorPart);
}

/// The other half of a double-height door.
pub fn other_half(pos: [i32; 3], half: &str) -> Option<[i32; 3]> {
    match half {
        "lower" => Some([pos[0], pos[1] + 1, pos[2]]),
        "upper" => Some([pos[0], pos[1] - 1, pos[2]]),
        _ => None,
    }
}

struct SteelDoorPart;

#[mod_api::sunrise_part]
impl BlockPart for SteelDoorPart {
    /// `DoorBlock.useWithoutItem` with `canOpenByHand` true: toggle both
    /// halves and play the door's own sound.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        if click.hand != Hand::Main {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let state = level.block_state(&*host, click.pos)?;
        let (open, next, other_pos, next_open) = {
            let facts = host.block_states();
            let open = state.property(&facts, "open").ok().flatten()? != "true";
            let next_open = if open { "true" } else { "false" };
            let half = state
                .property(&facts, "half")
                .ok()
                .flatten()
                .map(str::to_owned)?;
            let next = state.with(&facts, "open", next_open).ok()?;
            (open, next, other_half(click.pos, &half), next_open.to_owned())
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, click.pos, next, flags);
        if let Some(other_pos) = other_pos
            && let Some(other_state) = level.block_state(&*host, other_pos)
            && other_state.block() == state.block()
            && let Some(next_other) = {
                let facts = host.block_states();
                other_state.with(&facts, "open", &next_open).ok()
            }
        {
            let _ = level.set_block(host, other_pos, next_other, flags);
        }
        let sound = if open {
            "minecraft:block.iron_door.open"
        } else {
            "minecraft:block.iron_door.close"
        };
        let at = [
            f64::from(click.pos[0]) + 0.5,
            f64::from(click.pos[1]) + 0.5,
            f64::from(click.pos[2]) + 0.5,
        ];
        level.play_sound(
            host,
            sound,
            at,
            mod_api::SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(InteractionResult::SuccessServer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_door_pairs_its_lower_and_upper_halves() {
        assert_eq!(other_half([3, 64, -2], "lower"), Some([3, 65, -2]));
        assert_eq!(other_half([3, 65, -2], "upper"), Some([3, 64, -2]));
        assert_eq!(other_half([3, 64, -2], "side"), None);
    }
}
