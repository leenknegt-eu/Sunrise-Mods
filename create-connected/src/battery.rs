//! The kinetic battery beyond its kinetics (`KineticBatteryBlock`, its block entity and items):
//! the charge it keeps as an item and on a contraption, swapping charge with a battery in the
//! hand or on an arm, placement, and what comparators, displays and goggles read.
//!
//! The charge is worked on in [`BATTERIES`], which is saved with the world, and mirrored in the
//! block entity under upstream's key. The map wins where both have it: a world from before the
//! mirror only has the map.

use crate::engine::{
    BATTERY_CAPACITY_SU_HOURS, BATTERY_MAX_LEVEL, battery_consumed_stress, battery_charge_tick,
    battery_crude_level, battery_discharge_tick, battery_power, battery_stage_complete,
    direction_offset, nearest_directions, opposite_direction,
};
use crate::figures::{number, percent, progress_bar, styled, translate};
use crate::{create_kinetics, saved};
use mod_api::{
    AnalogOutputEvent, BlockDropsEvent, BlockEntityTickEvent, BlockPart, BlockState,
    BlockUpdateFlags, ClientHost, Component, ComponentType, Compound, Direction,
    HasAnalogOutputEvent, Host, HostBlockStates, HostSide, Identifier, InteractionResult,
    ItemBarEvent, ItemPart, ItemStack, ItemTooltipEvent, LevelHost, LevelRandomHost, LevelRef,
    LevelSide, NeighbourUpdate, OnBlockPlacedByEvent, PlacementSource, Registrar, ServerHost,
    StateForPlacementEvent, Tag, Text, UseItemOnEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const BATTERY: &str = "create_connected:kinetic_battery";
/// The old item for a full battery, which a recipe turns into the block's own.
pub const CHARGED: &str = "create_connected:charged_kinetic_battery";
/// `CCDataComponents.KINETIC_BATTERY_CHARGE`.
pub const CHARGE: &str = "create_connected:kinetic_battery_charge";
/// The item model's property (`KineticBatteryOverrides.ID`).
pub const LEVEL_PROPERTY: &str = "create_connected:kinetic_battery_level";
const LEVEL: &str = "batteryLevel";
const CONSUMED: &str = "consumedStress";
/// `SYNC_RATE`: clients hear of a changing charge once a second.
const SYNC_TICKS: i64 = 20;
const SU_HOUR: f64 = 3600.0 * 20.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Battery {
    /// Stress-unit ticks, up to [`BATTERY_MAX_LEVEL`].
    level: f64,
    /// What it gives its network while it discharges.
    consumed: f32,
    /// Changed since clients were last told.
    unsent: bool,
}

type Place = (String, [i32; 3]);

thread_local! {
    static BATTERIES: RefCell<HashMap<Place, Battery>> = RefCell::new(HashMap::new());
}

/// A charge read from a save or an item.
fn sane(level: f64) -> f64 {
    if level.is_finite() { level.clamp(0.0, BATTERY_MAX_LEVEL) } else { 0.0 }
}

struct Charge;

impl Component for Charge {
    type Value = f64;
    fn id(&self) -> &str {
        CHARGE
    }
    fn decode(&self, value: &Tag) -> Option<f64> {
        number_of(value).map(sane)
    }
    fn encode(&self, value: f64) -> Tag {
        Tag::Double(value.to_bits())
    }
}

pub fn component_type() -> ComponentType {
    ComponentType::new(CHARGE)
}

fn number_of(tag: &Tag) -> Option<f64> {
    match tag {
        Tag::Double(bits) => Some(f64::from_bits(*bits)),
        Tag::Float(bits) => Some(f64::from(f32::from_bits(*bits))),
        Tag::Int(n) => Some(f64::from(*n)),
        Tag::Long(n) => Some(*n as f64),
        _ => None,
    }
}

fn level_in(data: &Compound) -> Option<f64> {
    data.get(&LEVEL.into()).and_then(number_of).map(sane)
}

// ---------------------------------------------------------------------------------------------
// The charge of the placed batteries

pub fn clear() {
    BATTERIES.with_borrow_mut(HashMap::clear);
}

pub fn forget(dim: &str, pos: [i32; 3]) {
    BATTERIES.with_borrow_mut(|all| all.remove(&(dim.to_owned(), pos)));
}

fn charge(dim: &str, pos: [i32; 3]) -> Option<f64> {
    BATTERIES.with_borrow(|all| all.get(&(dim.to_owned(), pos)).map(|b| b.level))
}

/// `setBatteryLevel`: sets the charge and shows it at once.
fn set_charge(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3], charge: f64) {
    let new = Battery { level: sane(charge), ..Battery::default() };
    BATTERIES.with_borrow_mut(|all| all.insert((dim.to_owned(), pos), new));
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.merge_data(host, mirrored(new));
    }
    show_level(host, level, pos, new.level);
    outputs_changed(host, level, pos);
}

fn mirrored(battery: Battery) -> Compound {
    Compound::from([
        (LEVEL.into(), Tag::Double(battery.level.to_bits())),
        (CONSUMED.into(), Tag::Float(battery.consumed.to_bits())),
    ])
}

/// Shows the crude charge in the block's state (`updateLevel`).
fn show_level(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], charge: f64) {
    const LEVELS: [&str; 6] = ["0", "1", "2", "3", "4", "5"];
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let crude = LEVELS[battery_crude_level(charge, 5).min(5) as usize];
    let next = {
        let facts = host.block_states();
        let shown = state.property(&facts, "level").ok().flatten();
        (shown != Some(crude)).then(|| state.with(&facts, "level", crude).ok()).flatten()
    };
    if let Some(next) = next {
        let _ = level.set_block(host, pos, next, everyone());
    }
}

fn outputs_changed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    if let Some(state) = level.block_state(&*host, pos) {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
}

fn everyone() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

fn offset(pos: [i32; 3], to: Direction) -> [i32; 3] {
    let o = direction_offset(to);
    [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
}

/// A battery's facing and power, or none for another block.
fn battery_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(Direction, u8)> {
    let state = level.block_state(host, pos)?;
    (state.block().id(host)? == BATTERY).then(|| {
        let facts = host.block_states();
        let read = |name| state.property(&facts, name).ok().flatten();
        (
            read("facing").and_then(create_kinetics::parse_direction).unwrap_or(Direction::North),
            read("power").and_then(|p| p.parse().ok()).unwrap_or(0),
        )
    })
}

/// The block entity's tick: a battery that just came into being here, placed, loaded or set down
/// by a contraption, brings its charge; after that its own data follows [`BATTERIES`].
pub fn tick_entity(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3]) {
    let host = event.subject.host();
    let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
        return;
    };
    event.subject.with_view(|mut view| {
        let stored = level_in(view.nbt());
        let known = BATTERIES.with_borrow_mut(|all| {
            *all.entry((dim, pos)).or_insert_with(|| Battery {
                level: stored.unwrap_or(0.0),
                unsent: stored.is_none(),
                ..Battery::default()
            })
        });
        for (key, value) in mirrored(known) {
            if view.nbt().get(&key) != Some(&value) {
                view.set_nbt(key, Some(value));
            }
        }
    });
}

/// `KineticBatteryBlock.updatePower` and `KineticBatteryBlockEntity.tick` for the batteries of
/// `dim`: each takes its power from a redstone signal or a battery beside it along its facing,
/// then charges from or discharges into its network and shows its crude level.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let positions: Vec<[i32; 3]> = BATTERIES.with_borrow(|all| {
        all.keys().filter(|(d, _)| d == dim).map(|(_, pos)| *pos).collect()
    });

    // 1. Power, from a redstone signal or one less than a battery beside it along its facing.
    for &pos in &positions {
        let Some((facing, power)) = battery_at(&*host, level, pos) else {
            continue;
        };
        let beside: Vec<u8> = [facing, opposite_direction(facing)]
            .into_iter()
            .filter_map(|side| battery_at(&*host, level, offset(pos, side)))
            .filter(|(other, _)| *other == facing)
            .map(|(_, power)| power)
            .collect();
        let want = battery_power(level.has_neighbor_signal(&*host, pos), &beside);
        if want != power {
            let next = level
                .block_state(&*host, pos)
                .and_then(|s| s.with(&host.block_states(), "power", &want.to_string()).ok());
            if let Some(next) = next {
                let _ = level.set_block(host, pos, next, everyone());
            }
        }
    }

    // 2. Read each battery's mode, then the networks the discharging ones drive.
    struct Cell {
        pos: [i32; 3],
        was: Battery,
        now: Battery,
        discharging: bool,
        speed: f32,
    }
    let mut cells: Vec<Cell> = positions
        .iter()
        .filter_map(|&pos| {
            let (_, power) = battery_at(&*host, level, pos)?;
            let was = BATTERIES
                .with_borrow(|all| all.get(&(dim.to_owned(), pos)).copied())
                .unwrap_or_default();
            let speed = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
            let now = Battery { consumed: 0.0, ..was };
            Some(Cell { pos, was, now, discharging: power > 0, speed })
        })
        .collect();
    // Batteries on one network split what its other sources cannot cover. `create::api` does not
    // name a network, so batteries whose network reports the same load are taken as one.
    let loads: Vec<Option<(f32, f32)>> = cells
        .iter()
        .map(|c| {
            (c.discharging && c.was.level > 0.0)
                .then(|| create_kinetics::stress(level, c.pos).map(|s| (s.impact, s.capacity)))
                .flatten()
        })
        .collect();
    for (cell, load) in cells.iter_mut().zip(&loads) {
        if cell.speed == 0.0 {
            continue;
        }
        if cell.discharging {
            if let Some((applied, capacity)) = *load {
                let same = |(a, c): &&(f32, f32)| {
                    a.to_bits() == applied.to_bits() && c.to_bits() == capacity.to_bits()
                };
                let sharing = loads.iter().flatten().filter(same).count();
                cell.now.consumed = battery_consumed_stress(applied, capacity, sharing);
                cell.now.level =
                    battery_discharge_tick(cell.was.level, cell.speed, cell.now.consumed);
            }
        } else {
            let theoretical = create_kinetics::theoretical_speed(level, cell.pos).unwrap_or(0.0);
            let capacity = create_kinetics::stress(level, cell.pos).map_or(0.0, |s| s.capacity);
            cell.now.level =
                battery_charge_tick(cell.was.level, cell.speed, theoretical, capacity);
        }
        cell.now.level = sane(cell.now.level);
    }

    // 3. Store the levels, show the crude one, and tell comparators and clients.
    let second = level.game_time(&*host).unwrap_or(0) % SYNC_TICKS == 0;
    for cell in cells {
        let Cell { pos, was, mut now, .. } = cell;
        now.unsent |= now.level != was.level || now.consumed != was.consumed;
        let send = now.unsent && second;
        now.unsent &= !send;
        BATTERIES.with_borrow_mut(|all| all.insert((dim.to_owned(), pos), now));
        if now.level != was.level {
            show_level(host, level, pos, now.level);
            if battery_crude_level(now.level, 15) != battery_crude_level(was.level, 15) {
                outputs_changed(host, level, pos);
            }
        }
        if send && let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.merge_data_quiet(host, mirrored(now));
            let _ = entity.sync(host);
        }
    }
}

/// What clients are told of a battery, with what Create sends for its kinetics.
pub fn update_tag(data: &Compound) -> Option<Compound> {
    let level = data.get(&LEVEL.into())?.clone();
    let mut own = Compound::from([(LEVEL.into(), level)]);
    if let Some(consumed) = data.get(&CONSUMED.into()) {
        own.insert(CONSUMED.into(), consumed.clone());
    }
    Some(create_kinetics::with_synced_keys(data, own))
}

pub fn write_saved(data: &mut Compound) {
    let list = BATTERIES.with_borrow(|all| {
        saved::list(all.iter().map(|((dim, pos), battery)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Level", Tag::Double(battery.level.to_bits()));
            c
        }))
    });
    saved::put(data, "Batteries", list);
}

pub fn read_saved(data: &Compound) {
    BATTERIES.with_borrow_mut(|all| {
        for c in saved::entries(data, "Batteries") {
            if let Some(place) = saved::place(c) {
                let level = c.get(&"Level".into()).and_then(number_of).map_or(0.0, sane);
                // Clients of an older save were never told.
                all.insert(place, Battery { level, unsent: true, ..Battery::default() });
            }
        }
    });
}

// ---------------------------------------------------------------------------------------------
// Items

/// The charge of a battery item, or none for another item.
fn item_charge(id: &str, charge: Option<f64>) -> Option<f64> {
    match id {
        BATTERY => Some(charge.unwrap_or(0.0)),
        CHARGED => Some(BATTERY_MAX_LEVEL),
        _ => None,
    }
}

fn charge_of(host: &dyn Host, stack: &ItemStack) -> Option<f64> {
    item_charge(stack.item().id(host)?, stack.get(&Charge))
}

fn charged_stack(host: &dyn Host, charge: f64) -> Option<ItemStack> {
    let key = host.item_key(&Identifier::parse(BATTERY).ok()?)?;
    let mut stack = ItemStack::new(key, 1)?;
    stack.set(&Charge, charge).ok()?;
    Some(stack)
}

/// `KineticBatteryBlock.tryInsert`: the charges of the block and of the item once one has filled
/// the other, or none when nothing would move. A discharging battery is filled, a charging one
/// drained.
fn exchange(block: f64, item: f64, discharging: bool) -> Option<(f64, f64)> {
    let moved = if discharging {
        item.min(BATTERY_MAX_LEVEL - block)
    } else {
        -block.min(BATTERY_MAX_LEVEL - item)
    };
    (moved != 0.0).then_some((block + moved, item - moved))
}

/// `KineticBatteryBlock.getStateForPlacement` with `getPreferredFacing`. `battery` reads the
/// facing of a battery to that side, `shaft` whether the block there has a shaft end toward it.
fn placed_facing(
    battery: impl Fn(Direction) -> Option<Direction>,
    shaft: impl Fn(Direction) -> bool,
    looking: Direction,
    sneaking: bool,
) -> Direction {
    use crate::engine::direction_axis as axis;
    if sneaking {
        return looking;
    }
    let along = |side: &Direction| battery(*side).filter(|f| axis(*f) == axis(*side));
    if let Some(facing) = Direction::ALL.iter().find_map(along) {
        return facing;
    }
    let mut toward: Option<Direction> = None;
    for side in Direction::ALL.into_iter().filter(|side| shaft(*side)) {
        if toward.is_some_and(|other| axis(other) != axis(side)) {
            return looking;
        }
        toward = Some(side);
    }
    toward.unwrap_or(looking)
}

/// Which way a battery placed at `pos` faces, on the server, which knows the shafts beside it.
pub fn facing_at(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    [yaw, pitch]: [f32; 2],
    sneaking: bool,
) -> Direction {
    placed_facing(
        |side| battery_at(host, level, offset(pos, side)).map(|(facing, _)| facing),
        |side| {
            create_kinetics::face_speed(host, level, offset(pos, side), opposite_direction(side))
                .is_some()
        },
        nearest_directions(yaw, pitch)[0],
        sneaking,
    )
}

/// `KineticBatteryBlock.setPlacedBy`: the item's charge, and the turning direction of the battery
/// it lines up with.
pub fn placed(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], charge: f64) {
    let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
        return;
    };
    let Some((facing, _)) = battery_at(&*host, level, pos) else {
        return;
    };
    // The one behind it decides over the one ahead.
    let turning = [opposite_direction(facing), facing].into_iter().find_map(|side| {
        let beside = offset(pos, side);
        let (other, _) = battery_at(&*host, level, beside)?;
        let entity = host.block_entity(level, beside).filter(|_| other == facing)?;
        Some(match entity.data(&*host)?.get(&"ScrollValue".into()) {
            Some(Tag::Int(n)) => *n,
            _ => 0,
        })
    });
    if let (Some(turning), Some(entity)) = (turning, host.block_entity(level, pos)) {
        let setting = Compound::from([("ScrollValue".into(), Tag::Int(turning))]);
        let _ = entity.merge_data(host, setting);
    }
    set_charge(host, level, &dim, pos, charge);
    let _ = create_kinetics::refresh(host, level, pos);
}

/// `copyComponents` in the loot table: the dropped battery keeps its charge.
pub fn drops(level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    if level.state_block(event.state) != Some(BATTERY) {
        return;
    }
    let Some(charge) = event.block_entity_data.and_then(level_in) else {
        return;
    };
    let Some(battery) = battery_item() else {
        return;
    };
    for i in 0..event.drops.len() {
        let own = event.drops.get(i).and_then(|d| d.stack()).is_some_and(|s| s.item() == battery);
        if own
            && let Some(mut drop) = event.drops.get_mut(i)
            && let Some(mut item) = drop.to_item_drop()
            && item.stack.set(&Charge, charge).is_ok()
        {
            let _ = drop.set_stack(item.stack);
        }
    }
}

static BATTERY_ITEM: std::sync::OnceLock<mod_api::ItemKey> = std::sync::OnceLock::new();

fn battery_item() -> Option<mod_api::ItemKey> {
    BATTERY_ITEM.get().copied()
}

struct BatteryItem;

#[mod_api::sunrise_part]
impl ItemPart for BatteryItem {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let (level, pos) = (event.level, event.pos);
        if let Some(entity) = event.placer.map(|p| p.entity())
            && let Some(look) = entity.rotation(&*host)
        {
            let sneaking = entity.is_shift_key_down(&*host) == Some(true);
            let facing = facing_at(&*host, level, pos, look, sneaking);
            let next = level.block_state(&*host, pos).filter(|s| {
                s.block().id(&*host) == Some(BATTERY)
            });
            if let Some(state) = next
                && let Ok(next) = state.with(
                    &host.block_states(),
                    "facing",
                    create_kinetics::direction_name(facing),
                )
                && next != state
            {
                let _ = level.set_block(host, pos, next, everyone());
            }
        }
        placed(host, level, pos, event.stack.get(&Charge).unwrap_or(0.0));
    }

    fn item_bar(&self, _host: &dyn ClientHost, event: &mut ItemBarEvent<'_>) {
        if let Some(bar) = bar(event.stack.get(&Charge).unwrap_or(0.0)) {
            *event.bar = Some(bar);
        }
    }
}

/// `KineticBatteryBlockItem.getBarWidth` and `BAR_COLOR`.
fn bar(charge: f64) -> Option<(i32, u32)> {
    (charge > 0.0).then(|| ((13.0 * sane(charge) / BATTERY_MAX_LEVEL).round() as i32, 0x55_55FF))
}

/// `KineticBatteryBlockItem.appendHoverText`.
pub fn tooltip(host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
    if event.stack.item().id(host) != Some(BATTERY) {
        return;
    }
    let charge = event.stack.get(&Charge).unwrap_or(0.0);
    let line = Text::literal(" ").append(charge_figure(charge));
    let _ = event.lines.push(charge_bar(charge), 0xFF_FFFF);
    let _ = event.lines.push(line, 0xFF_FFFF);
}

/// The model of a battery item for its charge.
pub fn item_level(stack: &ItemStack) -> f32 {
    battery_crude_level(stack.get(&Charge).unwrap_or(0.0), 5) as f32
}

// ---------------------------------------------------------------------------------------------
// The block

struct BatteryPart;

#[mod_api::sunrise_part]
impl BlockPart for BatteryPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let (looking, sneaking) = match event.context.source {
            PlacementSource::Player { yaw, pitch, sneaking } => {
                (nearest_directions(yaw, pitch)[0], sneaking)
            }
            PlacementSource::Directional { direction } => (direction, false),
            _ => return None,
        };
        let pos = [event.context.pos.x, event.context.pos.y, event.context.pos.z];
        let battery = |side| {
            let state = level.block_state(offset(pos, side))?;
            (level.state_block(state)? == BATTERY).then_some(())?;
            let facts = level.block_states();
            state.property(&facts, "facing").ok().flatten().and_then(create_kinetics::parse_direction)
        };
        // The shafts beside it are only known once it is placed.
        let facing = placed_facing(battery, |_| false, looking, sneaking);
        let name = create_kinetics::direction_name(facing);
        Some(Some(level.state_with_property(event.state, "facing", name).unwrap_or(event.state)))
    }

    /// Another battery in the hand fills this one or is filled by it.
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let dim = click.dimension.key().id().to_owned();
        match host {
            HostSide::Client(host) => {
                let item = charge_of(&*host, stack)?;
                let level = host.level(&dim)?;
                let (_, power) = battery_at(&*host, level, click.pos)?;
                let data = host.block_entity(level, click.pos)?.data(&*host)?;
                exchange(level_in(&data)?, item, power > 0)?;
            }
            HostSide::Server(host) => {
                let item = charge_of(&*host, stack)?;
                let level = host.level(&dim)?;
                let (_, power) = battery_at(&*host, level, click.pos)?;
                let (block, item) = exchange(charge(&dim, click.pos)?, item, power > 0)?;
                let returned = charged_stack(&*host, item)?;
                let player = host.player(click.player)?;
                // One is swapped even in creative.
                let rest = stack.clone().shrink(1);
                let emptied = rest.is_none();
                let held = rest.or_else(|| Some(returned.clone()));
                let living = host.living(player.entity())?;
                if living.set_hand_item(host, click.hand, held) != Ok(true) {
                    return None;
                }
                if !emptied
                    && let Ok(Some(rest)) = player.give_stack(host, returned)
                {
                    let _ = level.pop_resource(host, click.pos, rest);
                }
                set_charge(host, level, &dim, click.pos, block);
            }
        }
        Some(InteractionResult::Success)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let stored = || {
            level
                .block_entity(pos)
                .and_then(|entity| level.block_entity_data(entity))
                .and_then(|data| level_in(&data))
        };
        let charge = charge(event.dimension.key().id(), pos).or_else(stored).unwrap_or(0.0);
        event.output = battery_crude_level(charge, 15) as i32;
    }
}

// ---------------------------------------------------------------------------------------------
// What it shows

/// How a display shows the charge (`KineticBatteryDisplaySource`'s modes).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Number,
    Percentage,
    ProgressBar,
}

fn display_line(mode: Mode, charge: f64, columns: i32) -> String {
    let full = (charge / BATTERY_MAX_LEVEL) as f32;
    match mode {
        Mode::Number => {
            number((f64::from(full) * BATTERY_CAPACITY_SU_HOURS).round()) + " su-hours"
        }
        Mode::Percentage => percent(full),
        Mode::ProgressBar => progress_bar(full, columns),
    }
}

/// "Charge:" and the bar of 20.
fn charge_bar(charge: f64) -> Text {
    let filled = battery_crude_level(charge, 20) as usize;
    styled(translate("create_connected.battery.charge"), "gray")
        .append(Text::literal(" "))
        .append(styled(Text::literal("|".repeat(filled)), "dark_green"))
        .append(styled(Text::literal("|".repeat(20 - filled.min(20))), "dark_red"))
}

/// "12.5 / 512 su-hours".
fn charge_figure(charge: f64) -> Text {
    let all = Text::literal(number(BATTERY_CAPACITY_SU_HOURS) + " ")
        .append(translate("create_connected.generic.unit.su_hours"));
    styled(Text::literal(number(charge / SU_HOUR)), "blue")
        .append(styled(Text::literal(" / "), "gray"))
        .append(styled(all, "dark_gray"))
}

fn status(power: u8, level: u32) -> &'static str {
    match (power > 0, battery_stage_complete(power, level)) {
        (true, false) => "create_connected.battery.status.discharging",
        (false, false) => "create_connected.battery.status.charging",
        (false, true) => "create_connected.battery.status.full",
        (true, true) => "create_connected.battery.status.empty",
    }
}

/// `addToGoggleTooltip`. Each line with its indent; none before the server told the charge.
fn goggle_lines(power: u8, shown: u32, data: &Compound) -> Vec<(u8, Text)> {
    let Some(charge) = level_in(data) else {
        return Vec::new();
    };
    let state = styled(translate(status(power, shown)), "green");
    let mut lines = vec![
        (0, Text::translate("create_connected.battery.status", vec![state])),
        (0, charge_bar(charge)),
        (1, charge_figure(charge)),
    ];
    if power > 0
        && charge > 0.0
        && let Some(consumed) = data.get(&CONSUMED.into()).and_then(number_of)
    {
        lines.push((0, styled(translate("create_connected.battery.consumption"), "gray")));
        let figure = Text::literal(number(consumed.max(0.0)))
            .append(translate("create.generic.unit.stress"));
        lines.push((1, styled(figure, "blue")));
    }
    lines
}

pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(BATTERY);
    r.block_part(block, BatteryPart);
    let item = r.item_key(BATTERY);
    let _ = BATTERY_ITEM.set(item);
    r.item_part(item, BatteryItem);
    #[cfg(not(test))]
    register_with_create();
}

#[cfg(not(test))]
fn register_with_create() {
    use create::api::arms::{InteractionPoint, register_point};
    use create::api::display::{DisplaySource, SourceQuery, register_source};
    use create::api::goggles::{for_goggles, register_goggle_tooltip};
    fn line(q: &SourceQuery<'_>, mode: Mode) -> Vec<String> {
        let charge = q
            .level
            .dimension()
            .id(q.host)
            .and_then(|dim| charge(dim, q.pos))
            .or_else(|| level_in(&q.host.block_entity(q.level, q.pos)?.data(q.host)?));
        charge.map(|c| display_line(mode, c, q.stats.columns)).into_iter().collect()
    }
    let sources = [
        DisplaySource::new("create_connected:kinetic_battery", "Battery Charge: Number", |q| {
            line(q, Mode::Number)
        }),
        DisplaySource::new(
            "create_connected:kinetic_battery_percentage",
            "Battery Charge: Percentage",
            |q| line(q, Mode::Percentage),
        ),
        DisplaySource::new(
            "create_connected:kinetic_battery_progress_bar",
            "Battery Charge: Progress Bar",
            |q| line(q, Mode::ProgressBar),
        ),
    ];
    for source in sources {
        if let Err(error) = register_source(BATTERY, source) {
            log::error!("a kinetic battery display source was refused: {error}");
        }
    }
    if let Err(error) = register_point(BATTERY, InteractionPoint::new(|_, _| true, arm_insert)) {
        log::error!("the kinetic battery's arm point was refused: {error}");
    }
    let tooltip = register_goggle_tooltip(BATTERY, |q, lines| {
        let read = |name| q.property(name).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        let own = goggle_lines(read("power") as u8, read("level"), q.data);
        let any = !own.is_empty();
        lines.extend(own.into_iter().map(|(indent, text)| for_goggles(text, indent)));
        any
    });
    if let Err(error) = tooltip {
        log::error!("the kinetic battery's goggle lines were refused: {error}");
    }
}

/// `KineticBatteryInteractionPoint.insert`: an arm swaps one battery, as a hand does.
#[cfg(not(test))]
fn arm_insert(
    transfer: create::api::arms::Transfer<'_>,
    point: create::api::arms::Point,
    stack: ItemStack,
) -> Option<ItemStack> {
    use create::api::arms::Transfer;
    let swap = {
        let host = transfer.host();
        let dim = point.level.dimension().id(host).map(str::to_owned);
        dim.and_then(|dim| {
            let item = charge_of(host, &stack)?;
            let (_, power) = battery_at(host, point.level, point.pos)?;
            let (block, item) = exchange(charge(&dim, point.pos)?, item, power > 0)?;
            Some((dim, block, charged_stack(host, item)?))
        })
    };
    let Some((dim, block, returned)) = swap else {
        return Some(stack);
    };
    let rest = stack.shrink(1);
    let Transfer::Commit(host) = transfer else {
        return rest;
    };
    set_charge(host, point.level, &dim, point.pos, block);
    if rest.is_none() {
        return Some(returned);
    }
    let _ = point.level.pop_resource(host, point.pos, returned);
    rest
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Down, East, North, South, Up, West};
    use mod_api::serde_json::Value;

    const FULL: f64 = BATTERY_MAX_LEVEL;

    #[test]
    fn a_battery_in_the_hand_swaps_charge() {
        // Discharging, the block is filled.
        assert_eq!(exchange(FULL * 0.5, FULL * 0.25, true), Some((FULL * 0.75, 0.0)));
        assert_eq!(exchange(FULL * 0.5, FULL, true), Some((FULL, FULL * 0.5)));
        assert_eq!(exchange(FULL, FULL, true), None);
        assert_eq!(exchange(0.0, 0.0, true), None);
        // Charging, the item is.
        assert_eq!(exchange(FULL * 0.5, 0.0, false), Some((0.0, FULL * 0.5)));
        assert_eq!(exchange(FULL, FULL * 0.25, false), Some((FULL * 0.25, FULL)));
        assert_eq!(exchange(0.0, 0.0, false), None);
        assert_eq!(exchange(FULL, FULL, false), None);
        assert_eq!(item_charge(CHARGED, None), Some(FULL));
        assert_eq!(item_charge(BATTERY, None), Some(0.0));
        assert_eq!(item_charge("minecraft:stone", Some(1.0)), None);
    }

    #[test]
    fn a_battery_faces_along_its_neighbours_or_the_look() {
        let none = |_| None;
        let no_shaft = |_| false;
        assert_eq!(placed_facing(none, no_shaft, West, false), West);
        // A battery in line gives its own facing, one beside it none.
        let behind = |side| (side == South).then_some(North);
        assert_eq!(placed_facing(behind, no_shaft, West, false), North);
        assert_eq!(placed_facing(behind, no_shaft, West, true), West);
        let beside = |side| (side == East).then_some(North);
        assert_eq!(placed_facing(beside, no_shaft, West, false), West);
        // Its front goes to a shaft.
        assert_eq!(placed_facing(none, |side| side == Up, West, false), Up);
        assert_eq!(placed_facing(none, |side| matches!(side, Up | East), West, false), West);
        assert_eq!(placed_facing(none, |side| matches!(side, Up | Down), West, false), Up);
    }

    #[test]
    fn the_saved_charge_is_read_and_kept_in_bounds() {
        clear();
        let saved_level = |level: f64| {
            let mut c = saved::at("minecraft:overworld", [1, 2, 3]);
            saved::put(&mut c, "Level", Tag::Double(level.to_bits()));
            Compound::from([("Batteries".into(), saved::list([c].into_iter()))])
        };
        for (level, read) in [(FULL * 0.5, FULL * 0.5), (-5.0, 0.0), (f64::NAN, 0.0), (1e30, FULL)] {
            read_saved(&saved_level(level));
            assert_eq!(charge("minecraft:overworld", [1, 2, 3]), Some(read));
        }
        let mut written = Compound::new();
        write_saved(&mut written);
        clear();
        read_saved(&written);
        assert_eq!(charge("minecraft:overworld", [1, 2, 3]), Some(FULL));
        clear();
        // Upstream writes a double and reads a float.
        let data = Compound::from([(LEVEL.into(), Tag::Float(5.0f32.to_bits()))]);
        assert_eq!(level_in(&data), Some(5.0));
        assert_eq!(level_in(&Compound::new()), None);
    }

    #[test]
    fn displays_show_the_charge_three_ways() {
        assert_eq!(display_line(Mode::Number, FULL * 0.25, 20), "128 su-hours");
        assert_eq!(display_line(Mode::Percentage, FULL * 0.25, 20), "25%");
        assert_eq!(display_line(Mode::ProgressBar, FULL, 15), "█".repeat(10));
        assert_eq!(bar(0.0), None);
        assert_eq!(bar(FULL), Some((13, 0x55_55FF)));
    }

    #[test]
    fn goggles_show_the_charge_the_server_sent() {
        assert!(goggle_lines(0, 0, &Compound::new()).is_empty());
        let data = mirrored(Battery { level: FULL * 0.5, consumed: 12.0, unsent: false });
        assert_eq!(goggle_lines(0, 3, &data).len(), 3);
        assert_eq!(goggle_lines(15, 3, &data).len(), 5);
        assert_eq!(status(0, 5), "create_connected.battery.status.full");
        assert_eq!(status(3, 0), "create_connected.battery.status.empty");
        assert_eq!(status(3, 5), "create_connected.battery.status.discharging");
        assert_eq!(status(0, 0), "create_connected.battery.status.charging");
    }

    /// The item had a model without elements, so it was invisible.
    #[test]
    fn the_item_has_a_model_for_every_level() {
        let text = std::fs::read_to_string("assets/create_connected/items/kinetic_battery.json");
        let json: Value = mod_api::serde_json::from_str(&text.unwrap()).unwrap();
        assert_eq!(json["model"]["property"], LEVEL_PROPERTY);
        let entries = json["model"]["entries"].as_array().unwrap();
        assert_eq!(entries.len(), 6);
        for (i, entry) in entries.iter().enumerate() {
            assert_eq!(entry["threshold"].as_f64(), Some(i as f64));
            let model = format!("create_connected:item/kinetic_battery_level_{i}");
            assert_eq!(entry["model"]["model"], model);
        }
    }
}
