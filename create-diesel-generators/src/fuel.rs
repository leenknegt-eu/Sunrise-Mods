//! Fuel figures and generated output of the Diesel, Modular Diesel and Huge Diesel Engines
//! (`FuelType`, `IEngine`, `DieselEngineBlockEntity`, `ModularDieselEngineBlockEntity`,
//! `HugeDieselEngineBlockEntity` and `PoweredEngineShaftBlockEntity`), kept free of game types so
//! the numbers are unit-tested directly.
//!
//! The figures are the `createdieselgenerators/fuel_type/*.json` defaults and `CDGConfig`'s
//! defaults of upstream 1.21.1-1.3.16.

/// The three engines, which each have their own speed and strength per fuel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EngineKind {
    Normal,
    Modular,
    Huge,
}

impl EngineKind {
    fn index(self) -> usize {
        match self {
            Self::Normal => 0,
            Self::Modular => 1,
            Self::Huge => 2,
        }
    }
}

/// One `FuelType`: per engine `[normal, modular, huge]` the RPM it turns at and the stress it can
/// carry in all (`strength`), and the mB it burns per tick (`burn_rate`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fuel {
    speed: [f32; 3],
    strength: [f32; 3],
    pub burn_rate: f32,
    /// `burner_multiplier`: how hot the Burner runs on it.
    pub burner: f32,
}

impl Fuel {
    pub fn speed(self, kind: EngineKind) -> f32 {
        self.speed[kind.index()]
    }

    pub fn strength(self, kind: EngineKind) -> f32 {
        self.strength[kind.index()]
    }

    /// Stress units per RPM (`IEngine.getFuelCapacity`: `strength / speed`).
    pub fn capacity_per_rpm(self, kind: EngineKind) -> f32 {
        let speed = self.speed(kind);
        if speed == 0.0 {
            0.0
        } else {
            self.strength(kind) / speed
        }
    }
}

pub const DIESEL: Fuel = Fuel {
    speed: [96.0, 96.0, 224.0],
    strength: [6144.0, 8192.0, 16384.0],
    burn_rate: 0.05,
    burner: 0.6,
};
pub const BIODIESEL: Fuel = Fuel {
    speed: [96.0, 96.0, 224.0],
    strength: [4096.0, 6144.0, 12288.0],
    burn_rate: 0.05,
    burner: 0.5,
};
pub const GASOLINE: Fuel = Fuel {
    speed: [96.0, 96.0, 224.0],
    strength: [4096.0, 6144.0, 12288.0],
    burn_rate: 0.05,
    burner: 1.1,
};
pub const ETHANOL: Fuel = Fuel {
    speed: [96.0, 96.0, 192.0],
    strength: [2048.0, 3072.0, 6144.0],
    burn_rate: 0.05,
    burner: 0.9,
};
pub const PLANT_OIL: Fuel = Fuel {
    speed: [74.0, 74.0, 192.0],
    strength: [2048.0, 2560.0, 4096.0],
    burn_rate: 0.05,
    burner: 0.5,
};

/// The fluid tags `fuel_type/*.json` match, in registry order (`FuelType.getTypeFor` takes the first).
pub const FUEL_TAGS: [(&str, Fuel); 5] = [
    ("c:biodiesel", BIODIESEL),
    ("c:diesel", DIESEL),
    ("c:ethanol", ETHANOL),
    ("c:gasoline", GASOLINE),
    ("c:plantoil", PLANT_OIL),
];

/// The fuel of one of this mod's own fluids (what its tags `c:diesel`, `c:biodiesel`, `c:ethanol`,
/// `c:gasoline` and `c:plantoil` hold), by id. Other mods' fluids join through those tags.
pub fn fuel_of_fluid(fluid_id: &str) -> Option<Fuel> {
    match fluid_id {
        "createdieselgenerators:diesel" | "createdieselgenerators:flowing_diesel" => Some(DIESEL),
        "createdieselgenerators:biodiesel" | "createdieselgenerators:flowing_biodiesel" => {
            Some(BIODIESEL)
        }
        "createdieselgenerators:gasoline" | "createdieselgenerators:flowing_gasoline" => {
            Some(GASOLINE)
        }
        "createdieselgenerators:ethanol" | "createdieselgenerators:flowing_ethanol" => Some(ETHANOL),
        "createdieselgenerators:plant_oil" | "createdieselgenerators:flowing_plant_oil" => {
            Some(PLANT_OIL)
        }
        _ => None,
    }
}

/// An engine upgrade (`EngineUpgrades`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Upgrade {
    #[default]
    None,
    Silencer,
    Turbocharger,
}

/// `CDGConfig.TURBOCHARGED_ENGINE_MULTIPLIER`'s default.
pub const TURBO_SPEED_MULTIPLIER: f32 = 2.0;
/// `CDGConfig.TURBOCHARGED_ENGINE_BURN_RATE_MULTIPLIER`'s default.
pub const TURBO_BURN_MULTIPLIER: f32 = 1.0;

impl Upgrade {
    pub fn id(self) -> &'static str {
        match self {
            Self::None => "createdieselgenerators:none",
            Self::Silencer => "createdieselgenerators:silencer",
            Self::Turbocharger => "createdieselgenerators:turbocharger",
        }
    }

    pub fn from_id(id: &str) -> Self {
        match id {
            "createdieselgenerators:silencer" => Self::Silencer,
            "createdieselgenerators:turbocharger" => Self::Turbocharger,
            _ => Self::None,
        }
    }

    /// The item that installs it.
    pub fn item(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Silencer => Some("createdieselgenerators:engine_silencer"),
            Self::Turbocharger => Some("createdieselgenerators:engine_turbocharger"),
        }
    }

    pub fn from_item(id: &str) -> Option<Self> {
        match id {
            "createdieselgenerators:engine_silencer" => Some(Self::Silencer),
            "createdieselgenerators:engine_turbocharger" => Some(Self::Turbocharger),
            _ => None,
        }
    }

    /// `EngineUpgrades.canAddOn`: the turbocharger fits the Diesel and Modular Diesel Engines only.
    pub fn fits(self, kind: EngineKind) -> bool {
        self != Self::Turbocharger || kind != EngineKind::Huge
    }

    fn speed_multiplier(self) -> f32 {
        if self == Self::Turbocharger {
            TURBO_SPEED_MULTIPLIER
        } else {
            1.0
        }
    }

    fn burn_multiplier(self) -> f32 {
        if self == Self::Turbocharger {
            TURBO_BURN_MULTIPLIER
        } else {
            1.0
        }
    }
}

/// `IEngine.getThrottle` with `ANALOG_SPEED_CONTROL` on (its default): 15 minus the strongest
/// redstone signal beside the engine, over 15.
pub fn throttle(analog_signal: i32) -> f32 {
    (15 - analog_signal.clamp(0, 15)) as f32 / 15.0
}

/// `IEngine.getFuelThrottle`.
pub fn fuel_throttle(throttle: f32) -> f32 {
    if throttle <= 0.0 {
        0.0
    } else {
        0.25 + throttle * 0.75
    }
}

/// What an engine drives its network with.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Generated {
    /// RPM, signed along the engine's axis (`getGeneratedSpeed`): 0 while idle.
    pub rpm: f32,
    /// Stress units it can take per RPM (`calculateAddedStressCapacity`).
    pub capacity: f32,
}

/// The Diesel Engine (`length` 1) or a Modular Diesel Engine's controller (`length` segments)
/// burning `fuel`: `getGeneratedSpeed` and `calculateAddedStressCapacity`. `positive` is whether
/// the engine faces towards its axis' positive direction (`convertToDirection`), and the engine
/// turns clockwise, as the scroll option's default.
pub fn generated(
    kind: EngineKind,
    fuel: Option<Fuel>,
    length: u32,
    throttle: f32,
    upgrade: Upgrade,
    positive: bool,
) -> Generated {
    let Some(fuel) = fuel else {
        return Generated::default();
    };
    if throttle <= 0.0 || fuel.speed(kind) == 0.0 {
        return Generated::default();
    }
    let rpm = fuel.speed(kind) * upgrade.speed_multiplier() * throttle;
    Generated {
        rpm: if positive { rpm } else { -rpm },
        // The upgrade and the throttle multiply the stress in all and the speed alike, so the
        // stress per RPM stays the fuel's, times the segments.
        capacity: fuel.capacity_per_rpm(kind) * length as f32,
    }
}

/// What one Huge Diesel Engine tells its Powered Engine Shaft (`HugeDieselEngineBlockEntity.tick`):
/// `(capacity per RPM, RPM)`, none while it has no fuel or no throttle.
pub fn huge_contribution(fuel: Option<Fuel>, throttle: f32) -> Option<(f32, f32)> {
    let fuel = fuel?;
    if throttle <= 0.0 || fuel.speed(EngineKind::Huge) == 0.0 {
        return None;
    }
    Some((
        fuel.capacity_per_rpm(EngineKind::Huge) * throttle,
        fuel.speed(EngineKind::Huge) * throttle,
    ))
}

/// A Powered Engine Shaft turning for the engines beside it (`PoweredEngineShaftBlockEntity`):
/// the fastest engine's speed, the engines' capacities added.
pub fn shaft_generated(engines: &[(f32, f32)]) -> Generated {
    let rpm = engines.iter().fold(0.0_f32, |best, (_, speed)| best.max(*speed));
    let capacity: f32 = engines.iter().map(|(cap, _)| cap).sum();
    if rpm <= 0.0 {
        Generated::default()
    } else {
        Generated { rpm, capacity }
    }
}

/// mB an engine burns this tick (`fuelDebt += cachedBurnRate * getFuelThrottle() * burn
/// multiplier`, times the segments for a Modular Diesel Engine).
pub fn burn_per_tick(fuel: Fuel, length: u32, throttle: f32, upgrade: Upgrade) -> f32 {
    length as f32 * fuel.burn_rate * fuel_throttle(throttle) * upgrade.burn_multiplier()
}

/// Adds one tick's burn to the carried debt and gives the whole mB to drain now and the debt left.
pub fn settle_debt(debt: f32, burn: f32) -> (u32, f32) {
    let total = (debt + burn).max(0.0);
    let whole = total.floor();
    (whole as u32, total - whole)
}

/// A new Burner's valve (`BurnerBlockEntity.valveState`).
pub const BURNER_DEFAULT_VALVE: f32 = 0.2;

/// One tick of the Burner's valve: it opens by `rpm / 5000` and shuts the other way
/// (`valveState = clamp(valveState + getSpeed() / 5000, 0, 1)`).
pub fn valve_step(valve: f32, rpm: f32) -> f32 {
    (valve + rpm / 5000.0).clamp(0.0, 1.0)
}

/// The Burner's heat (`heat`), -1 while it is off: `(max(valve, 4 * signal) + 1)` times the
/// fuel's `burner_multiplier`; `multiplier` 0 means no fuel.
pub fn burner_heat(valve: f32, signal: i32, multiplier: f32) -> f32 {
    let open = valve.max(signal.clamp(0, 15) as f32 * 4.0);
    if multiplier <= 0.0 || open <= 0.0 {
        -1.0
    } else {
        (open + 1.0) * multiplier
    }
}

/// `BurnerBlockEntity.calculateHeatLevel`, as the `blaze` state.
pub fn burner_level(heat: f32) -> &'static str {
    if heat >= 1.8 {
        "seething"
    } else if heat >= 1.4 {
        "kindled"
    } else if heat >= 1.2 {
        "fading"
    } else if heat >= 1.0 {
        "smouldering"
    } else {
        "none"
    }
}

/// Whether the Burner burns 1 mB on this tick: `(int)(tick % (10 / open)) == 0`.
pub fn burner_drains(tick: u32, valve: f32, signal: i32) -> bool {
    let open = valve.max(signal.clamp(0, 15) as f32 * 4.0);
    open > 0.0 && (tick as f32 % (10.0 / open)) < 1.0
}

/// The comparator signal it gives off (`redstoneOutput`).
pub fn burner_redstone_output(heat: f32) -> i32 {
    (heat * 6.0).clamp(0.0, 15.0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuel_figures_are_the_fuel_type_defaults() {
        assert_eq!(DIESEL.speed(EngineKind::Normal), 96.0);
        assert_eq!(DIESEL.strength(EngineKind::Modular), 8192.0);
        assert_eq!(DIESEL.speed(EngineKind::Huge), 224.0);
        assert_eq!(DIESEL.strength(EngineKind::Huge), 16384.0);
        assert_eq!(PLANT_OIL.speed(EngineKind::Normal), 74.0);
        assert_eq!(ETHANOL.speed(EngineKind::Huge), 192.0);
        assert_eq!(GASOLINE.strength(EngineKind::Normal), 4096.0);
        assert_eq!(BIODIESEL.strength(EngineKind::Huge), 12288.0);
        assert_eq!(fuel_of_fluid("createdieselgenerators:diesel"), Some(DIESEL));
        assert_eq!(fuel_of_fluid("createdieselgenerators:crude_oil"), None);
        assert_eq!(fuel_of_fluid("minecraft:lava"), None);
    }

    #[test]
    fn a_diesel_engine_on_diesel_drives_96_rpm_at_64_su_per_rpm() {
        let g = generated(EngineKind::Normal, Some(DIESEL), 1, 1.0, Upgrade::None, true);
        assert_eq!(g, Generated { rpm: 96.0, capacity: 64.0 });
        // Six thousand and some stress units in all.
        assert_eq!(g.rpm * g.capacity, 6144.0);
        // Facing the negative end of its axis turns it the other way round.
        let back = generated(EngineKind::Normal, Some(DIESEL), 1, 1.0, Upgrade::None, false);
        assert_eq!(back.rpm, -96.0);
        assert_eq!(back.capacity, 64.0);
    }

    #[test]
    fn the_throttle_follows_the_redstone_signal() {
        assert_eq!(throttle(0), 1.0);
        assert_eq!(throttle(15), 0.0);
        assert!((throttle(5) - 10.0 / 15.0).abs() < 1e-6);
        let half = generated(EngineKind::Normal, Some(DIESEL), 1, throttle(5), Upgrade::None, true);
        assert!((half.rpm - 64.0).abs() < 1e-3);
        assert_eq!(half.capacity, 64.0);
        let off = generated(EngineKind::Normal, Some(DIESEL), 1, throttle(15), Upgrade::None, true);
        assert_eq!(off, Generated::default());
        assert_eq!(fuel_throttle(0.0), 0.0);
        assert_eq!(fuel_throttle(1.0), 1.0);
        assert_eq!(fuel_throttle(0.5), 0.625);
    }

    #[test]
    fn a_turbocharger_doubles_the_speed_and_keeps_the_stress_per_rpm() {
        let g = generated(EngineKind::Normal, Some(GASOLINE), 1, 1.0, Upgrade::Turbocharger, true);
        assert_eq!(g, Generated { rpm: 192.0, capacity: 4096.0 / 96.0 });
        let silent = generated(EngineKind::Normal, Some(GASOLINE), 1, 1.0, Upgrade::Silencer, true);
        assert_eq!(silent.rpm, 96.0);
        assert!(Upgrade::Turbocharger.fits(EngineKind::Modular));
        assert!(!Upgrade::Turbocharger.fits(EngineKind::Huge));
        assert!(Upgrade::Silencer.fits(EngineKind::Huge));
        assert_eq!(Upgrade::from_id(Upgrade::Turbocharger.id()), Upgrade::Turbocharger);
        assert_eq!(Upgrade::from_id("createdieselgenerators:none"), Upgrade::None);
        assert_eq!(
            Upgrade::from_item("createdieselgenerators:engine_turbocharger"),
            Some(Upgrade::Turbocharger)
        );
    }

    #[test]
    fn a_modular_engine_adds_its_segments_stress_at_one_speed() {
        let one = generated(EngineKind::Modular, Some(DIESEL), 1, 1.0, Upgrade::None, true);
        let four = generated(EngineKind::Modular, Some(DIESEL), 4, 1.0, Upgrade::None, true);
        assert_eq!(one.rpm, 96.0);
        assert_eq!(four.rpm, 96.0);
        assert_eq!(four.capacity, 4.0 * one.capacity);
        assert!((one.capacity - 8192.0 / 96.0).abs() < 1e-3);
        // The burn adds up too.
        let b1 = burn_per_tick(DIESEL, 1, 1.0, Upgrade::None);
        let b4 = burn_per_tick(DIESEL, 4, 1.0, Upgrade::None);
        assert_eq!(b1, 0.05);
        assert!((b4 - 0.2).abs() < 1e-6);
    }

    #[test]
    fn huge_engines_feed_one_shaft_by_the_fastest_and_the_sum() {
        let a = huge_contribution(Some(DIESEL), 1.0).unwrap();
        assert_eq!(a, (16384.0 / 224.0, 224.0));
        let b = huge_contribution(Some(ETHANOL), 1.0).unwrap();
        assert_eq!(b.1, 192.0);
        let shaft = shaft_generated(&[a, b]);
        assert_eq!(shaft.rpm, 224.0);
        assert_eq!(shaft.capacity, a.0 + b.0);
        assert_eq!(huge_contribution(Some(DIESEL), 0.0), None);
        assert_eq!(huge_contribution(None, 1.0), None);
        assert_eq!(shaft_generated(&[]), Generated::default());
        // A throttled engine counts a smaller share of the speed and stress per RPM.
        let t = huge_contribution(Some(DIESEL), throttle(5)).unwrap();
        assert!((t.1 - 224.0 * 10.0 / 15.0).abs() < 1e-3);
    }

    #[test]
    fn the_fuel_debt_drains_one_mb_every_twenty_ticks() {
        let mut debt = 0.0;
        let mut drained = 0;
        for _ in 0..200 {
            let (mb, left) = settle_debt(debt, burn_per_tick(DIESEL, 1, 1.0, Upgrade::None));
            drained += mb;
            debt = left;
        }
        // 0.05 mB a tick: ten mB in ten seconds (floating point may hold the last one back).
        assert!((9..=10).contains(&drained), "{drained}");
    }

    #[test]
    fn the_burner_valve_opens_with_speed_and_sets_the_heat() {
        assert_eq!(valve_step(BURNER_DEFAULT_VALVE, 0.0), 0.2);
        // 256 RPM opens it by 0.0512 a tick, the other way shuts it.
        assert!((valve_step(0.2, 256.0) - 0.2512).abs() < 1e-6);
        assert_eq!(valve_step(0.2, -5000.0), 0.0);
        assert_eq!(valve_step(0.9, 5000.0), 1.0);
        // Full valve on gasoline: (1 + 1) * 1.1.
        assert!((burner_heat(1.0, 0, GASOLINE.burner) - 2.2).abs() < 1e-6);
        assert_eq!(burner_level(burner_heat(1.0, 0, GASOLINE.burner)), "seething");
        // The default valve on diesel is lit but too cool to heat.
        let cool = burner_heat(BURNER_DEFAULT_VALVE, 0, DIESEL.burner);
        assert!((cool - 0.72).abs() < 1e-6);
        assert_eq!(burner_level(cool), "none");
        // Redstone opens it from 4 a signal.
        assert!((burner_heat(0.0, 1, ETHANOL.burner) - 4.5).abs() < 1e-6);
        assert_eq!(burner_heat(0.0, 0, DIESEL.burner), -1.0);
        assert_eq!(burner_heat(1.0, 0, 0.0), -1.0);
        assert_eq!(burner_level(1.0), "smouldering");
        assert_eq!(burner_level(1.2), "fading");
        assert_eq!(burner_level(1.4), "kindled");
        assert_eq!(burner_redstone_output(2.2), 13);
        assert_eq!(burner_redstone_output(-1.0), 0);
        assert_eq!(burner_redstone_output(9.0), 15);
    }

    #[test]
    fn the_burner_burns_a_millibucket_every_ten_over_the_valve_ticks() {
        let burnt = |valve: f32| (1..=100).filter(|t| burner_drains(*t, valve, 0)).count();
        assert_eq!(burnt(1.0), 10);
        assert_eq!(burnt(0.2), 2);
        assert_eq!(burnt(0.0), 0);
        // A signal of 3 opens it past 10: every tick.
        assert!((1..=100).all(|t| burner_drains(t, 0.0, 3)));
    }
}
