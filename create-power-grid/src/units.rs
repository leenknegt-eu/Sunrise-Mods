//! Engineering units with SI prefixes, a port of upstream
//! `org.patryk3211.powergrid.utility.Unit`.
//!
//! Upstream builds a `LangBuilder` for display; the port keeps the part that
//! decides the number and its prefix, and the translation key for the unit
//! (the text itself comes from the player's jar).

/// A physical unit upstream displays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Voltage,
    Current,
    Power,
    Resistance,
    Temperature,
    Energy,
}

/// A value scaled to its SI prefix.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormattedUnit {
    /// The value after scaling.
    pub value: f64,
    /// The prefix before the unit: `"m"`, `""`, `"k"` or `"M"`.
    pub prefix: &'static str,
    pub unit: Unit,
}

impl Unit {
    /// The translation key of the unit, e.g. `generic.unit.volt`.
    pub fn translation_key(self) -> &'static str {
        match self {
            Unit::Voltage => "generic.unit.volt",
            Unit::Current => "generic.unit.amp",
            Unit::Power => "generic.unit.watt",
            Unit::Resistance => "generic.unit.ohm",
            Unit::Temperature => "generic.unit.temperature",
            Unit::Energy => "generic.unit.energy",
        }
    }

    /// The translation key of the unit's name, `getName` upstream.
    pub fn name_key(self) -> String {
        format!("{}.name", self.translation_key())
    }

    /// `formatWithPrefixes`: millis below 1, kilo below a million, mega above.
    pub fn format_with_prefixes(self, value: f64) -> FormattedUnit {
        let (value, prefix) = if value.abs() < 1.0 {
            (value * 1000.0, "m")
        } else if value.abs() < 1000.0 {
            (value, "")
        } else if value.abs() < 1_000_000.0 {
            (value / 1000.0, "k")
        } else {
            (value / 1_000_000.0, "M")
        };
        FormattedUnit {
            value,
            prefix,
            unit: self,
        }
    }
}

impl FormattedUnit {
    /// The display text with the prefix and the unit's English symbol, as
    /// upstream's `LangBuilder` assembles it. In game the unit is translated.
    pub fn text(&self) -> String {
        let symbol = match self.unit {
            Unit::Voltage => "V",
            Unit::Current => "A",
            Unit::Power => "W",
            Unit::Resistance => "\u{3a9}",
            Unit::Temperature => "\u{00b0}C",
            Unit::Energy => "J",
        };
        if self.prefix.is_empty() {
            format!("{} {}", trim(self.value), symbol)
        } else {
            format!("{} {}{}", trim(self.value), self.prefix, symbol)
        }
    }
}

fn trim(value: f64) -> String {
    // Upstream's precise format: at most three fraction digits.
    let text = format!("{value:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_string() } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_follow_the_magnitude() {
        assert_eq!(Unit::Voltage.format_with_prefixes(0.5).prefix, "m");
        assert_eq!(Unit::Voltage.format_with_prefixes(0.5).value, 500.0);
        assert_eq!(Unit::Voltage.format_with_prefixes(1.0).prefix, "");
        assert_eq!(Unit::Voltage.format_with_prefixes(999.0).prefix, "");
        assert_eq!(Unit::Voltage.format_with_prefixes(1000.0).prefix, "k");
        assert_eq!(Unit::Voltage.format_with_prefixes(1000.0).value, 1.0);
        assert_eq!(Unit::Voltage.format_with_prefixes(999_999.0).prefix, "k");
        assert_eq!(Unit::Voltage.format_with_prefixes(1_000_000.0).prefix, "M");
        assert_eq!(Unit::Voltage.format_with_prefixes(1_000_000.0).value, 1.0);
    }

    #[test]
    fn negative_values_use_the_same_ranges() {
        let formatted = Unit::Current.format_with_prefixes(-1500.0);
        assert_eq!(formatted.value, -1.5);
        assert_eq!(formatted.prefix, "k");
        assert_eq!(Unit::Current.format_with_prefixes(-0.25).prefix, "m");
    }

    #[test]
    fn unit_keys_are_upstreams() {
        assert_eq!(Unit::Voltage.translation_key(), "generic.unit.volt");
        assert_eq!(Unit::Resistance.name_key(), "generic.unit.ohm.name");
    }

    #[test]
    fn the_text_joins_prefix_and_symbol() {
        assert_eq!(Unit::Voltage.format_with_prefixes(5.0).text(), "5 V");
        assert_eq!(Unit::Voltage.format_with_prefixes(1500.0).text(), "1.5 kV");
        assert_eq!(Unit::Current.format_with_prefixes(0.25).text(), "250 mA");
        assert_eq!(Unit::Power.format_with_prefixes(1e6).text(), "1 MW");
    }
}
