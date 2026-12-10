//! The acid battery's electric model, a port of upstream
//! `SimpleBatterySpec.ACID_BATTERY` and `BatteryBlockEntity`'s charge update.
//!
//! The battery is a voltage source whose voltage and internal resistance
//! follow its charge level: nearly 12.7 V at full charge, 11.5 V at empty,
//! with a resistance that grows exponentially as it discharges.

/// Capacity in watt-seconds: 120 Wh times 3600, upstream's default
/// `acidBatteryCapacity`.
pub const ACID_CAPACITY: f64 = 120.0 * 3600.0;
/// Initial charge fraction, upstream's default `acidBatteryInitialCharge`.
pub const ACID_INITIAL_CHARGE: f64 = 0.9;
/// Internal resistance when fully charged, upstream's default
/// `acidBatteryFullChargeInternalResistance`.
pub const ACID_FULL_CHARGE_RESISTANCE: f64 = 0.1;
/// The resistance a deep discharge reaches.
pub const MAX_RESISTANCE: f64 = 10_000.0;

/// `SimpleBatterySpec.ACID_BATTERY`'s voltage: `1.2 * chargeLevel + 11.5`.
pub fn acid_voltage(charge_level: f64) -> f64 {
    1.2 * charge_level + 11.5
}

/// Its internal resistance: `min(10000, exp(-21.18323 * e + 10.58157) + 0.1)`.
pub fn acid_resistance(charge_level: f64) -> f64 {
    (-21.18323 * charge_level + 10.58157)
        .exp()
        .min(MAX_RESISTANCE - ACID_FULL_CHARGE_RESISTANCE)
        + ACID_FULL_CHARGE_RESISTANCE
}

/// The charge level of an energy amount.
pub fn charge_level(energy: f64, capacity: f64) -> f64 {
    if capacity <= 0.0 {
        return 0.0;
    }
    (energy / capacity).clamp(0.0, 1.0)
}

/// `BatteryBlockEntity.electricalTick`'s energy update: the power the source
/// delivers is drawn from the battery. Returns the new energy.
pub fn tick_energy(energy: f64, capacity: f64, source_current: f64, source_voltage: f64) -> f64 {
    // Positive power draws energy, negative recharges.
    let power = -source_current * source_voltage;
    let energy = energy - power * 0.05;
    energy.clamp(0.0, capacity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_battery_has_its_top_voltage() {
        assert!((acid_voltage(1.0) - 12.7).abs() < 1e-9);
        assert!((acid_voltage(0.0) - 11.5).abs() < 1e-9);
        assert!((acid_voltage(0.5) - 12.1).abs() < 1e-9);
    }

    #[test]
    fn a_flat_battery_has_a_huge_resistance() {
        assert!((acid_resistance(0.0) - MAX_RESISTANCE).abs() < 1e-9);
        assert!((acid_resistance(1.0) - ACID_FULL_CHARGE_RESISTANCE).abs() < 1e-4);
        assert!(acid_resistance(0.9) < acid_resistance(0.5));
        assert!(acid_resistance(0.5) < acid_resistance(0.1));
    }

    #[test]
    fn charge_level_is_clamped() {
        assert_eq!(charge_level(-5.0, 100.0), 0.0);
        assert_eq!(charge_level(50.0, 100.0), 0.5);
        assert_eq!(charge_level(500.0, 100.0), 1.0);
        assert_eq!(charge_level(50.0, 0.0), 0.0);
    }

    #[test]
    fn discharging_drains_and_charging_fills() {
        let start = ACID_CAPACITY * 0.5;
        // The coupling's current is positive into its positive terminal, so a
        // delivering source has a negative current: -I * V = 12 W, 0.6 J a tick.
        let drained = tick_energy(start, ACID_CAPACITY, -1.0, 12.0);
        assert!((drained - (start - 0.6)).abs() < 1e-9, "{drained}");
        // Positive current recharges.
        let filled = tick_energy(start, ACID_CAPACITY, 1.0, 12.0);
        assert!((filled - (start + 0.6)).abs() < 1e-9);
        // Never beyond empty or full.
        assert_eq!(tick_energy(0.1, ACID_CAPACITY, -1000.0, 12.0), 0.0);
        assert_eq!(tick_energy(ACID_CAPACITY - 0.1, ACID_CAPACITY, 1000.0, 12.0), ACID_CAPACITY);
    }
}
