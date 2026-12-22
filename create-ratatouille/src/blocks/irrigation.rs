//! Irrigation Tower (`IrrigationTowerBlock`, `IrrigationTowerBlockEntity`, and the
//! `FarmBlockMixin`/`RichSoilFarmlandBlockMixin` hydration).
//!
//! A 1,000 mB tank that takes water or compost tea. Its random tick spends 100 mB of compost tea
//! to turn the first farmland under it into Farmer's Delight rich soil farmland, and farmland
//! near a tower holding either fluid counts as watered.

use mod_api::*;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

pub const ID: &str = "ratatouille:irrigation_tower";

/// `IrrigationSmartFluidTank`'s capacity.
pub const CAPACITY: i32 = 1000;

/// The fluid one conversion spends, the simulated drain's amount.
pub const COST: u32 = 100;

/// The two fluids the tank accepts (`IrrigationSmartFluidTank#isFluidValid`).
pub const WATER: &str = "minecraft:water";
pub const COMPOST_TEA: &str = "ratatouille:compost_tea";

/// The FD block the random tick writes.
pub const RICH_SOIL_FARMLAND: &str = "farmersdelight:rich_soil_farmland";

/// The key the engine saves a declared tank's contents under: a list of `{Fluid, Amount}`.
const TANK_KEY: &str = "fluids";

/// The fluid owed for conversions that happened in a random tick, in mB. A random tick can read
/// the tank but has no host to write it, so the block entity's next tick drains it; keeping the
/// debt until it is paid keeps two conversions of one tick from spending one drain, and a tank
/// that changed in between from being charged for another fluid.
static PENDING: Mutex<Option<HashMap<(LevelKey, [i32; 3]), u32>>> = Mutex::new(None);

fn pending() -> std::sync::MutexGuard<'static, Option<HashMap<(LevelKey, [i32; 3]), u32>>> {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Records one conversion's fluid to drain later.
fn defer_drain(dimension: LevelKey, pos: [i32; 3]) {
    let mut guard = pending();
    *guard
        .get_or_insert_with(HashMap::new)
        .entry((dimension, pos))
        .or_insert(0) += COST;
}

/// The fluid owed at `pos`.
fn pending_debt(dimension: LevelKey, pos: [i32; 3]) -> u32 {
    pending()
        .as_ref()
        .and_then(|map| map.get(&(dimension, pos)).copied())
        .unwrap_or(0)
}

/// Lowers the debt at `pos` by `paid`; an entry that is paid off is removed.
fn settle_debt(dimension: LevelKey, pos: [i32; 3], paid: u32) {
    let mut guard = pending();
    let Some(map) = guard.as_mut() else {
        return;
    };
    let entry = map.entry((dimension, pos)).or_insert(0);
    *entry = entry.saturating_sub(paid);
    if *entry == 0 {
        map.remove(&(dimension, pos));
    }
}

/// Forgets the debt at one position, when its tower is removed.
pub fn forget_pending(dimension: LevelKey, pos: [i32; 3]) {
    if let Some(map) = pending().as_mut() {
        map.remove(&(dimension, pos));
    }
}

/// Pays the debt at `pos` from the tank, in compost tea only: a tank holding anything else
/// pays nothing and the debt waits. Returns how much was drained.
pub fn pay_debt(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], debt: u32) -> u32 {
    if debt == 0 {
        return 0;
    }
    let Some(tea) = host.fluid_key(COMPOST_TEA) else {
        return 0;
    };
    let resource = FluidResource::of(&FluidStack::new(tea, debt));
    host.transaction(|host, tx| -> Result<u32, ()> {
        let Some(tank) = level.capability(host, &mod_api::FLUIDS, pos, None) else {
            return Err(());
        };
        let amount = tank.amount(host, 0).min(debt);
        if amount == 0 {
            return Err(());
        }
        match tank.extract_at(host, tx, 0, &resource, amount) {
            Ok(taken) if taken > 0 => Ok(taken),
            _ => Err(()),
        }
    })
    .unwrap_or(0)
}

/// Drops every waiting drain: the server stopped, so its block entities are gone.
pub fn clear_pending() {
    *pending() = None;
    *synced() = None;
}

/// The client's keys for the tank: the fluid (absent when empty) and the amount.
const CLIENT_FLUID: &str = "Fluid";
const CLIENT_AMOUNT: &str = "FluidAmount";

/// What each loaded tower last sent its clients, so a tank change is synced once.
static SYNCED: Mutex<Option<HashMap<(LevelKey, [i32; 3]), (Option<String>, i32)>>> =
    Mutex::new(None);

fn synced()
-> std::sync::MutexGuard<'static, Option<HashMap<(LevelKey, [i32; 3]), (Option<String>, i32)>>> {
    SYNCED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Records what a tower's clients now hold; true when it changed and must be sent.
fn note_synced(dimension: LevelKey, pos: [i32; 3], contents: &(Option<String>, i32)) -> bool {
    let mut guard = synced();
    let map = guard.get_or_insert_with(HashMap::new);
    if map.get(&(dimension, pos)) == Some(contents) {
        return false;
    }
    map.insert((dimension, pos), contents.clone());
    true
}

/// The tank's fields for the client (the goggles' `containedFluidTooltip`). The amount is always
/// written, 0 when empty, because the tag merges into the client's copy.
pub fn client_fields(contents: &(Option<String>, i32)) -> Compound {
    let mut tag = Compound::new();
    if let Some(fluid) = &contents.0 {
        tag.insert(CLIENT_FLUID.into(), Tag::String(fluid.as_str().into()));
    }
    tag.insert(
        CLIENT_AMOUNT.into(),
        Tag::Int(contents.1.clamp(0, CAPACITY)),
    );
    tag
}

/// The tank as the client received it, or `None` before anything was synced. A fluid name left
/// from before the tank emptied is ignored.
pub fn client_tank(data: &Compound) -> Option<(Option<String>, i32)> {
    let Some(Tag::Int(amount)) = data.get(&CLIENT_AMOUNT.into()) else {
        return None;
    };
    let amount = (*amount).clamp(0, CAPACITY);
    let fluid = match data.get(&CLIENT_FLUID.into()) {
        Some(Tag::String(fluid)) if amount > 0 => Some(fluid.to_string_lossy()),
        _ => None,
    };
    Some((fluid, amount))
}

/// A whole number with English grouping, as Create's goggles print amounts (`1,000`).
pub fn grouped(value: i32) -> String {
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if value < 0 {
        out.push('-');
    }
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The tower's goggle lines: Create's `IHaveGoggleInformation.containedFluidTooltip` for its one
/// tank (upstream's `IrrigationTowerBlockEntity.addToGoggleTooltip`), from the synced tank only.
#[cfg(not(test))]
fn tank_tooltip(query: &create::api::goggles::TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
    use create::api::goggles::for_goggles;
    use mod_api::text::TextStyle;

    fn styled(text: Text, color: &str) -> Text {
        let mut style = TextStyle::default();
        style.color = Some(color.into());
        text.with_style(style)
    }
    let millibuckets = |amount: i32| {
        Text::literal(grouped(amount))
            .append(Text::translate("create.generic.unit.millibuckets", vec![]))
    };

    let Some((fluid, amount)) = client_tank(query.data) else {
        return false;
    };
    lines.push(for_goggles(
        Text::translate("create.gui.goggles.fluid_container", vec![]),
        0,
    ));
    let host = query.host();
    let name = fluid.as_deref().map(|id| {
        // `FluidStack.getHoverName`: the fluid type's description id.
        let key = host
            .fluid_key(id)
            .and_then(|key| host.fluid_states().type_properties(key))
            .map(|properties| properties.description_id)
            .unwrap_or_else(|| format!("fluid_type.{}", id.replacen(':', ".", 1)));
        Text::translate(key, vec![])
    });
    match name {
        Some(name) => {
            lines.push(for_goggles(styled(name, "gray"), 1));
            lines.push(for_goggles(
                styled(
                    Text::literal("")
                        .append(styled(millibuckets(amount), "gold"))
                        .append(Text::literal(" / "))
                        .append(styled(millibuckets(CAPACITY), "dark_gray")),
                    "gray",
                ),
                1,
            ));
        }
        None => lines.push(for_goggles(
            styled(
                Text::translate("create.gui.goggles.fluid_container.capacity", vec![])
                    .append(styled(millibuckets(CAPACITY), "gold")),
                "gray",
            ),
            1,
        )),
    }
    true
}

/// What a tank holds: the fluid and the amount, read from a saved `fluids` list.
/// A zero amount is no fluid, as `FluidStack.isEmpty` has it: the `Fluid` field may still
/// hold the last fluid drained.
pub fn tank_contents(nbt: &Compound) -> (Option<String>, i32) {
    let Some(Tag::List(list)) = nbt.get(&TANK_KEY.into()) else {
        return (None, 0);
    };
    let Some(Tag::Compound(entry)) = list.first() else {
        return (None, 0);
    };
    let amount = match entry.get(&"Amount".into()) {
        Some(Tag::Int(amount)) if *amount > 0 => *amount,
        _ => 0,
    };
    let fluid = match entry.get(&"Fluid".into()) {
        Some(Tag::String(fluid)) if amount > 0 && fluid.to_string_lossy() != "minecraft:empty" => {
            Some(fluid.to_string_lossy())
        }
        _ => None,
    };
    (fluid, amount)
}

/// Whether the tank's fluid waters farmland (`isNearWater`): water or compost tea.
pub fn hydrates(fluid: Option<&str>) -> bool {
    matches!(fluid, Some(WATER | COMPOST_TEA))
}

/// Whether a held fluid container may empty into the tank: it holds nothing (it is only
/// filled) or one of the two accepted fluids.
pub fn may_empty(held: Option<&str>) -> bool {
    held.is_none_or(accepted)
}

/// Whether `stack` is one of the two accepted fluids.
pub fn accepted(fluid: &str) -> bool {
    fluid == WATER || fluid == COMPOST_TEA
}

/// The first farmland in the 17×3×17 box under the tower, in x, then y, then z order
/// (`BlockPos.betweenClosed`'s order). `at` answers each position's block id.
pub fn first_farmland(mut at: impl FnMut([i32; 3]) -> Option<String>) -> Option<[i32; 3]> {
    for dx in -8..=8 {
        for dy in -1..=1 {
            for dz in -8..=8 {
                let pos = [dx, dy, dz];
                if at(pos).as_deref() == Some("minecraft:farmland") {
                    return Some(pos);
                }
            }
        }
    }
    None
}

/// The block-side behaviour of the tower: its random tick and its item clicks.
pub struct Irrigation;

/// The hydration behaviour attached to farmland: a tower nearby holding water or tea waters it.
pub struct Hydration;

fn offset(pos: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]]
}

/// Whether the tower block at `pos` holds water or compost tea.
fn tower_has_fluid(level: &dyn LevelHost, pos: [i32; 3]) -> bool {
    let Some(entity) = level.block_entity(pos) else {
        return false;
    };
    level
        .block_entity_data(entity)
        .map(|nbt| hydrates(tank_contents(&nbt).0.as_deref()))
        .unwrap_or(false)
}

#[crate::engine::part]
impl BlockPart for Hydration {
    /// `FarmBlockMixin`/`RichSoilFarmlandBlockMixin#isNearWater`: any tower in the 17×3×17 box
    /// around the farmland holding water or compost tea counts as water. `None` leaves
    /// vanilla's rule for the fluid asked about.
    fn can_be_hydrated(
        &self,
        level: &dyn LevelHost,
        event: &mut CanBeHydratedEvent,
    ) -> Option<bool> {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        for dx in -8..=8 {
            for dy in -1..=1 {
                for dz in -8..=8 {
                    // Upstream looks one block above each scanned position.
                    let above = offset(pos, [dx, dy + 1, dz]);
                    if tower_has_fluid(level, above) {
                        return Some(true);
                    }
                }
            }
        }
        None
    }
}

#[crate::engine::part]
impl BlockPart for Irrigation {
    /// `IrrigationTowerBlock#getStateForPlacement`: away from the player, or toward the
    /// player's view when sneaking.
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let (yaw, sneaking) = match event.context.source {
            PlacementSource::Player { yaw, sneaking, .. } => (yaw, sneaking),
            PlacementSource::Directional { .. } => (0.0, false),
            _ => (0.0, false),
        };
        let look = crate::blocks::look_direction(yaw);
        // preferredFacing = look.getOpposite(); non-sneaking takes its opposite again.
        let facing = if sneaking {
            crate::blocks::opposite(look)
        } else {
            look
        };
        level
            .state_with_property(event.state, "facing", facing)
            .map(Some)
    }

    /// `IrrigationTowerBlock#useItemOn`: a fluid container moves fluid, a sponge drains, any
    /// other item falls through to the block's default interaction, and an empty hand fails.
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return None;
        };
        let Some(stack) = click.stack.cloned() else {
            return Some(InteractionResult::Fail);
        };
        let player = host.player(click.player)?;
        let level = host.level(click.dimension.key().id())?;
        let side = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == click.hit.face);
        // IrrigationSmartFluidTank#isFluidValid: only water and compost tea go in. The tank
        // declaration has no filter, so a container of another fluid is refused here.
        let held = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        }
        .capability(host, &ITEM_FLUIDS)
        .and_then(|handler| handler.resource(host, 0))
        .and_then(|resource| resource.to_stack(1).key())
        .and_then(|key| key.id(&*host))
        .map(str::to_owned);
        if !may_empty(held.as_deref()) {
            return Some(InteractionResult::Success);
        }
        if fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
        {
            return Some(InteractionResult::Success);
        }
        // GenericItemEmptying.canItemBeEmptied || GenericItemFilling.canItemBeFilled: the
        // hand holds a fluid container, so the click is used even though nothing moved.
        let holds_fluid = ItemPlace::PlayerHand {
            player: click.player,
            hand: click.hand,
        }
        .capability(host, &ITEM_FLUIDS)
        .is_some();
        if holds_fluid {
            return Some(InteractionResult::Success);
        }
        let id = stack.item().id(&*host).unwrap_or_default();
        if id == "minecraft:sponge" {
            // Sponge: drain the whole tank; with no handler at all the click still counts.
            let Some(tank) = level.capability(host, &mod_api::FLUIDS, click.pos, side) else {
                return Some(InteractionResult::Success);
            };
            if tank.amount(host, 0) == 0 {
                return None;
            }
            let drained = host
                .transaction(|host, tx| -> Result<u32, ()> {
                    let Some(resource) = tank.resource(host, 0) else {
                        return Err(());
                    };
                    let amount = tank.amount(host, 0);
                    tank.extract_at(host, tx, 0, &resource, amount)
                        .map_err(|_| ())
                })
                .unwrap_or(0);
            return (drained > 0).then_some(InteractionResult::Success);
        }
        // Every other item: the block's default interaction (upstream's
        // PASS_TO_DEFAULT_BLOCK_INTERACTION), so a block in hand still places.
        None
    }

    /// `IrrigationTowerBlock#randomTick`: with 100 mB of compost tea in the tank, the first
    /// farmland under the tower becomes rich soil farmland; the tank is drained next tick.
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(entity) = level.block_entity(pos) else {
            return Flow::Continue;
        };
        let Some(nbt) = level.block_entity_data(entity) else {
            return Flow::Continue;
        };
        let (fluid, amount) = tank_contents(&nbt);
        if fluid.as_deref() != Some(COMPOST_TEA) || amount < COST as i32 {
            return Flow::Continue;
        }
        let origin = offset(pos, [0, -1, 0]);
        let found = first_farmland(|cell| {
            level
                .block_state(offset(origin, cell))
                .and_then(|state| level.state_block(state))
                .map(str::to_owned)
        });
        let Some(target) = found.map(|cell| offset(origin, cell)) else {
            return Flow::Continue;
        };
        let Some(rich) = level.block_state_id(RICH_SOIL_FARMLAND) else {
            return Flow::Continue;
        };
        if !level.set_block(
            target,
            rich,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        ) {
            return Flow::Continue;
        }
        defer_drain(event.dimension.key(), pos);
        Flow::Cancel
    }

    /// The tower is gone: so is what it owed.
    fn remove_block(
        &self,
        _level: &dyn LevelHost,
        event: &mut RemoveBlockEvent,
    ) -> Option<BlockState> {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        forget_pending(event.dimension.key(), pos);
        if let Some(map) = synced().as_mut() {
            map.remove(&(event.dimension.key(), pos));
        }
        None
    }
}

/// The block entity's tick: spends the fluid of the conversions a random tick made.
pub struct IrrigationEntity;

#[crate::engine::part]
impl BlockPart for IrrigationEntity {}

#[crate::engine::part]
impl BlockEntityPart for IrrigationEntity {
    /// What the client gets of the tower: its tank, for the goggles.
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(client_fields(&tank_contents(event.entity.nbt())))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, contents)) = event
            .subject
            .with_view(|view| (view.position(), tank_contents(view.nbt())))
        else {
            return;
        };
        let Ok(dimension) = LevelKey::parse(event.subject.host().dimension()) else {
            return;
        };
        // A pipe or a bucket changed the tank: send it, as Create's `notifyUpdate` does.
        if note_synced(dimension, pos, &contents) {
            let handle = event.subject.with_view(|mut view| {
                view.set_client_update_fields(client_fields(&contents));
                view.handle()
            });
            if let Some(entity) = handle {
                let _ = entity.sync(event.subject.host());
            }
        }
        let host = event.subject.host();
        let debt = pending_debt(dimension, pos);
        if debt == 0 {
            return;
        }
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let paid = pay_debt(host, level, pos, debt);
        if paid > 0 {
            settle_debt(dimension, pos, paid);
        }
    }
}

/// Registers the tower's tank, its parts, and the farmland hydration parts.
pub fn register(registrar: &mut dyn Registrar) {
    let block = registrar.block_key(ID);
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![CAPACITY];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    registrar.block_fluids(&block, tanks);
    let kind = registrar.block_entity_type(ID).blocks(&[ID]).build();
    if let Err(e) = registrar.block_entity_part(&kind, IrrigationEntity) {
        log::error!("{ID}: the block entity part was refused: {e:?}");
    }
    registrar.block_part(block, Irrigation);
    #[cfg(not(test))]
    if let Err(e) = create::api::goggles::register_goggle_tooltip(ID, tank_tooltip) {
        log::error!("{ID}: the goggle tooltip was refused: {e}");
    }
    for farmland in ["minecraft:farmland", RICH_SOIL_FARMLAND] {
        let key = registrar.block_key(farmland);
        registrar.block_part(key, Hydration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_container_of_another_fluid_may_not_empty_into_the_tank() {
        assert!(may_empty(None));
        assert!(may_empty(Some(WATER)));
        assert!(may_empty(Some(COMPOST_TEA)));
        assert!(!may_empty(Some("minecraft:lava")));
    }

    #[test]
    fn only_water_and_tea_hydrate_or_enter() {
        assert!(hydrates(Some(WATER)));
        assert!(hydrates(Some(COMPOST_TEA)));
        assert!(!hydrates(Some("minecraft:lava")));
        assert!(!hydrates(None));
        assert!(accepted(WATER));
        assert!(accepted(COMPOST_TEA));
        assert!(!accepted("minecraft:lava"));
    }

    #[test]
    fn the_tank_contents_are_the_first_fluids_entry() {
        let mut nbt = Compound::new();
        assert_eq!(tank_contents(&nbt), (None, 0));
        let mut entry = Compound::new();
        entry.insert(
            "Fluid".into(),
            Tag::String("ratatouille:compost_tea".into()),
        );
        entry.insert("Amount".into(), Tag::Int(250));
        nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(entry)]));
        assert_eq!(tank_contents(&nbt), (Some(COMPOST_TEA.to_owned()), 250));
        let mut empty = Compound::new();
        empty.insert("Fluid".into(), Tag::String("minecraft:empty".into()));
        empty.insert("Amount".into(), Tag::Int(0));
        nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(empty)]));
        assert_eq!(tank_contents(&nbt), (None, 0));
        // An amount of zero is no fluid, whatever the Fluid field still names
        // (`FluidStack.isEmpty`): it neither hydrates nor converts.
        let mut stale = Compound::new();
        stale.insert("Fluid".into(), Tag::String(WATER.into()));
        stale.insert("Amount".into(), Tag::Int(0));
        nbt.insert("fluids".into(), Tag::List(vec![Tag::Compound(stale)]));
        assert_eq!(tank_contents(&nbt), (None, 0));
    }

    #[test]
    fn farmland_is_found_in_xyz_order() {
        let found = first_farmland(|[x, y, z]| {
            if [x, y, z] == [1, -1, 0] {
                Some("minecraft:farmland".to_owned())
            } else if [x, y, z] == [0, 0, 0] {
                Some("minecraft:dirt".to_owned())
            } else {
                None
            }
        });
        assert_eq!(found, Some([1, -1, 0]));
        assert_eq!(first_farmland(|_| None), None);
    }

    #[test]
    fn the_client_gets_the_tank_and_ignores_a_stale_fluid_name() {
        assert_eq!(client_tank(&Compound::new()), None);
        let full = (Some(COMPOST_TEA.to_owned()), 400);
        assert_eq!(client_tank(&client_fields(&full)), Some(full));
        let mut merged = client_fields(&(Some(WATER.to_owned()), 1000));
        for (key, value) in client_fields(&(None, 0)) {
            merged.insert(key, value);
        }
        assert_eq!(client_tank(&merged), Some((None, 0)));
        // A saved amount past the capacity is clamped.
        assert_eq!(
            client_fields(&(None, 5000)).get(&CLIENT_AMOUNT.into()),
            Some(&Tag::Int(1000))
        );
    }

    #[test]
    fn a_tank_change_is_synced_once_per_position() {
        let level = LevelKey::parse("minecraft:overworld").unwrap();
        let contents = (Some(WATER.to_owned()), 250);
        assert!(note_synced(level, [7, 64, -3], &contents));
        assert!(!note_synced(level, [7, 64, -3], &contents));
        assert!(note_synced(level, [8, 64, -3], &contents));
        assert!(note_synced(
            level,
            [7, 64, -3],
            &(Some(WATER.to_owned()), 150)
        ));
    }

    #[test]
    fn goggle_amounts_are_grouped_as_create_prints_them() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(1000), "1,000");
        assert_eq!(grouped(1234567), "1,234,567");
    }

    #[test]
    fn waits_are_per_position() {
        clear_pending();
        let a = LevelKey::parse("minecraft:overworld").unwrap();
        let b = LevelKey::parse("minecraft:the_nether").unwrap();
        defer_drain(a, [1, 2, 3]);
        defer_drain(a, [1, 2, 3]);
        assert_eq!(pending_debt(a, [1, 2, 3]), 2 * COST);
        settle_debt(a, [1, 2, 3], COST);
        assert_eq!(pending_debt(a, [1, 2, 3]), COST);
        settle_debt(a, [1, 2, 3], COST);
        assert_eq!(pending_debt(a, [1, 2, 3]), 0);
        assert_eq!(pending_debt(b, [1, 2, 3]), 0);
        defer_drain(b, [1, 2, 3]);
        forget_pending(b, [1, 2, 3]);
        assert_eq!(pending_debt(b, [1, 2, 3]), 0);
        clear_pending();
    }
}
