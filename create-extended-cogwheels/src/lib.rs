//! Create: Extended Cogwheels native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Four cogwheels beside Create's own: half-shaft cogwheels with a single shaft end, and
//! shaftless ones with none, in small and large sizes. They are kinetic parts of Create's
//! network, turning with it and meshing like Create's cogs, and a shaft used on a shaftless
//! cogwheel puts Create's cogwheel in its place.
//!
//! The upstream is a 1.20.1 Fabric build; its code is older-era and its data files use the
//! legacy paths, so the recipes are converted in memory from the player's own copy of the jar
//! (`jar_recipes`), whose licence statements disagree (GPLv3 in the jar, MIT on Modrinth).

mod cogwheel;
mod create_kinetics;
mod held;
mod jar_recipes;

use mod_api::{self, Hooks};

#[derive(Default)]
struct ExtendedCogwheels;

#[mod_api::sunrise_mod]
impl Hooks for ExtendedCogwheels {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        cogwheel::register(r);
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
