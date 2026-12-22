//! The wrench on the casings and the scaffolding (`IWrenchable.onSneakWrenched`): sneaking, it
//! picks them up. The encased shafts and cogwheels act as Create's, which sees to theirs.

use crate::content;
use mod_api::{
    BlockClick, Flow, Host, HostSide, InteractionResult, LevelRef, PlayerRef,
    RightClickBlockEvent, ServerHost, SoundSource,
};

/// The wrench: Create's own or one an addon registered with it.
fn is_wrench(item: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(item);
    #[cfg(test)]
    return matches!(item, "create:wrench" | "mymod:registered_wrench");
}

/// Whether `item` picks `block` up.
pub fn picks_up(block: &str, item: &str, sneaking: bool) -> bool {
    let ours = content::ALL_BLOCKS.contains(&block) && !content::ENCASED.contains(&block);
    ours && sneaking && is_wrench(item)
}

fn asked(host: &dyn Host, click: &BlockClick<'_>) -> Option<(LevelRef, PlayerRef)> {
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(host, click.pos)?;
    let player = host.player(click.player)?;
    let sneaking = player.entity().is_shift_key_down(host) == Some(true);
    let item = click.stack?.item().id(host)?;
    (picks_up(state.block().id(host)?, item, sneaking) && player.may_build(host) == Some(true))
        .then_some((level, player))
}

/// The `right_click_block` hook. The client answers success and changes nothing.
pub fn right_click(host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    match host {
        HostSide::Client(host) => {
            if asked(host, click).is_none() {
                return Flow::Continue;
            }
        }
        HostSide::Server(host) => {
            let Some((level, player)) = asked(&*host, click) else {
                return Flow::Continue;
            };
            pick_up(host, level, player, click.pos);
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

/// The block's drops go to the player, or nowhere in creative.
fn pick_up(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, pos: [i32; 3]) {
    let creative = player.is_creative(&*host) == Some(true);
    if player.break_canceled(host, pos) != Some(false) {
        return;
    }
    // `Block.getDrops`, whatever tool the block needs.
    let breaker = Some(player.entity());
    let Ok(Some(drops)) = level.destroy_block(host, pos, !creative, None, breaker, true) else {
        return;
    };
    for stack in drops {
        let _ = player.give_stack(host, stack);
    }
    let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) * 0.5 + 0.5;
    let at = pos.map(|v| f64::from(v) + 0.5);
    for id in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        level.play_sound(host, id, at, SoundSource::Blocks, 0.25, 0.75 * pitch, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sneaking_wrench_picks_up_what_create_does_not_see_to() {
        for id in content::ALL_BLOCKS {
            let ours = !content::ENCASED.contains(&id);
            for wrench in ["create:wrench", "mymod:registered_wrench"] {
                assert_eq!(picks_up(id, wrench, true), ours, "{id}");
                assert!(!picks_up(id, wrench, false), "{id}");
            }
            assert!(!picks_up(id, "minecraft:stick", true), "{id}");
        }
        assert!(!picks_up("minecraft:glass", "create:wrench", true));
    }
}
