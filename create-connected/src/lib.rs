//! Create: Connected native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Implements empty/filled fan catalyst filling & wrench emptying (compatible with `create-sunrise`'s
//! `#create:fan_processing_catalysts/*` tags), vertical gearbox & charged kinetic battery placement,
//! linked transmitter upgrades on vanilla levers/buttons, kinetic battery charging from adjacent
//! `create:kinetic` shafts, and wrench cycling on gearboxes, clutches, silos, and fluid vessels.

mod create_kinetics;
mod engine;
mod held;
mod kinetics;
mod linked_inputs;
mod placement;
mod saved;
mod silo_and_copycats;

use engine::{
    BATTERY_MAX_LEVEL, ClutchState, axis_of_facing, battery_charge_tick, battery_consumed_stress,
    battery_crude_level, battery_discharge_tick, battery_power,
    brass_gearbox_hit_prop, cycle_axis, cycle_centrifugal_threshold, cycle_chute_shape,
    cycle_six_way, direction_offset, fill_fan_catalyst, is_filled_fan_catalyst, is_linked_button,
    is_linked_lever, link_redstone_input, linked_button_duration, pulse_preset_key,
    overstress_clutch_reset, rotate_horizontal, special_item_placement,
};
use mod_api::{
    self, BlockChangedEvent, BlockUpdateFlags, Compound, Direction, Flow, Hand, Hooks,
    HostBlockStates, HostSide, ITEM_FLUIDS, ITEMS, InteractionResult, ItemPlace, LevelHost,
    LevelRef, LevelTickPostEvent, NeighbourUpdate, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, Text, fluid_util,
};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    /// Stored charge per kinetic battery `(dimension, pos) -> level` in stress-unit ticks, up to
    /// `BATTERY_MAX_LEVEL` (`KineticBatteryBlockEntity.batteryLevel`).
    static BATTERIES: RefCell<HashMap<(String, [i32; 3]), f64>> = RefCell::new(HashMap::new());
    /// Active button unpower timers `(dimension, pos) -> ticks remaining`.
    static BUTTON_TIMERS: RefCell<HashMap<(String, [i32; 3]), u32>> = RefCell::new(HashMap::new());
    /// Linked Kinetic Bridge Destination `(dest_dim, dest_pos) -> (src_dim, src_pos)`.
    static BRIDGE_LINKS: RefCell<HashMap<(String, [i32; 3]), (String, [i32; 3])>> = RefCell::new(HashMap::new());
    /// Per-player pending Kinetic Bridge source `(src_dim, src_pos)` when placing/linking a destination.
    static PENDING_BRIDGE_LINK: RefCell<HashMap<u128, (String, [i32; 3])>> = RefCell::new(HashMap::new());
}

#[derive(Default)]
struct CreateConnected;

/// `FeatureEnabledCondition`: every feature is on by default.
struct FeatureEnabled;

impl mod_api::LoadCondition for FeatureEnabled {
    fn test(&self, _: &mod_api::serde_json::Value) -> Result<bool, mod_api::ConditionError> {
        Ok(true)
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CreateConnected {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        r.register_load_condition("create_connected:feature_enabled", FeatureEnabled);
        placement::register(r);
        silo_and_copycats::register(r);
        kinetics::register(r);
        linked_inputs::register(r);
        saved::register(r, "create_connected:machines");
    }

    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &kinetics::PARTIAL_MODELS);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &kinetics::PARTIAL_MODELS);
    }

    fn level_load(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn mod_api::ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        BATTERIES.with_borrow_mut(HashMap::clear);
        BUTTON_TIMERS.with_borrow_mut(HashMap::clear);
        BRIDGE_LINKS.with_borrow_mut(HashMap::clear);
        PENDING_BRIDGE_LINK.with_borrow_mut(HashMap::clear);
        silo_and_copycats::clear();
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_id = level.state_block(event.old);
        let new_id = level.state_block(event.new);
        if old_id.is_some_and(silo_and_copycats::is_copycat) && old_id != new_id {
            silo_and_copycats::on_block_removed(&dim, pos);
        }
        let old_bat = old_id == Some("create_connected:kinetic_battery");
        let new_bat = new_id == Some("create_connected:kinetic_battery");
        if old_bat && !new_bat {
            BATTERIES.with_borrow_mut(|m| {
                m.remove(&(dim.clone(), pos));
            });
        } else if !old_bat && new_bat {
            BATTERIES.with_borrow_mut(|m| {
                m.entry((dim.clone(), pos)).or_insert(0.0);
            });
        }
        if old_id.is_some_and(is_linked_button) && old_id != new_id {
            BUTTON_TIMERS.with_borrow_mut(|m| {
                m.remove(&(dim.clone(), pos));
            });
        }
        if old_id == Some("create_connected:kinetic_bridge_destination") && old_id != new_id {
            BRIDGE_LINKS.with_borrow_mut(|m| {
                m.remove(&(dim, pos));
            });
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let Some(level) = host.level(&dim) else {
            return;
        };
        silo_and_copycats::flush_drops(host, level, &dim);

        // 1. Linked buttons unpower when their timer expires.
        let expired_buttons: Vec<[i32; 3]> = BUTTON_TIMERS.with_borrow_mut(|m| {
            let mut expired = Vec::new();
            let keys: Vec<(String, [i32; 3])> = m
                .keys()
                .filter(|(d, _)| d == &dim)
                .cloned()
                .collect();
            for k in keys {
                if let Some(t) = m.get_mut(&k) {
                    if *t <= 1 {
                        expired.push(k.1);
                        m.remove(&k);
                    } else {
                        *t -= 1;
                    }
                }
            }
            expired
        });
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for pos in expired_buttons {
            if let Some(state) = level.block_state(&*host, pos) {
                let next = {
                    let facts = host.block_states();
                    state.with(&facts, "powered", "false").ok()
                };
                if let Some(ns) = next {
                    let _ = level.set_block(host, pos, ns, flags);
                    notify_linked_input_neighbors(host, level, pos, ns);
                }
            }
        }

        // 2. Sync linked Kinetic Bridge Destinations from their source bridge network.
        let bridge_pairs: Vec<([i32; 3], String, [i32; 3])> = BRIDGE_LINKS.with_borrow(|m| {
            m.iter()
                .filter(|((d, _), _)| d == &dim)
                .map(|((_, dp), (sd, sp))| (*dp, sd.clone(), *sp))
                .collect()
        });
        for (dest_pos, src_dim, src_pos) in bridge_pairs {
            if let Some(src_level) = host.level(&src_dim) {
                kinetics::sync_bridge_destination(host, level, dest_pos, src_level, src_pos);
            }
        }

        // 3. Kinetic Battery power, charging and discharging.
        tick_batteries(host, level, &dim);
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
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let player_id = player.uuid();

        // 0a. Kinetic Bridge binding & destination placement.
        if sneaking
            && held_id.as_deref() == Some("create_connected:kinetic_bridge")
            && block_id == "create_connected:kinetic_bridge"
        {
            PENDING_BRIDGE_LINK.with_borrow_mut(|m| {
                m.insert(player_id, (dim.clone(), click.pos));
            });
            let _ = player.action_bar(
                host,
                Text::translate(
                    "create_connected.sunrise.bridge.bound",
                    vec![
                        Text::literal(click.pos[0].to_string()),
                        Text::literal(click.pos[1].to_string()),
                        Text::literal(click.pos[2].to_string()),
                    ],
                ),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        if !sneaking && held_id.as_deref() == Some("create_connected:kinetic_bridge") {
            let pending = PENDING_BRIDGE_LINK.with_borrow_mut(|m| m.remove(&player_id));
            if let Some(src) = pending {
                let target_pos = [
                    click.pos[0] + click.hit.face[0],
                    click.pos[1] + click.hit.face[1],
                    click.pos[2] + click.hit.face[2],
                ];
                let is_air = level
                    .block_state(&*host, target_pos)
                    .and_then(|s| s.block().id(&*host).map(str::to_owned))
                    .is_some_and(|n| {
                        matches!(
                            n.as_str(),
                            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                        )
                    });
                if is_air && let Some(key) = host.block_key("create_connected:kinetic_bridge_destination") {
                    let face_name = dir_name(click.hit.face);
                    let next_state = {
                        let facts = host.block_states();
                        facts
                            .states_of(key)
                            .and_then(|r| r.iter().next())
                            .map(|s| s.with(&facts, "facing", face_name).unwrap_or(s))
                    };
                    if let Some(next_state) = next_state {
                        if !held::use_one(host, player, click.hand) {
                            return Flow::Continue;
                        }
                        let _ = level.set_block(host, target_pos, next_state, flags);
                        BRIDGE_LINKS.with_borrow_mut(|m| {
                            m.insert((dim.clone(), target_pos), src);
                        });
                        let _ = player.action_bar(
                            host,
                            Text::translate("create_connected.sunrise.bridge.linked", vec![]),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        // 0b. Creative Fluid Vessel bucket click / clear, and finite Fluid Vessel bucket interaction.
        if block_id == "create_connected:creative_fluid_vessel"
            && held_id.as_deref() != Some("create:wrench")
        {
            if sneaking && held_id.is_none() {
                if let Some(be) = host.block_entity(level, click.pos) {
                    let _ = be.merge_data(
                        host,
                        Compound::from([("CreativeFluid".into(), Tag::String("".into()))]),
                    );
                    let _ = player.action_bar(
                        host,
                        Text::translate("create_connected.sunrise.creative_vessel.cleared", vec![]),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if held_id.is_some() {
                let place = ItemPlace::PlayerHand {
                    player: player.uuid(),
                    hand: click.hand,
                };
                if let Some(item_cap) = place.capability(host, &ITEM_FLUIDS) {
                    let first_fluid = (0..item_cap.size(host))
                        .find_map(|i| item_cap.resource(host, i).filter(|_| item_cap.amount(host, i) > 0))
                        .and_then(|r| r.fluid().key())
                        .and_then(|k| k.id(&*host).map(str::to_owned));
                    if let Some(fid) = first_fluid {
                        if let Some(be) = host.block_entity(level, click.pos) {
                            let _ = be.merge_data(
                                host,
                                Compound::from([(
                                    "CreativeFluid".into(),
                                    Tag::String(fid.as_str().into()),
                                )]),
                            );
                            level.play_sound(
                                host,
                                "minecraft:item.bucket.empty",
                                center(click.pos),
                                SoundSource::Blocks,
                                0.7,
                                1.0,
                                None,
                            );
                            let _ = player.action_bar(
                                host,
                                Text::translate(
                                    "create_connected.sunrise.creative_vessel.set",
                                    vec![Text::literal(fid)],
                                ),
                            );
                            *event.cancellation_result = InteractionResult::Success;
                            return Flow::Cancel;
                        }
                    } else if fluid_util::interact_with_fluid_handler(
                        host,
                        player,
                        click.hand,
                        level,
                        click.pos,
                        None,
                    ) {
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        } else if block_id == "create_connected:fluid_vessel"
            && held_id.as_deref() != Some("create:wrench")
            && held_id.is_some()
            && fluid_util::interact_with_fluid_handler(
                host,
                player,
                click.hand,
                level,
                click.pos,
                None,
            )
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1a. Linked levers & buttons toggle/activate on click (when not wrenching).
        if held_id.as_deref() != Some("create:wrench")
            && (is_linked_lever(&block_id) || is_linked_button(&block_id))
            && (sneaking
                || held_id.as_deref() == Some("create:linked_controller")
                || !{
                    let facts = host.block_states();
                    let prop = |name| state.property(&facts, name).ok().flatten();
                    let local = [0, 1, 2].map(|i| click.hit.point[i] - f64::from(click.pos[i]));
                    linked_inputs::hits_frequency_slot(
                        prop("face"),
                        prop("facing"),
                        prop("locked") == Some("true"),
                        linked_inputs::surface_depth(&block_id),
                        local,
                    )
                })
        {
            let cur_pow = {
                let facts = host.block_states();
                state.property(&facts, "powered").ok().flatten() == Some("true")
            };
            if is_linked_lever(&block_id) {
                let want = if cur_pow { "false" } else { "true" };
                let next = {
                    let facts = host.block_states();
                    state.with(&facts, "powered", want).ok()
                };
                if let Some(ns) = next {
                    let _ = level.set_block(host, click.pos, ns, flags);
                    notify_linked_input_neighbors(host, level, click.pos, ns);
                    level.play_sound(
                        host,
                        "minecraft:block.lever.click",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.3,
                        if cur_pow { 0.5 } else { 0.6 },
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if !cur_pow {
                let next = {
                    let facts = host.block_states();
                    state.with(&facts, "powered", "true").ok()
                };
                if let Some(ns) = next {
                    let _ = level.set_block(host, click.pos, ns, flags);
                    notify_linked_input_neighbors(host, level, click.pos, ns);
                    BUTTON_TIMERS.with_borrow_mut(|m| {
                        m.insert((dim.clone(), click.pos), linked_button_duration(&block_id));
                    });
                    level.play_sound(
                        host,
                        "minecraft:block.stone_button.click_on",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.4,
                        0.6,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 1b. Hand-cranking Crank Wheel & Large Crank Wheel.
        if held_id.is_none()
            && matches!(
                block_id.as_str(),
                "create_connected:crank_wheel" | "create_connected:large_crank_wheel"
            )
            && kinetics::crank_wheel_click(host, level, click.pos, sneaking)
        {
            level.play_sound(
                host,
                "minecraft:block.wood.click",
                center(click.pos),
                SoundSource::Blocks,
                0.7,
                1.1,
                None,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 1c. Dashboard open toggle, Sequenced Pulse Generator preset cycling, Brass Chute status.
        if held_id.as_deref() != Some("create:wrench") && block_id == "create_connected:dashboard"
        {
            let next = {
                let facts = host.block_states();
                let cur = state.property(&facts, "open").ok().flatten().unwrap_or("false");
                let want = if cur == "true" { "false" } else { "true" };
                state.with(&facts, "open", want).ok()
            };
            if let Some(ns) = next {
                let _ = level.set_block(host, click.pos, ns, flags);
                level.play_sound(
                    host,
                    "minecraft:block.iron_trapdoor.open",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.5,
                    1.1,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        if held_id.as_deref() != Some("create:wrench")
            && block_id == "create_connected:sequenced_pulse_generator"
        {
            if let Some(be) = host.block_entity(level, click.pos) {
                let cur = be
                    .data(&*host)
                    .and_then(|d| match d.get(&"PulsePreset".into()) {
                        Some(Tag::Int(n)) => Some((*n).max(0) as u8),
                        _ => None,
                    })
                    .unwrap_or(0);
                let next = (cur + 1) % 4;
                let _ = be.merge_data(
                    host,
                    Compound::from([
                        ("PulsePreset".into(), Tag::Int(i32::from(next))),
                        ("PulseRunning".into(), Tag::Byte(0)),
                        ("PulseIndex".into(), Tag::Int(0)),
                        ("PulseTimer".into(), Tag::Int(0)),
                        ("OutputPower".into(), Tag::Int(0)),
                    ]),
                );
                let _ = player.action_bar(host, Text::translate(pulse_preset_key(next), vec![]));
                level.play_sound(
                    host,
                    "minecraft:block.comparator.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.5,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        if held_id.is_none() && block_id == "create_connected:brass_chute" {
            if let Some(cap) = level.capability(host, &ITEMS, click.pos, None) {
                let res = cap.resource(host, 0);
                let amt = cap.amount(host, 0);
                if let Some(r) = res && amt > 0 {
                    let id = r.item().id(&*host).unwrap_or("item").to_owned();
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "create_connected.sunrise.chute.contents",
                            vec![Text::literal(amt.to_string()), Text::literal(id)],
                        ),
                    );
                } else {
                    let _ = player.action_bar(
                        host,
                        Text::translate("create_connected.sunrise.chute.empty", vec![]),
                    );
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 1d. Linked Transmitter upgrades vanilla levers/buttons in-place.
        if held_id.as_deref() == Some("create_connected:linked_transmitter") {
            if let Some(linked_id) = link_redstone_input(&block_id) {
                if let Some(key) = host.block_key(linked_id) {
                    let next_state = {
                        let facts = host.block_states();
                        facts
                            .states_of(key)
                            .and_then(|r| r.iter().next())
                            .map(|mut s| {
                                for prop in ["face", "facing", "powered"] {
                                    if let Ok(Some(v)) = state.property(&facts, prop) {
                                        if let Ok(u) = s.with(&facts, prop, v) {
                                            s = u;
                                        }
                                    }
                                }
                                s
                            })
                    };
                    if let Some(next_state) = next_state {
                        if !held::use_one(host, player, click.hand) {
                            return Flow::Continue;
                        }
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        level.play_sound(
                            host,
                            "minecraft:block.iron.place",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.2,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        // 2. Vertical gearbox / charged kinetic battery / copycat box placement.
        if let Some(ref item_id) = held_id {
            if let Some((target_block, prop, val)) = special_item_placement(item_id) {
                let target_pos = [
                    click.pos[0] + click.hit.face[0],
                    click.pos[1] + click.hit.face[1],
                    click.pos[2] + click.hit.face[2],
                ];
                let is_air = level
                    .block_state(&*host, target_pos)
                    .and_then(|s| s.block().id(&*host).map(str::to_owned))
                    .is_some_and(|n| {
                        matches!(
                            n.as_str(),
                            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                        )
                    });
                if is_air {
                    if let Some(key) = host.block_key(target_block) {
                        let next_state = {
                            let facts = host.block_states();
                            facts.states_of(key).and_then(|r| r.iter().next()).map(|s| {
                                if !prop.is_empty() {
                                    s.with(&facts, prop, val).unwrap_or(s)
                                } else {
                                    s
                                }
                            })
                        };
                        if let Some(next_state) = next_state {
                            if !held::use_one(host, player, click.hand) {
                                return Flow::Continue;
                            }
                            let _ = level.set_block(host, target_pos, next_state, flags);
                            if item_id == "create_connected:charged_kinetic_battery" {
                                BATTERIES.with_borrow_mut(|m| {
                                    m.insert((dim.clone(), target_pos), BATTERY_MAX_LEVEL);
                                });
                            }
                            level.play_sound(
                                host,
                                "minecraft:block.wood.place",
                                center(target_pos),
                                SoundSource::Blocks,
                                0.8,
                                1.0,
                                None,
                            );
                            *event.cancellation_result = InteractionResult::Success;
                            return Flow::Cancel;
                        }
                    }
                }
            }
        }

        // 3. Filling Empty Fan Catalyst with water/lava/campfire/soul_campfire/dye.
        if block_id == "create_connected:empty_fan_catalyst" {
            if let Some(ref item_id) = held_id {
                if let Some(filled_id) = fill_fan_catalyst(item_id) {
                    if let Some(key) = host.block_key(&filled_id) {
                        let next_state = {
                            let facts = host.block_states();
                            facts.states_of(key).and_then(|r| r.iter().next())
                        };
                        if let Some(next_state) = next_state {
                            if !held::empty_one(host, player, click.hand, item_id) {
                                return Flow::Continue;
                            }
                            let _ = level.set_block(host, click.pos, next_state, flags);
                            level.play_sound(
                                host,
                                "minecraft:item.bucket.empty",
                                center(click.pos),
                                SoundSource::Blocks,
                                0.7,
                                1.1,
                                None,
                            );
                            *event.cancellation_result = InteractionResult::Success;
                            return Flow::Cancel;
                        }
                    }
                }
            }
        }

        // 3b. Copycat material apply / wrench extract on Create: Connected copycats.
        if silo_and_copycats::is_copycat(&block_id)
            && silo_and_copycats::handle_copycat_click(
                host,
                level,
                &dim,
                click.pos,
                player,
                click.hand,
                held_id.as_deref(),
            )
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 4. Wrench interactions on Create: Connected blocks.
        if held_id.as_deref() == Some("create:wrench") && block_id.starts_with("create_connected:")
        {
            if is_filled_fan_catalyst(&block_id) {
                if let Some(key) = host.block_key("create_connected:empty_fan_catalyst") {
                    let next_state = {
                        let facts = host.block_states();
                        facts.states_of(key).and_then(|r| r.iter().next())
                    };
                    if let Some(next_state) = next_state {
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        let _ = player.tell(
                            host,
                            Text::translate("create_connected.sunrise.fan_catalyst.emptied", vec![]),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }

            // Upstream's scroll value boxes, as a sneaking wrench: a Centrifugal Clutch's speed
            // threshold, a Freewheel Clutch's or Kinetic Battery's rotation direction.
            if sneaking
                && matches!(
                    block_id.as_str(),
                    "create_connected:centrifugal_clutch"
                        | "create_connected:freewheel_clutch"
                        | "create_connected:kinetic_battery"
                )
                && let Some(be) = host.block_entity(level, click.pos)
            {
                let cur = be.data(&*host).and_then(|d| match d.get(&"ScrollValue".into()) {
                    Some(Tag::Int(n)) => Some(*n),
                    _ => None,
                });
                let (next, text) = if block_id == "create_connected:centrifugal_clutch" {
                    let next = cycle_centrifugal_threshold(
                        cur.unwrap_or(kinetics::CENTRIFUGAL_DEFAULT_THRESHOLD),
                    );
                    (
                        next,
                        Text::translate(
                            "create_connected.sunrise.centrifugal_clutch.threshold",
                            vec![Text::literal(next.to_string())],
                        ),
                    )
                } else {
                    let next = i32::from(cur.unwrap_or(0) == 0);
                    let name = if next == 0 { "clockwise" } else { "counterclockwise" };
                    let key = if block_id == "create_connected:freewheel_clutch" {
                        "create_connected.sunrise.freewheel_clutch.direction"
                    } else {
                        "create_connected.sunrise.kinetic_battery.direction"
                    };
                    (next, Text::translate(key, vec![Text::literal(name)]))
                };
                let _ = be.merge_data(host, Compound::from([("ScrollValue".into(), Tag::Int(next))]));
                // The clutches read the setting on their next tick; the battery's part reads it now.
                let _ = create_kinetics::refresh(host, level, click.pos);
                let _ = player.action_bar(host, text);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }

            // `OverstressClutchBlock.onWrenched`: a wrench resets an uncoupled clutch once its
            // network is no longer overstressed.
            if block_id == "create_connected:overstress_clutch" && !sneaking {
                let cur = {
                    let facts = host.block_states();
                    ClutchState::parse(state.property(&facts, "state").ok().flatten().unwrap_or("coupled"))
                };
                let overstressed =
                    create_kinetics::stress(level, click.pos).is_some_and(|s| s.overstressed);
                let next = overstress_clutch_reset(cur, overstressed);
                if next != cur {
                    let ns = {
                        let facts = host.block_states();
                        state.with(&facts, "state", next.name()).ok()
                    };
                    if let Some(ns) = ns {
                        let _ = level.set_block(host, click.pos, ns, flags);
                    }
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }

            let next_state = {
                let facts = host.block_states();
                if block_id == "create_connected:brass_gearbox" && sneaking {
                    let axis = state.property(&facts, "axis").ok().flatten().unwrap_or("y");
                    brass_gearbox_hit_prop(axis, click.hit.face).and_then(|prop| {
                        let cur = state.property(&facts, prop).ok().flatten().unwrap_or("false");
                        let next = if cur == "true" { "false" } else { "true" };
                        state.with(&facts, prop, next).ok()
                    })
                } else if matches!(
                    block_id.as_str(),
                    "create_connected:crank_wheel" | "create_connected:large_crank_wheel"
                ) {
                    let facing = state
                        .property(&facts, "facing")
                        .ok()
                        .flatten()
                        .unwrap_or("north");
                    let next_facing = if sneaking || !matches!(facing, "north" | "south" | "east" | "west") {
                        cycle_six_way(facing)
                    } else {
                        rotate_horizontal(facing)
                    };
                    let next_axis = axis_of_facing(next_facing);
                    state
                        .with(&facts, "facing", next_facing)
                        .and_then(|s| s.with(&facts, "axis", next_axis))
                        .ok()
                } else if block_id == "create_connected:brass_chute" {
                    let cur = state
                        .property(&facts, "shape")
                        .ok()
                        .flatten()
                        .unwrap_or("normal");
                    state.with(&facts, "shape", cycle_chute_shape(cur)).ok()
                } else if block_id == "create_connected:item_silo" {
                    let cur = state
                        .property(&facts, "large")
                        .ok()
                        .flatten()
                        .unwrap_or("false");
                    let next = if cur == "true" { "false" } else { "true" };
                    state.with(&facts, "large", next).ok()
                } else if matches!(
                    block_id.as_str(),
                    "create_connected:fluid_vessel" | "create_connected:creative_fluid_vessel"
                ) {
                    let cur = state
                        .property(&facts, "shape")
                        .ok()
                        .flatten()
                        .unwrap_or("plain");
                    let next = if cur == "plain" { "window" } else { "plain" };
                    state.with(&facts, "shape", next).ok()
                } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                    if matches!(axis, "x" | "y" | "z") {
                        state.with(&facts, "axis", cycle_axis(axis)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                    } else if matches!(facing, "up" | "down") {
                        state.with(&facts, "facing", cycle_six_way(facing)).ok()
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                let _ = create_kinetics::refresh(host, level, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn notify_linked_input_neighbors(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: mod_api::BlockState,
) {
    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    let (face, facing) = {
        let facts = host.block_states();
        (
            state
                .property(&facts, "face")
                .ok()
                .flatten()
                .unwrap_or("wall")
                .to_owned(),
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .unwrap_or("north")
                .to_owned(),
        )
    };
    let attached_dir = match face.as_str() {
        "floor" => Direction::Down,
        "ceiling" => Direction::Up,
        _ => match facing.as_str() {
            "north" => Direction::South,
            "south" => Direction::North,
            "west" => Direction::East,
            _ => Direction::West,
        },
    };
    let off = direction_offset(attached_dir);
    let attached_pos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
    let _ = level.update_neighbors(host, attached_pos, state, NeighbourUpdate::Neighbours);
}

/// `KineticBatteryBlock.updatePower` and `KineticBatteryBlockEntity.tick` for the batteries of
/// `dim`: each takes its power from a redstone signal or a battery beside it along its facing,
/// then charges from or discharges into its network and shows its crude level.
fn tick_batteries(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    const LEVELS: [&str; 6] = ["0", "1", "2", "3", "4", "5"];
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let positions: Vec<[i32; 3]> = BATTERIES.with_borrow(|m| {
        m.keys()
            .filter(|(d, _)| d == dim)
            .map(|(_, p)| *p)
            .collect()
    });
    let is_battery = |host: &dyn ServerHost, pos: [i32; 3]| -> bool {
        level
            .block_state(host, pos)
            .and_then(|s| s.block().id(host))
            == Some("create_connected:kinetic_battery")
    };

    // 1. Power, from a redstone signal or one less than a battery beside it along its facing.
    for &pos in &positions {
        if !is_battery(&*host, pos) {
            continue;
        }
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        let (facing, power) = {
            let facts = host.block_states();
            (
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .unwrap_or("north")
                    .to_owned(),
                state
                    .property(&facts, "power")
                    .ok()
                    .flatten()
                    .and_then(|p| p.parse::<u8>().ok())
                    .unwrap_or(0),
            )
        };
        let mut neighbours = Vec::new();
        let front = create_kinetics::parse_direction(&facing).unwrap_or(Direction::North);
        for face in [front, engine::opposite_direction(front)] {
            let off = direction_offset(face);
            let npos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
            if !is_battery(&*host, npos) {
                continue;
            }
            if let Some(ns) = level.block_state(&*host, npos) {
                let facts = host.block_states();
                if ns.property(&facts, "facing").ok().flatten() == Some(facing.as_str()) {
                    neighbours.push(
                        ns.property(&facts, "power")
                            .ok()
                            .flatten()
                            .and_then(|p| p.parse::<u8>().ok())
                            .unwrap_or(0),
                    );
                }
            }
        }
        let want = battery_power(level.has_neighbor_signal(&*host, pos), &neighbours);
        if want != power {
            let next = {
                let facts = host.block_states();
                state.with(&facts, "power", &want.to_string()).ok()
            };
            if let Some(next) = next {
                let _ = level.set_block(host, pos, next, flags);
            }
        }
    }

    // 2. Read each battery's mode, then the networks the discharging ones drive.
    struct Cell {
        pos: [i32; 3],
        charge: f64,
        discharging: bool,
        speed: f32,
    }
    let mut cells = Vec::new();
    for &pos in &positions {
        if !is_battery(&*host, pos) {
            continue;
        }
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        let power = {
            let facts = host.block_states();
            state
                .property(&facts, "power")
                .ok()
                .flatten()
                .and_then(|p| p.parse::<u8>().ok())
                .unwrap_or(0)
        };
        let charge = BATTERIES.with_borrow(|m| m.get(&(dim.to_owned(), pos)).copied().unwrap_or(0.0));
        let speed = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
        cells.push(Cell {
            pos,
            charge,
            discharging: power > 0,
            speed,
        });
    }
    // Batteries on one network split what its other sources cannot cover. `create::api` does not
    // name a network, so batteries whose network reports the same load are taken as one.
    let loads: Vec<Option<(f32, f32)>> = cells
        .iter()
        .map(|c| {
            if c.discharging && c.charge > 0.0 {
                create_kinetics::stress(level, c.pos).map(|s| (s.impact, s.capacity))
            } else {
                None
            }
        })
        .collect();
    for (i, cell) in cells.iter_mut().enumerate() {
        if cell.speed == 0.0 {
            continue;
        }
        let next = if cell.discharging {
            match loads[i] {
                Some((applied, capacity)) => {
                    let sharing = loads
                        .iter()
                        .flatten()
                        .filter(|(a, c)| a.to_bits() == applied.to_bits() && c.to_bits() == capacity.to_bits())
                        .count();
                    battery_discharge_tick(
                        cell.charge,
                        cell.speed,
                        battery_consumed_stress(applied, capacity, sharing),
                    )
                }
                None => cell.charge,
            }
        } else {
            let theoretical = create_kinetics::theoretical_speed(level, cell.pos).unwrap_or(0.0);
            let capacity = create_kinetics::stress(level, cell.pos).map_or(0.0, |s| s.capacity);
            battery_charge_tick(cell.charge, cell.speed, theoretical, capacity)
        };
        cell.charge = next;
    }

    // 3. Store the levels and show the crude one.
    for cell in &cells {
        BATTERIES.with_borrow_mut(|m| {
            m.insert((dim.to_owned(), cell.pos), cell.charge.clamp(0.0, BATTERY_MAX_LEVEL));
        });
        let Some(state) = level.block_state(&*host, cell.pos) else {
            continue;
        };
        let crude = LEVELS[battery_crude_level(cell.charge, 5).min(5) as usize];
        let next = {
            let facts = host.block_states();
            if state.property(&facts, "level").ok().flatten() == Some(crude) {
                None
            } else {
                state.with(&facts, "level", crude).ok()
            }
        };
        if let Some(next) = next {
            let _ = level.set_block(host, cell.pos, next, flags);
        }
    }
}

fn dir_name(face: [i32; 3]) -> &'static str {
    match face {
        [0, -1, 0] => "down",
        [0, 1, 0] => "up",
        [0, 0, -1] => "north",
        [0, 0, 1] => "south",
        [-1, 0, 0] => "west",
        _ => "east",
    }
}

fn write_state() -> mod_api::Compound {
    let batteries = BATTERIES.with_borrow(|m| {
        saved::list(m.iter().map(|((dim, pos), charge)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Level", Tag::Double(charge.to_bits()));
            c
        }))
    });
    let bridges = BRIDGE_LINKS.with_borrow(|m| {
        saved::list(m.iter().map(|((ddim, dpos), (sdim, spos))| {
            let mut c = saved::at(ddim, *dpos);
            saved::put(&mut c, "SrcDim", Tag::String(sdim.as_str().into()));
            saved::put(&mut c, "SrcX", Tag::Int(spos[0]));
            saved::put(&mut c, "SrcY", Tag::Int(spos[1]));
            saved::put(&mut c, "SrcZ", Tag::Int(spos[2]));
            c
        }))
    });
    let mut data = mod_api::Compound::from([
        ("Batteries".into(), batteries),
        ("BridgeLinks".into(), bridges),
    ]);
    silo_and_copycats::write_saved(&mut data);
    data
}

fn read_state(data: &mod_api::Compound) {
    BATTERIES.with_borrow_mut(|m| {
        for c in saved::entries(data, "Batteries") {
            if let Some(place) = saved::place(c) {
                m.insert(place, match c.get(&"Level".into()) {
                    Some(Tag::Double(bits)) => f64::from_bits(*bits),
                    _ => 0.0,
                }
                .clamp(0.0, BATTERY_MAX_LEVEL));
            }
        }
    });
    BRIDGE_LINKS.with_borrow_mut(|m| {
        for c in saved::entries(data, "BridgeLinks") {
            if let (Some(dest), Some(sdim)) = (saved::place(c), saved::text(c, "SrcDim")) {
                let spos = [
                    saved::int(c, "SrcX"),
                    saved::int(c, "SrcY"),
                    saved::int(c, "SrcZ"),
                ];
                m.insert(dest, (sdim, spos));
            }
        }
    });
    silo_and_copycats::read_saved(data);
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}
