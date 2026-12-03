//! Create: Interiors native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod held;
mod placement;

use engine::{next_armrest, recolor_furniture, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    RightClickBlockEvent, SoundSource,
};

#[derive(Default)]
struct CreateInteriors;

#[mod_api::sunrise_mod]
impl Hooks for CreateInteriors {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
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
        if !block_id.starts_with("interiors:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Dye recoloring on chairs, floor chairs, and cushions.
        if let Some(ref item_id) = held_id {
            if let Some(new_id) = recolor_furniture(&block_id, item_id) {
                if let Some(key) = host.block_key(&new_id) {
                    let next_state = {
                        let facts = host.block_states();
                        facts
                            .states_of(key)
                            .and_then(|r| r.iter().next())
                            .map(|mut s| {
                                for prop in ["facing", "armrests", "cropped_back"] {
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
                            "minecraft:item.dye.use",
                            [
                                f64::from(click.pos[0]) + 0.5,
                                f64::from(click.pos[1]) + 0.5,
                                f64::from(click.pos[2]) + 0.5,
                            ],
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                }
            }
        }

        // 2. Wrench cycles armrests, toggles cropped_back (sneaking), or rotates facing.
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if sneaking {
                    if let Ok(Some(cb)) = state.property(&facts, "cropped_back") {
                        state
                            .with(
                                &facts,
                                "cropped_back",
                                if cb == "true" { "false" } else { "true" },
                            )
                            .ok()
                    } else if let Ok(Some(ar)) = state.property(&facts, "armrests") {
                        state.with(&facts, "armrests", next_armrest(ar)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(ar)) = state.property(&facts, "armrests") {
                    state.with(&facts, "armrests", next_armrest(ar)).ok()
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.wood.place",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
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
