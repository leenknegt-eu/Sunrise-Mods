//! Create: Slice & Dice native mod for Sunrise, compatible with `create-sunrise` and
//! `ported_farmersdelight`.
//!
//! The Slicer, a kinetic cutting machine with a tool slot, and the Sprinkler, a fluid-powered
//! block that applies an area action for the fluid in its tank.

mod basin;
mod client;
mod compat;
mod config;
mod cutting;
mod ids;
mod slicer;
mod sprinkler;

use mod_api::{
    self, BuildCreativeModeTabContentsEvent, CreativeTabPlacement, CreativeTabVisibility,
    DataPackFilesEvent, Hooks, Host, HostSide, Identifier, ItemStack, ServerHost,
};

/// Create's base creative tab, where upstream puts the mod's items.
const CREATE_TAB: &str = "create:base";
/// The mod's items, in upstream's registration order.
const TAB_ITEMS: &[&str] = &[
    "sliceanddice:slicer",
    "sliceanddice:sprinkler",
    "sliceanddice:fertilizer_bucket",
    "sliceanddice:floor_sprinkler",
];

#[derive(Default)]
struct SliceAndDice;

#[mod_api::sunrise_mod]
impl Hooks for SliceAndDice {
    fn register(&self, r: &mut dyn mod_api::Registrar, cx: &mod_api::RegistrationContext) {
        config::register(r);
        cutting::register(r);
        sprinkler::register(r, cx);
        slicer::register(r, cx);
    }

    /// The mod's items in Create's base tab, as Registrate adds them.
    fn build_creative_mode_tab_contents(
        &self,
        host: HostSide,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != CREATE_TAB {
            return;
        }
        let host: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        for id in TAB_ITEMS {
            let Some(item) = Identifier::parse(id).ok().and_then(|id| host.item_key(&id)) else {
                continue;
            };
            let Some(stack) = ItemStack::new(item, 1) else {
                continue;
            };
            let _ = event.output.insert(
                CreativeTabPlacement::Last,
                stack,
                CreativeTabVisibility::Both,
            );
        }
    }

    /// Upstream's Create and vanilla recipe overrides, and its Farmer's Delight
    /// cooking conversion, as pack files: a mod cannot ship files in those namespaces.
    fn data_pack_files(&self, host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(compat::pack_files(host));
    }

    /// A data load changed the Sprinkler definitions or the cutting recipes: read them again.
    fn tags_updated(
        &self,
        _context: &dyn mod_api::ReloadContext,
        event: &mut mod_api::TagsUpdatedEvent,
    ) {
        if matches!(event.cause, mod_api::TagsUpdateCause::ServerDataLoad { .. }) {
            sprinkler::clear_definitions();
            cutting::clear_cache();
        }
    }

    /// The kept Sprinkler states go with the server's block entities.
    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppedEvent) {
        sprinkler::clear_states();
    }

    fn standalone_models(
        &self,
        _context: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        client::register_models(event);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        client::resolve_models(host);
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("sliceanddice", Box::new(super::SliceAndDice))]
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
