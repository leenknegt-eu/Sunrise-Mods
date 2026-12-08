//! Create: Diesel Generators native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod engines;
mod fuel;
mod held;
mod machines;
mod placement;
mod saved;

use engine::{
    CDG_RECIPE_TYPES, OilDeposit, parse_tool_transform_recipe, rotate_horizontal, vanilla_dye_color,
};
use mod_api::{
    self, BlockChangedEvent, BlockDropsEvent, BlockUpdateFlags, Compound, Flow, Hand, Hooks,
    HostBlockStates, HostSide, InteractionResult, ItemKey, ItemStack, LevelHost, PlayerRef,
    PlayerTickPostEvent, Registrar, RegistrationContext, RightClickBlockEvent,
    RightClickItemEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

static CANISTER_ITEM: OnceLock<ItemKey> = OnceLock::new();

thread_local! {
    /// Cumulative crude oil extracted per chunk `(dimension, cx, cz) -> mB`.
    static OIL_EXTRACTED: RefCell<HashMap<(String, i32, i32), u32>> = RefCell::new(HashMap::new());
}

pub fn remaining_oil(dim: &str, cx: i32, cz: i32, deposit: OilDeposit) -> Option<u32> {
    let used = OIL_EXTRACTED.with_borrow(|m| m.get(&(dim.to_owned(), cx, cz)).copied().unwrap_or(0));
    deposit.remaining_mb(used)
}

pub fn record_oil_extracted(dim: &str, cx: i32, cz: i32, add: u32) {
    if add == 0 {
        return;
    }
    OIL_EXTRACTED.with_borrow_mut(|m| {
        let entry = m.entry((dim.to_owned(), cx, cz)).or_insert(0);
        *entry = entry.saturating_add(add);
    });
}

#[derive(Default)]
struct DieselGenerators;

#[mod_api::sunrise_mod]
impl Hooks for DieselGenerators {
    fn standalone_models(
        &self,
        _cx: &RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, engines::partial_models());
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, engines::partial_models());
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let _ = CANISTER_ITEM.set(r.item_key(machines::CANISTER));
        placement::register(r);
        machines::register(r);
        saved::register(r, "createdieselgenerators:machines");
        for id in CDG_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
    }

    fn level_load(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        OIL_EXTRACTED.with_borrow_mut(HashMap::clear);
    }

    fn block_changed(&self, _level: &dyn LevelHost, _event: &mut BlockChangedEvent) {}

    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if level.state_block(event.state) != Some(machines::CANISTER) {
            return Flow::Continue;
        }
        let Some(be_data) = event.block_entity_data else {
            return Flow::Continue;
        };
        let Some(fluids_tag) = be_data.get(&"fluids".into()) else {
            return Flow::Continue;
        };
        let (fid, amt) = machines::read_tank(be_data, 0);
        if fid.is_none() || amt <= 0 {
            return Flow::Continue;
        }
        for i in 0..event.drops.len() {
            let is_canister = event
                .drops
                .get(i)
                .and_then(|d| d.stack())
                .is_some_and(|s| CANISTER_ITEM.get() == Some(&s.item()));
            if is_canister
                && let Some(mut drop_mut) = event.drops.get_mut(i)
                && let Some(mut item_drop) = drop_mut.to_item_drop()
            {
                let patch = Compound::from([(
                    "minecraft:custom_data".into(),
                    Tag::Compound(Compound::from([("fluids".into(), fluids_tag.clone())])),
                )]);
                if item_drop.stack.apply_components(&patch).is_ok() {
                    let _ = drop_mut.set_stack(item_drop.stack);
                }
                break;
            }
        }
        Flow::Continue
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let ent = event.player.entity();
        if ent.on_ground(&*host) != Some(true) {
            return;
        }
        let Some(pos) = ent.position(&*host) else {
            return;
        };
        let Some(level) = ent.level(&*host) else {
            return;
        };
        let under = [
            pos[0].floor() as i32,
            (pos[1] - 0.2).floor() as i32,
            pos[2].floor() as i32,
        ];
        let on_asphalt = level
            .block_state(&*host, under)
            .and_then(|s| s.block().id(&*host))
            .is_some_and(|id| {
                matches!(
                    id,
                    "createdieselgenerators:asphalt_block"
                        | "createdieselgenerators:asphalt_slab"
                        | "createdieselgenerators:asphalt_stairs"
                )
            });
        if on_asphalt && let Some(vel) = ent.delta_movement(&*host) {
            let h = vel[0].hypot(vel[2]);
            if h > 0.02 && h < 0.35 {
                let _ = ent.set_delta_movement(host, [vel[0] * 1.15, vel[1], vel[2] * 1.15]);
                let _ = ent.sync_velocity(host);
            }
        }
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(held_id) = held_id else {
            return Flow::Continue;
        };

        // 1. Oil Scanner: deterministic deposit + depleted remaining amount.
        if held_id == "createdieselgenerators:oil_scanner" {
            if let Some(pos) = player.entity().position(&*host) {
                let dim = player
                    .level(&*host)
                    .and_then(|l| l.dimension().id(&*host))
                    .unwrap_or("minecraft:overworld")
                    .to_owned();
                let cx = (pos[0].floor() as i32).div_euclid(16);
                let cz = (pos[2].floor() as i32).div_euclid(16);
                let deposit = OilDeposit::sample_chunk(cx, cz);
                let used = OIL_EXTRACTED
                    .with_borrow(|m| m.get(&(dim, cx, cz)).copied().unwrap_or(0));
                let (key, args) = deposit.describe_parts(used);
                let _ = player.tell(
                    host,
                    Text::translate(key, args.into_iter().map(Text::literal).collect()),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2. Hammer & Wire Cutters offhand recipe processing.
        if matches!(
            held_id.as_str(),
            "createdieselgenerators:hammer" | "createdieselgenerators:wire_cutters"
        ) && try_tool_offhand_recipe(host, player, click.hand, &held_id)
        {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Chemical Sprayer & Chemical Sprayer Lighter spraying stored fuel.
        if matches!(
            held_id.as_str(),
            "createdieselgenerators:chemical_sprayer"
                | "createdieselgenerators:chemical_sprayer_lighter"
        ) && try_spray_fuel(
            host,
            player,
            click.hand,
            held_id == "createdieselgenerators:chemical_sprayer_lighter",
        ) {
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        Flow::Continue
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

        // 1a. Distillation Controller converts Create Fluid Tank into Distillation Tank.
        if block_id == "create:fluid_tank"
            && held_id.as_deref() == Some("createdieselgenerators:distillation_controller")
        {
            if let Some(key) = host.block_key(machines::DISTILLATION_TANK) {
                let next_state = {
                    let facts = host.block_states();
                    facts.states_of(key).and_then(|r| r.iter().next())
                };
                if let Some(next_state) = next_state {
                    if !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    level.play_sound(
                        host,
                        "minecraft:block.copper.place",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        1.1,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::translate("createdieselgenerators.sunrise.distillation.converted", vec![]),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 1b. Create Shaft -> Andesite Girder Encased Shaft / Powered Engine Shaft.
        if block_id == "create:shaft"
            && let Some(ref item_id) = held_id
        {
            let target_id = if item_id == "createdieselgenerators:andesite_girder" {
                Some((machines::GIRDER_SHAFT, true))
            } else if item_id == "createdieselgenerators:engine_piston"
                || (sneaking && item_id == "createdieselgenerators:huge_diesel_engine")
            {
                Some((machines::POWERED_SHAFT, item_id == "createdieselgenerators:engine_piston"))
            } else {
                None
            };
            if let Some((target, consume)) = target_id
                && let Some(key) = host.block_key(target)
            {
                let axis = {
                    let facts = host.block_states();
                    state
                        .property(&facts, "axis")
                        .ok()
                        .flatten()
                        .unwrap_or("y")
                        .to_owned()
                };
                let next_state = {
                    let facts = host.block_states();
                    facts
                        .states_of(key)
                        .and_then(|r| r.iter().next())
                        .map(|s| s.with(&facts, "axis", &axis).unwrap_or(s))
                };
                if let Some(ns) = next_state {
                    if consume && !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, ns, flags);
                    level.play_sound(
                        host,
                        "minecraft:block.iron.place",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.75,
                        1.1,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 1c. Lighter & Chemical Sprayer Lighter ignition on blocks.
        if matches!(
            held_id.as_deref(),
            Some("createdieselgenerators:lighter")
                | Some("createdieselgenerators:chemical_sprayer_lighter")
        ) {
            let is_lighter = held_id.as_deref() == Some("createdieselgenerators:lighter");
            // Check if clicking an unlit campfire / candle / burner.
            let lit_target = {
                let facts = host.block_states();
                if state.property(&facts, "lit").ok().flatten() == Some("false") {
                    state.with(&facts, "lit", "true").ok()
                } else {
                    None
                }
            };
            if let Some(lit_state) = lit_target {
                let ok = if is_lighter {
                    damage_held_tool(host, player, click.hand, 1)
                } else {
                    consume_sprayer_fuel(host, player, click.hand, 25)
                };
                if ok {
                    let _ = level.set_block(host, click.pos, lit_state, flags);
                    level.play_sound(
                        host,
                        "minecraft:item.flintandsteel.use",
                        center(click.pos),
                        SoundSource::Blocks,
                        1.0,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else {
                let target_pos = [
                    click.pos[0] + click.hit.face[0],
                    click.pos[1] + click.hit.face[1],
                    click.pos[2] + click.hit.face[2],
                ];
                let is_air = level
                    .block_state(&*host, target_pos)
                    .and_then(|s| s.block().id(&*host).map(str::to_owned))
                    .is_some_and(|id| {
                        matches!(
                            id.as_str(),
                            "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                        )
                    });
                if is_air
                    && let Some(fire_key) = host.block_key("minecraft:fire")
                {
                    let fire_state = {
                        let facts = host.block_states();
                        facts.states_of(fire_key).and_then(|r| r.iter().next())
                    };
                    if let Some(fs) = fire_state {
                        let ok = if is_lighter {
                            damage_held_tool(host, player, click.hand, 1)
                        } else {
                            consume_sprayer_fuel(host, player, click.hand, 25)
                        };
                        if ok {
                            let _ = level.set_block(host, target_pos, fs, flags);
                            level.play_sound(
                                host,
                                "minecraft:item.flintandsteel.use",
                                center(target_pos),
                                SoundSource::Blocks,
                                1.0,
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

        if !block_id.starts_with("createdieselgenerators:") {
            return Flow::Continue;
        }

        // 1d. Chemical Sprayer filling from any CDG fluid block.
        if matches!(
            held_id.as_deref(),
            Some("createdieselgenerators:chemical_sprayer")
                | Some("createdieselgenerators:chemical_sprayer_lighter")
        ) && let Some(be) = host.block_entity(level, click.pos)
        {
            let data = be.data(&*host).unwrap_or_default();
            let (fid, amt) = machines::read_tank(&data, 0);
            if let Some(ref fid) = fid
                && amt >= 100
                && fill_sprayer_from_tank(host, player, click.hand, fid, amt)
            {
                let rem = amt - 100.min(amt);
                let rem_f = (rem > 0).then_some(fid.as_str());
                let _ = be.merge_data(
                    host,
                    Compound::from([("fluids".into(), machines::make_tank_list(&[(rem_f, rem)]))]),
                );
                level.play_sound(
                    host,
                    "minecraft:item.bucket.fill",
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

        // 2. Bucket fill / drain & inspection on fluid machines.
        if let Some(cap_mb) = match block_id.as_str() {
            machines::DIESEL_ENGINE
            | machines::LARGE_DIESEL_ENGINE
            | machines::HUGE_DIESEL_ENGINE
            | machines::BURNER => Some(1_000_i32),
            machines::CANISTER
            | machines::DISTILLATION_TANK
            | machines::BULK_FERMENTER
            | machines::PUMPJACK_HEAD => Some(4_000_i32),
            machines::OIL_BARREL => Some(8_000_i32),
            _ => None,
        } && let Some(be) = host.block_entity(level, click.pos)
        {
            let data = be.data(&*host).unwrap_or_default();
            let (cur_f, cur_amt) = machines::read_tank(&data, 0);
            let t1 = machines::read_tank(&data, 1);
            let t2 = machines::read_tank(&data, 2);
            if let Some(ref item_id) = held_id {
                if item_id.ends_with("_bucket") && item_id != "minecraft:bucket" {
                    let fid = item_id.trim_end_matches("_bucket");
                    let accepted = if matches!(
                        block_id.as_str(),
                        machines::DIESEL_ENGINE
                            | machines::LARGE_DIESEL_ENGINE
                            | machines::HUGE_DIESEL_ENGINE
                            | machines::BURNER
                    ) {
                        engines::fuel_for(&*host, fid).is_some()
                    } else {
                        true
                    };
                    if accepted
                        && (cur_f.is_none() || cur_f.as_deref() == Some(fid))
                        && cur_amt + 1_000 <= cap_mb
                        && held::empty_one(host, player, click.hand, item_id)
                    {
                        let next_amt = cur_amt + 1_000;
                        let tag = if block_id == machines::DISTILLATION_TANK {
                            machines::make_tank_list(&[
                                (Some(fid), next_amt),
                                (t1.0.as_deref(), t1.1),
                                (t2.0.as_deref(), t2.1),
                            ])
                        } else if block_id == machines::BULK_FERMENTER {
                            machines::make_tank_list(&[
                                (Some(fid), next_amt),
                                (t1.0.as_deref(), t1.1),
                            ])
                        } else {
                            machines::make_tank_list(&[(Some(fid), next_amt)])
                        };
                        let _ = be.merge_data(host, Compound::from([("fluids".into(), tag)]));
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
                                "createdieselgenerators.sunrise.tank.filled",
                                vec![
                                    Text::literal(fid.to_owned()),
                                    Text::literal(next_amt.to_string()),
                                    Text::literal(cap_mb.to_string()),
                                ],
                            ),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "minecraft:bucket" {
                    let take_idx = if block_id == machines::DISTILLATION_TANK {
                        if t2.1 >= 1_000 { 2 } else { 1 }
                    } else if block_id == machines::BULK_FERMENTER {
                        1
                    } else {
                        0
                    };
                    let (tf, ta) = machines::read_tank(&data, take_idx);
                    if let Some(ref fid) = tf
                        && ta >= 1_000
                        && let Some(b_stack) = held::stack(&*host, &format!("{fid}_bucket"), 1)
                        && held::use_one(host, player, click.hand)
                    {
                        let _ = player.give_stack(host, b_stack);
                        let rem = ta - 1_000;
                        let rem_f = (rem > 0).then_some(fid.as_str());
                        let tag = if block_id == machines::DISTILLATION_TANK {
                            if take_idx == 1 {
                                machines::make_tank_list(&[
                                    (cur_f.as_deref(), cur_amt),
                                    (rem_f, rem),
                                    (t2.0.as_deref(), t2.1),
                                ])
                            } else {
                                machines::make_tank_list(&[
                                    (cur_f.as_deref(), cur_amt),
                                    (t1.0.as_deref(), t1.1),
                                    (rem_f, rem),
                                ])
                            }
                        } else if block_id == machines::BULK_FERMENTER {
                            machines::make_tank_list(&[
                                (cur_f.as_deref(), cur_amt),
                                (rem_f, rem),
                            ])
                        } else {
                            machines::make_tank_list(&[(rem_f, rem)])
                        };
                        let _ = be.merge_data(host, Compound::from([("fluids".into(), tag)]));
                        level.play_sound(
                            host,
                            "minecraft:item.bucket.fill",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            } else if held_id.is_none() {
                if block_id == machines::DISTILLATION_TANK {
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "createdieselgenerators.sunrise.distillation.status",
                            vec![
                                Text::literal(cur_amt.to_string()),
                                Text::literal(t1.1.to_string()),
                                Text::literal(t2.1.to_string()),
                            ],
                        ),
                    );
                } else if let Some(fid) = cur_f {
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "createdieselgenerators.sunrise.tank.status",
                            vec![
                                Text::literal(fid),
                                Text::literal(cur_amt.to_string()),
                                Text::literal(cap_mb.to_string()),
                            ],
                        ),
                    );
                } else {
                    let _ = player.action_bar(
                        host,
                        Text::translate(
                            "createdieselgenerators.sunrise.tank.empty",
                            vec![Text::literal(cap_mb.to_string())],
                        ),
                    );
                }
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2b. Engine upgrades (`engine_silencer`, `engine_turbocharger`).
        if let Some(kind) = engines::kind_of(&block_id)
            && let Some(ref item_id) = held_id
            && let Some(upgrade) = fuel::Upgrade::from_item(item_id)
            && engines::can_take(kind, upgrade)
            && engines::try_install_upgrade(host, level, click.pos, state, kind, upgrade, |h| {
                held::use_one(h, player, click.hand)
            })
        {
            level.play_sound(
                host,
                "minecraft:block.lever.click",
                center(click.pos),
                SoundSource::Blocks,
                0.7,
                1.15,
                None,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        // 3. Oil Barrel dyeing.
        if block_id == "createdieselgenerators:oil_barrel" {
            if let Some(ref item_id) = held_id {
                if let Some(color) = vanilla_dye_color(item_id) {
                    let next_state = {
                        let facts = host.block_states();
                        state.with(&facts, "color", color).ok()
                    };
                    if let Some(next_state) = next_state {
                        if !held::use_one(host, player, click.hand) {
                            return Flow::Continue;
                        }
                        let _ = level.set_block(host, click.pos, next_state, flags);
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        // 4. Basin Lid toggle on bare-hand click.
        if block_id == "createdieselgenerators:basin_lid" && held_id.is_none() {
            let next_state = {
                let facts = host.block_states();
                let cur = state
                    .property(&facts, "open")
                    .ok()
                    .flatten()
                    .unwrap_or("false");
                let next = if cur == "true" { "false" } else { "true" };
                state.with(&facts, "open", next).ok()
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.iron_trapdoor.open",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 5. Wrench rotation, shaft un-encasing, engine upgrade removal, & engine pipe toggle.
        if held_id.as_deref() == Some("create:wrench") {
            if sneaking
                && matches!(
                    block_id.as_str(),
                    machines::GIRDER_SHAFT | machines::POWERED_SHAFT
                )
                && let Some(shaft_key) = host.block_key("create:shaft")
            {
                let axis = {
                    let facts = host.block_states();
                    state
                        .property(&facts, "axis")
                        .ok()
                        .flatten()
                        .unwrap_or("y")
                        .to_owned()
                };
                let next_state = {
                    let facts = host.block_states();
                    facts
                        .states_of(shaft_key)
                        .and_then(|r| r.iter().next())
                        .map(|s| s.with(&facts, "axis", &axis).unwrap_or(s))
                };
                if let Some(ns) = next_state {
                    let _ = level.set_block(host, click.pos, ns, flags);
                    if block_id == machines::GIRDER_SHAFT
                        && player.is_creative(&*host) != Some(true)
                        && let Some(st) = held::stack(&*host, "createdieselgenerators:andesite_girder", 1)
                    {
                        let _ = player.give_stack(host, st);
                    }
                    level.play_sound(
                        host,
                        "minecraft:block.iron.break",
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

            if !(block_id == machines::LARGE_DIESEL_ENGINE && sneaking)
                && let Some(kind) = engines::kind_of(&block_id)
                && let Some(removed) = engines::try_remove_upgrade(host, level, click.pos, state, kind)
            {
                if player.is_creative(&*host) != Some(true)
                    && let Some(item_id) = removed.item()
                    && let Some(st) = held::stack(&*host, item_id, 1)
                {
                    let _ = player.give_stack(host, st);
                }
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }

            let next_state = {
                let facts = host.block_states();
                if block_id == machines::LARGE_DIESEL_ENGINE && sneaking {
                    let cur = state
                        .property(&facts, "pipe")
                        .ok()
                        .flatten()
                        .unwrap_or("false");
                    state
                        .with(&facts, "pipe", if cur == "true" { "false" } else { "true" })
                        .ok()
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    if matches!(facing, "north" | "south" | "east" | "west") {
                        state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                    let next_axis = if block_id == machines::POWERED_SHAFT {
                        match axis {
                            "x" => "z",
                            "z" => "y",
                            _ => "x",
                        }
                    } else {
                        if axis == "x" { "z" } else { "x" }
                    };
                    state.with(&facts, "axis", next_axis).ok()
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
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn try_tool_offhand_recipe(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    tool_id: &str,
) -> bool {
    let off = match hand {
        Hand::Main => Hand::Off,
        Hand::Off => Hand::Main,
    };
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(off_stack)) = living.with_hand_item(&*host, off, |s| s.project()) else {
        return false;
    };
    let recipe_type = if tool_id == "createdieselgenerators:hammer" {
        "createdieselgenerators:hammering"
    } else {
        "createdieselgenerators:wire_cutting"
    };
    let recipes = host.recipes_of_type(recipe_type);
    let mut matched_result: Option<ItemStack> = None;
    for r in recipes.iter() {
        if let Some(rule) = parse_tool_transform_recipe(&r.json)
            && let Ok(Some(ing)) = host.recipe_ingredient(&rule.ingredient.to_string())
            && ing.test(&*host, &off_stack)
            && let Ok(Some(res)) = host.recipe_result(&rule.result_json)
        {
            matched_result = Some(res);
            break;
        }
    }
    let Some(res) = matched_result else {
        return false;
    };
    if !held::use_one(host, player, off) {
        return false;
    }
    let _ = damage_held_tool(host, player, hand, 1);
    let _ = player.give_stack(host, res);
    if let (Some(level), Some(pos)) = (player.level(&*host), player.entity().position(&*host)) {
        let snd = if tool_id == "createdieselgenerators:hammer" {
            "minecraft:block.anvil.use"
        } else {
            "minecraft:entity.sheep.shear"
        };
        level.play_sound(host, snd, pos, SoundSource::Players, 0.7, 1.1, None);
    }
    true
}

fn damage_held_tool(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    amount: u32,
) -> bool {
    if player.is_creative(&*host) == Some(true) {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(mut st)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return false;
    };
    let max_d = host.max_damage(st.item()).unwrap_or(250);
    let next_d = st.damage().saturating_add(amount);
    if next_d >= max_d {
        let _ = living.set_hand_item(host, hand, st.shrink(1));
    } else {
        st.set_damage(next_d);
        let _ = living.set_hand_item(host, hand, Some(st));
    }
    true
}

fn read_sprayer_fuel(stack: &ItemStack) -> (Option<String>, i32) {
    let Some(comps) = stack.components() else {
        return (None, 0);
    };
    let Some(Tag::Compound(custom)) = comps.as_nbt().get(&"minecraft:custom_data".into()) else {
        return (None, 0);
    };
    let amt = match custom.get(&"FuelMb".into()) {
        Some(Tag::Int(n)) if *n > 0 => *n,
        _ => 0,
    };
    let fid = match custom.get(&"FuelId".into()) {
        Some(Tag::String(s)) if amt > 0 => Some(s.to_string_lossy()),
        _ => None,
    };
    (fid, amt)
}

fn fill_sprayer_from_tank(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    fid: &str,
    tank_amt: i32,
) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(mut st)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return false;
    };
    let (cur_f, cur_amt) = read_sprayer_fuel(&st);
    if cur_f.as_deref().is_some_and(|c| c != fid) || cur_amt >= 1_000 {
        return false;
    }
    let add = tank_amt.min(100).min(1_000 - cur_amt);
    if add <= 0 {
        return false;
    }
    let next_amt = cur_amt + add;
    let patch = Compound::from([(
        "minecraft:custom_data".into(),
        Tag::Compound(Compound::from([
            ("FuelId".into(), Tag::String(fid.into())),
            ("FuelMb".into(), Tag::Int(next_amt)),
        ])),
    )]);
    if st.apply_components(&patch).is_err() {
        return false;
    }
    let _ = living.set_hand_item(host, hand, Some(st));
    let _ = player.action_bar(
        host,
        Text::translate(
            "createdieselgenerators.sunrise.sprayer.fuel",
            vec![
                Text::literal(fid.to_owned()),
                Text::literal(next_amt.to_string()),
            ],
        ),
    );
    true
}

fn consume_sprayer_fuel(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    cost: i32,
) -> bool {
    if player.is_creative(&*host) == Some(true) {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(mut st)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return false;
    };
    let (fid, cur_amt) = read_sprayer_fuel(&st);
    let Some(fid) = fid else {
        return false;
    };
    if cur_amt < cost {
        return false;
    }
    let next_amt = cur_amt - cost;
    let patch = Compound::from([(
        "minecraft:custom_data".into(),
        Tag::Compound(Compound::from([
            ("FuelId".into(), Tag::String(if next_amt > 0 { fid.as_str() } else { "" }.into())),
            ("FuelMb".into(), Tag::Int(next_amt)),
        ])),
    )]);
    if st.apply_components(&patch).is_err() {
        return false;
    }
    let _ = living.set_hand_item(host, hand, Some(st));
    true
}

fn try_spray_fuel(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    has_lighter: bool,
) -> bool {
    if !consume_sprayer_fuel(host, player, hand, 25) {
        return false;
    }
    if let (Some(level), Some(pos)) = (player.level(&*host), player.entity().position(&*host)) {
        level.play_sound(
            host,
            if has_lighter {
                "minecraft:item.firecharge.use"
            } else {
                "minecraft:block.lava.extinguish"
            },
            pos,
            SoundSource::Players,
            0.7,
            1.2,
            None,
        );
    }
    true
}

fn write_state() -> Compound {
    let oil = OIL_EXTRACTED.with_borrow(|m| {
        saved::list(m.iter().map(|((dim, cx, cz), used)| {
            let mut c = saved::at(dim, [*cx, 0, *cz]);
            saved::put(&mut c, "Used", Tag::Int(*used as i32));
            c
        }))
    });
    Compound::from([("OilExtracted".into(), oil)])
}

fn read_state(data: &Compound) {
    OIL_EXTRACTED.with_borrow_mut(|m| {
        for c in saved::entries(data, "OilExtracted") {
            if let Some((dim, pos)) = saved::place(c) {
                m.insert((dim, pos[0], pos[2]), saved::int(c, "Used").max(0) as u32);
            }
        }
    });
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}
