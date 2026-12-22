//! The inventory bridge and the inventory access port: blocks that pass on the inventories beside
//! them (`InventoryBridgeBlockEntity`, `InventoryAccessPortBlockEntity`). A redstone signal cuts
//! either off.
//!
//! The bridge joins the two inventories along its axis into one, the negative side's slots first.
//! A filter at each end says what belongs in that inventory.

use crate::create_kinetics::direction_name;
use crate::engine::{
    axis_endpoints, direction_axis, direction_offset, inventory_access_target_dir,
    nearest_directions, opposite_direction, placement_directions,
};
use crate::filter::{self, Filter, Slot};
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, Capability, ClientHost,
    Compound, Direction, HasAnalogOutputEvent, Host, HostBlockStates, HostSide, ITEMS,
    InteractionResult, ItemPart, ItemResource, LevelHost, LevelRandomHost, LevelRef, LevelSide,
    NeighbourUpdate, OnBlockPlacedByEvent, Overanswered, PlacementSource,
    PreRemoveSideEffectsEvent, Registrar, ResourceHandler, ServerHost, StateForPlacementEvent,
    StorageSlot, Tag, TransactionContext, TransactionError, UseItemOnEvent, UseWithoutItemEvent,
    resource_util,
};
use std::cell::Cell;
use std::thread::LocalKey;

pub const BRIDGE: &str = "create_connected:inventory_bridge";
pub const PORT: &str = "create_connected:inventory_access_port";
/// The filters of the negative and the positive side, in the block entity's data.
const FILTERS: [&str; 2] = ["NegativeFilter", "PositiveFilter"];
const POWERED: &str = "Powered";
/// The comparator's reading, and the last one the blocks around were told of.
const SIGNAL: &str = "Signal";
const TOLD: &str = "Told";
/// Ticks between two readings.
const READ_TICKS: i64 = 8;

thread_local! {
    /// Set while a bridge is asked: one bridge doesn't reach through another
    /// (`preventRecursion`). A port may reach through a bridge and the other way round.
    static IN_BRIDGE: Cell<bool> = const { Cell::new(false) };
    static IN_PORT: Cell<bool> = const { Cell::new(false) };
}

type Items = Capability<dyn ResourceHandler<ItemResource>>;

fn offset(pos: [i32; 3], to: Direction) -> [i32; 3] {
    let o = direction_offset(to);
    [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]]
}

fn once<R>(
    guard: &'static LocalKey<Cell<bool>>,
    otherwise: R,
    ask: impl FnOnce(R) -> R,
) -> R {
    if guard.replace(true) {
        return otherwise;
    }
    let answer = ask(otherwise);
    guard.set(false);
    answer
}

#[cfg(test)]
thread_local! {
    /// The tests' host keeps no data in its block entities: this is the asked block's.
    static DATA: std::cell::RefCell<Compound> = std::cell::RefCell::new(Compound::new());
}

#[cfg(test)]
fn data_at(_: &dyn ServerHost, _: LevelRef, _: [i32; 3]) -> Compound {
    DATA.with_borrow(Clone::clone)
}

#[cfg(not(test))]
fn data_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Compound {
    host.block_entity(level, pos).and_then(|entity| entity.data(host)).unwrap_or_default()
}

fn is_powered(data: &Compound) -> bool {
    matches!(data.get(&POWERED.into()), Some(Tag::Byte(b)) if *b != 0)
}

/// Whether an item may be in, go into or come out of one side: it must pass that side's filter,
/// and an item the other side's filter names doesn't belong on a side without one.
fn belongs(own: &Filter, other: &Filter, passes: impl Fn(&Filter) -> bool) -> bool {
    passes(own) && !(own.is_empty() && !other.is_empty() && passes(other))
}

/// The two inventories of a bridge as one.
struct BridgeItems {
    level: LevelRef,
    pos: [i32; 3],
    axis: &'static str,
}

/// What a bridge joins, as one call sees it.
struct Joined {
    sides: [Option<Items>; 2],
    filters: [Filter; 2],
}

impl Joined {
    /// The side slot `index` is on, and its number there.
    fn slot(&self, host: &mut dyn ServerHost, index: usize) -> Option<(usize, usize)> {
        let first = self.sides[0].as_ref().map_or(0, |items| items.size(host));
        if index < first { Some((0, index)) } else { self.sides[1].as_ref().map(|_| (1, index - first)) }
    }

    fn takes(&self, host: &dyn ServerHost, side: usize, resource: &ItemResource) -> bool {
        let [own, other] = [&self.filters[side], &self.filters[1 - side]];
        if own.is_empty() && other.is_empty() {
            return true;
        }
        resource
            .to_stack(1)
            .is_some_and(|stack| belongs(own, other, |filter| filter.passes(host, &stack)))
    }
}

impl BridgeItems {
    fn ask<R>(
        &self,
        host: &mut dyn ServerHost,
        otherwise: R,
        ask: impl FnOnce(&mut dyn ServerHost, &Joined) -> Option<R>,
    ) -> R {
        once(&IN_BRIDGE, otherwise, |otherwise| {
            let data = data_at(&*host, self.level, self.pos);
            if is_powered(&data) {
                return otherwise;
            }
            let (negative, positive) = axis_endpoints(self.axis);
            let sides = [negative, positive].map(|side| {
                let at = offset(self.pos, side);
                self.level.capability(host, &ITEMS, at, Some(opposite_direction(side)))
            });
            let filters = FILTERS.map(|key| filter::read(&*host, &data, key));
            ask(host, &Joined { sides, filters }).unwrap_or(otherwise)
        })
    }
}

impl ResourceHandler<ItemResource> for BridgeItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.ask(host, 0, |host, all| Some(all.sides.iter().flatten().map(|s| s.size(host)).sum()))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.ask(host, None, |host, all| {
            let (side, slot) = all.slot(host, index)?;
            let held = all.sides[side].as_ref()?.resource(host, slot)?;
            all.takes(&*host, side, &held).then_some(Some(held))
        })
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.ask(host, 0, |host, all| {
            let (side, slot) = all.slot(host, index)?;
            let items = all.sides[side].as_ref()?;
            let held = items.resource(host, slot)?;
            all.takes(&*host, side, &held).then(|| items.amount(host, slot))
        })
    }

    fn capacity(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: Option<&ItemResource>,
    ) -> u32 {
        self.ask(host, 0, |host, all| {
            let (side, slot) = all.slot(host, index)?;
            Some(all.sides[side].as_ref()?.capacity(host, slot, resource))
        })
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.ask(host, false, |host, all| {
            let (side, slot) = all.slot(host, index)?;
            let items = all.sides[side].as_ref()?;
            Some(all.takes(&*host, side, resource) && items.is_valid(host, slot, resource))
        })
    }

    /// The slot itself only where no filter stands before it.
    fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
        self.ask(host, None, |host, all| {
            let (side, slot) = all.slot(host, index)?;
            all.filters
                .iter()
                .all(Filter::is_empty)
                .then(|| all.sides[side].as_ref()?.backing(host, slot))
        })
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        self.ask(host, Ok(0), |host, all| {
            let (side, slot) = all.slot(host, index)?;
            all.takes(&*host, side, resource).then_some(())?;
            Some(all.sides[side].as_ref()?.insert_at(host, tx, slot, resource, amount))
        })
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        self.ask(host, Ok(0), |host, all| {
            let (side, slot) = all.slot(host, index)?;
            all.takes(&*host, side, resource).then_some(())?;
            Some(all.sides[side].as_ref()?.extract_at(host, tx, slot, resource, amount))
        })
    }
}

/// The inventory an access port is on.
struct PortItems {
    level: LevelRef,
    pos: [i32; 3],
    target: Direction,
}

impl PortItems {
    fn ask<R>(
        &self,
        host: &mut dyn ServerHost,
        otherwise: R,
        ask: impl FnOnce(&mut dyn ServerHost, &Items) -> R,
    ) -> R {
        once(&IN_PORT, otherwise, |otherwise| {
            if is_powered(&data_at(&*host, self.level, self.pos)) {
                return otherwise;
            }
            let at = offset(self.pos, self.target);
            let side = Some(opposite_direction(self.target));
            match self.level.capability(host, &ITEMS, at, side) {
                Some(items) => ask(host, &items),
                None => otherwise,
            }
        })
    }
}

impl ResourceHandler<ItemResource> for PortItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.ask(host, 0, |host, items| items.size(host))
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.ask(host, None, |host, items| items.resource(host, index))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.ask(host, 0, |host, items| items.amount(host, index))
    }

    fn capacity(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: Option<&ItemResource>,
    ) -> u32 {
        self.ask(host, 0, |host, items| items.capacity(host, index, resource))
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.ask(host, false, |host, items| items.is_valid(host, index, resource))
    }

    fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
        self.ask(host, None, |host, items| items.backing(host, index))
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        self.ask(host, Ok(0), |host, items| items.insert_at(host, tx, index, resource, amount))
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        self.ask(host, Ok(0), |host, items| items.extract_at(host, tx, index, resource, amount))
    }
}

// ---------------------------------------------------------------------------------------------
// The blocks

fn property(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    state.property(&host.block_states(), name).ok().flatten().map(str::to_owned)
}

fn axis_name(axis: Option<&str>) -> &'static str {
    match axis {
        Some("x") => "x",
        Some("z") => "z",
        _ => "y",
    }
}

/// The inventory at `pos` a bridge or port may be attached to: not another one of them
/// (`WrappedItemHandler`).
fn inventory(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
) -> Option<Items> {
    let state = level.block_state(&*host, pos)?;
    if matches!(state.block().id(&*host), None | Some(BRIDGE | PORT)) {
        return None;
    }
    level.capability(host, &ITEMS, pos, side)
}

fn everyone() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

/// Shows which of `sides` have an inventory in the state (`updateConnectedInventory`), and reads
/// them for the comparator, which gets their signals' sum divided by `sides`.
fn update(event: &mut BlockEntityTickEvent<'_>, sides: impl Fn(&dyn Host, BlockState) -> Vec<(&'static str, Direction)>) {
    let Some((pos, level, was_powered, signal, told)) = event.subject.with_view(|view| {
        let int = |key: &str| match view.nbt().get(&key.into()) {
            Some(Tag::Int(n)) => *n,
            _ => 0,
        };
        (view.position(), view.level(), is_powered(view.nbt()), int(SIGNAL), int(TOLD))
    }) else {
        return;
    };
    let host = event.subject.host();
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    // Told a tick after it changed, when the block entity answers with it.
    if told != signal {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
    let powered = level.has_neighbor_signal(&*host, pos);
    let sides = sides(&*host, state);
    let found: Vec<(&str, Option<Items>)> = sides
        .iter()
        .map(|(name, side)| {
            let at = offset(pos, *side);
            let items = (!powered)
                .then(|| inventory(host, level, at, Some(opposite_direction(*side))))
                .flatten();
            (*name, items)
        })
        .collect();
    let read = if powered
        || level.game_time(&*host).is_none_or(|now| now % READ_TICKS == 0)
    {
        let all: i32 = found
            .iter()
            .filter_map(|(_, items)| items.as_ref())
            .map(|items| i32::from(resource_util::comparator_signal(host, &**items)))
            .sum();
        all / found.len().max(1) as i32
    } else {
        signal
    };
    let next = {
        let facts = host.block_states();
        found.iter().try_fold(state, |state, (name, items)| {
            state.with(&facts, name, if items.is_some() { "true" } else { "false" }).ok()
        })
    };
    if let Some(next) = next.filter(|next| *next != state) {
        let _ = level.set_block(host, pos, next, everyone());
    }
    if was_powered != powered {
        level.invalidate_capabilities(host, pos);
    }
    if (was_powered, signal, told) != (powered, read, signal) {
        event.subject.with_view(|mut view| {
            view.set_nbt(POWERED.into(), Some(Tag::Byte(i8::from(powered))));
            view.set_nbt(SIGNAL.into(), Some(Tag::Int(read)));
            view.set_nbt(TOLD.into(), Some(Tag::Int(signal)));
        });
    }
}

fn output(level: &dyn LevelHost, event: &mut AnalogOutputEvent) {
    let data = level
        .block_entity([event.pos.x, event.pos.y, event.pos.z])
        .and_then(|entity| level.block_entity_data(entity));
    if let Some(Tag::Int(signal)) = data.as_ref().and_then(|data| data.get(&SIGNAL.into())) {
        event.output = (*signal).clamp(0, 15);
    }
}

/// The bridge's filter slot on `side` (`InventoryBridgeFilterSlot`): on the upper edge of the
/// end, or on the south edge when the end is the top or bottom.
fn slot(axis: &str, side: Direction) -> Option<Slot> {
    const FAR: f64 = 15.5 / 16.0;
    if direction_axis(side) != axis {
        return None;
    }
    let near = 1.0 - FAR;
    let (at, yaw, tip, roll) = match side {
        Direction::South => ([0.5, FAR, FAR], 180.0, 0.0, 0.0),
        Direction::North => ([0.5, FAR, near], 0.0, 0.0, 0.0),
        Direction::East => ([FAR, FAR, 0.5], 270.0, 0.0, 0.0),
        Direction::West => ([near, FAR, 0.5], 90.0, 0.0, 0.0),
        Direction::Up => ([0.5, FAR, FAR], 180.0, 90.0, 180.0),
        Direction::Down => ([0.5, near, FAR], 180.0, 270.0, 0.0),
    };
    Some(Slot { at, yaw, tip, roll })
}

fn filter_key(side: Direction) -> &'static str {
    FILTERS[usize::from(crate::engine::direction_positive(side))]
}

/// A click on one of the bridge's filter slots.
fn click_filter(
    host: HostSide<'_>,
    click: &mod_api::BlockClick<'_>,
    state: BlockState,
) -> Option<InteractionResult> {
    let face = crate::clicks::face_of(click);
    let local = std::array::from_fn(|i| click.hit.point[i] - f64::from(click.pos[i]));
    let hits = |host: &dyn Host| -> Option<()> {
        let axis = property(host, state, "axis");
        let hit = slot(axis_name(axis.as_deref()), face)?.hit(local);
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(host) == Some(true);
        let may = player.may_build(host) == Some(true);
        (hit && may && !sneaking && !filter::keeps_filter(host, click.stack)).then_some(())
    };
    match host {
        HostSide::Client(host) => hits(&*host)?,
        HostSide::Server(host) => {
            hits(&*host)?;
            let level = host.level(click.dimension.key().id())?;
            let player = host.player(click.player)?;
            let entity = host.block_entity(level, click.pos)?;
            let set =
                filter::click(host, level, player, entity, filter_key(face), click.hand, click.stack);
            set.then_some(())?;
            level.invalidate_capabilities(host, click.pos);
        }
    }
    Some(InteractionResult::Success)
}

struct BridgePart;

#[mod_api::sunrise_part]
impl BlockPart for BridgePart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let look = looking(&event.context.source)?;
        let axis = direction_axis(look.0);
        Some(Some(level.state_with_property(event.state, "axis", axis).unwrap_or(event.state)))
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        click_filter(host, event.click, event.state)
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        // An item the slot leaves alone also gets here.
        event.click.stack.is_none().then_some(())?;
        click_filter(host, event.click, event.state)
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        output(&*level, event);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for BridgePart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        update(event, |host, state| {
            let axis = property(host, state, "axis");
            let (negative, positive) = axis_endpoints(axis_name(axis.as_deref()));
            vec![("attached_negative", negative), ("attached_positive", positive)]
        });
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let nbt = event.entity.nbt();
        let sent = |key: &str| (key.into(), filter::tag_of(filter::saved(nbt, key).cloned()));
        Some(Compound::from(FILTERS.map(sent)))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let axis = property(host, event.state, "axis");
        let axis = axis_name(axis.as_deref());
        let (negative, positive) = axis_endpoints(axis);
        let mut drawn = false;
        for side in [negative, positive] {
            if let Some(slot) = slot(axis, side) {
                drawn |= filter::draw(host, event, filter_key(side), slot);
            }
        }
        if drawn {
            event.draw.keep();
        }
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        for key in FILTERS {
            filter::drop_filter(event, key);
        }
    }
}

/// The nearest looking direction, whether the player sneaks, and the way they face.
fn looking(source: &PlacementSource) -> Option<(Direction, bool, Direction)> {
    match *source {
        PlacementSource::Player { yaw, pitch, sneaking } => Some((
            nearest_directions(yaw, pitch)[0],
            sneaking,
            nearest_directions(yaw, 0.0)[0],
        )),
        PlacementSource::Directional { direction } => Some((direction, false, direction)),
        _ => None,
    }
}

/// The access port's `target` and `facing` toward `side`; `ahead` is the way the player faces.
fn port_state(side: Direction, ahead: Direction) -> [(&'static str, &'static str); 2] {
    let (target, facing) = match side {
        Direction::Up => ("ceiling", ahead),
        Direction::Down => ("floor", ahead),
        _ => ("wall", side),
    };
    let facing = if direction_axis(facing) == "y" { Direction::North } else { facing };
    [("target", target), ("facing", direction_name(facing))]
}

struct PortPart;

fn port_target(host: &dyn Host, state: BlockState) -> Direction {
    let read = |name| property(host, state, name);
    inventory_access_target_dir(
        read("target").as_deref().unwrap_or("wall"),
        read("facing").as_deref().unwrap_or("north"),
    )
}

#[mod_api::sunrise_part]
impl BlockPart for PortPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let (look, sneaking, ahead) = looking(&event.context.source)?;
        let side = if sneaking { look } else { opposite_direction(look) };
        let placed = port_state(side, ahead).into_iter().fold(event.state, |state, (name, value)| {
            level.state_with_property(state, name, value).unwrap_or(state)
        });
        Some(Some(placed))
    }

    fn has_analog_output(&self, _level: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        output(&*level, event);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for PortPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let first = event.subject.with_view(|view| {
            let ticked = view.nbt().get(&POWERED.into()).is_some();
            (!ticked).then(|| (view.level(), view.position()))
        });
        if let Some(Some((level, pos))) = first {
            turn_old_port(event.subject.host(), level, pos);
        }
        update(event, |host, state| vec![("attached", port_target(host, state))]);
    }
}

/// Before 0.2.6 the port took a port on a wall for one facing away from its inventory. One saved
/// then, which never ticked with [`POWERED`], is turned round when only that side has one.
fn turn_old_port(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let ahead = port_target(&*host, state);
    let behind = opposite_direction(ahead);
    if direction_axis(ahead) == "y"
        || inventory(host, level, offset(pos, ahead), Some(behind)).is_some()
        || inventory(host, level, offset(pos, behind), Some(ahead)).is_none()
    {
        return;
    }
    let next = state.with(&host.block_states(), "facing", direction_name(behind));
    if let Ok(next) = next {
        let _ = level.set_block(host, pos, next, everyone());
    }
}

/// Turns a just placed bridge or port to the first inventory in the player's look. Only the
/// server knows them, so this follows the placement.
struct Attach;

#[mod_api::sunrise_part]
impl ItemPart for Attach {
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let (level, pos) = (event.level, event.pos);
        // A new port is not one of `turn_old_port`'s.
        if let Some(entity) = host.block_entity(level, pos) {
            let new = Compound::from([(POWERED.into(), Tag::Byte(0))]);
            let _ = entity.merge_data_quiet(host, new);
        }
        let Some([yaw, pitch]) = event.placer.and_then(|p| p.entity().rotation(&*host)) else {
            return;
        };
        let clicked = Direction::ALL[event.face as usize];
        let Some(side) = placement_directions(yaw, pitch, clicked)
            .into_iter()
            .find(|side| inventory(host, level, offset(pos, *side), None).is_some())
        else {
            return;
        };
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let set: Vec<(&str, &str)> = match state.block().id(&*host) {
            Some(BRIDGE) => vec![("axis", direction_axis(side))],
            Some(PORT) => port_state(side, nearest_directions(yaw, 0.0)[0]).to_vec(),
            _ => return,
        };
        let next = {
            let facts = host.block_states();
            set.into_iter().try_fold(state, |s, (name, value)| s.with(&facts, name, value).ok())
        };
        if let Some(next) = next.filter(|next| *next != state) {
            let _ = level.set_block(host, pos, next, everyone());
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BRIDGE);
    r.block_capability(&ITEMS, &key, |level, side, state, _, offer| {
        let facts = level.block_states();
        let axis = axis_name(state.property(&facts, "axis").ok().flatten());
        offer.offer(|| Box::new(BridgeItems { level: side.level, pos: side.pos, axis }));
    });
    let kind = r.block_entity_type("inventory_bridge").blocks(&[BRIDGE]).build();
    let _ = r.block_entity_part(&kind, BridgePart);

    let key = r.block_key(PORT);
    r.block_capability(&ITEMS, &key, |level, side, state, _, offer| {
        let facts = level.block_states();
        let read = |name| state.property(&facts, name).ok().flatten();
        let target = inventory_access_target_dir(
            read("target").unwrap_or("wall"),
            read("facing").unwrap_or("north"),
        );
        offer.offer(|| Box::new(PortItems { level: side.level, pos: side.pos, target }));
    });
    let kind = r.block_entity_type("inventory_access_port").blocks(&[PORT]).build();
    let _ = r.block_entity_part(&kind, PortPart);

    for id in [BRIDGE, PORT] {
        let item = r.item_key(id);
        r.item_part(item, Attach);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::tests::{stack, with_filter};
    use Direction::{Down, East, North, South, Up, West};
    use mod_api::HostTransaction as _;
    use mod_api::testing::FakeHost;

    const AT: [i32; 3] = [0, 64, 0];
    const LEFT: [i32; 3] = [-1, 64, 0];
    const RIGHT: [i32; 3] = [1, 64, 0];

    /// Two chests of three slots with a bridge at `AT` between them.
    fn stand() -> (FakeHost, BridgeItems) {
        let mut host = FakeHost::new();
        set(Compound::new());
        for pos in [LEFT, RIGHT] {
            host.level.block_entity(pos).with_items(3);
        }
        let level = host.level.level();
        (host, BridgeItems { level, pos: AT, axis: "x" })
    }

    fn put(host: &mut FakeHost, pos: [i32; 3], slot: usize, id: &str, count: u32) {
        let stack = stack(host, id, count);
        host.level.block_entity(pos).items.as_mut().unwrap().slots[slot] = Some(stack);
    }

    fn count(host: &FakeHost, pos: [i32; 3], id: &str) -> u32 {
        host.level.block_entity_at(pos).unwrap().items.as_ref().unwrap().count(id)
    }

    fn set(data: Compound) {
        DATA.with_borrow_mut(|own| *own = data);
    }

    fn insert(host: &mut FakeHost, items: &BridgeItems, id: &str, amount: u32) -> u32 {
        let resource = ItemResource::of(&stack(host, id, 1));
        resource_util::insert_stacking(host, items, &resource, amount, None).unwrap()
    }

    /// Only one side was passed on, chosen by the side asked from.
    #[test]
    fn a_bridge_joins_both_inventories() {
        let (mut host, items) = stand();
        put(&mut host, LEFT, 2, "minecraft:dirt", 5);
        put(&mut host, RIGHT, 0, "minecraft:stone", 7);
        assert_eq!(items.size(&mut host), 6);
        assert_eq!((items.amount(&mut host, 2), items.amount(&mut host, 3)), (5, 7));
        let stone = ItemResource::of(&stack(&mut host, "minecraft:stone", 1));
        assert_eq!(items.resource(&mut host, 3), Some(stone.clone()));
        let taken = host.transaction(|host, tx| items.extract_at(host, tx, 3, &stone, 4)).unwrap();
        assert_eq!((taken, count(&host, RIGHT, "minecraft:stone")), (4, 3));
    }

    #[test]
    fn a_signal_cuts_a_bridge_off() {
        let (mut host, items) = stand();
        put(&mut host, LEFT, 0, "minecraft:dirt", 5);
        set(Compound::from([(POWERED.into(), Tag::Byte(1))]));
        assert_eq!(items.size(&mut host), 0);
        assert_eq!(items.resource(&mut host, 0), None);
        assert_eq!(insert(&mut host, &items, "minecraft:dirt", 5), 0);
    }

    #[test]
    fn a_filter_keeps_its_item_on_its_side() {
        let (mut host, items) = stand();
        let stone = stack(&mut host, "minecraft:stone", 1);
        let filter = with_filter(&host, FILTERS[1], &stone);
        set(filter);
        assert_eq!(insert(&mut host, &items, "minecraft:stone", 10), 10);
        assert_eq!(insert(&mut host, &items, "minecraft:dirt", 10), 10);
        assert_eq!(count(&host, RIGHT, "minecraft:stone"), 10);
        assert_eq!(count(&host, LEFT, "minecraft:dirt"), 10);
        assert_eq!(count(&host, RIGHT, "minecraft:dirt"), 0);
        // What is on the wrong side can't be seen or taken.
        put(&mut host, RIGHT, 2, "minecraft:dirt", 3);
        put(&mut host, LEFT, 2, "minecraft:stone", 3);
        assert_eq!((items.amount(&mut host, 5), items.amount(&mut host, 2)), (0, 0));
        assert_eq!(items.resource(&mut host, 5), None);
    }

    #[test]
    fn the_filter_slots_are_at_both_ends_of_the_axis() {
        for (axis, ends) in [("x", [West, East]), ("y", [Down, Up]), ("z", [North, South])] {
            for side in Direction::ALL {
                assert_eq!(slot(axis, side).is_some(), ends.contains(&side), "{axis} {side:?}");
            }
            assert_eq!(ends.map(filter_key), FILTERS);
        }
        assert!(slot("x", East).unwrap().hit([1.0, 0.95, 0.5]));
        assert!(!slot("x", East).unwrap().hit([1.0, 0.5, 0.5]));
        assert!(slot("y", Up).unwrap().hit([0.5, 1.0, 0.95]));
        assert!(slot("y", Down).unwrap().hit([0.5, 0.0, 0.95]));
    }

    #[test]
    fn an_access_port_is_put_toward_its_inventory() {
        assert_eq!(port_state(East, North), [("target", "wall"), ("facing", "east")]);
        assert_eq!(port_state(Up, West), [("target", "ceiling"), ("facing", "west")]);
        assert_eq!(port_state(Down, South), [("target", "floor"), ("facing", "south")]);
        assert_eq!(port_state(Down, Down), [("target", "floor"), ("facing", "north")]);
    }

    #[test]
    fn an_access_port_reaches_its_inventory_until_a_signal_comes() {
        let (mut host, bridge) = stand();
        put(&mut host, RIGHT, 1, "minecraft:stone", 7);
        let port = PortItems { level: bridge.level, pos: AT, target: East };
        assert_eq!((port.size(&mut host), port.amount(&mut host, 1)), (3, 7));
        set(Compound::from([(POWERED.into(), Tag::Byte(1))]));
        assert_eq!(port.size(&mut host), 0);
    }
}
