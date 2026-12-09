//! Create: Copper & Zinc native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream's six recipes for Create's crushing wheels, millstone and mixer: veridium
//! gives copper, asurine gives zinc, and clay, flint and lava or water make either ore again.
//! The jar is All Rights Reserved, so its recipes are converted in memory from the player's
//! own copy of it (`jar_recipes`) rather than shipped.

mod jar_recipes;

use mod_api::{self, Hooks};

#[derive(Default)]
struct CopperAndZinc;

#[mod_api::sunrise_mod]
impl Hooks for CopperAndZinc {
    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("create_copper_and_zinc", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }
}
