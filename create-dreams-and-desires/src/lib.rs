//! Create: Dreams & Desires native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod machines;
mod placement;

use engine::{DNDESIRES_RECIPE_TYPES, cycle_axis, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    Registrar, RegistrationContext, ReloadContext, RightClickBlockEvent, SoundSource,
    TagsUpdateCause, TagsUpdatedEvent, Text,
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

        // Bare-hand click on Cog Cranks / Creative Gear Motor.
        if held_id.is_none() {
            if matches!(
                block_id.as_str(),
                "dndesires:cog_crank" | "dndesires:large_cog_crank"
            ) && machines::crank_click(host, level, click.pos)
            {
                level.play_sound(
                    host,
                    "minecraft:block.wood.click",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.7,
                    1.1,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            if block_id == "dndesires:creative_gear_motor"
                && let Some(player) = host.player(click.player)
            {
                let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
                if let Some(rpm) =
                    machines::cycle_creative_motor(host, level, click.pos, sneaking)
                {
                    let _ = player.action_bar(
                        host,
                        Text::literal(format!("Creative Gear Motor: {rpm} RPM")),
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
            if block_id == "dndesires:multimeter"
                && let Some(player) = host.player(click.player)
            {
                let rpm = create_kinetics::own_or_adjacent_rpm(level, click.pos);
                let msg = if let Some(s) = create_kinetics::stress(level, click.pos) {
                    format!(
                        "Multimeter: {rpm:.0} RPM | {:.0}/{:.0} SU{}",
                        s.impact,
                        s.capacity,
                        if s.overstressed { " (OVERSTRESSED)" } else { "" }
                    )
                } else {
                    format!("Multimeter: {rpm:.0} RPM")
                };
                let _ = player.action_bar(host, Text::literal(msg));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        if held_id.as_deref() != Some("create:wrench") {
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
