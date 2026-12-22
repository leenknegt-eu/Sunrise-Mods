//! Small rules of the port's plain blocks.

/// The mod's own recipe types.
pub const CEI_RECIPE_TYPES: [&str; 3] = [
    "create_enchantment_industry:grinding",
    "create_enchantment_industry:infusing",
    crate::printer::RECIPE_TYPE,
];

/// Enchanting table power bonus contributed by CEI bookshelves.
pub fn bookshelf_power(block_id: &str) -> Option<f32> {
    match block_id {
        "create_enchantment_industry:brass_bookshelf" => Some(3.0),
        "create_enchantment_industry:creative_bookshelf" => Some(15.0),
        _ => None,
    }
}

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

/// The side after `facing`; up and down too for a block that has them.
pub fn rotate(facing: &str, vertical: bool) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        "west" if vertical => "up",
        "up" => "down",
        _ => "north",
    }
}

/// What the Infuser makes of an item, and the experience it takes.
pub fn infusing(item: &str) -> Option<(u32, &'static str)> {
    match item {
        "minecraft:glass_bottle" => Some((10, "minecraft:experience_bottle")),
        "minecraft:gold_nugget" => Some((3, "create_enchantment_industry:super_experience_nugget")),
        "minecraft:gold_block" => Some((27, "create_enchantment_industry:super_experience_block")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bookshelves_give_their_power() {
        assert_eq!(bookshelf_power("create_enchantment_industry:brass_bookshelf"), Some(3.0));
        assert_eq!(bookshelf_power("create_enchantment_industry:creative_bookshelf"), Some(15.0));
        assert_eq!(bookshelf_power("minecraft:bookshelf"), None);
    }

    #[test]
    fn a_wrench_turns_a_block_through_every_side() {
        let mut facing = "north";
        let mut seen = Vec::new();
        for _ in 0..4 {
            facing = rotate(facing, false);
            seen.push(facing);
        }
        assert_eq!(seen, ["east", "south", "west", "north"]);
        assert_eq!(rotate(rotate(rotate("west", true), true), true), "north");
        assert_eq!(cycle_axis(cycle_axis(cycle_axis("y"))), "y");
    }
}
