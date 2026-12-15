//! Baskets (J/common/block/BasketBlock.java, J/common/block/entity/BasketBlockEntity.java,
//! J/common/block/entity/Basket.java; PORT_PLAN M7-04).
//!
//! A 27-slot container shown in the vanilla 9×3 chest menu, open to automation on every face
//! (BasketInvWrapper over the whole container). Every tick off cooldown, an enabled basket that is
//! not full pulls the item entities in the box in front of its opening, one whole entity per
//! transfer, then waits 8 ticks; it never pushes (Q15). A redstone signal clears `enabled`.
use crate::blocks::cooking_pot::comparator;
use crate::blocks::cutting_board::state_value;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub const WOODEN: &str = "farmersdelight:wooden_basket";
pub const BAMBOO: &str = "farmersdelight:bamboo_basket";
pub const SLOTS: usize = 27;
pub const MENU: &str = "minecraft:generic_9x3";
const COOLDOWN: &str = "TransferCooldown";
/// `tryTransfer`: the cooldown after a successful collection.
const TRANSFER_COOLDOWN: i32 = 8;

// ---------------------------------------------------------------- pure rules

/// `Direction.orderedByNearest(entity)[0]` for a view of `yaw`/`pitch` degrees (Minecraft angles:
/// yaw 0 looks south, pitch 90 looks down).
pub fn nearest_looking(yaw: f32, pitch: f32) -> &'static str {
    let f = (pitch as f64).to_radians();
    let g = -(yaw as f64).to_radians();
    let (h, i, j, k) = (f.sin(), f.cos(), g.sin(), g.cos());
    let east = j > 0.0;
    let up = h < 0.0;
    let south = k > 0.0;
    let l = if east { j } else { -j };
    let m = if up { -h } else { h };
    let n = if south { k } else { -k };
    let o = l * i;
    let p = n * i;
    let horizontal_x = if east { "east" } else { "west" };
    let vertical = if up { "up" } else { "down" };
    let horizontal_z = if south { "south" } else { "north" };
    if l > n {
        if m > o { vertical } else { horizontal_x }
    } else if m > p {
        vertical
    } else {
        horizontal_z
    }
}

pub fn opposite(direction: &str) -> &'static str {
    match direction {
        "up" => "down",
        "down" => "up",
        "north" => "south",
        "south" => "north",
        "west" => "east",
        _ => "west",
    }
}

/// `Basket.COLLECTION_AREA_SHAPES` for a facing, in blocks relative to the basket's corner.
pub fn collection_area(facing: &str) -> ([f64; 3], [f64; 3]) {
    match facing {
        "down" => ([0.0, -1.0, 0.0], [1.0, 1.0, 1.0]),
        "north" => ([0.0, 0.0, -1.0], [1.0, 1.0, 1.0]),
        "south" => ([0.0, 0.0, 0.0], [1.0, 1.0, 2.0]),
        "west" => ([-1.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
        "east" => ([0.0, 0.0, 0.0], [2.0, 1.0, 1.0]),
        _ => ([0.0, 0.0, 0.0], [1.0, 2.0, 1.0]),
    }
}

/// One slot as `Basket#insert(slot, stack)` sees it: (count, max stack, merges with the stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Empty,
    Holds { count: u32, max: u32, same: bool },
}

/// `Basket#insert(stack)`: how many of a `count`-stack (max stack `max`) go into each slot, in
/// slot order. An empty slot takes the whole rest; a slot with the same item and components
/// takes up to the stack's max stack size.
pub fn insert_plan(slots: &[Slot], mut count: u32, max: u32) -> Vec<(usize, u32)> {
    let mut plan = Vec::new();
    for (i, slot) in slots.iter().enumerate() {
        if count == 0 {
            break;
        }
        let take = match *slot {
            Slot::Empty => count,
            Slot::Holds {
                count: have,
                max: slot_max,
                same: true,
            } if have <= slot_max => count.min(max.saturating_sub(have)),
            _ => 0,
        };
        if take > 0 {
            plan.push((i, take));
            count -= take;
        }
    }
    plan
}

/// `BasketBlockEntity#isFull`: every slot holds a full stack.
pub fn is_full(slots: &[Slot]) -> bool {
    slots
        .iter()
        .all(|s| matches!(*s, Slot::Holds { count, max, .. } if count == max))
}

/// `pushItemsTick` up to the transfer: the cooldown after the decrement, and whether to try.
pub fn tick_cooldown(saved: i32) -> (i32, bool) {
    let cooldown = saved - 1;
    if cooldown > 0 {
        (cooldown, false)
    } else {
        (0, true)
    }
}

fn int(nbt: &Compound, key: &str) -> Option<i32> {
    match nbt.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    }
}

// ---------------------------------------------------------------- the Parts

/// The comparator signal of each basket, as its last tick computed it.
pub type Signals = Arc<Mutex<HashMap<[i32; 3], i32>>>;

pub struct Basket {
    pub signals: Signals,
    pub names: Names,
}

/// The custom name of each basket or cabinet being removed, for its drop, and the item of each
/// of those blocks (resolved at registration).
pub type Names = Arc<Mutex<NameTable>>;

#[derive(Default)]
pub struct NameTable {
    pending: HashMap<[i32; 3], Tag>,
    items: HashMap<&'static str, ItemKey>,
}

/// Records the items of `blocks` (block items of the same id) for `name_drops`.
pub fn name_items(registrar: &mut dyn Registrar, names: &Names, blocks: &[&'static str]) {
    let mut table = names.lock().unwrap_or_else(|e| e.into_inner());
    for &block in blocks {
        let key = registrar.item_key(block);
        table.items.insert(block, key);
    }
}

/// `RandomizableContainerBlockEntity` keeps the placed item's `minecraft:custom_name`; the engine
/// saves it under `components`.
pub fn remember_name(names: &Names, pos: [i32; 3], nbt: &Compound) {
    let name = match nbt.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.get(&"minecraft:custom_name".into()).cloned(),
        _ => None,
    };
    let mut names = names.lock().unwrap_or_else(|e| e.into_inner());
    match name {
        Some(name) => names.pending.insert(pos, name),
        None => names.pending.remove(&pos),
    };
}

/// The block loot tables' `copy_components` of `minecraft:custom_name` from the block entity, on
/// every break that drops (a player's, an explosion's, `/setblock destroy`), for the baskets and
/// cabinets. The engine lends the removed block entity's saved payload here, so a level-side
/// break reads the name directly; a resident one falls back to the name remembered at removal.
pub fn name_drops(names: &Names, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) {
    let state = level.state_string(event.state).unwrap_or_default();
    let block = state.split('[').next().unwrap_or(&state);
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let saved_name = event.block_entity_data.and_then(|nbt| match nbt.get(&"components".into()) {
        Some(Tag::Compound(c)) => c.get(&"minecraft:custom_name".into()).cloned(),
        _ => None,
    });
    let (item, name) = {
        let mut table = names.lock().unwrap_or_else(|e| e.into_inner());
        let Some(&item) = table.items.get(block) else {
            return;
        };
        let Some(name) = saved_name.or_else(|| table.pending.remove(&pos)) else {
            return;
        };
        (item, name)
    };
    for index in 0..event.drops.len() {
        let Some(mut drop) = event.drops.get_mut(index) else {
            continue;
        };
        let Some(mut stack) = drop
            .stack()
            .and_then(|view| (view.item() == item).then(|| view.project()).flatten())
        else {
            continue;
        };
        let mut patch = crate::items::skillet::patch_of(&stack);
        patch.insert("minecraft:custom_name".into(), name.clone());
        let _ = stack.set_components(patch);
        let _ = drop.set_stack(stack);
    }
}

fn lock(signals: &Signals) -> std::sync::MutexGuard<'_, HashMap<[i32; 3], i32>> {
    signals.lock().unwrap_or_else(|e| e.into_inner())
}

/// The comparator signal last computed for the container at `pos`.
pub fn signal(signals: &Signals, pos: [i32; 3]) -> i32 {
    lock(signals).get(&pos).copied().unwrap_or(0)
}

pub fn forget_signal(signals: &Signals, pos: [i32; 3]) {
    lock(signals).remove(&pos);
}

/// `AbstractContainerMenu.getRedstoneSignalFromContainer` over `items`, kept per position; a
/// change updates the comparators (`setChanged` → `updateNeighbourForOutputSignal`).
pub fn update_signal(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    items: &[Option<ItemStack>],
    signals: &Signals,
) {
    let counts: Vec<_> = items
        .iter()
        .map(|s| {
            s.as_ref()
                .map(|s| (s.count(), host.max_stack_size(s.item()).unwrap_or(64)))
        })
        .collect();
    let signal = comparator(&counts);
    if lock(signals).insert(pos, signal) != Some(signal)
        && let Some(state) = level.block_state(&*host, pos)
    {
        let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::OutputSignal);
    }
}

#[crate::engine::part]
impl BlockPart for Basket {
    /// `getStateForPlacement`: opening toward the placer (opposite the nearest looking
    /// direction), waterlogged in water.
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let facing = match event.context.source {
            PlacementSource::Player { yaw, pitch, .. } => opposite(nearest_looking(yaw, pitch)),
            // A directional placer acts along `direction`; baskets are never dispensed, so this
            // path only serves command/structure placement.
            PlacementSource::Directional { direction } => opposite(&format!("{direction:?}").to_lowercase()),
            _ => "up",
        };
        let water = crate::blocks::rope::is_water(level, event.fluid);
        let state = level.state_with_property(event.state, "facing", facing)?;
        Some(level.state_with_property(state, "waterlogged", if water { "true" } else { "false" }))
    }

    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let name = level.state_string(event.state).unwrap_or_default();
        if state_value(&name, "waterlogged") == Some("true") {
            level.schedule_fluid_tick(
                [event.pos.x, event.pos.y, event.pos.z],
                "minecraft:water",
                5,
            );
        }
        None
    }

    /// Water stays where a waterlogged basket is removed (E-13, as the cutting board).
    fn remove_block(
        &self,
        level: &dyn LevelHost,
        event: &mut RemoveBlockEvent,
    ) -> Option<BlockState> {
        let name = level.state_string(event.state)?;
        (state_value(&name, "waterlogged") == Some("true"))
            .then(|| level.block_state_id("minecraft:water"))
            .flatten()
    }

    /// `useWithoutItem`: open the menu (CONSUME on the server).
    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        if let Some(player) = host.players().acting_player()
            && let Some(level) = host.level(click.dimension.key().id())
            && let Some(be) = host.block_entity(level, click.pos)
        {
            let _ = player.open_menu(host, be);
        }
        Some(InteractionResult::Consume)
    }

    fn has_analog_output(&self, _: &dyn LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, _: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.output = signal(&self.signals, pos);
    }

    fn is_pathfindable(&self, _: &dyn Host, event: &mut IsPathfindableEvent) {
        event.pathfindable = false;
    }

    /// FD registers no fire odds for baskets (the oak-planks template's are dropped).
    fn fire_odds(&self, _: LevelSide<'_>, _: &mut FireOddsEvent) -> Option<(i32, i32)> {
        Some((0, 0))
    }
}

#[crate::engine::part]
impl BlockEntityPart for Basket {
    /// `BasketBlockEntity#pushItemsTick` and `tryTransfer`.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, state)) = event
            .subject
            .with_view(|view| (view.position(), view.state()))
        else {
            return;
        };
        let saved = event
            .subject
            .with_view(|view| int(view.nbt(), COOLDOWN).unwrap_or(-1))
            .unwrap_or(-1);
        let (mut cooldown, try_now) = tick_cooldown(saved);
        let (enabled, name) = {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else {
                return;
            };
            let name = host.block_state_string(state).unwrap_or_default();
            // BasketBlock#neighborChanged: `enabled` is "no neighbour signal", written with flag 4
            // (no client update, as FD; no model reads it). The tick reads the signal before its
            // transfer, as the block update would have landed first.
            let enabled = !level.has_neighbor_signal(&*host, pos);
            if state_value(&name, "enabled").is_some_and(|v| (v == "true") != enabled) {
                let _ = level.set_block_property(
                    host,
                    pos,
                    "enabled",
                    if enabled { "true" } else { "false" },
                    BlockUpdateFlags::INVISIBLE,
                );
            }
            (enabled, name)
        };
        if try_now && enabled {
            let items = event.subject.with_view(read_items).unwrap_or_default();
            let full = {
                let host = event.subject.host();
                is_full(&self.slots_of(&*host, &items, None))
            };
            if !full && self.collect(event, pos, &name) {
                cooldown = TRANSFER_COOLDOWN;
            }
        }
        let unchanged = event
            .subject
            .with_view(|view| int(view.nbt(), COOLDOWN))
            .flatten()
            == Some(cooldown);
        if !unchanged {
            event.subject.with_view(|mut view| {
                view.set_nbt(COOLDOWN.into(), Some(Tag::Int(cooldown)));
            });
        }
        let items = event.subject.with_view(read_items).unwrap_or_default();
        let host = event.subject.host();
        if let Some(level) = host.level(host.dimension()) {
            update_signal(host, level, pos, &items, &self.signals);
        }
    }

    fn pre_remove_side_effects(
        &self,
        _: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        forget_signal(&self.signals, pos);
        remember_name(&self.names, pos, event.entity.nbt());
    }
}

/// The basket's slots as owned stacks, read under one view.
fn read_items(view: BlockEntityView<'_>) -> Vec<Option<ItemStack>> {
    (0..SLOTS as u32)
        .map(|i| view.item_slot(i).and_then(|s| s.to_owned()))
        .collect()
}


impl Basket {
    fn slots_of(
        &self,
        host: &dyn Host,
        items: &[Option<ItemStack>],
        incoming: Option<&ItemStack>,
    ) -> Vec<Slot> {
        items
            .iter()
            .map(|s| match s {
                None => Slot::Empty,
                Some(s) => Slot::Holds {
                    count: s.count(),
                    max: host.max_stack_size(s.item()).unwrap_or(64),
                    same: incoming.is_some_and(|i| i.is_stackable_with(s)),
                },
            })
            .collect()
    }

    /// `Basket#collectItems`: true once one item entity went in whole.
    fn collect(
        &self,
        event: &mut BlockEntityTickEvent<'_>,
        pos: [i32; 3],
        state_name: &str,
    ) -> bool {
        let facing = state_value(state_name, "facing").unwrap_or("up");
        let (min, max) = collection_area(facing);
        let at = |v: [f64; 3]| {
            [
                pos[0] as f64 + v[0],
                pos[1] as f64 + v[1],
                pos[2] as f64 + v[2],
            ]
        };
        // One host loan: the entity hits and their stacks.
        let mut found = Vec::new();
        {
            let host = event.subject.host();
            let host_read: &dyn Host = &*host;
            let Some(level) = host_read.level(host_read.dimension()) else {
                return false;
            };
            let mut visit = |entity: EntityRef| -> std::ops::ControlFlow<()> {
                let Some(item) = host_read.item_entity(entity) else {
                    return std::ops::ControlFlow::Continue(());
                };
                let Some(stack) = item.with_stack(host_read, |v| v.project()).flatten() else {
                    return std::ops::ControlFlow::Continue(());
                };
                found.push((entity, item, stack));
                std::ops::ControlFlow::Continue(())
            };
            if level
                .visit_entities_in(host_read, at(min), at(max), &mut visit)
                .is_err()
            {
                return false;
            }
        }
        for (entity, item, stack) in found {
            // The slots under a view, the plan under a host loan.
            let items = event.subject.with_view(read_items).unwrap_or_default();
            let plan = {
                let host = event.subject.host();
                let max = host.max_stack_size(stack.item()).unwrap_or(64);
                let slots = self.slots_of(&*host, &items, Some(&stack));
                insert_plan(&slots, stack.count(), max)
            };
            let moved: u32 = plan.iter().map(|(_, n)| n).sum();
            if moved == 0 {
                continue;
            }
            // The merged slots under one view.
            event.subject.with_view(|mut view| {
                for (slot, n) in &plan {
                    let new = match view.item_slot(*slot as u32).and_then(|s| s.to_owned()) {
                        None => {
                            let mut part = stack.clone();
                            part.set_count(*n).ok().map(|_| part)
                        }
                        Some(have) => {
                            let mut have = have;
                            have.set_count(have.count() + n).ok().map(|_| have)
                        }
                    };
                    if let Some(new) = new {
                        let _ = view.set_item_slot(*slot as u32, Some(new));
                    }
                }
            });
            // The remainder under another host loan.
            let host = event.subject.host();
            if moved == stack.count() {
                let _ = entity.discard(host);
                return true;
            }
            if let Some(rest) = stack.shrink(moved) {
                let _ = item.set_stack(host, Some(rest));
            }
        }
        false
    }
}

/// The client's prediction of a basket click (E-28): `useWithoutItem` answers SUCCESS there for the
/// main hand (so a held block is not placed against the basket); the off hand passes.
pub fn predict(host: HostSide<'_>, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
    let HostSide::Client(host) = host else {
        return Flow::Continue;
    };
    if event.phase != UsePhase::Block {
        return Flow::Continue;
    }
    let host: &dyn ClientHost = &*host;
    let Some(level) = host.level(host.dimension()) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(host, event.click.pos) else {
        return Flow::Continue;
    };
    let name = host.block_state_string(state).unwrap_or_default();
    let id = name.split('[').next().unwrap_or(&name);
    if id != WOODEN && id != BAMBOO {
        return Flow::Continue;
    }
    *event.cancellation_result = if event.click.hand == Hand::Main {
        InteractionResult::Success
    } else {
        InteractionResult::Pass
    };
    Flow::Cancel
}

pub fn register(registrar: &mut dyn Registrar, signals: &Signals, names: &Names) {
    name_items(registrar, names, &[WOODEN, BAMBOO]);
    let ty = registrar
        .block_entity_type(WOODEN)
        .blocks(&[WOODEN, BAMBOO])
        .build();
    registrar
        .block_entity_part(
            &ty,
            Basket {
                signals: signals.clone(),
                names: names.clone(),
            },
        )
        .expect("basket block entity type");
}

pub fn container() -> ModContainer {
    ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| (0..SLOTS).collect()),
        inputs: (0..SLOTS).collect(),
        outputs: (0..SLOTS).collect(),
        menu: Some(MENU.into()),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_faces_the_placer() {
        // Looking straight down places the basket open upward; looking north, open south.
        assert_eq!(opposite(nearest_looking(0.0, 90.0)), "up");
        assert_eq!(opposite(nearest_looking(180.0, 10.0)), "south");
        assert_eq!(opposite(nearest_looking(90.0, 0.0)), "east"); // looking west
        assert_eq!(opposite(nearest_looking(0.0, -60.0)), "down");
    }

    #[test]
    fn insert_fills_slot_order_and_merges_up_to_max() {
        let same = |count| Slot::Holds {
            count,
            max: 64,
            same: true,
        };
        let other = Slot::Holds {
            count: 3,
            max: 64,
            same: false,
        };
        // A partial stack of the same item first, then the first empty slot takes the rest.
        let slots = [other, same(60), Slot::Empty, Slot::Empty];
        assert_eq!(insert_plan(&slots, 10, 64), vec![(1, 4), (2, 6)]);
        // An empty slot before a matching one takes everything.
        assert_eq!(insert_plan(&[Slot::Empty, same(1)], 5, 64), vec![(0, 5)]);
        assert!(insert_plan(&[other], 5, 64).is_empty());
    }

    #[test]
    fn cooldown_and_full() {
        assert_eq!(tick_cooldown(-1), (0, true));
        assert_eq!(tick_cooldown(8), (7, false));
        assert_eq!(tick_cooldown(1), (0, true));
        let full = Slot::Holds {
            count: 16,
            max: 16,
            same: false,
        };
        assert!(is_full(&[full, full]));
        assert!(!is_full(&[full, Slot::Empty]));
    }
}
