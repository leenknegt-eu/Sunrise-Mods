//! Pure Rust rules for Create Goggles (no game types, unit-tested directly).

/// `CGTrimPatterns.GOGGLE_PATTERN` and `GOGGLE_MATERIAL`: a helmet with both is goggles.
pub const GOGGLE_TRIM_PATTERN: &str = "creategoggles:goggle";
pub const GOGGLE_TRIM_MATERIAL: &str = "creategoggles:goggle_material";

/// Whether an item is one of the two goggle diving helmets (`DivingGoggleHelmet`).
pub fn is_addon_diving_helmet(item_id: &str) -> bool {
    matches!(
        item_id,
        "creategoggles:goggle_diving_helmet" | "creategoggles:goggle_netherite_diving_helmet"
    )
}

/// Whether an item ID is one of Create Goggles' five wearable/placeable backtanks.
pub fn is_addon_backtank(item_id: &str) -> bool {
    matches!(
        item_id,
        "creategoggles:chainmail_backtank"
            | "creategoggles:diamond_backtank"
            | "creategoggles:golden_backtank"
            | "creategoggles:iron_backtank"
            | "creategoggles:leather_backtank"
    )
}

/// Map a legacy `*_backtank_placeable` ID to its canonical `*_backtank` block/item ID.
pub fn canonical_backtank_id(item_id: &str) -> Option<&'static str> {
    match item_id {
        "creategoggles:chainmail_backtank" | "creategoggles:chainmail_backtank_placeable" => {
            Some("creategoggles:chainmail_backtank")
        }
        "creategoggles:diamond_backtank" | "creategoggles:diamond_backtank_placeable" => {
            Some("creategoggles:diamond_backtank")
        }
        "creategoggles:golden_backtank" | "creategoggles:golden_backtank_placeable" => {
            Some("creategoggles:golden_backtank")
        }
        "creategoggles:iron_backtank" | "creategoggles:iron_backtank_placeable" => {
            Some("creategoggles:iron_backtank")
        }
        "creategoggles:leather_backtank" | "creategoggles:leather_backtank_placeable" => {
            Some("creategoggles:leather_backtank")
        }
        _ => None,
    }
}

/// Base helmet item ID for `creategoggles:modifier_remover` anvil stripping.
pub fn goggle_helmet_base(item_id: &str) -> Option<&'static str> {
    match item_id {
        "creategoggles:goggle_cardboard_helmet" => Some("create:cardboard_helmet"),
        "creategoggles:goggle_chainmail_helmet" => Some("minecraft:chainmail_helmet"),
        "creategoggles:goggle_diamond_helmet" => Some("minecraft:diamond_helmet"),
        "creategoggles:goggle_diving_helmet" => Some("create:diving_helmet"),
        "creategoggles:goggle_golden_helmet" => Some("minecraft:golden_helmet"),
        "creategoggles:goggle_iron_helmet" => Some("minecraft:iron_helmet"),
        "creategoggles:goggle_leather_helmet" => Some("minecraft:leather_helmet"),
        "creategoggles:goggle_netherite_diving_helmet" => Some("create:netherite_diving_helmet"),
        "creategoggles:goggle_netherite_helmet" => Some("minecraft:netherite_helmet"),
        "creategoggles:goggle_turtle_helmet" => Some("minecraft:turtle_helmet"),
        _ => None,
    }
}

/// Maximum air capacity for a backtank with the given `create:capacity` level.
pub fn max_air(cap_level: i32) -> i32 {
    900 + cap_level.max(0) * 300
}

/// One tick of a placed backtank's filling (`BacktankBlockEntity.tick`): nothing while still or
/// waterlogged; else the timer counts down, then air is added by the speed up to the maximum and
/// the timer set again. Returns the new `(air, timer)` when either changed.
pub fn fill_tick(
    air: i32,
    timer: i32,
    cap_level: i32,
    rpm: f32,
    waterlogged: bool,
) -> Option<(i32, i32)> {
    if rpm == 0.0 || waterlogged {
        return None;
    }
    if timer > 0 {
        return Some((air, timer - 1));
    }
    let max = max_air(cap_level);
    if air >= max {
        return None;
    }
    let filled = ((rpm.abs() as i32 - 100) / 20).clamp(1, 5);
    let wait = ((128.0 - rpm.abs() / 5.0) as i32 - 108).clamp(0, 20);
    Some((max.min(air + filled), wait))
}

/// `BacktankBlock.getAnalogOutputSignal`.
pub fn comparator_signal(air: i32, max: i32) -> i32 {
    if air <= 0 || max <= 0 {
        return 0;
    }
    (f64::from(air as f32 / max as f32) * 14.0 + 1.0).clamp(0.0, 15.0) as i32
}

/// A worn tank (`BacktankUtil`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tank {
    /// Its place in the armour order, from the head.
    pub slot: usize,
    pub air: i32,
    pub fire_resistant: bool,
}

/// What a diving helmet does this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Breath {
    /// The slot of the tank to take one air from.
    pub consume: Option<usize>,
    /// Breathe, and refill the wearer's air supply.
    pub refill: bool,
}

/// `DivingHelmetItem.breatheUnderwater`: one air every 20 ticks from the emptiest tank with air
/// (`BacktankUtil.getAllWithAir`). Lava needs a fire-resistant helmet and tank, and uses air
/// without giving breath.
pub fn breathe(
    helmet_resists_fire: bool,
    in_lava: bool,
    can_breathe: bool,
    tanks: &[Tank],
    game_time: i64,
) -> Breath {
    if (in_lava && !helmet_resists_fire) || (can_breathe && !in_lava) {
        return Breath::default();
    }
    let with_air = || tanks.iter().filter(|t| t.air > 0);
    let Some(first) = with_air().min_by_key(|t| t.air) else {
        return Breath::default();
    };
    if in_lava && !with_air().any(|t| t.fire_resistant) {
        return Breath::default();
    }
    Breath {
        consume: (game_time % 20 == 0).then_some(first.slot),
        refill: !in_lava,
    }
}

/// A backtank warning (`BacktankUtil.sendWarning`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Warning {
    /// Down to a tenth of the maximum.
    Low,
    /// Ran out.
    Depleted,
}

impl Warning {
    pub fn key(self) -> &'static str {
        match self {
            Warning::Low => "create.backtank.low",
            Warning::Depleted => "create.backtank.depleted",
        }
    }

    pub fn color(self) -> &'static str {
        match self {
            Warning::Low => "gold",
            Warning::Depleted => "red",
        }
    }
}

/// `BacktankUtil.consumeAir`: the warnings crossed when `before` air became `after`.
pub fn warnings(before: i32, after: i32, max: i32) -> Vec<Warning> {
    [(max as f32 / 10.0, Warning::Low), (1.0, Warning::Depleted)]
        .into_iter()
        .filter(|(at, _)| after as f32 <= *at && before as f32 > *at)
        .map(|(_, warning)| warning)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backtank_fills_as_creates_does() {
        // Under 120 RPM one air a fill, and at 16 RPM a wait of 16 ticks between fills.
        assert_eq!(fill_tick(100, 0, 0, 16.0, false), Some((101, 16)));
        assert_eq!(fill_tick(101, 16, 0, 16.0, false), Some((101, 15)));
        assert_eq!(fill_tick(100, 0, 0, -256.0, false), Some((105, 0)));
        assert_eq!(fill_tick(100, 0, 0, 0.0, false), None);
        assert_eq!(fill_tick(100, 0, 0, 64.0, true), None);
        assert_eq!(fill_tick(900, 0, 0, 64.0, false), None);
        assert_eq!(fill_tick(898, 0, 0, 256.0, false), Some((900, 0)));
        assert_eq!(fill_tick(900, 0, 1, 256.0, false), Some((905, 0)));
    }

    #[test]
    fn the_comparator_reads_the_air() {
        assert_eq!(comparator_signal(0, 900), 0);
        assert_eq!(comparator_signal(1, 900), 1);
        assert_eq!(comparator_signal(900, 900), 15);
        assert_eq!(comparator_signal(900, 1200), 11);
    }

    #[test]
    fn a_diving_helmet_breathes_from_the_emptiest_tank() {
        let tank = |slot, air, fire_resistant| Tank { slot, air, fire_resistant };
        let tanks = [tank(0, 0, false), tank(1, 500, false), tank(2, 40, false)];
        let breath = breathe(false, false, false, &tanks, 40);
        assert_eq!(breath, Breath { consume: Some(2), refill: true });
        assert_eq!(breathe(false, false, false, &tanks, 41).consume, None);
        assert!(breathe(false, false, false, &tanks, 41).refill);
        // Out of water, or with no air left, it does nothing.
        assert_eq!(breathe(false, false, true, &tanks, 40), Breath::default());
        assert_eq!(breathe(false, false, false, &tanks[..1], 40), Breath::default());
        // Lava: a fire-resistant helmet and tank, air used but no breath given.
        assert_eq!(breathe(false, true, false, &tanks, 40), Breath::default());
        assert_eq!(breathe(true, true, false, &tanks, 40), Breath::default());
        assert_eq!(
            breathe(true, true, true, &[tank(1, 9, true)], 40),
            Breath { consume: Some(1), refill: false }
        );
    }

    #[test]
    fn a_tank_warns_at_a_tenth_and_when_it_runs_out() {
        assert_eq!(warnings(91, 90, 900), [Warning::Low]);
        assert_eq!(warnings(90, 89, 900), []);
        assert_eq!(warnings(2, 1, 900), [Warning::Depleted]);
    }

    #[test]
    fn helpers_know_the_ports_own_items() {
        assert!(is_addon_diving_helmet("creategoggles:goggle_diving_helmet"));
        assert!(is_addon_diving_helmet("creategoggles:goggle_netherite_diving_helmet"));
        // Create breathes for its own helmets; doing it here too would use the air twice.
        assert!(!is_addon_diving_helmet("create:diving_helmet"));
        assert!(!is_addon_diving_helmet("creategoggles:goggle_iron_helmet"));

        assert!(is_addon_backtank("creategoggles:iron_backtank"));
        assert!(!is_addon_backtank("creategoggles:iron_backtank_placeable"));
        assert_eq!(
            canonical_backtank_id("creategoggles:diamond_backtank_placeable"),
            Some("creategoggles:diamond_backtank")
        );
        assert_eq!(
            goggle_helmet_base("creategoggles:goggle_diamond_helmet"),
            Some("minecraft:diamond_helmet")
        );
        assert_eq!(
            goggle_helmet_base("creategoggles:goggle_diving_helmet"),
            Some("create:diving_helmet")
        );
    }
}
