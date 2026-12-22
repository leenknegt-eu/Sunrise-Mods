//! Create: Ratatouille native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream is All Rights Reserved, so nothing of it is shipped here: its recipes are
//! converted in memory from the player's own copy of the jar (`jar_recipes`), and its
//! textures, models, sounds and translations are read from that jar too.

mod be;
mod blocks;
mod components;
mod create_kinetics;
#[cfg(test)]
mod data_tests;
mod engine;
mod items;
mod jar_recipes;
mod recipes;
mod registry;

use mod_api::{
    ComponentType, ComponentTypesEvent, DataPackFilesEvent, Hooks, RegistrationContext,
    ReloadContext, ServerHost, ServerStoppedEvent, TagsUpdateCause, TagsUpdatedEvent,
};

#[derive(Default)]
struct Ratatouille {
    recipes: std::sync::Arc<recipes::RecipeTables>,
}

#[mod_api::sunrise_mod]
impl Hooks for Ratatouille {
    fn register(&self, registrar: &mut dyn mod_api::Registrar, _context: &RegistrationContext) {
        registry::register(registrar, &self.recipes);
    }

    /// `CRDataComponents.COLLECTING_CHILLNESS`: the frozen block's per-stack chillness.
    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.register(ComponentType::new(components::COLLECTING_CHILLNESS));
    }

    fn add_server_reload_listeners(
        &self,
        _cx: &dyn ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("ratatouille", "create_ratatouille", event);
    }

    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        jar_recipes::contribute(event);
    }

    /// The server's data tables were (re)built: read the six recipe types back out of them.
    fn tags_updated(&self, host: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        if let TagsUpdateCause::ServerDataLoad { .. } = event.cause {
            recipes::rebuild(&self.recipes, host);
        }
    }

    /// The irrigation tower's unpaid conversions are of the stopped server's block entities.
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        blocks::irrigation::clear_pending();
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new(
            "create_ratatouille",
            Box::new(super::Ratatouille::default()),
        )]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
