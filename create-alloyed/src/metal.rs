//! Steel's Create-style metal ladder and scaffolding.
//!
//! Upstream's steel ladder is Create's `MetalLadderBlock` and its scaffolding
//! Create's `MetalScaffoldingBlock`. The port declares them on vanilla's
//! `minecraft:ladder` and `minecraft:scaffolding`, then restores the parts of
//! Create's behaviour the templates don't have: a ladder hangs from the
//! matching ladder above it, and scaffolding never falls or breaks and takes
//! its `bottom` from what is under it.

use mod_api::{
    BlockFace, BlockPart, CanSurviveEvent, Flow, LevelSide, LevelTicksHost,
    Registrar, SupportType, TickBlockEvent, UpdateShapeEvent,
};

pub const LADDER: &str = "alloyed:steel_ladder";
pub const SCAFFOLDING: &str = "alloyed:steel_scaffolding";

pub fn register(r: &mut dyn Registrar) {
    let ladder = r.block_key(LADDER);
    r.block_part(ladder, MetalLadder);
    let scaffolding = r.block_key(SCAFFOLDING);
    r.block_part(scaffolding, MetalScaffolding);
}

fn pos_of(pos: mod_api::BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn view<'a>(level: LevelSide<'a>) -> &'a dyn mod_api::LevelHost {
    match level {
        LevelSide::Server(level) => level,
        LevelSide::Client(level) => level,
    }
}

struct MetalLadder;

#[mod_api::sunrise_part]
impl BlockPart for MetalLadder {
    /// `MetalLadderBlock.canSurvive`: the same ladder facing the same way
    /// above holds it; otherwise the template's wall rule answers.
    fn can_survive(&self, level: LevelSide<'_>, event: &mut CanSurviveEvent) -> Option<bool> {
        let level = view(level);
        let facts = level.block_states();
        let facing = event.state.property(&facts, "facing").ok().flatten()?.to_owned();
        let pos = pos_of(event.pos);
        let above = level.block_state([pos[0], pos[1] + 1, pos[2]])?;
        let above_facing = above.property(&facts, "facing").ok().flatten();
        (above.block() == event.state.block() && above_facing == Some(facing.as_str()))
            .then_some(true)
    }
}

struct MetalScaffolding;

#[mod_api::sunrise_part]
impl BlockPart for MetalScaffolding {
    /// `MetalScaffoldingBlock.tick`: nothing (the template would fall or break).
    fn tick_block(&self, _level: &mut dyn LevelWriteHost, _event: &mut TickBlockEvent) -> Flow {
        Flow::Cancel
    }

    /// `MetalScaffoldingBlock.canSurvive`: anywhere.
    fn can_survive(&self, _level: LevelSide<'_>, _event: &mut CanSurviveEvent) -> Option<bool> {
        Some(true)
    }

    /// `MetalScaffoldingBlock.updateShape` from below: `bottom` unless the
    /// same scaffolding or a sturdy top is under it.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<mod_api::BlockState> {
        let pos = pos_of(event.pos);
        let below = [pos[0], pos[1] - 1, pos[2]];
        let same = level
            .block_state(below)
            .is_some_and(|s| s.block() == event.state.block());
        let sturdy = level
            .block_face_sturdy(below, BlockFace::Up, SupportType::Full)
            .unwrap_or(false);
        let bottom = if !same && !sturdy { "true" } else { "false" };
        let facts = level.block_states();
        event.state.with(&facts, "bottom", bottom).ok()
    }
}

use mod_api::LevelWriteHost;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_position_converts_from_the_event_cell() {
        assert_eq!(pos_of(mod_api::BlockPos::new(3, -4, 5)), [3, -4, 5]);
    }
}
