//! What the goggles show of the port's machines (`IHaveGoggleInformation.addToGoggleTooltip`), and
//! the block entity data their clients are sent for it.
//!
//! The lines are built from the synced data alone. They are plain code, tested here; registering
//! them with Create is built only outside tests.

use crate::create_kinetics;
use crate::machines::{
    BULK_FERMENTER, BURNER, CANISTER, DIESEL_ENGINE, DISTILLATION_TANK, HUGE_DIESEL_ENGINE,
    LARGE_DIESEL_ENGINE, OIL_BARREL, PUMPJACK_HOLE, read_tank,
};
use mod_api::text::TextStyle;
use mod_api::{Compound, LevelRef, ServerHost, Tag, Text};
use std::cell::RefCell;
use std::collections::HashMap;

/// `SmartBlockEntity`'s fluid behaviours send at most every eight ticks
/// (`SmartFluidTankBehaviour.SYNC_RATE`).
const SYNC_RATE: i64 = 8;

/// The port's own keys clients are sent, beside Create's ([`create_kinetics::synced_keys`]): what
/// the goggle lines and the generators' stress figures are read from.
const SYNCED: [&str; 11] = [
    "fluids",
    CONTENTS,
    "Upgrade",
    "GenRpm",
    "GenCap",
    "Engines",
    OVERSTRESSED,
    DRIVES,
    "OilAmount",
    "Started",
    "Valid",
];
/// A Huge Diesel Engine's shaft is overstressed.
pub const OVERSTRESSED: &str = "Overstressed";
/// The stress a Huge Diesel Engine gives its shaft.
pub const DRIVES: &str = "Drives";

/// The Bulk Fermenter's items, each id with how many there are: its slots are the game's and not
/// in its data.
pub const CONTENTS: &str = "Contents";

type Place = (String, [i32; 3]);

thread_local! {
    /// What each machine last sent, and when.
    static SENT: RefCell<HashMap<Place, (i64, Compound)>> = RefCell::new(HashMap::new());
}

/// The port's own part of a machine's client data.
fn own_keys(nbt: &Compound) -> Compound {
    let mut own = Compound::new();
    for key in SYNCED {
        if let Some(value) = nbt.get(&key.into()) {
            own.insert(key.into(), value.clone());
        }
    }
    own
}

/// `getUpdateTag`: Create's keys and the port's own.
pub fn update_tag(nbt: &Compound) -> Compound {
    create_kinetics::with_synced_keys(nbt, own_keys(nbt))
}

/// Whether a machine holding `own` is to be sent at `now`, having last sent `sent`.
fn due(sent: Option<&(i64, Compound)>, own: &Compound, now: i64) -> bool {
    match sent {
        None => true,
        Some((at, last)) => last != own && !(0..SYNC_RATE).contains(&(now - at)),
    }
}

/// Sends a machine's data to its clients when what they show of it changed. A tank's own writes
/// tell nobody, so a machine asks this each tick.
pub fn sync(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], nbt: &Compound) {
    let Some(now) = level.game_time(&*host) else {
        return;
    };
    let own = own_keys(nbt);
    let place = (level.dimension_id().to_owned(), pos);
    let send = SENT.with_borrow_mut(|sent| {
        let send = due(sent.get(&place), &own, now);
        if send {
            sent.insert(place, (now, own));
        }
        send
    });
    if send && let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.sync(host);
    }
}

/// Forgets what was sent (the server stopped).
pub fn forget() {
    SENT.with_borrow_mut(HashMap::clear);
}

/// The tanks of a machine, in mB each.
pub fn tanks_of(block: &str) -> &'static [u32] {
    match block {
        DIESEL_ENGINE | LARGE_DIESEL_ENGINE | HUGE_DIESEL_ENGINE | BURNER => &[1_000],
        CANISTER => &[4_000],
        OIL_BARREL => &[8_000],
        DISTILLATION_TANK => &[4_000, 4_000, 4_000],
        BULK_FERMENTER => &[4_000, 4_000],
        PUMPJACK_HOLE => &[8_000],
        _ => &[],
    }
}

fn key(key: &str) -> Text {
    Text::translate(key, Vec::new())
}

/// `text` in a named colour (`LangBuilder.style(ChatFormatting)`).
fn colored(text: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// Grouped thousands (`LangNumberFormat`, `%,d`).
fn grouped(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn millibuckets(value: u32, color: &str) -> Text {
    colored(
        Text::literal(grouped(value)).append(key("create.generic.unit.millibuckets")),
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

/// The fluids in a machine's tanks, empty ones left out: (fluid, amount, capacity).
fn held(data: &Compound, capacities: &[u32]) -> Vec<(String, u32, u32)> {
    capacities
        .iter()
        .enumerate()
        .filter_map(|(i, capacity)| {
            let (fluid, amount) = read_tank(data, i);
            Some((fluid?, u32::try_from(amount).ok()?, *capacity))
        })
        .collect()
}

/// `IHaveGoggleInformation.containedFluidTooltip`: each line and its indent. A single empty tank
/// shows its capacity; several empty ones show nothing.
pub fn fluid_lines(data: &Compound, capacities: &[u32]) -> Vec<(Text, u8)> {
    let held = held(data, capacities);
    let header = (key("create.gui.goggles.fluid_container"), 0);
    if held.is_empty() {
        return match capacities {
            [capacity] => vec![
                header,
                (
                    colored(key("create.gui.goggles.fluid_container.capacity"), "gray")
                        .append(millibuckets(*capacity, "gold")),
                    1,
                ),
            ],
            _ => Vec::new(),
        };
    }
    let mut lines = vec![header];
    for (fluid, amount, capacity) in held {
        lines.push((colored(fluid_name(&fluid), "gray"), 1));
        lines.push((
            Text::literal("")
                .append(millibuckets(amount, "gold"))
                .append(colored(Text::literal(" / "), "gray"))
                .append(millibuckets(capacity, "dark_gray")),
            1,
        ));
    }
    lines
}

/// [`CONTENTS`] for slots holding `stacks`, added up by item as `BulkFermenterBlockEntity` does.
pub fn contents_tag<'a>(stacks: impl IntoIterator<Item = (&'a str, u32)>) -> Tag {
    let mut contents = Compound::new();
    for (item, count) in stacks {
        let known = match contents.get(&item.into()) {
            Some(Tag::Int(known)) => *known,
            _ => 0,
        };
        let count = i32::try_from(count).unwrap_or(i32::MAX);
        contents.insert(item.into(), Tag::Int(known.saturating_add(count)));
    }
    Tag::Compound(contents)
}

/// The items [`CONTENTS`] tells of.
pub fn stored_items(data: &Compound) -> Vec<(String, u32)> {
    let Some(Tag::Compound(contents)) = data.get(&CONTENTS.into()) else {
        return Vec::new();
    };
    contents
        .iter()
        .filter_map(|(item, count)| match count {
            Tag::Int(count) if *count > 0 => Some((item.to_string_lossy(), *count as u32)),
            _ => None,
        })
        .collect()
}

/// The Bulk Fermenter's contents, as a basin shows its own; `item_name` names an item.
pub fn fermenter_lines(data: &Compound, item_name: impl Fn(&str) -> Text) -> Vec<(Text, u8)> {
    let mut lines = Vec::new();
    for (item, count) in stored_items(data) {
        lines.push((
            Text::literal("")
                .append(colored(item_name(&item), "gray"))
                .append(colored(Text::literal(format!(" x{count}")), "green")),
            1,
        ));
    }
    for (fluid, amount, _) in held(data, tanks_of(BULK_FERMENTER)) {
        lines.push((
            Text::literal("")
                .append(colored(fluid_name(&fluid).append(Text::literal(" ")), "gray"))
                .append(millibuckets(amount, "blue")),
            1,
        ));
    }
    if !lines.is_empty() {
        lines.insert(0, (key("create.gui.goggles.basin_contents"), 0));
    }
    lines
}

fn flag(data: &Compound, name: &str) -> bool {
    matches!(data.get(&name.into()), Some(Tag::Byte(b)) if *b != 0)
}

fn float(data: &Compound, name: &str) -> f32 {
    match data.get(&name.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    }
}

/// The Huge Diesel Engine isn't kinetic, so it says itself what it gives its shaft
/// (`HugeDieselEngineBlockEntity.addToGoggleTooltip`), then its fuel.
pub fn huge_engine_lines(data: &Compound) -> Vec<(Text, u8)> {
    let mut lines = Vec::new();
    let drives = float(data, DRIVES);
    if flag(data, OVERSTRESSED) {
        lines.push((colored(key("create.gui.stressometer.overstressed"), "gold"), 0));
        lines.push((
            colored(key("create.gui.contraptions.network_overstressed"), "gray"),
            0,
        ));
    } else if drives.is_finite() && drives > 0.0 {
        lines.push((key("create.gui.goggles.generator_stats"), 0));
        lines.push((colored(key("create.tooltip.capacityProvided"), "gray"), 0));
        lines.push((
            colored(
                Text::literal(grouped(drives.round() as u32))
                    .append(key("create.generic.unit.stress")),
                "aqua",
            )
            .append(Text::literal(" "))
            .append(colored(key("create.gui.goggles.at_current_speed"), "dark_gray")),
            1,
        ));
    }
    lines.extend(fluid_lines(data, tanks_of(HUGE_DIESEL_ENGINE)));
    lines
}

/// The oil left under a pumpjack that has pumped (`PumpjackHoleBlockEntity.addToGoggleTooltip`).
pub fn hole_lines(data: &Compound) -> Vec<(Text, u8)> {
    if !flag(data, "Valid") || !flag(data, "Started") {
        return Vec::new();
    }
    let oil = match data.get(&"OilAmount".into()) {
        Some(Tag::Int(oil)) => *oil,
        _ => return Vec::new(),
    };
    if oil == i32::MAX {
        return vec![
            (colored(key("create.hint.hose_pulley.title"), "gold"), 0),
            (colored(key("create.hint.hose_pulley"), "gray"), 0),
        ];
    }
    vec![
        (colored(key("createdieselgenerators.goggle.oil_amount"), "gray"), 0),
        (millibuckets(u32::try_from(oil).unwrap_or(0), "gold"), 0),
    ]
}

/// The lines of a machine whose goggles show only what its own data holds.
#[cfg_attr(test, allow(dead_code))]
pub fn lines_of(block: &str, data: &Compound, item_name: impl Fn(&str) -> Text) -> Vec<(Text, u8)> {
    match block {
        HUGE_DIESEL_ENGINE => huge_engine_lines(data),
        BULK_FERMENTER => fermenter_lines(data, item_name),
        PUMPJACK_HOLE => hole_lines(data),
        _ => fluid_lines(data, tanks_of(block)),
    }
}

/// The stress a Huge Diesel Engine shows, for [`DRIVES`]: its fuel's, times its throttle once
/// (both figures of `contribution` have the throttle in them).
pub fn drives(contribution: Option<(f32, f32)>, throttle: f32) -> f32 {
    match contribution {
        Some((capacity, speed)) if throttle > 0.0 => capacity * speed / throttle,
        _ => 0.0,
    }
}

#[cfg(not(test))]
pub use glue::register;

#[cfg(not(test))]
mod glue {
    use super::*;
    use crate::engines;
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    use mod_api::{Identifier, ItemStack};

    fn item_name(query: &TooltipQuery<'_>, item: &str) -> Text {
        Identifier::parse(item)
            .ok()
            .and_then(|id| query.host().item_key(&id))
            .and_then(|key| ItemStack::new(key, 1))
            .and_then(|stack| query.host().hover_name(&stack).ok())
            .unwrap_or_else(|| Text::literal(item.to_owned()))
    }

    fn tooltip(query: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let host = query.host();
        let Some(block) = query.state.block().id(host).map(str::to_owned) else {
            return false;
        };
        // A Modular Diesel Engine's segments show their controller's fuel.
        let controller = (block == LARGE_DIESEL_ENGINE)
            .then(|| engines::controller_of(host, query.level(), query.pos()))
            .flatten()
            .filter(|pos| *pos != query.pos())
            .and_then(|pos| host.block_entity(query.level(), pos)?.data(host));
        let data = controller.as_ref().unwrap_or(query.data);
        let own = lines_of(&block, data, |item| item_name(query, item));
        if own.is_empty() {
            return false;
        }
        lines.extend(own.into_iter().map(|(line, indent)| for_goggles(line, indent)));
        true
    }

    pub fn register() {
        for block in [
            DIESEL_ENGINE,
            LARGE_DIESEL_ENGINE,
            HUGE_DIESEL_ENGINE,
            BURNER,
            CANISTER,
            OIL_BARREL,
            DISTILLATION_TANK,
            BULK_FERMENTER,
            PUMPJACK_HOLE,
        ] {
            register_goggle_tooltip(block, tooltip).expect("valid goggle block");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machines::make_tank_list;

    fn data(entries: Vec<(&str, Tag)>) -> Compound {
        entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
    }

    fn tank(entries: &[(Option<&str>, i32)]) -> Compound {
        data(vec![("fluids", make_tank_list(entries))])
    }

    fn plain(lines: &[(Text, u8)]) -> String {
        format!("{lines:?}")
    }

    #[test]
    fn one_empty_tank_shows_its_room_and_three_show_nothing() {
        let empty = fluid_lines(&Compound::new(), tanks_of(CANISTER));
        assert_eq!(empty.len(), 2);
        assert!(plain(&empty).contains("fluid_container.capacity"));
        assert!(plain(&empty).contains("4,000"));
        assert!(fluid_lines(&Compound::new(), tanks_of(DISTILLATION_TANK)).is_empty());
    }

    #[test]
    fn each_filled_tank_shows_its_fluid_and_amount() {
        let nbt = tank(&[
            (None, 0),
            (Some("createdieselgenerators:diesel"), 1_250),
            (Some("createdieselgenerators:gasoline"), 50),
        ]);
        let lines = fluid_lines(&nbt, tanks_of(DISTILLATION_TANK));
        assert_eq!(lines.len(), 5);
        let text = plain(&lines);
        assert!(text.contains("fluid.createdieselgenerators.diesel"));
        assert!(text.contains("1,250") && text.contains("4,000"));
        assert!(text.contains("fluid.createdieselgenerators.gasoline"));
    }

    #[test]
    fn a_fermenter_adds_its_slots_up_by_item() {
        let slots = [("minecraft:kelp", 40), ("minecraft:bone_meal", 3), ("minecraft:kelp", 24)];
        let nbt = data(vec![
            (CONTENTS, contents_tag(slots)),
            ("fluids", make_tank_list(&[(Some("minecraft:water"), 1_000), (None, 0)])),
        ]);
        let mut stored = stored_items(&nbt);
        stored.sort();
        assert_eq!(
            stored,
            [("minecraft:bone_meal".to_owned(), 3), ("minecraft:kelp".to_owned(), 64)]
        );
        assert_eq!(stored_items(&update_tag(&nbt)).len(), 2, "clients get them");
        let lines = fermenter_lines(&nbt, |id| Text::literal(id.to_owned()));
        assert_eq!(lines.len(), 4);
        assert!(plain(&lines).contains(" x64"));
        assert!(fermenter_lines(&Compound::new(), |_| Text::literal("")).is_empty());
    }

    #[test]
    fn a_huge_engine_shows_its_stress_or_that_its_shaft_is_overstressed() {
        let running = data(vec![(DRIVES, Tag::Float(16_384.0_f32.to_bits()))]);
        let text = plain(&huge_engine_lines(&running));
        assert!(text.contains("16,384") && text.contains("generator_stats"));
        let mut stuck = running.clone();
        stuck.insert(OVERSTRESSED.into(), Tag::Byte(1));
        let text = plain(&huge_engine_lines(&stuck));
        assert!(text.contains("network_overstressed") && !text.contains("generator_stats"));
        // Idle: only its tank.
        assert_eq!(huge_engine_lines(&Compound::new()).len(), 2);
    }

    #[test]
    fn a_throttled_huge_engine_shows_its_stress_with_the_throttle_once() {
        use crate::fuel::{DIESEL, huge_contribution};
        let full = drives(huge_contribution(Some(DIESEL), 1.0), 1.0);
        let third = drives(huge_contribution(Some(DIESEL), 1.0 / 3.0), 1.0 / 3.0);
        assert!((third - full / 3.0).abs() < 0.1, "{third} of {full}");
        assert_eq!(drives(None, 1.0), 0.0);
    }

    #[test]
    fn a_hole_shows_its_oil_once_a_pumpjack_has_pumped_through_a_whole_pipe() {
        let hole = |valid, started, oil| {
            data(vec![
                ("Valid", Tag::Byte(valid)),
                ("Started", Tag::Byte(started)),
                ("OilAmount", Tag::Int(oil)),
            ])
        };
        assert!(hole_lines(&hole(0, 1, 5_000)).is_empty());
        assert!(hole_lines(&hole(1, 0, 5_000)).is_empty());
        assert!(plain(&hole_lines(&hole(1, 1, 1_234_567))).contains("1,234,567"));
        assert!(plain(&hole_lines(&hole(1, 1, i32::MAX))).contains("hose_pulley"));
        assert!(plain(&hole_lines(&hole(1, 1, -4))).contains("\"0\""));
    }

    #[test]
    fn clients_get_the_figures_the_goggles_and_generators_read() {
        let mut nbt = tank(&[(Some("createdieselgenerators:diesel"), 10)]);
        nbt.insert("GenRpm".into(), Tag::Float(96.0_f32.to_bits()));
        nbt.insert("GenCap".into(), Tag::Float(64.0_f32.to_bits()));
        nbt.insert("FuelDebt".into(), Tag::Float(0.25_f32.to_bits()));
        let tag = update_tag(&nbt);
        for key in ["fluids", "GenRpm", "GenCap"] {
            assert_eq!(tag.get(&key.into()), nbt.get(&key.into()), "{key}");
        }
        assert!(tag.get(&"FuelDebt".into()).is_none(), "what no client shows stays here");
    }

    #[test]
    fn a_change_is_sent_at_most_every_eight_ticks() {
        let (a, b) = (tank(&[(None, 0)]), tank(&[(Some("a:b"), 1)]));
        assert!(due(None, &a, 100));
        let sent = (100, a.clone());
        assert!(!due(Some(&sent), &a, 500), "nothing changed");
        assert!(!due(Some(&sent), &b, 107));
        assert!(due(Some(&sent), &b, 108));
        assert!(due(Some(&sent), &b, 3), "a clock set back does not stop it");
    }
}
