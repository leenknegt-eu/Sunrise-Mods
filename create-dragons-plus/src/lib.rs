//! Create: Dragons Plus native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod held;
mod placement;

use engine::{CDP_RECIPE_TYPES, cauldron_step, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, Identifier,
    InteractionResult, ItemStack, Registrar, RegistrationContext, RightClickBlockEvent, ServerHost,
    SoundSource,
};

#[derive(Default)]
struct DragonsPlus;

#[mod_api::sunrise_mod]
impl Hooks for DragonsPlus {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        for id in CDP_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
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
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Dragon Breath Cauldron filling (dragon_breath) / bottling (glass_bottle).
        if block_id == "create_dragons_plus:dragon_breath_cauldron" {
            if held_id.as_deref() == Some("minecraft:glass_bottle") {
                let next_state = {
                    let facts = host.block_states();
                    let cur = state
                        .property(&facts, "level")
                        .ok()
                        .flatten()
                        .unwrap_or("1");
                    cauldron_step(cur, false).and_then(|n| state.with(&facts, "level", n).ok())
                };
                if let Some(next_state) = next_state {
                    if !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    if let Some(stack) = make_stack(host, "minecraft:dragon_breath", 1) {
                        let _ = player.give_stack(host, stack);
                    }
                    level.play_sound(
                        host,
                        "minecraft:item.bottle.fill_dragonbreath",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if held_id.as_deref() == Some("minecraft:dragon_breath") {
                let next_state = {
                    let facts = host.block_states();
                    let cur = state
                        .property(&facts, "level")
                        .ok()
                        .flatten()
                        .unwrap_or("1");
                    cauldron_step(cur, true).and_then(|n| state.with(&facts, "level", n).ok())
                };
                if let Some(next_state) = next_state {
                    if !held::empty_one(host, player, click.hand, "minecraft:dragon_breath") {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 2. Wrench rotation on Fluid Hatch.
        if block_id == "create_dragons_plus:fluid_hatch"
            && held_id.as_deref() == Some("create:wrench")
        {
            let next_state = {
                let facts = host.block_states();
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .and_then(|f| state.with(&facts, "facing", rotate_horizontal(f)).ok())
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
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

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}
