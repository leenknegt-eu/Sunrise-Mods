//! Create: Power Grid native mod for Sunrise, compatible with `create-sunrise`.
//!
//! This port carries the electric simulation engine ([`sim`]), the in-world
//! electric grid and the mod's content declarations. See the README for what
//! is and is not ported.

pub mod basin_heater;
pub mod battery;
mod blocks;
mod create_kinetics;
mod device;
pub mod generator;
mod displays;
mod goggles;
mod heating_coil;
mod items;
mod menu;
mod settings;
mod string_light_cord;
pub mod curve;
pub mod grid;
pub mod sim;
pub mod terminals;
pub mod thermal;
pub mod units;
pub mod wire_model;

use mod_api::{self, Hooks, HostSide, LevelTickPreEvent, ServerHost, ServerStoppedEvent};

#[derive(Default)]
struct PowerGrid;

#[mod_api::sunrise_mod]
impl Hooks for PowerGrid {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        device::register(r);
        blocks::register(r);
        // The string light cord patterning recipe (upstream
        // `StringLightCordRecipe`), with the item keys resolved here.
        let cord = r.item_key("powergrid:string_light_cord");
        let dyes = string_light_cord::DYE_ITEMS
            .iter()
            .map(|id| r.item_key(id))
            .collect();
        // Create's boiler heater for the basin heater (`BasinHeaterBlockEntity
        // .boilerHeater` through `create::api::boiler`). Not built by plain
        // `cargo test`, which has no game.
        #[cfg(not(test))]
        {
            let _ = create::api::boiler::register_heater(
                "powergrid:basin_heater",
                basin_heater::heater,
            );
            // Goggle lines of the creative source, the gauges and the heating coil.
            goggles::register();
            // What display links read, the coil's fan processing and the price of a closed fuse
            // holder (`create::api::display`, `fan` and `schematics`).
            displays::register();
            heating_coil::register(r);
            device::register_requirements();
        }
        r.register_crafting_recipe_serializer(
            "powergrid:crafting_special_string_light_cord",
            string_light_cord::StringLightCordRecipe { cord, dyes },
        );
    }

    /// One grid tick per level tick, then wire heat.
    fn level_tick_pre(&self, host: HostSide, event: &mut LevelTickPreEvent) {
        if let HostSide::Server(host) = host {
            device::level_tick(host, event);
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        device::server_stopped();
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("powergrid", Box::new(super::PowerGrid))]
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
