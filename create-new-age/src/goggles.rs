//! What goggles show of the machines (`addToGoggleTooltip`), and the figures their clients are
//! sent for it.

use crate::engine::{GENERATOR_PLAIN_IMPACT, MachineKind, MachineNode};
use crate::heat::{ENGINE_TIERS, HEATER_TIERS, MAX_HEAT, MAX_ROD_HEAT};
use mod_api::text::TextStyle;
use mod_api::{Compound, Tag, Text};

/// The keys the figures are sent under.
pub const HEAT: &str = "ShownHeat";
pub const FIGURE: &str = "ShownFigure";
pub const FUEL: &str = "ShownFuel";
const STORED: &str = "ShownStored";
const CAPACITY: &str = "ShownCapacity";
const FLOW: &str = "ShownFlow";
/// A coil's stress impact, its magnets' included.
pub const IMPACT: &str = "MagImpact";
pub const KEYS: [&str; 7] = [HEAT, FIGURE, FUEL, STORED, CAPACITY, FLOW, IMPACT];

const POSTFIXES: [&str; 6] = ["", "K", "M", "B", "T", "Q"];

fn scaled(mut n: f64) -> (f64, &'static str) {
    let mut d = 0;
    while n >= 1000.0 && d + 1 < POSTFIXES.len() {
        n /= 1000.0;
        d += 1;
    }
    (n, POSTFIXES[d])
}

/// `StringFormatUtil.formatFloat`.
pub fn float(n: f32) -> String {
    let (n, postfix) = scaled(f64::from(n));
    format!("{n:.1}{postfix}")
}

/// `StringFormatUtil.formatLong`.
pub fn long(n: i64) -> String {
    let (short, postfix) = scaled(n as f64);
    if n >= 1000 && short.fract() != 0.0 {
        format!("{short:.1}{postfix}")
    } else {
        format!("{}{postfix}", short as i64)
    }
}

fn tr(key: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("create.tooltip.create_new_age.{key}"), args)
}

fn styled(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    text.with_style(style)
}

type Lines = Vec<(u8, Text)>;

/// A heading, and the figure under it.
fn figure(lines: &mut Lines, indent: u8, heading: &str, key: &str, args: &[String]) {
    lines.push((indent, styled(tr(heading, Vec::new()), "gray")));
    let args = args.iter().map(Text::literal).collect();
    lines.push((indent + 1, styled(tr(key, args), "aqua")));
}

fn degrees(heat: f32) -> Text {
    tr("temperature", vec![Text::literal(float(heat))])
}

/// `HeatBlockEntity.addToolTips`: how hot it is of what it can hold, and what its heat does.
fn heat_lines(lines: &mut Lines, heat: f32, most: f32, tiers: &[f32], tier: f32) {
    let color = match heat / most {
        share if share >= 1.0 => "dark_red",
        share if share >= 0.9 => "red",
        share if share >= 0.75 => "gold",
        share if share >= 0.65 => "yellow",
        _ => "aqua",
    };
    let of = Text::literal(" / ").append(degrees(most));
    let line = Text::literal("").append(styled(degrees(heat), color)).append(styled(of, "dark_gray"));
    lines.push((1, line));
    for (i, needs) in tiers.iter().enumerate() {
        let next = tiers.get(i + 1).copied().unwrap_or(f32::MAX);
        if *needs <= tier && tier < next {
            lines.push((0, styled(Text::literal("> ").append(degrees(*needs)), "gray")));
        } else {
            lines.push((2, styled(degrees(*needs), "dark_gray")));
        }
    }
}

fn read_float(data: &Compound, key: &str) -> Option<f32> {
    match data.get(&key.into()) {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)).filter(|f| f.is_finite()),
        _ => None,
    }
}

fn read_long(data: &Compound, key: &str) -> Option<i64> {
    match data.get(&key.into()) {
        Some(Tag::Long(n)) => Some(*n),
        _ => None,
    }
}

/// The heat and fuel a block had when a contraption picked it up.
pub fn carried(data: &Compound) -> (f32, i32) {
    let fuel = match data.get(&FUEL.into()) {
        Some(Tag::Int(n)) => *n,
        _ => 0,
    };
    (
        read_float(data, HEAT).unwrap_or(0.0).clamp(0.0, MAX_ROD_HEAT),
        fuel.clamp(0, crate::heat::MAX_ROD_FUEL),
    )
}

/// What a block's clients are sent; nothing for the blocks goggles tell no changing figure of.
pub fn shown(node: &MachineNode) -> Option<Compound> {
    let kind = node.kind;
    let float = |f: f32| Tag::Float(f.to_bits());
    let long = |n: u64| Tag::Long(i64::try_from(n).unwrap_or(i64::MAX));
    let mut data = Compound::new();
    if kind.is_heat_node() {
        data.insert(HEAT.into(), float(node.heat));
        data.insert(FIGURE.into(), float(node.figure));
        if kind == MachineKind::ReactorRod {
            data.insert(FUEL.into(), Tag::Int(node.fuel));
        }
    } else if kind == MachineKind::CarbonBrushes {
        data.insert(FLOW.into(), long(node.makes));
    } else if kind.takes() {
        data.insert(STORED.into(), long(node.stored_fe));
        data.insert(CAPACITY.into(), long(node.capacity()));
        if kind.is_motor() {
            data.insert(FLOW.into(), long(node.used));
        } else if kind.is_energiser() {
            data.insert(FLOW.into(), node.charging.map_or(Tag::Long(-1), long));
        }
    }
    (!data.is_empty()).then_some(data)
}

/// What goggles show of a block, each line with its indent; None before the server told its
/// figures. `rpm` is the block's own speed as its client has it.
pub fn lines<'a>(
    kind: MachineKind,
    property: impl Fn(&str) -> Option<&'a str>,
    data: &Compound,
    rpm: f32,
) -> Option<Lines> {
    let mut lines = Vec::new();
    let out = &mut lines;
    let ps = "temperature.ps";
    match kind {
        MachineKind::GeneratorCoil => {
            let impact = read_float(data, IMPACT).unwrap_or(0.0).max(GENERATOR_PLAIN_IMPACT);
            let share = (impact - GENERATOR_PLAIN_IMPACT) / impact;
            figure(out, 1, "efficiency", "percent", &[format!("{:.1}", share * 100.0)]);
        }
        MachineKind::ElectricalConnector => {
            out.push((0, tr("connector_info", Vec::new())));
            out.push((0, styled(tr("mode", Vec::new()), "gray")));
            let mode = property("mode")?;
            out.push((1, styled(tr(&format!("connector_mode.{mode}"), Vec::new()), "aqua")));
        }
        MachineKind::CarbonBrushes => {
            out.push((0, tr("energy_stats", Vec::new())));
            figure(out, 0, "energy_output", "energy_per_tick", &[long(read_long(data, FLOW)?)]);
        }
        MachineKind::HeatPump => {
            figure(out, 1, "pump", ps, &[float(read_float(data, FIGURE)?)]);
        }
        MachineKind::ReactorFuelAcceptor => return None,
        kind if kind.is_heat_node() => {
            let heat = read_float(data, HEAT)?;
            let makes = read_float(data, FIGURE)?;
            let most = if kind == MachineKind::ReactorRod { MAX_ROD_HEAT } else { MAX_HEAT };
            match kind {
                MachineKind::Heater => {
                    let blaze = property("blaze")?;
                    let releases = HEATER_TIERS.iter().find(|t| t.1 == blaze).map_or(0.0, |t| t.0);
                    heat_lines(out, heat, most, &HEATER_TIERS.map(|t| t.0), releases);
                    figure(out, 1, "releasing", ps, &[float(releases)]);
                }
                MachineKind::StirlingEngine => {
                    let uses = rpm.abs() * 3.125;
                    heat_lines(out, heat, most, &ENGINE_TIERS.map(|t| t.0), uses);
                    figure(out, 1, "using", ps, &[float(uses)]);
                }
                MachineKind::ReactorHeatVent => {
                    heat_lines(out, heat, most, &[], 0.0);
                    figure(out, 1, "extracting", "temperature", &[float(makes)]);
                }
                MachineKind::HeatPipe => {
                    heat_lines(out, heat, most, &[], 0.0);
                    if makes > 0.05 {
                        figure(out, 1, "generating", ps, &[float(makes)]);
                    }
                }
                _ => {
                    heat_lines(out, heat, most, &[], 0.0);
                    figure(out, 1, "generating", ps, &[float(makes)]);
                }
            }
            if kind == MachineKind::ReactorRod {
                // The jar has no words for this one.
                let words = Text::translate("create_new_age.sunrise.goggles.fuel_left", Vec::new());
                out.push((1, styled(words, "gray")));
                let (_, fuel) = carried(data);
                out.push((2, styled(Text::literal(float(fuel as f32)), "aqua")));
            }
        }
        kind => {
            let stored = [long(read_long(data, STORED)?), long(read_long(data, CAPACITY)?)];
            if kind.is_energiser() {
                out.push((0, tr("energy_stats", Vec::new())));
            }
            figure(out, 0, "energy_stored", "energy_storage", &stored);
            let flow = read_long(data, FLOW);
            if kind.is_motor() {
                figure(out, 0, "using", "energy_per_tick", &[long(flow?)]);
            } else if let Some(charging) = flow.filter(|f| *f >= 0) {
                figure(out, 0, "energy_usage", "energy_per_tick", &[long(charging)]);
            }
        }
    }
    Some(lines)
}

/// Registers the lines of every machine that has some.
#[cfg(not(test))]
pub fn register() {
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    fn tooltip(q: &TooltipQuery<'_>, out: &mut Vec<Text>) -> bool {
        let Some(kind) = q.state.block().id(q.host()).and_then(MachineKind::from_block_id) else {
            return false;
        };
        let rpm = crate::create_kinetics::client_speed(q.host(), q.level(), q.pos()).unwrap_or(0.0);
        let Some(lines) = lines(kind, |name| q.property(name), q.data, rpm) else {
            return false;
        };
        out.extend(lines.into_iter().map(|(indent, text)| for_goggles(text, indent)));
        true
    }
    for kind in MachineKind::ALL.into_iter().filter(|k| *k != MachineKind::ReactorFuelAcceptor) {
        if let Err(e) = register_goggle_tooltip(kind.block_id(), tooltip) {
            log::error!("{}'s goggle lines were refused: {e}", kind.block_id());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(node: &MachineNode, property: Option<&'static str>, rpm: f32) -> String {
        let data = shown(node).unwrap_or_default();
        format!("{:?}", lines(node.kind, |_| property, &data, rpm).expect("figures"))
    }

    #[test]
    fn figures_are_written_as_upstream_writes_them() {
        assert_eq!((float(5.0), float(1_250.0)), ("5.0".into(), "1.2K".into()));
        for (n, text) in
            [(999, "999"), (1_000, "1K"), (16_000, "16K"), (1_500, "1.5K"), (2_000_000, "2M")]
        {
            assert_eq!(long(n), text);
        }
    }

    #[test]
    fn a_heater_shows_its_heat_and_which_of_its_tiers_it_burns_at() {
        let mut node = MachineNode::new(MachineKind::Heater);
        node.heat = 7_600.0;
        let text = told(&node, Some("kindled"), 0.0);
        for part in ["7.6K", "10.0K", "gold", "> ", "releasing", "400.0"] {
            assert!(text.contains(part), "{part} in {text}");
        }
        assert!(!told(&node, Some("none"), 0.0).contains("> "));
    }

    #[test]
    fn a_rod_shows_its_fuel_and_an_engine_the_heat_its_speed_takes() {
        let mut rod = MachineNode::new(MachineKind::ReactorRod);
        (rod.heat, rod.figure, rod.fuel) = (26_000.0, 600.0, 28_800);
        let text = told(&rod, None, 0.0);
        for part in ["dark_red", "600.0", "28.8K"] {
            assert!(text.contains(part), "{part} in {text}");
        }
        let engine = MachineNode::new(MachineKind::StirlingEngine);
        assert!(told(&engine, None, -32.0).contains("> "), "at either way round");
    }

    #[test]
    fn a_motor_shows_what_it_uses_and_an_energiser_only_while_it_charges() {
        let mut motor = MachineNode::new(MachineKind::BasicMotor);
        (motor.stored_fe, motor.used) = (8_000, 15);
        let text = told(&motor, None, 0.0);
        for part in ["8K", "16K", "energy_per_tick", "15"] {
            assert!(text.contains(part), "{part} in {text}");
        }
        let mut energiser = MachineNode::new(MachineKind::BasicEnergiser);
        assert!(!told(&energiser, None, 16.0).contains("energy_usage"));
        energiser.charging = Some(0);
        assert!(told(&energiser, None, 16.0).contains("energy_usage"));
    }

    #[test]
    fn nothing_is_shown_before_the_server_told() {
        for kind in [MachineKind::HeatPipe, MachineKind::BasicMotor, MachineKind::CarbonBrushes] {
            assert!(lines(kind, |_| None, &Compound::new(), 0.0).is_none());
        }
    }

    #[test]
    fn heat_and_fuel_come_back_off_a_contraption_within_what_a_block_can_hold() {
        let mut rod = MachineNode::new(MachineKind::ReactorRod);
        (rod.heat, rod.fuel) = (1_234.5, 900);
        assert_eq!(carried(&shown(&rod).expect("figures")), (1_234.5, 900));
        let wild = Compound::from([
            (HEAT.into(), Tag::Float(f32::INFINITY.to_bits())),
            (FUEL.into(), Tag::Int(-5)),
        ]);
        assert_eq!(carried(&wild), (0.0, 0));
        assert_eq!(carried(&Compound::new()), (0.0, 0));
    }
}
