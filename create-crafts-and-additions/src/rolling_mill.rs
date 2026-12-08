//! The rolling mill (`RollingMillBlockEntity`): one input slot and nine output slots kept by the
//! game, so hoppers and Create's funnels, chutes and arms reach them, and they are saved, rolled
//! back and dropped with the block.
//!
//! Upstream's mill is a Create machine on a shaft, a kinetic part of Create's networks with a shaft
//! end at both ends of its `facing` axis (`HorizontalKineticBlock`), applying `rolling_mill_stress`
//! (8) SU per RPM. It works at its own speed (`getSpeed`), which is 0 while its network is
//! overstressed.

use crate::create_kinetics;
#[cfg(not(test))]
use crate::engine::ROLLING_MILL_STRESS_PER_RPM;
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart, CanPlaceItemEvent, Hand,
    HostSide, HostTransaction, InteractionResult, ItemKey, ItemStack, ModContainer, PlayerRef,
    Registrar, ReloadContext, ServerHost, Tag, TransactionContext, UseItemOnEvent,
    UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashSet;

pub const BLOCK: &str = "createaddition:rolling_mill";
const RECIPES: &str = "createaddition:rolling";
const INPUT: u32 = 0;
const OUTPUTS: std::ops::RangeInclusive<u32> = 1..=9;
/// `rolling_mill_processing_duration`'s default, and the wait after an item without a recipe.
const DURATION: i32 = 120;
const IDLE: i32 = 100;
const TIMER: &str = "Timer";

struct Recipe {
    inputs: HashSet<ItemKey>,
    result: ItemStack,
}

thread_local! {
    static LOADED: RefCell<Vec<Recipe>> = const { RefCell::new(Vec::new()) };
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    let every: Vec<usize> = (0..=9).collect();
    r.block_container(
        &key,
        ModContainer {
            slots: 10,
            faces: std::array::from_fn(|_| every.clone()),
            inputs: vec![0],
            outputs: (1..=9).collect(),
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_part(key, Mill);
    let kind = r.block_entity_type("rolling_mill").blocks(&[BLOCK]).build();
    if let Err(e) = r.block_entity_part(&kind, Mill) {
        log::error!("the rolling mill's block entity was refused: {e:?}");
    }
    #[cfg(not(test))]
    if let Err(e) = create::api::kinetics::register_part(r, BLOCK, &kind, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let axis = create_kinetics::parse_axis(shaft_axis_name(facing))
            .unwrap_or(create::api::kinetics::Axis::Z);
        Some(
            create::api::kinetics::KineticPart::shaft(axis)
                .with_impact(ROLLING_MILL_STRESS_PER_RPM),
        )
    }) {
        log::error!("rolling_mill kinetic part registration refused: {e:?}");
    }
}

/// Rolling mill's shaft runs along its `facing` axis (`north`/`south` -> `z`, `east`/`west` -> `x`).
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn shaft_axis_name(facing: &str) -> &'static str {
    match facing {
        "east" | "west" => "x",
        _ => "z",
    }
}

/// Reads the recipes, tags resolved.
pub fn load(cx: &dyn ReloadContext) {
    let recipes = cx
        .recipes_of_type(RECIPES)
        .iter()
        .filter_map(|r| {
            let ingredient = r.json.get("ingredients")?.get(0)?.to_string();
            let inputs = cx.recipe_ingredient(&ingredient).ok()??;
            let result = r.json.get("results")?.get(0)?.to_string();
            Some(Recipe {
                inputs: inputs
                    .items
                    .iter()
                    .filter_map(|id| cx.item_key(&mod_api::Identifier::parse(id).ok()?))
                    .collect(),
                result: cx.recipe_result(&result).ok()??,
            })
        })
        .collect();
    LOADED.with_borrow_mut(|l| *l = recipes);
}

fn result_of(input: ItemKey) -> Option<ItemStack> {
    LOADED.with_borrow(|l| {
        l.iter()
            .find(|r| r.inputs.contains(&input))
            .map(|r| r.result.clone())
    })
}

/// `getProcessingSpeed`.
fn step(rpm: f32) -> i32 {
    ((rpm.abs() / 16.0) as i32).clamp(1, 512)
}

struct Mill;

#[mod_api::sunrise_part]
impl BlockPart for Mill {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let HostSide::Server(host) = host else {
            // The recipes are the server's; it says whether the item goes in.
            return None;
        };
        result_of(stack.item())?;
        let level = host.level(click.dimension.key().id())?;
        let mill = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        put_in(host, mill, player, click.hand, stack).then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            let level = host.level(event.click.dimension.key().id())?;
            let mill = host.block_entity(level, event.click.pos)?;
            let player = host.player(event.click.player)?;
            // What is done, else what waits.
            if !take_out(host, mill, player, OUTPUTS) {
                take_out(host, mill, player, INPUT..=INPUT);
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Mill {
    /// `RollingMillRenderer`: Create's shaft through the block, and the rollers' shaft a quarter
    /// block above it, both turning at the mill's speed.
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let facing = create_kinetics::state_property(host, event.state, "facing");
        let facing = facing.as_deref().unwrap_or("north");
        let Some(axis) = create_kinetics::TurnAxis::parse(shaft_axis_name(facing)) else {
            return;
        };
        let rpm = create_kinetics::client_rpm(host, event.pos);
        let draw = &mut *event.draw;
        let mut drew = create_kinetics::draw_shaft(host, draw, event.pos, axis, rpm);
        draw.push();
        draw.translate([0.0, 4.0 / 16.0, 0.0]);
        drew |= create_kinetics::draw_shaft(host, draw, event.pos, axis, rpm);
        draw.pop();
        if drew {
            create_kinetics::keep_unless_flashing(draw, event.pos);
        }
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == INPUT as usize && result_of(event.stack.item()).is_some())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((mill, pos, level, timer)) = event.subject.with_view(|v| {
            let timer = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(t)) => *t,
                _ => 0,
            };
            (v.handle(), v.position(), v.level(), timer)
        }) else {
            return;
        };
        let host = event.subject.host();
        let slot = |host: &dyn ServerHost, i| mill.item_slot(host, i).ok().flatten();
        if timer <= 0 && slot(host, INPUT).is_none() {
            return;
        }
        // `getSpeed`: the mill's own, signed; 0 (or no part yet) does nothing.
        let rpm = create_kinetics::speed(host, level, pos).unwrap_or(0.0);
        if rpm == 0.0 {
            return;
        }
        let input_stack = slot(host, INPUT);
        let recipe_result = input_stack.as_ref().and_then(|s| result_of(s.item()));
        if let Some(ref res) = recipe_result
            && !can_fit_output(host, mill, res)
        {
            return;
        }
        let left = if timer > 0 {
            let left = timer - step(rpm);
            if left <= 0 {
                roll(host, mill);
            }
            left.max(0)
        } else {
            let known = slot(host, INPUT).is_some_and(|s| result_of(s.item()).is_some());
            if known { DURATION } else { IDLE }
        };
        event
            .subject
            .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(left))));
    }
}

fn can_fit_output(host: &dyn ServerHost, mill: BlockEntityRef, result: &ItemStack) -> bool {
    let Ok(room) = OUTPUTS
        .map(|i| {
            Ok::<_, ()>(match mill.item_slot(host, i).map_err(drop)? {
                None => Some(0),
                Some(s) => same(&s, result).then(|| s.count()),
            })
        })
        .collect::<Result<Vec<_>, _>>()
    else {
        return false;
    };
    fit(&room, result.count(), limit(host, result)).is_some()
}

/// `process`: one of the input becomes the recipe's result, all of it or nothing.
fn roll(host: &mut dyn ServerHost, mill: BlockEntityRef) {
    let Some(input) = mill.item_slot(&*host, INPUT).ok().flatten() else {
        return;
    };
    let Some(result) = result_of(input.item()) else {
        return;
    };
    let rolled = host.transaction(|host, tx| -> Result<(), ()> {
        let mut room = Vec::new();
        for i in OUTPUTS {
            room.push(match mill.item_slot(&*host, i).map_err(drop)? {
                None => Some(0),
                Some(s) => same(&s, &result).then(|| s.count()),
            });
        }
        let counts = fit(&room, result.count(), limit(&*host, &result)).ok_or(())?;
        for (i, count) in OUTPUTS.zip(counts) {
            if let Some(count) = count {
                let mut stack = result.clone();
                stack.set_count(count).map_err(drop)?;
                set(host, tx, mill, i, Some(stack))?;
            }
        }
        set(host, tx, mill, INPUT, input.shrink(1))
    });
    if rolled.is_ok() {
        // Comparators and the chunk.
        let _ = mill.set_changed(host);
    }
}

/// `insertItemStacked`: what each slot comes to hold when `add` more go in, onto the same item
/// first and then into empty slots, or `None` when they don't all fit. A slot is its count of the
/// item, or `None` when it holds another.
fn fit(slots: &[Option<u32>], mut add: u32, limit: u32) -> Option<Vec<Option<u32>>> {
    let mut now = vec![None; slots.len()];
    for empty in [false, true] {
        for (slot, now) in slots.iter().zip(&mut now) {
            if let Some(has) = *slot
                && (has == 0) == empty
            {
                let put = add.min(limit.saturating_sub(has));
                if put > 0 {
                    *now = Some(has + put);
                    add -= put;
                }
            }
        }
    }
    (add == 0).then_some(now)
}

/// A write that must change the slot: one that didn't aborts the transaction.
fn set(
    host: &mut dyn ServerHost,
    tx: &TransactionContext,
    mill: BlockEntityRef,
    slot: u32,
    stack: Option<ItemStack>,
) -> Result<(), ()> {
    match mill.set_item_slot(host, tx, slot, stack) {
        Ok(true) => Ok(()),
        _ => Err(()),
    }
}

fn limit(host: &dyn ServerHost, stack: &ItemStack) -> u32 {
    host.max_stack_size(stack.item()).unwrap_or(64)
}

fn same(a: &ItemStack, b: &ItemStack) -> bool {
    mod_api::ItemResource::of(a).matches(b)
}

/// The held stack into the input slot, as much as fits.
fn put_in(
    host: &mut dyn ServerHost,
    mill: BlockEntityRef,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let creative = player.is_creative(&*host) == Some(true);
    host.transaction(|host, tx| -> Result<(), ()> {
        let held = mill.item_slot(&*host, INPUT).map_err(drop)?;
        if held.as_ref().is_some_and(|h| !same(h, stack)) {
            return Err(());
        }
        let has = held.map_or(0, |h| h.count());
        let add = stack.count().min(limit(&*host, stack).saturating_sub(has));
        if add == 0 {
            return Err(());
        }
        let mut now = stack.clone();
        now.set_count(has + add).map_err(drop)?;
        set(host, tx, mill, INPUT, Some(now))?;
        if !creative && living.set_hand_item(host, hand, stack.clone().shrink(add)) != Ok(true) {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

/// Every stack of `slots` to the player; true when there was one.
fn take_out(
    host: &mut dyn ServerHost,
    mill: BlockEntityRef,
    player: PlayerRef,
    slots: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut any = false;
    for i in slots {
        let taken = host.transaction(|host, tx| -> Result<(), ()> {
            let stack = mill.item_slot(&*host, i).map_err(drop)?.ok_or(())?;
            set(host, tx, mill, i, None)?;
            // What can't reach the player stays in the mill.
            match player.give_stack(host, stack) {
                Ok(None) => Ok(()),
                _ => Err(()),
            }
        });
        any |= taken.is_ok();
    }
    any
}

#[cfg(test)]
mod tests {
    use super::{fit, shaft_axis_name, step};

    #[test]
    fn the_mill_works_at_the_shafts_speed() {
        assert_eq!((step(8.0), step(-64.0), step(256.0)), (1, 4, 16));
    }

    #[test]
    fn shaft_axis_aligns_with_facing() {
        assert_eq!(shaft_axis_name("north"), "z");
        assert_eq!(shaft_axis_name("south"), "z");
        assert_eq!(shaft_axis_name("east"), "x");
        assert_eq!(shaft_axis_name("west"), "x");
    }

    #[test]
    fn a_result_goes_onto_its_item_then_into_empty_slots_or_not_at_all() {
        // Another item, 63 of it, empty.
        let slots = [None, Some(63), Some(0)];
        assert_eq!(fit(&slots, 2, 64), Some(vec![None, Some(64), Some(1)]));
        assert_eq!(fit(&slots[..2], 2, 64), None, "nothing is cut off");

        // Slot 0 is full (64 of a different item -> None), slots 1..9 are empty -> must NOT stall!
        let full_first = [
            None,
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
            Some(0),
        ];
        assert_eq!(
            fit(&full_first, 1, 64),
            Some(vec![None, Some(1), None, None, None, None, None, None, None])
        );
    }
}
