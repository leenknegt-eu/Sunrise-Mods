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
mod placement;
mod saved;
mod silo_and_copycats;

use engine::{
    battery_levels, cycle_axis, fill_fan_catalyst, is_filled_fan_catalyst, link_redstone_input,
    rotate_horizontal, special_item_placement,
};
use mod_api::{
    self, BlockChangedEvent, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide,
    InteractionResult, LevelHost, LevelTickPostEvent, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

const MAX_BATTERY_CHARGE: u32 = 1200;

thread_local! {
    /// Stored charge per kinetic battery position `(dimension, pos) -> charge (0..=1200)`.
    static BATTERIES: RefCell<HashMap<(String, [i32; 3]), u32>> = RefCell::new(HashMap::new());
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
        saved::register(r, "create_connected:machines");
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
                m.remove(&(dim, pos));
            });
        } else if !old_bat && new_bat {
            BATTERIES.with_borrow_mut(|m| {
                m.entry((dim, pos)).or_insert(0);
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
        let positions: Vec<[i32; 3]> = BATTERIES.with_borrow(|m| {
            m.keys()
                .filter(|(d, _)| d == &dim)
                .map(|(_, p)| *p)
                .collect()
        });
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for pos in positions {
            let redstone_on = level.has_neighbor_signal(&*host, pos);
            let cur_charge = BATTERIES.with_borrow(|m| m.get(&(dim.clone(), pos)).copied().unwrap_or(0));
            let next_charge = if redstone_on && cur_charge > 0 {
                // Discharge mode: drives Create shafts at 32 RPM / 512 SU while draining charge.
                kinetics::set_battery_discharging(host, level, pos, true);
                let next = cur_charge.saturating_sub(2);
                BATTERIES.with_borrow_mut(|m| {
                    m.insert((dim.clone(), pos), next);
                });
                if next == 0 {
                    kinetics::set_battery_discharging(host, level, pos, false);
                }
                next
            } else {
                kinetics::set_battery_discharging(host, level, pos, false);
                let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
                let delta = (rpm / 16.0).round() as u32;
                if delta == 0 {
                    continue;
                }
                BATTERIES.with_borrow_mut(|m| {
                    let entry = m.entry((dim.clone(), pos)).or_insert(0);
                    *entry = entry.saturating_add(delta).min(MAX_BATTERY_CHARGE);
                    *entry
                })
            };
            let (lvl_str, pow_str) = battery_levels(next_charge, MAX_BATTERY_CHARGE);
            if let Some(state) = level.block_state(&*host, pos) {
                let updated = {
                    let facts = host.block_states();
                    let cur_lvl = state.property(&facts, "level").ok().flatten();
                    let cur_pow = state.property(&facts, "power").ok().flatten();
                    if cur_lvl != Some(lvl_str) || cur_pow != Some(pow_str) {
                        state
                            .with(&facts, "level", lvl_str)
                            .and_then(|s| s.with(&facts, "power", pow_str))
                            .ok()
                    } else {
                        None
                    }
                };
                if let Some(next_state) = updated {
                    let _ = level.set_block(host, pos, next_state, flags);
                }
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
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1b. Hand-cranking Crank Wheel & Large Crank Wheel.
        if held_id.is_none()
            && matches!(
                block_id.as_str(),
                "create_connected:crank_wheel" | "create_connected:large_crank_wheel"
            )
            && kinetics::crank_wheel_click(host, level, click.pos)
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

        // 1. Linked Transmitter upgrades vanilla levers/buttons in-place.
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
                                    m.insert((dim.clone(), target_pos), MAX_BATTERY_CHARGE);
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
                        let _ = player.tell(host, Text::literal("Emptied Fan Catalyst"));
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }

            let next_state = {
                let facts = host.block_states();
                if block_id == "create_connected:brass_gearbox" && sneaking {
                    let cur = state
                        .property(&facts, "face_1_flipped")
                        .ok()
                        .flatten()
                        .unwrap_or("false");
                    let next = if cur == "true" { "false" } else { "true" };
                    state.with(&facts, "face_1_flipped", next).ok()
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
                } else if block_id == "create_connected:overstress_clutch" && sneaking {
                    let cur = state
                        .property(&facts, "state")
                        .ok()
                        .flatten()
                        .unwrap_or("coupled");
                    let next = if cur == "coupled" {
                        "uncoupled"
                    } else {
                        "coupled"
                    };
                    state.with(&facts, "state", next).ok()
                } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                    if matches!(axis, "x" | "y" | "z") {
                        state.with(&facts, "axis", cycle_axis(axis)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                    } else {
                        None
                    }
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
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

fn write_state() -> mod_api::Compound {
    let batteries = BATTERIES.with_borrow(|m| {
        saved::list(m.iter().map(|((dim, pos), charge)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Charge", Tag::Int(*charge as i32));
            c
        }))
    });
    let mut data = mod_api::Compound::from([("Batteries".into(), batteries)]);
    silo_and_copycats::write_saved(&mut data);
    data
}

fn read_state(data: &mod_api::Compound) {
    BATTERIES.with_borrow_mut(|m| {
        for c in saved::entries(data, "Batteries") {
            if let Some(place) = saved::place(c) {
                m.insert(place, saved::int(c, "Charge").max(0) as u32);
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
