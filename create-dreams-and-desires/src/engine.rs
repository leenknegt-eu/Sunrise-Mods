//! Pure Rust rules for Create: Dreams & Desires (no game types, unit-tested directly).

pub const DNDESIRES_RECIPE_TYPES: [&str; 5] = [
    "dndesires:dragon_breathing",
    "dndesires:freezing",
    "dndesires:hydraulic_compacting",
    "dndesires:sanding",
    "dndesires:seething",
];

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registers_all_five_recipe_types_and_rotates() {
        assert_eq!(DNDESIRES_RECIPE_TYPES.len(), 5);
        assert_eq!(rotate_horizontal("west"), "north");
        assert_eq!(cycle_axis("x"), "z");
    }
}
