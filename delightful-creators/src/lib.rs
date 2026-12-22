//! Delightful Creators native mod for Sunrise, compatible with `create-sunrise` and the
//! Farmer's Delight port.
//!
//! The mod is mostly data: 19 world fluids (declared in
//! `data/delightfulcreators/sunrise/fluid/`, with their liquid blocks and buckets), 30
//! incomplete meal items (`data/delightfulcreators/sunrise/item/`), the Mechanical Cutter
//! (`cutter`, whose belt and depot cutting runs on `create::api::processing` and whose basin
//! cutting runs on `create::api::basin`, see `basin`), the Create and
//! Farmer's Delight processing recipes, three advancements and a creative tab. The code
//! registers the fluids' flowing and overlay sprites and adds one item to vanilla's Food &
//! Drinks tab, as upstream's `ClientModEvents` and `addCreative` do.

mod basin;
mod config;
#[cfg(not(test))]
mod cutter;
mod cutting;
mod facing;
mod fluids;
mod press;

use mod_api::{
    self, BuildCreativeModeTabContentsEvent, CreativeTabPlacement, CreativeTabVisibility,
    DataPackFilesEvent, Hooks, Host, HostSide, Identifier, ItemStack, ServerHost,
};

/// Vanilla's Food & Drinks tab (`CreativeModeTabs.FOOD_AND_DRINKS`).
const FOOD_AND_DRINKS: &str = "minecraft:food_and_drinks";
/// The one item upstream adds there (`DelightfulCreators.addCreative`).
const INCOMPLETE_VEGETABLE_NOODLES: &str = "delightfulcreators:incomplete_vegetable_noodles";

#[derive(Default)]
struct DelightfulCreators;

#[mod_api::sunrise_mod]
impl Hooks for DelightfulCreators {
    fn register(&self, _r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        config::register(_r);
        // `create::api` is a library injected by `cargo sunrise-mod`; a plain `cargo test`
        // has it not, so the Create glue is left out of the test build.
        #[cfg(not(test))]
        cutter::register(_r);
    }

    /// The Farmer's Delight cutting recipes as basin recipes, for the Cutter's basin mode
    /// (see `basin`).
    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        let recipes = basin::read_recipes(host);
        event.files.extend(basin::pack_files(&recipes));
    }

    /// `ClientModEvents.onClientSetup` registering each fluid type's textures.
    fn register_fluid_models(
        &self,
        _context: &mod_api::RegistrationContext,
        event: &mut mod_api::RegisterFluidModelsEvent<'_>,
    ) {
        for model in fluids::models() {
            event.register(model);
        }
    }

    /// `DelightfulCreators.addCreative`: the vegetable-noodles incomplete at the end of the
    /// Food & Drinks tab.
    fn build_creative_mode_tab_contents(
        &self,
        host: HostSide,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != FOOD_AND_DRINKS {
            return;
        }
        let host: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        let Ok(id) = Identifier::parse(INCOMPLETE_VEGETABLE_NOODLES) else {
            return;
        };
        let Some(item) = host.item_key(&id) else {
            return;
        };
        let Some(stack) = ItemStack::new(item, 1) else {
            return;
        };
        let _ = event.output.insert(
            CreativeTabPlacement::Last,
            stack,
            CreativeTabVisibility::Both,
        );
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("delightfulcreators", Box::new(super::DelightfulCreators))]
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
