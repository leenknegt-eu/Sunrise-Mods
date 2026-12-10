//! Putting a glass or illumination casing on a Create shaft or cogwheel, as
//! `EncasableBlock.tryEncase` with `EncasingRegistry`'s variants does upstream.
//!
//! Create's own encasing knows only its andesite and brass casings, so the mod adds its
//! casings' variants itself: a click with one of its casing items on a Create shaft,
//! cogwheel or large cogwheel turns it into the matching encased block. As upstream, nothing
//! is used up, a sneaking player or one who may not build passes, and the client predicts
//! success so the casing is not placed.

use crate::content;
use mod_api::{
    BlockClick, BlockMetadata, BlockUpdateFlags, ClientHost, Direction, Flow, Hand,
    HostBlockStates, HostSide, InteractionResult, ItemStack, RightClickBlockEvent, ServerHost,
    SoundSource,
};

/// The `right_click_block` hook.
pub fn right_click(host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    if click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = click.stack else {
        return Flow::Continue;
    };
    match host {
        HostSide::Server(host) => server(host, click, stack, event),
        HostSide::Client(host) => client(host, click, stack, event),
    }
}

/// `ShaftBlock.useItemOn` / `CogWheelBlock.useItemOn`: not sneaking and may build.
fn may_encase(host: &dyn mod_api::Host, click: &BlockClick<'_>) -> bool {
    let Some(player) = host.player(click.player) else {
        return false;
    };
    if player.entity().is_shift_key_down(host) == Some(true) {
        return false;
    }
    player.may_build(host) == Some(true)
}

fn client(
    host: &dyn ClientHost,
    click: &BlockClick<'_>,
    stack: &ItemStack,
    event: &mut RightClickBlockEvent<'_>,
) -> Flow {
    if !may_encase(host, click) {
        return Flow::Continue;
    }
    let dimension = click.dimension.key().id().to_owned();
    let Some(level) = host.level(&dimension) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(host, click.pos) else {
        return Flow::Continue;
    };
    let (Some(block), Some(item)) = (state.block().id(host), stack.item().id(host)) else {
        return Flow::Continue;
    };
    if content::encased_target(block, item).is_none() {
        return Flow::Continue;
    }
    // `if (level.isClientSide) return ItemInteractionResult.SUCCESS;`
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn server(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    stack: &ItemStack,
    event: &mut RightClickBlockEvent<'_>,
) -> Flow {
    if !may_encase(host, click) {
        return Flow::Continue;
    }
    let dimension = click.dimension.key().id().to_owned();
    let Some(level) = host.level(&dimension) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(&*host, click.pos) else {
        return Flow::Continue;
    };
    let (Some(block), Some(item)) = (state.block().id(&*host), stack.item().id(&*host)) else {
        return Flow::Continue;
    };
    let Some(target) = content::encased_target(block, item) else {
        return Flow::Continue;
    };
    let Some(target_key) = host.block_key(target) else {
        return Flow::Continue;
    };

    let next = {
        let facts = host.block_states();
        let Ok(axis) = state.property(&facts, "axis") else {
            return Flow::Continue;
        };
        let Some(axis) = axis else {
            return Flow::Continue;
        };
        let Ok(default) = facts.default_state(target_key) else {
            return Flow::Continue;
        };
        let Ok(next) = default.with(&facts, "axis", axis) else {
            return Flow::Continue;
        };
        #[cfg(not(test))]
        let next = if target.contains("_cogwheel") {
            // `EncasedCogwheelBlock.handleEncasing`: keep a shaft end toward each neighbour
            // with a shaft facing back.
            let (top, bottom) = shaft_ends(axis, |face| {
                let at = offset(click.pos, face.normal());
                create::api::kinetics::face_speed(&*host, level, at, face.opposite()).is_some()
            });
            let flag = |on: bool| if on { "true" } else { "false" };
            match next
                .with(&facts, "top_shaft", flag(top))
                .and_then(|s| s.with(&facts, "bottom_shaft", flag(bottom)))
            {
                Ok(next) => next,
                Err(_) => return Flow::Continue,
            }
        } else {
            next
        };
        next
    };

    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    match level.set_block(host, click.pos, next, flags) {
        Ok(true) => {}
        _ => return Flow::Continue,
    }
    // `EncasableBlock.playEncaseSound`: the new state's place sound.
    if let Some(sound) = host.block_states().sound(next) {
        let at = [
            f64::from(click.pos[0]) + 0.5,
            f64::from(click.pos[1]) + 0.5,
            f64::from(click.pos[2]) + 0.5,
        ];
        let _ = level.play_sound(
            host,
            sound.place.as_str(),
            at,
            SoundSource::Blocks,
            (sound.volume + 1.0) / 2.0,
            sound.pitch * 0.8,
            None,
        );
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn offset(pos: [i32; 3], normal: [i32; 3]) -> [i32; 3] {
    [pos[0] + normal[0], pos[1] + normal[1], pos[2] + normal[2]]
}

/// The shaft ends a cogwheel keeps when encased, as `(top_shaft, bottom_shaft)`:
/// `EncasedCogwheelBlock.handleEncasing` cycles the positive end for each neighbour along the
/// axis whose `hasShaftTowards` the face back.
pub fn shaft_ends(axis: &str, has_shaft: impl Fn(Direction) -> bool) -> (bool, bool) {
    let (positive, negative) = match axis {
        "x" => (Direction::East, Direction::West),
        "z" => (Direction::South, Direction::North),
        _ => (Direction::Up, Direction::Down),
    };
    (has_shaft(positive), has_shaft(negative))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaft_ends_follow_the_axis() {
        assert_eq!(shaft_ends("x", |d| d == Direction::East), (true, false));
        assert_eq!(shaft_ends("x", |d| d == Direction::West), (false, true));
        assert_eq!(shaft_ends("y", |d| d == Direction::Up), (true, false));
        assert_eq!(shaft_ends("y", |d| d == Direction::Down), (false, true));
        assert_eq!(shaft_ends("z", |d| d == Direction::South), (true, false));
        assert_eq!(shaft_ends("z", |d| d == Direction::North), (false, true));
        assert_eq!(shaft_ends("z", |_| false), (false, false));
    }

    #[test]
    fn offsets_follow_the_direction() {
        assert_eq!(offset([1, 2, 3], Direction::Up.normal()), [1, 3, 3]);
        assert_eq!(offset([1, 2, 3], Direction::West.normal()), [0, 2, 3]);
    }
}
