//! The fragile fluid tanks (`FragileFluidTankBlock`): one tank each, filled and drained by pipes,
//! read by comparators and goggles, and drawn with the fluid in it. They break on a physics
//! contraption upstream, which Sunrise does not have.

use mod_api::text::TextStyle;
use mod_api::{
    AnalogOutputEvent, BlockEntitySubmitEvent, BlockPart, ClientHost, Compound, FluidBoxOptions,
    FluidStack, HasAnalogOutputEvent, LevelHost, LevelRandomHost, LevelRef, ServerHost, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const TANKS: [&str; 2] = [
    "create_dragons_plus:fragile_fluid_tank",
    "create_dragons_plus:levitite_fragile_fluid_tank",
];
/// `CDPSEFluidConfig.fragileFluidTankCapacity`. A tank filled further by an older version keeps
/// what it holds.
pub const CAPACITY: u32 = 1_000;
/// The key of a block entity's tanks, which clients are sent.
pub const FLUIDS: &str = "fluids";
/// `SmartFluidTankBehaviour.SYNC_RATE`.
const SYNC_RATE: i64 = 8;

type Place = (String, [i32; 3]);

thread_local! {
    /// What each tank's clients were last sent, and when.
    static SENT: RefCell<HashMap<Place, (i64, Held)>> = RefCell::new(HashMap::new());
}

/// The fluid in a tank and how much of it; None when it is empty.
type Held = Option<(String, u32)>;

fn read(nbt: &Compound) -> Held {
    let Some(Tag::List(tanks)) = nbt.get(&FLUIDS.into()) else {
        return None;
    };
    let Some(Tag::Compound(tank)) = tanks.first() else {
        return None;
    };
    match (tank.get(&"Fluid".into()), tank.get(&"Amount".into())) {
        (Some(Tag::String(id)), Some(Tag::Int(amount))) if *amount > 0 => {
            Some((id.to_string_lossy(), *amount as u32))
        }
        _ => None,
    }
}

/// `ComparatorUtil.levelOfSmartFluidTank`.
fn signal(held: &Held) -> i32 {
    let amount = held.as_ref().map_or(0, |(_, amount)| (*amount).min(CAPACITY));
    let fill = f64::from(amount) / f64::from(CAPACITY);
    (fill * 14.0).floor() as i32 + i32::from(amount > 0)
}

/// Whether to send a tank holding `held` at `now`, having last sent `sent`.
fn due(sent: Option<&(i64, Held)>, held: &Held, now: i64) -> bool {
    match sent {
        None => true,
        Some((at, last)) => last != held && !(0..SYNC_RATE).contains(&(now - at)),
    }
}

/// Tells clients and comparators of a tank that changed. Its own writes tell nobody.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) {
    let Some(now) = level.game_time(&*host) else {
        return;
    };
    let held = read(nbt);
    let place = (level.dimension_id().to_owned(), pos);
    let send = SENT.with_borrow_mut(|sent| {
        let send = due(sent.get(&place), &held, now);
        if send {
            sent.insert(place, (now, held));
        }
        send
    });
    if send && let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.set_changed(host);
        let _ = entity.sync(host);
    }
}

pub fn forget_pos(pos: [i32; 3]) {
    SENT.with_borrow_mut(|sent| sent.retain(|(_, at), _| *at != pos));
}

/// Forgets what was sent (the server stopped).
pub fn forget() {
    SENT.with_borrow_mut(HashMap::clear);
}

pub struct TankBlock;

#[mod_api::sunrise_part]
impl BlockPart for TankBlock {
    fn has_analog_output(&self, _host: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, host: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let data = host.block_entity(pos).and_then(|entity| host.block_entity_data(entity));
        event.output = data.map_or(0, |data| signal(&read(&data)));
    }
}

/// The part of the block the fluid fills (`FragileFluidTankRenderer`), at least a sixth of it.
fn bounds(amount: u32) -> [f32; 6] {
    const MIN: f32 = 0.156_25;
    const SIZE: f32 = 0.6875;
    let fill = (amount as f32 / CAPACITY as f32).clamp(0.175, 1.0) * SIZE;
    [MIN, MIN, MIN, MIN + SIZE, MIN + fill, MIN + SIZE]
}

pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some((id, amount)) = read(event.entity.nbt()) else {
        return;
    };
    let Some(fluid) = host.fluid_key(&id) else {
        return;
    };
    let stack = FluidStack::new(fluid, amount);
    event.draw.level_light();
    event.draw.fluid_box(&stack, bounds(amount), FluidBoxOptions::new(true, 0.1));
}

fn key(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

fn colored(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// Grouped thousands (`LangNumberFormat`).
fn millibuckets(value: u32, color: &str) -> Text {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    colored(Text::literal(out).append(key("create.generic.unit.millibuckets")), color)
}

fn fluid_name(fluid: &str) -> Text {
    let name = match fluid {
        "minecraft:water" => "block.minecraft.water".to_owned(),
        "minecraft:lava" => "block.minecraft.lava".to_owned(),
        _ => format!("fluid.{}", fluid.replacen(':', ".", 1).replace('/', ".")),
    };
    Text::translate_with_fallback(name, fluid, Vec::new())
}

/// `addToGoggleTooltip`: `containedFluidTooltip`, each line with its indent.
fn lines(nbt: &Compound) -> Vec<(Text, u8)> {
    let header = (key("create.gui.goggles.fluid_container"), 0);
    match read(nbt) {
        Some((fluid, amount)) => vec![
            header,
            (colored(fluid_name(&fluid), "gray"), 1),
            (
                millibuckets(amount, "gold")
                    .append(colored(Text::literal(" / "), "gray"))
                    .append(millibuckets(CAPACITY, "dark_gray")),
                1,
            ),
        ],
        None => vec![
            header,
            (
                colored(key("create.gui.goggles.fluid_container.capacity"), "gray")
                    .append(millibuckets(CAPACITY, "gold")),
                1,
            ),
        ],
    }
}

#[cfg(not(test))]
pub fn register_goggles() {
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    fn tooltip(query: &TooltipQuery<'_>, out: &mut Vec<Text>) -> bool {
        out.extend(lines(query.data).into_iter().map(|(line, indent)| for_goggles(line, indent)));
        true
    }
    for block in TANKS {
        register_goggle_tooltip(block, tooltip).expect("valid goggle block");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(fluid: &str, amount: i32) -> Compound {
        Compound::from([(
            FLUIDS.into(),
            Tag::List(vec![Tag::Compound(Compound::from([
                ("Fluid".into(), Tag::String(fluid.into())),
                ("Amount".into(), Tag::Int(amount)),
            ]))]),
        )])
    }

    #[test]
    fn a_comparator_reads_the_tank() {
        let of = |amount| signal(&read(&holding("a:b", amount)));
        assert_eq!([0, 1, 500, 1_000].map(of), [0, 1, 8, 15]);
        assert_eq!(of(8_000), 15, "one filled by an older version");
        assert_eq!(signal(&read(&Compound::new())), 0);
    }

    #[test]
    fn goggles_name_the_fluid_or_the_room() {
        let shown = |nbt: &Compound| format!("{:?}", lines(nbt));
        let full = shown(&holding("create_dragons_plus:red_dye", 250));
        assert!(full.contains("fluid.create_dragons_plus.red_dye") && full.contains("250"));
        let empty = shown(&holding("minecraft:empty", 0));
        assert!(empty.contains("fluid_container.capacity") && empty.contains("1,000"));
    }

    #[test]
    fn clients_hear_of_changes_every_eight_ticks_at_most() {
        let (none, some) = (None, Some(("a:b".to_owned(), 5)));
        assert!(due(None, &none, 0));
        assert!(!due(Some(&(0, None)), &none, 100));
        assert!(!due(Some(&(0, None)), &some, 7));
        assert!(due(Some(&(0, None)), &some, 8));
    }

    #[test]
    fn the_fluid_drawn_stays_inside_the_glass() {
        assert_eq!(bounds(8_000)[4], 0.843_75);
        assert!((bounds(1)[4] - (0.156_25 + 0.175 * 0.6875)).abs() < 1e-6);
    }
}
