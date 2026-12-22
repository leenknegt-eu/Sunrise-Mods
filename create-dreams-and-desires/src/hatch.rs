//! The fluid hatch (`FluidHatchBlock`): it hangs on a tank and empties the fluid containers a
//! player uses on it into that tank, one of the held stack at a time, or one of every stack
//! outside the hotbar when sneaking. Its filter says which fluids. It holds nothing itself.

use crate::create_kinetics::parse_direction;
use crate::filter;
use mod_api::{
    BlockEntityOnLoadEvent, BlockEntityPart, BlockEntitySideScope, BlockEntitySubmitEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, ClientHost, Compound,
    Direction, FLUIDS, Flow, FluidKey, HostBlockStates, HostSide, HostTransaction, ITEM_FLUIDS,
    InteractionResult, ItemPlace, LevelRandomHost, LevelRef, LevelSide, LevelWriteHost,
    PlacementSource, PlayerRef, PreRemoveSideEffectsEvent, Registrar, ServerHost, SoundSource,
    StateForPlacementEvent, Text, TickBlockEvent, TickPriority, UseItemOnEvent,
    UseWithoutItemEvent,
};
use std::ops::Range;
use std::sync::OnceLock;

pub const FLUID_HATCH: &str = "dndesires:fluid_hatch";
/// Ticks the lid stays open.
const OPEN: i32 = 10;

static WATER: OnceLock<FluidKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    let kind = r
        .block_entity_type("fluid_hatch")
        .blocks(&[FLUID_HATCH])
        .build();
    let _ = r.block_entity_part(&kind, FluidHatch);
}

/// `getStateForPlacement` of the hatch and the fluid gauge: hung on the side clicked, never on a
/// top or bottom. The outer None leaves the state to the game.
pub fn hang(level: LevelSide, event: &StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
    if !matches!(event.context.source, PlacementSource::Player { .. }) {
        return None;
    }
    let Some(facing) = hung_on(event.context.face) else {
        return Some(None);
    };
    let placed = level.state_with_property(event.state, "facing", facing)?;
    let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
    let logged = level.state_with_property(placed, "waterlogged", &water.to_string());
    Some(Some(logged.unwrap_or(placed)))
}

/// The `facing` of a hatch or gauge put on side `face` of a block: towards that block.
pub fn hung_on(face: Direction) -> Option<&'static str> {
    match face {
        Direction::Up | Direction::Down => None,
        side => Some(crate::create_kinetics::direction_name(
            crate::create_kinetics::opposite(side),
        )),
    }
}

/// The main inventory's slots a use goes through: the selected one, or, sneaking, every one
/// outside the hotbar.
fn used_slots(sneaking: bool, selected: usize) -> Range<usize> {
    if sneaking { 9..36 } else { selected..selected + 1 }
}

struct FluidHatch;

#[mod_api::sunrise_part]
impl BlockPart for FluidHatch {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        hang(level, event)
    }

    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        used(host, click.dimension.key().id(), click.pos, click.player)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        used(host, click.dimension.key().id(), click.pos, click.player)
    }

    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        level.set_block_property(
            [event.pos.x, event.pos.y, event.pos.z],
            "open",
            "false",
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        Flow::Continue
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for FluidHatch {
    /// The filter is compiled on load, so that a hatch broken before anyone used it still gives
    /// its filter item back.
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        let BlockEntitySideScope::Server(subject) = &mut event.subject else {
            return;
        };
        let Some(nbt) = subject.with_view(|view| view.nbt().clone()) else {
            return;
        };
        let _ = filter::read(&*subject.host(), &nbt);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let filter = filter::tag_of(filter::saved(event.entity.nbt()).cloned());
        Some(Compound::from([(filter::FILTER.into(), filter)]))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let facing = crate::create_kinetics::state_facing(host, event.state);
        let slot = filter::hatch_slot(facing.unwrap_or(Direction::North));
        filter::draw(host, event, &[slot]);
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        filter::drop_filter(event);
    }
}

/// `FluidHatchBlock.useItemOn`, past its filter slot.
fn used(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    player: u128,
) -> Option<InteractionResult> {
    let level = host.level(dimension)?;
    let player_id = player;
    let player = host.player(player)?;
    if player.is_fake(&*host) == Some(true) {
        return Some(InteractionResult::Success);
    }
    let state = level.block_state(&*host, pos)?;
    let facing = {
        let facts = host.block_states();
        state.property(&facts, "facing").ok().flatten().and_then(parse_direction)?
    };
    let by = facing.normal();
    let target = [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]];
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
    let nbt = host.block_entity(level, pos)?.data(&*host)?;
    let filter = filter::read(&*host, &nbt);
    let slots = used_slots(sneaking, player.selected_slot(&*host).unwrap_or(0));
    let Some(any) = empty_into(host, level, target, player, player_id, slots, &filter) else {
        // No tank there.
        return Some(InteractionResult::Fail);
    };
    if !any {
        return Some(InteractionResult::Success);
    }
    // `DesiresSoundEvents.FLUID_HATCH`.
    for (sound, volume, pitch) in [
        ("minecraft:block.copper_door.open", 0.25, 0.7),
        ("minecraft:block.copper.place", 0.75, 1.15),
    ] {
        let middle = pos.map(|v| f64::from(v) + 0.5);
        level.play_sound(host, sound, middle, SoundSource::Blocks, volume, pitch, None);
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let _ = level.set_block_property(host, pos, "open", "true", flags);
    let _ = level.schedule_block_tick(host, pos, state.block(), OPEN, TickPriority::Normal);
    let line = if sneaking {
        "create.item_hatch.deposit_inventory"
    } else {
        "create.item_hatch.deposit_item"
    };
    let _ = player.action_bar(host, Text::translate(line, vec![]));
    Some(InteractionResult::Success)
}

/// Empties one container of each of the player's `slots` into the tank at `target`, where its
/// fluid passes the filter and fits whole. In creative, and into a creative tank, the container
/// stays full. None without a tank; whether anything went in.
fn empty_into(
    host: &mut dyn ServerHost,
    level: LevelRef,
    target: [i32; 3],
    player: PlayerRef,
    player_id: u128,
    slots: Range<usize>,
    filter: &filter::Filter,
) -> Option<bool> {
    let tank = level.capability(host, &FLUIDS, target, None)?;
    let keeps = player.is_creative(&*host) == Some(true)
        || level
            .block_state(&*host, target)
            .and_then(|state| state.block().id(&*host))
            == Some("create:creative_fluid_tank");
    let mut any = false;
    for slot in slots {
        let place = ItemPlace::OneByOne(Box::new(ItemPlace::PlayerSlot {
            player: player_id,
            slot: slot as i32,
        }));
        let Some(item) = place.capability(host, &ITEM_FLUIDS) else {
            continue;
        };
        let Some((fluid, amount)) = (0..item.size(host)).find_map(|index| {
            let amount = item.amount(host, index);
            let fluid = item.resource(host, index)?;
            (amount > 0).then_some((fluid, amount))
        }) else {
            continue;
        };
        if !filter.passes_fluid(&*host, &fluid.to_stack(amount)) {
            continue;
        }
        let emptied = host.transaction(|host, tx| -> Result<(), ()> {
            if tank.insert(host, tx, &fluid, amount).map_err(drop)? != amount {
                return Err(());
            }
            if !keeps && item.extract(host, tx, &fluid, amount).map_err(drop)? != amount {
                return Err(());
            }
            Ok(())
        });
        any |= emptied.is_ok();
    }
    Some(any)
}

/// Whether a click at `local` is on the hatch's filter slot.
pub fn clicked_slot(facing: Direction, local: [f64; 3]) -> bool {
    filter::hatch_slot(facing).hit(local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::tests::{stack, with_filter};
    use mod_api::testing::{FakeHost, FakeTank};

    const TANK: [i32; 3] = [0, 64, 0];
    const PLAYER: u128 = 7;

    /// A player with a water bucket in hotbar slot 2 and a lava and a water bucket outside the
    /// hotbar, in front of a tank.
    fn stand(capacity: u32) -> FakeHost {
        let mut host = FakeHost::new();
        host.registries
            .resolve_fluids(["minecraft:water", "minecraft:lava"])
            .unwrap();
        host.registries
            .fluid_bucket("minecraft:water", "minecraft:water_bucket")
            .fluid_bucket("minecraft:lava", "minecraft:lava_bucket");
        stack(&mut host, "minecraft:bucket", 1);
        let water = stack(&mut host, "minecraft:water_bucket", 1);
        let lava = stack(&mut host, "minecraft:lava_bucket", 1);
        let player = host.join(PLAYER, 1);
        player.selected_slot = 2;
        player.slots.insert(2, water.clone());
        player.slots.insert(9, lava);
        player.slots.insert(35, water);
        host.level.block_entity(TANK).tanks = vec![FakeTank::new(capacity)];
        host
    }

    fn empty(host: &mut FakeHost, sneaking: bool, filter: Option<&str>) -> Option<bool> {
        let nbt = filter.map_or_else(Compound::new, |id| {
            let stack = stack(host, id, 1);
            with_filter(host, &stack)
        });
        let filter = filter::read(host, &nbt);
        let level = host.level.level();
        let server: &mut dyn ServerHost = host;
        let player = server.player(PLAYER).unwrap();
        empty_into(server, level, TANK, player, PLAYER, used_slots(sneaking, 2), &filter)
    }

    fn held(host: &FakeHost) -> u32 {
        host.level.block_entity_at(TANK).unwrap().tanks[0].amount()
    }

    #[test]
    fn a_use_goes_through_the_held_slot_or_everything_but_the_hotbar() {
        assert_eq!(used_slots(false, 4), 4..5);
        assert_eq!(used_slots(true, 4), 9..36);
    }

    #[test]
    fn it_hangs_on_sides_only() {
        assert_eq!(hung_on(Direction::North), Some("south"));
        assert_eq!(hung_on(Direction::East), Some("west"));
        assert_eq!(hung_on(Direction::Up), None);
        assert_eq!(hung_on(Direction::Down), None);
    }

    #[test]
    fn the_held_bucket_is_emptied_into_the_tank() {
        let mut host = stand(8_000);
        assert_eq!(empty(&mut host, false, None), Some(true));
        assert_eq!(held(&host), 1_000);
        let slots = &host.players.get(PLAYER).unwrap().slots;
        assert_eq!(slots[&2].item().id(&host), Some("minecraft:bucket"));
        assert_eq!(slots[&35].item().id(&host), Some("minecraft:water_bucket"));
        // The bucket left holds nothing to empty.
        assert_eq!(empty(&mut host, false, None), Some(false));
    }

    #[test]
    fn sneaking_empties_the_rest_of_the_inventory_past_the_filter() {
        let mut host = stand(8_000);
        assert_eq!(empty(&mut host, true, Some("minecraft:water_bucket")), Some(true));
        assert_eq!(held(&host), 1_000);
        let slots = &host.players.get(PLAYER).unwrap().slots;
        assert_eq!(slots[&9].item().id(&host), Some("minecraft:lava_bucket"));
        assert_eq!(slots[&35].item().id(&host), Some("minecraft:bucket"));
        assert_eq!(slots[&2].item().id(&host), Some("minecraft:water_bucket"));
    }

    #[test]
    fn a_bucket_that_does_not_fit_whole_stays_full() {
        let mut host = stand(999);
        assert_eq!(empty(&mut host, false, None), Some(false));
        assert_eq!(held(&host), 0);
        let slots = &host.players.get(PLAYER).unwrap().slots;
        assert_eq!(slots[&2].item().id(&host), Some("minecraft:water_bucket"));
    }

    #[test]
    fn without_a_tank_it_does_nothing() {
        let mut host = stand(8_000);
        host.level.remove_block_entity(TANK);
        assert_eq!(empty(&mut host, false, None), None);
    }
}
