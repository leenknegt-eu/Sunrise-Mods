//! The smart hopper (`SmartHopperBlock`, `SmartHopperBE`): five slots behind a filter. Every eight
//! ticks it takes what lies on it, takes from the container over it, and puts into the container
//! it faces, a stack at most each. A redstone signal stops it, and its slots with it.

use crate::create_kinetics::{direction_name, opposite, parse_direction};
use crate::engine::smart_hopper_facing;
use crate::filter;
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, CanPlaceItemEvent,
    CanTakeItemThroughFaceEvent, ClientHost, Compound, Direction, EntityRef, HasAnalogOutputEvent,
    Host, HostBlockStates, HostTransaction, ITEMS, Identifier, ItemResource, ItemStack,
    LevelRandomHost, LevelRef,
    LevelSide, LevelWriteHost, ModContainer, NeighborChangedEvent, OnPlaceEvent, Overanswered,
    PlacementSource, PreRemoveSideEffectsEvent, Registrar, ResourceHandler, ServerHost,
    StateForPlacementEvent, StorageSlot, TagKey, TransactionContext, TransactionError,
    resource_util,
};
use std::cell::Cell;
use std::ops::ControlFlow;

pub const SMART_HOPPER: &str = "dndesires:smart_hopper";
const SLOTS: usize = 5;
/// Ticks between two transfers (`setLazyTickRate`).
const RATE: i64 = 8;
/// The most one transfer moves.
const MOST: u32 = 64;

thread_local! {
    /// Set while the hopper's own slots are asked for past its filter.
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// Sets [`OWN`] until it is dropped.
struct Own(bool);

impl Own {
    fn enter() -> Self {
        Self(OWN.replace(true))
    }
}

impl Drop for Own {
    fn drop(&mut self) {
        OWN.set(self.0);
    }
}

/// The hopper's slots: as other blocks reach them, behind the filter and shut by a signal, or
/// (`open`) as the hopper itself does.
struct Slots {
    level: LevelRef,
    pos: [i32; 3],
    side: Option<Direction>,
    open: bool,
}

impl Slots {
    fn ask<R>(
        &self,
        host: &mut dyn ServerHost,
        otherwise: R,
        ask: impl FnOnce(&mut dyn ServerHost, &dyn ResourceHandler<ItemResource>) -> R,
    ) -> R {
        let _own = Own::enter();
        match self.level.capability(host, &ITEMS, self.pos, self.side) {
            Some(slots) => ask(host, &*slots),
            None => otherwise,
        }
    }

    fn shut(&self, host: &dyn ServerHost) -> bool {
        !self.open && powered(host, self.level, self.pos)
    }

    fn takes(&self, host: &dyn ServerHost, resource: &ItemResource) -> bool {
        self.open
            || (!powered(host, self.level, self.pos)
                && resource
                    .to_stack(1)
                    .is_some_and(|stack| filter_at(host, self.level, self.pos).passes(host, &stack)))
    }
}

impl ResourceHandler<ItemResource> for Slots {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.ask(host, 0, |host, slots| slots.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.ask(host, None, |host, slots| slots.resource(host, index))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.ask(host, 0, |host, slots| slots.amount(host, index))
    }
    fn capacity(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: Option<&ItemResource>,
    ) -> u32 {
        self.ask(host, 0, |host, slots| slots.capacity(host, index, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.takes(host, resource)
            && self.ask(host, false, |host, slots| slots.is_valid(host, index, resource))
    }
    fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
        self.ask(host, None, |host, slots| slots.backing(host, index))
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
        if !self.takes(host, resource) {
            return Ok(0);
        }
        self.ask(host, Ok(0), |host, slots| {
            slots.insert_at(host, tx, index, resource, amount)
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
        if self.shut(host) {
            return Ok(0);
        }
        self.ask(host, Ok(0), |host, slots| {
            slots.extract_at(host, tx, index, resource, amount)
        })
    }
}

fn powered(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block_state(host, pos).is_some_and(|state| {
        state.property(&host.block_states(), "powered").ok().flatten() == Some("true")
    })
}

fn filter_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> filter::Filter {
    let nbt = host
        .block_entity(level, pos)
        .and_then(|entity| entity.data(host))
        .unwrap_or_default();
    filter::read(host, &nbt)
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(SMART_HOPPER);
    let all: Vec<usize> = (0..SLOTS).collect();
    r.block_container(
        &key,
        ModContainer {
            slots: SLOTS,
            faces: std::array::from_fn(|_| all.clone()),
            inputs: all.clone(),
            outputs: all,
            insert_rules: Vec::new(),
            menu: Some("minecraft:hopper".to_owned()),
        },
    );
    let kind = r
        .block_entity_type("smart_hopper")
        .blocks(&[SMART_HOPPER])
        .build();
    let _ = r.block_entity_part(&kind, SmartHopper);
    r.block_entity_capability_before_game(&ITEMS, &kind, |_, side, _, _, offer| {
        if OWN.get() {
            return;
        }
        let (level, pos, face) = (side.level, side.pos, side.side);
        offer.offer(|| {
            Box::new(Slots {
                level,
                pos,
                side: face,
                open: false,
            })
        });
    });
}

struct SmartHopper;

impl SmartHopper {
    /// `SmartHopperBlock.checkPoweredState`.
    fn check_power(level: &mut dyn LevelWriteHost, pos: [i32; 3], state: BlockState) {
        let Some(powered) = level.has_neighbor_signal(pos) else {
            return;
        };
        let was = state.property(&level.block_states(), "powered").ok().flatten() == Some("true");
        if powered != was {
            level.set_block_property(
                pos,
                "powered",
                if powered { "true" } else { "false" },
                BlockUpdateFlags::CLIENTS,
            );
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for SmartHopper {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = match event.context.source {
            PlacementSource::Player { .. } => smart_hopper_facing(event.context.face),
            _ => return None,
        };
        Some(Some(
            level
                .state_with_property(event.state, "facing", face)
                .unwrap_or(event.state),
        ))
    }

    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        Self::check_power(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        Self::check_power(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }

    fn has_analog_output(
        &self,
        _level: &dyn mod_api::LevelHost,
        event: &mut HasAnalogOutputEvent,
    ) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        if let Some(signal) = level.container_signal([event.pos.x, event.pos.y, event.pos.z]) {
            event.output = signal;
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SmartHopper {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let filter = filter::tag_of(filter::saved(event.entity.nbt()).cloned());
        Some(Compound::from([(filter::FILTER.into(), filter)]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let slots: Vec<_> = [
            Direction::North,
            Direction::South,
            Direction::West,
            Direction::East,
        ]
        .into_iter()
        .filter_map(filter::hopper_slot)
        .collect();
        filter::draw(host, event, &slots);
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        if OWN.get() {
            return Some(true);
        }
        // A vanilla hopper or dropper asks here, without a host to read the state's name with.
        Some(filter::passes_unhosted(&event.entity.nbt, event.stack.item()))
    }

    fn can_take_item_through_face(
        &self,
        host: &dyn Host,
        event: &mut CanTakeItemThroughFaceEvent<'_>,
    ) -> Option<bool> {
        let facts = host.block_states();
        let shut = event.state.property(&facts, "powered").ok().flatten();
        Some(OWN.get() || shut != Some("true"))
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        filter::drop_filter(event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos)) = event.subject.with_view(|view| (view.level(), view.position()))
        else {
            return;
        };
        let host = event.subject.host();
        if level.game_time(&*host).is_none_or(|now| !due(now, pos)) {
            return;
        }
        let Some((state, nbt)) = event
            .subject
            .with_view(|view| (view.state(), view.nbt().clone()))
        else {
            return;
        };
        let host = event.subject.host();
        let facts = host.block_states();
        if state.property(&facts, "powered").ok().flatten() == Some("true") {
            return;
        }
        let facing = state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .and_then(parse_direction)
            .unwrap_or(Direction::Down);
        let filter = filter::read(&*host, &nbt);
        let own = Slots {
            level,
            pos,
            side: None,
            open: true,
        };
        let mut moved = take_lying(host, level, pos, &own, &filter);
        moved |= take_above(host, level, pos, &own, &filter);
        moved |= put_out(host, level, pos, facing, &own, &filter);
        if moved && let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.set_changed(host);
        }
    }
}

/// Whether the hopper at `pos` works in this tick.
fn due(now: i64, pos: [i32; 3]) -> bool {
    let turn = pos.iter().fold(0i64, |sum, v| sum.wrapping_add(i64::from(*v)));
    now.wrapping_add(turn).rem_euclid(RATE) == 0
}

/// The items in `slots` the filter passes, in slot order.
fn passing(
    host: &mut dyn ServerHost,
    slots: &dyn ResourceHandler<ItemResource>,
    filter: &filter::Filter,
) -> Vec<ItemResource> {
    let mut found: Vec<ItemResource> = Vec::new();
    for index in 0..slots.size(host) {
        if slots.amount(host, index) == 0 {
            continue;
        }
        if let Some(resource) = slots.resource(host, index)
            && !found.contains(&resource)
            && resource
                .to_stack(1)
                .is_some_and(|stack| filter.passes(&*host, &stack))
        {
            found.push(resource);
        }
    }
    found
}

/// `handleInput`: a stack of the first item over it that passes and has room.
fn take_above(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    own: &Slots,
    filter: &filter::Filter,
) -> bool {
    let above = [pos[0], pos[1] + 1, pos[2]];
    let Some(from) = level.capability(host, &ITEMS, above, Some(Direction::Down)) else {
        return false;
    };
    let wanted = passing(host, &*from, filter);
    let own: &dyn ResourceHandler<ItemResource> = own;
    matches!(
        resource_util::move_first_stacking(host, &from, own, |r| wanted.contains(r), MOST, None),
        Ok(Some((_, n))) if n > 0
    )
}

/// `handleOutput`: a stack of its first item that passes, if the container it faces has room for
/// any of it. An item without room there holds back the ones after it.
fn put_out(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Direction,
    own: &Slots,
    filter: &filter::Filter,
) -> bool {
    let by = facing.normal();
    let target = [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]];
    let Some(into) = level.capability(host, &ITEMS, target, Some(opposite(facing))) else {
        return false;
    };
    let Some(first) = passing(host, own, filter).into_iter().next() else {
        return false;
    };
    let own: &dyn ResourceHandler<ItemResource> = own;
    matches!(
        resource_util::move_first_stacking(host, own, &into, |r| *r == first, MOST, None),
        Ok(Some((_, n))) if n > 0
    )
}

/// `suckInItems`: the item entities on it, unless a full block covers it.
fn take_lying(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    own: &Slots,
    filter: &filter::Filter,
) -> bool {
    let covered = level
        .block_state(&*host, [pos[0], pos[1] + 1, pos[2]])
        .is_some_and(|state| {
            let through = Identifier::parse("minecraft:does_not_block_hoppers")
                .ok()
                .and_then(|tag| {
                    let key: TagKey<mod_api::BlockKey> = host.tags().key(&tag)?.typed();
                    state.block().is_in_tag(host.tags(), key)
                });
            host.block_states().collision_is_full_block(state) == Some(true)
                && through != Some(true)
        });
    if covered {
        return false;
    }
    let (min, max) = suck_box(pos);
    let mut lying: Vec<EntityRef> = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |entity| {
        lying.push(entity);
        ControlFlow::Continue(())
    });
    let mut any = false;
    for entity in lying {
        if entity.is_alive(&*host) == Some(false) {
            continue;
        }
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.with_stack(&*host, |stack| stack.project()).flatten() else {
            continue;
        };
        if !filter.passes(&*host, &stack) {
            continue;
        }
        let moved = host.transaction(|host, tx| -> Result<u32, ()> {
            let resource = ItemResource::of(&stack);
            let n = resource_util::insert_stacking(host, own, &resource, stack.count(), Some(tx))
                .map_err(drop)?;
            if n == 0 {
                return Err(());
            }
            let rest: Option<ItemStack> = stack.clone().shrink(n);
            match item.set_stack(host, rest) {
                Ok(true) => Ok(n),
                _ => Err(()),
            }
        });
        any |= moved.is_ok();
    }
    any
}

/// The box items are taken from: from the hopper's rim to a block over it.
fn suck_box(pos: [i32; 3]) -> ([f64; 3], [f64; 3]) {
    let [x, y, z] = pos.map(f64::from);
    (
        [x, y + 11.0 / 16.0, z],
        [x + 1.0, y + 2.0, z + 1.0],
    )
}

/// The slot clicked on, when the click is on the plate of one of its sides.
pub fn clicked_slot(face: Direction, local: [f64; 3]) -> bool {
    filter::hopper_slot(face).is_some_and(|slot| slot.hit(local))
}

/// The state after a wrench on `face`: only the top and bottom turn it, about y.
pub fn turned_by_wrench(face: Direction, facing: &str) -> Option<&'static str> {
    matches!(face, Direction::Up | Direction::Down)
        .then(|| parse_direction(facing))
        .flatten()
        .and_then(|d| match d {
            Direction::North => Some(Direction::East),
            Direction::East => Some(Direction::South),
            Direction::South => Some(Direction::West),
            Direction::West => Some(Direction::North),
            _ => None,
        })
        .map(direction_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::tests::{stack, with_filter};
    use mod_api::testing::FakeHost;

    const HOPPER: [i32; 3] = [0, 64, 0];

    struct Stand {
        host: FakeHost,
        level: LevelRef,
    }

    fn stand() -> Stand {
        let mut host = FakeHost::new();
        for pos in [HOPPER, [0, 65, 0], [0, 63, 0]] {
            host.level.block_entity(pos).with_items(5);
        }
        let level = host.level.level();
        Stand { host, level }
    }

    impl Stand {
        fn put(&mut self, pos: [i32; 3], slot: usize, id: &str, count: u32) {
            let stack = stack(&mut self.host, id, count);
            self.host.level.block_entity(pos).items.as_mut().unwrap().slots[slot] = Some(stack);
        }
        fn count(&self, pos: [i32; 3], id: &str) -> u32 {
            self.host.level.block_entity_at(pos).unwrap().items.as_ref().unwrap().count(id)
        }
        fn own(&self) -> Slots {
            Slots {
                level: self.level,
                pos: HOPPER,
                side: None,
                open: true,
            }
        }
        fn filter(&mut self, id: Option<&str>) -> filter::Filter {
            let nbt = id.map_or_else(Compound::new, |id| {
                let stack = stack(&mut self.host, id, 1);
                with_filter(&self.host, &stack)
            });
            filter::read(&self.host, &nbt)
        }
        fn take(&mut self, id: Option<&str>) -> bool {
            let (own, filter, level) = (self.own(), self.filter(id), self.level);
            take_above(&mut self.host, level, HOPPER, &own, &filter)
        }
        fn put_out(&mut self, id: Option<&str>) -> bool {
            let (own, filter, level) = (self.own(), self.filter(id), self.level);
            put_out(&mut self.host, level, HOPPER, Direction::Down, &own, &filter)
        }
    }

    #[test]
    fn it_takes_only_what_its_filter_passes_a_stack_at_a_time() {
        let mut s = stand();
        s.put([0, 65, 0], 0, "minecraft:dirt", 10);
        s.put([0, 65, 0], 1, "minecraft:stone", 40);
        s.put([0, 65, 0], 2, "minecraft:stone", 40);
        assert!(s.take(Some("minecraft:stone")));
        assert_eq!(s.count(HOPPER, "minecraft:stone"), 64);
        assert_eq!(s.count(HOPPER, "minecraft:dirt"), 0);
        assert!(s.take(Some("minecraft:stone")));
        assert_eq!(s.count(HOPPER, "minecraft:stone"), 80);
        assert!(!s.take(Some("minecraft:stone")));
        assert_eq!(s.count([0, 65, 0], "minecraft:dirt"), 10);
        assert!(s.take(None));
        assert_eq!(s.count(HOPPER, "minecraft:dirt"), 10);
    }

    #[test]
    fn it_puts_out_only_what_its_filter_passes() {
        let mut s = stand();
        s.put(HOPPER, 0, "minecraft:dirt", 7);
        s.put(HOPPER, 1, "minecraft:stone", 9);
        assert!(s.put_out(Some("minecraft:stone")));
        assert_eq!(s.count([0, 63, 0], "minecraft:stone"), 9);
        assert_eq!(s.count([0, 63, 0], "minecraft:dirt"), 0);
        assert!(!s.put_out(Some("minecraft:stone")));
        assert!(s.put_out(None));
        assert_eq!(s.count([0, 63, 0], "minecraft:dirt"), 7);
    }

    #[test]
    fn a_full_target_takes_what_fits() {
        let mut s = stand();
        for slot in 0..5 {
            s.put([0, 63, 0], slot, "minecraft:stone", if slot == 4 { 60 } else { 64 });
        }
        s.put(HOPPER, 0, "minecraft:stone", 10);
        assert!(s.put_out(None));
        assert_eq!(s.count(HOPPER, "minecraft:stone"), 6);
        assert!(!s.put_out(None));
        assert_eq!(s.count(HOPPER, "minecraft:stone"), 6);
    }

    #[test]
    fn it_works_once_in_eight_ticks_and_neighbours_take_turns() {
        for pos in [[0, 64, 0], [-7, 3, -100], [i32::MAX, 0, 5]] {
            assert_eq!((0..80).filter(|now| due(*now, pos)).count(), 10);
        }
        assert_ne!(
            (0..8).position(|now| due(now, [0, 64, 0])),
            (0..8).position(|now| due(now, [1, 64, 0]))
        );
    }

    #[test]
    fn items_are_taken_from_the_rim_up() {
        let (min, max) = suck_box([2, 64, -3]);
        assert_eq!(min, [2.0, 64.6875, -3.0]);
        assert_eq!(max, [3.0, 66.0, -2.0]);
    }

    #[test]
    fn a_wrench_turns_it_by_its_top_and_bottom_only() {
        assert_eq!(turned_by_wrench(Direction::Up, "north"), Some("east"));
        assert_eq!(turned_by_wrench(Direction::Down, "west"), Some("north"));
        assert_eq!(turned_by_wrench(Direction::Up, "down"), None);
        assert_eq!(turned_by_wrench(Direction::North, "north"), None);
    }
}
