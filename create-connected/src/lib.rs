//! Create: Connected native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Implements empty/filled fan catalyst filling & wrench emptying (compatible with `create-sunrise`'s
//! `#create:fan_processing_catalysts/*` tags), vertical gearbox & charged kinetic battery placement,
//! linked transmitter upgrades on vanilla levers/buttons, kinetic battery charging from adjacent
//! `create:kinetic` shafts, and wrench cycling on gearboxes, clutches, silos, and fluid vessels.

mod battery;
mod bridge;
mod clicks;
mod create_kinetics;
mod dashboard;
mod engine;
mod figures;
mod filter;
mod held;
mod kinetics;
mod linked_inputs;
mod placement;
mod placing;
mod saved;
mod schematics;
mod silo_and_copycats;
mod vessel;

use engine::{
    ClutchState, cycle_centrifugal_threshold, fill_fan_catalyst, is_filled_fan_catalyst,
    overstress_clutch_reset, pulse_preset_key,
};
use mod_api::{
    self, BlockChangedEvent, BlockUpdateFlags, Compound, Flow, Hand, Hooks,
    HostBlockStates, HostSide, ITEM_FLUIDS, ITEMS, InteractionResult, ItemPlace, LevelHost,
    LevelTickPostEvent, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, Tag, Text, fluid_util,
};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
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
        battery::register(r);
        bridge::register(r);
        dashboard::register(r);
        placing::register(r);
        kinetics::register(r);
        linked_inputs::register(r);
        schematics::register();
        saved::register(r, "create_connected:machines");
    }

    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &kinetics::PARTIAL_MODELS);
        create_kinetics::register_models(event, &linked_inputs::LEVER_MODELS);
    }

    fn component_types(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::ComponentTypesEvent<'_>,
    ) {
        event.register(battery::component_type());
    }

    fn register_range_select_item_model_property(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterRangeSelectItemModelPropertyEvent<'_>,
    ) {
        if let Ok(id) = mod_api::Identifier::parse(battery::LEVEL_PROPERTY) {
            event.register(id, |_: &Tag| {
                Ok(|_: &dyn mod_api::ClientHost, input: &mod_api::ItemModelPropertyInput<'_>| {
                    battery::item_level(input.stack)
                })
            });
        }
    }

    fn item_tooltip(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ItemTooltipEvent<'_>,
    ) {
        battery::tooltip(host, event);
    }

    fn client_tick_post(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ClientTickPostEvent,
    ) {
        dashboard::client_tick(host);
    }

    fn block_drops(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::BlockDropsEvent<'_>,
    ) -> Flow {
        battery::drops(level, event);
        Flow::Continue
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &kinetics::PARTIAL_MODELS);
        create_kinetics::resolve_models(&*host, &linked_inputs::LEVER_MODELS);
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
        battery::clear();
        linked_inputs::clear();
        vessel::clear();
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
        if old_id == Some(battery::BATTERY) && old_id != new_id {
            battery::forget(&dim, pos);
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

        // 1. Linked buttons come out when their time is up.
        linked_inputs::release_buttons(host, level, &dim);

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
        battery::tick(host, level, &dim);
    }

    fn right_click_block(
        &self,
        mut host: HostSide,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        for click in [linked_inputs::right_click, dashboard::right_click, clicks::right_click] {
            if click(host.reborrow(), event) == Flow::Cancel {
                return Flow::Cancel;
            }
        }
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
        let wrench = held_id.as_deref().is_some_and(clicks::is_wrench);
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
            && !wrench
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
            && !wrench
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

        // 1c. Sequenced Pulse Generator preset cycling, Brass Chute status.
        if !wrench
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
        if wrench && block_id.starts_with("create_connected:")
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
        }

        Flow::Continue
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
    let mut data = mod_api::Compound::from([("BridgeLinks".into(), bridges)]);
    battery::write_saved(&mut data);
    silo_and_copycats::write_saved(&mut data);
    data
}

fn read_state(data: &mod_api::Compound) {
    battery::read_saved(data);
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

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_connected", Box::new(super::CreateConnected))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
