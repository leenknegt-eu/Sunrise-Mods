//! Wire properties and the wire's electric figures, a port of upstream
//! `WireItemEntry` and the parts of `BaseWireEntity` that use it.
//!
//! The entries themselves are a datapack registry (`powergrid:wire_types`)
//! upstream; this port models the entry, not yet the registry that reads the
//! jar's six JSON files.

/// One wire type, upstream `WireItemEntry`.
#[derive(Clone, Debug, PartialEq)]
pub struct WireItemEntry {
    pub resistance_per_item: f64,
    pub items_per_meter: f64,
    pub maximum_length: f64,
    pub thermal_mass: f64,
    pub maximum_current: f64,
    pub horizontal_coefficient: f64,
    pub vertical_coefficient: f64,
    pub wire_thickness: f64,
    pub colorable: bool,
    pub cord: bool,
    pub insulated: bool,
}

impl WireItemEntry {
    /// How many wire items a wire of this length takes:
    /// `ceil(length * itemsPerMeter)`.
    pub fn item_count(&self, length: f64) -> i32 {
        (length * self.items_per_meter).ceil() as i32
    }

    /// A wire's resistance: `resistancePerItem * max(itemCount, 1)`.
    pub fn resistance(&self, item_count: i32) -> f64 {
        self.resistance_per_item * item_count.max(1) as f64
    }

    /// Heat per unit of current squared, `maximumCurrent^2 * resistancePerItem / 150`.
    pub fn dissipation_factor(&self) -> f64 {
        self.maximum_current * self.maximum_current * self.resistance_per_item / 150.0
    }
}

/// The six wire types of the jar's `powergrid:wire_types` registry, by item id.
/// They live here until the port registers that datapack registry.
pub const UPSTREAM_WIRE_TYPES: [(&str, WireItemEntry); 6] = [
    (
        "powergrid:wire",
        WireItemEntry {
            resistance_per_item: 0.0015,
            items_per_meter: 0.5,
            maximum_length: 24.0,
            thermal_mass: 1.0,
            maximum_current: 80.0,
            horizontal_coefficient: 1.01,
            vertical_coefficient: 1.2,
            wire_thickness: 0.0625,
            colorable: false,
            cord: false,
            insulated: false,
        },
    ),
    (
        "powergrid:insulated_copper_wire",
        WireItemEntry {
            resistance_per_item: 0.0015,
            items_per_meter: 0.5,
            maximum_length: 16.0,
            thermal_mass: 1.2,
            maximum_current: 70.0,
            horizontal_coefficient: 1.01,
            vertical_coefficient: 1.2,
            wire_thickness: 0.09375,
            colorable: true,
            cord: false,
            insulated: true,
        },
    ),
    (
        "powergrid:copper_cord",
        WireItemEntry {
            resistance_per_item: 0.0015,
            items_per_meter: 0.5,
            maximum_length: 16.0,
            thermal_mass: 2.0,
            maximum_current: 60.0,
            horizontal_coefficient: 1.005,
            vertical_coefficient: 1.005,
            wire_thickness: 0.125,
            colorable: true,
            cord: true,
            insulated: true,
        },
    ),
    (
        "powergrid:golden_wire",
        WireItemEntry {
            resistance_per_item: 0.003,
            items_per_meter: 0.5,
            maximum_length: 12.0,
            thermal_mass: 0.8,
            maximum_current: 160.0,
            horizontal_coefficient: 1.02,
            vertical_coefficient: 1.4,
            wire_thickness: 0.0625,
            colorable: false,
            cord: false,
            insulated: false,
        },
    ),
    (
        "powergrid:iron_wire",
        WireItemEntry {
            resistance_per_item: 0.005,
            items_per_meter: 0.5,
            maximum_length: 64.0,
            thermal_mass: 2.0,
            maximum_current: 160.0,
            horizontal_coefficient: 1.0075,
            vertical_coefficient: 1.125,
            wire_thickness: 0.125,
            colorable: false,
            cord: false,
            insulated: false,
        },
    ),
    (
        "powergrid:string_light_cord",
        WireItemEntry {
            resistance_per_item: 0.0015,
            items_per_meter: 0.5,
            maximum_length: 16.0,
            thermal_mass: 2.0,
            maximum_current: 60.0,
            horizontal_coefficient: 1.005,
            vertical_coefficient: 1.005,
            wire_thickness: 0.125,
            colorable: false,
            cord: true,
            insulated: true,
        },
    ),
];

/// The wire type of an item id.
pub fn entry_for_item(id: &str) -> Option<WireItemEntry> {
    UPSTREAM_WIRE_TYPES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, entry)| entry.clone())
}

/// The item id of a wire type.
pub fn item_for_entry(entry: &WireItemEntry) -> Option<&'static str> {
    UPSTREAM_WIRE_TYPES
        .iter()
        .find(|(_, candidate)| candidate == entry)
        .map(|(name, _)| *name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> WireItemEntry {
        WireItemEntry {
            resistance_per_item: 0.0015,
            items_per_meter: 0.5,
            maximum_length: 16.0,
            thermal_mass: 2.0,
            maximum_current: 60.0,
            horizontal_coefficient: 1.005,
            vertical_coefficient: 1.005,
            wire_thickness: 0.125,
            colorable: true,
            cord: true,
            insulated: true,
        }
    }

    #[test]
    fn item_count_rounds_up() {
        assert_eq!(entry().item_count(0.0), 0);
        assert_eq!(entry().item_count(1.0), 1);
        assert_eq!(entry().item_count(3.0), 2);
        assert_eq!(entry().item_count(10.0), 5);
    }

    #[test]
    fn resistance_counts_at_least_one_item() {
        assert_eq!(entry().resistance(0), 0.0015);
        assert_eq!(entry().resistance(10), 0.015);
    }

    #[test]
    fn dissipation_scales_with_current_and_resistance() {
        let e = entry();
        assert!((e.dissipation_factor() - 60.0 * 60.0 * 0.0015 / 150.0).abs() < 1e-12);
        let more_resistive = WireItemEntry {
            resistance_per_item: 0.003,
            ..entry()
        };
        assert!(more_resistive.dissipation_factor() > e.dissipation_factor());
    }
}
