//! Create: Dreams & Desires native mod for Sunrise, compatible with `create-sunrise`.

mod engine;
mod machines;
mod placement;

use engine::{DNDESIRES_RECIPE_TYPES, cycle_axis, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent, SoundSource,
    TagsUpdateCause, TagsUpdatedEvent,
};

#[derive(Default)]
struct DreamsAndDesires;

#[mod_api::sunrise_mod]
impl Hooks for DreamsAndDesires {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        machines::register(r);
        for id in DNDESIRES_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
    }

    fn tags_updated(&self, cx: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            machines::load(cx);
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
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        if held_id.as_deref() != Some("create:wrench") {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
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
        if !block_id.starts_with("dndesires:") {
            return Flow::Continue;
        }
        let next_state = {
            let facts = host.block_states();
            if let Ok(Some(axis)) = state.property(&facts, "axis") {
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
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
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
        Flow::Continue
    }
}
