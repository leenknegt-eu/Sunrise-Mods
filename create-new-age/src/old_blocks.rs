//! Blocks an earlier version of the port placed with a block entity of another type, or none. The
//! game leaves out a saved one whose type isn't the block's, and makes one only as a block is
//! placed, not as its chunk loads, so such a block would never work. Each chunk that comes from
//! the save is looked through once, and only its sections that may hold one of the blocks.

use mod_api::{
    BlockMetadata, BlockUpdateFlags, ChunkLoadEvent, HostBlockStates, LevelRef, ServerHost,
};
use std::cell::{Cell, RefCell};

/// Chunks read from the save, and whether a tick has gone by since: a chunk may be changed only
/// in a later tick than it loads in.
#[derive(Default)]
struct Loaded(Vec<(String, [i32; 2], bool)>);

impl Loaded {
    fn add(&mut self, dimension: &str, chunk: [i32; 2], new: bool) {
        // One just generated holds no old block.
        if !new {
            self.0.push((dimension.to_owned(), chunk, false));
        }
    }

    /// The chunks of `dimension` to look through in this tick.
    fn take(&mut self, dimension: &str) -> Vec<[i32; 2]> {
        let ready = self
            .0
            .extract_if(.., |(at, _, ready)| {
                at == dimension && std::mem::replace(ready, true)
            })
            .map(|(_, chunk, _)| chunk)
            .collect();
        ready
    }
}

thread_local! {
    static LOADED: RefCell<Loaded> = RefCell::new(Loaded::default());
    /// The block being placed anew.
    static PLACING: Cell<Option<[i32; 3]>> = const { Cell::new(None) };
}

/// For `block_changed`: whether the block at `pos` only gets its block entity, and so what the
/// port knows of it, as its wires and its energy, stays.
pub fn placing(pos: [i32; 3]) -> bool {
    PLACING.get() == Some(pos)
}

/// For `chunk_load`.
pub fn chunk_loaded(event: &ChunkLoadEvent<'_>) {
    LOADED.with_borrow_mut(|l| l.add(event.dimension, event.chunk, event.new));
}

/// The world closed.
pub fn forget() {
    LOADED.with_borrow_mut(|l| l.0.clear());
}

/// For each tick of a level: the chunks that loaded before it.
pub fn loaded(dimension: &str) -> Vec<[i32; 2]> {
    LOADED.with_borrow_mut(|l| l.take(dimension))
}

/// Where in `chunk` one of `blocks` stands without a block entity.
pub fn find(
    host: &dyn ServerHost,
    level: LevelRef,
    chunk: [i32; 2],
    blocks: &[&str],
) -> Vec<[i32; 3]> {
    let mut found = Vec::new();
    let Some(column) = level.chunk_ref(host, chunk) else {
        return found;
    };
    let mut snapshot = None;
    for block in blocks {
        let Some(key) = host.block_key(block) else {
            continue;
        };
        for y in column.sections_with_block(host, key).unwrap_or_default() {
            let Some(blocks) = snapshot.get_or_insert_with(|| column.snapshot(host)) else {
                return found;
            };
            let Some(section) = usize::try_from(y - (blocks.min_y() >> 4))
                .ok()
                .and_then(|i| blocks.section(i))
            else {
                continue;
            };
            for i in 0..16 * 16 * 16_u16 {
                let [ly, lz, lx] = [i >> 8, i >> 4 & 15, i & 15].map(|v| v as u8);
                if section
                    .block_state(lx, ly, lz)
                    .is_none_or(|s| s.block() != key)
                {
                    continue;
                }
                let pos = [
                    chunk[0] * 16 + i32::from(lx),
                    y * 16 + i32::from(ly),
                    chunk[1] * 16 + i32::from(lz),
                ];
                if host.block_entity(level, pos).is_none() {
                    found.push(pos);
                }
            }
        }
    }
    found
}

/// Gives the block at `pos` the block entity it lacks, by placing it anew. No neighbour is told
/// and nothing drops. False when it still has none.
pub fn give_entity(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    if host.block_entity(level, pos).is_some() {
        return true;
    }
    let Some(state) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(air) = host
        .block_key("minecraft:air")
        .and_then(|air| host.block_states().default_state(air).ok())
    else {
        return false;
    };
    let quiet = BlockUpdateFlags::CLIENTS
        | BlockUpdateFlags::KNOWN_SHAPE
        | BlockUpdateFlags::SUPPRESS_DROPS
        | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS
        | BlockUpdateFlags::SKIP_ON_PLACE;
    PLACING.set(Some(pos));
    if level.set_block(host, pos, air, quiet) == Ok(true)
        && let Err(e) = level.set_block(host, pos, state, quiet)
    {
        log::error!("the block at {pos:?} was not put back: {e:?}");
    }
    PLACING.set(None);
    host.block_entity(level, pos).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_chunk_is_looked_through_once_and_a_tick_after_it_loads() {
        let mut loaded = Loaded::default();
        loaded.add("minecraft:overworld", [1, 2], false);
        loaded.add("minecraft:overworld", [3, 4], true);
        loaded.add("minecraft:the_nether", [5, 6], false);
        assert!(loaded.take("minecraft:overworld").is_empty());
        assert_eq!(loaded.take("minecraft:overworld"), [[1, 2]]);
        assert!(loaded.take("minecraft:overworld").is_empty());
        // Another level ticks on its own.
        assert!(loaded.take("minecraft:the_nether").is_empty());
        assert_eq!(loaded.take("minecraft:the_nether"), [[5, 6]]);
    }
}
