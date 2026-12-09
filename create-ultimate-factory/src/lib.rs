//! Create: Ultimate Factory native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream's 45 processing recipes: extra crushing, milling, mixing, compacting,
//! haunting, splashing and filling outputs for Create's machines, plus a few compat recipes
//! that only load when the mod they name is installed. The jar is All Rights Reserved, so its
//! recipes are converted in memory from the player's own copy of it (`jar_recipes`) rather
//! than shipped.

mod jar_recipes;

use mod_api::{self, Hooks};

#[derive(Default)]
struct UltimateFactory;

#[mod_api::sunrise_mod]
impl Hooks for UltimateFactory {
    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("create_ultimate_factory", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }
}
