//! What goggles say about the machines: `ExcavatingBlockEntity.addToGoggleTooltip` and
//! `SampleDrillBlockEntity.addToGoggleTooltip`.
//!
//! The veins, recipes, items and tank are the server's. It puts what the goggles show of them in
//! one compound of the machine's block entity ([`STATUS_KEY`]), which the update tag carries, and
//! sends it on when it changes.

use mod_api::text::TextStyle;
use mod_api::{Compound, Host, LevelRef, Tag, Text};

/// The key of the shown state in a machine's data. It is derived: a save without it is fine.
pub const STATUS_KEY: &str = "SunriseStatus";
/// Every how many ticks the server looks again.
pub const STATUS_TICKS: i64 = 10;
/// The strokes of a progress bar. Progress is kept in strokes, so a machine is sent again only
/// when its bar moves.
pub const BARS: i32 = 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Drill,
    Extractor,
    SampleDrill,
}

/// The recipe for the vein under a machine, as far as goggles show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Work {
    /// The progress in strokes, of [`BARS`].
    pub bars: i32,
    pub bad_drill: bool,
    pub no_fluid: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub turning: bool,
    pub vein: Option<String>,
    pub depleted: bool,
    /// What the vein has left, or `None` for one without end.
    pub remaining: Option<u32>,
    pub drill: Option<String>,
    pub work: Option<Work>,
    pub fluid: Option<(String, i32)>,
}

/// `progress` of `ticks` in strokes.
pub fn bars(progress: i32, ticks: i32) -> i32 {
    let of = i64::from(progress.max(0)) * i64::from(BARS) / i64::from(ticks.max(1));
    of.min(i64::from(BARS)) as i32
}

impl Status {
    pub fn write(&self) -> Compound {
        let string = |s: &str| Tag::String(s.into());
        let flag = |b: bool| Tag::Byte(i8::from(b));
        let mut out = Compound::from([
            ("Turning".into(), flag(self.turning)),
            ("Depleted".into(), flag(self.depleted)),
        ]);
        if let Some(vein) = &self.vein {
            out.insert("Vein".into(), string(vein));
        }
        if let Some(left) = self.remaining {
            out.insert("Remaining".into(), Tag::Int(i32::try_from(left).unwrap_or(i32::MAX)));
        }
        if let Some(drill) = &self.drill {
            out.insert("Drill".into(), string(drill));
        }
        if let Some(work) = self.work {
            out.insert("Bars".into(), Tag::Int(work.bars));
            out.insert("BadDrill".into(), flag(work.bad_drill));
            out.insert("NoFluid".into(), flag(work.no_fluid));
        }
        if let Some((fluid, amount)) = &self.fluid {
            out.insert("Fluid".into(), string(fluid));
            out.insert("Amount".into(), Tag::Int(*amount));
        }
        out
    }

    /// The state in a machine's data, or `None` where the server has not sent one.
    pub fn read(data: &Compound) -> Option<Status> {
        let Some(Tag::Compound(c)) = data.get(&STATUS_KEY.into()) else {
            return None;
        };
        let flag = |key: &str| matches!(c.get(&key.into()), Some(Tag::Byte(b)) if *b != 0);
        let int = |key: &str| match c.get(&key.into()) {
            Some(Tag::Int(n)) => Some((*n).max(0)),
            _ => None,
        };
        let string = |key: &str| match c.get(&key.into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        Some(Status {
            turning: flag("Turning"),
            vein: string("Vein"),
            depleted: flag("Depleted"),
            remaining: int("Remaining").map(|n| n as u32),
            drill: string("Drill"),
            work: int("Bars").map(|bars| Work {
                bars: bars.min(BARS),
                bad_drill: flag("BadDrill"),
                no_fluid: flag("NoFluid"),
            }),
            fluid: string("Fluid").zip(int("Amount")),
        })
    }
}

/// `NumberFormatter.formatNumber`: a count in at most four characters (`9999`, `12K`, `1.2M`).
pub fn short_number(n: u32) -> String {
    if n < 10_000 {
        return n.to_string();
    }
    let (unit, postfix) = match n {
        0..1_000_000 => (1_000, 'K'),
        1_000_000..1_000_000_000 => (1_000_000, 'M'),
        _ => (1_000_000_000, 'G'),
    };
    let (whole, tenth) = (n / unit, n % unit / (unit / 10));
    if whole < 10 && tenth > 0 {
        format!("{whole}.{tenth}{postfix}")
    } else {
        format!("{whole}{postfix}")
    }
}

fn key(key: &str) -> Text {
    Text::translate(key, vec![])
}

fn colored(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

fn progress_line(bars: i32) -> Text {
    let strokes = |n: i32| Text::literal("|".repeat(n.clamp(0, BARS) as usize));
    key("info.coe.drill.progress")
        .append(Text::literal(": ["))
        .append(colored(strokes(bars), "gray"))
        .append(colored(strokes(BARS - bars), "dark_gray"))
        .append(Text::literal("]"))
}

/// `item.<mod>.<name>`, the name of the drill `id`.
fn item_name(id: &str) -> Text {
    let (space, path) = id.split_once(':').unwrap_or(("minecraft", id));
    key(&format!("item.{space}.{}", path.replace('/', ".")))
}

/// `IHaveGoggleInformation.containedFluidTooltip` for the machine's one tank.
fn tank_lines(
    fluid: Option<&(String, i32)>,
    capacity: i32,
    fluid_name: impl Fn(&str) -> String,
    lines: &mut Vec<(u8, Text)>,
) {
    let amount = |n: i32| Text::literal(n.to_string()).append(key("create.generic.unit.millibuckets"));
    lines.push((0, key("create.gui.goggles.fluid_container")));
    match fluid {
        Some((id, held)) => {
            lines.push((1, colored(Text::literal(fluid_name(id)), "gray")));
            lines.push((
                1,
                Text::literal("")
                    .append(colored(amount(*held), "gold"))
                    .append(colored(Text::literal(" / "), "gray"))
                    .append(colored(amount(capacity), "dark_gray")),
            ));
        }
        None => lines.push((
            1,
            Text::literal("")
                .append(colored(key("create.gui.goggles.fluid_container.capacity"), "gray"))
                .append(colored(amount(capacity), "gold")),
        )),
    }
}

/// The lines for a machine in `status`, each with its indent.
pub fn lines(
    kind: Kind,
    status: &Status,
    capacity: i32,
    fluid_name: impl Fn(&str) -> String,
) -> Vec<(u8, Text)> {
    let vein = match &status.vein {
        Some(vein) => Text::literal(vein.clone()),
        None => key("chat.coe.veinFinder.nothing"),
    };
    let mut lines = vec![(0, Text::translate("chat.coe.veinFinder.found", vec![vein]))];
    let remaining = status.remaining.filter(|n| *n != 0).map(|n| {
        (0, Text::translate("info.coe.drill.resourceRemaining", vec![Text::literal(short_number(n))]))
    });
    if kind == Kind::SampleDrill {
        let bars = status.work.map_or(0, |w| w.bars);
        lines.push((
            0,
            if bars < BARS { progress_line(bars) } else { key("info.coe.sample_drill.done") },
        ));
        lines.extend(remaining);
        return lines;
    }
    if !status.turning {
        let block = match kind {
            Kind::Extractor => "block.createoreexcavation.extractor",
            _ => "block.createoreexcavation.drilling_machine",
        };
        lines.push((0, colored(key("create.tooltip.speedRequirement"), "gold")));
        lines.push((
            0,
            colored(
                Text::translate("create.gui.contraptions.not_fast_enough", vec![key(block)]),
                "gray",
            ),
        ));
    }
    lines.push((
        0,
        match &status.drill {
            Some(drill) => Text::translate("info.coe.drill.installed", vec![item_name(drill)]),
            None => key("info.coe.drill.noDrill"),
        },
    ));
    if let Some(work) = status.work {
        lines.push((0, progress_line(work.bars)));
        lines.extend(remaining);
        if work.bad_drill {
            lines.push((0, key("info.coe.drill.badDrill")));
        }
        if work.no_fluid {
            lines.push((0, key("info.coe.drill.noFluid")));
        }
    }
    let error = match (&status.vein, status.depleted, status.work) {
        (None, ..) => Some("info.coe.drill.err_no_vein"),
        (_, true, _) => Some("info.coe.drill.err_vein_empty"),
        (_, _, None) => Some("info.coe.drill.err_no_recipe"),
        _ => None,
    };
    lines.extend(error.map(|e| (0, key(e))));
    lines.push((
        0,
        key(match kind {
            Kind::Extractor => "info.coe.extractor.output",
            _ => "info.coe.drill.fluidInfo",
        }),
    ));
    tank_lines(status.fluid.as_ref(), capacity, fluid_name, &mut lines);
    lines
}

/// The machine whose formed cube the part at `pos` belongs to. On the client this reads only
/// blocks, which it has.
#[cfg_attr(test, allow(dead_code))]
pub fn machine_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    crate::multiblock::centre_of(host, level, pos, None)
}

#[cfg(not(test))]
pub fn register() {
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};

    fn show(q: &TooltipQuery<'_>, kind: Kind, data: &Compound, out: &mut Vec<Text>) -> bool {
        let Some(status) = Status::read(data) else {
            return false;
        };
        out.extend(
            lines(kind, &status, crate::TANK_CAP, |id| q.host().fluid_name(id))
                .into_iter()
                .map(|(indent, text)| for_goggles(text, indent)),
        );
        true
    }

    /// `MultiblockGhostPart`: a part shows what its machine shows.
    fn part(q: &TooltipQuery<'_>, out: &mut Vec<Text>) -> bool {
        let Some(at) = machine_of(q.host(), q.level(), q.pos()) else {
            return false;
        };
        let kind = match crate::multiblock::block_id_at(q.host(), q.level(), at).as_deref() {
            Some(crate::EXTRACTOR) => Kind::Extractor,
            _ => Kind::Drill,
        };
        let Some(data) = q.host().block_entity(q.level(), at).and_then(|be| be.data(q.host())) else {
            return false;
        };
        show(q, kind, &data, out)
    }

    let tooltips: [(&str, create::api::goggles::GoggleTooltipFn); 6] = [
        (crate::DRILLING_MACHINE, |q, out| show(q, Kind::Drill, q.data, out)),
        (crate::EXTRACTOR, |q, out| show(q, Kind::Extractor, q.data, out)),
        (crate::SAMPLE_DRILL, |q, out| show(q, Kind::SampleDrill, q.data, out)),
        (crate::multiblock::IO_BLOCK, part),
        (crate::multiblock::MULTIBLOCK, part),
        (crate::KINETIC_INPUT, part),
    ];
    for (block, tooltip) in tooltips {
        if let Err(error) = register_goggle_tooltip(block, tooltip) {
            log::error!("the goggle tooltip of {block} was refused: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn working() -> Status {
        Status {
            turning: true,
            vein: Some("Copper".into()),
            depleted: false,
            remaining: Some(12_345),
            drill: Some("createoreexcavation:diamond_drill".into()),
            work: Some(Work { bars: 10, bad_drill: false, no_fluid: false }),
            fluid: Some(("minecraft:lava".into(), 250)),
        }
    }

    fn shown(kind: Kind, status: &Status) -> String {
        format!("{:?}", lines(kind, status, 16_000, |id| id.to_owned()))
    }

    #[test]
    fn a_status_reads_back_as_it_was_written() {
        for status in [Status::default(), working()] {
            let data = Compound::from([(STATUS_KEY.into(), Tag::Compound(status.write()))]);
            assert_eq!(Status::read(&data), Some(status));
        }
        // A machine the server has said nothing about has no state, not an empty one.
        assert_eq!(Status::read(&Compound::new()), None);
    }

    #[test]
    fn a_working_drill_shows_its_vein_drill_progress_and_fluid() {
        let text = shown(Kind::Drill, &working());
        for part in [
            "Copper",
            "item.createoreexcavation.diamond_drill",
            "info.coe.drill.progress",
            "12K",
            "info.coe.drill.fluidInfo",
            "minecraft:lava",
            "16000",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert!(!text.contains("err_") && !text.contains("speedRequirement"));
        assert!(!text.contains("badDrill") && !text.contains("noFluid"));
    }

    #[test]
    fn each_thing_that_stops_a_machine_has_its_line() {
        let empty = shown(Kind::Extractor, &Status::default());
        for part in ["nothing", "speedRequirement", "noDrill", "err_no_vein", "extractor.output"] {
            assert!(empty.contains(part), "{part} in {empty}");
        }
        assert!(!empty.contains("info.coe.drill.progress"));
        let depleted = Status { depleted: true, remaining: Some(0), ..working() };
        let text = shown(Kind::Drill, &depleted);
        assert!(text.contains("err_vein_empty") && !text.contains("resourceRemaining"));
        let text = shown(Kind::Drill, &Status { work: None, ..working() });
        assert!(text.contains("err_no_recipe"));
        let stopped = Work { bars: 0, bad_drill: true, no_fluid: true };
        let text = shown(Kind::Drill, &Status { work: Some(stopped), ..working() });
        assert!(text.contains("badDrill") && text.contains("noFluid"));
    }

    #[test]
    fn a_sample_drill_shows_its_progress_then_that_it_is_done() {
        let at = |bars| Status {
            work: Some(Work { bars, ..Work::default() }),
            fluid: None,
            drill: None,
            ..working()
        };
        let running = shown(Kind::SampleDrill, &at(12));
        assert!(running.contains("info.coe.drill.progress") && !running.contains("sample_drill.done"));
        assert!(!running.contains("noDrill"));
        assert!(shown(Kind::SampleDrill, &at(BARS)).contains("sample_drill.done"));
    }

    #[test]
    fn progress_is_counted_in_strokes_and_stays_in_the_bar() {
        assert_eq!((bars(0, 600), bars(300, 600), bars(600, 600)), (0, 15, 30));
        assert_eq!((bars(i32::MAX, 20), bars(-5, 600), bars(1, 0)), (30, 0, 30));
        assert_eq!(bars(99, 100), 29);
    }

    #[test]
    fn a_count_takes_at_most_four_characters() {
        for (n, text) in [
            (7, "7"),
            (9_999, "9999"),
            (12_345, "12K"),
            (999_999, "999K"),
            (1_250_000, "1.2M"),
            (2_000_000, "2M"),
            (u32::MAX, "4.2G"),
        ] {
            assert_eq!(short_number(n), text);
        }
    }
}
