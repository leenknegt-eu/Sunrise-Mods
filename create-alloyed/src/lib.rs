//! Alloyed for Sunrise: bronze and steel, a Forge that works them, and the
//! Create casings and encased kinetics around them.
//!
//! The blocks and items are content declarations under `data/`; this crate is
//! the behaviour: the Forge machine and its menu, the Bronze Bell, the plain
//! Steel Door's hand opening, encasing Create's shafts and cogwheels with
//! the two casings, and casing Create's belts in them.

mod bell;
mod belt;
mod door;
mod encasing;
mod forge;
mod held;
mod metal;
mod placement;
mod tools;

use mod_api::{
    self, Flow, Hooks, HostSide, Registrar, RegistrationContext, ReloadContext,
    RightClickBlockEvent, ServerHost, ServerStoppedEvent, TagsUpdateCause, TagsUpdatedEvent,
};
use std::sync::Arc;

#[derive(Default)]
struct Alloyed;

#[mod_api::sunrise_mod]
impl Hooks for Alloyed {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        forge::register(r);
        bell::register(r);
        door::register(r);
        encasing::register(r);
        belt::register(r);
        metal::register(r);
        tools::register(r);
        placement::register(r);
        // The Forge's own recipe kinds, read by its block entity.
        for id in ["alloyed:forging", "alloyed:forging_shaped"] {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        let _ = r.register_menu_screen(forge::MENU, Arc::new(forge::screen));
    }

    /// The server's recipe table is read again on every data load, so the
    /// Forge's cached rules follow a `/reload`.
    fn tags_updated(&self, context: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { .. }) {
            forge::publish(context);
        }
    }

    fn server_about_to_start(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerAboutToStartEvent) {
        forge::clear();
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        forge::clear();
    }

    /// `BronzeBellBlock.onProjectileHit`: a projectile on a bell's side rings it.
    fn projectile_impact(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::ProjectileImpactEvent<'_>,
    ) -> Flow {
        if event.entity.is_some() || !bell::proper_hit(event.face) {
            return Flow::Continue;
        }
        let Some(level) = host.level(event.dimension) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, event.block) else {
            return Flow::Continue;
        };
        if state.block().id(&*host) != Some(bell::BLOCK) {
            return Flow::Continue;
        }
        let note = bell::note_of_state(state, &*host);
        bell::ring(host, level, event.block, note);
        Flow::Continue
    }

    /// In-world encasing of Create's shafts and cogwheels.
    fn right_click_block(
        &self,
        host: HostSide,
        event: &mut RightClickBlockEvent<'_>,
    ) -> Flow {
        encasing::right_click(host, event)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_manifest_names_the_upstream_jar() {
        let manifest = include_str!("../sunrise-mod.toml");
        assert!(manifest.contains("id = \"alloyed\""));
        assert!(manifest.contains("[[jar]]"));
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("alloyed", Box::new(Alloyed))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
