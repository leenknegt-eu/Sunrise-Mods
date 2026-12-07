//! Create Encased native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Declares all 771 encased shaft, cogwheel, gearbox, pipe, press, mixer, depot, and chain-drive
//! variants with `create:wrench` axis & facing rotation.

mod create_kinetics;
mod kinetics;
mod placement;

use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    RightClickBlockEvent, SoundSource,
};

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

#[derive(Default)]
struct CreateEncased;

#[mod_api::sunrise_mod]
impl Hooks for CreateEncased {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        kinetics::register(r);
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
        if !block_id.starts_with("createcasing:") {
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
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn cycles_encased_axes_and_facings() {
        assert_eq!(super::cycle_axis("y"), "x");
        assert_eq!(super::cycle_axis("z"), "y");
        assert_eq!(super::rotate_horizontal("east"), "south");
    }
}
