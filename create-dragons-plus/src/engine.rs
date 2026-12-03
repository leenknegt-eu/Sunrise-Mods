//! Pure Rust rules for Create: Dragons Plus (no game types, unit-tested directly).

pub const CDP_RECIPE_TYPES: [&str; 2] = [
    "create_dragons_plus:ending",
    "create_dragons_plus:freezing",
];

/// Next cauldron level (`1..=4`) when filling/draining a Dragon Breath Cauldron.
pub fn cauldron_step(current: &str, fill: bool) -> Option<&'static str> {
    match (current, fill) {
        ("1", true) => Some("2"),
        ("2", true) => Some("3"),
        ("3", true) => Some("4"),
        ("4", false) => Some("3"),
        ("3", false) => Some("2"),
        ("2", false) => Some("1"),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_dragon_breath_cauldron_levels() {
        assert_eq!(cauldron_step("1", true), Some("2"));
        assert_eq!(cauldron_step("4", true), None);
        assert_eq!(cauldron_step("4", false), Some("3"));
        assert_eq!(cauldron_step("1", false), None);
    }
}
