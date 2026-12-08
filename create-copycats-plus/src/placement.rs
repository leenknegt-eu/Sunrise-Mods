// Copied from shared/placement.rs by tools/sync_shared.py: edit it there.
//! Which way a placed block faces. The game places a block whose `facing` or `axis` the port
//! declared itself in its default state; this turns it, from the look and the clicked face.
//!
//! `facing` is turned to the player, up and down too when the block can face there; `axis` is the
//! clicked face's when the block can stand upright, else the look's.

use mod_api::{
    BlockPart, BlockState, Direction, FluidKey, LevelHost, LevelSide, PlacementSource, Registrar,
    StateForPlacementEvent,
};
use std::sync::OnceLock;

/// The port's blocks that declare `facing` or `axis` themselves, one a line.
const BLOCKS: &str = include_str!("placed_blocks.txt");

static WATER: OnceLock<FluidKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    for id in BLOCKS.lines() {
        let key = r.block_key(id);
        r.block_part(key, Placed);
    }
}

struct Placed;

#[mod_api::sunrise_part]
impl BlockPart for Placed {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let (yaw, pitch) = match event.context.source {
            PlacementSource::Player { yaw, pitch, .. } => (yaw, pitch),
            _ => return None,
        };
        let placed = turned(level, event.state, yaw, pitch, event.context.face)?;
        // An answer here replaces the game's own waterlogging too.
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        let logged = level.state_with_property(placed, "waterlogged", &water.to_string());
        Some(Some(logged.unwrap_or(placed)))
    }
}

fn turned(
    level: &dyn LevelHost,
    state: BlockState,
    yaw: f32,
    pitch: f32,
    face: Direction,
) -> Option<BlockState> {
    let set = |property, value| level.state_with_property(state, property, value);
    let look = horizontal(yaw);
    if let Some(vertical) = vertical(pitch)
        && let Some(turned) = set("facing", opposite(vertical))
    {
        return Some(turned);
    }
    set("facing", opposite(look))
        .or_else(|| set("axis", "y").and_then(|_| set("axis", axis(name(face)))))
        .or_else(|| set("axis", axis(look)))
}

/// `Direction.fromYRot`.
fn horizontal(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
}

/// Up or down when that is the nearest of the six directions to the look.
fn vertical(pitch: f32) -> Option<&'static str> {
    match pitch {
        p if p > 45.0 => Some("down"),
        p if p < -45.0 => Some("up"),
        _ => None,
    }
}

fn opposite(d: &str) -> &'static str {
    match d {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        "east" => "west",
        "up" => "down",
        _ => "up",
    }
}

fn axis(d: &str) -> &'static str {
    match d {
        "east" | "west" => "x",
        "up" | "down" => "y",
        _ => "z",
    }
}

fn name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_become_directions() {
        assert_eq!(horizontal(0.0), "south");
        assert_eq!(horizontal(-90.0), "east");
        assert_eq!(horizontal(180.0), "north");
        assert_eq!(horizontal(134.0), "west");
        assert_eq!(
            (vertical(60.0), vertical(-60.0), vertical(10.0)),
            (Some("down"), Some("up"), None)
        );
        assert_eq!(
            (opposite("up"), axis("west"), axis("north")),
            ("down", "x", "z")
        );
    }

    #[test]
    fn every_listed_block_is_declared_with_the_property() {
        for id in BLOCKS.lines() {
            let (ns, path) = id.split_once(':').expect(id);
            let file = format!(
                "{}/data/{ns}/sunrise/block/{path}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let text = std::fs::read_to_string(&file).expect(&file);
            assert!(
                text.contains("\"facing\"") || text.contains("\"axis\""),
                "{id}"
            );
        }
    }
}
