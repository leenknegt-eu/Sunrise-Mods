//! Create: Tweaked Controllers native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The mod adds a controller item whose 15 buttons and 6 axes drive Create's
//! Redstone Link network, and a lectern that holds one so a player can use it
//! in place. The server-side state, the lectern's interactions and the
//! controller's saved frequency data are ported; the client GUI and input
//! mapping and ComputerCraft integration are not (see `README.md`).

mod controller;
mod lectern;
mod menu;
mod output;
mod wireless;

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
        #[cfg(not(test))]
        wireless::server::register(r);
    }

    #[cfg_attr(test, allow(unused_variables))]
    fn level_tick_post(&self, host: mod_api::HostSide, event: &mut mod_api::LevelTickPostEvent) {
        if let mod_api::HostSide::Server(host) = host {
            lectern::release_users(host);
            #[cfg(not(test))]
            wireless::server::tick(host, event.level);
        }
    }

    #[cfg(not(test))]
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppedEvent) {
        wireless::server::clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_tweaked_controllers", Box::new(TweakedControllers))]
    }

    /// Attaching a part twice stops the game at startup.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
