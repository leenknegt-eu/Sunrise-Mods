//! Smart Hopper (`dndesires:smart_hopper`) & Hydraulic Press (`dndesires:hydraulic_press`):
//! - Smart Hopper: 5-slot Sunrise `ModContainer` (compatible with hoppers and Create funnels,
//!   chutes, and arms) that actively pulls items from the container above and pushes into the
//!   container in its facing direction every 4 ticks via Sunrise's `ITEMS` capability.
//! - Hydraulic Press: 10-slot Sunrise `ModContainer` (1 input + 9 outputs) running
//!   `dndesires:hydraulic_compacting` and `create:pressing` recipes at the speed of an adjacent
//!   turning Create shaft.

use crate::create_kinetics;
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityTickEvent, BlockPart, CanPlaceItemEvent, Compound,
    Direction, Hand, HostBlockStates, HostSide, HostTransaction, ITEMS, Identifier,
    InteractionResult, ItemKey, ItemResource, ItemStack, LevelRef, ModContainer, ModFluidTanks,
    PlayerRef, Registrar, ReloadContext, ResourceHandler, ServerHost, Tag, UseItemOnEvent,
    UseWithoutItemEvent,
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

    // 3. Fluid Hatch (`FLUIDS` capability for Create pumps/pipes).
    let fh_key = r.block_key("dndesires:fluid_hatch");
    let mut fh_cfg = ModFluidTanks::default();
    fh_cfg.tanks = vec![4_000];
    fh_cfg.faces = std::array::from_fn(|_| vec![0]);
    fh_cfg.inputs = vec![0];
    fh_cfg.outputs = vec![0];
    r.block_fluids(&fh_key, fh_cfg);
    let _ = r
        .block_entity_type("fluid_hatch")
        .blocks(&["dndesires:fluid_hatch"])
        .build();

    // 4. PR2 Kinetic blocks (`cog_crank`, `large_cog_crank`, `creative_gear_motor`, `industrial_fan`,
    //    `inverse_gearshift`, `omni_gearbox`, `omni_speed_controller`, `powered_flywheel`,
    //    `stirling_engine`, `multimeter`, `gold_mixer`).
    let kin_be = r
        .block_entity_type("dndesires_kinetic")
        .blocks(&KINETIC_BLOCKS)
        .build();
    let _ = r.block_entity_part(&kin_be, KineticMachinePart);

    #[cfg(not(test))]
    register_kinetic_parts(r, &press_be, &kin_be);
}

pub const KINETIC_BLOCKS: [&str; 11] = [
    "dndesires:cog_crank",
    "dndesires:large_cog_crank",
    "dndesires:creative_gear_motor",
    "dndesires:industrial_fan",
    "dndesires:inverse_gearshift",
    "dndesires:omni_gearbox",
    "dndesires:omni_speed_controller",
    "dndesires:powered_flywheel",
    "dndesires:stirling_engine",
    "dndesires:multimeter",
    "dndesires:gold_mixer",
];

struct KineticMachinePart;

#[mod_api::sunrise_part]
impl BlockPart for KineticMachinePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for KineticMachinePart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, crank_ticks, stirling_on)) = event.subject.with_view(|v| {
            let ct = match v.nbt().get(&"CrankTicks".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            let st = matches!(v.nbt().get(&"StirlingOn".into()), Some(Tag::Byte(b)) if *b != 0);
            (v.position(), v.level(), ct, st)
        }) else {
            return;
        };
        let block_id = {
            let host = event.subject.host();
            let Some(block_id) = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host).map(str::to_owned))
            else {
                return;
            };
            block_id
        };

        if matches!(
            block_id.as_str(),
            "dndesires:cog_crank" | "dndesires:large_cog_crank"
        ) && crank_ticks > 0
        {
            let next = crank_ticks - 1;
            event
                .subject
                .with_view(|mut v| v.set_nbt("CrankTicks".into(), Some(Tag::Int(next))));
            if next == 0 {
                let host = event.subject.host();
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        if block_id == "dndesires:stirling_engine" {
            let heated = {
                let host = event.subject.host();
                has_adjacent_heat(&*host, level, pos)
            };
            if heated != stirling_on {
                event.subject.with_view(|mut v| {
                    v.set_nbt(
                        "StirlingOn".into(),
                        Some(Tag::Byte(if heated { 1 } else { 0 })),
                    );
                });
                let host = event.subject.host();
                let _ = create_kinetics::refresh(host, level, pos);
            }
        }
    }
}

fn has_adjacent_heat(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    for [dx, dy, dz] in [
        [1, 0, 0],
        [-1, 0, 0],
        [0, 1, 0],
        [0, -1, 0],
        [0, 0, 1],
        [0, 0, -1],
    ] {
        let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
        if level
            .block_state(host, nb)
            .and_then(|s| s.block().id(host))
            .is_some_and(|id| {
                matches!(
                    id,
                    "minecraft:fire"
                        | "minecraft:soul_fire"
                        | "minecraft:campfire"
                        | "minecraft:soul_campfire"
                        | "minecraft:lava"
                        | "minecraft:magma_block"
                        | "create:blaze_burner"
                        | "createdieselgenerators:burner"
                        | "createaddition:liquid_blaze_burner"
                        | "create_new_age:heater"
                )
            })
        {
            return true;
        }
    }
    false
}

pub fn crank_click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let _ = be.merge_data(host, Compound::from([("CrankTicks".into(), Tag::Int(10))]));
    create_kinetics::refresh(host, level, pos)
}

pub fn cycle_creative_motor(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sneaking: bool,
) -> Option<i32> {
    let be = host.block_entity(level, pos)?;
    let cur = be
        .data(&*host)
        .and_then(|d| match d.get(&"TargetRpm".into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        })
        .unwrap_or(16);
    let next = (cur + if sneaking { -16 } else { 16 }).clamp(-256, 256);
    let _ = be.merge_data(host, Compound::from([("TargetRpm".into(), Tag::Int(next))]));
    let _ = create_kinetics::refresh(host, level, pos);
    Some(next)
}

#[cfg(not(test))]
fn register_kinetic_parts(
    r: &mut dyn Registrar,
    press_be: &mod_api::BlockEntityTypeKey,
    kin_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, Cog, KineticPart, Rotation, register_part};

    let _ = register_part(r, HYDRAULIC_PRESS, press_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let axis = create_kinetics::horizontal_perpendicular_axis(facing);
        Some(KineticPart::shaft(axis).with_impact(8.0))
    });

    let _ = register_part(r, "dndesires:cog_crank", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::shaft(axis).with_cog(Cog::Small);
        Some(if active { part.generating(32.0, 8.0) } else { part })
    });

    let _ = register_part(r, "dndesires:large_cog_crank", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::shaft(axis).with_cog(Cog::Large);
        Some(if active { part.generating(32.0, 8.0) } else { part })
    });

    let _ = register_part(r, "dndesires:creative_gear_motor", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(Direction::North);
        let rpm = match q.data.get(&"TargetRpm".into()) {
            Some(Tag::Int(n)) => *n as f32,
            _ => 16.0,
        };
        Some(KineticPart::half(face).generating(rpm, 16_384.0))
    });

    let _ = register_part(r, "dndesires:industrial_fan", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(Direction::North);
        Some(KineticPart::half(create_kinetics::opposite(face)).with_impact(2.0))
    });

    let _ = register_part(r, "dndesires:inverse_gearshift", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis).with_rotation(Rotation::Split(-1.0)))
    });

    let _ = register_part(r, "dndesires:omni_gearbox", kin_be, |q| {
        let mut p = KineticPart::gearbox(Axis::Y);
        p.shafts = [
            q.property("bottom_shaft") == Some("true"),
            q.property("top_shaft") == Some("true"),
            q.property("north_shaft") == Some("true"),
            q.property("south_shaft") == Some("true"),
            q.property("west_shaft") == Some("true"),
            q.property("east_shaft") == Some("true"),
        ];
        Some(p)
    });

    for id in [
        "dndesires:omni_speed_controller",
        "dndesires:powered_flywheel",
    ] {
        let _ = register_part(r, id, kin_be, |q| {
            let axis = q
                .property("axis")
                .and_then(create_kinetics::parse_axis)
                .unwrap_or(Axis::X);
            Some(KineticPart::shaft(axis))
        });
    }

    let _ = register_part(r, "dndesires:stirling_engine", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(Direction::North);
        let on = matches!(q.data.get(&"StirlingOn".into()), Some(Tag::Byte(b)) if *b != 0);
        let part = KineticPart::half(face);
        Some(if on { part.generating(16.0, 32.0) } else { part })
    });

    let _ = register_part(r, "dndesires:multimeter", kin_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let axis = create_kinetics::horizontal_perpendicular_axis(facing);
        Some(KineticPart::shaft(axis))
    });

    let _ = register_part(r, "dndesires:gold_mixer", kin_be, |_| {
        Some(KineticPart::shaft(Axis::Y).with_cog(Cog::Small).with_impact(4.0))
    });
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
        let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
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
