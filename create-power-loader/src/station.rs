//! A loader at a train station (`AbstractChunkLoaderBlock.shouldAttach`, `StationChunkLoader`):
//! one with a station behind it takes no rotation. While a train stands at the station a brass
//! one keeps 3x3 chunks loaded; upstream leaves this off for andesite.

use crate::create_kinetics;
use crate::engine::is_active_loader_block;
use mod_api::{
    BlockPart, BlockState, Direction, Host, HostBlockStates, LevelRef, LevelSide, Registrar,
    StateForPlacementEvent,
};
use std::collections::HashSet;

pub const STATION: &str = "create:track_station";

const LOADERS: [&str; 2] =
    ["create_power_loader:andesite_chunk_loader", "create_power_loader:brass_chunk_loader"];

pub const SIDES: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

pub fn step(pos: [i32; 3], to: Direction) -> [i32; 3] {
    let by = match to {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    };
    [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]]
}

/// Where the station of a loader at `pos` facing `facing` would be.
pub fn behind(pos: [i32; 3], facing: Direction) -> [i32; 3] {
    step(pos, create_kinetics::opposite(facing))
}

pub fn property(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    let facts = host.block_states();
    state.property(&facts, name).ok().flatten().map(str::to_owned)
}

/// The station the loader `state` at `pos` is attached to.
pub fn station_of(host: &dyn Host, level: LevelRef, pos: [i32; 3], state: BlockState) -> Option<[i32; 3]> {
    let facing = create_kinetics::parse_direction(&property(host, state, "facing")?)?;
    let at = behind(pos, facing);
    (level.block_state(host, at)?.block().id(host) == Some(STATION)).then_some(at)
}

/// The stations with a train at them, or `None` while the railway can't be read.
#[cfg(not(test))]
pub fn with_trains() -> Option<HashSet<(String, [i32; 3])>> {
    let trains = create::api::trains::trains()?;
    Some(trains.into_iter().filter_map(|t| t.station).map(|s| (s.dimension, s.pos)).collect())
}

#[cfg(test)]
pub fn with_trains() -> Option<HashSet<(String, [i32; 3])>> {
    None
}

/// `getStateForPlacement`: a loader placed against a station turns its back to it.
struct Placed;

#[mod_api::sunrise_part]
impl BlockPart for Placed {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let pos = [event.context.pos.x, event.context.pos.y, event.context.pos.z];
        let to = SIDES.into_iter().find(|to| {
            level.block_state(step(pos, *to)).and_then(|s| level.state_block(s)) == Some(STATION)
        })?;
        let away = create_kinetics::direction_name(create_kinetics::opposite(to));
        let state = level.state_with_property(event.state, "facing", away)?;
        level.state_with_property(state, "attached", "true").map(Some)
    }
}

/// Registers how loaders are placed. The first part to answer decides, so this goes before
/// `placement::register`.
pub fn register_placement(r: &mut dyn Registrar) {
    for loader in LOADERS {
        debug_assert!(is_active_loader_block(loader));
        let key = r.block_key(loader);
        r.block_part(key, Placed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loaders_station_is_behind_it() {
        assert_eq!(behind([4, 64, 9], Direction::North), [4, 64, 10]);
        assert_eq!(behind([4, 64, 9], Direction::Up), [4, 63, 9]);
        for to in SIDES {
            // As placement turns it: away from the station it was put against.
            let facing = create_kinetics::opposite(to);
            assert_eq!(behind([1, 2, 3], facing), step([1, 2, 3], to));
        }
    }
}
