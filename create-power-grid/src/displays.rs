//! What display links read (`ModdedDisplaySources`) through `create::api::display`. Upstream has
//! one source a block, with a mode chosen in the link's screen; the API has no such choice, so
//! each mode is a source of its own.

use crate::settings::Gauge;

/// `PercentOrProgressBarDisplaySource`'s bar, for a target `columns` wide.
pub fn bar(full: f32, columns: i32) -> String {
    // The bar's characters are wider than others: 9 against a sign's 6 or a display board's 7.
    // The API doesn't say which target it is; a sign has 15 columns.
    let width = if columns <= 15 { 6 } else { 7 };
    let length = (columns.clamp(0, 128) * width / 9) as usize;
    let filled = ((full * length as f32) as usize).min(length);
    "█".repeat(filled) + &"▒".repeat(length - filled)
}

pub fn percent(full: f32) -> String {
    format!("{}%", ((full * 100.0) as i32).clamp(0, 100))
}

/// `Lang.numberConstant`: one decimal, always, and commas between the thousands.
pub fn number(value: f32) -> String {
    let text = format!("{:.1}", value.abs());
    let (whole, decimal) = text.split_once('.').unwrap_or((&text, "0"));
    let mut out = String::new();
    if value < 0.0 && text != "0.0" {
        out.push('-');
    }
    for (i, digit) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out + "." + decimal
}

/// What a gauge source shows of the reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Bar,
    Absolute,
    Polarized,
}

pub fn gauge(mode: Mode, gauge: Gauge, value: f32, max: f32, columns: i32) -> String {
    let value = match mode {
        Mode::Bar => return bar((value.abs() / max).clamp(0.0, 1.0), columns),
        Mode::Absolute => value.abs(),
        Mode::Polarized => value,
    };
    let (beyond, value) = if value > max {
        ("> ", max)
    } else if value < -max {
        ("< ", -max)
    } else {
        ("", value)
    };
    let unit = match gauge {
        Gauge::Current => "A",
        Gauge::Voltage => "V",
        Gauge::Power => "W",
    };
    format!("{beyond}{} {unit}", number(value))
}

pub fn speed(rpm: f32) -> String {
    number(rpm.abs()) + " RPM"
}

#[cfg(not(test))]
pub fn register() {
    use create::api::display::{DisplaySource, SourceQuery, register_source};

    fn battery(q: &SourceQuery<'_>, show: impl Fn(f32) -> String) -> Vec<String> {
        crate::device::grid(q.level.dimension(), |grid| grid.battery_energy(q.pos))
            .map(|energy| crate::battery::charge_level(energy, crate::battery::ACID_CAPACITY) as f32)
            .map(show)
            .into_iter()
            .collect()
    }
    fn read(q: &SourceQuery<'_>, mode: Mode) -> Vec<String> {
        crate::device::gauge_reading(q.host, q.level, q.pos)
            .map(|(kind, value, max)| gauge(mode, kind, value, max, q.stats.columns))
            .into_iter()
            .collect()
    }

    let gauges = crate::settings::GAUGES.map(|(block, _)| {
        (
            block,
            vec![
                DisplaySource::new("powergrid:electric_gauge_progress_bar", "Electric Gauge: Progress Bar", |q| {
                    read(q, Mode::Bar)
                }),
                DisplaySource::new("powergrid:electric_gauge_absolute", "Electric Gauge: Absolute Value", |q| {
                    read(q, Mode::Absolute)
                }),
                DisplaySource::new("powergrid:electric_gauge_polarized", "Electric Gauge: Polarized Value", |q| {
                    read(q, Mode::Polarized)
                }),
            ],
        )
    });
    let others = [
        (
            "powergrid:battery",
            vec![
                DisplaySource::new("powergrid:battery_bar", "Battery: Progress Bar", |q| {
                    battery(q, |full| bar(full, q.stats.columns))
                }),
                DisplaySource::new("powergrid:battery_value", "Battery: Value", |q| battery(q, percent)),
            ],
        ),
        (
            "powergrid:generator_clutch",
            vec![DisplaySource::new("powergrid:generator_clutch_rpm", "Generator Clutch: Speed", |q| {
                crate::device::grid(q.level.dimension(), |grid| grid.assembly_speed(q.pos))
                    .map(speed)
                    .into_iter()
                    .collect()
            })],
        ),
    ];
    for (block, sources) in gauges.into_iter().chain(others) {
        for source in sources {
            if let Err(e) = register_source(block, source) {
                eprintln!("powergrid: a display source of {block} was refused: {e}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_one_decimal_and_commas() {
        assert_eq!(number(0.0), "0.0");
        assert_eq!(number(-0.04), "0.0");
        assert_eq!(number(999.96), "1,000.0");
        assert_eq!(number(-1_234_567.0), "-1,234,567.0");
    }

    #[test]
    fn a_gauge_shows_no_more_than_its_range() {
        let show = |mode, value| gauge(mode, Gauge::Voltage, value, 200.0, 18);
        assert_eq!(show(Mode::Polarized, -12.34), "-12.3 V");
        assert_eq!(show(Mode::Absolute, -12.34), "12.3 V");
        assert_eq!(show(Mode::Polarized, 250.0), "> 200.0 V");
        assert_eq!(show(Mode::Polarized, -250.0), "< -200.0 V");
        assert_eq!(show(Mode::Absolute, -250.0), "> 200.0 V");
        assert_eq!(gauge(Mode::Absolute, Gauge::Power, 1_500.0, 2_000.0, 18), "1,500.0 W");
    }

    #[test]
    fn bars_fill_with_the_reading() {
        assert_eq!(gauge(Mode::Bar, Gauge::Current, -1.0, 2.0, 18), "█".repeat(7) + &"▒".repeat(7));
        assert_eq!(bar(0.0, 15), "▒".repeat(10));
        assert_eq!(gauge(Mode::Bar, Gauge::Current, 90.0, 2.0, 9), "█".repeat(6));
        assert_eq!((percent(0.905), percent(2.0)), ("90%".into(), "100%".into()));
    }

    #[test]
    fn a_rotors_speed_has_no_direction() {
        assert_eq!(speed(-48.0), "48.0 RPM");
    }
}
