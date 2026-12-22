//! What a reactor shows: the figures its controller keeps for goggles and display links, the
//! goggle lines of the controller and the coolant input, and the texts of the display sources.
//!
//! Upstream's display sources have a mode chosen in the link's screen. The API has no such
//! choice, so each mode is a source of its own, and the texts are in English.

use super::logic::{self, HeatLevel};
use crate::fluid_util::tank_fluid;
use mod_api::{Compound, Tag, Text};
use std::collections::BTreeMap;

/// The controller's data key the figures are under. Clients get this key and no other.
pub const KEY: &str = "Display";

/// How often the figures are taken, in ticks.
pub const INTERVAL: i64 = 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Figures {
    /// Whether the controller holds a blueprint with a pattern.
    pub blueprint: bool,
    pub assembled: bool,
    /// 5, 7 or 9 blocks, 0 while it isn't assembled.
    pub size: i32,
    pub heat: i32,
    /// The rods in the inputs, by item.
    pub rods: BTreeMap<String, i32>,
    /// The coolant in the inputs, by fluid.
    pub fluids: BTreeMap<String, i32>,
    /// What the inputs hold together, mB.
    pub capacity: i32,
}

fn counts(data: &Compound, key: &str) -> BTreeMap<String, i32> {
    let Some(Tag::Compound(entries)) = data.get(&key.into()) else {
        return BTreeMap::new();
    };
    entries
        .iter()
        .filter_map(|(id, tag)| match tag {
            Tag::Int(count) if *count > 0 => Some((id.to_string_lossy(), *count)),
            _ => None,
        })
        .collect()
}

fn counts_tag(counts: &BTreeMap<String, i32>) -> Tag {
    Tag::Compound(
        counts
            .iter()
            .map(|(id, count)| (id.as_str().into(), Tag::Int(*count)))
            .collect(),
    )
}

impl Figures {
    /// The figures in a controller's data. None before the controller took any.
    pub fn read(data: &Compound) -> Option<Self> {
        let Some(Tag::Compound(data)) = data.get(&KEY.into()) else {
            return None;
        };
        let int = |key: &str| match data.get(&key.into()) {
            Some(Tag::Int(value)) => *value,
            _ => 0,
        };
        let flag = |key: &str| matches!(data.get(&key.into()), Some(Tag::Byte(1)));
        Some(Self {
            blueprint: flag("Blueprint"),
            assembled: flag("Assembled"),
            size: int("Size"),
            heat: int("Heat"),
            rods: counts(data, "Rods"),
            fluids: counts(data, "Fluids"),
            capacity: int("Capacity").max(0),
        })
    }

    pub fn to_tag(&self) -> Tag {
        Tag::Compound(Compound::from([
            ("Blueprint".into(), Tag::Byte(i8::from(self.blueprint))),
            ("Assembled".into(), Tag::Byte(i8::from(self.assembled))),
            ("Size".into(), Tag::Int(self.size)),
            ("Heat".into(), Tag::Int(self.heat)),
            ("Rods".into(), counts_tag(&self.rods)),
            ("Fluids".into(), counts_tag(&self.fluids)),
            ("Capacity".into(), Tag::Int(self.capacity)),
        ]))
    }

    fn count(&self, kind: fn(&logic::RodStats) -> bool) -> i32 {
        self.rods
            .iter()
            .filter(|(id, _)| kind(logic::rod_for_item(id)))
            .fold(0, |sum, (_, count)| sum.saturating_add(*count))
    }

    /// The first coolant's amount.
    fn coolant(&self) -> i32 {
        self.fluids.values().next().copied().unwrap_or(0)
    }

    /// 1 to 3 for the three sizes.
    fn tier(&self) -> i32 {
        match self.size {
            ..=5 => 1,
            6..=7 => 2,
            _ => 3,
        }
    }

    fn tier_name(&self) -> &'static str {
        ["Small", "Medium", "Large"][(self.tier() - 1) as usize]
    }
}

// ---------------------------------------------------------------------------
// Display sources
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    Heat,
    Liquid,
    Fuel,
    Cooler,
    Size,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Value,
    Percent,
    Gauge,
}

fn gauge(value: i32, max: i32, width: usize) -> String {
    let filled = ((value as f32 / max as f32).clamp(0.0, 1.0) * width as f32) as usize;
    "█".repeat(filled) + &"▒".repeat(width - filled)
}

impl Stat {
    fn label(self) -> &'static str {
        match self {
            Self::Heat => "Heat: ",
            Self::Liquid => "Fluid: ",
            Self::Fuel => "Fuel: ",
            Self::Cooler => "Cooler: ",
            Self::Size => "Tier: ",
        }
    }

    /// What counts as full. Upstream's figures, whatever the reactor's size.
    fn max(self) -> i32 {
        match self {
            Self::Heat => 1_000,
            Self::Liquid => 16_000,
            Self::Fuel | Self::Cooler => 64,
            Self::Size => 3,
        }
    }

    fn value(self, figures: &Figures) -> i32 {
        match self {
            Self::Heat => figures.heat,
            Self::Liquid => figures.coolant(),
            Self::Fuel => figures.count(logic::is_fuel),
            Self::Cooler => figures.count(logic::is_cooled),
            Self::Size => figures.tier(),
        }
    }

    fn text(self, figures: &Figures, mode: Mode, width: usize) -> String {
        let value = self.value(figures);
        match (mode, self) {
            (Mode::Percent, _) => format!("{}%", i64::from(value) * 100 / i64::from(self.max())),
            (Mode::Gauge, _) => gauge(value, self.max(), width),
            (Mode::Value, Self::Size) => figures.tier_name().to_owned(),
            (Mode::Value, Self::Liquid) => format!("{value}mB"),
            (Mode::Value, _) => value.to_string(),
        }
    }

    /// The line of a source for this figure; "0" without a reactor.
    pub fn line(self, figures: Option<&Figures>, mode: Mode) -> String {
        let width = if self == Self::Size { 3 } else { 6 };
        figures.map_or_else(
            || "0".to_owned(),
            |figures| self.label().to_owned() + &self.text(figures, mode, width),
        )
    }
}

/// The summary's lines. Without a `mode` the coolant and the heat are bars and the rods counted.
pub fn summary(
    figures: Option<&Figures>,
    mode: Option<Mode>,
    rows: i32,
    columns: i32,
) -> Vec<String> {
    if rows < 2 {
        return vec!["Not enough space for reactor status".into()];
    }
    if rows < 6 {
        return vec!["Not enough space ".into(), "for reactor status".into()];
    }
    let Some(figures) = figures else {
        return vec!["No Reactor Controller found".into()];
    };
    let width = if columns >= 80 { 10 } else { 6 };
    let row = |stat: Stat| {
        let bar = matches!(stat, Stat::Heat | Stat::Liquid);
        let mode = mode.unwrap_or(if bar { Mode::Gauge } else { Mode::Value });
        let text = match (stat, mode) {
            // The tier is a name in every mode, and the amount stands off its unit.
            (Stat::Size, _) => figures.tier_name().to_owned(),
            (Stat::Liquid, Mode::Value) => format!("{} mB", figures.coolant()),
            _ => stat.text(figures, mode, width),
        };
        (stat.label(), text)
    };
    let status = if figures.assembled { "ACTIVE" } else { "IDLE" };
    let rows = [
        ("Status: ", status.to_owned()),
        row(Stat::Size),
        row(Stat::Fuel),
        row(Stat::Cooler),
        row(Stat::Liquid),
        row(Stat::Heat),
    ];
    let label = rows.iter().map(|(label, _)| label.len()).max().unwrap_or(0);
    rows.into_iter()
        .map(|(name, value)| format!("{name:>label$} {value}"))
        .collect()
}

/// The figures of the reactor a block is part of.
#[cfg(not(test))]
fn figures_of(q: &create::api::display::SourceQuery<'_>) -> Option<Figures> {
    let controller = super::controller::controller_of(q.level.dimension(), q.pos)?;
    Figures::read(&q.host.block_entity(q.level, controller)?.data(q.host)?)
}

#[cfg(not(test))]
pub fn register() {
    use super::blocks::{CASING, CONTROLLER, FLUID_INPUT};
    use create::api::display::{DisplaySource, register_source};
    use create::api::goggles::{for_goggles, register_goggle_tooltip};

    macro_rules! stat {
        ($id:literal, $label:literal, $stat:ident) => {
            [
                DisplaySource::new(concat!("createnuclear:", $id), $label, |q| {
                    vec![Stat::$stat.line(figures_of(q).as_ref(), Mode::Value)]
                }),
                DisplaySource::new(
                    concat!("createnuclear:", $id, "_percent"),
                    concat!($label, " (percent)"),
                    |q| vec![Stat::$stat.line(figures_of(q).as_ref(), Mode::Percent)],
                ),
                DisplaySource::new(
                    concat!("createnuclear:", $id, "_gauge"),
                    concat!($label, " (gauge)"),
                    |q| vec![Stat::$stat.line(figures_of(q).as_ref(), Mode::Gauge)],
                ),
            ]
        };
    }
    macro_rules! summary {
        ($id:literal, $label:literal, $mode:expr) => {
            DisplaySource::new(concat!("createnuclear:", $id), $label, |q| {
                summary(figures_of(q).as_ref(), $mode, q.stats.rows, q.stats.columns)
            })
        };
    }
    let sources = [
        stat!("heat", "Reactor Heat", Heat),
        stat!("liquid_level", "Reactor Liquid Level", Liquid),
        stat!("fuel", "Reactor Fuel", Fuel),
        stat!("cooler", "Reactor Cooler", Cooler),
        stat!("reactor_size", "Reactor Size", Size),
    ];
    let summaries = [
        summary!("reactor_summary", "Reactor Summary", None),
        summary!(
            "reactor_summary_value",
            "Reactor Summary (values)",
            Some(Mode::Value)
        ),
        summary!(
            "reactor_summary_percent",
            "Reactor Summary (percent)",
            Some(Mode::Percent)
        ),
        summary!(
            "reactor_summary_gauge",
            "Reactor Summary (gauges)",
            Some(Mode::Gauge)
        ),
    ];
    for block in [CASING, CONTROLLER] {
        for source in sources.iter().flatten().chain(&summaries) {
            if let Err(e) = register_source(block, *source) {
                log::error!("createnuclear: a display source of {block} was refused: {e}");
            }
        }
    }

    let controller = register_goggle_tooltip(CONTROLLER, |q, lines| {
        let Some(figures) = Figures::read(q.data).filter(|figures| figures.blueprint) else {
            return false;
        };
        let shown = controller_lines(&figures, |id| q.host().fluid_name(id));
        lines.extend(shown.into_iter().map(|text| for_goggles(text, 0)));
        true
    });
    let input = register_goggle_tooltip(FLUID_INPUT, |q, lines| {
        let shown = tank_lines(q.data, |id| q.host().fluid_name(id));
        lines.extend(
            shown
                .into_iter()
                .map(|(indent, text)| for_goggles(text, indent)),
        );
        true
    });
    for refused in [controller, input].into_iter().filter_map(Result::err) {
        log::error!("createnuclear: goggle lines were refused: {refused}");
    }
}

// ---------------------------------------------------------------------------
// Goggles
// ---------------------------------------------------------------------------

fn translate(key: impl Into<String>) -> Text {
    Text::translate(key.into(), Vec::new())
}

fn styled(mut text: Text, color: &str) -> Text {
    text.style.color = Some(color.to_owned());
    text
}

/// Create's `TooltipHelper.makeProgressBar`, five long.
fn bar(filled: usize) -> String {
    let filled = filled.min(5);
    format!(" {}{} ", "█".repeat(filled), "▒".repeat(5 - filled))
}

/// A number with commas between its thousands.
fn number(value: i32) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn heat_line(heat: i32, size: i32) -> Text {
    let level = HeatLevel::of(heat, size);
    let (filled, id, color) = match level {
        HeatLevel::None => (1, "none", "dark_gray"),
        HeatLevel::Safety => (2, "safety", "green"),
        HeatLevel::Caution => (3, "caution", "yellow"),
        HeatLevel::Warning => (4, "warning", "gold"),
        HeatLevel::Danger => (5, "danger", "red"),
    };
    let mut line = styled(
        Text::literal(bar(filled))
            .append(translate(format!("createnuclear.tooltip.heatLevel.{id}")))
            .append(Text::literal(format!(" ({} ", number(heat))))
            .append(translate("createnuclear.generic.unit.heat"))
            .append(Text::literal(") ")),
        color,
    );
    if level == HeatLevel::Danger {
        line.style.strikethrough = Some(true);
    }
    line
}

fn item_name(id: &str) -> Text {
    translate(format!("item.{}", id.replacen(':', ".", 1)))
}

/// The controller's lines (`ReactorGoggleTooltipRenderer`).
pub fn controller_lines(figures: &Figures, fluid_name: impl Fn(&str) -> String) -> Vec<Text> {
    let mut lines = vec![
        styled(translate("create.gui.gauge.info_header"), "gray"),
        styled(
            translate("createnuclear.gui.reactor_controller.info_header.title"),
            "gray",
        ),
        heat_line(figures.heat, figures.size),
    ];
    if figures.rods.is_empty() {
        lines.push(
            Text::literal("")
                .append(styled(
                    translate("createnuclear.tooltip.item.empty.rod"),
                    "gray",
                ))
                .append(styled(Text::literal("0"), "gold")),
        );
    }
    for (id, count) in &figures.rods {
        lines.push(
            Text::literal("")
                .append(styled(item_name(id).append(Text::literal(": ")), "gray"))
                .append(styled(Text::literal(number(*count)), "gold")),
        );
    }
    let fill =
        |bars, percent: i32| styled(Text::literal(format!("{} {percent}%", bar(bars))), "blue");
    if figures.fluids.is_empty() {
        lines.push(styled(
            translate("createnuclear.tooltip.fluid.none"),
            "gray",
        ));
        lines.push(fill(0, 0));
    }
    for (id, amount) in &figures.fluids {
        let mut full = if figures.capacity > 0 {
            *amount as f32 / figures.capacity as f32
        } else {
            0.0
        };
        if full >= 0.99 {
            full = 1.0;
        }
        let name = vec![Text::literal(fluid_name(id))];
        lines.push(styled(
            Text::translate("createnuclear.tooltip.fluid", name),
            "gray",
        ));
        lines.push(fill(
            (full * 5.0).round() as usize,
            (full * 100.0).round() as i32,
        ));
    }
    lines
}

/// The coolant input's lines, Create's for a tank (`containedFluidTooltip`).
pub fn tank_lines(data: &Compound, fluid_name: impl Fn(&str) -> String) -> Vec<(u8, Text)> {
    let mb = |amount: i32| {
        Text::literal(number(amount)).append(translate("create.generic.unit.millibuckets"))
    };
    let capacity = super::blocks::FLUID_INPUT_CAPACITY;
    let mut lines = vec![(0, translate("create.gui.goggles.fluid_container"))];
    match tank_fluid(data, 0) {
        (Some(id), amount) => {
            lines.push((1, styled(Text::literal(fluid_name(&id)), "gray")));
            lines.push((
                1,
                Text::literal("")
                    .append(styled(mb(amount), "gold"))
                    .append(styled(Text::literal(" / "), "gray"))
                    .append(styled(mb(capacity), "dark_gray")),
            ));
        }
        (None, _) => lines.push((
            1,
            Text::literal("")
                .append(styled(
                    translate("create.gui.goggles.fluid_container.capacity"),
                    "gray",
                ))
                .append(styled(mb(capacity), "gold")),
        )),
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::text::TextContent;

    fn running() -> Figures {
        Figures {
            blueprint: true,
            assembled: true,
            size: 7,
            heat: 512,
            rods: BTreeMap::from([
                (logic::GRAPHITE_ROD.item.to_owned(), 16),
                (logic::THORIUM_ROD.item.to_owned(), 8),
                (logic::URANIUM_ROD.item.to_owned(), 24),
            ]),
            fluids: BTreeMap::from([("minecraft:water".to_owned(), 4_000)]),
            capacity: 32_000,
        }
    }

    /// The text of a line, translations as their key.
    fn plain(text: &Text) -> String {
        let own = match &text.content {
            TextContent::Literal(text) => text.to_string(),
            TextContent::Translatable { key, arguments, .. } => arguments
                .iter()
                .fold(format!("<{key}>"), |out, _| out + "+"),
            _ => String::new(),
        };
        text.children
            .iter()
            .fold(own, |out, child| out + &plain(child))
    }

    #[test]
    fn figures_survive_their_data() {
        let figures = running();
        let data = Compound::from([(KEY.into(), figures.to_tag())]);
        assert_eq!(Figures::read(&data), Some(figures));
        // A controller of an older save has none until it ticks.
        assert_eq!(Figures::read(&Compound::new()), None);
    }

    #[test]
    fn each_source_shows_its_figure_in_its_mode() {
        let figures = running();
        let show = |stat: Stat| {
            [Mode::Value, Mode::Percent, Mode::Gauge].map(|mode| stat.line(Some(&figures), mode))
        };
        assert_eq!(show(Stat::Heat), ["Heat: 512", "Heat: 51%", "Heat: ███▒▒▒"]);
        assert_eq!(
            show(Stat::Liquid),
            ["Fluid: 4000mB", "Fluid: 25%", "Fluid: █▒▒▒▒▒"]
        );
        assert_eq!(show(Stat::Fuel), ["Fuel: 32", "Fuel: 50%", "Fuel: ███▒▒▒"]);
        assert_eq!(
            show(Stat::Cooler),
            ["Cooler: 16", "Cooler: 25%", "Cooler: █▒▒▒▒▒"]
        );
        assert_eq!(show(Stat::Size), ["Tier: Medium", "Tier: 66%", "Tier: ██▒"]);
        assert_eq!(Stat::Heat.line(None, Mode::Gauge), "0");
        // A bar is full at most, and a part switched off shows zero.
        let hot = Figures {
            heat: 4_000,
            ..Figures::default()
        };
        assert_eq!(Stat::Heat.line(Some(&hot), Mode::Gauge), "Heat: ██████");
        assert_eq!(Stat::Fuel.line(Some(&hot), Mode::Value), "Fuel: 0");
    }

    #[test]
    fn the_summary_fills_six_rows() {
        let figures = running();
        assert_eq!(
            summary(Some(&figures), None, 6, 20),
            [
                "Status:  ACTIVE",
                "  Tier:  Medium",
                "  Fuel:  32",
                "Cooler:  16",
                " Fluid:  █▒▒▒▒▒",
                "  Heat:  ███▒▒▒",
            ]
        );
        let value = summary(Some(&figures), Some(Mode::Value), 6, 20);
        assert_eq!(value[4..], [" Fluid:  4000 mB", "  Heat:  512"]);
        assert_eq!(
            summary(Some(&figures), Some(Mode::Gauge), 6, 80)[5],
            "  Heat:  █████▒▒▒▒▒"
        );
        assert_eq!(
            summary(Some(&Figures::default()), None, 6, 20)[0],
            "Status:  IDLE"
        );
        assert_eq!(summary(Some(&figures), None, 1, 20).len(), 1);
        assert_eq!(summary(Some(&figures), None, 4, 20).len(), 2);
        assert_eq!(summary(None, None, 8, 20).len(), 1);
    }

    #[test]
    fn goggles_list_the_heat_the_rods_and_the_coolant() {
        let lines = controller_lines(&running(), |id| id.to_owned());
        let shown: Vec<String> = lines.iter().map(plain).collect();
        assert_eq!(
            shown,
            [
                "<create.gui.gauge.info_header>",
                "<createnuclear.gui.reactor_controller.info_header.title>",
                " ██▒▒▒ <createnuclear.tooltip.heatLevel.safety> (512 <createnuclear.generic.unit.heat>) ",
                "<item.createnuclear.graphite_rod>: 16",
                "<item.createnuclear.thorium_rod>: 8",
                "<item.createnuclear.uranium_rod>: 24",
                "<createnuclear.tooltip.fluid>+",
                " █▒▒▒▒  13%",
            ]
        );
        let empty = Figures {
            blueprint: true,
            size: 9,
            heat: 5_000,
            ..Figures::default()
        };
        let lines = controller_lines(&empty, |id| id.to_owned());
        assert_eq!(lines[2].style.strikethrough, Some(true));
        assert!(plain(&lines[2]).contains("(5,000 "));
        assert_eq!(plain(&lines[3]), "<createnuclear.tooltip.item.empty.rod>0");
        assert_eq!(plain(&lines[5]), " ▒▒▒▒▒  0%");
    }

    #[test]
    fn goggles_show_the_coolant_inputs_tank() {
        let tank = Compound::from([
            ("Fluid".into(), Tag::String("minecraft:water".into())),
            ("Amount".into(), Tag::Int(1_500)),
        ]);
        let data = Compound::from([("fluids".into(), Tag::List(vec![Tag::Compound(tank)]))]);
        let mb = "<create.generic.unit.millibuckets>";
        let lines = tank_lines(&data, |id| id.to_owned());
        assert_eq!(plain(&lines[1].1), "minecraft:water");
        assert_eq!(plain(&lines[2].1), format!("1,500{mb} / 16,000{mb}"));
        assert_eq!(tank_lines(&Compound::new(), |id| id.to_owned()).len(), 2);
    }
}
