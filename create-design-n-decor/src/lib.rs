//! Create: Design n' Decor native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod machines;
mod placement;

use engine::wrench_dndecor;
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    RightClickBlockEvent, SoundSource,
};

#[derive(Default)]
struct DesignNDecor;

#[mod_api::sunrise_mod]
impl Hooks for DesignNDecor {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        machines::register(r);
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
        if !block_id.starts_with("dndecor:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // Bare-hand toggle on lamps and frontlights.
        if held_id.is_none() && (block_id.ends_with("_lamp") || block_id.ends_with("_frontlight")) {
            let next_state = {
                let facts = host.block_states();
                let lit = state
                    .property(&facts, "lit")
                    .ok()
                    .flatten()
                    .unwrap_or("true");
                state
                    .with(&facts, "lit", if lit == "true" { "false" } else { "true" })
                    .ok()
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                wrench_dndecor(&block_id, sneaking, |p| {
                    state.property(&facts, p).ok().flatten()
                })
                .and_then(|(prop, val)| state.with(&facts, prop, val).ok())
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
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
