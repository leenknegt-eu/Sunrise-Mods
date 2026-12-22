//! Pure Rust rules for Create: Dragons Plus (no game types, unit-tested directly).

pub const CDP_RECIPE_TYPES: [&str; 4] = [
    "create_dragons_plus:ending",
    "create_dragons_plus:freezing",
    "create_dragons_plus:sanding",
    "create_dragons_plus:coloring",
];

/// Next level when filling a Dragon Breath Cauldron (`"1".."4"`).
pub fn cauldron_fill_step(current: &str) -> Option<&'static str> {
    match current {
        "1" => Some("2"),
        "2" => Some("3"),
        "3" => Some("4"),
        _ => None,
    }
}

/// Next state when draining 1 bottle from a Dragon Breath Cauldron.
///
/// Returns `Some(Some(level))` for levels `4 -> 3 -> 2 -> 1`, `Some(None)` when draining level `1`
/// empties the cauldron back into `minecraft:cauldron`, or `None` if `current` is invalid.
pub fn cauldron_drain_step(current: &str) -> Option<Option<&'static str>> {
    match current {
        "4" => Some(Some("3")),
        "3" => Some(Some("2")),
        "2" => Some(Some("1")),
        "1" => Some(None),
        _ => None,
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

/// Block offset in the direction `facing` points (toward the attached block for `fluid_hatch`).
pub fn facing_offset(facing: &str) -> Option<[i32; 3]> {
    match facing {
        "north" => Some([0, 0, -1]),
        "south" => Some([0, 0, 1]),
        "east" => Some([1, 0, 0]),
        "west" => Some([-1, 0, 0]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_dragon_breath_cauldron_levels_including_emptying_from_level_1() {
        assert_eq!(cauldron_fill_step("1"), Some("2"));
        assert_eq!(cauldron_fill_step("3"), Some("4"));
        assert_eq!(cauldron_fill_step("4"), None);
        assert_eq!(cauldron_drain_step("4"), Some(Some("3")));
        assert_eq!(cauldron_drain_step("2"), Some(Some("1")));
        assert_eq!(cauldron_drain_step("1"), Some(None));
        assert_eq!(cauldron_drain_step("0"), None);
    }

    #[test]
    fn resolves_fluid_hatch_facing_offsets_and_rotation() {
        assert_eq!(facing_offset("north"), Some([0, 0, -1]));
        assert_eq!(facing_offset("south"), Some([0, 0, 1]));
        assert_eq!(facing_offset("east"), Some([1, 0, 0]));
        assert_eq!(facing_offset("west"), Some([-1, 0, 0]));
        assert_eq!(rotate_horizontal("north"), "east");
        assert_eq!(rotate_horizontal("west"), "north");
    }
}
