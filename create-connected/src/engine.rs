//! Pure Rust rules for Create: Connected (no game types, unit-tested directly).

/// Map a catalyst-filling item clicked onto `empty_fan_catalyst` to the filled catalyst block ID.
pub fn fill_fan_catalyst(item_id: &str) -> Option<String> {
    let direct = match item_id {
        "minecraft:water_bucket" => Some("create_connected:fan_splashing_catalyst"),
        "minecraft:lava_bucket" => Some("create_connected:fan_blasting_catalyst"),
        "minecraft:campfire" => Some("create_connected:fan_smoking_catalyst"),
        "minecraft:soul_campfire" => Some("create_connected:fan_haunting_catalyst"),
        "minecraft:powder_snow_bucket" => Some("create_connected:fan_freezing_catalyst"),
        "minecraft:dragon_head" => Some("create_connected:fan_ending_catalyst_dragon_head"),
        "minecraft:dragon_breath" => Some("create_connected:fan_ending_catalyst_dragons_breath"),
        "minecraft:wither_rose" => Some("create_connected:fan_withering_catalyst"),
        "create:chocolate_bucket" => Some("create_connected:fan_chocolate_coating_catalyst"),
        "create:honey_bucket" => Some("create_connected:fan_honey_coating_catalyst"),
        _ => None,
    };
    if let Some(id) = direct {
        return Some(id.to_owned());
    }
    if let Some(color) = item_id
        .strip_prefix("minecraft:")
        .and_then(|s| s.strip_suffix("_dye"))
    {
        return Some(format!("create_connected:{color}_fan_dyeing_catalyst"));
    }
    None
}

/// Whether `block_id` is a filled fan catalyst that can be emptied back to `empty_fan_catalyst`.
pub fn is_filled_fan_catalyst(block_id: &str) -> bool {
    let Some(path) = block_id.strip_prefix("create_connected:") else {
        return false;
    };
    path != "empty_fan_catalyst" && path.ends_with("_catalyst")
}

/// Resolve vertical gearbox / charged battery items to their placed block and initial properties.
pub fn special_item_placement(item_id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match item_id {
        "create_connected:vertical_brass_gearbox" => {
            Some(("create_connected:brass_gearbox", "axis", "x"))
        }
        "create_connected:vertical_parallel_gearbox" => {
            Some(("create_connected:parallel_gearbox", "axis", "x"))
        }
        "create_connected:vertical_six_way_gearbox" => {
            Some(("create_connected:six_way_gearbox", "axis", "x"))
        }
        "create_connected:charged_kinetic_battery" => {
            Some(("create_connected:kinetic_battery", "level", "5"))
        }
        "create_connected:copycat_box" | "create_connected:copycat_catwalk" => {
            Some(("create_connected:copycat_board", "", ""))
        }
        _ => None,
    }
}

/// Upgrade a vanilla lever or button clicked with `linked_transmitter` to its linked counterpart.
pub fn link_redstone_input(block_id: &str) -> Option<&'static str> {
    match block_id {
        "minecraft:lever" => Some("create_connected:linked_lever"),
        "minecraft:oak_button" => Some("create_connected:linked_oak_button"),
        "minecraft:spruce_button" => Some("create_connected:linked_spruce_button"),
        "minecraft:birch_button" => Some("create_connected:linked_birch_button"),
        "minecraft:jungle_button" => Some("create_connected:linked_jungle_button"),
        "minecraft:acacia_button" => Some("create_connected:linked_acacia_button"),
        "minecraft:dark_oak_button" => Some("create_connected:linked_dark_oak_button"),
        "minecraft:mangrove_button" => Some("create_connected:linked_mangrove_button"),
        "minecraft:cherry_button" => Some("create_connected:linked_cherry_button"),
        "minecraft:bamboo_button" => Some("create_connected:linked_bamboo_button"),
        "minecraft:crimson_button" => Some("create_connected:linked_crimson_button"),
        "minecraft:warped_button" => Some("create_connected:linked_warped_button"),
        "minecraft:stone_button" => Some("create_connected:linked_stone_button"),
        "minecraft:polished_blackstone_button" => {
            Some("create_connected:linked_polished_blackstone_button")
        }
        "create:analog_lever" => Some("create_connected:linked_analog_lever"),
        _ => None,
    }
}

/// Compute kinetic battery display level (`0..=5`) and comparator power (`0..=15`) from stored charge.
pub fn battery_levels(charge: u32, max_charge: u32) -> (&'static str, &'static str) {
    let ratio = if max_charge == 0 {
        0.0
    } else {
        (charge.min(max_charge) as f32) / (max_charge as f32)
    };
    let level = match (ratio * 5.0).round() as u32 {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        _ => "5",
    };
    let power = match (ratio * 15.0).round() as u32 {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        9 => "9",
        10 => "10",
        11 => "11",
        12 => "12",
        13 => "13",
        14 => "14",
        _ => "15",
    };
    (level, power)
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_and_recognizes_fan_catalysts() {
        assert_eq!(
            fill_fan_catalyst("minecraft:water_bucket").as_deref(),
            Some("create_connected:fan_splashing_catalyst")
        );
        assert_eq!(
            fill_fan_catalyst("minecraft:cyan_dye").as_deref(),
            Some("create_connected:cyan_fan_dyeing_catalyst")
        );
        assert!(is_filled_fan_catalyst(
            "create_connected:fan_blasting_catalyst"
        ));
        assert!(!is_filled_fan_catalyst(
            "create_connected:empty_fan_catalyst"
        ));
    }

    #[test]
    fn resolves_vertical_gearboxes_linked_inputs_and_battery_levels() {
        assert_eq!(
            special_item_placement("create_connected:vertical_brass_gearbox"),
            Some(("create_connected:brass_gearbox", "axis", "x"))
        );
        assert_eq!(
            link_redstone_input("minecraft:lever"),
            Some("create_connected:linked_lever")
        );
        assert_eq!(battery_levels(0, 1000), ("0", "0"));
        assert_eq!(battery_levels(500, 1000), ("3", "8"));
        assert_eq!(battery_levels(1000, 1000), ("5", "15"));
    }
}
