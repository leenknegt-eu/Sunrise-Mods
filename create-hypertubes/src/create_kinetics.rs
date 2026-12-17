//! Thin `#[cfg(test)]`-safe wrapper around the `create::api::kinetics` calls this port
//! makes.
//!
//! Plain `cargo test --lib` builds the mod without linking the `create` native library
//! (only `cargo sunrise-mod` links it), so every call into `create::api` lives behind
//! `#[cfg(not(test))]` here. The pattern follows the repository's shared
//! `create_kinetics.rs`.

#[cfg(not(test))]
use mod_api::Direction;
use mod_api::text::TextStyle;
use mod_api::{BlockEntityTypeKey, Compound, LevelRef, Registrar, ServerHost, Text};

const ENTRANCE: &str = "create_hypertube:hypertube_entrance";
const ACCELERATOR: &str = "create_hypertube:hypertube_accelerator";
#[cfg(not(test))]
const JUNCTION: &str = "create_hypertube:hypertube_junction";

/// The block entity types that carry kinetic parts.
pub struct KineticKinds {
    pub entrance: BlockEntityTypeKey,
    pub accelerator: BlockEntityTypeKey,
    pub junction: BlockEntityTypeKey,
}

/// Signed RPM at `pos` (`KineticBlockEntity.getSpeed`).
#[cfg(not(test))]
pub fn speed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::speed(host, level, pos)
}

#[cfg(test)]
pub fn speed(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// The stress impact of the entrance and accelerator blocks (`entranceStressImpact`,
/// `acceleratorStressImpact`, both 4 by default).
pub const STRESS_IMPACT: f32 = 4.0;

#[cfg(not(test))]
pub fn synced_keys(data: &Compound) -> Compound {
    create::api::kinetics::synced_keys(data)
}

#[cfg(test)]
pub fn synced_keys(_data: &Compound) -> Compound {
    Compound::new()
}

/// `CreateLang.number` (`LangNumberFormat`, en_us): grouped thousands, at most two decimals.
fn number(value: f32) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let (int, frac) = text.split_once('.').unwrap_or((text, ""));
    let mut grouped = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(c);
    }
    if !frac.is_empty() {
        grouped.push('.');
        grouped.push_str(frac);
    }
    grouped
}

/// `HyperEntranceBlockEntity` / `HyperAcceleratorBlockEntity.addToGoggleTooltip`, after
/// Create's own kinetic lines: `SpeedLevel.getFormattedSpeedText(speed, getSpeed() <
/// NEEDED_SPEED)` (the theoretical speed shown, the actual speed, zero when overstressed,
/// deciding the warning), then the blocked/no-speed warning or the accelerator's mode.
fn speed_tooltip_lines(
    block: &str,
    speed: f32,
    theoretical: f32,
    property: impl Fn(&str) -> bool,
) -> Vec<(Text, u8)> {
    let theoretical = theoretical.abs();
    let insufficient = speed.abs() < crate::engine::NEEDED_SPEED;
    // `IRotate.SpeedLevel.of` with Create's default medium (30) and fast (100) speeds.
    let (level, color, filled) = match theoretical {
        value if value >= 100.0 => ("fast", "light_purple", 3),
        value if value >= 30.0 => ("medium", "aqua", 2),
        value if value >= 1.0 => ("slow", "green", 1),
        _ => ("none", "dark_gray", 0),
    };
    let mut style = TextStyle::default();
    style.color = Some(if insufficient { "dark_gray" } else { color }.into());
    style.strikethrough = insufficient.then_some(true);
    // `TooltipHelper.makeProgressBar(3, level)`, then `tooltip.speedRequirement.*`, then
    // ` (N RPM) `.
    let speed_line = Text::literal(format!(" {}{} ", "█".repeat(filled), "▒".repeat(3 - filled)))
        .append(Text::translate(format!("create.tooltip.speedRequirement.{level}"), Vec::new()))
        .append(Text::literal(format!(" ({} ", number(theoretical))))
        .append(Text::translate("create.generic.unit.rpm", Vec::new()))
        .append(Text::literal(") "))
        .with_style(style);
    let mut lines = vec![(speed_line, 0)];
    let no_speed = || {
        Text::literal("▒ ")
            .append(Text::translate("tooltip.create_hypertube.entrance_no_speed", Vec::new()))
    };
    let extra = if block == ENTRANCE && property("has_block_in_front") {
        Some((Text::translate("tooltip.create_hypertube.entrance_blocked", Vec::new()), "#FF0000"))
    } else if insufficient {
        Some((no_speed(), "#FF0000"))
    } else if block == ACCELERATOR && property("accelerate") {
        Some((Text::translate("block.hypertube.hyper_accelerator.accelerate_mode", Vec::new()), "#FFFF00"))
    } else if block == ACCELERATOR {
        Some((Text::translate("block.hypertube.hyper_accelerator.brake_mode", Vec::new()), "#FF8800"))
    } else {
        None
    };
    if let Some((line, color)) = extra {
        let mut style = TextStyle::default();
        style.color = Some(color.into());
        // Upstream prefixes five spaces: `forGoggles` with indent 1.
        lines.push((line.with_style(style), 1));
    }
    lines
}

#[cfg(not(test))]
fn speed_tooltip(query: &create::api::goggles::TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
    use create::api::kinetics::client;
    let host = query.host();
    let level = query.level();
    let pos = query.pos();
    let (Some(block), Some(speed), Some(theoretical)) = (
        query.state.block().id(host),
        client::speed(host, level, pos),
        client::theoretical_speed(host, level, pos),
    ) else {
        return false;
    };
    lines.extend(speed_tooltip_lines(block, speed, theoretical, |name| query.property(name) == Some("true"))
        .into_iter().map(|(line, indent)| create::api::goggles::for_goggles(line, indent)));
    true
}

/// The axis of a facing direction.
#[cfg(not(test))]
fn axis_of(direction: Direction) -> create::api::kinetics::Axis {
    use create::api::kinetics::Axis;
    match direction {
        Direction::East | Direction::West => Axis::X,
        Direction::Up | Direction::Down => Axis::Y,
        Direction::North | Direction::South => Axis::Z,
    }
}

/// Register the kinetic parts of the entrance, accelerator and junction.
#[cfg(not(test))]
fn facing_of(q: &create::api::kinetics::PartQuery<'_>) -> Direction {
    q.property("facing")
        .and_then(crate::math::direction_from_name)
        .unwrap_or(Direction::North)
}

#[cfg(not(test))]
pub fn register_parts(r: &mut dyn Registrar, kinds: &KineticKinds) {
    use create::api::kinetics::{Cog, KineticPart, register_part};

    // HyperEntranceBlock is an ICogWheel (small) on its facing axis and applies stress.
    let entrance = register_part(
        r,
        ENTRANCE,
        &kinds.entrance,
        |q| {
            Some(
                KineticPart::shaft(axis_of(facing_of(q)))
                    .with_cog(Cog::Small)
                    .with_impact(STRESS_IMPACT),
            )
        },
    );
    if let Err(error) = entrance {
        log::error!("create_hypertube: entrance kinetic part refused: {error:?}");
    }

    // HyperAcceleratorBlock is also a small cogwheel.
    let accelerator = register_part(
        r,
        ACCELERATOR,
        &kinds.accelerator,
        |q| {
            Some(
                KineticPart::shaft(axis_of(facing_of(q)))
                    .with_cog(Cog::Small)
                    .with_impact(STRESS_IMPACT),
            )
        },
    );
    if let Err(error) = accelerator {
        log::error!("create_hypertube: accelerator kinetic part refused: {error:?}");
    }

    // HyperJunctionBlock is a plain kinetic block on its facing axis.
    let junction = register_part(
        r,
        JUNCTION,
        &kinds.junction,
        |q| Some(KineticPart::shaft(axis_of(facing_of(q))).with_impact(STRESS_IMPACT)),
    );
    if let Err(error) = junction {
        log::error!("create_hypertube: junction kinetic part refused: {error:?}");
    }
    // HyperJunctionBlockEntity's goggle hook only starts route pulses (TubePulseRenderer) and
    // adds no lines, so the junction keeps just Create's own kinetic lines.
    for block in [ENTRANCE, ACCELERATOR] {
        if let Err(error) = create::api::goggles::register_goggle_tooltip(block, speed_tooltip) {
            log::error!("create_hypertube: speed tooltip refused: {error}");
        }
    }
}

#[cfg(test)]
pub fn register_parts(_r: &mut dyn Registrar, kinds: &KineticKinds) {
    let _ = (kinds.entrance, kinds.accelerator, kinds.junction);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stress_matches_upstream_defaults() {
        assert_eq!(STRESS_IMPACT, 4.0);
    }

    #[test]
    fn goggles_use_actual_speed_for_warnings_and_show_theoretical_rpm() {
        // Overstressed (actual 0) at 32 theoretical RPM: struck through, with the warning.
        let entrance = speed_tooltip_lines(ENTRANCE, 0.0, -32.0, |_| false);
        assert_eq!(entrance[0].0.content, Text::literal(" ██▒ ").content);
        assert_eq!(entrance[0].0.style.strikethrough, Some(true));
        assert_eq!(entrance[0].0.style.color.as_deref(), Some("dark_gray"));
        assert_eq!(entrance[0].0.children[1], Text::literal(" (32 "));
        assert_eq!(entrance[0].0.children[3], Text::literal(") "));
        assert_eq!(entrance[1].0.children[0], Text::translate("tooltip.create_hypertube.entrance_no_speed", Vec::new()));
        assert_eq!(entrance[1].1, 1);
        let blocked = speed_tooltip_lines(ENTRANCE, 0.0, 0.0, |name| name == "has_block_in_front");
        assert_eq!(blocked[1].0.content, Text::translate("tooltip.create_hypertube.entrance_blocked", Vec::new()).content);
        let accelerator = speed_tooltip_lines(ACCELERATOR, -16.0, -16.0, |name| name == "accelerate");
        assert_eq!(accelerator[0].0.style.strikethrough, None);
        assert_eq!(accelerator[0].0.style.color.as_deref(), Some("green"));
        assert_eq!(accelerator[1].0.content, Text::translate("block.hypertube.hyper_accelerator.accelerate_mode", Vec::new()).content);
        let braking = speed_tooltip_lines(ACCELERATOR, 128.0, 128.0, |_| false);
        assert_eq!(braking[0].0.children[1], Text::literal(" (128 "));
        assert_eq!(braking[1].0.content, Text::translate("block.hypertube.hyper_accelerator.brake_mode", Vec::new()).content);
        // An accelerator ignores `has_block_in_front` (only the entrance has it).
        let slow = speed_tooltip_lines(ACCELERATOR, 2.0, 2.5, |_| true);
        assert_eq!(slow[0].0.children[1], Text::literal(" (2.5 "));
        assert_eq!(slow[1].0.children[0], Text::translate("tooltip.create_hypertube.entrance_no_speed", Vec::new()));
    }

    #[test]
    fn numbers_format_as_create_lang() {
        assert_eq!(number(0.0), "0");
        assert_eq!(number(12.345), "12.35");
        assert_eq!(number(1234.5), "1,234.5");
    }
}
