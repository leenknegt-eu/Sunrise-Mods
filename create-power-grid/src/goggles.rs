//! Goggle tooltip lines (`IHaveGoggleInformation.addToGoggleTooltip`) through
//! `create::api::goggles`, for the ported devices that have them upstream: the creative voltage
//! source (`CreativeSourceBlockEntity`) and the current, voltage and power gauges
//! (`GaugeBlockEntity` and its subclasses, with `CustomDisplayBehaviour.format`'s default
//! equation).
//!
//! The server puts each device's reading in its block entity's client data as one-shot update
//! fields (`device.rs`); the client builds the lines from that data alone. Building the lines is
//! plain code, tested here; the registration with Create is built only outside tests.

use crate::settings::Gauge;
use crate::units::Unit;
use mod_api::text::TextStyle;
use mod_api::{Compound, Tag, Text};

/// Client data keys of a reading.
pub const VALUE: &str = "GoggleValue";
pub const CURRENT: &str = "GoggleCurrent";
pub const MAX: &str = "GoggleMax";

/// The blocks with goggle lines, and what they show.
pub const BLOCKS: [&str; 5] = [
    "powergrid:creative_voltage_source",
    "powergrid:current_gauge",
    "powergrid:voltage_gauge",
    "powergrid:power_gauge",
    crate::heating_coil::BLOCK,
];

/// What a device shows in goggles.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reading {
    /// The source's voltage (positive minus negative terminal) and its current.
    CreativeSource { voltage: f32, current: f32 },
    /// A gauge's `getValue` and its range's `maxValue`.
    Gauge { gauge: Gauge, value: f32, max: f32 },
    /// A heating coil's temperature.
    Coil { temperature: f32 },
}

/// The gauge a block is, if it is one.
pub fn gauge_of(block: &str) -> Option<Gauge> {
    crate::settings::GAUGES.iter().find(|(id, _)| *id == block).map(|(_, gauge)| *gauge)
}

impl Reading {
    /// The client data fields that carry the reading.
    pub fn fields(self) -> Compound {
        let float = |value: f32| Tag::Float(value.to_bits());
        let mut fields = Compound::new();
        match self {
            Reading::CreativeSource { voltage, current } => {
                fields.insert(VALUE.into(), float(voltage));
                fields.insert(CURRENT.into(), float(current));
            }
            Reading::Gauge { value, max, .. } => {
                fields.insert(VALUE.into(), float(value));
                fields.insert(MAX.into(), float(max));
            }
            Reading::Coil { temperature } => {
                fields.insert(VALUE.into(), float(temperature));
            }
        }
        fields
    }

    /// The figures, to tell whether a new reading is worth sending.
    pub fn figures(self) -> [f32; 2] {
        match self {
            Reading::CreativeSource { voltage, current } => [voltage, current],
            Reading::Gauge { value, max, .. } => [value, max],
            Reading::Coil { temperature } => [temperature, 0.0],
        }
    }

    /// The reading `block`'s client data carries. An electric figure the server has not sent yet
    /// reads 0; a temperature isn't known until then.
    pub fn from_data(block: &str, data: &Compound) -> Option<Reading> {
        let float = |key: &str| match data.get(&key.into()) {
            Some(Tag::Float(bits)) => f32::from_bits(*bits),
            _ => 0.0,
        };
        if block == "powergrid:creative_voltage_source" {
            return Some(Reading::CreativeSource { voltage: float(VALUE), current: float(CURRENT) });
        }
        if block == crate::heating_coil::BLOCK {
            let Some(Tag::Float(bits)) = data.get(&VALUE.into()) else {
                return None;
            };
            return Some(Reading::Coil { temperature: f32::from_bits(*bits) });
        }
        let gauge = gauge_of(block)?;
        let max = match data.get(&MAX.into()) {
            Some(Tag::Float(bits)) => f32::from_bits(*bits),
            _ => gauge.ranges()[0] as f32,
        };
        Some(Reading::Gauge { gauge, value: float(VALUE), max })
    }

    /// The goggle lines, each before `for_goggles`'s indent: (indent, text).
    pub fn lines(self) -> Vec<(u8, Text)> {
        match self {
            Reading::CreativeSource { voltage, current } => vec![
                (0, translate("powergrid.gui.creative_source.info_header")),
                (0, styled(translate("powergrid.gui.creative_source.voltage"), "gray")),
                (1, styled(Text::literal(format!("{voltage:.2} ")).append(unit(Unit::Voltage)), "blue")),
                (0, styled(translate("powergrid.gui.creative_source.current"), "gray")),
                (1, styled(Text::literal(format!("{current:.2} ")).append(unit(Unit::Current)), "green")),
            ],
            Reading::Coil { temperature } => vec![
                (0, translate("powergrid.gui.heater.info_header")),
                (0, styled(translate("powergrid.gui.heater.title"), "gray")),
                (
                    1,
                    styled(
                        Text::literal(format!("{temperature:.2} ")).append(unit(Unit::Temperature)),
                        coil_color(temperature),
                    ),
                ),
            ],
            Reading::Gauge { gauge, value, max } => {
                let title = match gauge {
                    Gauge::Current => "powergrid.gui.current_meter.title",
                    Gauge::Voltage => "powergrid.gui.voltage_meter.title",
                    Gauge::Power => "powergrid.gui.power_meter.title",
                };
                vec![
                    // `GaugeBlockEntity` uses Create's own header.
                    (0, translate("create.gui.gauge.info_header")),
                    (0, styled(translate(title), "gray")),
                    (1, gauge_value(gauge, value, max)),
                ]
            }
        }
    }
}

fn translate(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

fn unit(unit: Unit) -> Text {
    translate(&format!("powergrid.{}", unit.translation_key()))
}

pub fn styled(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    text.with_style(style)
}

/// A coil that smokes is green, one that blasts yellow, and one about to blow up red.
fn coil_color(temperature: f32) -> &'static str {
    if temperature < 200.0 {
        "dark_gray"
    } else if temperature < 400.0 {
        "green"
    } else if temperature < 550.0 {
        "yellow"
    } else {
        "red"
    }
}

/// `CurrentGaugeBlockEntity.measurementColor`, which every gauge uses.
pub fn measurement_color(value: f32, max: f32) -> &'static str {
    if value < max * 0.01 {
        "dark_gray"
    } else if value < max * 0.5 {
        "green"
    } else if value < max * 0.75 {
        "yellow"
    } else {
        "red"
    }
}

/// `CustomDisplayBehaviour.format` with the gauge's default equation (the value itself): the
/// current and voltage gauges clamp to their range with `> `/`< `, only the current gauge uses
/// SI prefixes, and the number has two decimals.
pub fn gauge_text(gauge: Gauge, value: f32, max: f32) -> String {
    let mut line = String::new();
    let mut value = value;
    if gauge != Gauge::Power && value.abs() > max {
        line.push_str(if value >= 0.0 { "> " } else { "< " });
        value = if value < 0.0 { -max } else { max };
    }
    if value >= 0.0 {
        line.push(' ');
    }
    let (value, prefix) = if gauge == Gauge::Current {
        let abs = value.abs();
        if abs < 1.0 {
            (value * 1000.0, "m")
        } else if abs < 1000.0 {
            (value, "")
        } else if abs < 1_000_000.0 {
            (value / 1000.0, "k")
        } else {
            (value / 1_000_000.0, "M")
        }
    } else {
        (value, "")
    };
    line.push_str(&format!("{value:.2} {prefix}"));
    line
}

fn gauge_value(gauge: Gauge, value: f32, max: f32) -> Text {
    let color = measurement_color(value.abs(), max);
    styled(Text::literal(gauge_text(gauge, value, max)).append(unit(gauge.unit())), color)
}

/// Whether a new reading differs enough from the last one sent to send it.
pub fn changed(old: [f32; 2], new: [f32; 2]) -> bool {
    old.iter().zip(new).any(|(old, new)| (old - new).abs() > 1e-4 * old.abs().max(new.abs()).max(1.0))
}

#[cfg(not(test))]
mod glue {
    use super::{BLOCKS, Reading};
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    use mod_api::Text;

    fn tooltip(query: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let Some(block) = query.state.block().id(query.host()).map(str::to_owned) else {
            return false;
        };
        let Some(reading) = Reading::from_data(&block, query.data) else {
            return false;
        };
        lines.extend(reading.lines().into_iter().map(|(indent, text)| for_goggles(text, indent)));
        true
    }

    pub fn register() {
        for block in BLOCKS {
            register_goggle_tooltip(block, tooltip).expect("valid Power Grid goggle block");
        }
    }
}

#[cfg(not(test))]
pub use glue::register;

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::text::TextContent;

    fn key(text: &Text) -> Option<&str> {
        match &text.content {
            TextContent::Translatable { key, .. } => Some(key),
            _ => None,
        }
    }

    #[test]
    fn gauge_text_follows_custom_display_behaviour() {
        assert_eq!(gauge_text(Gauge::Current, 0.0015, 0.02), " 1.50 m");
        assert_eq!(gauge_text(Gauge::Current, 1.5, 2.0), " 1.50 ");
        assert_eq!(gauge_text(Gauge::Current, 30.0, 20.0), ">  20.00 ");
        assert_eq!(gauge_text(Gauge::Voltage, -300.0, 200.0), "< -200.00 ");
        assert_eq!(gauge_text(Gauge::Voltage, 0.5, 2.0), " 0.50 ");
        assert_eq!(gauge_text(Gauge::Power, 25_000.0, 20_000.0), " 25000.00 ");
    }

    #[test]
    fn colours_follow_measurement_color() {
        assert_eq!(measurement_color(0.0, 2.0), "dark_gray");
        assert_eq!(measurement_color(0.5, 2.0), "green");
        assert_eq!(measurement_color(1.2, 2.0), "yellow");
        assert_eq!(measurement_color(1.9, 2.0), "red");
    }

    #[test]
    fn readings_round_trip_through_client_data() {
        let source = Reading::CreativeSource { voltage: 12.5, current: -0.25 };
        assert_eq!(Reading::from_data("powergrid:creative_voltage_source", &source.fields()), Some(source));
        let gauge = Reading::Gauge { gauge: Gauge::Power, value: 150.0, max: 200.0 };
        assert_eq!(Reading::from_data("powergrid:power_gauge", &gauge.fields()), Some(gauge));
        // Nothing sent yet: zero against the first range.
        assert_eq!(
            Reading::from_data("powergrid:current_gauge", &Compound::new()),
            Some(Reading::Gauge { gauge: Gauge::Current, value: 0.0, max: 0.02 })
        );
        assert_eq!(Reading::from_data("powergrid:power_resistor", &Compound::new()), None);
        for block in BLOCKS {
            let known = Reading::from_data(block, &Compound::new()).is_some();
            assert_eq!(known, block != crate::heating_coil::BLOCK, "{block}");
        }
        let coil = Reading::Coil { temperature: 312.5 };
        assert_eq!(Reading::from_data(crate::heating_coil::BLOCK, &coil.fields()), Some(coil));
    }

    #[test]
    fn a_coil_shows_its_temperature_by_what_it_does() {
        let lines = Reading::Coil { temperature: 312.5 }.lines();
        assert_eq!(key(&lines[0].1), Some("powergrid.gui.heater.info_header"));
        assert_eq!(key(&lines[1].1), Some("powergrid.gui.heater.title"));
        assert_eq!(lines[2].1.content, TextContent::Literal("312.50 ".into()));
        assert_eq!(key(&lines[2].1.children[0]), Some("powergrid.generic.unit.temperature"));
        let colours = [20.0, 312.5, 450.0, 590.0].map(coil_color);
        assert_eq!(colours, ["dark_gray", "green", "yellow", "red"]);
    }

    #[test]
    fn lines_match_upstream_layout() {
        let lines = Reading::CreativeSource { voltage: 12.0, current: 0.5 }.lines();
        let keys: Vec<_> = lines.iter().map(|(_, text)| key(text)).collect();
        assert_eq!(
            keys,
            [
                Some("powergrid.gui.creative_source.info_header"),
                Some("powergrid.gui.creative_source.voltage"),
                None,
                Some("powergrid.gui.creative_source.current"),
                None
            ]
        );
        assert_eq!(lines.iter().map(|(indent, _)| *indent).collect::<Vec<_>>(), [0, 0, 1, 0, 1]);
        assert_eq!(lines[2].1.content, TextContent::Literal("12.00 ".into()));
        assert_eq!(key(&lines[2].1.children[0]), Some("powergrid.generic.unit.volt"));
        assert_eq!(lines[2].1.style.color.as_deref(), Some("blue"));
        assert_eq!(lines[4].1.style.color.as_deref(), Some("green"));

        let lines = Reading::Gauge { gauge: Gauge::Voltage, value: 120.0, max: 200.0 }.lines();
        assert_eq!(key(&lines[0].1), Some("create.gui.gauge.info_header"));
        assert_eq!(key(&lines[1].1), Some("powergrid.gui.voltage_meter.title"));
        assert_eq!(lines[2].0, 1);
        assert_eq!(lines[2].1.style.color.as_deref(), Some("yellow"));
        assert_eq!(key(&lines[2].1.children[0]), Some("powergrid.generic.unit.volt"));
    }

    #[test]
    fn only_real_changes_are_sent() {
        assert!(!changed([1.0, 2.0], [1.00001, 2.0]));
        assert!(changed([1.0, 2.0], [1.1, 2.0]));
        assert!(changed([0.0, 0.02], [0.001, 0.02]));
    }
}
