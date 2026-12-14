//! Mechanical Demolder (`MechanicalDemolderBlock`, `MechanicalDemolderBlockEntity`,
//! `DemoldingRecipe`).
//!
//! A kinetic press over a belt or depot that turns a demolding recipe's input into its
//! results, the mold part going into its one output slot. The belt half is Create's
//! `BeltProcessingBehaviour`, reached here through `create::api::processing`; the press cycle
//! (`PressingBehaviour`, 240 ticks, processing at 120) is kept as a progress counter in the
//! block entity.

use mod_api::*;
use std::sync::{Arc, OnceLock};

use crate::recipes::RecipeTables;

pub const ID: &str = "ratatouille:mechanical_demolder";

/// The saved press progress (`PressingBehaviour#runningTicks`).
#[allow(dead_code)] // read by the belt callback, which is compiled out in tests
pub const PROGRESS: &str = "DemoldProgress";
/// The press processes at half its cycle (`PressingBehaviour.CYCLE / 2`).
pub const PRESS_TICKS: i32 = 120;
/// The one output slot: a spent mold.
pub const OUTPUT: usize = 0;
pub const SLOTS: usize = 1;
/// The item tag of the molds (`CRTags.MOLD`).
pub const MOLD_TAG: &str = "ratatouille:mold";

/// The recipes the belt callback reads: a `fn` pointer cannot hold them.
static TABLES: OnceLock<Arc<RecipeTables>> = OnceLock::new();
static MOLD: OnceLock<Identifier> = OnceLock::new();

/// `PressingBehaviour#getRunningTickSpeed`: `(int) Mth.lerp(clamp(|speed| / 512, 0, 1), 1, 60)`,
/// 0 at a standstill.
pub fn running_tick_speed(speed: f32) -> i32 {
    if speed == 0.0 {
        return 0;
    }
    let t = (speed.abs() / 512.0).clamp(0.0, 1.0);
    (1.0 + t * 59.0) as i32
}

/// One tick of the press cycle.
pub fn next_progress(progress: i32, speed: f32) -> i32 {
    progress.saturating_add(running_tick_speed(speed))
}

/// The count left on the belt after one press: the demolder is not a bulk processor
/// (`canProcessInBulk` is false), so one item is taken per cycle and the rest stays held
/// (`TransportedResult.convertToAndLeaveHeld`).
pub fn left_after_one(count: u32) -> Option<u32> {
    (count > 1).then(|| count - 1)
}

/// Whether the press reached its processing point.
pub fn due(progress: i32) -> bool {
    progress >= PRESS_TICKS
}

pub struct Demolder;

fn offset(pos: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]]
}

/// The step of a horizontal facing.
pub fn step(facing: &str) -> [i32; 3] {
    match facing {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        "east" => [1, 0, 0],
        _ => [0, 0, 0],
    }
}

#[crate::engine::part]
impl BlockPart for Demolder {
    /// `MechanicalDemolderBlock#stateForPlacement`: a horizontal kinetic block, facing the
    /// player when no shaft is beside it.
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

    /// `MechanicalDemolderBlock#useWithoutItem`: takes up to 64 of the output slot into the
    /// player's inventory, or passes when it is empty.
    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        // `MechanicalDemolderBlock#useWithoutItem` answers SUCCESS on the client too.
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let entity = host.block_entity(level, click.pos)?;
        let stack = host.transaction(|host, tx| -> Result<Option<ItemStack>, ()> {
            let _ = entity.unpack_loot_table(host);
            match entity.item_slot(&*host, OUTPUT as u32) {
                Ok(Some(stack)) => match entity.set_item_slot(host, tx, OUTPUT as u32, None) {
                    Ok(true) => Ok(Some(stack)),
                    _ => Err(()),
                },
                _ => Err(()),
            }
        });
        let Ok(Some(stack)) = stack else {
            return None;
        };
        let _ = player.give_stack(host, stack);
        if let Some(entity) = host.block_entity(level, click.pos) {
            let _ = entity.sync(host);
        }
        Some(InteractionResult::Success)
    }
}

#[crate::engine::part]
impl BlockEntityPart for Demolder {}

/// The belt callback: runs the press cycle on the item held under the demolder.
#[cfg(not(test))]
fn process(
    q: &mut create::api::processing::ProcessingQuery<'_>,
) -> create::api::processing::Process {
    use crate::be;
    use crate::recipes::{Kind, roll_results};
    use create::api::processing::Process;

    let item = q.item().clone();
    let locked = q.locked();
    let level = q.level();
    let block_pos = q.block_pos();
    let Some(tables) = TABLES.get() else {
        return Process::Pass;
    };
    let host = q.host_mut();
    let Some(entity) = host.block_entity(level, block_pos) else {
        return Process::Pass;
    };
    let nbt = entity.data(&*host).unwrap_or_default();
    let progress = be::int(&nbt, PROGRESS);

    let save = |host: &mut dyn ServerHost, value: i32| {
        let mut tag = Compound::new();
        tag.insert(PROGRESS.into(), Tag::Int(value));
        let _ = entity.merge_data_quiet(host, tag);
    };

    if !tables.accepts_one(Kind::Demolding, &*host, &item) {
        if progress != 0 {
            save(host, 0);
        }
        return Process::Pass;
    }
    if !locked {
        save(host, 0);
        return Process::Hold;
    }
    // `BeltPressingCallbacks` passes the item on while the machine stands still.
    let speed = crate::create_kinetics::speed(host, level, block_pos).unwrap_or(0.0);
    if speed == 0.0 {
        return Process::Pass;
    }
    let next = next_progress(progress, speed);
    if !due(next) {
        save(host, next);
        return Process::Hold;
    }
    let Some(recipe) = tables.find_one(Kind::Demolding, &*host, &item) else {
        save(host, 0);
        return Process::Pass;
    };
    let rolled = level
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
    let mut floats = rolled.into_iter();
    let results = roll_results(&recipe.results, || floats.next().unwrap_or(1.0));
    let mold_id = MOLD.get();
    let mut outputs = Vec::new();
    let mut molds = Vec::new();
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
        let is_mold = mold_id.is_some_and(|tag| {
            host.tags().is_in_tag(stack.item(), {
                match host.tags().key(tag) {
                    Some(key) => key.typed(),
                    None => return false,
                }
            }) == Some(true)
        });
        if is_mold {
            molds.push(stack);
        } else {
            outputs.push(stack);
        }
    }
    // Upstream's simulate pass checks that every mold fits before the real pass inserts
    // any: a later failure must not keep an earlier mold without the item being converted.
    if !molds.is_empty() {
        let stored = host.transaction(|host, tx| -> Result<bool, ()> {
            let _ = entity.unpack_loot_table(host);
            let mut current = entity.item_slot(&*host, OUTPUT as u32).ok().flatten();
            for mold in &molds {
                // `ItemStackHandler`'s slot limit: 64, the item's own size at most.
                let limit = host.max_stack_size(mold.item()).unwrap_or(64).min(64);
                let room = match &current {
                    None => true,
                    Some(held) => {
                        held.is_stackable_with(mold) && held.count() + mold.count() <= limit
                    }
                };
                if !room {
                    return Err(());
                }
                current = match current {
                    None => Some(mold.clone()),
                    Some(mut held) => {
                        let _ = held.grow(mold.count());
                        Some(held)
                    }
                };
            }
            entity
                .set_item_slot(host, tx, OUTPUT as u32, current)
                .map_err(|_| ())
        });
        if !matches!(stored, Ok(true)) {
            // Upstream returns false here: the item is not converted.
            save(host, 0);
            return Process::Pass;
        }
    }
    save(host, 0);
    // One item per cycle; the rest of the stack stays held (`convertToAndLeaveHeld`).
    let held = left_after_one(item.count()).map(|left| {
        let mut rest = item.clone();
        let _ = rest.set_count(left);
        rest
    });
    Process::convert(held, outputs)
}

/// Registers the demolder's container, kinetic part, block part and belt processing.
pub fn register(registrar: &mut dyn Registrar, recipes: &Arc<RecipeTables>) {
    let _ = TABLES.set(recipes.clone());
    let _ = MOLD.set(Identifier::parse(MOLD_TAG).expect("a valid mold tag"));
    let block = registrar.block_key(ID);
    // MechanicalDemolderBlockEntity's output inventory: one slot, insert refused, extract
    // allowed, on every face.
    let container = ModContainer {
        slots: SLOTS,
        faces: std::array::from_fn(|_| vec![OUTPUT]),
        outputs: vec![OUTPUT],
        ..Default::default()
    };
    registrar.block_container(&block, container);
    let kind = registrar.block_entity_type(ID).blocks(&[ID]).build();
    if let Err(e) = registrar.block_entity_part(&kind, Demolder) {
        log::error!("{ID}: the block entity part was refused: {e:?}");
    }
    if let Err(e) = crate::create_kinetics::register_demolder(registrar, &kind) {
        log::error!("{ID}: the kinetic part was refused: {e}");
    }
    #[cfg(not(test))]
    if let Err(e) = create::api::processing::register_belt_processing(ID, process) {
        log::error!("{ID}: the belt processing was refused: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_press_speed_follows_create() {
        assert_eq!(running_tick_speed(0.0), 0);
        assert_eq!(running_tick_speed(1.0), 1);
        assert_eq!(running_tick_speed(512.0), 60);
        assert_eq!(running_tick_speed(-512.0), 60);
        assert_eq!(running_tick_speed(256.0), 30);
        assert_eq!(running_tick_speed(10_000.0), 60);
    }

    #[test]
    fn a_cycle_reaches_its_half() {
        assert_eq!(next_progress(0, 0.0), 0);
        // 60 RPM is 7 ticks of the cycle per game tick.
        assert_eq!(running_tick_speed(60.0), 7);
        assert!(!due(next_progress(0, 60.0)));
        assert_eq!(next_progress(0, 60.0), 7);
        assert!(due(next_progress(114, 60.0)));
        assert!(due(120));
        assert!(!due(119));
        assert_eq!(next_progress(i32::MAX, 60.0), i32::MAX);
    }

    #[test]
    fn one_press_takes_one_item_from_a_stack() {
        // A single item is consumed whole; a stack keeps the rest held.
        assert_eq!(left_after_one(0), None);
        assert_eq!(left_after_one(1), None);
        assert_eq!(left_after_one(2), Some(1));
        assert_eq!(left_after_one(64), Some(63));
    }

    #[test]
    fn the_eject_step_follows_facing() {
        assert_eq!(step("north"), [0, 0, -1]);
        assert_eq!(step("east"), [1, 0, 0]);
        assert_eq!(step("up"), [0, 0, 0]);
    }

    #[test]
    fn offsets_add() {
        assert_eq!(offset([1, 2, 3], [0, -1, 4]), [1, 1, 7]);
    }
}
