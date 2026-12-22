//! The fluid gauge (`FluidGaugeBlock`): it hangs on a tank, its needle shows how full that tank
//! is, and goggles read the tank through it. The server sends the tank's contents when they
//! change; `create::api` has no read of a boiler, so on one the gauge shows its water.

use crate::create_kinetics::{parse_direction, state_facing};
use crate::hatch::hang;
use mod_api::text::TextStyle;
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent,
    BlockPart, BlockState, ClientHost, Compound, Direction, FLUIDS, FluidKey, FluidResource,
    HostBlockStates, LevelRef, LevelSide, Registrar, ResourceHandler, ServerHost,
    StateForPlacementEvent, Tag, Text,
};

pub const FLUID_GAUGE: &str = "dndesires:fluid_gauge";
/// The needle, drawn turning by the block entity.
pub const NEEDLE: &str = "dndesires:block/fluid_gauge/needle";

/// One tank as the gauge reads it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tank {
    /// The fluid's id, empty for none.
    pub fluid: String,
    pub amount: i32,
    pub capacity: i32,
}

/// The key of the tanks in the block entity's data, saved and sent to clients.
pub const TANKS: &str = "Tanks";

/// The tanks as they are saved and sent. No list at all: there is nothing to read there.
pub fn to_tag(tanks: Option<&[Tank]>) -> Tag {
    let tanks = tanks.map(|tanks| {
        Tag::List(
            tanks
                .iter()
                .map(|tank| {
                    Tag::compound([
                        ("Fluid", Tag::String(tank.fluid.as_str().into())),
                        ("Amount", Tag::Int(tank.amount)),
                        ("Capacity", Tag::Int(tank.capacity)),
                    ])
                })
                .collect(),
        )
    });
    tanks.unwrap_or(Tag::Byte(0))
}

/// The tanks in the data, None where the gauge hangs on none.
pub fn from_data(data: &Compound) -> Option<Vec<Tank>> {
    let Some(Tag::List(list)) = data.get(&TANKS.into()) else {
        return None;
    };
    Some(
        list.iter()
            .filter_map(|tag| {
                let Tag::Compound(tag) = tag else { return None };
                let int = |key: &str| match tag.get(&key.into()) {
                    Some(Tag::Int(n)) => (*n).max(0),
                    _ => 0,
                };
                let fluid = match tag.get(&"Fluid".into()) {
                    Some(Tag::String(id)) => id.to_string_lossy(),
                    _ => String::new(),
                };
                Some(Tank {
                    fluid,
                    amount: int("Amount"),
                    capacity: int("Capacity"),
                })
            })
            .collect(),
    )
}

/// How full the first tank is, 0 to 1: the needle's place.
pub fn fullness(tanks: Option<&[Tank]>) -> f32 {
    match tanks.and_then(<[Tank]>::first) {
        Some(tank) if tank.capacity > 0 => {
            (tank.amount as f32 / tank.capacity as f32).clamp(0.0, 1.0)
        }
        _ => 0.0,
    }
}

/// The needle's angle about its pin, from upright: to the left when empty, over the top, to the
/// right when full (`FluidGaugeRenderer`).
fn needle_angle(fullness: f32) -> f32 {
    -180.0 * fullness + 90.0
}

pub fn register(r: &mut dyn Registrar) {
    let kind = r
        .block_entity_type("fluid_gauge")
        .blocks(&[FLUID_GAUGE])
        .build();
    let _ = r.block_entity_part(&kind, FluidGauge);
    #[cfg(not(test))]
    let _ = create::api::goggles::register_goggle_tooltip(FLUID_GAUGE, |query, lines| {
        let Some(tanks) = from_data(query.data) else {
            return false;
        };
        let read = tank_lines(&tanks, |fluid| query.host().fluid_name(fluid));
        let any = !read.is_empty();
        for (text, indent) in read {
            lines.push(create::api::goggles::for_goggles(text, indent));
        }
        any
    });
}

struct FluidGauge;

#[mod_api::sunrise_part]
impl BlockPart for FluidGauge {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        hang(level, event)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for FluidGauge {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos, state, old)) = event.subject.with_view(|view| {
            let old = view.nbt().get(&TANKS.into()).cloned();
            (view.level(), view.position(), view.state(), old)
        }) else {
            return;
        };
        let host = event.subject.host();
        let facing = {
            let facts = host.block_states();
            state.property(&facts, "facing").ok().flatten().and_then(parse_direction)
        };
        let Some(facing) = facing else {
            return;
        };
        let by = facing.normal();
        let target = [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]];
        let now = to_tag(read_tanks(host, level, target).as_deref());
        if old.as_ref() == Some(&now) {
            return;
        }
        event
            .subject
            .with_view(|mut view| view.set_nbt(TANKS.into(), Some(now)));
        let host = event.subject.host();
        if let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.set_changed(host);
            let _ = entity.sync(host);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let tanks = event.entity.nbt().get(&TANKS.into())?.clone();
        Some(Compound::from([(TANKS.into(), tanks)]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let facing = state_facing(host, event.state).unwrap_or(Direction::North);
        let full = fullness(from_data(event.entity.nbt()).as_deref());
        let (pos, draw) = (event.pos, &mut *event.draw);
        draw.push();
        // The model lies on the north side of its block, as the gauge does facing north.
        let turn = crate::filter::horizontal_angle(facing) - 180.0;
        draw.rotate_about([0.0, 1.0, 0.0], turn, [0.5; 3]);
        draw.rotate_about([0.0, 0.0, 1.0], needle_angle(full), [0.5, 0.375, 0.0]);
        crate::create_kinetics::draw_model(draw, NEEDLE, pos);
        draw.pop();
        draw.keep();
    }
}

/// The tanks of the block at `pos`, None when it holds no fluids at all.
fn read_tanks(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<Vec<Tank>> {
    let tanks = level.capability(host, &FLUIDS, pos, None)?;
    Some(read(host, &*tanks))
}

/// What each of a handler's tanks holds.
pub fn read(host: &mut dyn ServerHost, tanks: &dyn ResourceHandler<FluidResource>) -> Vec<Tank> {
    (0..tanks.size(host))
        .map(|index| {
            let amount = tanks.amount_int(host, index);
            let fluid = tanks
                .resource(host, index)
                .filter(|_| amount > 0)
                .and_then(|fluid| fluid_id(&*host, fluid.fluid().key()?))
                .unwrap_or_default();
            Tank {
                fluid,
                amount,
                capacity: tanks.capacity_int(host, index, None),
            }
        })
        .collect()
}

#[cfg(not(test))]
fn fluid_id(host: &dyn ServerHost, key: FluidKey) -> Option<String> {
    key.id(host).map(str::to_owned)
}

#[cfg(test)]
fn fluid_id(host: &dyn ServerHost, key: FluidKey) -> Option<String> {
    ["minecraft:water", "minecraft:lava"]
        .into_iter()
        .find(|id| host.fluid_key(id) == Some(key))
        .map(str::to_owned)
}

fn key(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// `text` in a named colour (`LangBuilder.style(ChatFormatting)`).
pub fn colored(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// Thousands grouped (`LangNumberFormat`).
fn grouped(value: i32) -> String {
    let digits = value.max(0).to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

fn millibuckets(value: i32, color: &str) -> Text {
    colored(
        Text::literal(grouped(value)).append(key("create.generic.unit.millibuckets")),
        color,
    )
}

/// An amount over a capacity, as goggles show a tank.
pub fn amount_line(amount: i32, capacity: i32, color: &str) -> Text {
    Text::literal("")
        .append(millibuckets(amount, color))
        .append(colored(Text::literal(" / "), "gray"))
        .append(millibuckets(capacity, "dark_gray"))
}

/// The line that heads a tank in goggles.
pub fn tank_header() -> Text {
    key("create.gui.goggles.fluid_container")
}

/// A fluid's name in goggles.
pub fn name_line(name: String) -> Text {
    colored(Text::literal(name), "gray")
}

/// The line of an empty tank.
pub fn capacity_line(capacity: i32) -> Text {
    colored(key("create.gui.goggles.fluid_container.capacity"), "gray")
        .append(millibuckets(capacity, "gold"))
}

/// `IHaveGoggleInformation.containedFluidTooltip`: each line with its indent. One empty tank
/// shows its capacity; several empty ones nothing. `name` names a fluid by its id.
pub fn tank_lines(tanks: &[Tank], name: impl Fn(&str) -> String) -> Vec<(Text, u8)> {
    let mut lines: Vec<(Text, u8)> = Vec::new();
    for tank in tanks.iter().filter(|tank| !tank.fluid.is_empty()) {
        lines.push((name_line(name(&tank.fluid)), 1));
        lines.push((amount_line(tank.amount, tank.capacity, "gold"), 1));
    }
    if let ([only], true) = (tanks, lines.is_empty()) {
        lines.push((capacity_line(only.capacity), 1));
    }
    if !lines.is_empty() {
        lines.insert(0, (tank_header(), 0));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::{FakeHost, FakeTank};
    use mod_api::FluidStack;

    fn tank(fluid: &str, amount: i32, capacity: i32) -> Tank {
        Tank {
            fluid: fluid.into(),
            amount,
            capacity,
        }
    }

    #[test]
    fn it_reads_the_tanks_it_hangs_on() {
        let mut host = FakeHost::new();
        host.registries
            .resolve_fluids(["minecraft:water", "minecraft:lava"])
            .unwrap();
        let level = host.level.level();
        let mut first = FakeTank::new(4_000);
        let water = (&host as &dyn mod_api::Host).fluid_key("minecraft:water");
        first.held = water.map(|water| FluidStack::new(water, 1_500));
        host.level.block_entity([0, 64, 0]).tanks = vec![first, FakeTank::new(1_000)];
        host.level.block_entity([5, 64, 0]);
        let read = read_tanks(&mut host, level, [0, 64, 0]);
        assert_eq!(
            read,
            Some(vec![tank("minecraft:water", 1_500, 4_000), tank("", 0, 1_000)])
        );
        assert_eq!(read_tanks(&mut host, level, [9, 64, 0]), None);
    }

    #[test]
    fn what_is_sent_is_what_was_read() {
        let tanks = vec![tank("minecraft:water", 12, 8_000), tank("", 0, 500)];
        let data = Compound::from([(TANKS.into(), to_tag(Some(&tanks)))]);
        assert_eq!(from_data(&data), Some(tanks));
        // A tank taken away overwrites what the client had.
        let data = Compound::from([(TANKS.into(), to_tag(None))]);
        assert_eq!(from_data(&data), None);
        assert_eq!(from_data(&Compound::new()), None);
    }

    #[test]
    fn the_needle_goes_from_empty_to_full() {
        assert_eq!(fullness(None), 0.0);
        assert_eq!(fullness(Some(&[tank("", 0, 0)])), 0.0);
        assert_eq!(fullness(Some(&[tank("a:b", 500, 1_000)])), 0.5);
        assert_eq!(fullness(Some(&[tank("a:b", 5_000, 1_000)])), 1.0);
        assert_eq!(needle_angle(0.0), 90.0);
        assert_eq!(needle_angle(1.0), -90.0);
    }

    #[test]
    fn goggles_list_the_filled_tanks() {
        let lines = |tanks: &[Tank]| tank_lines(tanks, str::to_uppercase);
        let read = lines(&[tank("a:b", 5, 10), tank("", 0, 10)]);
        assert_eq!(read.len(), 3);
        assert_eq!(read[1].0, name_line("A:B".into()));
        assert_eq!(read[2].0, amount_line(5, 10, "gold"));
        assert_eq!(lines(&[tank("", 0, 10)]).len(), 2);
        assert!(lines(&[tank("", 0, 10), tank("", 0, 10)]).is_empty());
        assert!(lines(&[]).is_empty());
        assert_eq!(grouped(1_234_567), "1,234,567");
        assert_eq!(grouped(999), "999");
    }
}
