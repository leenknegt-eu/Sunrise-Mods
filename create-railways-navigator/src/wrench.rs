//! Which items are wrenches, and a sneaking wrench picking the port's blocks up. Create's own
//! handling only does that for its blocks and those in `create:wrench_pickup`, which another mod's
//! data can't add to.

use crate::{anchor, displays};
use mod_api::{
    Flow, Hand, Host, HostSide, InteractionResult, ItemStack, LevelRef, PlayerRef,
    RightClickBlockEvent, ServerHost, SoundSource,
};

/// Whether `stack` is a wrench: Create's, or another mod's registered with it.
pub fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:wrench");
}

/// Upstream's `IWrenchable` blocks.
fn wrenchable(block: &str) -> bool {
    block == anchor::ANCHOR || block == displays::CLOCK || displays::DISPLAYS.contains(&block)
}

/// A sneaking player's click never reaches the block itself.
pub fn right_click_block(host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let HostSide::Server(host) = host else {
        return Flow::Continue;
    };
    if sneak_wrenched(host, event).is_none() {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn sneak_wrenched(host: &mut dyn ServerHost, event: &RightClickBlockEvent<'_>) -> Option<()> {
    let click = event.click;
    let stack = click.stack?;
    let player = host.player(click.player)?;
    if click.hand != Hand::Main
        || player.entity().is_shift_key_down(&*host) != Some(true)
        || player.may_build(&*host) != Some(true)
        || !is_wrench(&*host, stack)
    {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(&*host, click.pos)?;
    if !wrenchable(state.block().id(&*host)?) {
        return None;
    }
    pick_up(host, level, player, click.pos, stack);
    Some(())
}

/// `IWrenchable.onSneakWrenched`: the block's drops go to the player, or nowhere in creative.
fn pick_up(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: [i32; 3],
    wrench: &ItemStack,
) {
    if player.is_creative(&*host) != Some(true) {
        let drops = level.block_drops(host, pos, Some(wrench), Some(player.entity()));
        for drop in drops.ok().flatten().unwrap_or_default() {
            let _ = player.give_stack(host, drop);
        }
    }
    let _ = level.destroy_block(host, pos, false, None, None, false);
    let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) * 0.5 + 0.5;
    let at = pos.map(|v| f64::from(v) + 0.5);
    for sound in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        level.play_sound(
            host,
            sound,
            at,
            SoundSource::Blocks,
            0.25,
            0.75 * pitch,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrench_picks_up_the_displays_the_clock_and_the_anchor() {
        for block in [
            "advanced_display",
            "advanced_display_sloped",
            "train_station_clock",
        ] {
            assert!(
                wrenchable(&format!("createrailwaysnavigator:{block}")),
                "{block}"
            );
        }
        assert!(wrenchable("createrailwaysnavigator:penalty_anchor"));
        assert!(!wrenchable("createrailwaysnavigator:navigator_lectern"));
        assert!(!wrenchable("create:station"));
    }
}
