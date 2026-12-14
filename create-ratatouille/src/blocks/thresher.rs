//! Thresher (`ThresherBlock`, `ThresherBlockEntity`, `ThreshingRecipe`).
//!
//! A horizontal kinetic machine with one input and four output slots. Turning, it threshes the
//! input at a speed-scaled rate, drops its outputs in front of it, and takes dropped items
//! resting on top. Its rotation axis is across its facing, and it applies 4 SU per RPM.

use mod_api::*;
use std::sync::Arc;

use crate::be::{self, TickData};
use crate::create_kinetics;
use crate::recipes::{Kind, RecipeTables};

pub const ID: &str = "ratatouille:thresher";

/// The single input slot, and the first of the four outputs.
pub const INPUT: usize = 0;
pub const OUTPUTS: usize = 4;
pub const SLOTS: usize = 1 + OUTPUTS;
/// `ItemStackHandler`'s default slot limit.
pub const SLOT_LIMIT: u32 = 64;

/// The saved processing countdown (`ThresherBlockEntity#write`'s `Timer`).
pub const TIMER: &str = "Timer";

/// `getProcessingSpeed`: `clamp((int) |speed| / 16, 1, 512)`, the cast truncating.
pub fn processing_speed(speed: f32) -> i32 {
    ((speed.abs() / 16.0) as i32).clamp(1, 512)
}

/// The direction offset of a horizontal facing.
pub fn step(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => [0, 0, 0],
    }
}

/// `ItemHandlerHelper.insertItemStacked` over the output slots: first merge into matching
/// stacks, then fill empty slots, each up to the smaller of the slot limit and the item's
/// max stack size. Returns what did not fit.
pub fn insert_stacked(
    host: &dyn Host,
    slots: &mut [Option<ItemStack>],
    stack: &ItemStack,
) -> Option<ItemStack> {
    let limit = host
        .max_stack_size(stack.item())
        .unwrap_or(SLOT_LIMIT)
        .min(SLOT_LIMIT);
    let mut count = stack.count();
    for slot in slots.iter_mut() {
        if count == 0 {
            return None;
        }
        match slot {
            Some(existing) if existing.is_stackable_with(stack) => {
                let room = limit.saturating_sub(existing.count());
                let moved = room.min(count);
                if moved > 0 {
                    let _ = existing.grow(moved);
                    count -= moved;
                }
            }
            None => {
                let moved = count.min(limit);
                let mut placed = stack.clone();
                if placed.set_count(moved).is_err() {
                    continue;
                }
                *slot = Some(placed);
                count -= moved;
            }
            _ => {}
        }
    }
    if count == 0 {
        None
    } else {
        stack.clone().shrink(stack.count() - count)
    }
}

/// Puts `stack` into the input slot if it is empty or holds the same stack: the remainder.
pub fn insert_input(
    slot: &mut Option<ItemStack>,
    stack: &ItemStack,
    limit: u32,
) -> Option<ItemStack> {
    match slot {
        Some(existing) if existing.is_stackable_with(stack) => {
            let room = limit.saturating_sub(existing.count());
            let moved = room.min(stack.count());
            if moved > 0 {
                let _ = existing.grow(moved);
            }
            stack.clone().shrink(moved)
        }
        None => {
            let moved = stack.count().min(limit);
            let mut placed = stack.clone();
            if placed.set_count(moved).is_err() {
                return Some(stack.clone());
            }
            *slot = Some(placed);
            stack.clone().shrink(moved)
        }
        Some(_) => Some(stack.clone()),
    }
}

pub struct Thresher {
    pub recipes: Arc<RecipeTables>,
}

impl Thresher {
    fn facing(&self, host: &dyn Host, state: BlockState) -> String {
        state
            .property(&host.block_states(), "facing")
            .ok()
            .flatten()
            .unwrap_or("north")
            .to_owned()
    }

    /// `process()`: one input item is consumed and the matching recipe's rolled results go
    /// into the outputs. False when nothing was processed.
    fn process(&self, host: &mut dyn ServerHost, level: LevelRef, entity: &mut TickData) -> bool {
        let Some(input) = entity.items[INPUT].clone() else {
            return false;
        };
        let Some(recipe) = self.recipes.find_one(Kind::Threshing, &*host, &input) else {
            return false;
        };
        let rolls = level
            .with_random(host, |random| {
                let mut floats = Vec::new();
                for result in &recipe.results {
                    if result.chance < 1.0 {
                        floats.push(random.next_float());
                    }
                }
                floats
            })
            .unwrap_or_default();
        let mut floats = rolls.into_iter();
        let results =
            crate::recipes::roll_results(&recipe.results, || floats.next().unwrap_or(1.0));
        entity.items[INPUT] = input.shrink(1);
        for (id, count) in results {
            let Some(key) = Identifier::parse(&id)
                .ok()
                .and_then(|id| host.item_key(&id))
            else {
                continue;
            };
            let Some(stack) = ItemStack::new(key, count) else {
                continue;
            };
            let mut outputs: Vec<Option<ItemStack>> = entity.items[1..].iter().cloned().collect();
            // Upstream discards what the output inventory refuses (the return value of
            // insertItemStacked is not read).
            let _leftover = insert_stacked(&*host, &mut outputs, &stack);
            entity.items[1..].clone_from_slice(&outputs);
        }
        true
    }
}

/// The block in front of the eject side, as upstream's two checks read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Front {
    /// `getBlock() instanceof AirBlock`: air, cave air or void air.
    pub air: bool,
    /// Its collision shape is not empty (`getCollisionShape(...).isEmpty()`).
    pub collides: bool,
}

/// What the thresher does with an output in front of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontAction {
    /// Drop the items there (upstream's `else if (front instanceof AirBlock)`).
    Drop,
    /// Push them into the inventory there (upstream's `canOutput()` through a funnel, belt
    /// or inserter; this port stands a plain item capability in for it).
    Insert,
    /// Keep them (`canOutput()` false and the front is not air).
    Keep,
}

/// Upstream's front rules: air gets the drop, a non-colliding front can take an insert, and a
/// colliding one takes nothing.
pub fn front_action(front: Front) -> FrontAction {
    if front.air {
        FrontAction::Drop
    } else if !front.collides {
        FrontAction::Insert
    } else {
        FrontAction::Keep
    }
}

/// Read the front block's air and collision shape.
fn front_of(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: &str) -> Front {
    let step = step(facing);
    let front = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
    let air = level
        .block_state(host, front)
        .and_then(|state| state.block().id(host))
        .is_some_and(|name| {
            matches!(
                name,
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        });
    let mut collides = false;
    let _ = level.visit_block_collision(host, front, &mut |_box| {
        collides = true;
        std::ops::ControlFlow::Break(())
    });
    Front { air, collides }
}

/// Drops `stack` at the centre of the block in front, a sixteenth above its floor
/// (`ThresherBlockEntity#tick`'s `new ItemEntity`).
fn drop_in_front(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: &str,
    stack: ItemStack,
) -> Result<(), ()> {
    let step = step(facing);
    let front = [pos[0] + step[0], pos[1] + step[1], pos[2] + step[2]];
    let split = level
        .with_random(host, |random| random.next_int_bound(21) as u32 + 10)
        .unwrap_or(10);
    // Upstream drops the split part and then empties the slot, the remainder with it.
    let Some(dropped) = stack.split(split).taken else {
        return Ok(());
    };
    level
        .spawn_item_with_motion(
            host,
            front[0] as f64 + 0.5,
            front[1] as f64 + 1.0 / 16.0,
            front[2] as f64 + 0.5,
            dropped,
            [0.0; 3],
            0,
        )
        .map(|_| ())
        .map_err(|_| ())
}

#[crate::engine::part]
impl BlockPart for Thresher {
    /// `HorizontalKineticBlock#getStateForPlacement` with no shaft beside: the block faces
    /// the player.
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let facing = match event.context.source {
            PlacementSource::Player { yaw, .. } => {
                crate::blocks::opposite(crate::blocks::look_direction(yaw))
            }
            PlacementSource::Directional { direction } => match direction {
                Direction::North => "north",
                Direction::South => "south",
                Direction::East => "east",
                Direction::West => "west",
                _ => "north",
            },
            _ => "north",
        };
        level
            .state_with_property(event.state, "facing", facing)
            .map(Some)
    }
}

#[crate::engine::part]
impl BlockEntityPart for Thresher {
    /// `ThresherBlockEntity#tick`: count the timer down at the speed-scaled rate and
    /// process when it runs out, ejecting outputs first. Items dropped on top enter the
    /// input even while it is stopped, as upstream's fall callback is independent of speed.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(mut entity) = TickData::read_tick(event, SLOTS) else {
            return;
        };
        let mut sync = false;
        {
            let host = event.subject.host();
            let Some(level) = host.level(host.dimension()) else {
                return;
            };
            self.take_dropped_items(host, level, &mut entity);
            let speed = create_kinetics::speed(host, level, entity.pos).unwrap_or(0.0);
            if speed != 0.0 {
                let facing = self.facing(&*host, entity.state);
                sync |= eject(host, level, &mut entity, &facing);
                if entity.items[1..]
                    .iter()
                    .flatten()
                    .any(|stack| stack.count() >= SLOT_LIMIT)
                {
                    // A full output slot stops the timer, as the Java loop returns.
                } else {
                    let mut timer = be::int(&entity.nbt, TIMER);
                    if timer > 0 {
                        timer -= processing_speed(speed);
                        entity.nbt.insert(TIMER.into(), Tag::Int(timer));
                        if timer <= 0 {
                            sync |= self.process(host, level, &mut entity);
                        }
                    } else if let Some(input) = entity.items[INPUT].clone() {
                        timer = self
                            .recipes
                            .find_one(Kind::Threshing, &*host, &input)
                            .map(|recipe| recipe.processing_time)
                            .unwrap_or(100);
                        entity.nbt.insert(TIMER.into(), Tag::Int(timer));
                    }
                }
            }
        }
        let handle = TickData::write_tick(event, &entity);
        if sync && let Some(handle) = handle {
            let _ = handle.sync(event.subject.host());
        }
    }
}

impl Thresher {
    /// `ThresherBlock#updateEntityAfterFallOn`: a dropped item resting on the thresher goes
    /// into the input slot, its remainder left on the ground. Only items a recipe reads enter,
    /// as the capability's `isItemValid` refuses the rest.
    fn take_dropped_items(
        &self,
        host: &mut dyn ServerHost,
        level: LevelRef,
        entity: &mut TickData,
    ) {
        let pos = entity.pos;
        let mut taken: Vec<(ItemEntityRef, ItemStack)> = Vec::new();
        {
            let read: &dyn Host = &*host;
            let min = [pos[0] as f64, pos[1] as f64, pos[2] as f64];
            let max = [
                pos[0] as f64 + 1.0,
                pos[1] as f64 + 1.0,
                pos[2] as f64 + 1.0,
            ];
            let mut visit = |wanted: EntityRef| -> std::ops::ControlFlow<()> {
                if wanted.block_position(read) != Some(pos) {
                    return std::ops::ControlFlow::Continue(());
                }
                let Some(item) = read.item_entity(wanted) else {
                    return std::ops::ControlFlow::Continue(());
                };
                let Some(Some(stack)) = item.with_stack(read, |view| view.project()) else {
                    return std::ops::ControlFlow::Continue(());
                };
                if self.recipes.accepts_one(Kind::Threshing, read, &stack) {
                    taken.push((item, stack));
                }
                std::ops::ControlFlow::Continue(())
            };
            let _ = level.visit_entities_in(read, min, max, &mut visit);
        }
        for (item, stack) in taken {
            let limit = host
                .max_stack_size(stack.item())
                .unwrap_or(SLOT_LIMIT)
                .min(SLOT_LIMIT);
            let remainder = insert_input(&mut entity.items[INPUT], &stack, limit);
            match remainder {
                None => {
                    let _ = item.entity().discard(host);
                }
                Some(rest) => {
                    let _ = item.set_stack(host, Some(rest));
                }
            }
        }
    }
}

/// Ejects the output slots: drops them into an air front, inserts into a non-colliding one,
/// keeps them against a solid one. True when an output changed.
fn eject(host: &mut dyn ServerHost, level: LevelRef, entity: &mut TickData, facing: &str) -> bool {
    if entity.items[1..].iter().all(Option::is_none) {
        return false;
    }
    let front = front_of(&*host, level, entity.pos, facing);
    let action = front_action(front);
    if action == FrontAction::Keep {
        return false;
    }
    let target = [
        entity.pos[0] + step(facing)[0],
        entity.pos[1] + step(facing)[1] - 1,
        entity.pos[2] + step(facing)[2],
    ];
    let face = Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == step(facing))
        .map(|direction| direction.opposite());
    let capability = (action == FrontAction::Insert)
        .then(|| level.capability(host, &ITEMS, target, face))
        .flatten();
    let mut changed = false;
    for slot in 1..SLOTS {
        let Some(stack) = entity.items[slot].clone() else {
            continue;
        };
        match (&capability, action) {
            (Some(capability), FrontAction::Insert) => {
                // All or nothing: the insert is aborted unless every item fits.
                let moved = host
                    .transaction(|host, tx| {
                        let resource = ItemResource::of(&stack);
                        match capability.insert(host, tx, &resource, stack.count()) {
                            Ok(moved) if moved == stack.count() => Ok(moved),
                            _ => Err(()),
                        }
                    })
                    .unwrap_or(0);
                if moved == stack.count() {
                    entity.items[slot] = None;
                    changed = true;
                }
            }
            (_, FrontAction::Drop) | (None, FrontAction::Insert) => {
                let _ = drop_in_front(host, level, entity.pos, facing, stack);
                entity.items[slot] = None;
                changed = true;
            }
            _ => {}
        }
    }
    changed
}

/// Registers the thresher's container, block entity part and kinetic part.
pub fn register(registrar: &mut dyn Registrar, recipes: &Arc<RecipeTables>) {
    let block = registrar.block_key(ID);
    let container = ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| (0..SLOTS).collect()),
        inputs: vec![INPUT],
        outputs: (1..SLOTS).collect(),
        insert_rules: vec![ModContainerInsertRule::Any; SLOTS],
        ..Default::default()
    };
    registrar.block_container(&block, container);
    let kind = registrar.block_entity_type(ID).blocks(&[ID]).build();
    if let Err(e) = registrar.block_entity_part(
        &kind,
        Thresher {
            recipes: recipes.clone(),
        },
    ) {
        log::error!("{ID}: the block entity part was refused: {e:?}");
    }
    if let Err(e) = create_kinetics::register_thresher(registrar, &kind) {
        log::error!("{ID}: the kinetic part was refused: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    /// The item table is process-wide and resolves once, so every test asks for the same set.
    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids: Vec<Identifier> = ["minecraft:dirt", "minecraft:stone"]
            .iter()
            .map(|id| Identifier::parse(id).unwrap())
            .collect();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    #[test]
    fn processing_speed_truncates_and_clamps() {
        assert_eq!(processing_speed(0.0), 1);
        assert_eq!(processing_speed(15.9), 1);
        assert_eq!(processing_speed(16.0), 1);
        assert_eq!(processing_speed(160.0), 10);
        assert_eq!(processing_speed(-160.0), 10);
        assert_eq!(processing_speed(100_000.0), 512);
    }

    #[test]
    fn the_front_rules_match_upstream() {
        assert_eq!(
            front_action(Front {
                air: true,
                collides: false
            }),
            FrontAction::Drop
        );
        assert_eq!(
            front_action(Front {
                air: false,
                collides: false
            }),
            FrontAction::Insert
        );
        assert_eq!(
            front_action(Front {
                air: false,
                collides: true
            }),
            FrontAction::Keep
        );
    }

    #[test]
    fn eject_steps_follow_the_facing() {
        assert_eq!(step("north"), [0, 0, -1]);
        assert_eq!(step("south"), [0, 0, 1]);
        assert_eq!(step("west"), [-1, 0, 0]);
        assert_eq!(step("east"), [1, 0, 0]);
        assert_eq!(step("up"), [0, 0, 0]);
    }

    #[test]
    fn insert_stacked_merges_then_fills() {
        let host = host();
        let a = stack(&host, "minecraft:dirt", 1);
        let mut slots = vec![None, None];
        let leftover = insert_stacked(&host, &mut slots, &a);
        assert_eq!(leftover, None);
        assert_eq!(slots[0].as_ref().unwrap().count(), 1);
        assert!(slots[1].is_none());

        let b = stack(&host, "minecraft:dirt", 70);
        let leftover = insert_stacked(&host, &mut slots, &b);
        assert_eq!(slots[0].as_ref().unwrap().count(), 64);
        assert_eq!(slots[1].as_ref().unwrap().count(), 7);
        assert_eq!(leftover, None);

        let c = stack(&host, "minecraft:stone", 10);
        let mut full = vec![
            Some(stack(&host, "minecraft:dirt", 64)),
            Some(stack(&host, "minecraft:dirt", 64)),
        ];
        let leftover = insert_stacked(&host, &mut full, &c);
        assert_eq!(leftover.unwrap().count(), 10);
    }

    #[test]
    fn insert_input_respects_the_limit_and_the_same_stack() {
        let host = host();
        let mut slot = None;
        let dirt = stack(&host, "minecraft:dirt", 40);
        assert_eq!(insert_input(&mut slot, &dirt, 64), None);
        assert_eq!(slot.as_ref().unwrap().count(), 40);
        assert_eq!(insert_input(&mut slot, &dirt, 64).unwrap().count(), 16);
        let stone = stack(&host, "minecraft:stone", 1);
        assert_eq!(insert_input(&mut slot, &stone, 64).unwrap().count(), 1);
    }

    #[test]
    fn a_full_slot_passes_the_stack_to_the_next() {
        let host = host();
        let mut slots = vec![Some(stack(&host, "minecraft:dirt", 64)), None];
        let more = stack(&host, "minecraft:dirt", 5);
        assert_eq!(insert_stacked(&host, &mut slots, &more), None);
        assert_eq!(slots[0].as_ref().unwrap().count(), 64);
        assert_eq!(slots[1].as_ref().unwrap().count(), 5);
    }
}
