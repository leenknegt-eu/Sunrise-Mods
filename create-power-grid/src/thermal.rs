//! How a device warms and overheats, upstream's `ThermalBehaviour`.

use crate::grid::OVERHEAT_TICKS;

/// The figures a device's behaviour is made with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spec {
    /// The coil's resistance, ohms.
    pub resistance: f64,
    pub mass: f64,
    /// Watts lost for each degree above the ambient temperature.
    pub dissipation: f64,
    /// Where it is about to blow up, degrees Celsius.
    pub overheat: f64,
}

pub const HEATING_COIL: Spec =
    Spec { resistance: 25.0, mass: 1.0, dissipation: 60.0 / 600.0, overheat: 600.0 };

pub const BASIN_HEATER: Spec = Spec {
    resistance: 10.0,
    mass: 2.0,
    dissipation: 16_384.0 * 15.0 / 94.24778 / 578.0,
    overheat: 1600.0,
};

/// A device's temperature, and the ticks it rose while above the overheat temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heat {
    pub temperature: f64,
    /// What it had cooled to a tick ago.
    cooled: f64,
    overheat_ticks: i32,
}

impl Heat {
    pub fn at(temperature: f64) -> Self {
        Self { temperature, cooled: temperature, overheat_ticks: 0 }
    }

    /// A temperature as saved, made one a device can have.
    pub fn loaded(temperature: f64, spec: &Spec, ambient: f64) -> Self {
        let temperature = if temperature.is_finite() && temperature >= crate::grid::ABSOLUTE_ZERO {
            temperature.min(spec.overheat + 10.0)
        } else {
            ambient
        };
        Self::at(temperature)
    }

    /// One tick on `power` watts: it cools first and is heated after, so that the temperature
    /// anything reads is the heated one. True when the device blows up.
    pub fn tick(&mut self, spec: &Spec, power: f64, ambient: f64) -> bool {
        let lost = spec.dissipation * (self.temperature - ambient);
        self.temperature -= lost / 20.0 / spec.mass;
        if lost > 0.0 && self.temperature < ambient {
            self.temperature = ambient;
        }
        if !self.temperature.is_finite() {
            *self = Self::at(ambient);
        }
        let rising = self.temperature > self.cooled;
        self.cooled = self.temperature;
        let mut blown = false;
        if self.temperature >= spec.overheat {
            if rising {
                blown = self.overheat_ticks >= OVERHEAT_TICKS;
                self.overheat_ticks = self.overheat_ticks.saturating_add(1);
            } else {
                self.overheat_ticks = 0;
                self.temperature = self.temperature.min(spec.overheat + 10.0);
            }
        }
        if power.is_finite() {
            self.temperature += power / 20.0 / spec.mass;
        }
        blown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(spec: &Spec, power: f64, ticks: u32) -> (f64, bool) {
        let mut heat = Heat::at(20.0);
        let blown = (0..ticks).any(|_| heat.tick(spec, power, 20.0));
        (heat.temperature, blown)
    }

    #[test]
    fn a_device_settles_where_it_loses_what_it_takes() {
        // 40 W over 0.1 W a degree.
        let (temperature, blown) = after(&HEATING_COIL, 40.0, 20_000);
        assert!((temperature - 420.0).abs() < 1.0, "{temperature}");
        assert!(!blown);
        // 80 V on the basin heater's 10 ohms.
        let (temperature, _) = after(&BASIN_HEATER, 80.0 * 80.0 / 10.0, 20_000);
        assert!((temperature - 162.0).abs() < 1.0, "{temperature}");
    }

    #[test]
    fn it_cools_to_the_ambient_temperature_and_no_further() {
        let spec = Spec { dissipation: 1_000.0, ..HEATING_COIL };
        let mut heat = Heat::at(300.0);
        assert!(!heat.tick(&spec, 0.0, 20.0));
        assert_eq!(heat.temperature, 20.0);
    }

    #[test]
    fn it_blows_up_on_the_third_tick_it_rises_past_its_limit() {
        let mut heat = Heat::at(599.0);
        let blown = [(); 6].map(|_| heat.tick(&HEATING_COIL, 200.0, 20.0));
        // It only cools in the first tick, and is past the limit from the second on.
        assert_eq!(blown, [false, false, false, true, true, true]);
        // Switched off in time it stays.
        let mut heat = Heat::at(599.0);
        for power in [200.0, 200.0, 200.0, 0.0] {
            heat.tick(&HEATING_COIL, power, 20.0);
        }
        assert!((0..100).all(|_| !heat.tick(&HEATING_COIL, 0.0, 20.0)));
        assert!(heat.temperature < 610.0);
    }

    #[test]
    fn a_broken_save_is_no_hotter_than_a_device_gets() {
        let loaded = |t| Heat::loaded(t, &HEATING_COIL, 18.0).temperature;
        assert_eq!(loaded(450.0), 450.0);
        assert_eq!(loaded(1e9), 610.0);
        assert_eq!((loaded(f64::NAN), loaded(-400.0)), (18.0, 18.0));
    }
}
