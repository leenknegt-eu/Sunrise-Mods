//! Pure Rust rules for Create Stuff 'N Additions (no game types, unit-tested directly).

pub const DEFAULT_MAX_FUEL: i32 = 1600;
pub const SMALL_TANK_FUEL: i32 = 800;
pub const MEDIUM_TANK_FUEL: i32 = 1600;
pub const LARGE_TANK_FUEL: i32 = 3200;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExoskeletonTier {
    Andesite,
    Copper,
    Brass,
    Netherite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TankKind {
    Fueling { capacity: i32, creative: bool },
    Filling { capacity: i32, creative: bool },
}

pub fn is_sa_jetpack(item_id: &str) -> bool {
    item_id.starts_with("create_sa:") && item_id.contains("jetpack")
}

pub fn is_sa_exoskeleton(item_id: &str) -> bool {
    item_id.starts_with("create_sa:") && item_id.contains("exoskeleton")
}

pub fn exoskeleton_tier(item_id: &str) -> Option<ExoskeletonTier> {
    if !is_sa_exoskeleton(item_id) {
        return None;
    }
    if item_id.contains("netherite") {
        Some(ExoskeletonTier::Netherite)
    } else if item_id.contains("brass") {
        Some(ExoskeletonTier::Brass)
    } else if item_id.contains("copper") {
        Some(ExoskeletonTier::Copper)
    } else if item_id.contains("andesite") {
        Some(ExoskeletonTier::Andesite)
    } else {
        None
    }
}

pub fn tank_kind(item_id: &str) -> Option<TankKind> {
    match item_id {
        "create_sa:small_fueling_tank" => Some(TankKind::Fueling {
            capacity: SMALL_TANK_FUEL,
            creative: false,
        }),
        "create_sa:medium_fueling_tank" => Some(TankKind::Fueling {
            capacity: MEDIUM_TANK_FUEL,
            creative: false,
        }),
        "create_sa:large_fueling_tank" => Some(TankKind::Fueling {
            capacity: LARGE_TANK_FUEL,
            creative: false,
        }),
        "create_sa:small_filling_tank" => Some(TankKind::Filling {
            capacity: SMALL_TANK_FUEL,
            creative: false,
        }),
        "create_sa:medium_filling_tank" => Some(TankKind::Filling {
            capacity: MEDIUM_TANK_FUEL,
            creative: false,
        }),
        "create_sa:large_filling_tank" => Some(TankKind::Filling {
            capacity: LARGE_TANK_FUEL,
            creative: false,
        }),
        "create_sa:creative_filling_tank" => Some(TankKind::Filling {
            capacity: LARGE_TANK_FUEL,
            creative: true,
        }),
        _ => None,
    }
}

pub fn max_fuel_for(item_id: &str) -> Option<i32> {
    if let Some(tank) = tank_kind(item_id) {
        return match tank {
            TankKind::Fueling { capacity, .. } | TankKind::Filling { capacity, .. } => {
                Some(capacity)
            }
        };
    }
    if is_fuelable_item(item_id) {
        Some(DEFAULT_MAX_FUEL)
    } else {
        None
    }
}

pub fn is_fuelable_item(item_id: &str) -> bool {
    is_sa_jetpack(item_id)
        || is_sa_exoskeleton(item_id)
        || matches!(
            item_id,
            "create_sa:portable_drill"
                | "create_sa:flamethrower"
                | "create_sa:block_picker"
                | "create_sa:grapplin_whisk"
        )
}

pub fn is_copper_water_consumer(item_id: &str) -> bool {
    item_id.starts_with("create_sa:copper_") && (is_sa_jetpack(item_id) || is_sa_exoskeleton(item_id))
}

pub fn direct_fuel_value(item_id: &str) -> Option<i32> {
    match item_id {
        "minecraft:coal" | "minecraft:charcoal" => Some(400),
        "minecraft:coal_block" => Some(1600),
        "minecraft:blaze_powder" => Some(600),
        "minecraft:blaze_rod" => Some(1200),
        "minecraft:lava_bucket" => Some(1600),
        _ => None,
    }
}

pub fn direct_water_value(item_id: &str) -> Option<i32> {
    match item_id {
        "minecraft:water_bucket" => Some(1000),
        _ => None,
    }
}

pub fn is_blazing_tool(item_id: &str) -> bool {
    matches!(
        item_id,
        "create_sa:blazing_pickaxe"
            | "create_sa:blazing_axe"
            | "create_sa:blazing_shovel"
            | "create_sa:blazing_cleaver"
    )
}

pub fn is_experience_tool(item_id: &str) -> bool {
    matches!(
        item_id,
        "create_sa:experience_pickaxe"
            | "create_sa:experience_axe"
            | "create_sa:experience_shovel"
            | "create_sa:experience_sword"
    )
}

pub fn is_block_picker_blacklisted(block_id: &str) -> bool {
    matches!(
        block_id,
        "minecraft:air"
            | "minecraft:cave_air"
            | "minecraft:void_air"
            | "minecraft:water"
            | "minecraft:lava"
            | "minecraft:bedrock"
            | "minecraft:barrier"
            | "minecraft:command_block"
            | "minecraft:repeating_command_block"
            | "minecraft:chain_command_block"
            | "minecraft:structure_block"
            | "minecraft:structure_void"
            | "minecraft:jigsaw"
            | "minecraft:light"
            | "minecraft:spawner"
            | "minecraft:trial_spawner"
            | "minecraft:vault"
            | "minecraft:end_portal_frame"
            | "minecraft:end_portal"
            | "minecraft:end_gateway"
            | "minecraft:nether_portal"
            | "minecraft:reinforced_deepslate"
            | "minecraft:budding_amethyst"
            | "minecraft:obsidian"
            | "minecraft:crying_obsidian"
            | "minecraft:respawn_anchor"
    )
}

/// The jetpack thrusts while the jump key is held (as the server reports it) and the wearer isn't
/// sneaking. Upward speed alone never fires it, so a bounce or a launch doesn't burn fuel.
pub fn should_jetpack_fire(jump_held: bool, sneaking: bool) -> bool {
    jump_held && !sneaking
}

/// Fuel the Grapplin Whisk, Flamethrower, Portable Drill (per extra block) and Block Picker use.
pub const WHISK_FUEL_COST: i32 = 20;
pub const FLAMETHROWER_FUEL_COST: i32 = 4;
pub const DRILL_FUEL_COST: i32 = 2;
pub const PICKER_FUEL_COST: i32 = 4;

/// How often (in ticks) a worn jetpack or exoskeleton writes its fuel back to the stack; it burns
/// that many units in one write.
pub const FUEL_WRITE_PERIOD: i64 = 5;

/// The effects an exoskeleton gives while fuelled: `(speed, haste, strength)` amplifiers,
/// `None` for an effect the tier lacks.
pub fn exoskeleton_buffs(tier: ExoskeletonTier) -> [Option<i32>; 3] {
    match tier {
        ExoskeletonTier::Andesite => [Some(0), None, None],
        ExoskeletonTier::Copper => [Some(0), Some(0), None],
        ExoskeletonTier::Brass => [Some(1), Some(0), Some(0)],
        ExoskeletonTier::Netherite => [Some(1), Some(1), Some(0)],
    }
}

pub fn jetpack_lift_velocity(current_vy: f64, is_brass_or_netherite: bool) -> f64 {
    let thrust = if is_brass_or_netherite { 0.18 } else { 0.14 };
    let cap = if is_brass_or_netherite { 0.48 } else { 0.38 };
    let base = if current_vy < -0.2 { -0.1 } else { current_vy };
    (base + thrust).min(cap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jetpack_fires_only_while_jump_is_held() {
        assert!(should_jetpack_fire(true, false));
        assert!(!should_jetpack_fire(true, true));
        assert!(!should_jetpack_fire(false, false));
    }

    #[test]
    fn exoskeleton_tiers_stack_up() {
        assert_eq!(exoskeleton_buffs(ExoskeletonTier::Andesite), [Some(0), None, None]);
        assert!(
            exoskeleton_buffs(ExoskeletonTier::Netherite)[0]
                > exoskeleton_buffs(ExoskeletonTier::Copper)[0]
        );
    }

    #[test]
    fn jetpack_lift_recovers_from_fall() {
        let vy = jetpack_lift_velocity(-0.9, false);
        assert!(vy > -0.1, "got {vy}");
        assert!(jetpack_lift_velocity(0.45, true) <= 0.48);
        assert!(jetpack_lift_velocity(0.35, false) <= 0.38);
    }

    #[test]
    fn tank_capacities_and_kinds() {
        assert_eq!(
            tank_kind("create_sa:small_fueling_tank"),
            Some(TankKind::Fueling {
                capacity: 800,
                creative: false
            })
        );
        assert_eq!(
            tank_kind("create_sa:large_filling_tank"),
            Some(TankKind::Filling {
                capacity: 3200,
                creative: false
            })
        );
        assert_eq!(
            tank_kind("create_sa:creative_filling_tank"),
            Some(TankKind::Filling {
                capacity: 3200,
                creative: true
            })
        );
        assert_eq!(max_fuel_for("create_sa:portable_drill"), Some(1600));
        assert_eq!(max_fuel_for("create_sa:blazing_pickaxe"), None);
    }

    #[test]
    fn blacklist_covers_unbreakable_and_special_blocks() {
        assert!(is_block_picker_blacklisted("minecraft:bedrock"));
        assert!(is_block_picker_blacklisted("minecraft:spawner"));
        assert!(is_block_picker_blacklisted("minecraft:reinforced_deepslate"));
        assert!(!is_block_picker_blacklisted("minecraft:stone"));
    }

    #[test]
    fn tool_classification() {
        assert!(is_blazing_tool("create_sa:blazing_cleaver"));
        assert!(!is_blazing_tool("create_sa:experience_pickaxe"));
        assert!(is_experience_tool("create_sa:experience_sword"));
        assert_eq!(
            exoskeleton_tier("create_sa:brass_exoskeleton_chestplate"),
            Some(ExoskeletonTier::Brass)
        );
        assert!(is_copper_water_consumer("create_sa:copper_jetpack_chestplate"));
        assert!(!is_copper_water_consumer("create_sa:brass_jetpack_chestplate"));
    }
}
