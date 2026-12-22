//! What Create's goggles show of the fuel tanks and the track switches, from the data their
//! block entities send to clients.

use crate::engine::SwitchDirection;
use mod_api::text::TextStyle;
use mod_api::{Compound, Tag, Text};

/// The game's key for a block's tanks in its block entity.
pub const FLUIDS: &str = "fluids";

/// A line and how far it is indented.
pub type Line = (Text, u8);

fn key(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// `text` in a named colour (`LangBuilder.style`).
pub fn colored(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// Grouped thousands (`%,d`).
fn grouped(value: i32) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn millibuckets(value: i32, color: &str) -> Text {
    let amount = Text::literal(grouped(value));
    colored(
        amount.append(key("create.generic.unit.millibuckets")),
        color,
    )
}

/// `FluidStack.getHoverName`: vanilla's fluids by their block, others by `fluid.<mod>.<name>`.
fn fluid_name(fluid: &str) -> Text {
    let name = match fluid {
        "minecraft:water" => "block.minecraft.water".to_owned(),
        "minecraft:lava" => "block.minecraft.lava".to_owned(),
        _ => format!("fluid.{}", fluid.replacen(':', ".", 1).replace('/', ".")),
    };
    Text::translate_with_fallback(name, fluid, Vec::new())
}

/// The fluid in the first tank of a block entity's data, and how much.
fn held(data: &Compound) -> Option<(String, i32)> {
    let Some(Tag::List(tanks)) = data.get(&FLUIDS.into()) else {
        return None;
    };
    let Some(Tag::Compound(tank)) = tanks.first() else {
        return None;
    };
    match (tank.get(&"Fluid".into()), tank.get(&"Amount".into())) {
        (Some(Tag::String(fluid)), Some(Tag::Int(amount))) if *amount > 0 => {
            let fluid = fluid.to_string_lossy();
            (fluid != "minecraft:empty").then_some((fluid, *amount))
        }
        _ => None,
    }
}

/// `IHaveGoggleInformation.containedFluidTooltip` for one tank of `capacity` mB.
pub fn tank_lines(data: &Compound, capacity: i32) -> Vec<Line> {
    let mut lines = vec![(key("create.gui.goggles.fluid_container"), 0)];
    match held(data) {
        Some((fluid, amount)) => {
            lines.push((colored(fluid_name(&fluid), "gray"), 1));
            let line = Text::literal("")
                .append(millibuckets(amount, "gold"))
                .append(colored(Text::literal(" / "), "gray"))
                .append(millibuckets(capacity, "dark_gray"));
            lines.push((line, 1));
        }
        None => lines.push((
            colored(key("create.gui.goggles.fluid_container.capacity"), "gray")
                .append(millibuckets(capacity, "gold")),
            1,
        )),
    }
    lines
}

/// `TrackSwitchBlockEntity.addToGoggleTooltip`; nothing for a switch whose state is not known.
pub fn switch_lines(data: &Compound) -> Vec<Line> {
    let Some(direction) = SwitchDirection::read(data) else {
        return Vec::new();
    };
    let state = format!("railways.switch.state.{}", direction.name());
    vec![
        (key("railways.tooltip.switch.header"), 0),
        (colored(key("railways.tooltip.switch.state"), "yellow"), 0),
        (colored(key(&state), "yellow"), 0),
    ]
}

/// Register the tooltips with Create.
#[cfg(not(test))]
pub fn register() {
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};

    fn show(lines: Vec<Line>, out: &mut Vec<Text>) -> bool {
        let any = !lines.is_empty();
        out.extend(lines.into_iter().map(|(text, by)| for_goggles(text, by)));
        any
    }
    fn tank(query: &TooltipQuery<'_>, out: &mut Vec<Text>) -> bool {
        show(tank_lines(query.data, crate::FUEL_TANK_CAPACITY_MB), out)
    }
    fn switch(query: &TooltipQuery<'_>, out: &mut Vec<Text>) -> bool {
        show(switch_lines(query.data), out)
    }
    let refused = [register_goggle_tooltip("railways:fuel_tank", tank)]
        .into_iter()
        .chain(crate::switches::BLOCKS.map(|block| register_goggle_tooltip(block, switch)))
        .filter_map(Result::err);
    for e in refused {
        log::error!("a goggle tooltip was refused: {e:?}");
    }
}

#[cfg(test)]
pub fn register() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn tank(fluid: &str, amount: i32) -> Compound {
        let tank = Compound::from([
            ("Fluid".into(), Tag::String(fluid.into())),
            ("Amount".into(), Tag::Int(amount)),
        ]);
        Compound::from([(FLUIDS.into(), Tag::List(vec![Tag::Compound(tank)].into()))])
    }

    #[test]
    fn a_tank_shows_its_fluid_and_fill() {
        let lines = tank_lines(&tank("minecraft:lava", 1_250), 8_000);
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[1].0,
            colored(key_of("block.minecraft.lava", "minecraft:lava"), "gray")
        );
        let fill = Text::literal("")
            .append(millibuckets(1_250, "gold"))
            .append(colored(Text::literal(" / "), "gray"))
            .append(millibuckets(8_000, "dark_gray"));
        assert_eq!(lines[2], (fill, 1));
        assert_eq!(grouped(1_250), "1,250");
    }

    fn key_of(key: &str, fallback: &str) -> Text {
        Text::translate_with_fallback(key.to_owned(), fallback, Vec::new())
    }

    #[test]
    fn an_empty_tank_shows_its_capacity() {
        let capacity = colored(key("create.gui.goggles.fluid_container.capacity"), "gray")
            .append(millibuckets(8_000, "gold"));
        for data in [
            Compound::new(),
            tank("minecraft:empty", 0),
            tank("minecraft:water", 0),
        ] {
            assert_eq!(tank_lines(&data, 8_000)[1..], [(capacity.clone(), 1)]);
        }
    }

    #[test]
    fn a_switch_shows_the_way_it_is_set() {
        let mut data = Compound::new();
        assert_eq!(switch_lines(&data), Vec::new());
        SwitchDirection::Left.write(&mut data);
        let lines = switch_lines(&data);
        assert_eq!(lines.len(), 3);
        assert_eq!(
            lines[2].0,
            colored(key("railways.switch.state.reverse_left"), "yellow")
        );
    }
}
