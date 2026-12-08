//! Create: Steam 'n' Rails native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Pure game logic lives in [`engine`] (unit-tested with `cargo test`); this crate root wires
//! Sunrise's `mod_api` hooks for locometal painting & brushes, locometal flywheels (Create kinetics),
//! hand-openable metal doors/trapdoors, fuel tanks (`FLUIDS`), copycat headstocks, variant
//! smokestack/headstock/coupler placement, wrench state cycling, redstone-gated diesel smokestacks,
//! track coupler mode switching, track switches, and conductor whistles.

mod create_kinetics;
mod engine;
mod held;
mod placement;
mod saved;

use engine::{
    FLYWHEEL_BLOCKS, SMOKESTACK_BLOCKS, SwitchDirection, all_locometal_door_ids,
    all_locometal_trapdoor_ids, brush_paint_color, pitcher_item_for_color, repaint_locometal,
    repaint_locometal_color, resolve_variant_item, rotate_axis_around_face, smokestack_smoke,
    split_palette_block, vanilla_dye_color, wrench_action,
};
use mod_api::{
    self, AnimateTickEvent, BlockChangedEvent, BlockEntityPart, BlockEntityUpdateTagEvent,
    BlockPart, BlockState, BlockUpdateFlags, ClientHost, Compound, Direction, FLUIDS, Flow,
    FluidResource, FluidStack, Hand, Hooks, Host, HostBlockStates, HostSide, HostTransaction,
    InteractionResult, LevelHost, LevelRef, LevelTickPostEvent, LevelWriteHost,
    LightEmissionEvent, ModFluidTanks, NeighborChangedEvent, OnPlaceEvent, ParticleKey,
    ParticleOptions, PlayerRef, Registrar, RegistrationContext, ResourceHandler,
    RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag, Text, UseItemOnEvent,
    UseWithoutItemEvent, fluid_util,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

const MATERIAL_TAG: &str = "Material";
const FUEL_TANK_CAPACITY_MB: i32 = 8_000;

static SMOKE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

thread_local! {
    /// Per-dimension switch direction state for Andesite & Brass track switches.
    static SWITCH_STATES: RefCell<HashMap<(String, [i32; 3]), SwitchDirection>> =
        RefCell::new(HashMap::new());
    /// Per-dimension applied block material for Copycat Headstocks.
    static COPYCAT_MATERIALS: RefCell<HashMap<(String, [i32; 3]), String>> =
        RefCell::new(HashMap::new());
    /// Queued material drops when a Copycat Headstock is broken.
    static DROPS: RefCell<Vec<(String, [i32; 3], String)>> = const { RefCell::new(Vec::new()) };
}

#[derive(Default)]
struct SteamNRails;

#[mod_api::sunrise_mod]
impl Hooks for SteamNRails {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        saved::register(r, "railways:switches");
        let _ = SMOKE_PARTICLE.set(r.particle_key("minecraft:campfire_cosy_smoke"));

        for block_id in SMOKESTACK_BLOCKS {
            let key = r.block_key(block_id);
            if block_id == "railways:smokestack_diesel" {
                r.block_part(key, SmokestackDieselPart);
            } else {
                r.block_part(key, SmokestackPart);
            }
        }

        // Locometal Flywheels (Create PR1/PR2 kinetic parts).
        let flywheel_be = r
            .block_entity_type("locometal_flywheel")
            .blocks(&FLYWHEEL_BLOCKS)
            .build();
        let _ = r.block_entity_part(&flywheel_be, FlywheelDraw);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, register_part};
            for block_id in FLYWHEEL_BLOCKS {
                if let Err(e) = register_part(r, block_id, &flywheel_be, |q| {
                    let axis = q
                        .property("axis")
                        .and_then(create_kinetics::parse_axis)
                        .unwrap_or(Axis::Y);
                    Some(KineticPart::shaft(axis))
                }) {
                    log::error!("{block_id} kinetic part refused: {e:?}");
                }
            }
        }

        // Fuel Tank (`FLUIDS` capability + bucket interaction).
        let mut fuel_tanks = ModFluidTanks::default();
        fuel_tanks.tanks.push(FUEL_TANK_CAPACITY_MB);
        fuel_tanks.faces = [
            vec![0],
            vec![0],
            vec![0],
            vec![0],
            vec![0],
            vec![0],
        ];
        fuel_tanks.inputs.push(0);
        fuel_tanks.outputs.push(0);
        let fuel_tank_key = r.block_key("railways:fuel_tank");
        r.block_fluids(&fuel_tank_key, fuel_tanks);
        r.block_part(fuel_tank_key, FuelTankPart);
        let fuel_tank_be = r
            .block_entity_type("fuel_tank")
            .blocks(&["railways:fuel_tank"])
            .build();
        let _ = &fuel_tank_be;

        // Copycat Headstock material storage & light emission.
        let copycat_blocks = [
            "railways:copycat_headstock",
            "railways:copycat_headstock_bars",
        ];
        for id in copycat_blocks {
            let key = r.block_key(id);
            r.block_part(key, CopycatHeadstockPart);
        }
        let copycat_be = r
            .block_entity_type("copycat_headstock")
            .blocks(&copycat_blocks)
            .build();
        let _ = r.block_entity_part(&copycat_be, CopycatHeadstockPart);

        // Hand-openable Locometal Doors & Trapdoors (preserving iron sounds & redstone).
        for id in all_locometal_door_ids() {
            let key = r.block_key(&id);
            r.block_part(key, LocometalDoorPart);
        }
        for id in all_locometal_trapdoor_ids() {
            let key = r.block_key(&id);
            r.block_part(key, LocometalTrapdoorPart);
        }
    }

    fn level_load(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, |data| {
            SWITCH_STATES.with_borrow_mut(|map| {
                for c in saved::entries(data, "Switches") {
                    if let Some(place) = saved::place(c) {
                        map.insert(place, SwitchDirection::from_i32(saved::int(c, "Dir")));
                    }
                }
            });
            COPYCAT_MATERIALS.with_borrow_mut(|map| {
                for c in saved::entries(data, "Copycats") {
                    if let Some(place) = saved::place(c)
                        && let Some(mat) = saved::text(c, MATERIAL_TAG)
                    {
                        map.insert(place, mat);
                    }
                }
            });
        });
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::save(host, || {
            let switches = SWITCH_STATES.with_borrow(|map| {
                saved::list(map.iter().map(|((dim, pos), dir)| {
                    let mut c = saved::at(dim, *pos);
                    saved::put(&mut c, "Dir", Tag::Int(dir.as_i32()));
                    c
                }))
            });
            let copycats = COPYCAT_MATERIALS.with_borrow(|map| {
                saved::list(map.iter().map(|((dim, pos), mat)| {
                    let mut c = saved::at(dim, *pos);
                    saved::put(&mut c, MATERIAL_TAG, Tag::String(mat.as_str().into()));
                    c
                }))
            });
            Compound::from([
                ("Switches".into(), switches),
                ("Copycats".into(), copycats),
            ])
        });
    }

    fn server_stopped(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut ServerStoppedEvent,
    ) {
        saved::forget();
        SWITCH_STATES.with_borrow_mut(HashMap::clear);
        COPYCAT_MATERIALS.with_borrow_mut(HashMap::clear);
        DROPS.with_borrow_mut(Vec::clear);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let gone =
            DROPS.with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, id) in gone {
            held::drop_at(host, event.level, pos, &id, 1);
        }
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old = level.state_block(event.old);
        let new = level.state_block(event.new);
        if old != new {
            let dim = event.dimension.key().id().to_owned();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            if old.is_some_and(|b| b.starts_with("railways:track_switch_")) {
                SWITCH_STATES.with_borrow_mut(|map| {
                    map.remove(&(dim.clone(), pos));
                });
            }
            if old.is_some_and(is_copycat_headstock)
                && let Some(mat) = COPYCAT_MATERIALS.with_borrow_mut(|m| m.remove(&(dim.clone(), pos)))
            {
                DROPS.with_borrow_mut(|d| d.push((dim, pos, mat)));
            }
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        // 1a. Paint pitcher repainting any Steam 'n' Rails locometal / hazard block in-place.
        if let Some(ref item_id) = held_id
            && let Some(new_block_id) = repaint_locometal(&block_id, item_id)
            && apply_repainted_block(host, level, click.pos, state, &new_block_id)
        {
            play_paint_sound(host, level, click.pos);
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1b. Empty paint pitcher: fill from a fluid container holding `railways:paint`, or
        //     wash/absorb paint off a colored locometal/hazard block.
        if held_id.as_deref() == Some("railways:empty_paint_pitcher") {
            if let Some(filled_color) = try_fill_pitcher_from_fluid(host, level, click.pos)
                && let Some(pitcher_id) = pitcher_item_for_color(&filled_color)
                && held::use_one(host, player, click.hand)
                && let Some(stack) = held::stack(&*host, &pitcher_id, 1)
            {
                let _ = player.give_stack(host, stack);
                level.play_sound(
                    host,
                    "minecraft:item.bucket.fill",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.1,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if let Some((old_color, _)) = split_palette_block(&block_id)
                && old_color != "sandy"
                && let Some(new_block_id) = repaint_locometal_color(&block_id, "sandy")
                && let Some(pitcher_id) = pitcher_item_for_color(old_color)
                && apply_repainted_block(host, level, click.pos, state, &new_block_id)
                && held::use_one(host, player, click.hand)
                && let Some(stack) = held::stack(&*host, &pitcher_id, 1)
            {
                let _ = player.give_stack(host, stack);
                level.play_sound(
                    host,
                    "minecraft:item.bucket.fill",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 1c. Paint brush: sneak-click samples color; regular click paints from brush or offhand pitcher.
        if held_id.as_deref() == Some("railways:paint_brush")
            && let Some((target_color, _)) = split_palette_block(&block_id)
        {
            if sneaking {
                if set_brush_color(host, player, click.hand, target_color) {
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "railways.sunrise.paint_brush.sampled",
                            vec![Text::literal(target_color)],
                        ),
                    );
                    level.play_sound(
                        host,
                        "minecraft:item.dye.use",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.6,
                        1.2,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else {
                let brush_nbt = read_brush_color(host, player, click.hand);
                let offhand_id = host.living(player.entity()).and_then(|living| {
                    living
                        .with_hand_item(&*host, Hand::Off, |s| s.item().id(&*host).map(str::to_owned))
                        .flatten()
                });
                if let Some(color) = brush_paint_color(brush_nbt.as_deref(), offhand_id.as_deref())
                    && let Some(new_block_id) = repaint_locometal_color(&block_id, color)
                    && apply_repainted_block(host, level, click.pos, state, &new_block_id)
                {
                    play_paint_sound(host, level, click.pos);
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 2. Variant smokestack / headstock / coupler placement onto the clicked face.
        if let Some(ref item_id) = held_id
            && let Some(placement) = resolve_variant_item(item_id)
        {
            let target_pos = offset_pos(click.pos, click.hit.face);
            if place_variant(host, level, player, target_pos, &placement) {
                let _ = held::use_one(host, player, click.hand);
                let at = center(target_pos);
                level.play_sound(
                    host,
                    "minecraft:block.iron.place",
                    at,
                    SoundSource::Blocks,
                    0.8,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Copycat Headstock material extract (wrench) or apply (block item).
        if is_copycat_headstock(&block_id) {
            if held_id.as_deref() == Some("create:wrench") && !sneaking {
                let removed =
                    COPYCAT_MATERIALS.with_borrow_mut(|m| m.remove(&(dim.clone(), click.pos)));
                if let Some(mat) = removed {
                    sync_copycat_be(host, level, click.pos, "");
                    if player.is_creative(&*host) != Some(true)
                        && let Some(stack) = held::stack(&*host, &mat, 1)
                    {
                        let _ = player.give_stack(host, stack);
                    }
                    let _ = level.check_light(host, click.pos);
                    level.play_sound(
                        host,
                        "minecraft:block.stone.break",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.1,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if let Some(ref item_id) = held_id
                && held_id.as_deref() != Some("create:wrench")
                && !is_copycat_headstock(item_id)
                && host.block_key(item_id).is_some()
                && COPYCAT_MATERIALS.with_borrow(|m| !m.contains_key(&(dim.clone(), click.pos)))
                && held::use_one(host, player, click.hand)
            {
                COPYCAT_MATERIALS
                    .with_borrow_mut(|m| m.insert((dim.clone(), click.pos), item_id.clone()));
                sync_copycat_be(host, level, click.pos, item_id);
                let _ = level.check_light(host, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.stone.place",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.75,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 4. Create wrench interactions on Steam 'n' Rails blocks.
        if held_id.as_deref() == Some("create:wrench") && block_id.starts_with("railways:") {
            let facts = host.block_states();
            let change = if FLYWHEEL_BLOCKS.contains(&block_id.as_str()) {
                (!sneaking)
                    .then(|| state.property(&facts, "axis").ok().flatten())
                    .flatten()
                    .and_then(|axis| rotate_axis_around_face(axis, click.hit.face))
                    .map(|value| engine::StateChange {
                        property: "axis",
                        value,
                        feedback_key: None,
                    })
            } else {
                wrench_action(&block_id, sneaking, |prop| {
                    state.property(&facts, prop).ok().flatten()
                })
            };
            if let Some(change) = change
                && let Ok(next_state) = state.with(&facts, change.property, change.value)
            {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
                let at = center(click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    at,
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                if let Some(key) = change.feedback_key {
                    let _ = player.tell(host, Text::translate(key, vec![]));
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Dyeing (consuming dye in Survival) or blowing a Conductor Whistle.
        if block_id == "railways:conductor_whistle" {
            if let Some(ref item_id) = held_id {
                if let Some(color) = vanilla_dye_color(item_id) {
                    let facts = host.block_states();
                    if state.property(&facts, "color").ok().flatten() == Some(color) {
                        return Flow::Continue;
                    }
                    if let Ok(next_state) = state.with(&facts, "color", color)
                        && held::use_one(host, player, click.hand)
                    {
                        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        level.play_sound(
                            host,
                            "minecraft:item.dye.use",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.8,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else {
                let at = center(click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.note_block.flute",
                    at,
                    SoundSource::Blocks,
                    1.0,
                    1.4,
                    None,
                );
                let _ = player.tell(
                    host,
                    Text::translate("railways.sunrise.conductor_whistle.sounded", vec![]),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 6. Bare-hand right-click on Track Coupler or Track Switches.
        if held_id.is_none() {
            if block_id == "railways:track_coupler" {
                let facts = host.block_states();
                if let Some(change) = wrench_action(&block_id, false, |prop| {
                    state.property(&facts, prop).ok().flatten()
                }) && let Ok(next_state) = state.with(&facts, change.property, change.value)
                {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    if let Some(key) = change.feedback_key {
                        let _ = player.tell(host, Text::translate(key, vec![]));
                    }
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if matches!(
                block_id.as_str(),
                "railways:track_switch_andesite" | "railways:track_switch_brass"
            ) {
                let next = SWITCH_STATES.with_borrow_mut(|map| {
                    let entry = map
                        .entry((dim.clone(), click.pos))
                        .or_insert(SwitchDirection::Straight);
                    *entry = entry.next();
                    *entry
                });
                let at = center(click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    at,
                    SoundSource::Blocks,
                    0.8,
                    0.9 + (next.as_i32() as f32) * 0.15,
                    None,
                );
                let _ = player.tell(host, Text::translate(next.translation_key(), vec![]));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

struct SmokestackPart;

#[mod_api::sunrise_part]
impl BlockPart for SmokestackPart {
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        emit_smokestack_particles(host, event);
    }
}

struct SmokestackDieselPart;

#[mod_api::sunrise_part]
impl BlockPart for SmokestackDieselPart {
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        emit_smokestack_particles(host, event);
    }

    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        update_diesel_smokestack_power(level, pos, event.state);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        update_diesel_smokestack_power(level, pos, event.state);
    }
}

fn update_diesel_smokestack_power(
    level: &mut dyn LevelWriteHost,
    pos: [i32; 3],
    state: BlockState,
) {
    let Some(has_signal) = level.has_neighbor_signal(pos) else {
        return;
    };
    let cur = {
        let facts = level.block_states();
        state.property(&facts, "powered").ok().flatten() == Some("true")
    };
    if has_signal != cur {
        let val = if has_signal { "true" } else { "false" };
        let _ = level.set_block_property(
            pos,
            "powered",
            val,
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
        );
    }
}

fn emit_smokestack_particles(host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
    let Some(&particle_key) = SMOKE_PARTICLE.get() else {
        return;
    };
    let block_id = event
        .state
        .block()
        .id(&*host)
        .map(str::to_owned)
        .unwrap_or_default();
    let facts = host.block_states();
    let enabled = event
        .state
        .property(&facts, "enabled")
        .ok()
        .flatten()
        .is_none_or(|v| v == "true");
    let powered = event
        .state
        .property(&facts, "powered")
        .ok()
        .flatten()
        .is_some_and(|v| v == "true");
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if let Some(spec) = smokestack_smoke(&block_id, pos, enabled, powered) {
        let options = ParticleOptions::simple(particle_key);
        let _ = host.add_particle(&options, spec.origin, spec.velocity);
    }
}

struct FuelTankPart;

#[mod_api::sunrise_part]
impl BlockPart for FuelTankPart {
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let side = Direction::ALL
            .into_iter()
            .find(|d| d.normal() == click.hit.face);
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
            .then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(host)?;
        let cap = level.capability(host, &FLUIDS, click.pos, None)?;
        let amount = cap.amount(host, 0);
        let capacity = cap.capacity(host, 0, None);
        let msg = if amount == 0 {
            Text::translate(
                "railways.sunrise.fuel_tank.empty",
                vec![Text::literal(capacity.to_string())],
            )
        } else {
            let fluid_name = cap
                .resource(host, 0)
                .map(|r| match r.fluid() {
                    mod_api::FluidIdentity::Resolved(k) => {
                        k.id(host).unwrap_or("fluid").to_owned()
                    }
                    mod_api::FluidIdentity::Unresolved(u) => u.id().as_str().to_owned(),
                    _ => "fluid".to_owned(),
                })
                .unwrap_or_else(|| "fluid".to_owned());
            Text::translate(
                "railways.sunrise.fuel_tank.status",
                vec![
                    Text::literal(fluid_name),
                    Text::literal(amount.to_string()),
                    Text::literal(capacity.to_string()),
                ],
            )
        };
        let _ = player.action_bar(host, msg);
        Some(InteractionResult::Success)
    }
}

struct LocometalDoorPart;

#[mod_api::sunrise_part]
impl BlockPart for LocometalDoorPart {
    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        let (open, next, other_pos, other_block) = {
            let facts = host.block_states();
            let open = state.property(&facts, "open").ok().flatten()? != "true";
            let next_open = if open { "true" } else { "false" };
            let half = state.property(&facts, "half").ok().flatten().map(str::to_owned);
            let next = state.with(&facts, "open", next_open).ok();
            let other_pos = match half.as_deref() {
                Some("lower") => Some([click.pos[0], click.pos[1] + 1, click.pos[2]]),
                Some("upper") => Some([click.pos[0], click.pos[1] - 1, click.pos[2]]),
                _ => None,
            };
            (open, next, other_pos, next_open)
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if let Some(next) = next {
            let _ = level.set_block(host, click.pos, next, flags);
        }
        if let Some(other_pos) = other_pos
            && let Some(other_state) = level.block_state(&*host, other_pos)
            && other_state.block() == state.block()
        {
            let next_other = {
                let facts = host.block_states();
                other_state.with(&facts, "open", other_block).ok()
            };
            if let Some(next_other) = next_other {
                let _ = level.set_block(host, other_pos, next_other, flags);
            }
        }
        let sound = if open {
            "minecraft:block.iron_door.open"
        } else {
            "minecraft:block.iron_door.close"
        };
        level.play_sound(
            host,
            sound,
            center(click.pos),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

struct LocometalTrapdoorPart;

#[mod_api::sunrise_part]
impl BlockPart for LocometalTrapdoorPart {
    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        let (open, next) = {
            let facts = host.block_states();
            let open = state.property(&facts, "open").ok().flatten()? != "true";
            let next_open = if open { "true" } else { "false" };
            (open, state.with(&facts, "open", next_open).ok())
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if let Some(next) = next {
            let _ = level.set_block(host, click.pos, next, flags);
        }
        let sound = if open {
            "minecraft:block.iron_trapdoor.open"
        } else {
            "minecraft:block.iron_trapdoor.close"
        };
        level.play_sound(
            host,
            sound,
            center(click.pos),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

struct CopycatHeadstockPart;

#[mod_api::sunrise_part]
impl BlockPart for CopycatHeadstockPart {
    fn light_emission(&self, host: &dyn Host, event: &mut LightEmissionEvent) -> Option<u8> {
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let mat = COPYCAT_MATERIALS.with_borrow(|m| m.get(&(dim.to_owned(), pos)).cloned())?;
        let state = host.block_state_id(&mat)?;
        let light = host.block_states().light_emission(state)?;
        (light > 0).then_some(light)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CopycatHeadstockPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let material = event.entity.nbt().get(&MATERIAL_TAG.into())?.clone();
        Some(Compound::from([(MATERIAL_TAG.into(), material)]))
    }
}

/// Draws a locometal flywheel as Create's `FlywheelRenderer` does: the whole block (drawn by no
/// chunk, `ENTITYBLOCK_ANIMATED`) turning about its axis.
struct FlywheelDraw;

#[mod_api::sunrise_part]
impl BlockPart for FlywheelDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for FlywheelDraw {
    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let pos = event.pos;
        let axis = create_kinetics::state_axis(host, event.state)
            .unwrap_or(create_kinetics::TurnAxis::Y);
        let rpm = create_kinetics::client_rpm(host, pos);
        if create_kinetics::draw_own_turning(host, &mut *event.draw, pos, event.state, axis, false, rpm)
        {
            create_kinetics::keep_unless_flashing(&mut *event.draw, pos);
        }
    }
}

fn is_copycat_headstock(id: &str) -> bool {
    matches!(
        id,
        "railways:copycat_headstock" | "railways:copycat_headstock_bars"
    )
}

fn sync_copycat_be(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], material: &str) {
    if let Some(be) = host.block_entity(level, pos) {
        let _ = be.merge_data(
            host,
            Compound::from([(MATERIAL_TAG.into(), Tag::String(material.into()))]),
        );
    }
}

fn try_fill_pitcher_from_fluid(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<String> {
    let paint_key = host.fluid_key("railways:paint")?;
    let cap = level.capability(host, &FLUIDS, pos, None)?;
    let mut color = "sandy".to_owned();
    let mut found_stack: Option<FluidStack> = None;
    for idx in 0..cap.size(host) {
        if cap.amount(host, idx) >= 1_000
            && let Some(res) = cap.resource(host, idx)
            && res.fluid().key() == Some(paint_key)
        {
            let stack = res.to_stack(1_000);
            if let Some(Tag::Compound(custom)) = stack
                .components
                .as_ref()
                .and_then(|c| c.as_nbt().get(&"minecraft:custom_data".into()))
                && let Some(Tag::String(c)) = custom.get(&"Color".into())
            {
                let c_str = c.to_string_lossy();
                if engine::PALETTE_COLORS.contains(&c_str.as_str()) {
                    color = c_str;
                }
            }
            found_stack = Some(stack);
            break;
        }
    }
    let stack = found_stack.unwrap_or_else(|| FluidStack::new(paint_key, 1_000));
    let res = FluidResource::of(&stack);
    let drained = host
        .transaction(|host, tx| cap.extract(host, tx, &res, 1_000))
        .ok()?;
    (drained >= 1_000).then_some(color)
}

fn read_brush_color(host: &dyn ServerHost, player: PlayerRef, hand: Hand) -> Option<String> {
    let living = host.living(player.entity())?;
    living
        .with_hand_item(host, hand, |s| {
            let proj = s.project()?;
            let custom = proj.components()?.as_nbt().get(&"minecraft:custom_data".into())?;
            let Tag::Compound(c) = custom else {
                return None;
            };
            match c.get(&"Color".into()) {
                Some(Tag::String(col)) => Some(col.to_string_lossy()),
                _ => None,
            }
        })
        .flatten()
}

fn set_brush_color(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    color: &str,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(mut stack)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return false;
    };
    let custom = Compound::from([("Color".into(), Tag::String(color.into()))]);
    let patch = Compound::from([("minecraft:custom_data".into(), Tag::Compound(custom))]);
    if stack.apply_components(&patch).is_err() {
        return false;
    }
    living.set_hand_item(host, hand, Some(stack)) == Ok(true)
}

fn play_paint_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    level.play_sound(
        host,
        "minecraft:item.bucket.empty",
        center(pos),
        SoundSource::Blocks,
        0.6,
        1.15,
        None,
    );
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn offset_pos(pos: [i32; 3], face: [i32; 3]) -> [i32; 3] {
    [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]]
}

fn apply_repainted_block(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    old_state: BlockState,
    new_block_id: &str,
) -> bool {
    let Some(new_key) = host.block_key(new_block_id) else {
        return false;
    };
    let facts = host.block_states();
    let Some(mut next) = facts.states_of(new_key).and_then(|r| r.iter().next()) else {
        return false;
    };
    for prop in [
        "axis",
        "facing",
        "half",
        "hinge",
        "open",
        "powered",
        "raised",
        "style",
        "visible",
        "waterlogged",
        "windowed",
    ] {
        if let Ok(Some(val)) = old_state.property(&facts, prop)
            && let Ok(updated) = next.with(&facts, prop, val)
        {
            next = updated;
        }
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level.set_block(host, pos, next, flags).unwrap_or(false)
}

fn place_variant(
    host: &mut dyn ServerHost,
    level: LevelRef,
    _player: PlayerRef,
    target_pos: [i32; 3],
    placement: &engine::VariantPlacement,
) -> bool {
    let Some(existing) = level.block_state(&*host, target_pos) else {
        return false;
    };
    let is_air = matches!(
        existing.block().id(&*host),
        Some("minecraft:air" | "minecraft:cave_air" | "minecraft:void_air")
    );
    if !is_air {
        return false;
    }
    let Some(block_key) = host.block_key(&placement.block_id) else {
        return false;
    };
    let facts = host.block_states();
    let Some(mut state) = facts.states_of(block_key).and_then(|r| r.iter().next()) else {
        return false;
    };
    if let Some(style) = placement.style
        && let Ok(updated) = state.with(&facts, "style", style)
    {
        state = updated;
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level
        .set_block(host, target_pos, state, flags)
        .unwrap_or(false)
}
