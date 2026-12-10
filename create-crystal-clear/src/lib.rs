//! Create: Crystal Clear native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Glass casings in four materials and their clear forms, metal glass scaffolding, and
//! Create's encased shaft and cogwheel forms in glass, acting as Create's own encased forms.
//! A casing clicked on a Create shaft or cogwheel encases it; the jar's 14 crafting recipes
//! are converted in memory from the player's own copy of it.

mod content;
mod encasing;
mod jar_recipes;
mod kinetics;
mod loot;
mod placement;
mod scaffolding;

use mod_api::{self, Flow, Hooks, HostSide, Registrar, RegistrationContext, RightClickBlockEvent};

#[derive(Default)]
struct CrystalClear;

#[mod_api::sunrise_mod]
impl Hooks for CrystalClear {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The encased blocks act as Create's own, so Create's own placement rule is attached
        // first and wins; the shared placement helper stays the fallback for a context Create
        // does not answer.
        kinetics::register(r);
        placement::register(r);
        scaffolding::register(r);
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("crystal_clear", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
        loot::contribute(event);
    }

    /// `EncasableBlock.tryEncase` with this mod's casings: Create's own encasing knows only
    /// its andesite and brass casings, so the mod's variants are added here.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        encasing::right_click(host, event)
    }
}
