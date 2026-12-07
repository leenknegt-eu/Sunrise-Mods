//! Create: Diesel Generators native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers all 7 custom `createdieselgenerators:*` recipe types, implements deterministic chunk
//! oil scanning, distillation controller conversion on Create fluid tanks, oil barrel dyeing, basin lid toggling, and wrench adjustments.

mod create_kinetics;
mod engine;
mod held;
mod machines;
mod placement;

use engine::{CDG_RECIPE_TYPES, OilDeposit, rotate_horizontal, vanilla_dye_color};
use mod_api::{
    self, BlockUpdateFlags, Compound, Flow, Hand, Hooks, HostBlockStates, HostSide,
    InteractionResult, PlayerTickPostEvent, Registrar, RegistrationContext, RightClickBlockEvent,
    RightClickItemEvent, SoundSource, Text,
};

#[derive(Default)]
struct DieselGenerators;

#[mod_api::sunrise_mod]
impl Hooks for DieselGenerators {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        machines::register(r);
        for id in CDG_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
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
        if on_asphalt
            && let Some(vel) = ent.delta_movement(&*host)
        {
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
        if held_id.as_deref() != Some("createdieselgenerators:oil_scanner") {
            return Flow::Continue;
        }
        if let Some(player) = host.player(click.player) {
            if let Some(pos) = player.entity().position(&*host) {
                let cx = (pos[0].floor() as i32).div_euclid(16);
                let cz = (pos[2].floor() as i32).div_euclid(16);
                let deposit = OilDeposit::sample_chunk(cx, cz);
                let _ = player.tell(host, Text::literal(deposit.describe()));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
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
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Distillation Controller converts Create Fluid Tank into Distillation Tank.
        if block_id == "create:fluid_tank"
            && held_id.as_deref() == Some("createdieselgenerators:distillation_controller")
        {
            if let Some(key) = host.block_key("createdieselgenerators:distillation_tank") {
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
                        Text::literal("Converted Fluid Tank to Distillation Tower"),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        if !block_id.starts_with("createdieselgenerators:") {
            return Flow::Continue;
        }

        // 2. Bucket fill / drain & inspection on Engines, Burner, Oil Barrel, Canister, Distillation Tank, Pumpjack Head.
        if let Some(cap_mb) = match block_id.as_str() {
            machines::DIESEL_ENGINE
            | machines::LARGE_DIESEL_ENGINE
            | machines::HUGE_DIESEL_ENGINE
            | machines::BURNER => Some(1_000_i32),
            machines::CANISTER | machines::DISTILLATION_TANK | machines::PUMPJACK_HEAD => {
                Some(4_000_i32)
            }
            machines::OIL_BARREL => Some(8_000_i32),
            _ => None,
        } && let Some(be) = host.block_entity(level, click.pos)
        {
            let data = be.data(&*host).unwrap_or_default();
            let (cur_f, cur_amt) = machines::read_tank(&data, 0);
            if let Some(ref item_id) = held_id {
                if item_id.ends_with("_bucket") && item_id != "minecraft:bucket" {
                    let fid = item_id.trim_end_matches("_bucket");
                    let accepted = if matches!(
                        block_id.as_str(),
                        machines::DIESEL_ENGINE
                            | machines::LARGE_DIESEL_ENGINE
                            | machines::HUGE_DIESEL_ENGINE
                    ) {
                        machines::engine_fuel_spec(fid).is_some()
                    } else if block_id == machines::BURNER {
                        machines::engine_fuel_spec(fid).is_some() || fid == "minecraft:lava"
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
                            let (f1, a1) = machines::read_tank(&data, 1);
                            machines::make_tank_list(&[(Some(fid), next_amt), (f1.as_deref(), a1)])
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
                            Text::literal(format!("Filled {fid} ({next_amt}/{cap_mb} mB)")),
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "minecraft:bucket" {
                    let take_idx = if block_id == machines::DISTILLATION_TANK { 1 } else { 0 };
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
                            machines::make_tank_list(&[(cur_f.as_deref(), cur_amt), (rem_f, rem)])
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
                let label = cur_f.as_deref().unwrap_or("Empty");
                let _ = player.action_bar(
                    host,
                    Text::literal(format!("{label}: {cur_amt}/{cap_mb} mB")),
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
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

        // 5. Wrench rotation & burner/engine tweaks.
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if block_id == "createdieselgenerators:large_diesel_engine" {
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

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}
