//! Create: Steam 'n' Rails native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Pure game logic lives in [`engine`] (unit-tested with `cargo test`); this crate root wires
//! Sunrise's `mod_api` hooks for locometal painting & brushes, locometal flywheels (Create kinetics),
//! hand-openable metal doors/trapdoors, fuel tanks (`FLUIDS`), copycat headstocks, variant
//! smokestack/headstock/coupler placement, wrench state cycling, redstone-gated diesel smokestacks,
//! track coupler mode switching, track switches, and conductor whistles. The standard-gauge tracks
//! ([`tracks`]) and bogeys ([`bogeys`], [`style_cycle`], [`bogey_menu`]) are Create's trains'.

mod bogey_menu;
mod bogeys;
mod create_kinetics;
mod engine;
mod goggles;
mod held;
mod old_blocks;
mod placement;
mod saved;
mod style_cycle;
mod switches;
mod tracks;

use engine::{
    FLYWHEEL_BLOCKS, SMOKESTACK_BLOCKS, SwitchDirection, all_locometal_door_ids,
    all_locometal_trapdoor_ids, brush_paint_color, pitcher_item_for_color, repaint_locometal,
    repaint_locometal_color, resolve_variant_item, rotate_axis_around_face, smokestack_smoke,
    split_palette_block, vanilla_dye_color, wrench_action,
};
use mod_api::{
    self, AnimateTickEvent, BlockChangedEvent, BlockEntityPart, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent,
    BlockPart, BlockState, BlockUpdateFlags, ChunkLoadEvent, ClientHost, ClientTickPostEvent, Compound, Direction, FLUIDS, Flow,
    FluidResource, FluidStack, Hand, Hooks, Host, HostBlockStates, HostSide, HostTransaction,
    InteractionResult, LevelHost, LevelRef, LevelTickPostEvent, LevelWriteHost,
    LightEmissionEvent, ModFluidTanks, NeighborChangedEvent, OnPlaceEvent, ParticleKey,
    ParticleOptions, PlayerRef, Registrar, RegistrationContext, ResourceHandler,
    RightClickBlockEvent, ScreenInitPostEvent, ScreenRenderPostEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, Text, UseItemOnEvent, UseWithoutItemEvent, fluid_util,
};
use style_cycle::Used;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

const MATERIAL_TAG: &str = "Material";
const FUEL_TANK_CAPACITY_MB: i32 = 8_000;

static SMOKE_PARTICLE: OnceLock<ParticleKey> = OnceLock::new();

thread_local! {
    /// Per-dimension applied block material for Copycat Headstocks.
    static COPYCAT_MATERIALS: RefCell<HashMap<(String, [i32; 3]), String>> =
        RefCell::new(HashMap::new());
    /// What each fuel tank last sent its clients.
    static SENT_FLUIDS: RefCell<HashMap<(String, [i32; 3]), Option<Tag>>> =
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

        tracks::register(r);
        bogeys::register(r);
        bogey_menu::register(r);
        switches::register(r);
        goggles::register();
        #[cfg(not(test))]
        register_railway(r);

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
        let fuel_tank_be = r
            .block_entity_type("fuel_tank")
            .blocks(&["railways:fuel_tank"])
            .build();
        let _ = r.block_entity_part(&fuel_tank_be, FuelTankPart);

        // Copycat Headstock material storage & light emission.
        let copycat_blocks = [
            "railways:copycat_headstock",
            "railways:copycat_headstock_bars",
        ];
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
            switches::read_old(data);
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
            let copycats = COPYCAT_MATERIALS.with_borrow(|map| {
                saved::list(map.iter().map(|((dim, pos), mat)| {
                    let mut c = saved::at(dim, *pos);
                    saved::put(&mut c, MATERIAL_TAG, Tag::String(mat.as_str().into()));
                    c
                }))
            });
            let mut data = Compound::from([("Copycats".into(), copycats)]);
            switches::write_old(&mut data);
            data
        });
    }

    fn server_stopped(
        &self,
        _host: &mut dyn ServerHost,
        _event: &mut ServerStoppedEvent,
    ) {
        saved::forget();
        bogey_menu::forget();
        switches::forget();
        old_blocks::forget();
        COPYCAT_MATERIALS.with_borrow_mut(HashMap::clear);
        DROPS.with_borrow_mut(Vec::clear);
        SENT_FLUIDS.with_borrow_mut(HashMap::clear);
    }

    fn chunk_load(&self, _host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        old_blocks::chunk_loaded(event);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        bogey_menu::tick(host, event.level, &dim);
        for chunk in old_blocks::loaded(&dim) {
            switches::upgrade_chunk(host, event.level, &dim, chunk);
        }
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
            bogey_menu::block_changed(&dim, pos, old, new);
            if old.is_some_and(|block| switches::BLOCKS.contains(&block)) {
                switches::removed(&dim, pos);
            }
            if old == Some("railways:fuel_tank") {
                SENT_FLUIDS.with_borrow_mut(|sent| sent.remove(&(dim.clone(), pos)));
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
        let wrench = click
            .stack
            .is_some_and(|stack| style_cycle::is_wrench(&*host, stack));

        // 0a. A bogey picked in the menu for the one Create places on a track.
        if (held_id.as_deref() == Some(bogey_menu::CASING)
            || player.is_creative(&*host) == Some(true))
            && tracks::is_track(&*host, level, click.pos)
        {
            bogey_menu::track_clicked(&dim, click.pos, player);
        }

        // 0b. `AbstractBogeyBlock.useItemOn`: a wrench gives a bogey, or one of Create's, its next
        //     style.
        if wrench
            && !sneaking
            && let Some(stack) = click.stack
            && let Some((size, default)) = bogeys::wrenched(&block_id)
        {
            let bogey = (size, default.as_str());
            *event.cancellation_result = match style_cycle::cycle(
                host,
                level,
                click.pos,
                player,
                stack,
                bogey,
                bogeys::name,
            ) {
                Used::Passed => return Flow::Continue,
                Used::Changed => InteractionResult::Consume,
                Used::Failed => InteractionResult::Fail,
            };
            return Flow::Cancel;
        }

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
            if wrench && !sneaking {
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
                && !wrench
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
        if wrench && block_id.starts_with("railways:") {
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
            } else if switches::BLOCKS.contains(&block_id.as_str()) {
                switches::upgrade(host, level, &dim, click.pos);
                let next = switches::direction(&*host, level, click.pos)
                    .unwrap_or(SwitchDirection::Straight)
                    .next();
                if !switches::set(host, level, click.pos, next) {
                    return Flow::Continue;
                }
                let at = center(click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    at,
                    SoundSource::Blocks,
                    0.8,
                    0.9 + f32::from(next as u8) * 0.15,
                    None,
                );
                let _ = player.tell(host, Text::translate(next.translation_key(), vec![]));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        bogey_menu::client_tick(host);
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        bogey_menu::screen_init(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        bogey_menu::screen_render(host, event);
    }
}

/// What the mod adds to Create's trains and contraptions besides tracks and bogeys.
#[cfg(not(test))]
fn register_railway(r: &mut dyn Registrar) {
    use create::api::contraptions::{MovementEvent, register_movement_behaviour};
    use create::api::trains::schedule::{Wait, register_condition};

    // `StationLoadedCondition`: until the station's chunk ticks entities.
    if let Err(e) = register_condition("railways:loaded", |context, _data| {
        match context.station_entity_ticking {
            Some(true) => Wait::Complete,
            _ => Wait::Pending,
        }
    }) {
        log::error!("the station loaded condition was refused: {e:?}");
    }
    for block in SMOKESTACK_BLOCKS {
        let moving = register_movement_behaviour(r, block, |host, context, event| {
            if event == MovementEvent::Tick {
                smoke_while_moving(host, context);
            }
        });
        if let Err(e) = moving {
            log::error!("{block} does not smoke while it moves: {e}");
        }
    }
}

/// `SmokeStackMovementBehaviour.tick`. Upstream's runs on each client; actors here run on the
/// server, which sends the puffs.
#[cfg(not(test))]
fn smoke_while_moving(
    host: &mut dyn ServerHost,
    context: &create::api::contraptions::MovementContext,
) {
    let Some(&particle) = SMOKE_PARTICLE.get() else {
        return;
    };
    let Some(block) = context.state.block().id(&*host).map(str::to_owned) else {
        return;
    };
    let enabled = {
        let facts = host.block_states();
        context.state.property(&facts, "enabled") == Ok(Some("true"))
    };
    let speed = context.motion.iter().map(|m| m * m).sum::<f64>().sqrt();
    let Some(roll) = context.level.with_random(host, |random| random.next_float()) else {
        return;
    };
    let puffs = engine::moving_puffs(&block, enabled, speed, roll);
    let Some(smoke) = smokestack_smoke(&block, [0; 3], enabled, false) else {
        return;
    };
    // `position` is the block's centre; the smoke rises from a place in its box.
    let at = [0, 1, 2].map(|i| context.position[i] - 0.5 + smoke.origin[i]);
    for _ in 0..puffs {
        // A count of none sends one particle that moves along the spread.
        let options = ParticleOptions::simple(particle);
        let _ = context
            .level
            .send_particles(host, &options, None, at, smoke.velocity, 1.0, 0);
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

/// The ticks between two sends of a tank's contents (`FuelTankBlockEntity.SYNC_RATE`).
const TANK_SYNC_TICKS: i64 = 8;

struct FuelTankPart;

#[mod_api::sunrise_part]
impl BlockEntityPart for FuelTankPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let fluids = event.entity.nbt().get(&goggles::FLUIDS.into())?.clone();
        Some(Compound::from([(goggles::FLUIDS.into(), fluids)]))
    }

    /// A tank's own writes tell no client, so what it holds is sent when it changed.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos, fluids)) = event.subject.with_view(|view| {
            let fluids = view.nbt().get(&goggles::FLUIDS.into()).cloned();
            (view.level(), view.position(), fluids)
        }) else {
            return;
        };
        let host = event.subject.host();
        let now = level.game_time(&*host).unwrap_or(0);
        if now.rem_euclid(TANK_SYNC_TICKS) != 0 {
            return;
        }
        let place = (level.dimension_id().to_owned(), pos);
        let changed = SENT_FLUIDS.with_borrow_mut(|sent| {
            if sent.get(&place) == Some(&fluids) {
                return false;
            }
            sent.insert(place, fluids);
            true
        });
        if changed && let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.sync(host);
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;
    use mod_api::testing::with_mods;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("railways", Box::new(SteamNRails))]
    }

    /// The game refuses to start over a part attached to one block twice.
    #[test]
    fn the_registration_is_not_refused() {
        with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
