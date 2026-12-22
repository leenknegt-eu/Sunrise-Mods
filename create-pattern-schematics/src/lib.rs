//! Create: Pattern Schematics native mod for Sunrise, compatible with `create-sunrise`.
//!
//! What survives without Create's schematic internals is ported here: the three items,
//! placed in Create's base creative tab where upstream inserts them, their crafting
//! recipes converted in memory from the player's own jar, and their Create-style
//! descriptions. The repeating print itself extends `SchematicPrinter`,
//! `SchematicannonBlockEntity`, the schematic table's menu and upload, the contraption
//! deployer's movement behaviour, and the client's schematic tool screen; `create::api`
//! only takes what a mod's own blocks cost to print (see the README).

mod jar_recipes;
mod tooltip;

use mod_api::{
    self, BuildCreativeModeTabContentsEvent, CreativeTabPlacement, CreativeTabVisibility, Hooks,
    Host, HostSide, ItemStack,
};

/// Create's base tab, where its schematic items sit.
const CREATE_TAB: &str = "create:base";

#[derive(Default)]
struct PatternSchematics;

#[mod_api::sunrise_mod]
impl Hooks for PatternSchematics {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        tooltip::register(r);
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("create_pattern_schematics", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    /// `CreateCreativeModeTabMixin`: the pattern item before each Create item it is paired
    /// with (`PatternSchematicsTabInsertions.INSERTS_AFTER`, whose accept runs the inserted
    /// stack first).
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
        let stack = |id: &str| -> Option<ItemStack> {
            let id = mod_api::Identifier::parse(id).ok()?;
            ItemStack::new(host.item_key(&id)?, 1)
        };
        for (item, anchor) in [
            (
                "create_pattern_schematics:empty_pattern_schematic",
                "create:empty_schematic",
            ),
            (
                "create_pattern_schematics:pattern_schematic_and_quill",
                "create:schematic_and_quill",
            ),
        ] {
            let (Some(stack), Some(anchor)) = (stack(item), stack(anchor)) else {
                continue;
            };
            // Upstream accepts it with `TabVisibility.PARENT_TAB_ONLY`.
            let _ = event.output.insert(
                CreativeTabPlacement::Before(anchor),
                stack,
                CreativeTabVisibility::Parent,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;

    #[test]
    fn the_registration_is_not_refused() {
        let mods = || vec![ModEntry::new("create_pattern_schematics", Box::new(PatternSchematics))];
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
