//! Create: Tweaked Controllers native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The mod adds a controller item whose 15 buttons and 6 axes drive Create's
//! Redstone Link network, and a lectern that holds one so a player can use it
//! in place. The server-side state, the lectern's interactions and the
//! controller's saved frequency data are ported; the client GUI and input
//! mapping, the controller packets, the Redstone Link output and ComputerCraft
//! integration are not (see `README.md`).

mod controller;
mod lectern;
mod menu;
mod output;

use mod_api::{
    EntityJoinLevelEvent, Flow, Hooks, Registrar, RegistrationContext, ServerHost,
};

/// The mod.
#[derive(Default)]
struct TweakedControllers;

#[mod_api::sunrise_mod]
impl Hooks for TweakedControllers {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        controller::register(r);
        lectern::register(r);
        menu::register(r);
    }

    /// `ModCommonEvents.onEntityJoinWorld`: a joining player is not using a
    /// lectern controller, so a stale flag from before they left is cleared.
    fn entity_join_level(
        &self,
        host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.kind == "minecraft:player"
            && let Some(living) = host.living(event.subject)
            && let Some(player) = living.player(&*host)
        {
            let key = mod_api::JavaString::from(lectern::USER_FLAG);
            let _ = player.set_persistent_data_key(host, &key, None);
        }
        Flow::Continue
    }
}
