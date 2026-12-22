//! `ExperienceLightningCharger`: a bolt on a Block of Experience, or on the rod it carries, turns
//! it and some of the blocks around it into Blocks of Super Experience.

use crate::machine::{Dice, new_block};
use mod_api::{BlockUpdateFlags, HostBlockStates, Identifier, LevelRef, ServerHost};

const PLAIN: &str = "create:experience_block";
const CHARGED: &str = "create_enchantment_industry:super_experience_block";

/// The block a bolt at `at` comes down on.
pub fn struck([x, y, z]: [f64; 3]) -> [i32; 3] {
    [x, y - 1e-6, z].map(|c| c.floor() as i32)
}

/// The block that carries a rod facing `facing`.
pub fn behind([x, y, z]: [i32; 3], facing: &str) -> [i32; 3] {
    match facing {
        "down" => [x, y + 1, z],
        "north" => [x, y, z + 1],
        "south" => [x, y, z - 1],
        "west" => [x + 1, y, z],
        "east" => [x - 1, y, z],
        _ => [x, y - 1, z],
    }
}

/// Walks from `start` and calls `charge` for each place it tries; a place that charged is where
/// the walk goes on from.
fn walk(start: [i32; 3], dice: &mut Dice, mut charge: impl FnMut([i32; 3], bool) -> bool) {
    if !charge(start, false) {
        return;
    }
    for _ in 0..dice.below(3) + 3 {
        let mut at = start;
        for _ in 0..dice.below(8) + 1 {
            let next = (0..10).find_map(|_| {
                let next = at.map(|c| c + dice.below(3) as i32 - 1);
                charge(next, true).then_some(next)
            });
            let Some(next) = next else { break };
            at = next;
        }
    }
}

pub fn strike(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
    let mut pos = struck(at);
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let rods = Identifier::parse("c:lightning_rods")
        .ok()
        .and_then(|id| host.tags().key(&id));
    if rods.is_some_and(|rods| state.is_in_tag(host.tags(), rods.typed()) == Some(true)) {
        let facts = host.block_states();
        pos = behind(pos, state.property(&facts, "facing").ok().flatten().unwrap_or("up"));
    }
    let Some(charged) = new_block(&*host, CHARGED) else {
        return;
    };
    let mut dice = Dice::new(host, level);
    walk(pos, &mut dice, |pos, particles| {
        let plain = level
            .block_state(&*host, pos)
            .is_some_and(|state| state.block().id(&*host) == Some(PLAIN));
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let done = plain && level.set_block(host, pos, charged, flags) == Ok(true);
        if done && particles {
            level.level_event(host, 3002, pos, -1);
        }
        done
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn a_bolt_strikes_the_block_under_it_or_the_one_the_rod_is_on() {
        assert_eq!(struck([0.5, 65.0, -0.5]), [0, 64, -1]);
        assert_eq!(behind([0, 64, 0], "up"), [0, 63, 0]);
        assert_eq!(behind([0, 64, 0], "east"), [-1, 64, 0]);
    }

    #[test]
    fn a_strike_spreads_through_touching_blocks_alone() {
        let mut most = 0;
        for seed in 0..50 {
            let mut plain: HashSet<_> = (0..64).map(|i| [i % 8, i / 8, 0]).collect();
            plain.insert([40, 0, 0]);
            let before = plain.len();
            walk([4, 4, 0], &mut Dice::seeded(seed), |pos, _| plain.remove(&pos));
            let charged = before - plain.len();
            assert!((1..=41).contains(&charged), "{charged}");
            assert!(plain.contains(&[40, 0, 0]), "it doesn't touch the rest");
            most = most.max(charged);
        }
        assert!(most > 5);
        let mut tried = 0;
        walk([0, 0, 0], &mut Dice::seeded(1), |_, _| {
            tried += 1;
            false
        });
        assert_eq!(tried, 1, "a bolt on anything else does nothing");
    }
}
