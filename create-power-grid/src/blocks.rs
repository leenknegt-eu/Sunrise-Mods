//! Which way each block is placed, `getStateForPlacement` of the upstream blocks. A Sunrise block
//! declared from a template is otherwise placed in its default state, whatever way the player
//! looks.
//!
//! The winding (placed by its own item upstream) and the transformers (put together out of
//! several blocks) are not placed here.

use mod_api::{
    BlockPart, BlockState, Direction, LevelHost, LevelSide, PlacementSource,
    Registrar, StateForPlacementEvent,
};

/// The blocks this module turns.
pub const BLOCKS: &[&str] = &[
    "powergrid:alarm_bell",
    "powergrid:andesite_encased_crt",
    "powergrid:brass_encased_crt",
    "powergrid:carbon_pile_coil",
    "powergrid:circuit_design_table",
    "powergrid:constant_speed_motor",
    "powergrid:contactor",
    "powergrid:cord_junction",
    "powergrid:creative_current_source",
    "powergrid:creative_resistor",
    "powergrid:creative_voltage_source",
    "powergrid:crt",
    "powergrid:current_gauge",
    "powergrid:device_connector",
    "powergrid:electric_fan",
    "powergrid:electric_motor",
    "powergrid:electric_pump",
    "powergrid:energy_meter",
    "powergrid:factory_light",
    "powergrid:fe_inverter",
    "powergrid:fuse_holder",
    "powergrid:generator_clutch",
    "powergrid:generator_commutator",
    "powergrid:generator_housing",
    "powergrid:generator_induction_rotor",
    "powergrid:generator_large_induction_rotor",
    "powergrid:generator_vertical_commutator",
    "powergrid:heating_coil",
    "powergrid:heavy_wire_connector",
    "powergrid:hv_breaker",
    "powergrid:hv_switch",
    "powergrid:light_fixture",
    "powergrid:lv_button",
    "powergrid:lv_switch",
    "powergrid:modular_display",
    "powergrid:mv_switch",
    "powergrid:plotter",
    "powergrid:portable_battery",
    "powergrid:potato_battery",
    "powergrid:power_gauge",
    "powergrid:power_resistor",
    "powergrid:punch_card_reader",
    "powergrid:redstone_converter",
    "powergrid:rheostat",
    "powergrid:servo",
    "powergrid:socket",
    "powergrid:solar_panel",
    "powergrid:solar_panel_bearing",
    "powergrid:spark_gap",
    "powergrid:thermometer",
    "powergrid:variac",
    "powergrid:vertical_generator_housing",
    "powergrid:voltage_gauge",
    "powergrid:wire_connector",
];

pub fn register(r: &mut dyn Registrar) {
    for &block in BLOCKS {
        let key = r.block_key(block);
        r.block_part(key, Placed);
    }
}

/// Where the one placing a block looks, in the game's degrees.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub yaw: f32,
    pub pitch: f32,
}

impl Look {
    fn towards(direction: Direction) -> Self {
        let yaw = match direction {
            Direction::West => 90.0,
            Direction::North => 180.0,
            Direction::East => 270.0,
            _ => 0.0,
        };
        let pitch = match direction {
            Direction::Up => -90.0,
            Direction::Down => 90.0,
            _ => 0.0,
        };
        Self { yaw, pitch }
    }

    /// `Direction.fromYRot`.
    fn horizontal(self) -> Direction {
        [Direction::South, Direction::West, Direction::North, Direction::East]
            [((self.yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
    }

    fn vector(self) -> [f32; 3] {
        let (yaw, pitch) = (self.yaw.to_radians(), self.pitch.to_radians());
        [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
    }

    /// The looking direction on an axis.
    fn on(self, axis: usize) -> Direction {
        let positive = self.vector()[axis] > 0.0;
        match (axis, positive) {
            (0, true) => Direction::East,
            (0, false) => Direction::West,
            (1, true) => Direction::Up,
            (1, false) => Direction::Down,
            (_, true) => Direction::South,
            (_, false) => Direction::North,
        }
    }

    /// `BlockPlaceContext.getNearestLookingDirection`.
    fn nearest(self) -> Direction {
        let vector = self.vector().map(f32::abs);
        let axis = (0..3).fold(0, |best, axis| if vector[axis] > vector[best] { axis } else { best });
        self.on(axis)
    }
}

fn name(direction: Direction) -> &'static str {
    match direction {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

fn axis(direction: Direction) -> usize {
    match direction {
        Direction::East | Direction::West => 0,
        Direction::Up | Direction::Down => 1,
        Direction::North | Direction::South => 2,
    }
}

fn clockwise(direction: Direction) -> Direction {
    match direction {
        Direction::North => Direction::East,
        Direction::East => Direction::South,
        Direction::South => Direction::West,
        Direction::West => Direction::North,
        vertical => vertical,
    }
}

/// `Direction.get2DDataValue`.
fn quarter(horizontal: Direction) -> usize {
    match horizontal {
        Direction::West => 1,
        Direction::North => 2,
        Direction::East => 3,
        _ => 0,
    }
}

const AXES: [&str; 3] = ["x", "y", "z"];
const ROTATIONS: [&str; 4] = ["0", "1", "2", "3"];

fn flag(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

/// The properties of a block put against `face`, `click_height` up the clicked block's cell.
/// `rotor` tells whether a generator's rotor part turning on an axis stands next to it on that
/// axis.
pub fn placed(
    block: &str,
    face: Direction,
    look: Look,
    sneaking: bool,
    click_height: f64,
    rotor: impl Fn(usize) -> bool,
) -> Vec<(&'static str, &'static str)> {
    let into = face.opposite();
    let upright = axis(into) == 1;
    let ahead = look.horizontal();
    let nearest = look.nearest();
    let swap = |plain: Direction, sneaky: Direction| {
        vec![("facing", name(if sneaking { sneaky } else { plain }))]
    };
    match block.strip_prefix("powergrid:").unwrap_or(block) {
        // `SurfaceElectricBlock`; the resistors are modelled the other way round.
        kind @ ("fuse_holder" | "power_resistor" | "creative_resistor") => {
            let along = if upright {
                axis(ahead) != 0
            } else {
                axis(nearest) == axis(clockwise(into))
            };
            let along = along == (kind == "fuse_holder");
            vec![("facing", name(into)), ("axis_along_first", flag(along))]
        }
        "light_fixture" => {
            let along = !(upright && axis(ahead) == 0);
            vec![("facing", name(face)), ("axis_along_first", flag(along))]
        }
        "lv_switch" | "mv_switch" | "lv_button" => {
            let turn = if upright { quarter(ahead) + 3 } else { 0 } + if sneaking { 3 } else { 0 };
            vec![("facing", name(into)), ("rotation", ROTATIONS[turn % 4])]
        }
        "device_connector" | "fe_inverter" | "redstone_converter" | "socket" => {
            let turn = if upright { quarter(ahead) } else { 1 } + if sneaking { 2 } else { 0 };
            vec![("facing", name(into)), ("rotation", ROTATIONS[turn % 4])]
        }
        "wire_connector" | "heavy_wire_connector" | "cord_junction" | "thermometer" => {
            vec![("facing", name(into))]
        }
        // `HorizontalElectricBlock`.
        "alarm_bell" | "andesite_encased_crt" | "brass_encased_crt" | "circuit_design_table"
        | "current_gauge" | "voltage_gauge" | "energy_meter" | "heating_coil" | "modular_display"
        | "portable_battery" => swap(ahead, ahead.opposite()),
        "creative_voltage_source" | "creative_current_source" | "power_gauge" | "crt"
        | "carbon_pile_coil" | "plotter" | "punch_card_reader" | "hv_breaker" => {
            swap(ahead.opposite(), ahead)
        }
        "rheostat" | "variac" => vec![("facing", name(ahead.opposite()))],
        "potato_battery" => swap(clockwise(ahead), clockwise(ahead.opposite())),
        "hv_switch" => vec![("facing", name(clockwise(ahead)))],
        "generator_vertical_commutator" | "vertical_generator_housing" => {
            vec![("facing", name(ahead))]
        }
        "generator_housing" => {
            vec![("facing", name(ahead)), ("up", flag(click_height > 0.5))]
        }
        // `DirectionalElectricBlock`, and the clutch.
        "electric_fan" | "electric_pump" | "solar_panel" | "generator_clutch" => {
            swap(nearest, nearest.opposite())
        }
        "electric_motor" | "constant_speed_motor" | "servo" | "solar_panel_bearing" => {
            swap(nearest.opposite(), nearest)
        }
        "contactor" | "factory_light" | "spark_gap" => {
            let along = if sneaking { clockwise(ahead) } else { ahead };
            vec![("axis", AXES[axis(along)])]
        }
        "generator_induction_rotor" | "generator_large_induction_rotor" => {
            let along = only((0..3).filter(|axis| rotor(*axis))).unwrap_or(axis(nearest));
            vec![("axis", AXES[along])]
        }
        "generator_commutator" => {
            let along = only([0, 2].into_iter().filter(|axis| rotor(*axis)));
            vec![("facing", name(along.map_or(ahead, |axis| look.on(axis))))]
        }
        _ => Vec::new(),
    }
}

fn only(mut found: impl Iterator<Item = usize>) -> Option<usize> {
    let first = found.next()?;
    found.next().is_none().then_some(first)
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
        let level: &dyn LevelHost = level;
        let block = level.state_block(event.state)?;
        let context = &event.context;
        let at = [context.pos.x, context.pos.y, context.pos.z];
        let (look, sneaking) = match context.source {
            PlacementSource::Player { yaw, pitch, sneaking, .. } => (Look { yaw, pitch }, sneaking),
            PlacementSource::Directional { direction, .. } => (Look::towards(direction), false),
            _ => (Look { yaw: 0.0, pitch: 0.0 }, false),
        };
        let rotor = |axis: usize| {
            [-1, 1].into_iter().any(|step| {
                let mut next = at;
                next[axis] += step;
                rotor_axis(level, next) == Some(axis)
            })
        };
        let height = context.hit[1] - f64::from(at[1]);
        let state = placed(block, context.face, look, sneaking, height, rotor)
            .into_iter()
            .fold(event.state, |state, (property, value)| {
                level.state_with_property(state, property, value).unwrap_or(state)
            });
        Some(Some(state))
    }
}

/// The axis the generator part at a position turns on.
fn rotor_axis(level: &dyn LevelHost, pos: [i32; 3]) -> Option<usize> {
    let state = level.block_state(pos)?;
    let block = level.state_block(state)?;
    let facts = level.block_states();
    crate::device::rotor_axis(state, &facts, block)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::Value;

    const NORTH: Look = Look { yaw: 180.0, pitch: 10.0 };
    const EAST: Look = Look { yaw: -90.0, pitch: 10.0 };
    const DOWN: Look = Look { yaw: 180.0, pitch: 80.0 };

    fn at(block: &str, face: Direction, look: Look, sneaking: bool) -> Vec<(&'static str, &'static str)> {
        placed(block, face, look, sneaking, 0.0, |_| false)
    }

    #[test]
    fn the_look_gives_its_directions() {
        assert_eq!(NORTH.horizontal(), Direction::North);
        assert_eq!(EAST.horizontal(), Direction::East);
        assert_eq!((NORTH.nearest(), EAST.nearest()), (Direction::North, Direction::East));
        assert_eq!(DOWN.nearest(), Direction::Down);
        assert_eq!((DOWN.on(2), DOWN.on(1)), (Direction::North, Direction::Down));
        for direction in Direction::ALL {
            assert_eq!(Look::towards(direction).nearest(), direction);
        }
    }

    #[test]
    fn blocks_that_hang_on_a_face_turn_to_it() {
        assert_eq!(at("powergrid:wire_connector", Direction::Up, NORTH, false), [("facing", "down")]);
        assert_eq!(at("powergrid:wire_connector", Direction::East, NORTH, false), [("facing", "west")]);
        let fuse = |face, look| at("powergrid:fuse_holder", face, look, false);
        assert_eq!(fuse(Direction::Up, NORTH), [("facing", "down"), ("axis_along_first", "true")]);
        assert_eq!(fuse(Direction::Up, EAST), [("facing", "down"), ("axis_along_first", "false")]);
        let resistor = at("powergrid:power_resistor", Direction::Up, NORTH, false);
        assert_eq!(resistor, [("facing", "down"), ("axis_along_first", "false")]);
        assert_eq!(
            at("powergrid:lv_switch", Direction::Up, NORTH, false),
            [("facing", "down"), ("rotation", "1")]
        );
        assert_eq!(
            at("powergrid:lv_switch", Direction::South, NORTH, true),
            [("facing", "north"), ("rotation", "3")]
        );
    }

    #[test]
    fn sneaking_turns_a_block_round() {
        assert_eq!(at("powergrid:current_gauge", Direction::Up, EAST, false), [("facing", "east")]);
        assert_eq!(at("powergrid:current_gauge", Direction::Up, EAST, true), [("facing", "west")]);
        assert_eq!(at("powergrid:power_gauge", Direction::Up, EAST, false), [("facing", "west")]);
        assert_eq!(at("powergrid:electric_motor", Direction::Up, DOWN, false), [("facing", "up")]);
        assert_eq!(at("powergrid:electric_motor", Direction::Up, DOWN, true), [("facing", "down")]);
        assert_eq!(at("powergrid:generator_clutch", Direction::Up, DOWN, false), [("facing", "down")]);
    }

    #[test]
    fn rotor_parts_line_up_with_the_only_neighbour() {
        let rotor = "powergrid:generator_induction_rotor";
        let beside = |axes: &'static [usize]| move |axis| axes.contains(&axis);
        let part = |block, axes| placed(block, Direction::Up, NORTH, false, 0.0, beside(axes));
        assert_eq!(part(rotor, &[]), [("axis", "z")]);
        assert_eq!(part(rotor, &[0]), [("axis", "x")]);
        assert_eq!(part(rotor, &[0, 1]), [("axis", "z")]);
        let commutator = "powergrid:generator_commutator";
        assert_eq!(part(commutator, &[1]), [("facing", "north")]);
        assert_eq!(part(commutator, &[2]), [("facing", "north")]);
        let along = placed(commutator, Direction::Up, Look { yaw: -100.0, pitch: 0.0 }, false, 0.0, |a| a == 2);
        assert_eq!(along, [("facing", "north")]);
    }

    /// Every block with a direction is turned, and only by properties and values it declares.
    #[test]
    fn every_directional_block_is_placed_by_its_own_properties() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/data/powergrid/sunrise/block");
        let skipped = ["winding", "transformer_small", "transformer_medium", "nether_transformer"];
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let id = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let json: Value =
                mod_api::serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            let property = |name: &str| json["state_properties"].get(name).cloned();
            let full = format!("powergrid:{id}");
            let turned = BLOCKS.contains(&full.as_str());
            let directional = property("facing").or(property("axis")).is_some();
            assert_eq!(turned, directional && !skipped.contains(&id.as_str()), "{id}");
            if !turned {
                continue;
            }
            for look in [NORTH, EAST, DOWN] {
                for face in Direction::ALL {
                    for sneaking in [false, true] {
                        let set = at(&full, face, look, sneaking);
                        assert!(!set.is_empty(), "{id}");
                        for (name, value) in set {
                            let declared = property(name).unwrap_or_else(|| panic!("{id}: {name}"));
                            let known = declared["type"] == "boolean"
                                || declared["values"]
                                    .as_array()
                                    .is_some_and(|v| v.iter().any(|v| v == value))
                                || declared["type"] == "integer";
                            assert!(known, "{id}: {name}={value}");
                        }
                    }
                }
            }
        }
    }
}
