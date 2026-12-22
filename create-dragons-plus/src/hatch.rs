//! The Fluid Hatch (`FluidHatchBlock`): it hangs on a tank and works that tank with the fluid
//! container a player uses on it, past its filter. It holds nothing itself.
//!
//! Before 6.0.11-0.2.6 the port gave it a tank of its own, kept under `fluids`. What such a hatch
//! still holds goes into the tank it hangs on.

use crate::engine::facing_offset;
use crate::{exchange, filter, is_wrench};
use mod_api::{
    BlockPart, BlockState, Capability, Components, Compound, Direction, FLUIDS, FluidKey,
    FluidResource, FluidStack, Hand, HostBlockStates, HostSide, HostTransaction, ITEM_FLUIDS,
    InteractionResult, ItemPlace, ItemStack, LevelRef, LevelSide, PlacementSource, PlayerRef,
    ResourceHandler, ServerHost, StateForPlacementEvent, Tag, UseItemOnEvent, fluid_util,
    resource_util,
};
use std::cell::Cell;
use std::sync::OnceLock;

pub const HATCH: &str = "create_dragons_plus:fluid_hatch";
/// The key of a block entity's tanks.
const FLUIDS_KEY: &str = "fluids";

pub static WATER: OnceLock<FluidKey> = OnceLock::new();

type Tank = Capability<dyn ResourceHandler<FluidResource>>;

pub struct HatchBlock;

#[mod_api::sunrise_part]
impl BlockPart for HatchBlock {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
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

    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let held = click.stack?;
        let host = match host {
            HostSide::Server(host) => host,
            HostSide::Client(host) => {
                return (!is_wrench(&*host, held)).then_some(InteractionResult::Success);
            }
        };
        if is_wrench(&*host, held) {
            return None;
        }
        used(host, click.dimension.key().id(), click.pos, click.player, click.hand, held)
    }
}

/// `getStateForPlacement`: a hatch put on side `face` of a block faces that block; it does not
/// go on a top or bottom.
fn hung_on(face: Direction) -> Option<&'static str> {
    match face {
        Direction::North => Some("south"),
        Direction::South => Some("north"),
        Direction::West => Some("east"),
        Direction::East => Some("west"),
        Direction::Up | Direction::Down => None,
    }
}

/// Where the hatch faces.
pub fn facing(host: &dyn mod_api::Host, state: BlockState) -> Option<Direction> {
    let facts = host.block_states();
    match state.property(&facts, "facing").ok().flatten()? {
        "north" => Some(Direction::North),
        "south" => Some(Direction::South),
        "east" => Some(Direction::East),
        "west" => Some(Direction::West),
        _ => None,
    }
}

/// The block the hatch hangs on.
fn target(host: &dyn mod_api::Host, pos: [i32; 3], state: BlockState) -> Option<[i32; 3]> {
    let facts = host.block_states();
    let by = facing_offset(state.property(&facts, "facing").ok().flatten()?)?;
    Some([pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]])
}

/// `FluidHatchBlock.useItemOn`.
fn used(
    host: &mut dyn ServerHost,
    dimension: &str,
    pos: [i32; 3],
    player: u128,
    hand: Hand,
    held: &ItemStack,
) -> Option<InteractionResult> {
    let level = host.level(dimension)?;
    let player = host.player(player)?;
    if player.is_fake(&*host) == Some(true) {
        return Some(InteractionResult::Success);
    }
    let state = level.block_state(&*host, pos)?;
    let at = target(&*host, pos, state)?;
    let nbt = host.block_entity(level, pos)?.data(&*host)?;
    let filter = filter::read(&*host, &nbt);
    let creative_tank =
        level.block_state(&*host, at).and_then(|state| state.block().id(&*host)) == Some("create:creative_fluid_tank");
    let Some(tank) = level.capability(host, &FLUIDS, at, None) else {
        return Some(InteractionResult::Fail);
    };
    let work = Work { level, player, hand, held, tank: &tank, creative_tank, filter: &filter };
    let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
    let Some((moved, filled)) = work.run(host, sneaking) else {
        return Some(InteractionResult::Fail);
    };
    let middle = pos.map(|v| f64::from(v) + 0.5);
    fluid_util::trigger_sound_and_game_event(
        host,
        &FluidResource::of(&moved),
        level,
        middle,
        Some(player),
        filled,
    );
    Some(InteractionResult::Success)
}

/// One use of a held stack on the tank behind a hatch.
struct Work<'a> {
    level: LevelRef,
    player: PlayerRef,
    hand: Hand,
    held: &'a ItemStack,
    tank: &'a Tank,
    /// Emptying into a creative tank leaves the item as it was.
    creative_tank: bool,
    filter: &'a filter::Filter,
}

impl Work<'_> {
    /// Empties the item, or else fills it; the other way round when sneaking. What moved, and
    /// whether it went into the item.
    fn run(&self, host: &mut dyn ServerHost, sneaking: bool) -> Option<(FluidStack, bool)> {
        [sneaking, !sneaking].into_iter().find_map(|fill| {
            let moved = if fill { self.fill(host) } else { self.empty(host) };
            moved.map(|moved| (moved, fill))
        })
    }

    fn creative(&self, host: &dyn ServerHost) -> bool {
        self.player.is_creative(host) == Some(true)
    }

    /// `tryEmptyItem`: from the item's own tank, or by an emptying, whose fluid has to fit whole.
    fn empty(&self, host: &mut dyn ServerHost) -> Option<FluidStack> {
        if let Some(item) = self.container(host)
            && let Some(moved) = self.pour(host, &item, self.tank, !self.creative_tank)
        {
            return Some(moved);
        }
        let (fluid, rest) = exchange::book().empty(&*host, self.held)?;
        if !self.filter.passes_fluid(&*host, &fluid) {
            return None;
        }
        let of = FluidResource::of(&fluid);
        let poured = host.transaction(|host, tx| {
            match self.tank.insert(host, tx, &of, fluid.amount) {
                Ok(amount) if amount == fluid.amount => Ok(()),
                _ => Err(()),
            }
        });
        poured.ok()?;
        if !self.creative_tank && !self.creative(&*host) {
            self.replace(host, rest);
        }
        Some(fluid)
    }

    /// `tryFillItem`: by a filling, or into the item's own tank.
    fn fill(&self, host: &mut dyn ServerHost) -> Option<FluidStack> {
        let book = exchange::book();
        for fluid in self.passing(host, self.tank) {
            let Some((amount, made)) = book.fill(&*host, self.held, &fluid.to_stack(1)) else {
                continue;
            };
            let drained = host.transaction(|host, tx| {
                match self.tank.extract(host, tx, &fluid, amount) {
                    Ok(drained) if drained == amount => Ok(()),
                    _ => Err(()),
                }
            });
            if drained.is_ok() {
                if !self.creative(&*host) {
                    self.replace(host, Some(made));
                }
                return Some(fluid.to_stack(amount));
            }
        }
        let item = self.container(host)?;
        self.pour(host, self.tank, &item, true)
    }

    /// The held item's own tank. One of a stack is split off as it changes, and a creative
    /// player keeps the stack as it was.
    fn container(&self, host: &mut dyn ServerHost) -> Option<Tank> {
        let place = ItemPlace::PlayerHand { player: self.player.uuid(), hand: self.hand };
        place.capability(host, &ITEM_FLUIDS)
    }

    /// The fluids in `from` the filter passes.
    fn passing(&self, host: &mut dyn ServerHost, from: &Tank) -> Vec<FluidResource> {
        let mut found: Vec<FluidResource> = Vec::new();
        for index in 0..from.size(host) {
            let amount = from.amount(host, index);
            if amount > 0
                && let Some(fluid) = from.resource(host, index)
                && !found.contains(&fluid)
                && self.filter.passes_fluid(&*host, &fluid.to_stack(amount))
            {
                found.push(fluid);
            }
        }
        found
    }

    /// Moves the first fluid that moves, as much of it as goes. Without `keep` it is only tried.
    fn pour(&self, host: &mut dyn ServerHost, from: &Tank, to: &Tank, keep: bool) -> Option<FluidStack> {
        for fluid in self.passing(host, from) {
            let moved = Cell::new(0);
            let _ = host.transaction(|host, tx| {
                let only = |one: &FluidResource| *one == fluid;
                let amount = resource_util::move_resources(host, from, to, only, u32::MAX, Some(tx))
                    .unwrap_or(0);
                moved.set(amount);
                if keep && amount > 0 { Ok(()) } else { Err(()) }
            });
            if moved.get() > 0 {
                return Some(fluid.to_stack(moved.get()));
            }
        }
        None
    }

    /// `replaceItem`: one of the held stack becomes `made`.
    fn replace(&self, host: &mut dyn ServerHost, made: Option<ItemStack>) {
        let left = self.held.clone().shrink(1);
        let (hand, given) = if left.is_none() { (made, None) } else { (left, made) };
        #[cfg(not(test))]
        {
            let Some(living) = host.living(self.player.entity()) else {
                return;
            };
            let _ = living.set_hand_item(host, self.hand, hand);
        }
        #[cfg(test)]
        {
            TEST_REPLACED.with_borrow_mut(|out| {
                out.extend(hand);
                out.extend(given);
            });
            let _ = self.level;
            return;
        }
        #[cfg(not(test))]
        if let Some(given) = given
            && let Ok(Some(over)) = self.player.give_stack(host, given)
            && let Some([x, y, z]) = self.player.entity().position(&*host)
        {
            let _ = self.level.spawn_item(host, x, y, z, over, 0);
        }
    }
}

/// What an old hatch's own tank holds: its fluid, how much, and the fluid's components.
fn left_over(nbt: &Compound) -> Option<(String, u32, Option<Compound>)> {
    let Some(Tag::List(tanks)) = nbt.get(&FLUIDS_KEY.into()) else {
        return None;
    };
    let Some(Tag::Compound(tank)) = tanks.first() else {
        return None;
    };
    let (Some(Tag::String(id)), Some(Tag::Int(amount))) =
        (tank.get(&"Fluid".into()), tank.get(&"Amount".into()))
    else {
        return None;
    };
    let amount = u32::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    let components = tank.values().find_map(|tag| match tag {
        Tag::Compound(patch) => Some(patch.clone()),
        _ => None,
    });
    Some((id.to_string_lossy(), amount, components))
}

/// The data of an old hatch with `left` mB still in its tank.
fn with_left(nbt: &Compound, left: u32) -> Compound {
    let mut tanks = match nbt.get(&FLUIDS_KEY.into()) {
        Some(Tag::List(tanks)) if left > 0 => tanks.clone(),
        _ => Vec::new(),
    };
    if let Some(Tag::Compound(tank)) = tanks.first_mut() {
        tank.insert("Amount".into(), Tag::Int(i32::try_from(left).unwrap_or(i32::MAX)));
    }
    Compound::from([(FLUIDS_KEY.into(), Tag::List(tanks))])
}

/// Empties an old hatch's own tank into the one it hangs on, as much as fits.
pub fn settle(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState, nbt: &Compound) {
    let Some((id, amount, components)) = left_over(nbt) else {
        return;
    };
    let Some(at) = target(&*host, pos, state) else {
        return;
    };
    let Some(key) = host.fluid_key(&id) else {
        return;
    };
    let Some(tank) = level.capability(host, &FLUIDS, at, None) else {
        return;
    };
    let mut fluid = FluidStack::new(key, amount);
    fluid.components = components.map(|patch| Box::new(Components::from(patch)));
    let of = FluidResource::of(&fluid);
    let moved = host.transaction(|host, tx| match tank.insert(host, tx, &of, amount) {
        Ok(moved) if moved > 0 => Ok(moved),
        _ => Err(()),
    });
    if let Ok(moved) = moved
        && let Some(entity) = host.block_entity(level, pos)
    {
        let _ = entity.merge_data(host, with_left(nbt, amount.saturating_sub(moved)));
    }
}

/// Whether a click at `local` is on the hatch's filter slot.
pub fn on_slot(facing: Direction, local: [f64; 3]) -> bool {
    filter::hatch_slot(facing).hit(local)
}

#[cfg(test)]
thread_local! {
    static TEST_REPLACED: std::cell::RefCell<Vec<ItemStack>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::tests::{stack, with_filter};
    use mod_api::testing::{FakeHost, FakeTank};

    const TANK: [i32; 3] = [0, 64, 0];
    const PLAYER: u128 = 7;

    /// A player holding `held` in front of a tank with `water` of 8,000 mB in it.
    fn stand(held: &str, count: u32, water: u32) -> FakeHost {
        let mut host = FakeHost::new();
        host.registries.resolve_fluids(["minecraft:water", "minecraft:lava", "create:potion", "create_dragons_plus:dragon_breath"]).unwrap();
        host.registries
            .fluid_bucket("minecraft:water", "minecraft:water_bucket")
            .fluid_bucket("minecraft:lava", "minecraft:lava_bucket");
        let ids = [
            "minecraft:bucket",
            "minecraft:water_bucket",
            "minecraft:lava_bucket",
            "minecraft:glass_bottle",
            "minecraft:potion",
            "minecraft:splash_potion",
            "minecraft:lingering_potion",
            "minecraft:dragon_breath",
        ];
        let ids = ids.map(|id| mod_api::Identifier::parse(id).unwrap());
        host.registries.resolve_items(ids).unwrap();
        let id = mod_api::Identifier::parse(held).unwrap();
        let key = (&host as &dyn mod_api::Host).item_key(&id).unwrap();
        let player = host.join(PLAYER, 1);
        player.selected_slot = 2;
        player.slots.insert(2, ItemStack::new(key, count).unwrap());
        let mut tank = FakeTank::new(8_000);
        if water > 0 {
            let fluid = (&host as &dyn mod_api::Host).fluid_key("minecraft:water").unwrap();
            tank.held = Some(FluidStack::new(fluid, water));
        }
        host.level.block_entity(TANK).tanks = vec![tank];
        host
    }

    fn work(host: &mut FakeHost, sneaking: bool, filter: Option<&str>) -> Option<(u32, bool)> {
        let nbt = filter.map_or_else(Compound::new, |id| {
            let stack = stack(host, id, 1);
            with_filter(host, &stack)
        });
        let filter = filter::read(host, &nbt);
        let held = host.players.get(PLAYER).unwrap().slots[&2].clone();
        let level = host.level.level();
        let server: &mut dyn ServerHost = host;
        let player = server.player(PLAYER).unwrap();
        let tank = level.capability(server, &FLUIDS, TANK, None).unwrap();
        let work = Work {
            level,
            player,
            hand: Hand::Main,
            held: &held,
            tank: &tank,
            creative_tank: false,
            filter: &filter,
        };
        work.run(server, sneaking).map(|(moved, filled)| (moved.amount, filled))
    }

    fn in_tank(host: &FakeHost) -> u32 {
        host.level.block_entity_at(TANK).unwrap().tanks[0].amount()
    }

    fn has(host: &FakeHost, id: &str) -> bool {
        let slots = &host.players.get(PLAYER).unwrap().slots;
        slots.values().any(|stack| stack.item().id(host) == Some(id))
            || TEST_REPLACED.with_borrow(|out| out.iter().any(|stack| stack.item().id(host) == Some(id)))
    }

    #[test]
    fn it_hangs_on_sides_only() {
        assert_eq!(hung_on(Direction::North), Some("south"));
        assert_eq!(hung_on(Direction::East), Some("west"));
        assert_eq!(hung_on(Direction::Up), None);
        assert_eq!(hung_on(Direction::Down), None);
    }

    #[test]
    fn a_bucket_goes_into_the_tank_behind_and_comes_back_out() {
        let mut host = stand("minecraft:water_bucket", 1, 0);
        assert_eq!(work(&mut host, false, None), Some((1_000, false)));
        assert_eq!(in_tank(&host), 1_000);
        assert!(has(&host, "minecraft:bucket"));
        assert_eq!(work(&mut host, false, None), Some((1_000, true)));
        assert_eq!(in_tank(&host), 0);
        assert!(has(&host, "minecraft:water_bucket"));
    }

    #[test]
    fn the_filter_stops_other_fluids_both_ways() {
        let mut host = stand("minecraft:water_bucket", 1, 0);
        assert_eq!(work(&mut host, false, Some("minecraft:lava_bucket")), None);
        assert_eq!(in_tank(&host), 0);
        let mut host = stand("minecraft:bucket", 1, 2_000);
        assert_eq!(work(&mut host, false, Some("minecraft:lava_bucket")), None);
        assert_eq!(in_tank(&host), 2_000);
        assert_eq!(work(&mut host, false, Some("minecraft:water_bucket")), Some((1_000, true)));
    }

    #[test]
    fn a_bucket_that_does_not_fit_whole_stays_full() {
        let mut host = stand("minecraft:water_bucket", 1, 7_500);
        assert_eq!(work(&mut host, false, None), None);
        assert_eq!(in_tank(&host), 7_500);
        assert!(has(&host, "minecraft:water_bucket"));
    }

    #[test]
    fn a_glass_bottle_takes_its_water() {
        let mut host = stand("minecraft:glass_bottle", 1, 1_000);
        assert_eq!(work(&mut host, false, None), Some((250, true)));
        assert_eq!(in_tank(&host), 750);
        assert!(has(&host, "minecraft:potion"));
    }

    #[test]
    fn an_old_hatchs_own_tank_is_still_read() {
        let old = Compound::from([(
            "fluids".into(),
            Tag::List(vec![Tag::Compound(Compound::from([
                ("Fluid".into(), Tag::String("minecraft:water".into())),
                ("Amount".into(), Tag::Int(3_000)),
            ]))]),
        )]);
        assert_eq!(left_over(&old), Some(("minecraft:water".into(), 3_000, None)));
        let rest = with_left(&old, 500);
        assert_eq!(left_over(&rest), Some(("minecraft:water".into(), 500, None)));
        assert_eq!(left_over(&with_left(&old, 0)), None);
        assert_eq!(left_over(&Compound::new()), None);
    }
}
