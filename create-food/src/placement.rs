//! Placement: the horizontal facing a block takes from the placer.
//!
//! Almost every Create: Food block extends `Block` with a
//! `HORIZONTAL_FACING` property and sets it from
//! `BlockPlaceContext.getHorizontalDirection()`; the cloth sack and ration box
//! take its opposite. `Direction.fromYRot` turns the placer's yaw into that
//! direction.

use mod_api::{BlockPart, LevelSide, Registrar, StateForPlacementEvent};

/// One block's placement behaviour.
pub struct PlacementPart {
    /// Store the opposite of the placer's direction (the storage blocks).
    pub reversed: bool,
}

/// `Direction.fromYRot`: the horizontal direction a yaw faces, in vanilla's
/// `BY_HORIZONTAL_INDEX` order (south, west, north, east).
pub fn horizontal(yaw: f32) -> &'static str {
    const ORDER: [&str; 4] = ["south", "west", "north", "east"];
    ORDER[((yaw / 90.0 + 0.5).floor() as i32 & 3) as usize]
}

/// The opposite horizontal direction.
pub fn opposite(direction: &str) -> &'static str {
    match direction {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        _ => "north",
    }
}

/// The direction a placement context asks for, before the block's own rule.
pub fn direction(context: &mod_api::PlacementContext) -> &'static str {
    match context.source {
        mod_api::PlacementSource::Player { yaw, .. } => horizontal(yaw),
        mod_api::PlacementSource::Directional { direction } => match direction {
            mod_api::Direction::North => "north",
            mod_api::Direction::South => "south",
            mod_api::Direction::East => "east",
            mod_api::Direction::West => "west",
            _ => "north",
        },
        _ => "north",
    }
}

/// Registers placement for one block.
pub fn register(r: &mut dyn Registrar, block: &str, reversed: bool) {
    let key = r.block_key(block);
    r.block_part(key, PlacementPart { reversed });
}

#[mod_api::sunrise_part]
impl BlockPart for PlacementPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<mod_api::BlockState>> {
        let mut facing = direction(event.context);
        if self.reversed {
            facing = opposite(facing);
        }
        let facts = match &level {
            LevelSide::Server(level) => level.block_states(),
            LevelSide::Client(level) => level.block_states(),
        };
        let state = event.state.with(&facts, "facing", facing).ok()?;
        Some(Some(state))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yaw_turns_into_vanilla_directions() {
        assert_eq!(horizontal(0.0), "south");
        assert_eq!(horizontal(90.0), "west");
        assert_eq!(horizontal(180.0), "north");
        assert_eq!(horizontal(270.0), "east");
        assert_eq!(horizontal(-90.0), "east");
        assert_eq!(horizontal(360.0), "south");
        // Vanilla rounds to the nearest quarter turn.
        assert_eq!(horizontal(44.9), "south");
        assert_eq!(horizontal(45.0), "west");
        assert_eq!(horizontal(134.9), "west");
        assert_eq!(horizontal(135.0), "north");
    }

    #[test]
    fn opposites_pair_up() {
        for d in ["north", "south", "east", "west"] {
            assert_eq!(opposite(opposite(d)), d);
        }
    }
}
