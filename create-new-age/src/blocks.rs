//! How the blocks are placed, joined to their neighbours, turned with a wrench and picked up,
//! where that isn't by the shared rules of `placement`.

use crate::create_kinetics::{direction_name, opposite, parse_direction};
use crate::engine::{DIRECTIONS, MachineKind, axis_of, offset, turned};
use crate::heat;
use mod_api::{
    BlockPart, BlockState, Direction, HostBlockStates, LevelHost, LevelSide, LevelTicksHost,
    OnDestroyedByPlayerEvent, PlacementSource, Registrar, ServerHost, StateForPlacementEvent,
    UpdateShapeEvent,
};

pub const PIPE: &str = "create_new_age:heat_pipe";
pub const PUMP: &str = "create_new_age:heat_pump";
pub const LAMP_POST: &str = "create_new_age:lamp_post";
pub const STIRLING: &str = "create_new_age:stirling_engine";
pub const ACCEPTOR: &str = "create_new_age:reactor_fuel_acceptor";
pub const VENT: &str = "create_new_age:reactor_heat_vent";
pub const ROD: &str = "create_new_age:reactor_rod";
pub const EXTENSIONS: [&str; 2] =
    ["create_new_age:basic_motor_extension", "create_new_age:advanced_motor_extension"];
/// The most each extension makes of its motor's stress, in percent.
pub const MOST_STRESS: [i32; 2] = [200, 800];

/// Registered before the shared placement part, whose answer would turn them to the player.
pub fn register(r: &mut dyn Registrar) {
    for id in [PIPE, PUMP, LAMP_POST, STIRLING, ACCEPTOR, VENT, ROD].into_iter().chain(EXTENSIONS) {
        let block = r.block_key(id);
        r.block_part(block, Own);
    }
}

/// `getStateForPlacement`: how a block turns for a click on `face`. `motor` tells whether a motor
/// is that way of it.
fn facing(
    block: &str,
    face: Direction,
    yaw: f32,
    sneaking: bool,
    motor: impl Fn(Direction) -> bool,
) -> Option<(&'static str, &'static str)> {
    let into = opposite(face);
    Some(match block {
        ACCEPTOR | VENT => ("facing", direction_name(face)),
        PUMP => ("facing", direction_name(if sneaking { face } else { into })),
        STIRLING => {
            // `Direction.fromYRot`: south and north are the even quarters.
            let along_z = ((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(2) == 0;
            ("axis", if along_z { "z" } else { "x" })
        }
        ROD => ("axis", ["x", "y", "z"][usize::from(axis_of(face))]),
        block if EXTENSIONS.contains(&block) => {
            let to = if sneaking {
                face
            } else if motor(into) {
                into
            } else {
                DIRECTIONS.into_iter().find(|d| motor(*d)).unwrap_or(into)
            };
            ("facing", direction_name(to))
        }
        _ => return None,
    })
}

/// The property of a lamp post's or pipe's side.
fn side(block: &str, dir: Direction) -> &'static str {
    match dir {
        Direction::Down if block == LAMP_POST => "bottom",
        Direction::Up if block == LAMP_POST => "top",
        dir => direction_name(dir),
    }
}

fn block_at(level: &dyn LevelHost, pos: [i32; 3]) -> Option<&str> {
    level.block_state(pos).and_then(|state| level.state_block(state))
}

fn property_at(level: &dyn LevelHost, pos: [i32; 3], property: &str) -> Option<String> {
    let state = level.block_state(pos)?;
    let facts = level.block_states();
    state.property(&facts, property).ok().flatten().map(str::to_owned)
}

/// Whether a block shows itself joined on a side. Posts join sideways only when they are put
/// against each other: the one being placed to the one `clicked`, the others to one that is
/// joined to them.
fn joined(
    level: &dyn LevelHost,
    block: &str,
    pos: [i32; 3],
    dir: Direction,
    clicked: Option<Direction>,
) -> bool {
    let next = offset(pos, dir);
    let there = block_at(level, next);
    if block != LAMP_POST {
        let facing = || property_at(level, next, "facing").and_then(|f| parse_direction(&f));
        return there
            .and_then(MachineKind::from_block_id)
            .is_some_and(|kind| heat::connects(kind, facing(), dir));
    }
    let post = there == Some(LAMP_POST);
    match (dir, clicked) {
        (Direction::Up | Direction::Down, _) => !post,
        (dir, Some(clicked)) => post && dir == clicked,
        (dir, None) => {
            post && property_at(level, next, direction_name(opposite(dir))).as_deref() == Some("true")
        }
    }
}

struct Own;

#[mod_api::sunrise_part]
impl BlockPart for Own {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let level: &dyn LevelHost = level;
        let block = level.state_block(event.state)?;
        let at = event.context.pos;
        let pos = [at.x, at.y, at.z];
        let face = event.context.face;
        let (yaw, sneaking) = match event.context.source {
            PlacementSource::Player { yaw, sneaking, .. } => (yaw, sneaking),
            _ => (0.0, false),
        };
        let motor = |dir| {
            block_at(level, offset(pos, dir))
                .and_then(MachineKind::from_block_id)
                .is_some_and(MachineKind::is_motor)
        };
        let mut set: Vec<_> = facing(block, face, yaw, sneaking, motor).into_iter().collect();
        if matches!(block, PIPE | PUMP | LAMP_POST) {
            for dir in DIRECTIONS {
                let on = joined(level, block, pos, dir, Some(opposite(face)));
                set.push((side(block, dir), if on { "true" } else { "false" }));
            }
        }
        let state = set.into_iter().fold(event.state, |state, (property, value)| {
            level.state_with_property(state, property, value).unwrap_or(state)
        });
        Some(Some(state))
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let level: &dyn LevelHost = level;
        let block = level.state_block(event.state)?;
        if !matches!(block, PIPE | PUMP | LAMP_POST) {
            return None;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let on = joined(level, block, pos, event.direction, None);
        let on = if on { "true" } else { "false" };
        level.state_with_property(event.state, side(block, event.direction), on)
    }

    /// A working rod blows up when it is broken; that happens once it is gone.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let lit = {
            let facts = host.block_states();
            event.state.property(&facts, "lit").ok().flatten() == Some("true")
        };
        if lit
            && let Some(level) = host.player(event.player).and_then(|p| p.entity().level(&*host))
            && let Some(dim) = level.dimension().id(&*host).map(str::to_owned)
        {
            crate::BROKEN_RODS.with_borrow_mut(|b| b.push((dim, event.pos)));
        }
        None
    }
}

/// What a wrench makes of a block's state: the property it changes and its new value
/// (`onWrenched`). `post` tells whether another lamp post is that way.
pub fn wrenched(
    block: &str,
    property: impl Fn(&str) -> Option<String>,
    face: Direction,
    post: impl Fn(Direction) -> bool,
) -> Option<(&'static str, &'static str)> {
    match block {
        "create_new_age:electrical_connector" => {
            Some(("mode", if property("mode")? == "pull" { "inert" } else { "pull" }))
        }
        STIRLING => Some(("axis", if property("axis")? == "x" { "z" } else { "x" })),
        LAMP_POST => {
            let on = property(direction_name(face))?;
            post(face).then(|| (direction_name(face), if on == "true" { "false" } else { "true" }))
        }
        block if !wrenches(block) || EXTENSIONS.contains(&block) => None,
        block => {
            let kind = MachineKind::from_block_id(block);
            // A motor's wrench is for its redstone.
            if kind.is_some_and(MachineKind::is_motor) {
                return None;
            }
            if let Some(facing) = property("facing") {
                let next = turned(parse_direction(&facing)?, face)?;
                // An energiser stays upright.
                let upright = kind.is_some_and(MachineKind::is_energiser);
                return (!upright || axis_of(next) != 1).then(|| ("facing", direction_name(next)));
            }
            let along = match property("axis")?.as_str() {
                "x" => Direction::East,
                "y" => Direction::Up,
                _ => Direction::South,
            };
            let next = axis_of(turned(along, face)?);
            Some(("axis", ["x", "y", "z"][usize::from(next)]))
        }
    }
}

/// Whether a wrench works the block at all (`IWrenchable`): sneaking, it picks these up.
pub fn wrenches(block: &str) -> bool {
    MachineKind::from_block_id(block).is_some()
        || block == LAMP_POST
        || EXTENSIONS.contains(&block)
        || matches!(
            block.strip_prefix("create_new_age:"),
            Some("reactor_casing" | "reactor_glass")
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_face_the_way_upstream_places_them() {
        let place = |block, face, sneaking, motor: Option<Direction>| {
            facing(block, face, 0.0, sneaking, |d| Some(d) == motor).expect(block).1
        };
        let (up, east) = (Direction::Up, Direction::East);
        assert_eq!(place(VENT, up, false, None), "up");
        assert_eq!(place(PUMP, up, false, None), "down", "into the block clicked");
        assert_eq!(place(PUMP, up, true, None), "up");
        assert_eq!(place(EXTENSIONS[0], up, false, None), "down");
        assert_eq!(place(EXTENSIONS[0], up, false, Some(east)), "east", "to the motor beside it");
        assert_eq!(place(EXTENSIONS[0], up, true, Some(east)), "up");
        assert_eq!(place(ROD, east, false, None), "x");
        assert_eq!(facing(STIRLING, up, 90.0, false, |_| false), Some(("axis", "x")));
        assert_eq!(facing(STIRLING, up, 0.0, false, |_| false), Some(("axis", "z")));
        assert_eq!(facing(LAMP_POST, up, 0.0, false, |_| false), None);
    }

    fn wrench(block: &str, value: &str, face: Direction) -> Option<(&'static str, &'static str)> {
        let named = match value {
            "x" | "y" | "z" => "axis",
            "pull" | "inert" => "mode",
            "true" | "false" => "east",
            _ => "facing",
        };
        wrenched(block, |p| (p == named).then(|| value.to_owned()), face, |d| d == Direction::East)
    }

    #[test]
    fn a_wrench_does_to_each_block_what_upstreams_does() {
        let (up, east) = (Direction::Up, Direction::East);
        let connector = "create_new_age:electrical_connector";
        assert_eq!(wrench(connector, "inert", up), Some(("mode", "pull")));
        assert_eq!(wrench(connector, "pull", up), Some(("mode", "inert")));
        assert_eq!(wrench(STIRLING, "x", east), Some(("axis", "z")));
        assert_eq!(wrench(LAMP_POST, "true", east), Some(("east", "false")));
        assert_eq!(wrench(LAMP_POST, "true", Direction::West), None);
        let energiser = "create_new_age:basic_energiser";
        assert_eq!(wrench(energiser, "north", up), Some(("facing", "east")));
        assert_eq!(wrench(energiser, "north", east), None, "it stays upright");
        assert_eq!(wrench(PUMP, "north", east), Some(("facing", "down")));
        assert_eq!(wrench("create_new_age:generator_coil", "y", east), Some(("axis", "z")));
        assert_eq!(wrench("create_new_age:basic_motor", "north", up), None);
        assert_eq!(wrench(EXTENSIONS[1], "north", up), None);
        assert_eq!(wrench("create_new_age:magnetite_block", "north", up), None);
    }

    fn data(path: &str) -> String {
        let file = format!("{}/data/create_new_age/{path}.json", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&file).expect(&file).split_whitespace().collect()
    }

    #[test]
    fn joined_blocks_have_an_outline_for_every_way_they_join() {
        for block in ["heat_pipe", "lamp_post"] {
            let text = data(&format!("sunrise/block/{block}"));
            for ways in 0..64_u32 {
                let key: Vec<_> = (0..6).map(|i| (ways >> i & 1 == 1).to_string()).collect();
                assert!(text.contains(&format!("\"{}\":[[", key.join(","))), "{block} {key:?}");
            }
        }
    }

    #[test]
    fn a_working_rod_drops_nothing_and_an_engine_never_stands_upright() {
        assert!(data("loot_table/blocks/reactor_rod").contains("\"state\":{\"lit\":\"false\"}"));
        assert!(data("sunrise/block/stirling_engine").contains("\"default_state\":{\"axis\":\"x\"}"));
    }
}
