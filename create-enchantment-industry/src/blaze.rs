//! What the three blaze machines share (`BlazeExperienceBlockEntity`): two tanks of experience,
//! the heat they show for it, their fuel, the bolt a super one draws, and their clock.

use crate::machine::{self, Machine};
use crate::rules::{self, Fuel};
use crate::{classic, enchanter, forger, goggles, legacy, tank};
use mod_api::{
    BlockEntityTickEvent, BlockState, BlockUpdateFlags, Compound,
    Heightmap, HostBlockStates, Identifier, ItemStack, LevelRef, ServerHost, SoundSource, Tag,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::ControlFlow;

pub const ENCHANTER: &str = "create_enchantment_industry:blaze_enchanter";
pub const CLASSIC: &str = "create_enchantment_industry:classic_blaze_enchanter";
pub const FORGER: &str = "create_enchantment_industry:blaze_forger";

/// Each of the two tanks, normal and super.
pub const CAPACITY: u32 = 4000;
/// `PROCESSING_TIME`.
const TICKS: i32 = 200;

pub const TIME: &str = "ProcessingTime";
pub const TEMPLATE: &str = "Template";
pub const CURSED: &str = "Cursed";
pub const PREVIEW: &str = "Preview";
const CREATIVE: &str = "isCreative";
/// Create's key for the value of a settings box.
pub const VALUE: &str = "ScrollValue";

pub fn slots(block: &str) -> usize {
    match block {
        ENCHANTER | CLASSIC => 1,
        FORGER => 4,
        _ => 0,
    }
}

// Pure parts -------------------------------------------------------------------------------------

/// `getHeatLevel`: what the block shows for its two tanks.
pub fn heat([normal, special]: [u32; 2]) -> &'static str {
    if special > 0 {
        "seething"
    } else if normal == 0 {
        "smouldering"
    } else if f64::from(normal) / f64::from(CAPACITY) < 0.0125 {
        "fading"
    } else {
        "kindled"
    }
}

/// The tanks after `amount` is paid, or `None` when they don't hold it. A super machine pays from
/// its super tank alone.
pub fn pay([normal, special]: [u32; 2], amount: u32, super_only: bool) -> Option<[u32; 2]> {
    if super_only {
        return Some([normal, special.checked_sub(amount)?]);
    }
    let first = amount.min(normal);
    Some([normal - first, special.checked_sub(amount - first)?])
}

/// A tank after `add` goes in; `None` when it is refused: full, holding another fluid, or, but
/// for a player, without room for all of it.
pub fn filled(tank: Option<u32>, add: u32, overflow: bool) -> Option<u32> {
    let tank = tank?;
    let fill = add.min(CAPACITY.saturating_sub(tank));
    (fill > 0 && (fill == add || overflow)).then_some(tank + fill)
}

/// The heat a Creative Blaze Cake turns to next.
pub fn next_creative(heat: &str) -> &'static str {
    match heat {
        "kindled" => "seething",
        "seething" => "smouldering",
        _ => "kindled",
    }
}

/// The endless tanks of a machine fed a Creative Blaze Cake.
pub fn creative_tanks(heat: &str, [normal, special]: [u32; 2]) -> [u32; 2] {
    match heat {
        "seething" => [if normal > 0 { CAPACITY } else { 0 }, CAPACITY],
        "kindled" => [CAPACITY, special],
        _ => [0, 0],
    }
}

/// One tick of the machine's clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The new `ProcessingTime`.
    Time(i32),
    Finish,
}

pub fn step(time: i32, can_run: bool) -> Step {
    match time {
        _ if !can_run => Step::Time(-1),
        ..0 => Step::Time(TICKS),
        0 => Step::Finish,
        _ => Step::Time(time.min(TICKS) - 1),
    }
}

// The machine's work ----------------------------------------------------------------------------

/// Everything a machine's work depends on. Working it out reads every enchantment, so it is done
/// again only when one of these changed.
#[derive(Clone, Debug, PartialEq)]
pub struct Inputs {
    pub stacks: Vec<Option<ItemStack>>,
    pub template: Option<ItemStack>,
    pub value: i32,
    pub special: bool,
    pub cursed: bool,
}

/// What a machine is about to do: its cost, 0 for nothing, and what the goggles tell of it.
#[derive(Clone, Debug, Default)]
pub struct Work {
    pub cost: u32,
    pub preview: Compound,
}

thread_local! {
    static WORK: RefCell<HashMap<(String, [i32; 3]), (Inputs, Work)>> = RefCell::new(HashMap::new());
}

/// Forgets every machine's work (the data packs were loaded again, or the server stopped).
pub fn forget() {
    WORK.with_borrow_mut(HashMap::clear);
}

pub fn forget_at(dim: &str, pos: [i32; 3]) {
    WORK.with_borrow_mut(|work| work.remove(&(dim.to_owned(), pos)));
}

fn work(host: &dyn ServerHost, block: &str, place: (String, [i32; 3]), inputs: &Inputs) -> Work {
    if let Some(known) = WORK.with_borrow(|w| {
        w.get(&place).filter(|(of, _)| of == inputs).map(|(_, work)| work.clone())
    }) {
        return known;
    }
    let work = match block {
        CLASSIC => classic::work(host, inputs),
        FORGER => forger::work(host, inputs),
        _ => enchanter::work(host, inputs),
    };
    WORK.with_borrow_mut(|w| w.insert(place, (inputs.clone(), work.clone())));
    work
}

/// The two tanks, `None` where another fluid got in.
fn tanks(data: &Compound) -> [Option<u32>; 2] {
    [tank::experience(data, 0), tank::experience(data, 1)]
}

/// The tanks' tag with `amounts` of experience, but for a tank another fluid is in.
fn tanks_tag(data: &Compound, amounts: [u32; 2]) -> Tag {
    let held = [tank::read(data, 0), tank::read(data, 1)];
    let entry = |i: usize| match &held[i] {
        (Some(fluid), amount) if !tank::is_experience(fluid) => (Some(fluid.as_str()), *amount),
        _ => (Some(tank::EXPERIENCE), amounts[i]),
    };
    tank::list(&[entry(0), entry(1)])
}

pub fn state_heat(host: &dyn ServerHost, state: BlockState) -> Option<&'static str> {
    let facts = host.block_states();
    match state.property(&facts, "blaze").ok()?? {
        "seething" => Some("seething"),
        "kindled" => Some("kindled"),
        "fading" => Some("fading"),
        _ => Some("smouldering"),
    }
}

pub fn is_seething(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|state| state_heat(host, state))
        == Some("seething")
}

fn set_heat(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    heat: &str,
) {
    let next = {
        let facts = host.block_states();
        state.with(&facts, "blaze", heat).ok()
    };
    if let Some(next) = next {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, next, flags);
    }
}

pub fn tick(event: &mut BlockEntityTickEvent<'_>, block: &str) {
    let Some((level, pos, state, data)) = event
        .subject
        .with_view(|v| (v.level(), v.position(), v.state(), v.nbt().clone()))
    else {
        return;
    };
    let place = (level.dimension_id().to_owned(), pos);
    let mut data = data;
    let mut held = tanks(&data);
    let mut amounts = held.map(|tank| tank.unwrap_or(0));
    // What an older version kept elsewhere, up to 8000 mB, all goes to the normal tank.
    if let Some(amount) = legacy::take(&place.0, pos, amounts[0], false)
        && held[0].is_some()
    {
        amounts[0] = amount;
    }
    let host = event.subject.host();
    let shown = state_heat(&*host, state).unwrap_or("smouldering");
    let mut heat_now = shown;
    if tank::flag(&data, CREATIVE) {
        amounts = creative_tanks(shown, amounts);
    } else {
        heat_now = heat(amounts);
    }
    if heat_now != shown {
        set_heat(host, level, pos, state, heat_now);
    }
    if held.map(|tank| tank.unwrap_or(0)) != amounts {
        let fluids = tanks_tag(&data, amounts);
        put(event, &mut data, "fluids", fluids);
        held = tanks(&data);
    }

    let special = heat_now == "seething";
    let host = event.subject.host();
    let strike = special.then(|| strike_pos(&*host, level, pos)).flatten();
    let cursed = special && strike != Some(pos);
    if tank::flag(&data, CURSED) != cursed {
        put(event, &mut data, CURSED, Tag::Byte(cursed.into()));
    }
    let stacks = event
        .subject
        .with_view(|v| {
            (0..slots(block) as u32)
                .map(|i| v.item_slot(i).and_then(|slot| slot.to_owned()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let host = event.subject.host();
    let inputs = Inputs {
        stacks,
        template: template(&*host, &data),
        value: tank::int(&data, VALUE).unwrap_or(0),
        special,
        cursed,
    };
    let work = work(&*host, block, place, &inputs);
    if tank::compound(&data, PREVIEW) != Some(&work.preview) {
        put(event, &mut data, PREVIEW, Tag::Compound(work.preview.clone()));
    }

    let amounts = held.map(|tank| tank.unwrap_or(0));
    let paid = (work.cost > 0).then(|| pay(amounts, work.cost, special)).flatten();
    let time = time(&data);
    match step(time, paid.is_some()) {
        Step::Time(next) => {
            if next != time {
                put(event, &mut data, TIME, Tag::Int(next));
            }
        }
        Step::Finish => {
            let host = event.subject.host();
            if let Some(strike) = strike.filter(|_| special && !cursed)
                && !strike_lightning(host, level, strike)
            {
                burn_out(host, level, pos);
                return;
            }
            let mut dice = machine::Dice::new(host, level);
            let host = &*event.subject.host();
            let made = match block {
                CLASSIC => classic::finish(host, &inputs, &mut dice),
                FORGER => forger::finish(host, &inputs),
                _ => enchanter::finish(host, &inputs, &mut dice),
            };
            put(event, &mut data, TIME, Tag::Int(-1));
            if let (Some(made), Some(paid)) = (made, paid) {
                let fluids = tanks_tag(&data, paid);
                put(event, &mut data, "fluids", fluids);
                event.subject.with_view(|mut v| {
                    for (slot, stack) in (0..).zip(made) {
                        let _ = v.set_item_slot(slot, stack);
                    }
                });
                let sound = match block {
                    FORGER => "minecraft:block.anvil.use",
                    _ => "minecraft:block.enchantment_table.use",
                };
                let pitch = dice.unit() * 0.1 + 0.9;
                let host = event.subject.host();
                let at = machine::center(pos);
                level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, pitch, None);
            }
        }
    }
    goggles::sync(event.subject.host(), level, pos, &data);
}

/// Writes one key, here and in the block entity.
fn put(event: &mut BlockEntityTickEvent<'_>, data: &mut Compound, key: &str, value: Tag) {
    data.insert(key.into(), value.clone());
    event.subject.with_view(|mut v| v.set_nbt(key.into(), Some(value)));
}

// Fuel -----------------------------------------------------------------------------------------

/// What an item does as fuel for a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fuelling {
    /// The item is no fuel.
    No,
    Refused,
    Creative,
    /// One tank comes to `amount`, and the item leaves `leaves` behind.
    Fill {
        special: bool,
        amount: u32,
        leaves: Option<&'static str>,
    },
}

/// `applyFuel`, for a machine holding `data`: `overflow` lets a player waste what doesn't fit.
pub fn fuelling(data: &Compound, item: &str, overflow: bool) -> Fuelling {
    if item == "create:creative_blaze_cake" {
        return Fuelling::Creative;
    }
    let Some(Fuel {
        experience,
        special,
        leaves,
    }) = rules::fuel(item)
    else {
        return Fuelling::No;
    };
    if tank::flag(data, CREATIVE) {
        return Fuelling::Refused;
    }
    match filled(tanks(data)[usize::from(special)], experience, overflow) {
        Some(amount) => Fuelling::Fill {
            special,
            amount,
            leaves,
        },
        None => Fuelling::Refused,
    }
}

pub fn feed(machine: &mut Machine<'_>, data: &Compound, fuel: Fuelling) {
    let mut amounts = tanks(data).map(|tank| tank.unwrap_or(0));
    match fuel {
        Fuelling::No | Fuelling::Refused => return,
        Fuelling::Creative => {
            let Some(state) = machine.level.block_state(&*machine.host, machine.pos) else {
                return;
            };
            let next = next_creative(state_heat(&*machine.host, state).unwrap_or("smouldering"));
            let fluids = tanks_tag(data, creative_tanks(next, amounts));
            machine.merge([(CREATIVE, Tag::Byte(1)), ("fluids", fluids)]);
            set_heat(machine.host, machine.level, machine.pos, state, next);
        }
        Fuelling::Fill {
            special, amount, ..
        } => {
            let before = heat(amounts);
            amounts[usize::from(special)] = amount;
            machine.merge([("fluids", tanks_tag(data, amounts))]);
            if heat(amounts) != before {
                machine.sound("minecraft:entity.blaze.ambient", [0.125, 0.125], [1.15, -0.25]);
            }
        }
    }
    machine.sound("minecraft:entity.blaze.shoot", [0.125, 0.125], [0.75, -0.25]);
}

/// What a machine works from now, and its clock: for a click or an arm between its ticks.
pub fn inputs(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    block: &str,
    data: &Compound,
) -> Inputs {
    let entity = host.block_entity(level, pos);
    let slot = |i| entity.as_ref()?.item_slot(host, i).ok().flatten();
    Inputs {
        stacks: (0..slots(block) as u32).map(slot).collect(),
        template: template(host, data),
        value: tank::int(data, VALUE).unwrap_or(0),
        special: is_seething(host, level, pos),
        cursed: tank::flag(data, CURSED),
    }
}

/// The machine's `ProcessingTime`: -1 when it is not at work.
pub fn time(data: &Compound) -> i32 {
    tank::int(data, TIME).unwrap_or(-1)
}

pub fn template(host: &dyn ServerHost, data: &Compound) -> Option<ItemStack> {
    let template = tank::compound(data, TEMPLATE).filter(|template| !template.is_empty())?;
    ItemStack::from_nbt(host, template)
}

// Lightning --------------------------------------------------------------------------------------

/// `getStrikePos`: the top block of the machine's column, under an open sky.
fn strike_pos(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let dimension = level.dimension_type(host)?;
    if !dimension.has_skylight || dimension.has_ceiling {
        return None;
    }
    let mut top = None;
    let columns = [(pos[0], pos[2])];
    let _ = level.visit_surface_heights(host, &columns, Heightmap::MotionBlocking, &mut |_, y| {
        top = y;
        ControlFlow::Break(())
    });
    top.map(|y| [pos[0], y - 1, pos[2]])
}

/// Brings a bolt down on the nearest lightning rod in reach, or on `target`; whether there was a
/// rod.
fn strike_lightning(host: &mut dyn ServerHost, level: LevelRef, target: [i32; 3]) -> bool {
    let rod = find_rod(&*host, level, target);
    let [x, y, z] = rod.unwrap_or(target);
    let at = [f64::from(x) + 0.5, f64::from(y) + 1.0, f64::from(z) + 0.5];
    let _ = level.strike_lightning(host, at, false);
    rod.is_some()
}

/// The columns within a rod's reach, nearest first.
fn rod_columns([cx, _, cz]: [i32; 3]) -> Vec<(i32, i32)> {
    const REACH: i32 = 128;
    let mut columns: Vec<_> = (-REACH..=REACH)
        .flat_map(|x| (-REACH..=REACH).map(move |z| (x, z)))
        .filter(|(x, z)| x * x + z * z <= REACH * REACH)
        .collect();
    columns.sort_by_key(|(x, z)| x * x + z * z);
    columns.into_iter().map(|(x, z)| (cx + x, cz + z)).collect()
}

fn find_rod(host: &dyn ServerHost, level: LevelRef, target: [i32; 3]) -> Option<[i32; 3]> {
    let id = Identifier::parse("c:lightning_rods").ok()?;
    let rods = host.tags().key(&id)?.typed();
    let mut found = None;
    let columns = rod_columns(target);
    let _ = level.visit_surface_heights(host, &columns, Heightmap::WorldSurface, &mut |(x, z), y| {
        if let Some(y) = y
            && let Some(state) = level.block_state(host, [x, y - 1, z])
            && state.is_in_tag(host.tags(), rods) == Some(true)
        {
            found = Some([x, y - 1, z]);
            return ControlFlow::Break(());
        }
        ControlFlow::Continue(())
    });
    found
}

/// Without a rod the bolt frees the blaze: the machine is gone, a burner with a flame left.
fn burn_out(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let _ = level.destroy_block(host, pos, false, None, None, false);
    if let Some(burner) = machine::new_block(&*host, "create:lit_blaze_burner") {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, burner, flags);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_machine_shows_what_is_in_its_tanks() {
        assert_eq!(heat([0, 0]), "smouldering");
        assert_eq!(heat([49, 0]), "fading");
        assert_eq!(heat([50, 0]), "kindled");
        assert_eq!(heat([0, 1]), "seething");
    }

    #[test]
    fn a_plain_machine_pays_from_both_tanks_and_a_super_one_from_its_own() {
        assert_eq!(pay([100, 50], 120, false), Some([0, 30]));
        assert_eq!(pay([100, 50], 151, false), None);
        assert_eq!(pay([1000, 50], 60, true), None);
        assert_eq!(pay([1000, 60], 60, true), Some([1000, 0]));
    }

    #[test]
    fn only_a_player_may_waste_fuel() {
        assert_eq!(filled(Some(3990), 27, true), Some(4000));
        assert_eq!(filled(Some(3990), 27, false), None);
        assert_eq!(filled(Some(4000), 27, true), None);
        assert_eq!(filled(None, 27, true), None, "another fluid is in it");
        // An older version's machine can hold more than its tank.
        assert_eq!(filled(Some(8000), 27, true), None);
    }

    #[test]
    fn fuel_goes_to_its_own_tank_and_nowhere_in_a_creative_machine() {
        let mut data = Compound::from([("fluids".into(), tank::experience_list(&[3990, 0]))]);
        let cake = "create_enchantment_industry:experience_cake";
        assert_eq!(fuelling(&data, "minecraft:coal", true), Fuelling::No);
        assert_eq!(
            fuelling(&data, cake, false),
            Fuelling::Fill {
                special: true,
                amount: 1000,
                leaves: None
            }
        );
        let bucket = "create_enchantment_industry:experience_bucket";
        assert_eq!(fuelling(&data, bucket, false), Fuelling::Refused);
        assert_eq!(
            fuelling(&data, bucket, true),
            Fuelling::Fill {
                special: false,
                amount: 4000,
                leaves: Some("minecraft:bucket")
            }
        );
        data.insert(CREATIVE.into(), Tag::Byte(1));
        assert_eq!(fuelling(&data, cake, true), Fuelling::Refused);
        assert_eq!(fuelling(&data, "create:creative_blaze_cake", true), Fuelling::Creative);
    }

    #[test]
    fn a_creative_cake_turns_the_heat_round() {
        let mut heat = "fading";
        let mut tanks = [10, 0];
        let mut seen = Vec::new();
        for _ in 0..3 {
            heat = next_creative(heat);
            tanks = creative_tanks(heat, tanks);
            seen.push((heat, tanks));
        }
        assert_eq!(
            seen,
            [("kindled", [4000, 0]), ("seething", [4000, 4000]), ("smouldering", [0, 0])]
        );
    }

    #[test]
    fn a_run_takes_its_ticks_and_stops_without_experience() {
        let mut time = -1;
        let mut ticks = 0;
        while let Step::Time(next) = step(time, true) {
            time = next;
            ticks += 1;
        }
        assert_eq!(ticks, TICKS + 1);
        assert_eq!(step(100, false), Step::Time(-1));
        assert_eq!(step(i32::MAX, true), Step::Time(TICKS - 1), "a saved time is kept sane");
    }

    #[test]
    fn another_fluid_stays_in_its_tank() {
        let data = Compound::from([(
            "fluids".into(),
            tank::list(&[(Some("minecraft:water"), 250), (Some(tank::EXPERIENCE), 100)]),
        )]);
        let paid = pay(tanks(&data).map(|t| t.unwrap_or(0)), 60, true).unwrap();
        let after = Compound::from([("fluids".into(), tanks_tag(&data, paid))]);
        assert_eq!(tank::read(&after, 0), (Some("minecraft:water".into()), 250));
        assert_eq!(tank::experience(&after, 1), Some(40));
    }

    #[test]
    fn the_nearest_rod_is_looked_for_first() {
        let columns = rod_columns([10, 0, -5]);
        assert_eq!(columns[0], (10, -5));
        assert!(columns.iter().all(|(x, z)| (x - 10).pow(2) + (z + 5).pow(2) <= 128 * 128));
    }
}
