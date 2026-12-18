//! Mechanical Grindstone (`MechanicalGrindstoneBlockEntity`):
//! - 1 input slot + 9 output slots exposed via Sunrise's `ModContainer` (works with hand, hoppers,
//!   and Create funnels, chutes, and mechanical arms).
//! - Runs at the speed of an adjacent turning Create shaft.
//! - Processes `create_enchantment_industry:grinding` (yielding liquid XP into `XP` store) AND
//!   `create:sandpaper_polishing` item recipes, AND disenchants enchanted items (stripping
//!   `minecraft:enchantments` and storing liquid XP).

use crate::{MACHINE_XP_CAP_MB, XP, create_kinetics};
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart, CanPlaceItemEvent, Compound,
    Hand, HostSide, HostTransaction, Identifier, InteractionResult, ItemKey, ItemResource,
    ItemStack, LevelRef, ModContainer, ModFluidTanks, PlayerRef, Registrar, ReloadContext,
    ServerHost, Tag, UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashSet;

pub const BLOCK: &str = "create_enchantment_industry:mechanical_grindstone";
const INPUT: u32 = 0;
const OUTPUTS: std::ops::RangeInclusive<u32> = 1..=9;
const DURATION: i32 = 50;
const TIMER: &str = "Timer";

struct GrindRecipe {
    inputs: HashSet<ItemKey>,
    item_result: Option<ItemStack>,
    xp_mb: u32,
    duration: i32,
}

thread_local! {
    static RECIPES: RefCell<Vec<GrindRecipe>> = const { RefCell::new(Vec::new()) };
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
    let mut ft = ModFluidTanks::default();
    ft.tanks = vec![MACHINE_XP_CAP_MB as i32];
    ft.faces = std::array::from_fn(|_| vec![0]);
    ft.inputs = vec![0];
    ft.outputs = vec![0];
    r.block_fluids(&key, ft);
    let be = r
        .block_entity_type("mechanical_grindstone")
        .blocks(&[BLOCK])
        .build();
    let _ = r.block_entity_part(&be, Grindstone);
    #[cfg(not(test))]
    {
        use create::api::kinetics::{Axis, KineticPart, register_part};
        let _ = register_part(r, BLOCK, &be, |q| {
            let axis = q
                .property("axis")
                .and_then(create_kinetics::parse_axis)
                .unwrap_or(Axis::Y);
            Some(KineticPart::shaft(axis).with_impact(4.0))
        });
    }
}

pub fn load(cx: &dyn ReloadContext) {
    let mut loaded = Vec::new();
    for recipe_type in [
        "create_enchantment_industry:grinding",
        "create:sandpaper_polishing",
    ] {
        for r in cx.recipes_of_type(recipe_type).iter() {
            let Some(ing) = r.json.get("ingredients").and_then(|a| a.get(0)) else {
                continue;
            };
            let Ok(Some(resolved)) = cx.recipe_ingredient(&ing.to_string()) else {
                continue;
            };
            let inputs: HashSet<ItemKey> = resolved
                .items
                .iter()
                .filter_map(|id| cx.item_key(&Identifier::parse(id).ok()?))
                .collect();
            if inputs.is_empty() {
                continue;
            }
            let mut item_result = None;
            let mut xp_mb = 0u32;
            if let Some(arr) = r.json.get("results").and_then(|v| v.as_array()) {
                for res in arr {
                    let id = res.get("id").and_then(|v| v.as_str()).unwrap_or("");
                    if id == "create_enchantment_industry:experience" {
                        xp_mb += res.get("amount").and_then(|v| v.as_u64()).unwrap_or(3) as u32;
                    } else if item_result.is_none()
                        && let Ok(Some(st)) = cx.recipe_result(&res.to_string())
                    {
                        item_result = Some(st);
                    }
                }
            }
            let default_dur = if recipe_type == "create_enchantment_industry:grinding" {
                100
            } else {
                DURATION
            };
            let duration = r
                .json
                .get("processing_time")
                .and_then(|v| v.as_i64())
                .map_or(default_dur, |v| (v as i32).max(1));
            if item_result.is_some() || xp_mb > 0 {
                loaded.push(GrindRecipe {
                    inputs,
                    item_result,
                    xp_mb,
                    duration,
                });
            }
        }
    }
    RECIPES.with_borrow_mut(|r| *r = loaded);
}

fn find_recipe(item: ItemKey) -> Option<(Option<ItemStack>, u32, i32)> {
    RECIPES.with_borrow(|list| {
        list.iter()
            .find(|r| r.inputs.contains(&item))
            .map(|r| (r.item_result.clone(), r.xp_mb, r.duration))
    })
}

/// Extract total enchantment level sum from `minecraft:enchantments` or `minecraft:stored_enchantments`.
pub fn enchantment_xp_value(stack: &ItemStack) -> u32 {
    let Some(comps) = stack.components() else {
        return 0;
    };
    let nbt = comps.as_nbt();
    let mut levels = 0u32;
    for key in ["minecraft:enchantments", "minecraft:stored_enchantments"] {
        if let Some(Tag::Compound(c)) = nbt.get(&key.into()) {
            let map = match c.get(&"levels".into()) {
                Some(Tag::Compound(inner)) => inner,
                _ => c,
            };
            for (_, v) in map.iter() {
                if let Tag::Int(lvl) = v {
                    levels += (*lvl).max(0) as u32;
                }
            }
        }
    }
    // ~15 XP per enchantment level (matches vanilla/CEI grindstone payout range).
    levels * 15
}

pub fn stripped_enchantment_patch() -> Compound {
    Compound::from([
        (
            "!minecraft:enchantments".into(),
            Tag::Compound(Compound::new()),
        ),
        (
            "!minecraft:stored_enchantments".into(),
            Tag::Compound(Compound::new()),
        ),
    ])
}

pub fn strip_enchantments(host: &dyn ServerHost, stack: &ItemStack) -> Option<ItemStack> {
    let id = stack.item().id(host)?;
    let patch = stripped_enchantment_patch();
    if id == "minecraft:enchanted_book" {
        let key = host.item_key(&Identifier::parse("minecraft:book").ok()?)?;
        let mut clean = ItemStack::new(key, 1)?;
        if let Some(comps) = stack.components() {
            let _ = clean.apply_components(comps.as_nbt());
        }
        let _ = clean.apply_components(&patch);
        Some(clean)
    } else {
        // Clone original stack so durability damage and all unrelated components are preserved.
        let mut clean = stack.clone();
        let _ = clean.set_count(1);
        let _ = clean.apply_components(&patch);
        Some(clean)
    }
}

fn step(rpm: f32) -> i32 {
    let abs = rpm.abs();
    if abs < 1.0 {
        0
    } else {
        ((abs / 24.0) as i32).clamp(1, 128)
    }
}

struct Grindstone;

#[mod_api::sunrise_part]
impl BlockPart for Grindstone {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let stack = click.stack?;
        let accept = find_recipe(stack.item()).is_some() || enchantment_xp_value(stack) > 0;
        if !accept {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        put_in(host, be, player, click.hand, stack).then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            let level = host.level(event.click.dimension.key().id())?;
            let be = host.block_entity(level, event.click.pos)?;
            let player = host.player(event.click.player)?;
            if !take_out(host, be, player, OUTPUTS) {
                take_out(host, be, player, INPUT..=INPUT);
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Grindstone {
    fn block_entity_on_load(&self, event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
        crate::attach_xp_tank(event);
    }

    /// `KineticBlockEntityRenderer`: the grindstone's own model turning about its axis (the chunk
    /// doesn't draw it: `ENTITYBLOCK_ANIMATED`).
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let axis = create_kinetics::state_axis(host, event.state).unwrap_or(create_kinetics::TurnAxis::Y);
        let rpm = create_kinetics::client_rpm(host, event.pos);
        let draw = &mut *event.draw;
        if create_kinetics::draw_own_turning(host, draw, event.pos, event.state, axis, false, rpm) {
            create_kinetics::keep_unless_flashing(draw, event.pos);
        }
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(
            event.slot == INPUT as usize
                && (find_recipe(event.stack.item()).is_some()
                    || enchantment_xp_value(event.stack) > 0),
        )
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((be, pos, level, timer)) = event.subject.with_view(|v| {
            let timer = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(t)) => *t,
                _ => 0,
            };
            (v.handle(), v.position(), v.level(), timer)
        }) else {
            return;
        };
        let host = event.subject.host();
        let input = be.item_slot(&*host, INPUT).ok().flatten();
        if timer <= 0 && input.is_none() {
            return;
        }
        let rpm = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
        let inc = step(rpm);
        if inc <= 0 {
            return;
        }
        let left = if timer > 0 {
            let next = timer - inc;
            if next <= 0 {
                grind_one(host, be, level, pos);
            }
            next.max(0)
        } else if let Some(ref s) = input {
            if let Some((_, _, dur)) = find_recipe(s.item()) {
                dur
            } else if enchantment_xp_value(s) > 0 {
                DURATION
            } else {
                0
            }
        } else {
            0
        };
        event
            .subject
            .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(left))));
    }
}

fn grind_one(host: &mut dyn ServerHost, be: BlockEntityRef, level: LevelRef, pos: [i32; 3]) {
    let Some(input) = be.item_slot(&*host, INPUT).ok().flatten() else {
        return;
    };
    let (result_stack, xp_mb) = if let Some((out, xp, _)) = find_recipe(input.item()) {
        (out, xp)
    } else {
        let xp = enchantment_xp_value(&input);
        if xp == 0 {
            return;
        }
        (strip_enchantments(&*host, &input), xp)
    };

    let done = host.transaction(|host, tx| -> Result<(), ()> {
        if let Some(ref out) = result_stack {
            let mut room = Vec::new();
            for i in OUTPUTS {
                room.push(match be.item_slot(&*host, i).map_err(drop)? {
                    None => Some(0),
                    Some(s) => ItemResource::of(&s).matches(out).then(|| s.count()),
                });
            }
            let lim = host.max_stack_size(out.item()).unwrap_or(64);
            let counts = fit(&room, out.count(), lim).ok_or(())?;
            for (i, count) in OUTPUTS.zip(counts) {
                if let Some(count) = count {
                    let mut st = out.clone();
                    st.set_count(count).map_err(drop)?;
                    if be.set_item_slot(host, tx, i, Some(st)) != Ok(true) {
                        return Err(());
                    }
                }
            }
        }
        if be.set_item_slot(host, tx, INPUT, input.shrink(1)) != Ok(true) {
            return Err(());
        }
        Ok(())
    });

    if done.is_ok() {
        if xp_mb > 0
            && let Some(dim) = level.dimension().id(&*host).map(str::to_owned)
        {
            XP.with_borrow_mut(|s| {
                s.deposit(&dim, pos, xp_mb, MACHINE_XP_CAP_MB);
            });
        }
        let _ = be.set_changed(host);
    }
}

fn fit(slots: &[Option<u32>], mut add: u32, limit: u32) -> Option<Vec<Option<u32>>> {
    let mut now = vec![None; slots.len()];
    for empty in [false, true] {
        for (slot, dst) in slots.iter().zip(&mut now) {
            if let Some(has) = *slot
                && (has == 0) == empty
            {
                let put = add.min(limit.saturating_sub(has));
                if put > 0 {
                    *dst = Some(has + put);
                    add -= put;
                }
            }
        }
    }
    (add == 0).then_some(now)
}

fn put_in(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let creative = player.is_creative(&*host) == Some(true);
    let lim = host.max_stack_size(stack.item()).unwrap_or(64);
    host.transaction(|host, tx| -> Result<(), ()> {
        let held = be.item_slot(&*host, INPUT).map_err(drop)?;
        if held
            .as_ref()
            .is_some_and(|h| !ItemResource::of(h).matches(stack))
        {
            return Err(());
        }
        let has = held.map_or(0, |h| h.count());
        let add = stack.count().min(lim.saturating_sub(has));
        if add == 0 {
            return Err(());
        }
        let mut now = stack.clone();
        now.set_count(has + add).map_err(drop)?;
        if be.set_item_slot(host, tx, INPUT, Some(now)) != Ok(true) {
            return Err(());
        }
        if !creative && living.set_hand_item(host, hand, stack.clone().shrink(add)) != Ok(true) {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

fn take_out(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    player: PlayerRef,
    slots: std::ops::RangeInclusive<u32>,
) -> bool {
    let mut any = false;
    for i in slots {
        let taken = host.transaction(|host, tx| -> Result<(), ()> {
            let stack = be.item_slot(&*host, i).map_err(drop)?.ok_or(())?;
            if be.set_item_slot(host, tx, i, None) != Ok(true) {
                return Err(());
            }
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
    use super::*;

    #[test]
    fn grindstone_step_and_slot_fitting() {
        assert_eq!(step(0.0), 0);
        assert_eq!(step(16.0), 1);
        assert_eq!(step(48.0), 2);
        assert_eq!(step(256.0), 10);
        assert_eq!(fit(&[None, Some(63), Some(0)], 2, 64), Some(vec![None, Some(64), Some(1)]));
    }

    #[test]
    fn strip_enchantment_patch_only_removes_enchantment_components() {
        let patch = stripped_enchantment_patch();
        assert!(patch.contains_key(&"!minecraft:enchantments".into()));
        assert!(patch.contains_key(&"!minecraft:stored_enchantments".into()));
        assert!(!patch.contains_key(&"!minecraft:damage".into()));
        assert!(!patch.contains_key(&"!minecraft:custom_name".into()));
        assert_eq!(patch.len(), 2);
    }
}
