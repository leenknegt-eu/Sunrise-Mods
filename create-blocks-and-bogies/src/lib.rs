//! Create: Blocks & Bogies native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The mod's 31 train bogie blocks with their shared block entity and its `BogeyData`, the
//! rotation of the rotatable ones, the 56 styles, and the wrench that goes through them. A
//! station assembles trains on the bogies through Create's bogey API; the wheels and rods of a
//! style are not drawn, see the README.

pub mod bogie;
pub mod data;
pub mod style_cycle;
pub mod styles;

use mod_api::{
    Flow, Hand, Hooks, HostSide, InteractionResult, Registrar, RegistrationContext,
    RightClickBlockEvent,
};
use style_cycle::Used;

#[derive(Default)]
struct BlocksAndBogies;

#[mod_api::sunrise_mod]
impl Hooks for BlocksAndBogies {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        bogie::register(r);
    }

    /// `AbstractBogeyBlock.useItemOn`: a wrench gives a bogie, or a bogey of Create's, its next
    /// style.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let Some(stack) = click.stack else {
            return Flow::Continue;
        };
        if !style_cycle::is_wrench(&*host, stack) {
            return Flow::Continue;
        }
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Flow::Continue;
        };
        let block = level.block_state(&*host, click.pos);
        let id = block.and_then(|state| state.block().id(&*host).map(str::to_owned));
        let Some((size, default)) = id.as_deref().and_then(bogie::wrenched) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            return Flow::Continue;
        }
        let bogey = (size, default.as_str());
        *event.cancellation_result =
            match style_cycle::cycle(host, level, click.pos, player, stack, bogey, styles::name) {
                Used::Passed => return Flow::Continue,
                Used::Changed => InteractionResult::Consume,
                Used::Failed => InteractionResult::Fail,
            };
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;
    use mod_api::testing::with_mods;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_bb", Box::new(BlocksAndBogies))]
    }

    /// The game refuses to start over a part attached to one block twice.
    #[test]
    fn the_registration_is_not_refused() {
        with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
