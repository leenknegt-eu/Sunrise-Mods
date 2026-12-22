//! The machines in the level: each tick what the level says of them is read, `heat` and `power`
//! work it out, and what came of it is written back.

use crate::create_kinetics::{self, opposite, parse_direction};
use crate::engine::{
    MachineKind, MachineNode, NewAgeWorld, WireTier, axis_of, coil_magnet_offsets,
    generator_fe_per_tick, generator_total_impact, magnet_strength, offset,
};
use crate::heat::{HeatEvent, Surroundings};
use crate::power::{Foreign, PowerEvent};
use crate::{blocks, goggles, held, old_blocks, saved};
use mod_api::{
    BlockState, BlockUpdateFlags, Compound, Direction, ENERGY, EnergyHandler, ExplosionInteraction,
    ExplosionSettings, HostBlockStates, HostTransaction, ITEMS, ItemStack, LevelRef, LightLayer,
    ResourceHandler, ServerHost, SoundSource, Tag,
};
use std::cell::RefCell;
use std::collections::HashMap;

type Pos = [i32; 3];

thread_local! {
    pub static WORLDS: RefCell<HashMap<String, NewAgeWorld>> = RefCell::new(HashMap::new());
    /// Machines that came into the level, and whether a contraption put them down.
    static ARRIVED: RefCell<Vec<(String, Pos, bool)>> = const { RefCell::new(Vec::new()) };
    static DROPPED_WIRES: RefCell<Vec<(String, Pos, WireTier)>> = const { RefCell::new(Vec::new()) };
    /// Dimensions whose wires changed.
    static WIRES_CHANGED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// The figures each block's clients have.
    static SHOWN: RefCell<HashMap<(String, Pos), Compound>> = RefCell::new(HashMap::new());
}

/// How often goggles' figures are looked at, and sent where they changed.
const SHOW_TICKS: i64 = 10;
/// How often a coil looks for magnets.
const MAGNET_TICKS: i64 = 20;
/// Told by no motor or engine, so that the first look at one always writes its speed.
const UNTOLD: i32 = i32::MIN;
/// The most another mod's block is asked for at once.
const MOST_FOREIGN: u32 = 1_000_000;
/// `radiationDamageExplosionScale`, and what `reactorOverheatExplosionMultiplier` makes of it.
const BROKEN_ROD_BLAST: f32 = 2.0;
const OVERHEATED_ROD_BLAST: f32 = 1.8;
const NUCLEAR_FUEL: &str = "create_new_age:nuclear_fuel";
pub const WIRE_LINKS: &str = "WireLinks";
const TARGET_RPM: &str = "TargetRpm";
const WANTS_SIGNAL: &str = "WantsSignal";

fn flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

pub fn with_world<R>(dim: &str, f: impl FnOnce(&mut NewAgeWorld) -> R) -> R {
    WORLDS.with_borrow_mut(|worlds| match worlds.get_mut(dim) {
        Some(world) => f(world),
        None => f(worlds.entry(dim.to_owned()).or_default()),
    })
}

pub fn forget() {
    WORLDS.with_borrow_mut(HashMap::clear);
    ARRIVED.with_borrow_mut(Vec::clear);
    DROPPED_WIRES.with_borrow_mut(Vec::clear);
    WIRES_CHANGED.with_borrow_mut(Vec::clear);
    SHOWN.with_borrow_mut(HashMap::clear);
}

/// A machine went, came or was replaced.
pub fn changed(
    dim: &str,
    pos: Pos,
    old: Option<MachineKind>,
    new: Option<MachineKind>,
    carried: bool,
) {
    if old == new {
        return;
    }
    if old.is_some() {
        SHOWN.with_borrow_mut(|s| s.remove(&(dim.to_owned(), pos)));
        let cut = with_world(dim, |w| w.remove(pos));
        if !cut.is_empty() {
            wires_changed(dim);
        }
        DROPPED_WIRES.with_borrow_mut(|d| d.extend(cut.into_iter().map(|t| (dim.to_owned(), pos, t))));
    }
    if let Some(kind) = new {
        with_world(dim, |w| w.ensure(pos, kind).turns = UNTOLD);
        ARRIVED.with_borrow_mut(|a| a.push((dim.to_owned(), pos, carried)));
    }
}

pub fn wires_changed(dim: &str) {
    WIRES_CHANGED.with_borrow_mut(|w| {
        if !w.iter().any(|d| d == dim) {
            w.push(dim.to_owned());
        }
    });
}

/// Takes what is `dim`'s out of a list.
pub fn of_dim<T>(list: &mut Vec<T>, dim: &str, at: impl Fn(&T) -> &str) -> Vec<T> {
    list.extract_if(.., |entry| at(entry) == dim).collect()
}

/// Gives the Street Lights and motor extensions an earlier version placed in a loaded chunk their
/// block entities. What a light holds and is set to was saved with the world.
pub fn upgrade_chunk(host: &mut dyn ServerHost, level: LevelRef, dim: &str, chunk: [i32; 2]) {
    for pos in old_blocks::find(&*host, level, chunk, &[crate::STREET_LIGHT]) {
        if !old_blocks::give_entity(host, level, pos) {
            continue;
        }
        let energy = with_world(dim, |w| new_store(w.ensure(pos, MachineKind::StreetLight)));
        if let Some(be) = host.block_entity(level, pos) {
            let _ = be.merge_data_quiet(host, energy);
        }
        // Its block entity tells clients of its wires.
        wires_changed(dim);
    }
    for (block, most) in blocks::EXTENSIONS.into_iter().zip(blocks::MOST_STRESS) {
        for pos in old_blocks::find(&*host, level, chunk, &[block]) {
            // One always gave the most before it could be set.
            if old_blocks::give_entity(host, level, pos) && !set(host, level, pos, most) {
                log::error!("the {block} at {pos:?} was not set to {most}%");
            }
        }
    }
}

/// What a new block entity's energy store is to hold for `node`: with it empty, the node's energy
/// would be taken for drained.
fn new_store(node: &mut MachineNode) -> Compound {
    node.last_synced_fe = node.stored_fe.min(node.kind.energy_capacity());
    let fe = i32::try_from(node.last_synced_fe).unwrap_or(i32::MAX);
    Compound::from([("energy".into(), Tag::Int(fe))])
}

/// The items in an Energiser's slots, which it had in an earlier version.
fn old_items(data: &Compound) -> Vec<&Compound> {
    let Some(Tag::List(items)) = data.get(&"Items".into()) else {
        return Vec::new();
    };
    items.iter().filter_map(|i| if let Tag::Compound(i) = i { Some(i) } else { None }).collect()
}

/// Gives back what lies in an Energiser's old slots.
fn spill_old_items(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let Some(data) = be.data(&*host) else {
        return;
    };
    let items = old_items(&data);
    if items.is_empty() {
        return;
    }
    let stacks: Vec<_> = items.iter().filter_map(|i| ItemStack::from_nbt(&*host, i)).collect();
    if stacks.len() < items.len() {
        // An item of a mod that is away: they stay for when it is back.
        return;
    }
    let none = Compound::from([("Items".into(), Tag::List(Vec::new()))]);
    if be.merge_data(host, none).is_ok() {
        for stack in stacks {
            let _ = level.pop_resource(host, pos, stack);
        }
    }
}

pub fn tick(host: &mut dyn ServerHost, level: LevelRef, dim: &str, broken_rods: Vec<Pos>) {
    let time = level.game_time(&*host).unwrap_or(0);
    welcome(host, level, dim);
    for (_, pos, tier) in DROPPED_WIRES.with_borrow_mut(|d| of_dim(d, dim, |e| &e.0)) {
        held::drop_at(host, level, pos, tier.item_id(), 1);
    }
    for pos in broken_rods {
        blow_up(host, level, pos, BROKEN_ROD_BLAST);
    }
    if !WIRES_CHANGED.with_borrow_mut(|w| of_dim(w, dim, |d| d)).is_empty() {
        show_wires(host, level, dim);
    }

    look(host, level, dim, time);

    let sites = with_world(dim, |w| w.foreign_sites());
    let mut foreign = std::collections::BTreeMap::new();
    for (pos, side) in sites {
        if let Some((supply, room)) = ask(host, level, pos, side) {
            foreign.insert(pos, Foreign { side, supply, room, moved: 0 });
        }
    }
    let (power, moves) = with_world(dim, |w| {
        w.foreign = foreign;
        let events = w.power_tick();
        (events, std::mem::take(&mut w.foreign))
    });
    for (pos, other) in moves {
        move_foreign(host, level, pos, other.side, other.moved);
    }
    for event in power {
        match event {
            PowerEvent::Motor(pos, rpm, stress) => {
                let target = with_world(dim, |w| w.nodes.get(&pos).map_or(0, |n| n.target_rpm));
                drive(host, level, pos, target, rpm != 0, stress / rpm.unsigned_abs().max(1) as f32);
            }
            PowerEvent::Light(pos, light) => {
                set_property(host, level, pos, "light_level", &light.to_string());
            }
        }
    }

    let due = with_world(dim, |w| w.heat_due(time));
    let around = surroundings(host, level, &due);
    for event in with_world(dim, |w| w.heat_tick(time, &due, &around)) {
        match event {
            HeatEvent::Lava(pos) => {
                if let Some(lava) = default_state(&*host, "minecraft:lava") {
                    let _ = level.set_block(host, pos, lava, flags());
                }
            }
            HeatEvent::Explode(pos) => blow_up(host, level, pos, OVERHEATED_ROD_BLAST),
            HeatEvent::Heater(pos, blaze) => set_property(host, level, pos, "blaze", blaze),
            HeatEvent::Rod(pos, lit) => {
                set_property(host, level, pos, "lit", if lit { "true" } else { "false" });
            }
            HeatEvent::Engine(pos, rpm) => drive(host, level, pos, rpm, rpm != 0, ENGINE_STRESS),
            HeatEvent::Fuel(pos, count) => take_fuel(host, level, pos, count),
        }
    }

    rest_belts(host, level, dim);
    write_energy(host, level, dim);
    if time % SHOW_TICKS == 0 {
        show(host, level, dim);
    }
    with_world(dim, |w| w.nodes.values_mut().for_each(|n| n.charging = None));
}

/// The stress a Stirling engine gives, SU for each RPM.
const ENGINE_STRESS: f32 = 32.0;

/// Reads what the level says of each machine.
fn look(host: &mut dyn ServerHost, level: LevelRef, dim: &str, time: i64) {
    let machines: Vec<(Pos, MachineKind, Option<BlockState>)> =
        with_world(dim, |w| w.nodes.iter().map(|(p, n)| (*p, n.kind, n.state)).collect());
    for (pos, kind, known) in machines {
        let Some(state) = level.block_state(&*host, pos) else {
            with_world(dim, |w| w.ensure(pos, kind).loaded = false);
            continue;
        };
        let new = known != Some(state);
        if new && state.block().id(&*host) != Some(kind.block_id()) {
            // It went without a word, as while the mod was away.
            changed(dim, pos, Some(kind), None, false);
            continue;
        }
        let read = new.then(|| {
            let facts = host.block_states();
            let get = |p: &str| state.property(&facts, p).ok().flatten();
            let facing = get("facing").and_then(parse_direction);
            let axis = get("axis").and_then(|a| ["x", "y", "z"].iter().position(|n| *n == a));
            let axis = axis.map(|a| a as u8).or(facing.map(axis_of));
            (facing, axis, get("mode") == Some("pull"), get("lit") == Some("true"))
        });
        let buffer = kind
            .has_energy_buffer()
            .then(|| level.capability(host, &ENERGY, pos, None))
            .flatten()
            .map(|store| u64::from(store.amount(host)));
        let (facing, axis) = with_world(dim, |w| {
            let node = w.ensure(pos, kind);
            node.loaded = true;
            node.state = Some(state);
            if let Some((facing, axis, pulls, lit)) = read {
                (node.facing, node.axis, node.pulls, node.working) = (facing, axis, pulls, lit);
            }
            if let Some(buffer) = buffer {
                node.take_buffer(buffer);
            }
            (node.facing, node.axis)
        });
        if known.is_none() && kind.is_energiser() {
            spill_old_items(host, level, pos);
        }
        if kind.is_motor() {
            let signal = level.has_neighbor_signal(&*host, pos);
            let (mult, extra) = facing.map_or((1.0, 0), |f| extension(&*host, level, pos, f));
            with_world(dim, |w| {
                let node = w.ensure(pos, kind);
                (node.signal, node.ext_mult, node.extra_energy_cap) = (signal, mult, extra);
            });
        } else if kind == MachineKind::StreetLight {
            let old = with_world(dim, |w| w.ensure(pos, kind).old_light);
            if let Some(old) = old
                && set(host, level, pos, i32::from(old))
            {
                with_world(dim, |w| w.ensure(pos, kind).old_light = None);
            }
            let light = setting(&*host, level, pos).or(old.map(i32::from)).unwrap_or(15);
            with_world(dim, |w| w.ensure(pos, kind).desired_light = light.clamp(0, 15) as u8);
        } else if kind == MachineKind::GeneratorCoil
            && let Some(axis) = axis
        {
            if new || time % MAGNET_TICKS == 0 {
                let magnets = magnets(&*host, level, pos, axis);
                let before = with_world(dim, |w| {
                    std::mem::replace(&mut w.ensure(pos, kind).magnets, magnets)
                });
                if new || before != magnets {
                    let impact = generator_total_impact(magnets);
                    if write(host, level, pos, goggles::IMPACT, Tag::Float(impact.to_bits())) {
                        let _ = create_kinetics::refresh(host, level, pos);
                    }
                }
            }
            let rpm = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
            with_world(dim, |w| {
                let node = w.ensure(pos, kind);
                node.makes = generator_fe_per_tick(node.magnets, rpm);
            });
        }
    }
}

/// Writes one entry of a block's data and sends it, unless it is there already.
fn write(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, key: &str, value: Tag) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    if be.data(&*host).is_some_and(|d| d.get(&key.into()) == Some(&value)) {
        return false;
    }
    be.merge_data(host, Compound::from([(key.into(), value)])).is_ok()
}

fn magnets(host: &dyn ServerHost, level: LevelRef, pos: Pos, axis: u8) -> u32 {
    coil_magnet_offsets(axis)
        .into_iter()
        .filter_map(|o| level.block_state(host, std::array::from_fn(|i| pos[i] + o[i])))
        .map(|state| state.block().id(host).map_or(0, magnet_strength))
        .sum()
}

/// How many times the stress, and how much more energy, the extension behind a motor gives it.
fn extension(host: &dyn ServerHost, level: LevelRef, pos: Pos, facing: Direction) -> (f32, u64) {
    let behind = offset(pos, opposite(facing));
    let Some(state) = level.block_state(host, behind) else {
        return (1.0, 0);
    };
    let extra = match state.block().id(host) {
        Some("create_new_age:basic_motor_extension") => 64_000,
        Some("create_new_age:advanced_motor_extension") => 256_000,
        _ => return (1.0, 0),
    };
    let facts = host.block_states();
    let turned = state.property(&facts, "facing").ok().flatten().and_then(parse_direction);
    if turned != Some(facing) {
        return (1.0, 0);
    }
    (setting(host, level, behind).unwrap_or(100).max(1) as f32 / 100.0, extra)
}

/// The value set on a block's value box.
#[cfg(not(test))]
fn setting(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> Option<i32> {
    create::api::settings::get_value(host, level, pos)
}

#[cfg(test)]
fn setting(_host: &dyn ServerHost, _level: LevelRef, _pos: Pos) -> Option<i32> {
    None
}

/// Sets a block's value box. False when it could not be.
#[cfg(not(test))]
fn set(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, value: i32) -> bool {
    create::api::settings::set_value(host, level, pos, value).is_ok()
}

#[cfg(test)]
fn set(_host: &mut dyn ServerHost, _level: LevelRef, _pos: Pos, _value: i32) -> bool {
    false
}

/// A boiler's heat from the block at `pos`.
#[cfg(not(test))]
fn boiler_heat(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> f32 {
    create::api::boiler::find_heat(host, level, pos)
}

#[cfg(test)]
fn boiler_heat(_host: &dyn ServerHost, _level: LevelRef, _pos: Pos) -> f32 {
    -1.0
}

fn surroundings(
    host: &mut dyn ServerHost,
    level: LevelRef,
    due: &[(Pos, MachineKind)],
) -> Surroundings {
    let mut around = Surroundings::default();
    for &(pos, kind) in due {
        match kind {
            MachineKind::HeatPipe => {
                let below = boiler_heat(&*host, level, offset(pos, Direction::Down));
                around.below.insert(pos, below);
            }
            MachineKind::BasicSolarPlate | MachineKind::AdvancedSolarPlate => {
                let above = offset(pos, Direction::Up);
                let sky = level.brightness(&*host, LightLayer::Sky, above).unwrap_or(0);
                let dark = level.get_sky_darken(&*host).unwrap_or(0);
                around.light.insert(pos, (sky - 2 * dark) as f32);
            }
            MachineKind::ReactorFuelAcceptor => {
                if let Some(slots) = level.capability(host, &ITEMS, pos, None)
                    && let Some(item) = slots.resource(host, 0)
                    && item.item().id(&*host) == Some(NUCLEAR_FUEL)
                {
                    around.fuel.insert(pos, slots.amount(host, 0) as u32);
                }
            }
            _ => {}
        }
    }
    around
}

fn take_fuel(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, count: u32) {
    if let Some(slots) = level.capability(host, &ITEMS, pos, None)
        && let Some(item) = slots.resource(host, 0)
    {
        let _ = host.transaction(|host, tx| slots.extract_at(host, tx, 0, &item, count as _));
    }
}

/// What another mod's block would give and take through its `side`; None if it holds no energy.
fn ask(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Direction) -> Option<(u64, u64)> {
    let store = level.capability(host, &ENERGY, pos, Some(side))?;
    // Tried and taken back: a transaction that fails changes nothing.
    let mut ask = |out: bool| {
        let mut moved = 0;
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            let done = if out {
                store.extract(host, tx, MOST_FOREIGN)
            } else {
                store.insert(host, tx, MOST_FOREIGN)
            };
            moved = done.unwrap_or(0);
            Err(())
        });
        u64::from(moved)
    };
    Some((ask(true), ask(false)))
}

/// Moves `amount` FE into (+) or out of (-) another mod's block, as [`ask`] said it could.
fn move_foreign(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: Direction, amount: i64) {
    if amount == 0 {
        return;
    }
    let Some(store) = level.capability(host, &ENERGY, pos, Some(side)) else {
        return;
    };
    let fe = u32::try_from(amount.unsigned_abs()).unwrap_or(u32::MAX);
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        let done = if amount > 0 { store.insert(host, tx, fe) } else { store.extract(host, tx, fe) };
        done.map(|_| ()).map_err(|_| ())
    });
}

/// Gives a motor's or engine's speed and stress to Create's network.
fn drive(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, rpm: i32, runs: bool, stress: f32) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let data = Compound::from([
        ("Powered".into(), Tag::Byte(i8::from(runs))),
        (TARGET_RPM.into(), Tag::Int(rpm)),
        ("Cap".into(), Tag::Float(stress.to_bits())),
    ]);
    let _ = be.merge_data(host, data);
    let _ = create_kinetics::refresh(host, level, pos);
}

pub fn set_property(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, name: &str, value: &str) {
    let next = {
        let facts = host.block_states();
        level.block_state(&*host, pos).and_then(|state| {
            let differs = state.property(&facts, name).ok().flatten() != Some(value);
            differs.then(|| state.with(&facts, name, value).ok()).flatten()
        })
    };
    if let Some(next) = next {
        let _ = level.set_block(host, pos, next, flags());
    }
}

fn default_state(host: &dyn ServerHost, block: &str) -> Option<BlockState> {
    let key = host.block_key(block)?;
    let facts = host.block_states();
    facts.states_of(key)?.iter().next()
}

/// `ReactorRodBlock.explode`: the rod goes, so that it doesn't shield what is around it, and
/// corium is left.
fn blow_up(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, radius: f32) {
    let _ = level.remove_block(host, pos, false);
    let _ = level.explode(
        host,
        None,
        crate::center(pos),
        radius,
        true,
        ExplosionInteraction::Tnt,
        ExplosionSettings::default(),
    );
    if let Some(corium) = default_state(&*host, "create_new_age:corium") {
        let _ = level.set_block(host, pos, corium, flags());
    }
}

/// Energisers give a belt's or depot's charge back after ten ticks without being asked
/// (`EnergiserBehaviour.tick`), and forget the item.
fn rest_belts(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let rested: Vec<Pos> = with_world(dim, |w| {
        w.nodes
            .iter_mut()
            .filter_map(|(pos, node)| {
                let refund = node.belt_idle_tick()?;
                node.stored_fe = node.stored_fe.saturating_add(refund).min(node.capacity());
                Some(*pos)
            })
            .collect()
    });
    for pos in rested {
        if let Some(entity) = host.block_entity(level, pos) {
            let data = Compound::from([
                ("charged".into(), Tag::Long(0)),
                ("needed".into(), Tag::Long(0)),
                ("capacitorMode".into(), Tag::Byte(0)),
            ]);
            let _ = entity.merge_data_quiet(host, data);
            let _ = entity.sync(host);
        }
    }
}

/// Puts what each machine holds into its block's own energy store, where other mods find it.
fn write_energy(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let changed: Vec<(Pos, u64)> = with_world(dim, |w| {
        w.nodes
            .iter_mut()
            .filter(|(_, node)| node.loaded && node.kind.has_energy_buffer())
            .filter_map(|(pos, node)| Some((*pos, node.give_buffer()?)))
            .collect()
    });
    for (pos, fe) in changed {
        if let Some(be) = host.block_entity(level, pos) {
            // No client reads it: goggles read what `show` sends.
            let fe = i32::try_from(fe).unwrap_or(i32::MAX);
            let _ = be.merge_data_quiet(host, Compound::from([("energy".into(), Tag::Int(fe))]));
        }
    }
}

/// Sends what goggles show, where it changed.
fn show(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let figures: Vec<(Pos, Compound)> = with_world(dim, |w| {
        let loaded = w.nodes.iter().filter(|(_, n)| n.loaded);
        loaded.filter_map(|(pos, node)| Some((*pos, goggles::shown(node)?))).collect()
    });
    for (pos, data) in figures {
        let key = (dim.to_owned(), pos);
        if SHOWN.with_borrow(|s| s.get(&key) == Some(&data)) {
            continue;
        }
        if let Some(be) = host.block_entity(level, pos)
            && be.merge_data(host, data.clone()).is_ok()
        {
            SHOWN.with_borrow_mut(|s| s.insert(key, data));
        }
    }
}

/// Takes up what a machine new to the level keeps in its block entity: what was set on it, and
/// what it held when a contraption picked it up.
fn welcome(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    for (_, pos, carried) in ARRIVED.with_borrow_mut(|a| of_dim(a, dim, |e| &e.0)) {
        let Some(data) = host.block_entity(level, pos).and_then(|be| be.data(&*host)) else {
            continue;
        };
        with_world(dim, |w| {
            if let Some(node) = w.nodes.get_mut(&pos) {
                take_up(node, &data, carried);
            }
        });
        // The wires it had were dropped where it was picked up.
        if data.contains_key(&WIRE_LINKS.into()) {
            wires_changed(dim);
        }
    }
}

fn take_up(node: &mut MachineNode, data: &Compound, carried: bool) {
    if node.kind.is_motor() {
        if let Some(Tag::Int(rpm)) = data.get(&TARGET_RPM.into()) {
            node.set_target(*rpm);
        }
        node.wants_signal = matches!(data.get(&WANTS_SIGNAL.into()), Some(Tag::Byte(b)) if *b != 0);
    }
    if carried && node.kind.is_heat_node() {
        (node.heat, node.fuel) = goggles::carried(data);
    }
}

/// An empty hand turns a motor's speed up, or down when sneaking. Returns the new speed, whether
/// it runs and what it holds.
pub fn turn_motor(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: Pos,
    by: i32,
) -> Option<(i32, bool, u64)> {
    let told = with_world(dim, |w| {
        let node = w.nodes.get_mut(&pos)?;
        node.set_target(node.target_rpm + by);
        Some((node.target_rpm, node.used > 0, node.stored_fe))
    })?;
    write(host, level, pos, TARGET_RPM, Tag::Int(told.0));
    Some(told)
}

/// A wrench has a motor run with a redstone signal instead of without one, and back
/// (`needsPower`). Returns whether it now needs one.
pub fn flip_motor(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: Pos) -> Option<bool> {
    let wants = with_world(dim, |w| {
        let node = w.nodes.get_mut(&pos)?;
        node.wants_signal = !node.wants_signal;
        Some(node.wants_signal)
    })?;
    write(host, level, pos, WANTS_SIGNAL, Tag::Byte(i8::from(wants)));
    Some(wants)
}

/// Whether the other block's wire hangs from its foot, as a street light's does.
fn hangs_low(kind: MachineKind) -> bool {
    kind == MachineKind::StreetLight
}

/// The wires each block draws: each is drawn from one of its ends.
fn wire_tags(world: &NewAgeWorld) -> HashMap<Pos, Vec<Tag>> {
    let mut wires: HashMap<Pos, Vec<Tag>> = world
        .nodes
        .iter()
        .filter(|(_, node)| node.kind.is_wired())
        .map(|(pos, _)| (*pos, Vec::new()))
        .collect();
    for link in &world.links {
        let low = world.nodes.get(&link.b).is_some_and(|n| hangs_low(n.kind));
        let wire = Compound::from([
            ("dx".into(), Tag::Int(link.b[0] - link.a[0])),
            ("dy".into(), Tag::Int(link.b[1] - link.a[1])),
            ("dz".into(), Tag::Int(link.b[2] - link.a[2])),
            ("low".into(), Tag::Byte(i8::from(low))),
            ("block".into(), Tag::String(link.tier.wire_block_id().into())),
        ]);
        wires.entry(link.a).or_default().push(Tag::Compound(wire));
    }
    wires
}

fn show_wires(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    for (pos, wires) in with_world(dim, |w| wire_tags(w)) {
        if wires.is_empty()
            && let Some(be) = host.block_entity(level, pos)
            && be.data(&*host).is_some_and(|d| !d.contains_key(&WIRE_LINKS.into()))
        {
            continue;
        }
        write(host, level, pos, WIRE_LINKS, Tag::List(wires));
    }
}

/// Where older saves kept a street light's setting, which its value box has now.
const OLD_LIGHT: &str = "DesiredLight";

pub fn write_state() -> Compound {
    WORLDS.with_borrow(|worlds| {
        let long = |fe: u64| Tag::Long(i64::try_from(fe).unwrap_or(i64::MAX));
        let nodes = worlds.iter().flat_map(|(dim, w)| {
            w.nodes.iter().map(move |(&pos, n)| {
                let mut c = saved::at(dim, pos);
                saved::put(&mut c, "Block", Tag::String(n.kind.block_id().into()));
                saved::put(&mut c, "Fe", long(n.stored_fe));
                saved::put(&mut c, "Buffer", long(n.last_synced_fe));
                saved::put(&mut c, "Heat", Tag::Float(n.heat.to_bits()));
                saved::put(&mut c, "Fuel", Tag::Int(n.fuel));
                if n.kind == MachineKind::CarbonBrushes {
                    saved::put(&mut c, "Makes", long(n.makes));
                }
                if n.kind.is_motor() {
                    saved::put(&mut c, TARGET_RPM, Tag::Int(n.target_rpm));
                    saved::put(&mut c, WANTS_SIGNAL, Tag::Byte(i8::from(n.wants_signal)));
                    saved::put(&mut c, "ExtraCapacity", long(n.extra_energy_cap));
                }
                if let Some(light) = n.old_light {
                    saved::put(&mut c, OLD_LIGHT, Tag::Int(i32::from(light)));
                }
                if n.belt_needed > 0 {
                    saved::put(&mut c, "BeltCharged", long(n.belt_charged));
                    saved::put(&mut c, "BeltNeeded", long(n.belt_needed));
                    saved::put(&mut c, "BeltSince", Tag::Int(n.belt_since_update as i32));
                    saved::put(&mut c, "BeltCapacitor", Tag::Byte(i8::from(n.belt_capacitor)));
                }
                c
            })
        });
        let links = worlds.iter().flat_map(|(dim, w)| {
            w.links.iter().map(move |l| {
                let mut c = saved::at(dim, l.a);
                saved::put(&mut c, "To", Tag::IntArray(l.b.to_vec()));
                saved::put(&mut c, "Wire", Tag::String(l.tier.item_id().into()));
                c
            })
        });
        Compound::from([
            ("Nodes".into(), saved::list(nodes)),
            ("Links".into(), saved::list(links)),
        ])
    })
}

fn read_node(node: &mut MachineNode, c: &Compound) {
    let fe = |key: &str| saved::long(c, key).max(0) as u64;
    let flag = |key: &str| matches!(c.get(&key.into()), Some(Tag::Byte(b)) if *b != 0);
    node.turns = UNTOLD;
    node.extra_energy_cap = fe("ExtraCapacity").min(256_000);
    node.stored_fe = fe("Fe").min(node.capacity());
    let in_block = if c.contains_key(&"Buffer".into()) { fe("Buffer") } else { fe("Fe") };
    node.last_synced_fe = in_block.min(node.kind.energy_capacity());
    node.makes = if node.kind == MachineKind::CarbonBrushes { fe("Makes").min(1_000_000) } else { 0 };
    // Older saves kept it whole.
    let heat = match c.get(&"Heat".into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => saved::int(c, "Heat") as f32,
    };
    node.heat = if heat.is_finite() { heat.clamp(0.0, crate::heat::MAX_ROD_HEAT) } else { 0.0 };
    node.fuel = saved::int(c, "Fuel").clamp(0, crate::heat::MAX_ROD_FUEL);
    if node.kind.is_motor() {
        if c.contains_key(&TARGET_RPM.into()) {
            node.set_target(saved::int(c, TARGET_RPM));
        }
        node.wants_signal = flag(WANTS_SIGNAL);
    }
    if node.kind == MachineKind::StreetLight && c.contains_key(&OLD_LIGHT.into()) {
        node.old_light = Some(saved::int(c, OLD_LIGHT).clamp(0, 15) as u8);
    }
    node.belt_charged = fe("BeltCharged");
    node.belt_needed = fe("BeltNeeded");
    node.belt_since_update =
        (saved::int(c, "BeltSince").max(0) as u32).min(crate::engine::BELT_TIMEOUT_TICKS);
    node.belt_capacitor = flag("BeltCapacitor");
}

pub fn read_state(data: &Compound) {
    for c in saved::entries(data, "Nodes") {
        if let (Some((dim, pos)), Some(kind)) = (
            saved::place(c),
            saved::text(c, "Block").and_then(|b| MachineKind::from_block_id(&b)),
        ) {
            with_world(&dim, |w| read_node(w.ensure(pos, kind), c));
        }
    }
    for c in saved::entries(data, "Links") {
        if let (Some((dim, a)), Some(b), Some(tier)) = (
            saved::place(c),
            saved::position(c, "To"),
            saved::text(c, "Wire").and_then(|s| WireTier::from_item(&s)),
        ) && with_world(&dim, |w| w.connect(a, b, tier)).is_ok()
        {
            wires_changed(&dim);
        }
    }
}

/// Whether the block at `pos` is another lamp post.
pub fn is_post(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    level.block_state(host, pos).and_then(|s| s.block().id(host)) == Some(blocks::LAMP_POST)
}

pub fn play(host: &mut dyn ServerHost, level: LevelRef, sound: &str, pos: Pos) {
    level.play_sound(host, sound, crate::center(pos), SoundSource::Blocks, 1.0, 1.0, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_machine_holds_and_is_set_to_is_saved_with_the_world() {
        forget();
        let dim = "minecraft:overworld";
        with_world(dim, |w| {
            let motor = w.ensure([0, 0, 0], MachineKind::BasicMotor);
            motor.extra_energy_cap = 64_000;
            (motor.stored_fe, motor.last_synced_fe) = (70_000, 16_000);
            (motor.target_rpm, motor.wants_signal) = (-48, true);
            let rod = w.ensure([1, 0, 0], MachineKind::ReactorRod);
            (rod.heat, rod.fuel) = (1_234.5, 77);
            w.ensure([2, 0, 0], MachineKind::ElectricalConnector);
            w.ensure([5, 0, 0], MachineKind::StreetLight);
            w.connect([2, 0, 0], [5, 0, 0], WireTier::OverchargedIron).expect("in reach");
        });
        let data = write_state();
        forget();
        read_state(&data);
        with_world(dim, |w| {
            let motor = &w.nodes[&[0, 0, 0]];
            assert_eq!((motor.stored_fe, motor.last_synced_fe), (70_000, 16_000));
            assert_eq!((motor.target_rpm, motor.wants_signal), (-48, true));
            let rod = &w.nodes[&[1, 0, 0]];
            assert_eq!((rod.heat, rod.fuel), (1_234.5, 77));
            assert_eq!(w.links.len(), 1);
        });
        forget();
    }

    #[test]
    fn a_save_can_not_give_a_machine_more_than_it_can_hold() {
        let mut node = MachineNode::new(MachineKind::ReactorRod);
        read_node(
            &mut node,
            &Compound::from([
                ("Heat".into(), Tag::Float(f32::NAN.to_bits())),
                ("Fuel".into(), Tag::Int(i32::MAX)),
            ]),
        );
        assert_eq!((node.heat, node.fuel), (0.0, crate::heat::MAX_ROD_FUEL));
        let mut node = MachineNode::new(MachineKind::BasicMotor);
        read_node(
            &mut node,
            &Compound::from([
                ("Fe".into(), Tag::Long(i64::MAX)),
                ("Heat".into(), Tag::Int(-3)),
                (TARGET_RPM.into(), Tag::Int(9_999)),
            ]),
        );
        assert_eq!((node.stored_fe, node.heat, node.target_rpm), (16_000, 0.0, 128));
    }

    /// An older version's file, as it wrote it.
    #[test]
    fn an_older_save_is_still_read() {
        let dim = "test:older_save";
        let node = |x: i32, block: &str, own: Vec<(&str, Tag)>| {
            let mut c = saved::at(dim, [x, 0, 0]);
            saved::put(&mut c, "Block", Tag::String(block.into()));
            for (key, value) in own {
                saved::put(&mut c, key, value);
            }
            c
        };
        let mut wire = saved::at(dim, [0, 0, 0]);
        saved::put(&mut wire, "To", Tag::IntArray(vec![16, 0, 0]));
        saved::put(&mut wire, "Wire", Tag::String(WireTier::Copper.item_id().into()));
        let nodes = [
            node(0, "create_new_age:electrical_connector", vec![("Fe", Tag::Long(5))]),
            node(16, "create_new_age:street_light", vec![("DesiredLight", Tag::Int(6))]),
            node(2, "create_new_age:heat_pipe", vec![("Heat", Tag::Int(300))]),
            node(
                3,
                "create_new_age:basic_motor",
                vec![("Fe", Tag::Long(900)), ("TargetRpm", Tag::Int(-32))],
            ),
        ];
        read_state(&Compound::from([
            ("Nodes".into(), saved::list(nodes.into_iter())),
            ("Links".into(), saved::list([wire].into_iter())),
        ]));
        let check = || {
            with_world(dim, |w| {
                assert_eq!(w.links.len(), 1);
                assert_eq!(w.nodes[&[16, 0, 0]].old_light, Some(6));
                assert_eq!(w.nodes[&[2, 0, 0]].heat, 300.0);
                let motor = &w.nodes[&[3, 0, 0]];
                assert_eq!((motor.stored_fe, motor.target_rpm), (900, -32));
            });
        };
        check();
        // The light's chunk may not load before the next save.
        let data = write_state();
        forget();
        read_state(&data);
        check();
        forget();
    }

    #[test]
    fn a_light_given_its_block_entity_keeps_its_energy_wires_and_setting() {
        forget();
        let dim = "test:old_light";
        with_world(dim, |w| {
            w.ensure([0, 0, 0], MachineKind::ElectricalConnector);
            let light = w.ensure([5, 0, 0], MachineKind::StreetLight);
            (light.stored_fe, light.last_synced_fe, light.old_light) = (200, 200, Some(6));
            w.connect([0, 0, 0], [5, 0, 0], WireTier::Copper).expect("in reach");
            let data = new_store(w.ensure([5, 0, 0], MachineKind::StreetLight));
            let Some(Tag::Int(store)) = data.get(&"energy".into()) else { panic!("energy") };
            let light = w.ensure([5, 0, 0], MachineKind::StreetLight);
            light.take_buffer(*store as u64);
            assert_eq!((light.stored_fe, light.old_light), (200, Some(6)));
            assert_eq!(w.links.len(), 1);
        });
        forget();
    }

    #[test]
    fn an_energisers_old_slots_are_found() {
        let row = |slot: i8, id: &str| {
            Tag::Compound(Compound::from([
                ("Slot".into(), Tag::Byte(slot)),
                ("id".into(), Tag::String(id.into())),
                ("count".into(), Tag::Int(3)),
            ]))
        };
        let rows = vec![row(0, "minecraft:diamond"), row(1, "minecraft:stick")];
        let old = Compound::from([("Items".into(), Tag::List(rows))]);
        let ids: Vec<_> = old_items(&old).into_iter().map(|i| saved::text(i, "id")).collect();
        assert_eq!(ids, [Some("minecraft:diamond".into()), Some("minecraft:stick".into())]);
        let emptied = Compound::from([("Items".into(), Tag::List(Vec::new()))]);
        assert!(old_items(&emptied).is_empty() && old_items(&Compound::new()).is_empty());
    }

    #[test]
    fn a_contraption_gives_a_machine_back_as_it_took_it() {
        let data = Compound::from([
            (TARGET_RPM.into(), Tag::Int(-64)),
            (WANTS_SIGNAL.into(), Tag::Byte(1)),
        ]);
        let mut motor = MachineNode::new(MachineKind::AdvancedMotor);
        take_up(&mut motor, &data, true);
        assert_eq!((motor.target_rpm, motor.wants_signal), (-64, true));

        let mut hot = MachineNode::new(MachineKind::HeatPipe);
        hot.heat = 500.0;
        let data = goggles::shown(&hot).expect("figures");
        let mut landed = MachineNode::new(MachineKind::HeatPipe);
        take_up(&mut landed, &data, false);
        assert_eq!(landed.heat, 0.0, "placed anew it is cold");
        take_up(&mut landed, &data, true);
        assert_eq!(landed.heat, 500.0);
    }

    #[test]
    fn a_wire_to_a_street_light_hangs_from_its_foot() {
        let mut w = NewAgeWorld::default();
        w.ensure([0, 0, 0], MachineKind::ElectricalConnector);
        w.ensure([3, 1, 0], MachineKind::StreetLight);
        w.connect([0, 0, 0], [3, 1, 0], WireTier::Copper).expect("in reach");
        let tags = wire_tags(&w);
        let Tag::Compound(wire) = &tags[&[0, 0, 0]][0] else { panic!("a wire") };
        assert_eq!(wire.get(&"low".into()), Some(&Tag::Byte(1)));
        assert_eq!(wire.get(&"dx".into()), Some(&Tag::Int(3)));
        assert!(tags[&[3, 1, 0]].is_empty(), "drawn once");
    }
}
