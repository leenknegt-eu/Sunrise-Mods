//! Create: Central Kitchen native mod for Sunrise, compatible with `create-sunrise`
//! and the Farmer's Delight port.
//!
//! Central Kitchen adds no blocks or items of its own: it is the Create automation
//! glue for Farmer's Delight (and other food mods). Everything it adds to the two
//! bases that are available here is data:
//!
//! - Create's `passive_boiler_heaters` block tag gains `#farmersdelight:heat_sources`,
//!   so a Farmer's Delight stove is a boiler heater;
//! - Farmer's Delight's `heat_conductors` block tag gains Create's chute, smart chute,
//!   packager and repackager, and `tray_heat_sources` gains Create's blaze burners, so
//!   a burner heats a cooking pot or skillet;
//! - Create's `handheld_in_deployer_use` and `upright_on_belt` item tags gain the
//!   entries upstream gives them.
//!
//! Upstream writes these as data files in Create's and Farmer's Delight's
//! namespaces. A Sunrise add-on cannot ship files in another mod's namespace, so
//! this mod contributes the same tag files to the server's data load through the
//! `data_pack_files` hook instead.

mod boiler;
mod tags;

use mod_api::{self, DataPackFilesEvent, Hooks, ServerHost};

#[derive(Default)]
struct CentralKitchen;

#[mod_api::sunrise_mod]
impl Hooks for CentralKitchen {
    /// The stove's boiler heater (`create::api::boiler`, upstream's `BlockHelperMixin`).
    fn register(&self, _r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        // `create` is linked only by `cargo sunrise-mod check/build --with`.
        #[cfg(not(test))]
        boiler::register();
    }

    /// The tag entries Central Kitchen adds to Create's and Farmer's Delight's tags,
    /// as data-pack files (`FDTagsProvider` and the carried `data/create/tags` files
    /// upstream).
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(tags::pack_files());
    }
}
