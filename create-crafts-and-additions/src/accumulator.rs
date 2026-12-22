//! What an accumulator shows, on displays (`ModularAccumulatorDisplaySource`) and in goggles.

use crate::figures::{short, styled, translate};
use mod_api::{Compound, Tag, Text};

/// Both blocks; upstream's old accumulator is a modular one here.
pub const BLOCKS: [&str; 2] = ["createaddition:modular_accumulator", "createaddition:accumulator"];
/// The FE all its blocks hold and could hold, in each block's client data.
pub const STORED: &str = "GoggleStored";
pub const CAPACITY: &str = "GoggleCapacity";

/// The source's `Mode`: the port registers one source for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    ProgressBar,
    Percent,
    Stored,
    Capacity,
    Remaining,
}

/// The line for an accumulator holding `stored` of `capacity` FE, on a target `columns` wide
/// (`PercentOrProgressBarDisplaySource.provideLine`).
pub fn line(mode: Mode, stored: u64, capacity: u64, columns: i32) -> String {
    let full = if capacity == 0 { 0.0 } else { stored as f32 / capacity as f32 };
    let fe = |n: u64| short(n.min(i64::MAX as u64) as i64) + "fe";
    match mode {
        Mode::Percent => format!("{}%", ((full * 100.0) as i32).clamp(0, 100)),
        Mode::Stored => fe(stored),
        Mode::Capacity => fe(capacity),
        Mode::Remaining => fe(capacity.saturating_sub(stored)),
        Mode::ProgressBar => {
            // The bar's characters are wider than others: 9 against a sign's 6 or a display
            // board's 7. The API doesn't say which target it is; a sign has 15 columns.
            let width = if columns <= 15 { 6 } else { 7 };
            let length = (columns.clamp(0, 128) * width / 9) as usize;
            let filled = ((full * length as f32) as usize).min(length);
            "█".repeat(filled) + &"▒".repeat(length - filled)
        }
    }
}

/// `addToGoggleTooltip`. Each line with its indent.
pub fn goggle_lines(data: &Compound) -> Vec<(u8, Text)> {
    let fe = |key: &str| match data.get(&key.into()) {
        Some(Tag::Long(fe)) => Some(*fe),
        _ => None,
    };
    // Nothing until the server has told what it holds.
    let (Some(stored), Some(capacity)) = (fe(STORED), fe(CAPACITY)) else {
        return Vec::new();
    };
    let figure = |fe| (1, styled(Text::literal(format!("{}⚡", short(fe))), "aqua"));
    vec![
        (0, translate("createaddition.tooltip.accumulator.info")),
        (0, styled(translate("createaddition.tooltip.energy.stored"), "gray")),
        figure(stored),
        (0, styled(translate("createaddition.tooltip.energy.capacity"), "gray")),
        figure(capacity),
    ]
}

#[cfg(not(test))]
pub fn register() {
    use create::api::display::{DisplaySource, SourceQuery, register_source};
    use create::api::goggles::{for_goggles, register_goggle_tooltip};

    fn show(q: &SourceQuery<'_>, mode: Mode) -> Vec<String> {
        let Some(dim) = q.level.dimension().id(q.host).map(str::to_owned) else {
            return Vec::new();
        };
        let (stored, capacity, blocks) = crate::with_grid(&dim, |g| g.accumulator_stats(q.pos));
        if blocks == 0 {
            return Vec::new();
        }
        vec![line(mode, stored, capacity, q.stats.columns)]
    }

    let sources = [
        DisplaySource::new("createaddition:accumulator_progress_bar", "Accumulator: Progress Bar", |q| {
            show(q, Mode::ProgressBar)
        }),
        DisplaySource::new("createaddition:accumulator_percent", "Accumulator: Percentage", |q| {
            show(q, Mode::Percent)
        }),
        DisplaySource::new("createaddition:accumulator_current", "Accumulator: Energy Stored in ⚡", |q| {
            show(q, Mode::Stored)
        }),
        DisplaySource::new("createaddition:accumulator_max", "Accumulator: Total Capacity", |q| {
            show(q, Mode::Capacity)
        }),
        DisplaySource::new("createaddition:accumulator_remaining", "Accumulator: Remaining ⚡", |q| {
            show(q, Mode::Remaining)
        }),
    ];
    for block in BLOCKS {
        for source in sources {
            if let Err(e) = register_source(block, source) {
                log::error!("{block}'s display source {} was refused: {e}", source.id);
            }
        }
        if let Err(e) = register_goggle_tooltip(block, |q, lines| {
            let own = goggle_lines(q.data);
            lines.extend(own.into_iter().map(|(i, text)| for_goggles(text, i)));
            !lines.is_empty()
        }) {
            log::error!("{block}'s goggle lines were refused: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_mode_writes_its_figure() {
        let on = |mode| line(mode, 1_500_000, 4_000_000, 15);
        assert_eq!(on(Mode::Percent), "37%");
        assert_eq!(on(Mode::Stored), "1.5Mfe");
        assert_eq!(on(Mode::Capacity), "4.0Mfe");
        assert_eq!(on(Mode::Remaining), "2.5Mfe");
        assert_eq!(on(Mode::ProgressBar), "███▒▒▒▒▒▒▒");
        assert_eq!(line(Mode::Percent, 0, 0, 15), "0%");
    }

    #[test]
    fn a_bar_fits_its_target_in_wide_characters() {
        let bar = |stored, columns| line(Mode::ProgressBar, stored, 100, columns);
        assert_eq!(bar(100, 36), "█".repeat(28));
        assert_eq!(bar(0, 36), "▒".repeat(28));
        assert_eq!(bar(100, 1_000).chars().count(), 99);
        assert_eq!(bar(100, 0), "");
    }

    #[test]
    fn goggles_show_what_it_holds_once_the_server_said() {
        assert!(goggle_lines(&Compound::new()).is_empty());
        let data = Compound::from([
            (STORED.into(), Tag::Long(2_500)),
            (CAPACITY.into(), Tag::Long(2_000_000)),
        ]);
        let lines = goggle_lines(&data);
        assert_eq!(lines.len(), 5);
        assert!(format!("{:?}", lines[2].1).contains("2.5K⚡"));
        assert!(format!("{:?}", lines[4].1).contains("2.0M⚡"));
    }
}
