//! Pure Rust rules for Create Encased (no game side-effects, unit-tested directly).

use mod_api::{Compound, Direction, Tag};

pub const CASINGS: [&str; 10] = [
    "andesite",
    "brass",
    "copper",
    "railway",
    "industrial_iron",
    "weathered_iron",
    "refined_radiance",
    "shadow_steel",
    "zinc",
    "creative",
];

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

/// Maps `createcasing:vertical_<mat>_gearbox` item ID to `createcasing:<mat>_gearbox` block ID.
pub fn vertical_gearbox_target(item_id: &str) -> Option<String> {
    let rest = item_id.strip_prefix("createcasing:vertical_")?;
    if !rest.ends_with("_gearbox") {
        return None;
    }
    Some(format!("createcasing:{rest}"))
}

/// Horizontal facing direction from player yaw (`Direction.fromYRot`).
pub fn horizontal_facing(yaw: f32) -> Direction {
    [
        Direction::South,
        Direction::West,
        Direction::North,
        Direction::East,
    ][((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
}

/// `VerticalGearboxItem`: across the single horizontal axis of adjacent incoming shafts, else the
/// axis perpendicular to the player's horizontal facing.
pub fn vertical_gearbox_axis(shaft_faces: &[Direction], player_facing: Direction) -> &'static str {
    let mut preferred: Option<&'static str> = None;
    for &side in shaft_faces {
        let axis = match side {
            Direction::East | Direction::West => "x",
            Direction::North | Direction::South => "z",
            Direction::Up | Direction::Down => continue,
        };
        match preferred {
            Some(a) if a != axis => {
                preferred = None;
                break;
            }
            _ => preferred = Some(axis),
        }
    }
    match preferred {
        None => match player_facing {
            Direction::North | Direction::South => "x",
            _ => "z",
        },
        Some("x") => "z",
        Some(_) => "x",
    }
}

/// `ChainDriveBlock.getConnectionAxis`: the first of the other two axes (`y` for `x`, `x`
/// otherwise) when `along_first` is true, or the second (`y` for `z`, `z` otherwise).
pub fn connection_axis(axis: &str, along_first: bool) -> &'static str {
    match (along_first, axis) {
        (true, "x") => "y",
        (true, _) => "x",
        (false, "z") => "y",
        (false, _) => "z",
    }
}

/// Returns `[down, up, north, south, west, east]` shaft connection flags for a chain drive:
/// `ChainDriveBlock.hasShaftTowards` is `face.getAxis() == AXIS`, both ends of its own axis.
/// The chain's sides are no shaft ends; they connect through the part's chain.
pub fn chain_drive_faces(axis: &str) -> [bool; 6] {
    let mut shafts = [false; 6];
    match axis {
        "x" => {
            shafts[Direction::West as usize] = true;
            shafts[Direction::East as usize] = true;
        }
        "z" => {
            shafts[Direction::North as usize] = true;
            shafts[Direction::South as usize] = true;
        }
        _ => {
            shafts[Direction::Down as usize] = true;
            shafts[Direction::Up as usize] = true;
        }
    }
    shafts
}

/// `ChainDriveBlock.areBlocksConnected`: whether the chain goes on toward the positive
/// (`START`, `MIDDLE`) and the negative (`MIDDLE`, `END`) side of its connection axis.
pub fn chain_sides(part: &str) -> (bool, bool) {
    (
        matches!(part, "start" | "middle"),
        matches!(part, "end" | "middle"),
    )
}

/// `ChainGearshiftBlockEntity.getModifierForSignal`: 1 without a signal, else `1 + (signal + 1) / 16`.
pub fn chain_gearshift_modifier(signal: i32) -> f32 {
    if signal <= 0 {
        1.0
    } else {
        1.0 + (signal.clamp(1, 15) + 1) as f32 / 16.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainDriveState {
    pub axis: &'static str,
    pub part: &'static str,
    pub along_first: bool,
}

fn dir_axis(d: Direction) -> &'static str {
    match d {
        Direction::East | Direction::West => "x",
        Direction::Up | Direction::Down => "y",
        Direction::North | Direction::South => "z",
    }
}

fn dir_positive(d: Direction) -> bool {
    matches!(d, Direction::Up | Direction::South | Direction::East)
}

impl ChainDriveState {
    pub fn parse(axis: &str, part: &str, along_first: bool) -> Option<Self> {
        let axis = match axis {
            "x" => "x",
            "y" => "y",
            "z" => "z",
            _ => return None,
        };
        let part = match part {
            "none" => "none",
            "start" => "start",
            "middle" => "middle",
            "end" => "end",
            _ => return None,
        };
        Some(Self {
            axis,
            part,
            along_first,
        })
    }

    pub fn connection_axis(self) -> &'static str {
        connection_axis(self.axis, self.along_first)
    }

    pub fn update_shape(self, face: Direction, neighbour: Option<Self>) -> Self {
        let mut part = self.part;
        let mut along_first = self.along_first;
        let face_axis = dir_axis(face);
        let facing_along_first = if self.axis == "x" {
            face_axis == "y"
        } else {
            face_axis == "x"
        };
        let positive = dir_positive(face);
        if self.axis == face_axis {
            return self;
        }
        let Some(other) = neighbour else {
            if facing_along_first != along_first || part == "none" {
                return self;
            }
            if part == "middle" {
                let part = if positive { "end" } else { "start" };
                return Self { part, ..self };
            }
            if (part == "start") == positive {
                return Self {
                    part: "none",
                    ..self
                };
            }
            return self;
        };
        if other.axis == face_axis {
            return self;
        }
        if other.part != "none" && other.connection_axis() != face_axis {
            return self;
        }
        if part == "none" {
            part = if positive { "start" } else { "end" };
            along_first = facing_along_first;
        } else if self.connection_axis() != face_axis {
            return self;
        }
        if (part == "start") != positive {
            part = "middle";
        }
        Self {
            part,
            along_first,
            ..self
        }
    }

    pub fn shaped(self, neighbour: impl Fn(Direction) -> Option<Self>) -> Self {
        let start = Self {
            axis: self.axis,
            part: "none",
            along_first: true,
        };
        [
            Direction::Down,
            Direction::Up,
            Direction::North,
            Direction::South,
            Direction::West,
            Direction::East,
        ]
        .into_iter()
        .filter(|&d| dir_axis(d) != start.axis)
        .fold(start, |s, d| s.update_shape(d, neighbour(d)))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncasedCogWrenchAction {
    ToggleTopShaft,
    ToggleBottomShaft,
    CycleAxis,
}

/// Wrenching an end face of an encased cogwheel toggles `top_shaft` / `bottom_shaft`;
/// wrenching any side face cycles `axis`.
pub fn encased_cog_wrench_action(axis: &str, clicked_face: Direction) -> EncasedCogWrenchAction {
    match (axis, clicked_face) {
        ("x", Direction::East) | ("y", Direction::Up) | ("z", Direction::South) => {
            EncasedCogWrenchAction::ToggleTopShaft
        }
        ("x", Direction::West) | ("y", Direction::Down) | ("z", Direction::North) => {
            EncasedCogWrenchAction::ToggleBottomShaft
        }
        _ => EncasedCogWrenchAction::CycleAxis,
    }
}

pub fn configurable_gearbox_face_prop(face: Direction) -> &'static str {
    match face {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// Signed RPM for a `*_valve_handle` while spinning (`spin_ticks > 0`).
pub fn valve_rpm(spin_ticks: i32, spin_dir: i32, facing: Direction) -> f32 {
    if spin_ticks <= 0 {
        return 0.0;
    }
    let dir_sign = if spin_dir < 0 { -1.0 } else { 1.0 };
    let face_sign = if dir_positive(facing) { 1.0 } else { -1.0 };
    16.0 * dir_sign * face_sign
}

pub fn casing_from_item(item_id: &str) -> Option<&'static str> {
    match item_id {
        "create:andesite_casing" => Some("andesite"),
        "create:brass_casing" => Some("brass"),
        "create:copper_casing" => Some("copper"),
        "create:railway_casing" => Some("railway"),
        "create:industrial_iron_block" => Some("industrial_iron"),
        "create:weathered_iron_block" => Some("weathered_iron"),
        "create:refined_radiance_casing" => Some("refined_radiance"),
        "create:shadow_steel_casing" => Some("shadow_steel"),
        "createcasing:creative_casing" => Some("creative"),
        "createcasing:zinc_casing" => Some("zinc"),
        _ => None,
    }
}

/// Whether `item` is a bucket of a fluid, not of a mob, milk or powder snow: those hold no fluid
/// a tank could store, and emptying one into a tank would delete it.
pub fn is_fluid_bucket(item: &str) -> bool {
    item.ends_with("_bucket")
        && !matches!(
            item,
            "minecraft:bucket"
                | "minecraft:milk_bucket"
                | "minecraft:powder_snow_bucket"
                | "minecraft:cod_bucket"
                | "minecraft:salmon_bucket"
                | "minecraft:pufferfish_bucket"
                | "minecraft:tropical_fish_bucket"
                | "minecraft:axolotl_bucket"
                | "minecraft:tadpole_bucket"
        )
}

/// Computes the target encased block ID when right-clicking `block_id` with `casing_item_id`.
pub fn encasing_target(
    block_id: &str,
    casing_item_id: &str,
    exists: impl Fn(&str) -> bool,
) -> Option<String> {
    let casing = casing_from_item(casing_item_id)?;
    let candidate = match block_id {
        "create:shaft" | "create:cogwheel" | "create:large_cogwheel" => {
            if matches!(casing, "andesite" | "brass") {
                // Handled by Create itself.
                return None;
            }
            let inner = block_id.strip_prefix("create:")?;
            format!("createcasing:{casing}_encased_{inner}")
        }
        "create:fluid_pipe" => {
            if casing == "copper" {
                // Handled by Create itself (`create:encased_fluid_pipe`).
                return None;
            }
            format!("createcasing:{casing}_encased_fluid_pipe")
        }
        _ => {
            let inner = block_id.strip_prefix("createcasing:")?;
            if inner.contains("_encased_") {
                return None;
            }
            if !(inner.ends_with("_shaft")
                || inner.ends_with("_cogwheel")
                || inner.ends_with("_large_cogwheel")
                || inner.ends_with("_fluid_pipe"))
            {
                return None;
            }
            format!("createcasing:{casing}_encased_{inner}")
        }
    };
    exists(&candidate).then_some(candidate)
}

fn split_casing_block(block_id: &str) -> Option<(&'static str, String)> {
    // 1. Canonical Create blocks that have Create Encased variants.
    match block_id {
        "create:andesite_encased_shaft" => return Some(("andesite", "_encased_shaft".into())),
        "create:brass_encased_shaft" => return Some(("brass", "_encased_shaft".into())),
        "create:andesite_encased_cogwheel" => {
            return Some(("andesite", "_encased_cogwheel".into()));
        }
        "create:brass_encased_cogwheel" => return Some(("brass", "_encased_cogwheel".into())),
        "create:andesite_encased_large_cogwheel" => {
            return Some(("andesite", "_encased_large_cogwheel".into()));
        }
        "create:brass_encased_large_cogwheel" => {
            return Some(("brass", "_encased_large_cogwheel".into()));
        }
        "create:encased_fluid_pipe" => return Some(("copper", "_encased_fluid_pipe".into())),
        "create:gearbox" => return Some(("andesite", "_gearbox".into())),
        "create:clutch" => return Some(("andesite", "_clutch".into())),
        "create:gearshift" => return Some(("andesite", "_gearshift".into())),
        "create:encased_chain_drive" => return Some(("andesite", "_encased_chain_drive".into())),
        "create:adjustable_chain_gearshift" => {
            return Some(("andesite", "_adjustable_chain_gearshift".into()));
        }
        "create:depot" => return Some(("andesite", "_depot".into())),
        "create:mechanical_press" => return Some(("andesite", "_press".into())),
        "create:mechanical_mixer" => return Some(("andesite", "_mixer".into())),
        "create:deployer" => return Some(("andesite", "_deployer".into())),
        "create:encased_fan" => return Some(("andesite", "_encased_fan".into())),
        "create:mechanical_drill" => return Some(("andesite", "_mechanical_drill".into())),
        "create:mechanical_saw" => return Some(("andesite", "_mechanical_saw".into())),
        "create:mechanical_harvester" => return Some(("andesite", "_mechanical_harvester".into())),
        "create:mechanical_plough" => return Some(("andesite", "_mechanical_plough".into())),
        "create:mechanical_roller" => return Some(("andesite", "_mechanical_roller".into())),
        "create:chain_conveyor" => return Some(("andesite", "_chain_conveyor".into())),
        "create:portable_storage_interface" => {
            return Some(("andesite", "_portable_storage_interface".into()));
        }
        "create:fluid_tank" => return Some(("copper", "_fluid_tank".into())),
        "create:fluid_valve" => return Some(("copper", "_fluid_valve".into())),
        "create:hose_pulley" => return Some(("copper", "_hose_pulley".into())),
        "create:item_drain" => return Some(("copper", "_item_drain".into())),
        "create:mechanical_pump" => return Some(("copper", "_mechanical_pump".into())),
        "create:portable_fluid_interface" => {
            return Some(("copper", "_portable_fluid_interface".into()));
        }
        "create:smart_fluid_pipe" => return Some(("brass", "_smart_fluid_pipe".into())),
        "create:spout" => return Some(("copper", "_spout".into())),
        "create:steam_engine" => return Some(("copper", "_steam_engine".into())),
        "create:steam_whistle" => return Some(("copper", "_steam_whistle".into())),
        "create:copper_valve_handle" => return Some(("copper", "_valve_handle".into())),
        _ => {}
    }
    let inner = block_id.strip_prefix("createcasing:")?;
    for casing in CASINGS {
        if let Some(tail) = inner.strip_prefix(casing)
            && tail.starts_with('_')
            && !matches!(
                tail,
                "_shaft" | "_cogwheel" | "_large_cogwheel" | "_fluid_pipe" | "_glass_fluid_pipe" | "_casing"
            )
        {
            return Some((casing, tail.to_owned()));
        }
    }
    None
}

fn join_casing_block(casing: &str, tail: &str) -> String {
    match (casing, tail) {
        ("andesite", "_encased_shaft") => "create:andesite_encased_shaft".into(),
        ("brass", "_encased_shaft") => "create:brass_encased_shaft".into(),
        ("andesite", "_encased_cogwheel") => "create:andesite_encased_cogwheel".into(),
        ("brass", "_encased_cogwheel") => "create:brass_encased_cogwheel".into(),
        ("andesite", "_encased_large_cogwheel") => "create:andesite_encased_large_cogwheel".into(),
        ("brass", "_encased_large_cogwheel") => "create:brass_encased_large_cogwheel".into(),
        ("copper", "_encased_fluid_pipe") => "create:encased_fluid_pipe".into(),
        ("andesite", "_gearbox") => "create:gearbox".into(),
        ("andesite", "_clutch") => "create:clutch".into(),
        ("andesite", "_gearshift") => "create:gearshift".into(),
        ("andesite", "_encased_chain_drive") => "create:encased_chain_drive".into(),
        ("andesite", "_adjustable_chain_gearshift") => "create:adjustable_chain_gearshift".into(),
        ("andesite", "_depot") => "create:depot".into(),
        ("andesite", "_press") => "create:mechanical_press".into(),
        ("andesite", "_mixer") => "create:mechanical_mixer".into(),
        ("andesite", "_deployer") => "create:deployer".into(),
        ("andesite", "_encased_fan") => "create:encased_fan".into(),
        ("andesite", "_mechanical_drill") => "create:mechanical_drill".into(),
        ("andesite", "_mechanical_saw") => "create:mechanical_saw".into(),
        ("andesite", "_mechanical_harvester") => "create:mechanical_harvester".into(),
        ("andesite", "_mechanical_plough") => "create:mechanical_plough".into(),
        ("andesite", "_mechanical_roller") => "create:mechanical_roller".into(),
        ("andesite", "_chain_conveyor") => "create:chain_conveyor".into(),
        ("andesite", "_portable_storage_interface") => {
            "create:portable_storage_interface".into()
        }
        ("copper", "_fluid_tank") => "create:fluid_tank".into(),
        ("copper", "_fluid_valve") => "create:fluid_valve".into(),
        ("copper", "_hose_pulley") => "create:hose_pulley".into(),
        ("copper", "_item_drain") => "create:item_drain".into(),
        ("copper", "_mechanical_pump") => "create:mechanical_pump".into(),
        ("copper", "_portable_fluid_interface") => "create:portable_fluid_interface".into(),
        ("brass", "_smart_fluid_pipe") => "create:smart_fluid_pipe".into(),
        ("copper", "_spout") => "create:spout".into(),
        ("copper", "_steam_engine") => "create:steam_engine".into(),
        ("copper", "_steam_whistle") => "create:steam_whistle".into(),
        ("copper", "_valve_handle") => "create:copper_valve_handle".into(),
        _ => format!("createcasing:{casing}{tail}"),
    }
}

/// Cycles to the next casing variant of `block_id` that exists according to `exists`.
pub fn recaser_next_block(block_id: &str, exists: impl Fn(&str) -> bool) -> Option<String> {
    let (current, tail) = split_casing_block(block_id)?;
    let idx = CASINGS.iter().position(|&c| c == current)?;
    for offset in 1..CASINGS.len() {
        let next_casing = CASINGS[(idx + offset) % CASINGS.len()];
        let candidate = join_casing_block(next_casing, &tail);
        if candidate != block_id && exists(&candidate) {
            return Some(candidate);
        }
    }
    None
}

pub fn read_first_tank(nbt: &Compound) -> (Option<String>, u32) {
    let Some(Tag::List(list)) = nbt.get(&"fluids".into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(first)) = list.first() else {
        return (None, 0);
    };
    let amount = match first.get(&"Amount".into()) {
        Some(Tag::Int(a)) if *a > 0 => *a as u32,
        _ => 0,
    };
    let fluid = (amount > 0)
        .then(|| match first.get(&"Fluid".into()) {
            Some(Tag::String(s)) => {
                let id = s.to_string_lossy();
                (id != "minecraft:empty").then_some(id)
            }
            _ => None,
        })
        .flatten();
    (fluid, amount)
}

pub fn write_first_tank(fluid_id: Option<&str>, amount_mb: u32) -> Compound {
    let mut t = Compound::new();
    t.insert(
        "Fluid".into(),
        Tag::String(fluid_id.unwrap_or("minecraft:empty").into()),
    );
    t.insert("Amount".into(), Tag::Int(amount_mb as i32));
    Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(t)]))])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn tanks_take_fluid_buckets_only() {
        assert!(is_fluid_bucket("minecraft:water_bucket"));
        assert!(is_fluid_bucket("create:honey_bucket"));
        assert!(!is_fluid_bucket("minecraft:bucket"));
        assert!(!is_fluid_bucket("minecraft:milk_bucket"));
        assert!(!is_fluid_bucket("minecraft:pufferfish_bucket"));
    }

    fn manifest_blocks() -> HashSet<String> {
        let dir = format!(
            "{}/data/createcasing/sunrise/block",
            env!("CARGO_MANIFEST_DIR")
        );
        std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                let name = e.ok()?.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".json")
                    .map(|s| format!("createcasing:{s}"))
            })
            .collect()
    }

    #[test]
    fn vertical_gearbox_maps_and_picks_perpendicular_axis() {
        assert_eq!(
            vertical_gearbox_target("createcasing:vertical_brass_gearbox").as_deref(),
            Some("createcasing:brass_gearbox")
        );
        assert_eq!(vertical_gearbox_target("createcasing:recaser"), None);
        assert_eq!(
            vertical_gearbox_axis(&[Direction::West], Direction::North),
            "z"
        );
        assert_eq!(
            vertical_gearbox_axis(&[Direction::West, Direction::North], Direction::North),
            "x"
        );
        assert_eq!(vertical_gearbox_axis(&[], Direction::East), "z");
    }

    #[test]
    fn chain_drive_connection_axis_and_gearshift_modifier() {
        assert_eq!(connection_axis("x", true), "y");
        assert_eq!(connection_axis("x", false), "z");
        assert_eq!(connection_axis("y", true), "x");
        assert_eq!(connection_axis("y", false), "z");
        assert_eq!(connection_axis("z", true), "x");
        assert_eq!(connection_axis("z", false), "y");

        // `hasShaftTowards`: shaft ends at both ends of the drive's own axis only.
        for (axis, ends) in [
            ("x", [Direction::West, Direction::East]),
            ("y", [Direction::Down, Direction::Up]),
            ("z", [Direction::North, Direction::South]),
        ] {
            let faces = chain_drive_faces(axis);
            for face in [
                Direction::Down,
                Direction::Up,
                Direction::North,
                Direction::South,
                Direction::West,
                Direction::East,
            ] {
                assert_eq!(
                    faces[face as usize],
                    ends.contains(&face),
                    "{axis} on {face:?}"
                );
            }
        }

        // `areBlocksConnected`: START reaches the positive side, END the negative, MIDDLE both.
        assert_eq!(chain_sides("none"), (false, false));
        assert_eq!(chain_sides("start"), (true, false));
        assert_eq!(chain_sides("middle"), (true, true));
        assert_eq!(chain_sides("end"), (false, true));

        assert_eq!(chain_gearshift_modifier(0), 1.0);
        assert_eq!(chain_gearshift_modifier(7), 1.5);
        assert_eq!(chain_gearshift_modifier(15), 2.0);
    }

    #[test]
    fn chain_drives_form_and_break_chains() {
        let lone = ChainDriveState {
            axis: "x",
            part: "none",
            along_first: false,
        };
        let a = lone.shaped(|_| None);
        assert_eq!(a.part, "none");
        let b = lone.shaped(|d| (d == Direction::North).then_some(a));
        assert_eq!(b.part, "end");
        assert!(!b.along_first);
        let a2 = a.update_shape(Direction::South, Some(b));
        assert_eq!(a2.part, "start");
        assert!(!a2.along_first);
    }

    #[test]
    fn encased_cog_wrenches_end_shafts_or_rotates_axis() {
        assert_eq!(
            encased_cog_wrench_action("y", Direction::Up),
            EncasedCogWrenchAction::ToggleTopShaft
        );
        assert_eq!(
            encased_cog_wrench_action("y", Direction::Down),
            EncasedCogWrenchAction::ToggleBottomShaft
        );
        assert_eq!(
            encased_cog_wrench_action("y", Direction::North),
            EncasedCogWrenchAction::CycleAxis
        );
        assert_eq!(
            encased_cog_wrench_action("z", Direction::South),
            EncasedCogWrenchAction::ToggleTopShaft
        );
        assert_eq!(
            encased_cog_wrench_action("z", Direction::North),
            EncasedCogWrenchAction::ToggleBottomShaft
        );
    }

    #[test]
    fn valve_handle_generates_16_rpm_while_spinning() {
        assert_eq!(valve_rpm(0, 1, Direction::Up), 0.0);
        assert_eq!(valve_rpm(40, 1, Direction::Up), 16.0);
        assert_eq!(valve_rpm(40, -1, Direction::Up), -16.0);
        assert_eq!(valve_rpm(40, 1, Direction::Down), -16.0);
    }

    #[test]
    fn encasing_and_recaser_resolve_existing_blocks() {
        let blocks = manifest_blocks();
        let exists = |id: &str| blocks.contains(id) || id.starts_with("create:");

        assert_eq!(
            encasing_target("create:shaft", "createcasing:zinc_casing", exists).as_deref(),
            Some("createcasing:zinc_encased_shaft")
        );
        assert_eq!(
            encasing_target("createcasing:oak_shaft", "create:brass_casing", exists).as_deref(),
            Some("createcasing:brass_encased_oak_shaft")
        );
        assert_eq!(
            encasing_target("create:shaft", "create:andesite_casing", exists),
            None
        );

        assert_eq!(
            recaser_next_block("create:andesite_encased_shaft", exists).as_deref(),
            Some("create:brass_encased_shaft")
        );
        assert_eq!(
            recaser_next_block("create:brass_encased_shaft", exists).as_deref(),
            Some("createcasing:copper_encased_shaft")
        );
        assert_eq!(
            recaser_next_block("createcasing:brass_gearbox", exists).as_deref(),
            Some("createcasing:copper_gearbox")
        );
        assert_eq!(
            recaser_next_block("create:gearbox", exists).as_deref(),
            Some("createcasing:brass_gearbox")
        );
    }

    #[test]
    fn all_vertical_gearboxes_map_to_existing_blocks() {
        let blocks = manifest_blocks();
        let item_dir = format!(
            "{}/data/createcasing/sunrise/item",
            env!("CARGO_MANIFEST_DIR")
        );
        let mut count = 0;
        for entry in std::fs::read_dir(item_dir).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            if let Some(stem) = name.strip_suffix(".json")
                && stem.starts_with("vertical_")
                && stem.ends_with("_gearbox")
            {
                let item_id = format!("createcasing:{stem}");
                let target = vertical_gearbox_target(&item_id).unwrap();
                assert!(blocks.contains(&target), "missing target block {target}");
                count += 1;
            }
        }
        assert_eq!(count, 9);
    }
}
