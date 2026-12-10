//! Metal scaffolding (`MetalScaffoldingBlock`): Create's scaffolding is a vanilla
//! `ScaffoldingBlock` that never falls nor breaks, whose `bottom` says it hangs from the block
//! above, and whose `ScaffoldingBlockItem` stacks a column when clicked on itself.
//!
//! Its block parts carry the first three; the item part carries the column walk.

use crate::content;
use mod_api::{
    BlockFace, BlockKey, BlockPart, BlockPos, BlockUpdateFlags, CanSurviveEvent, Direction, Flow,
    IsScaffoldingEvent, ItemKey, ItemPart, LevelHost, LevelSide, LevelWriteHost, LoopContext,
    NeighborChangedEvent, PlacementContext, PlacementContextEvent, PlacementSource, Registrar,
    SupportType, TickBlockEvent,
};

pub fn register(r: &mut dyn Registrar) {
    for id in content::SCAFFOLDS {
        let block = r.block_key(id);
        r.block_part(block, Scaffolding);
        let item = r.item_key(id);
        r.item_part(item, ScaffoldItem { item, block });
    }
}

struct Scaffolding;

#[mod_api::sunrise_part]
impl BlockPart for Scaffolding {
    /// `MetalScaffoldingBlock.tick`: nothing (the template would fall or break).
    fn tick_block(&self, _level: &mut dyn LevelWriteHost, _event: &mut TickBlockEvent) -> Flow {
        Flow::Cancel
    }

    /// `MetalScaffoldingBlock.canSurvive`: anywhere.
    fn can_survive(&self, _level: LevelSide, _event: &mut CanSurviveEvent) -> Option<bool> {
        Some(true)
    }

    /// `MetalScaffoldingBlock.isScaffolding`: true, whatever player asks.
    fn is_scaffolding(&self, _context: &dyn LoopContext, event: &mut IsScaffoldingEvent) {
        event.scaffolding = true;
    }

    /// `MetalScaffoldingBlock.updateShape` from below: `bottom` unless the same scaffolding or
    /// a sturdy top is under it.
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = event.pos;
        let below = [pos.x, pos.y - 1, pos.z];
        let same = level
            .block_state(below)
            .is_some_and(|s| s.block() == event.state.block());
        let sturdy = level
            .block_face_sturdy(below, BlockFace::Up, SupportType::Full)
            .unwrap_or(false);
        let bottom = if is_bottom(same, sturdy) {
            "true"
        } else {
            "false"
        };
        let changed = {
            let facts = level.block_states();
            event.state.property(&facts, "bottom").ok().flatten() != Some(bottom)
        };
        if !changed {
            return;
        }
        let _ = level.set_block_property(
            [pos.x, pos.y, pos.z],
            "bottom",
            bottom,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
    }
}

struct ScaffoldItem {
    item: ItemKey,
    block: BlockKey,
}

#[mod_api::sunrise_part]
impl ItemPart for ScaffoldItem {
    /// `MetalScaffoldingBlockItem.updatePlacementContext`, the vanilla scaffolding column walk:
    /// clicked on the same scaffolding, it goes up (or on, when the click is on a side) to the
    /// first replaceable block within seven horizontal steps, or refuses the placement.
    fn placement_context(
        &self,
        level: LevelSide,
        event: &mut PlacementContextEvent<'_>,
    ) -> Option<Option<PlacementContext>> {
        if event.stack.item() != self.item {
            return None;
        }
        let context = event.context;
        let host: &dyn LevelHost = match level {
            LevelSide::Server(host) => host,
            LevelSide::Client(host) => host,
        };
        let clicked = host.block_state(at(context.pos))?;
        if clicked.block() != self.block {
            return None;
        }
        let direction = walk_direction(context);
        let facts = host.block_states();
        let block = self.block;
        let found = walk(at(context.pos), direction, |at| {
            let state = host.block_state(at)?;
            if state.block() == block {
                Some(Cell::Same)
            } else if facts.replaceable(state) == Some(true) {
                Some(Cell::Replaceable)
            } else {
                Some(Cell::Blocked)
            }
        });
        let Some(at) = found else {
            // The column is blocked or ran out of steps: `updatePlacementContext` returns
            // null, refusing the placement.
            return Some(None);
        };
        let mut next = context.clone();
        next.pos = BlockPos::new(at[0], at[1], at[2]);
        next.hit_pos = next.pos;
        next.face = direction;
        next.replace_clicked = true;
        Some(Some(next))
    }
}

/// `MetalScaffoldingBlock.updateShape` from below: `bottom` unless the same scaffolding or a
/// sturdy top is under it.
pub fn is_bottom(same_below: bool, sturdy_below: bool) -> bool {
    !same_below && !sturdy_below
}

/// What the column walk finds at a position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// The same scaffolding: keep walking.
    Same,
    /// Something a block can be placed into: stop here.
    Replaceable,
    /// Something else: the walk is blocked.
    Blocked,
}

/// The scaffolding column walk: from the scaffolding at `start`, step `direction` while the
/// block is the same scaffolding, and answer the first replaceable position. Seven steps at
/// most when walking horizontally; a vertical walk has no step limit, as upstream's counter
/// only counts horizontal moves. `None` when the column is blocked or out of steps (or the
/// level can't be read).
pub fn walk(
    start: [i32; 3],
    direction: Direction,
    mut at: impl FnMut([i32; 3]) -> Option<Cell>,
) -> Option<[i32; 3]> {
    let horizontal = matches!(
        direction,
        Direction::North | Direction::South | Direction::West | Direction::East
    );
    let mut pos = offset(start, direction.normal());
    let mut steps = 0;
    while steps < 7 {
        match at(pos)? {
            Cell::Same => {}
            Cell::Replaceable => return Some(pos),
            Cell::Blocked => return None,
        }
        pos = offset(pos, direction.normal());
        if horizontal {
            steps += 1;
        }
    }
    None
}

/// The direction the column walk takes: `updatePlacementContext` reads the click's face and the
/// player's look. Sneaking, it goes the way the click points (back out of the block when the
/// click was inside it); otherwise up, or the player's way when the click was on top.
fn walk_direction(context: &PlacementContext) -> Direction {
    match context.source {
        PlacementSource::Player {
            yaw,
            pitch: _,
            sneaking,
        } => {
            if sneaking {
                if context.inside {
                    context.face.opposite()
                } else {
                    context.face
                }
            } else if context.face == Direction::Up {
                look(yaw)
            } else {
                Direction::Up
            }
        }
        // `DirectionalPlaceContext`: no player, so `getHorizontalDirection` is north, and
        // `isSecondaryUseActive` is false.
        PlacementSource::Directional { .. } => {
            if context.face == Direction::Up {
                Direction::North
            } else {
                Direction::Up
            }
        }
        _ => {
            if context.face == Direction::Up {
                Direction::North
            } else {
                Direction::Up
            }
        }
    }
}

/// `Direction.fromYRot` for the horizontal directions.
fn look(yaw: f32) -> Direction {
    match ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) {
        0 => Direction::South,
        1 => Direction::West,
        2 => Direction::North,
        _ => Direction::East,
    }
}

fn at(pos: BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn offset(pos: [i32; 3], normal: [i32; 3]) -> [i32; 3] {
    [pos[0] + normal[0], pos[1] + normal[1], pos[2] + normal[2]]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(face: Direction, sneaking: bool, inside: bool, yaw: f32) -> PlacementContext {
        let mut c = PlacementContext::new(BlockPos::new(0, 64, 0), face, None);
        c.inside = inside;
        c.source = PlacementSource::Player {
            yaw,
            pitch: 0.0,
            sneaking,
        };
        c
    }

    #[test]
    fn looks_become_horizontal_directions() {
        assert_eq!(look(0.0), Direction::South);
        assert_eq!(look(-90.0), Direction::East);
        assert_eq!(look(180.0), Direction::North);
        assert_eq!(look(134.0), Direction::West);
    }

    #[test]
    fn the_walk_goes_up_unless_sneaking_or_clicking_a_side() {
        assert_eq!(
            walk_direction(&context(Direction::Up, false, false, -90.0)),
            Direction::East
        );
        assert_eq!(
            walk_direction(&context(Direction::North, false, false, -90.0)),
            Direction::Up
        );
        assert_eq!(
            walk_direction(&context(Direction::North, true, false, -90.0)),
            Direction::North
        );
        assert_eq!(
            walk_direction(&context(Direction::North, true, true, -90.0)),
            Direction::South
        );
        let mut directional = PlacementContext::new(BlockPos::new(0, 64, 0), Direction::Up, None);
        directional.source = PlacementSource::Directional {
            direction: Direction::Down,
        };
        assert_eq!(walk_direction(&directional), Direction::North);
    }

    #[test]
    fn bottom_is_true_without_support() {
        assert!(is_bottom(false, false));
        assert!(!is_bottom(true, false));
        assert!(!is_bottom(false, true));
        assert!(!is_bottom(true, true));
    }

    #[test]
    fn the_column_walk_stops_at_the_first_replaceable() {
        let column = |cells: &'static [Cell]| {
            move |at: [i32; 3]| {
                let i = (at[1] - 65) as usize;
                Some(cells.get(i).copied().unwrap_or(Cell::Replaceable))
            }
        };
        assert_eq!(
            walk([0, 64, 0], Direction::Up, column(&[Cell::Same, Cell::Same])),
            Some([0, 67, 0])
        );
        assert_eq!(
            walk(
                [0, 64, 0],
                Direction::Up,
                column(&[Cell::Same, Cell::Blocked])
            ),
            None
        );
        assert_eq!(
            walk([0, 64, 0], Direction::Up, column(&[Cell::Replaceable])),
            Some([0, 65, 0])
        );
    }

    #[test]
    fn a_horizontal_walk_is_seven_steps_at_most_but_a_vertical_one_is_not() {
        // A horizontal column of eight same blocks is not reached; a vertical one of eight is.
        let eight_side = |at: [i32; 3]| {
            if at[2] > -8 {
                Some(Cell::Same)
            } else {
                Some(Cell::Replaceable)
            }
        };
        assert_eq!(walk([0, 64, 0], Direction::North, eight_side), None);
        let eight = |at: [i32; 3]| {
            if at[1] < 72 {
                Some(Cell::Same)
            } else {
                Some(Cell::Replaceable)
            }
        };
        assert_eq!(walk([0, 64, 0], Direction::Up, eight), Some([0, 72, 0]));
    }

    #[test]
    fn an_unreadable_position_ends_the_walk() {
        assert_eq!(walk([0, 64, 0], Direction::Up, |_| None), None);
    }

    #[test]
    fn offsets_follow_the_direction() {
        assert_eq!(offset([0, 64, 0], Direction::Up.normal()), [0, 65, 0]);
        assert_eq!(offset([0, 64, 0], Direction::North.normal()), [0, 64, -1]);
    }
}
