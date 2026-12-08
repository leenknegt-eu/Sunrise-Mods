//! Pure Rust rules for Create: Dreams & Desires (no game types, unit-tested directly).

use mod_api::Direction;

pub const DNDESIRES_RECIPE_TYPES: [&str; 5] = [
    "dndesires:dragon_breathing",
    "dndesires:freezing",
    "dndesires:hydraulic_compacting",
    "dndesires:sanding",
    "dndesires:seething",
];

pub const ASPHALT_BLOCKS: [&str; 17] = [
    "dndesires:asphalt",
    "dndesires:black_asphalt",
    "dndesires:blue_asphalt",
    "dndesires:brown_asphalt",
    "dndesires:cyan_asphalt",
    "dndesires:gray_asphalt",
    "dndesires:green_asphalt",
    "dndesires:light_blue_asphalt",
    "dndesires:light_gray_asphalt",
    "dndesires:lime_asphalt",
    "dndesires:magenta_asphalt",
    "dndesires:orange_asphalt",
    "dndesires:pink_asphalt",
    "dndesires:purple_asphalt",
    "dndesires:red_asphalt",
    "dndesires:white_asphalt",
    "dndesires:yellow_asphalt",
];

pub const SPEED_RATIOS: [f32; 6] = [0.5, 1.0, 1.5, 2.0, -1.0, -2.0];

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

/// Map a `Direction` (clicked face) to its `omni_gearbox` shaft property name.
pub fn omni_shaft_property(face: Direction) -> &'static str {
    match face {
        Direction::Down => "bottom_shaft",
        Direction::Up => "top_shaft",
        Direction::North => "north_shaft",
        Direction::South => "south_shaft",
        Direction::West => "west_shaft",
        Direction::East => "east_shaft",
    }
}

/// `DirectionalAxisKineticBlock.getRotationAxis` for `multimeter`:
/// returns `"x"`, `"y"`, or `"z"` from `facing` and `axis_along_first`.
pub fn multimeter_axis(facing: &str, axis_along_first: bool) -> &'static str {
    match (facing, axis_along_first) {
        ("east" | "west", true) => "y",
        ("east" | "west", false) => "z",
        ("up" | "down", true) => "x",
        ("up" | "down", false) => "z",
        (_, true) => "x",
        (_, false) => "y",
    }
}

/// Whether a heat block ID + optional `blaze` state property satisfies `required` (`none`/`heated`/`superheated`).
pub fn heat_satisfies(block_id: &str, blaze_prop: Option<&str>, required: &str) -> bool {
    let level = match block_id {
        "create:blaze_burner" => match blaze_prop {
            None | Some("none") => 0,
            Some("seething") => 2,
            Some(_) => 1, // smouldering / fading / kindled
        },
        "minecraft:fire"
        | "minecraft:soul_fire"
        | "minecraft:campfire"
        | "minecraft:soul_campfire"
        | "minecraft:lava"
        | "minecraft:magma_block"
        | "createdieselgenerators:burner"
        | "createaddition:liquid_blaze_burner"
        | "create_new_age:heater" => 1,
        _ => 0,
    };
    match required {
        "superheated" => level >= 2,
        "heated" => level >= 1,
        _ => true,
    }
}

/// Position where `stirling_engine` attaches to its heat source given `face` (`floor`/`ceiling`/`wall`)
/// and horizontal `facing`.
pub fn stirling_heat_pos(pos: [i32; 3], face: &str, facing: &str) -> [i32; 3] {
    match face {
        "floor" => [pos[0], pos[1] - 1, pos[2]],
        "ceiling" => [pos[0], pos[1] + 1, pos[2]],
        _ => match facing {
            "north" => [pos[0], pos[1], pos[2] + 1],
            "south" => [pos[0], pos[1], pos[2] - 1],
            "west" => [pos[0] + 1, pos[1], pos[2]],
            _ => [pos[0] - 1, pos[1], pos[2]],
        },
    }
}

/// Next ratio in `SPEED_RATIOS` for `omni_speed_controller`.
pub fn next_speed_ratio(current: f32, reverse: bool) -> f32 {
    let idx = SPEED_RATIOS
        .iter()
        .position(|&r| (r - current).abs() < 0.01)
        .unwrap_or(1);
    let next = if reverse {
        (idx + SPEED_RATIOS.len() - 1) % SPEED_RATIOS.len()
    } else {
        (idx + 1) % SPEED_RATIOS.len()
    };
    SPEED_RATIOS[next]
}

/// Hopper facing from the clicked block face (never `"up"`).
pub fn smart_hopper_facing(clicked_face: Direction) -> &'static str {
    match clicked_face {
        Direction::North => "south",
        Direction::South => "north",
        Direction::West => "east",
        Direction::East => "west",
        Direction::Up | Direction::Down => "down",
    }
}

/// SplitMix64 hash for chance outputs.
pub fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_all_five_recipe_types_and_rotates() {
        assert_eq!(DNDESIRES_RECIPE_TYPES.len(), 5);
        assert_eq!(rotate_horizontal("west"), "north");
        assert_eq!(cycle_axis("x"), "z");
    }

    #[test]
    fn multimeter_and_omni_shaft_mappings_work() {
        assert_eq!(multimeter_axis("up", true), "x");
        assert_eq!(multimeter_axis("up", false), "z");
        assert_eq!(multimeter_axis("down", true), "x");
        assert_eq!(multimeter_axis("north", true), "x");
        assert_eq!(multimeter_axis("north", false), "y");
        assert_eq!(multimeter_axis("east", true), "y");
        assert_eq!(multimeter_axis("east", false), "z");
        assert_eq!(omni_shaft_property(Direction::Down), "bottom_shaft");
        assert_eq!(omni_shaft_property(Direction::Up), "top_shaft");
        assert_eq!(smart_hopper_facing(Direction::Up), "down");
        assert_eq!(smart_hopper_facing(Direction::North), "south");
    }

    #[test]
    fn stirling_rejects_unlit_blaze_burner_and_respects_face() {
        assert!(!heat_satisfies("create:blaze_burner", Some("none"), "heated"));
        assert!(!heat_satisfies("create:blaze_burner", None, "heated"));
        assert!(heat_satisfies("create:blaze_burner", Some("kindled"), "heated"));
        assert!(!heat_satisfies("create:blaze_burner", Some("kindled"), "superheated"));
        assert!(heat_satisfies("create:blaze_burner", Some("seething"), "superheated"));
        assert!(heat_satisfies("minecraft:lava", None, "heated"));

        assert_eq!(stirling_heat_pos([0, 64, 0], "floor", "north"), [0, 63, 0]);
        assert_eq!(stirling_heat_pos([0, 64, 0], "ceiling", "north"), [0, 65, 0]);
        assert_eq!(stirling_heat_pos([0, 64, 0], "wall", "north"), [0, 64, 1]);
    }
}
