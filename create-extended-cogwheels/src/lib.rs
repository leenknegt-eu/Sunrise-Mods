//! Create: Extended Cogwheels native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Four cogwheels beside Create's own: half-shaft cogwheels with a single shaft end, and
//! shaftless ones with none, in small and large sizes. They are kinetic parts of Create's
//! network, turning with it and meshing like Create's cogs. A shaft used on a shaftless cogwheel
//! puts Create's cogwheel in its place, and planks or a metal change what a cogwheel is made of.
//!
//! The upstream is a 1.20.1 Fabric build; its code is older-era and its data files use the
//! legacy paths, so the recipes are converted in memory from the player's own copy of the jar
//! (`jar_recipes`), whose licence statements disagree (GPLv3 in the jar, MIT on Modrinth).

mod clicks;
mod cogwheel;
mod create_kinetics;
mod held;
mod jar_recipes;
mod materials;

use mod_api::{self, Hooks};

#[derive(Default)]
struct ExtendedCogwheels;

#[mod_api::sunrise_mod]
impl Hooks for ExtendedCogwheels {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        cogwheel::register(r);
    }

    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &materials::models());
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &materials::models());
    }

    fn right_click_block(
        &self,
        host: mod_api::HostSide,
        event: &mut mod_api::RightClickBlockEvent<'_>,
    ) -> mod_api::Flow {
        clicks::right_click(host, event)
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("extendedgears", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("extendedgears", Box::new(super::ExtendedCogwheels))]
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
