//! The settings of the electric devices, ported from upstream's value
//! behaviours and menus: the resistor's exponential value, the creative
//! source's signed value, the meter ranges, the fuse rating and the energy
//! meter's counter.
//!
//! Upstream edits these through Create's value boxes and the energy meter's menu. So does the
//! port for the boxes of one row ([`Setting`]); the creative source, whose board has four, the
//! constant speed motor, which `create::api::settings` refuses for its kinetic part, and the
//! energy meter have a Sunrise mod menu whose data slots carry the same values. This module is the pure logic both sides share: an
//! index to a physical value, a range to a meter resistance, and the energy
//! meter's accumulation and rollover. The NBT keys are upstream's,
//! `ScrollValueBehaviour.write`'s `ScrollValue` and the energy meter's own.

use mod_api::{Compound, Tag};

/// Create's `ScrollValueBehaviour` save key.
pub const SCROLL_VALUE: &str = "ScrollValue";
/// `EnergyMeterBlockEntity`'s saved energy.
pub const ENERGY: &str = "Energy";
/// `EnergyMeterBlockEntity`'s Wh display flag.
pub const WH: &str = "Wh";
/// `FuseHolderBlockEntity`'s saved `FuseState` ordinal.
pub const FUSE_STATE: &str = "State";

/// A number in a compound, as `CompoundTag.getInt` / `getDouble` read it.
pub fn number(data: &Compound, key: &str) -> Option<f64> {
    match data.get(&key.into())? {
        Tag::Byte(value) => Some(f64::from(*value)),
        Tag::Short(value) => Some(f64::from(*value)),
        Tag::Int(value) => Some(f64::from(*value)),
        Tag::Long(value) => Some(*value as f64),
        Tag::Float(bits) => Some(f64::from(f32::from_bits(*bits))),
        Tag::Double(bits) => Some(f64::from_bits(*bits)),
        _ => None,
    }
}

/// An integer in a compound, Java's `Number.intValue` of [`number`].
pub fn int(data: &Compound, key: &str) -> Option<i32> {
    number(data, key).map(|value| value as i32)
}

/// A boolean in a compound, `CompoundTag.getBoolean`: any number is true when
/// nonzero, a missing key is false.
pub fn boolean(data: &Compound, key: &str) -> bool {
    int(data, key).is_some_and(|value| value != 0)
}

#[cfg(test)]
pub fn put_int(data: &mut Compound, key: &str, value: i32) {
    data.insert(key.into(), Tag::Int(value));
}

#[cfg(test)]
pub fn put_double(data: &mut Compound, key: &str, value: f64) {
    data.insert(key.into(), Tag::Double(value.to_bits()));
}

#[cfg(test)]
pub fn put_boolean(data: &mut Compound, key: &str, value: bool) {
    data.insert(key.into(), Tag::Byte(i8::from(value)));
}

// ---------------------------------------------------------------------------
// Resistor (`ResistorValueBehaviour`)
// ---------------------------------------------------------------------------

/// `ResistorValueBehaviour`'s minimum decade offset.
pub const RESISTOR_MIN_OFFSET: i32 = 1;
/// `ResistorValueBehaviour`'s maximum index (`between(0, 45)`).
pub const RESISTOR_MAX: i32 = 45;

/// `ResistorValueBehaviour.exponentialValue`: `(value % 9 + 1) * 10^(value / 9 - minOffset)`.
pub fn exponential_value(min_offset: i32, value: i32) -> f64 {
    let mantissa = value % 9 + 1;
    let power = 10f64.powi(value / 9 - min_offset);
    f64::from(mantissa) * power
}

/// The resistance an index selects.
pub fn resistor_value(index: i32) -> f64 {
    exponential_value(RESISTOR_MIN_OFFSET, index.clamp(0, RESISTOR_MAX))
}

// ---------------------------------------------------------------------------
// Creative source (`CreativeSourceValueBehaviour`)
// ---------------------------------------------------------------------------

/// The scroll range, `between(-500, 500)`.
pub const CREATIVE_MIN: i32 = -500;
pub const CREATIVE_MAX: i32 = 500;

/// `processValue`: past 250 the value jumps by 100 a step, in both directions.
/// Java int arithmetic wraps, so a corrupted saved index does not panic.
pub fn creative_process_value(value: i32) -> i32 {
    if value > 250 {
        value.wrapping_sub(250).wrapping_mul(100)
    } else if value < -250 {
        value.wrapping_add(250).wrapping_mul(100)
    } else {
        value
    }
}

/// The physical voltage for a scroll index and the block's multiplier
/// (1 for the voltage source, 0.1 for the current source).
pub fn creative_value(value: i32, multiplier: f64) -> f64 {
    f64::from(creative_process_value(value)) * multiplier
}

/// `setValueSettings`: a board row and column to a scroll index. `None` for
/// an unknown row.
#[cfg(test)]
pub fn creative_from_settings(row: i32, value: i32) -> Option<i32> {
    let value = value.max(0);
    if value == 0 {
        return Some(0);
    }
    Some(match row {
        0 => value + 250,
        1 => value,
        2 => -value,
        3 => -value - 250,
        _ => return None,
    })
}

/// The board row and column a scroll index shows, the inverse of
/// [`creative_from_settings`].
#[cfg(test)]
pub fn creative_settings(value: i32) -> (i32, i32) {
    if value > 250 {
        (0, value - 250)
    } else if value < -250 {
        (3, -value - 250)
    } else if value < 0 {
        (2, -value)
    } else {
        (1, value)
    }
}

// ---------------------------------------------------------------------------
// Gauges (`GaugeValueBehaviour`)
// ---------------------------------------------------------------------------

/// Which gauge a range belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gauge {
    Current,
    Voltage,
    Power,
}

impl Gauge {
    /// The maximum values of `MAX_VALUES`, in board order.
    pub fn ranges(self) -> [f64; 4] {
        match self {
            Gauge::Current => [0.02, 0.2, 2.0, 20.0],
            Gauge::Voltage => [2.0, 20.0, 200.0, 2000.0],
            Gauge::Power => [20.0, 200.0, 2000.0, 20000.0],
        }
    }

    /// The unit suffix the range is shown with.
    pub fn unit(self) -> crate::units::Unit {
        match self {
            Gauge::Current => crate::units::Unit::Current,
            Gauge::Voltage => crate::units::Unit::Voltage,
            Gauge::Power => crate::units::Unit::Power,
        }
    }

    pub fn max_value(self, range: i32) -> f64 {
        self.ranges()[range.clamp(0, 3) as usize]
    }

    /// The series wire's resistance: a fixed 0.05 for the current and power
    /// gauges, the selected range's resistance for the voltage gauge.
    pub fn series_resistance(self, range: i32) -> f64 {
        match self {
            Gauge::Current => 0.05,
            Gauge::Voltage => VOLTAGE_RANGE_RESISTANCES[range.clamp(0, 3) as usize],
            Gauge::Power => 0.05,
        }
    }

    /// The shunt's resistance for the power gauge: `shunt_range_*`.
    pub fn shunt_resistance(self, range: i32) -> Option<f64> {
        match self {
            Gauge::Power => Some(POWER_SHUNT_RESISTANCES[range.clamp(0, 3) as usize]),
            _ => None,
        }
    }
}

/// `voltage_gauge`'s `range_2v` … `range_2kv` config defaults.
pub const VOLTAGE_RANGE_RESISTANCES: [f64; 4] = [20_000.0, 200_000.0, 2_000_000.0, 20_000_000.0];
/// `power_gauge`'s `shunt_range_20w` … `shunt_range_20kw` config defaults.
pub const POWER_SHUNT_RESISTANCES: [f64; 4] = [200_000.0, 2_000_000.0, 20_000_000.0, 20_000_000.0];

// ---------------------------------------------------------------------------
// Fuse holder
// ---------------------------------------------------------------------------

/// `ScrollValueBehaviour.between(1, 100)`.
pub const FUSE_MIN: i32 = 1;
pub const FUSE_MAX: i32 = 100;
/// The explicit default of 10 A.
pub const FUSE_DEFAULT: i32 = 10;
/// The fuse wire's resistance, `CResistance` 0.2.
pub const FUSE_RESISTANCE: f64 = 0.2;

/// Upstream's `FuseState` ordinals: OPEN, CLOSED, BLOWN.
pub const FUSE_OPEN: i32 = 0;
pub const FUSE_CLOSED: i32 = 1;
pub const FUSE_BLOWN: i32 = 2;

pub fn fuse_state_name(state: i32) -> &'static str {
    match state {
        FUSE_OPEN => "open",
        FUSE_BLOWN => "blown",
        _ => "closed",
    }
}

pub fn fuse_state_from_name(name: &str) -> i32 {
    match name {
        "open" => FUSE_OPEN,
        "blown" => FUSE_BLOWN,
        _ => FUSE_CLOSED,
    }
}

// ---------------------------------------------------------------------------
// Value boxes
// ---------------------------------------------------------------------------

/// The gauges, by block.
pub const GAUGES: [(&str, Gauge); 3] = [
    ("powergrid:current_gauge", Gauge::Current),
    ("powergrid:voltage_gauge", Gauge::Voltage),
    ("powergrid:power_gauge", Gauge::Power),
];

/// A setting on one of Create's value boxes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Setting {
    Resistance,
    Range(Gauge),
    FuseRating,
}

impl Setting {
    pub fn of_block(block: &str) -> Option<Self> {
        Some(match block {
            "powergrid:power_resistor" => Setting::Resistance,
            "powergrid:fuse_holder" => Setting::FuseRating,
            block => Setting::Range(GAUGES.iter().find(|(id, _)| *id == block)?.1),
        })
    }

    /// The least, the most and what a new block has.
    pub fn bounds(self) -> (i32, i32, i32) {
        match self {
            Setting::Resistance => (0, RESISTOR_MAX, 0),
            Setting::Range(_) => (0, 3, 0),
            Setting::FuseRating => (FUSE_MIN, FUSE_MAX, FUSE_DEFAULT),
        }
    }

    /// The setting a block entity saved.
    pub fn read(self, data: &Compound) -> i32 {
        let (min, max, default) = self.bounds();
        int(data, SCROLL_VALUE).unwrap_or(default).clamp(min, max)
    }

    /// How a value is shown on the box.
    pub fn text(self, value: i32) -> String {
        match self {
            Setting::Resistance => precise(resistor_value(value)),
            Setting::Range(gauge) => {
                let unit = match gauge {
                    Gauge::Current => "A",
                    Gauge::Voltage => "V",
                    Gauge::Power => "W",
                };
                format!("{} {unit}", precise(gauge.max_value(value)))
            }
            Setting::FuseRating => value.to_string(),
        }
    }

    /// Gives the device in the grid the value just set.
    pub fn apply(self, grid: &mut crate::grid::WorldGrid, pos: [i32; 3], value: i32) {
        match self {
            Setting::Resistance => grid.set_device_resistance(pos, resistor_value(value)),
            Setting::Range(Gauge::Voltage) => {
                grid.set_device_resistance(pos, Gauge::Voltage.series_resistance(value));
            }
            // It only changes what the current gauge shows.
            Setting::Range(Gauge::Current) => {}
            Setting::Range(Gauge::Power) => {
                if let Some(shunt) = Gauge::Power.shunt_resistance(value) {
                    grid.set_device_shunt(pos, shunt);
                }
            }
            Setting::FuseRating => grid.set_fuse_rating(pos, f64::from(value)),
        }
    }
}

/// A number with at most three decimals and commas between the thousands.
fn precise(value: f64) -> String {
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (whole, rest) = text.split_at(text.find('.').unwrap_or(text.len()));
    let mut out = String::new();
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out + rest
}

/// Puts the value boxes on their blocks, each with a block entity type of its own.
#[cfg(not(test))]
pub fn register_boxes(r: &mut dyn mod_api::Registrar, kinds: &[(&'static str, mod_api::BlockEntityTypeKey)]) {
    use create::api::settings::{ScrollValueSpec, ValueBoxPlacement, ValueChange, ValueQuery, register_scroll_value};
    use mod_api::Direction;

    fn on_back(side: Direction, q: &ValueQuery<'_>) -> bool {
        q.property("facing").and_then(crate::create_kinetics::parse_direction).map(Direction::opposite)
            == Some(side)
    }
    fn change<const KIND: u8>(change: &mut ValueChange<'_>) {
        let setting = match KIND {
            0 => Setting::Resistance,
            1 => Setting::Range(Gauge::Current),
            2 => Setting::Range(Gauge::Voltage),
            3 => Setting::Range(Gauge::Power),
            _ => Setting::FuseRating,
        };
        let (pos, value) = (change.pos(), change.new_value());
        crate::device::grid(change.level().dimension(), |grid| setting.apply(grid, pos, value));
    }

    for (block, kind) in kinds {
        let Some(setting) = Setting::of_block(block) else {
            continue;
        };
        let (min, max, default) = setting.bounds();
        let placement = |z: f64, side: fn(Direction, &ValueQuery<'_>) -> bool| {
            ValueBoxPlacement::centred().with_south_offset([0.5, 0.5, z / 16.0]).with_side_active(side)
        };
        let on_top = || placement(13.5, |side, _| side == Direction::Up);
        let spec = |label: &'static str| ScrollValueSpec::new(label, min, max, default, 1);
        let spec = match setting {
            Setting::Resistance => spec("Resistance")
                .with_milestone(9)
                .with_formatter(|value| Setting::Resistance.text(value))
                .with_placement(placement(7.6, on_back))
                .with_on_change(change::<0>),
            Setting::Range(Gauge::Current) => spec("Maximum current")
                .with_milestone(1)
                .with_formatter(|value| Setting::Range(Gauge::Current).text(value))
                .with_placement(on_top())
                .with_on_change(change::<1>),
            Setting::Range(Gauge::Voltage) => spec("Maximum voltage")
                .with_milestone(1)
                .with_formatter(|value| Setting::Range(Gauge::Voltage).text(value))
                .with_placement(on_top())
                .with_on_change(change::<2>),
            Setting::Range(Gauge::Power) => spec("Maximum power")
                .with_milestone(1)
                .with_formatter(|value| Setting::Range(Gauge::Power).text(value))
                .with_placement(on_top())
                .with_on_change(change::<3>),
            Setting::FuseRating => spec("Max current")
                .with_milestone(10)
                .with_formatter(|value| Setting::FuseRating.text(value))
                .with_placement(placement(5.0, on_back))
                .with_on_change(change::<4>),
        };
        if let Err(e) = register_scroll_value(r, block, kind, spec) {
            eprintln!("powergrid: the value box of {block} was refused: {e}");
        }
    }
}

// ---------------------------------------------------------------------------
// Energy meter
// ---------------------------------------------------------------------------

/// `series` config default.
pub const ENERGY_METER_SERIES: f64 = 0.025;
/// `shunt` config default.
pub const ENERGY_METER_SHUNT: f64 = 2_000_000.0;
/// The counter rolls over at 100 kW·h.
pub const ENERGY_ROLLOVER: f64 = 100_000.0;

/// `EnergyMeterBlockEntity.tick`: `energy += I * V * 0.05 / (Wh ? 3600 : 3600000)`.
///
/// The divisor is the unit the counter shows: watt-hours when `wh`, else
/// kilowatt-hours, so the stored number changes unit with the display flag, as
/// upstream's does.
pub fn energy_meter_step(energy: f64, current: f64, voltage: f64, wh: bool) -> f64 {
    energy + current * voltage * 0.05 / if wh { 3600.0 } else { 3_600_000.0 }
}

/// `EnergyMeterBlockEntity.tick`'s rollover: keep the counter in `0..=100000`,
/// moving `last` with it so the dials do not jump. Returns whether it wrapped
/// (upstream awards an advancement).
pub fn energy_meter_wrap(energy: &mut f64, last: &mut f64) -> bool {
    let mut wrapped = false;
    if *energy < 0.0 {
        *last += ENERGY_ROLLOVER;
        *energy += ENERGY_ROLLOVER;
        wrapped = true;
    }
    if *energy > ENERGY_ROLLOVER {
        *last -= ENERGY_ROLLOVER;
        *energy -= ENERGY_ROLLOVER;
        wrapped = true;
    }
    wrapped
}

// ---------------------------------------------------------------------------
// Data slots
// ---------------------------------------------------------------------------

/// A 32-bit value as two menu data slots, each within vanilla's signed short
/// wire range for block-backed menus. Base 1000 holds values to 32 million.
pub const DATA_BASE: i32 = 1000;

pub fn split_data(value: i32) -> [i32; 2] {
    [value / DATA_BASE, value % DATA_BASE]
}

pub fn join_data(high: i32, low: i32) -> i32 {
    high * DATA_BASE + low
}

/// The counter in deci-units, as two data slots.
pub fn energy_data(energy: f64) -> [i32; 2] {
    split_data((energy * 10.0).round() as i32)
}

/// The counter back from two data slots.
pub fn energy_from_data(high: i32, low: i32) -> f64 {
    f64::from(join_data(high, low)) / 10.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resistor_values_are_decades_of_one_to_nine() {
        assert!((resistor_value(0) - 0.1).abs() < 1e-12);
        assert!((resistor_value(8) - 0.9).abs() < 1e-12);
        assert!((resistor_value(9) - 1.0).abs() < 1e-12);
        assert!((resistor_value(17) - 9.0).abs() < 1e-9);
        assert!((resistor_value(18) - 10.0).abs() < 1e-9);
        assert!((resistor_value(44) - 9000.0).abs() < 1e-6);
        assert!((resistor_value(45) - 10_000.0).abs() < 1e-6);
        // Out of range clamps to the board.
        assert_eq!(resistor_value(-1), resistor_value(0));
        assert_eq!(resistor_value(46), resistor_value(45));
    }

    #[test]
    fn creative_values_jump_past_the_axis() {
        assert_eq!(creative_process_value(0), 0);
        assert_eq!(creative_process_value(250), 250);
        assert_eq!(creative_process_value(251), 100);
        assert_eq!(creative_process_value(-250), -250);
        assert_eq!(creative_process_value(-251), -100);
        assert_eq!(creative_process_value(500), 25_000);
        assert_eq!(creative_process_value(-500), -25_000);
        // The current source scales by 0.1.
        assert!((creative_value(300, 0.1) - 500.0).abs() < 1e-9);
    }

    #[test]
    fn a_malformed_creative_index_wraps_instead_of_panicking() {
        // Java's int arithmetic wraps; a corrupted ScrollValue must not panic
        // a debug build.
        assert_eq!(
            creative_process_value(i32::MAX),
            i32::MAX.wrapping_sub(250).wrapping_mul(100)
        );
        assert_eq!(
            creative_process_value(i32::MIN),
            i32::MIN.wrapping_add(250).wrapping_mul(100)
        );
    }

    #[test]
    fn creative_boards_round_trip() {
        for (row, value) in [(0, 30), (1, 120), (2, 40), (3, 90)] {
            let scroll = creative_from_settings(row, value).unwrap();
            assert_eq!(creative_settings(scroll), (row, value), "{scroll}");
        }
        // Zero clears whatever row was picked.
        assert_eq!(creative_from_settings(2, 0), Some(0));
        assert_eq!(creative_from_settings(4, 10), None);
    }

    #[test]
    fn gauge_ranges_are_upstreams() {
        assert_eq!(Gauge::Current.ranges(), [0.02, 0.2, 2.0, 20.0]);
        assert_eq!(Gauge::Voltage.ranges(), [2.0, 20.0, 200.0, 2000.0]);
        assert_eq!(Gauge::Power.ranges(), [20.0, 200.0, 2000.0, 20000.0]);
        assert_eq!(Gauge::Voltage.series_resistance(0), 20_000.0);
        assert_eq!(Gauge::Voltage.series_resistance(3), 20_000_000.0);
        assert_eq!(Gauge::Current.series_resistance(3), 0.05);
        assert_eq!(Gauge::Power.shunt_resistance(0), Some(200_000.0));
        assert_eq!(Gauge::Power.shunt_resistance(3), Some(20_000_000.0));
        assert_eq!(Gauge::Current.shunt_resistance(0), None);
    }

    #[test]
    fn a_saved_setting_is_held_to_its_box() {
        let mut data = Compound::new();
        assert_eq!(Setting::FuseRating.read(&data), FUSE_DEFAULT);
        put_int(&mut data, SCROLL_VALUE, 250);
        assert_eq!(Setting::FuseRating.read(&data), FUSE_MAX);
        assert_eq!(Setting::Range(Gauge::Power).read(&data), 3);
        put_int(&mut data, SCROLL_VALUE, -4);
        assert_eq!(Setting::FuseRating.read(&data), FUSE_MIN);
        assert_eq!(Setting::Resistance.read(&data), 0);
    }

    #[test]
    fn a_box_shows_its_value_and_unit() {
        let shown = [0, 9, 27, 45].map(|value| Setting::Resistance.text(value));
        assert_eq!(shown, ["0.1", "1", "100", "10,000"]);
        assert_eq!(Setting::Range(Gauge::Current).text(0), "0.02 A");
        assert_eq!(Setting::Range(Gauge::Voltage).text(3), "2,000 V");
        assert_eq!(Setting::Range(Gauge::Power).text(1), "200 W");
        assert_eq!(Setting::FuseRating.text(10), "10");
        assert_eq!(Setting::of_block("powergrid:power_gauge"), Some(Setting::Range(Gauge::Power)));
        assert_eq!(Setting::of_block("powergrid:battery"), None);
    }

    #[test]
    fn a_value_set_on_a_box_reaches_the_device() {
        use crate::grid::{DeviceKind, WorldGrid};
        let at = [0, 0, 0];
        let set = |kind: DeviceKind, setting: Setting, value| {
            let mut grid = WorldGrid::new();
            grid.register_device(at, kind);
            setting.apply(&mut grid, at, value);
            grid.device(at).unwrap().kind.clone()
        };
        assert_eq!(
            set(DeviceKind::Resistor { resistance: 0.1 }, Setting::Resistance, 18),
            DeviceKind::Resistor { resistance: 10.0 }
        );
        assert_eq!(
            set(DeviceKind::Resistor { resistance: 20_000.0 }, Setting::Range(Gauge::Voltage), 1),
            DeviceKind::Resistor { resistance: 200_000.0 }
        );
        assert_eq!(
            set(DeviceKind::PowerMeter { series: 0.05, shunt: 200_000.0 }, Setting::Range(Gauge::Power), 1),
            DeviceKind::PowerMeter { series: 0.05, shunt: 2_000_000.0 }
        );
        assert_eq!(
            set(DeviceKind::Fuse { resistance: 0.2, max_current: 10.0 }, Setting::FuseRating, 25),
            DeviceKind::Fuse { resistance: 0.2, max_current: 25.0 }
        );
    }

    #[test]
    fn the_fuse_starts_at_ten_amps() {
        assert_eq!(FUSE_DEFAULT.clamp(FUSE_MIN, FUSE_MAX), 10);
        assert_eq!(fuse_state_name(FUSE_CLOSED), "closed");
        assert_eq!(fuse_state_name(FUSE_OPEN), "open");
        assert_eq!(fuse_state_name(FUSE_BLOWN), "blown");
        assert_eq!(fuse_state_from_name("blown"), FUSE_BLOWN);
        assert_eq!(fuse_state_from_name("closed"), FUSE_CLOSED);
    }

    #[test]
    fn energy_counts_in_the_shown_unit() {
        // 1 A through 12 V for one tick is 0.6 W·s. In kWh:
        let kwh = energy_meter_step(0.0, 1.0, 12.0, false);
        assert!((kwh - 0.6 / 3_600_000.0).abs() < 1e-15, "{kwh}");
        // In Wh, a thousandth of that.
        let wh = energy_meter_step(0.0, 1.0, 12.0, true);
        assert!((wh - 0.6 / 3600.0).abs() < 1e-12, "{wh}");
    }

    #[test]
    fn energy_rolls_over_at_a_hundred_thousand() {
        let mut energy = 100_001.0;
        let mut last = 99_999.0;
        assert!(energy_meter_wrap(&mut energy, &mut last));
        assert!((energy - 1.0).abs() < 1e-9);
        assert!((last - (-1.0)).abs() < 1e-9);
        // A reversed meter below zero goes the other way.
        let mut energy = -2.0;
        let mut last = 3.0;
        assert!(energy_meter_wrap(&mut energy, &mut last));
        assert!((energy - 99_998.0).abs() < 1e-9);
        assert!((last - 100_003.0).abs() < 1e-9);
        // Nothing to do in range.
        let mut energy = 50.0;
        let mut last = 40.0;
        assert!(!energy_meter_wrap(&mut energy, &mut last));
    }

    #[test]
    fn data_slots_round_trip() {
        for value in [0, 1, 999, 1000, 1_000_000, 4_320_000, -1, -1000, -1_000_000] {
            let [high, low] = split_data(value);
            assert!(high.abs() <= i32::from(i16::MAX), "{value}: {high}");
            assert!(low.abs() <= i32::from(i16::MAX), "{value}: {low}");
            assert_eq!(join_data(high, low), value);
        }
        let energy = 98_765.4;
        let [high, low] = energy_data(energy);
        assert!((energy_from_data(high, low) - energy).abs() < 0.05);
    }

    #[test]
    fn nbt_numbers_read_like_java() {
        let mut data = Compound::new();
        put_int(&mut data, "ScrollValue", 7);
        assert_eq!(int(&data, "ScrollValue"), Some(7));
        put_double(&mut data, "Energy", 1.5);
        assert_eq!(number(&data, "Energy"), Some(1.5));
        put_boolean(&mut data, "Wh", true);
        assert!(boolean(&data, "Wh"));
        assert!(!boolean(&data, "missing"));
        // A float, as an older save wrote it.
        data.insert("F".into(), Tag::Float(2.5f32.to_bits()));
        assert_eq!(number(&data, "F"), Some(2.5));
    }
}
