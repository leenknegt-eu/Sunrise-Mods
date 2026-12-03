//! Create: Diesel Generators native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Registers all 7 custom `createdieselgenerators:*` recipe types, implements deterministic chunk
//! oil scanning, diesel engine refueling/silencer/turbocharger upgrades, distillation controller
//! conversion on Create fluid tanks, oil barrel dyeing, basin lid toggling, and wrench adjustments.

mod engine;

use engine::{
    CDG_RECIPE_TYPES, DieselWorld, FuelSpec, OilDeposit, rotate_horizontal, vanilla_dye_color,
};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    LevelTickPostEvent, Registrar, RegistrationContext, RightClickBlockEvent, RightClickItemEvent,
    ServerHost, ServerStoppedEvent, SoundSource, Text,
};
use std::cell::RefCell;

thread_local! {
    static WORLD: RefCell<DieselWorld> = RefCell::new(DieselWorld::default());
}

#[derive(Default)]
struct DieselGenerators;

#[mod_api::sunrise_mod]
impl Hooks for DieselGenerators {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for id in CDG_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        WORLD.with_borrow_mut(DieselWorld::clear);
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        WORLD.with_borrow_mut(|w| {
            for ((d, _), eng) in &mut w.engines {
                if d == &dim {
                    eng.tick();
                }
            }
        });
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
                    let _ = player.tell(host, Text::literal("Converted Fluid Tank to Distillation Tower"));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        if !block_id.starts_with("createdieselgenerators:") {
            return Flow::Continue;
        }

        // 2. Diesel Engine refueling & silencer / turbocharger upgrades.
        if matches!(
            block_id.as_str(),
            "createdieselgenerators:diesel_engine"
                | "createdieselgenerators:large_diesel_engine"
                | "createdieselgenerators:huge_diesel_engine"
        ) {
            let key = (dim.clone(), click.pos);
            if let Some(ref item_id) = held_id {
                if let Some(spec) = FuelSpec::from_bucket_item(item_id) {
                    let (rpm, su) = WORLD.with_borrow_mut(|w| {
                        let eng = w.engines.entry(key.clone()).or_default();
                        eng.refuel(spec);
                        (eng.current_rpm, eng.current_su)
                    });
                    level.play_sound(
                        host,
                        "minecraft:item.bucket.empty",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                        None,
                    );
                    let _ = player.tell(
                        host,
                        Text::literal(format!("Engine fueled with {} ({rpm} RPM, {su} SU)", spec.name)),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                } else if item_id == "createdieselgenerators:engine_silencer" {
                    WORLD.with_borrow_mut(|w| {
                        w.engines.entry(key.clone()).or_default().silenced = true;
                    });
                    let _ = player.tell(host, Text::literal("Installed Engine Silencer"));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                } else if item_id == "createdieselgenerators:engine_turbocharger" {
                    WORLD.with_borrow_mut(|w| {
                        w.engines.entry(key.clone()).or_default().turbocharged = true;
                    });
                    let _ = player.tell(host, Text::literal("Installed Engine Turbocharger (2x output)"));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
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
                let cur = state.property(&facts, "open").ok().flatten().unwrap_or("false");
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
                    let cur = state.property(&facts, "pipe").ok().flatten().unwrap_or("false");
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
