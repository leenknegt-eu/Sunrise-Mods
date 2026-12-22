//! The basin heater, a port of upstream `BasinHeaterBlockEntity`:
//! a two-terminal heating coil whose temperature sets a `blaze` heat level,
//! and whose heat Create's boilers read through `create::api::boiler`.

#[cfg(not(test))]
use create::api::boiler::HeaterQuery;

/// `BoilerHeater.NO_HEAT` (-1), kept local so the pure functions build without the game.
pub const NO_HEAT: f32 = -1.0;

/// Temperature below which the heater gives no heat (`HeatLevel.NONE`).
pub const NONE_BELOW: f64 = 300.0;
/// Temperature from which it is kindled (`HeatLevel.KINDLED`).
pub const KINDLED_FROM: f64 = 600.0;
/// Temperature from which it is seething (`HeatLevel.SEETHING`).
pub const SEETHING_FROM: f64 = 1200.0;

/// `BasinHeaterBlockEntity.setState`'s thresholds, as the `blaze` property.
pub fn heat_level(temperature: f64) -> &'static str {
    if temperature < NONE_BELOW {
        "none"
    } else if temperature < KINDLED_FROM {
        "fading"
    } else if temperature < SEETHING_FROM {
        "kindled"
    } else {
        "seething"
    }
}

/// `BasinHeaterBlockEntity.boilerHeater` for a `blaze` value: seething gives 2,
/// kindled 1, and anything under kindled (fading, smouldering, none) no heat.
pub fn heat_for_level(level: &str) -> f32 {
    match level {
        "seething" => 2.0,
        "kindled" => 1.0,
        _ => NO_HEAT,
    }
}

/// The heat of a temperature: `heat_for_level` of the `blaze` level it sets.
pub fn boiler_heat(temperature: f64) -> f32 {
    heat_for_level(heat_level(temperature))
}

/// The heater function Create asks under a boiler: the block's `blaze` property
/// decides, as upstream reads the block state. The block entity keeps that property
/// in step with its temperature.
#[cfg(not(test))]
pub fn heater(query: &HeaterQuery<'_>) -> f32 {
    heat_for_level(query.property("blaze").unwrap_or("none"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heat_levels_follow_upstreams_thresholds() {
        assert_eq!(heat_level(20.0), "none");
        assert_eq!(heat_level(299.9), "none");
        assert_eq!(heat_level(300.0), "fading");
        assert_eq!(heat_level(599.9), "fading");
        assert_eq!(heat_level(600.0), "kindled");
        assert_eq!(heat_level(1199.9), "kindled");
        assert_eq!(heat_level(1200.0), "seething");
    }

    #[test]
    fn boiler_heat_follows_the_blaze_levels() {
        assert_eq!(boiler_heat(0.0), NO_HEAT);
        // Fading is not kindled: upstream gives it no heat, not passive heat.
        assert_eq!(boiler_heat(599.0), NO_HEAT);
        assert_eq!(boiler_heat(600.0), 1.0);
        assert_eq!(boiler_heat(1199.0), 1.0);
        assert_eq!(boiler_heat(1200.0), 2.0);
    }

    #[test]
    fn only_kindled_and_seething_heat() {
        assert_eq!(heat_for_level("none"), NO_HEAT);
        assert_eq!(heat_for_level("smouldering"), NO_HEAT);
        assert_eq!(heat_for_level("fading"), NO_HEAT);
        assert_eq!(heat_for_level("kindled"), 1.0);
        assert_eq!(heat_for_level("seething"), 2.0);
        // An unknown value is no heat, never passive heat.
        assert_eq!(heat_for_level("unknown"), NO_HEAT);
        assert!(NO_HEAT < 0.0, "NO_HEAT must be negative");
    }
}
