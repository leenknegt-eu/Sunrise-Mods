//! Smart Hopper (`dndesires:smart_hopper`) & Hydraulic Press (`dndesires:hydraulic_press`):
//! - Smart Hopper: 5-slot Sunrise `ModContainer` (compatible with hoppers and Create funnels,
//!   chutes, and arms) that actively pulls items from the container above and pushes into the
//!   container in its facing direction every 4 ticks via Sunrise's `ITEMS` capability.
//! - Hydraulic Press: 10-slot Sunrise `ModContainer` (1 input + 9 outputs) running
//!   `dndesires:hydraulic_compacting` and `create:pressing` recipes at the speed of an adjacent
//!   turning Create shaft.

use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart, CanPlaceItemEvent, Direction,
    Hand, HostBlockStates, HostSide, HostTransaction, ITEMS, Identifier, InteractionResult,
    ItemKey, ItemResource, ItemStack, LevelRef, ModContainer, PlayerRef, Registrar, ReloadContext,
    ResourceHandler, ServerHost, Tag, UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashSet;

pub const SMART_HOPPER: &str = "dndesires:smart_hopper";
pub const HYDRAULIC_PRESS: &str = "dndesires:hydraulic_press";
const INPUT: u32 = 0;
const OUTPUTS: std::ops::RangeInclusive<u32> = 1..=9;
const DURATION: i32 = 80;
const TIMER: &str = "Timer";

struct PressRecipe {
    inputs: HashSet<ItemKey>,
    result: ItemStack,
}

thread_local! {
    static PRESS_RECIPES: RefCell<Vec<PressRecipe>> = const { RefCell::new(Vec::new()) };
}

pub fn register(r: &mut dyn Registrar) {
    // 1. Smart Hopper: 5 slots.
    let hop_key = r.block_key(SMART_HOPPER);
    let hslots: Vec<usize> = (0..5).collect();
    r.block_container(
        &hop_key,
        ModContainer {
            slots: 5,
            faces: std::array::from_fn(|_| hslots.clone()),
            inputs: hslots.clone(),
            outputs: hslots,
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    let hop_be = r
        .block_entity_type("smart_hopper")
        .blocks(&[SMART_HOPPER])
        .build();
    let _ = r.block_entity_part(&hop_be, SmartHopperPart);

    // 2. Hydraulic Press: 1 input + 9 output slots.
    let press_key = r.block_key(HYDRAULIC_PRESS);
    let pslots: Vec<usize> = (0..=9).collect();
    r.block_container(
        &press_key,
        ModContainer {
            slots: 10,
            faces: std::array::from_fn(|_| pslots.clone()),
            inputs: vec![0],
            outputs: (1..=9).collect(),
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    r.block_part(press_key, HydraulicPressPart);
    let press_be = r
        .block_entity_type("hydraulic_press")
        .blocks(&[HYDRAULIC_PRESS])
        .build();
    let _ = r.block_entity_part(&press_be, HydraulicPressPart);
}

pub fn load(cx: &dyn ReloadContext) {
    let mut loaded = Vec::new();
    for ty in ["dndesires:hydraulic_compacting", "create:pressing"] {
        for r in cx.recipes_of_type(ty).iter() {
            let Some(ing) = r.json.get("ingredients").and_then(|a| a.get(0)) else {
                continue;
            };
            let Ok(Some(resolved)) = cx.recipe_ingredient(&ing.to_string()) else {
                continue;
            };
            let Some(res) = r.json.get("results").and_then(|a| a.get(0)) else {
                continue;
            };
            let Ok(Some(result)) = cx.recipe_result(&res.to_string()) else {
                continue;
            };
            let inputs: HashSet<ItemKey> = resolved
                .items
                .iter()
                .filter_map(|id| cx.item_key(&Identifier::parse(id).ok()?))
                .collect();
            if !inputs.is_empty() {
                loaded.push(PressRecipe { inputs, result });
            }
        }
    }
    PRESS_RECIPES.with_borrow_mut(|l| *l = loaded);
}

fn find_press(item: ItemKey) -> Option<ItemStack> {
    PRESS_RECIPES.with_borrow(|l| {
        l.iter()
            .find(|r| r.inputs.contains(&item))
            .map(|r| r.result.clone())
    })
}

struct SmartHopperPart;

#[mod_api::sunrise_part]
impl BlockPart for SmartHopperPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for SmartHopperPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, tick)) = event.subject.with_view(|v| {
            let t = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.position(), v.level(), t)
        }) else {
            return;
        };
        if tick > 0 {
            event
                .subject
                .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(tick - 1))));
            return;
        }
        let host = event.subject.host();
        // Pull up to 16 items from container above into self.
        let above = [pos[0], pos[1] + 1, pos[2]];
        if let (Some(src), Some(dst)) = (
            level.capability(host, &ITEMS, above, Some(Direction::Down)),
            level.capability(host, &ITEMS, pos, Some(Direction::Up)),
        ) {
            transfer_items(host, &src, &dst, 16);
        }
        // Push up to 16 items from self into container in facing direction (default Down).
        let facing = level
            .block_state(&*host, pos)
            .and_then(|s| {
                let facts = host.block_states();
                s.property(&facts, "facing").ok().flatten().map(str::to_owned)
            })
            .unwrap_or_else(|| "down".to_owned());
        let (offset, dst_side) = match facing.as_str() {
            "north" => ([0, 0, -1], Direction::South),
            "south" => ([0, 0, 1], Direction::North),
            "west" => ([-1, 0, 0], Direction::East),
            "east" => ([1, 0, 0], Direction::West),
            _ => ([0, -1, 0], Direction::Up),
        };
        let target = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if let (Some(src), Some(dst)) = (
            level.capability(host, &ITEMS, pos, None),
            level.capability(host, &ITEMS, target, Some(dst_side)),
        ) {
            transfer_items(host, &src, &dst, 16);
        }
        event
            .subject
            .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(4))));
    }
}

fn transfer_items(
    host: &mut dyn ServerHost,
    src: &mod_api::Capability<dyn ResourceHandler<ItemResource>>,
    dst: &mod_api::Capability<dyn ResourceHandler<ItemResource>>,
    max: u32,
) {
    let slots = src.size(host);
    for slot in 0..slots {
        let amt = src.amount(host, slot);
        if amt == 0 {
            continue;
        }
        let Some(res) = src.resource(host, slot) else {
            continue;
        };
        let want = amt.min(max);
        let moved = host.transaction(|host, tx| -> Result<u32, ()> {
            let taken = src.extract(host, tx, &res, want).map_err(drop)?;
            if taken == 0 {
                return Err(());
            }
            let put = dst.insert(host, tx, &res, taken).map_err(drop)?;
            if put == taken {
                Ok(put)
            } else {
                Err(())
            }
        });
        if moved.is_ok() {
            return;
        }
    }
}

struct HydraulicPressPart;

#[mod_api::sunrise_part]
impl BlockPart for HydraulicPressPart {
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
        find_press(stack.item())?;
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
impl BlockEntityPart for HydraulicPressPart {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == INPUT as usize && find_press(event.stack.item()).is_some())
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((be, pos, level, timer)) = event.subject.with_view(|v| {
            let t = match v.nbt().get(&TIMER.into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            (v.handle(), v.position(), v.level(), t)
        }) else {
            return;
        };
        let host = event.subject.host();
        let input = be.item_slot(&*host, INPUT).ok().flatten();
        if timer <= 0 && input.is_none() {
            return;
        }
        let rpm = sample_adjacent_create_rpm(&*host, level, pos);
        if rpm < 1.0 {
            return;
        }
        let step = ((rpm / 16.0) as i32).clamp(1, 64);
        let left = if timer > 0 {
            let next = timer - step;
            if next <= 0 {
                press_one(host, be);
            }
            next.max(0)
        } else if input.as_ref().is_some_and(|s| find_press(s.item()).is_some()) {
            DURATION
        } else {
            0
        };
        event
            .subject
            .with_view(|mut v| v.set_nbt(TIMER.into(), Some(Tag::Int(left))));
    }
}

fn press_one(host: &mut dyn ServerHost, be: BlockEntityRef) {
    let Some(input) = be.item_slot(&*host, INPUT).ok().flatten() else {
        return;
    };
    let Some(result) = find_press(input.item()) else {
        return;
    };
    let ok = host.transaction(|host, tx| -> Result<(), ()> {
        let mut room = Vec::new();
        for i in OUTPUTS {
            room.push(match be.item_slot(&*host, i).map_err(drop)? {
                None => Some(0),
                Some(s) => ItemResource::of(&s).matches(&result).then(|| s.count()),
            });
        }
        let lim = host.max_stack_size(result.item()).unwrap_or(64);
        let counts = fit(&room, result.count(), lim).ok_or(())?;
        for (i, count) in OUTPUTS.zip(counts) {
            if let Some(count) = count {
                let mut st = result.clone();
                st.set_count(count).map_err(drop)?;
                if be.set_item_slot(host, tx, i, Some(st)) != Ok(true) {
                    return Err(());
                }
            }
        }
        if be.set_item_slot(host, tx, INPUT, input.shrink(1)) != Ok(true) {
            return Err(());
        }
        Ok(())
    });
    if ok.is_ok() {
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

fn sample_adjacent_create_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0_f32;
    for [dx, dy, dz] in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if let Some(tag) = host.block_entity(level, nb).and_then(|be| be.data(host)) {
            if let Some(Tag::Float(bits)) = tag.get(&"Theory".into()) {
                best = best.max(f32::from_bits(*bits).abs());
            } else if let Some(Tag::List(speeds)) = tag.get(&"Speeds".into())
                && let Some(Tag::Float(bits)) = speeds.first()
            {
                best = best.max(f32::from_bits(*bits).abs());
            }
        }
    }
    best
}
