//! Pure Rust rules for Create: New Age (no game types, unit-tested directly).

/// Custom recipe type declared by Create: New Age.
pub const CNA_RECIPE_TYPE: &str = "create_new_age:energising";

/// Magnetic strength of each New Age magnet block surrounding a Generator Coil.
pub fn magnet_strength(block_id: &str) -> u32 {
    match block_id {
        "create_new_age:magnetite_block" => 1,
        "create_new_age:redstone_magnet" => 2,
        "create_new_age:layered_magnet" => 4,
        "create_new_age:fluxuated_magnetite" => 8,
        "create_new_age:netherite_magnet" => 16,
        _ => 0,
    }
}

/// Compute FE/t output of a Generator Coil from surrounding magnet strength and rotational RPM.
pub fn generator_fe_per_tick(total_magnet_strength: u32, rpm: f32) -> u64 {
    if total_magnet_strength == 0 || rpm.abs() < 1.0 {
        return 0;
    }
    ((f64::from(total_magnet_strength) * f64::from(rpm.abs())) * 0.25).round() as u64
}

/// Map heat level (0..=1000) on a New Age Heater to its Create Blaze Burner heat tier string.
pub fn heater_blaze_state(heat: u32) -> &'static str {
    match heat {
        0 => "none",
        1..=100 => "smouldering",
        101..=300 => "fading",
        301..=700 => "kindled",
        _ => "seething",
    }
}

/// Built-in energising recipe mapping (`input_item -> (output_item, energy_fe)`).
pub fn builtin_energising(item_id: &str) -> Option<(&'static str, u64)> {
    match item_id {
        "minecraft:iron_ingot" => Some(("create_new_age:overcharged_iron", 1000)),
        "minecraft:gold_ingot" => Some(("create_new_age:overcharged_gold", 2000)),
        "minecraft:diamond" => Some(("create_new_age:overcharged_diamond", 10_000)),
        "create:iron_sheet" => Some(("create_new_age:overcharged_iron_sheet", 1000)),
        "create:golden_sheet" => Some(("create_new_age:overcharged_golden_sheet", 2000)),
        _ => None,
    }
}

/// Energy capacity / rate multiplier for each Energiser tier.
pub fn energiser_tier_name(block_id: &str) -> Option<&'static str> {
    match block_id {
        "create_new_age:basic_energiser" => Some("Basic"),
        "create_new_age:advanced_energiser" => Some("Advanced"),
        "create_new_age:reinforced_energiser" => Some("Reinforced"),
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
    fn computes_magnetic_generator_output_and_heater_tiers() {
        let strength = magnet_strength("create_new_age:netherite_magnet") * 4;
        assert_eq!(strength, 64);
        assert_eq!(generator_fe_per_tick(strength, 64.0), 1024);
        assert_eq!(generator_fe_per_tick(0, 256.0), 0);

        assert_eq!(heater_blaze_state(0), "none");
        assert_eq!(heater_blaze_state(500), "kindled");
        assert_eq!(heater_blaze_state(900), "seething");
    }

    #[test]
    fn maps_energising_recipes() {
        assert_eq!(
            builtin_energising("minecraft:iron_ingot"),
            Some(("create_new_age:overcharged_iron", 1000))
        );
        assert_eq!(
            builtin_energising("minecraft:diamond"),
            Some(("create_new_age:overcharged_diamond", 10_000))
        );
        assert_eq!(builtin_energising("minecraft:dirt"), None);
    }
}
