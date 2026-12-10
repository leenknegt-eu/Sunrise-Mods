//! The walkway chain: upstream's `WalkwayBlock.initWalkway`, `getWalkwayChain` and
//! `nextSegmentPosition`, over a small world view so they can be tested without the game.

use crate::blocks::{WalkInfo, Slope};

/// What the chain logic reads from the level.
pub trait WalkWorld {
    fn walk(&self, pos: [i32; 3]) -> Option<WalkInfo>;
    fn is_loaded(&self, pos: [i32; 3]) -> bool;
    /// Whether a walkway block entity is resident at `pos`
    /// (`Level.getBlockEntity(pos) instanceof WalkwayBlockEntity`).
    fn has_block_entity(&self, pos: [i32; 3]) -> bool;
}

/// The result of [`init_walkway`], applied by the block entity tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InitOutcome {
    /// Nothing to do (client side, debug generator, or the block is not a walkway).
    Nothing,
    /// The chain reaches a chunk that is not loaded: wait for it.
    Wait,
    /// Upstream destroys the block at this position.
    Destroy([i32; 3]),
    /// Every position of `chain` gets `controller` as its controller and the chain's length.
    Init {
        controller: [i32; 3],
        chain: Vec<[i32; 3]>,
    },
}

/// `WalkwayBlock.initWalkway`.
pub fn init_walkway(world: &impl WalkWorld, pos: [i32; 3]) -> InitOutcome {
    if world.walk(pos).is_none() {
        return InitOutcome::Nothing;
    }
    // Find the controller: walk forward until the chain ends.
    let mut limit = 1100;
    let mut escalator = false;
    let mut current = pos;
    let mut terminal = false;
    while limit > 0 {
        limit -= 1;
        let Some(state) = world.walk(current) else {
            return InitOutcome::Destroy(pos);
        };
        escalator |= state.slope.is_escalator();
        let next = state.next_segment_position(current, true, terminal);
        terminal = true;
        let Some(next) = next else { break };
        if !world.is_loaded(next) {
            return InitOutcome::Wait;
        }
        current = next;
    }

    let chain = get_walkway_chain(world, current);
    let min_size = if escalator { 5 } else { 3 };
    if chain.len() < min_size {
        return InitOutcome::Destroy(current);
    }
    // Every segment must hold a walkway block entity, as upstream requires before
    // handing the chain its controller.
    if chain
        .iter()
        .any(|p| world.walk(*p).is_none() || !world.has_block_entity(*p))
    {
        return InitOutcome::Destroy(current);
    }
    InitOutcome::Init {
        controller: current,
        chain,
    }
}

/// `WalkwayBlock.getWalkwayChain`: the controller first, then back toward the other end.
pub fn get_walkway_chain(world: &impl WalkWorld, controller_pos: [i32; 3]) -> Vec<[i32; 3]> {
    let mut positions = Vec::new();
    if world.walk(controller_pos).is_none() {
        return positions;
    }
    let mut limit = 1000;
    let mut current = Some(controller_pos);
    let mut terminal = false;
    while limit > 0 {
        limit -= 1;
        let Some(pos) = current else { break };
        let Some(state) = world.walk(pos) else { break };
        positions.push(pos);
        current = state.next_segment_position(pos, !terminal, terminal);
        terminal = true;
    }
    positions
}

/// `WalkwayTerminalBlock.isEscalator`: whether the walkway in front of the terminal is an
/// escalator (a terminal's own slope is `Terminal`, whose in-front check is recursive).
pub fn terminal_is_escalator(world: &impl WalkWorld, pos: [i32; 3], facing: mod_api::Direction) -> bool {
    let other = crate::blocks::offset_pos(pos, facing, 1);
    let Some(other_state) = world.walk(other) else {
        return false;
    };
    if other_state.slope == Slope::Terminal {
        return false;
    }
    other_state.kind.is_escalator()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::{Caps, Kind};
    use mod_api::Direction;
    use std::collections::HashMap;

    #[derive(Default)]
    struct TestWorld {
        blocks: HashMap<[i32; 3], WalkInfo>,
        unloaded: Vec<[i32; 3]>,
        no_block_entity: Vec<[i32; 3]>,
    }

    impl WalkWorld for TestWorld {
        fn walk(&self, pos: [i32; 3]) -> Option<WalkInfo> {
            self.blocks.get(&pos).copied()
        }
        fn is_loaded(&self, pos: [i32; 3]) -> bool {
            !self.unloaded.contains(&pos)
        }
        fn has_block_entity(&self, pos: [i32; 3]) -> bool {
            !self.no_block_entity.contains(&pos)
        }
    }

    fn walk(kind: Kind, facing: Direction, slope: Slope) -> WalkInfo {
        WalkInfo {
            kind,
            facing,
            slope,
            caps: Caps::NoShaft,
            left: false,
            shaft: false,
        }
    }

    /// A straight walkway of `n` blocks facing east, terminal at both ends.
    fn line(n: i32) -> TestWorld {
        let mut w = TestWorld::default();
        for x in 0..n {
            let kind = if x == 0 || x == n - 1 {
                Kind::Terminal
            } else {
                Kind::Narrow
            };
            let slope = if kind == Kind::Terminal {
                Slope::Terminal
            } else {
                Slope::Horizontal
            };
            // The far terminal faces back along the chain, as `createSteps` places it.
            let facing = if x == n - 1 {
                Direction::West
            } else {
                Direction::East
            };
            w.blocks.insert([x, 64, 0], walk(kind, facing, slope));
        }
        w
    }

    #[test]
    fn a_short_chain_is_destroyed() {
        let w = line(2);
        assert_eq!(init_walkway(&w, [0, 64, 0]), InitOutcome::Destroy([1, 64, 0]));
    }

    #[test]
    fn a_walkway_of_three_initializes_from_its_controller() {
        let w = line(3);
        let outcome = init_walkway(&w, [0, 64, 0]);
        assert_eq!(
            outcome,
            InitOutcome::Init {
                controller: [2, 64, 0],
                chain: vec![[2, 64, 0], [1, 64, 0], [0, 64, 0]],
            }
        );
    }

    /// A consistent escalator chain: bottom terminal, bottom, two middles, top,
    /// horizontal and the top terminal, as an escalator is laid out.
    fn escalator() -> TestWorld {
        let mut w = TestWorld::default();
        let e = Direction::East;
        w.blocks.insert([0, 64, 0], walk(Kind::Terminal, e, Slope::Terminal));
        w.blocks.insert([1, 64, 0], walk(Kind::NarrowEscalator, e, Slope::Bottom));
        w.blocks.insert([2, 65, 0], walk(Kind::NarrowEscalator, e, Slope::Middle));
        w.blocks.insert([3, 66, 0], walk(Kind::NarrowEscalator, e, Slope::Middle));
        w.blocks.insert([4, 67, 0], walk(Kind::NarrowEscalator, e, Slope::Top));
        w.blocks.insert([5, 67, 0], walk(Kind::NarrowEscalator, e, Slope::Horizontal));
        w.blocks.insert([6, 67, 0], walk(Kind::Terminal, Direction::West, Slope::Terminal));
        w
    }

    #[test]
    fn an_escalator_needs_five() {
        let w = escalator();
        assert!(matches!(init_walkway(&w, [0, 64, 0]), InitOutcome::Init { .. }));
        // Cut it below five segments: the chain is destroyed.
        let mut w = escalator();
        for x in 2..=6 {
            w.blocks.remove(&[x, 64 + (x as i32 - 1).min(3), 0]);
        }
        let mut w2 = escalator();
        w2.blocks.remove(&[2, 65, 0]);
        w2.blocks.remove(&[3, 66, 0]);
        w2.blocks.remove(&[4, 67, 0]);
        assert!(matches!(init_walkway(&w2, [0, 64, 0]), InitOutcome::Destroy(_)));
        let _ = w;
    }

    #[test]
    fn a_chain_without_block_entities_is_destroyed() {
        let mut w = line(5);
        w.no_block_entity.push([1, 64, 0]);
        assert_eq!(init_walkway(&w, [0, 64, 0]), InitOutcome::Destroy([4, 64, 0]));
        w.no_block_entity.clear();
        assert!(matches!(init_walkway(&w, [0, 64, 0]), InitOutcome::Init { .. }));
    }

    #[test]
    fn an_unloaded_chunk_waits() {
        let mut w = line(5);
        w.unloaded.push([2, 64, 0]);
        assert_eq!(init_walkway(&w, [0, 64, 0]), InitOutcome::Wait);
    }

    #[test]
    fn a_chain_stops_at_the_first_non_walkway() {
        let mut w = line(5);
        let chain = get_walkway_chain(&w, [4, 64, 0]);
        assert_eq!(chain, vec![[4, 64, 0], [3, 64, 0], [2, 64, 0], [1, 64, 0], [0, 64, 0]]);
        w.blocks.remove(&[3, 64, 0]);
        assert_eq!(get_walkway_chain(&w, [4, 64, 0]), vec![[4, 64, 0]]);
    }

    #[test]
    fn a_terminal_finds_an_escalator_in_front() {
        let mut w = TestWorld::default();
        w.blocks.insert([0, 64, 0], walk(Kind::Terminal, Direction::East, Slope::Terminal));
        w.blocks.insert([1, 64, 0], walk(Kind::WideEscalatorCenter, Direction::East, Slope::Bottom));
        assert!(terminal_is_escalator(&w, [0, 64, 0], Direction::East));
        w.blocks.insert([1, 64, 0], walk(Kind::Narrow, Direction::East, Slope::Horizontal));
        assert!(!terminal_is_escalator(&w, [0, 64, 0], Direction::East));
        assert!(!terminal_is_escalator(&w, [9, 64, 0], Direction::East));
    }
}
