//! Create: Some Assembly Required native mod for Sunrise, compatible with
//! `create-sunrise` and `ported_farmersdelight`.
//!
//! Two blocks, the sandwiching station and the sandwich, the food items they are
//! built from, and the sandwich item whose contents component names its layers.

mod behaviors;
mod blocks;
mod config;
mod contents;
mod foods;
mod ids;
mod ingredient_files;
mod ingredients;
mod items;
mod json;
mod loot;
mod names;
mod potions;
mod recipe_files;
mod sounds;
mod spouting;
mod tags;
mod util;

use mod_api::*;

#[derive(Default)]
struct SomeAssembly;

#[mod_api::sunrise_mod]
impl Hooks for SomeAssembly {
    fn register(&self, registrar: &mut dyn Registrar, cx: &RegistrationContext) {
        ingredients::capture_loaded_mods(cx.mods());
        config::register(registrar);
        let _ = registrar.register_custom_stat("sandwiches_eaten");
        let _ = registrar.register_custom_stat("burgers_eaten");
        blocks::register(registrar);
        items::register(registrar);
        loot::register(registrar);
        spouting::register(registrar);
    }

    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.register(ComponentType::new(ids::SANDWICH_CONTENTS));
        event.register(ComponentType::new(ids::SPREAD_COLOR));
    }

    fn tags_updated(&self, context: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        tags::refresh(context);
        // The integrated client sees fewer recipes than the server it shares this table with.
        if event.cause.should_update_static_data() {
            spouting::reload(context);
        }
    }

    fn add_server_reload_listeners(
        &self,
        _context: &dyn ReloadContext,
        event: &mut AddServerReloadListenersEvent<'_>,
    ) {
        ingredients::register_reload_listener(event.listeners);
    }

    /// The two example sandwiches after the tab's declared items: an item declaration cannot
    /// name a stack with components.
    fn build_creative_mode_tab_contents(
        &self,
        _host: HostSide<'_>,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab == ids::CREATIVE_TAB {
            items::add_example_sandwiches(event.output);
        }
    }

    /// Keep every loaded table, for the sandwich loot functions that roll nested tables.
    fn loot_table_load(&self, _context: &dyn DataLoadContext, event: &mut LootTableLoadEvent<'_>) {
        loot::capture_table(event.id, event.table);
    }

    /// A sandwich's block drops its layers, not an empty item.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        blocks::on_block_drops(level, event)
    }

    /// Eating a sandwich: the ingredient behaviours, its food, its statistics and its
    /// advancements (J's `SandwichItem.finishUsingItem`).
    fn living_entity_use_item_finish(
        &self,
        host: HostSide<'_>,
        event: &mut LivingEntityUseItemFinishEvent<'_>,
    ) {
        let HostSide::Server(host) = host else {
            return;
        };
        if event.stack.item().id(&*host) != Some(ids::SANDWICH_ITEM) {
            return;
        }
        let living = event
            .entity
            .and_then(|id| host.entity(id as u32))
            .and_then(|entity| host.living(entity));
        let player = living.and_then(|living| living.player(&*host));
        let already_applied = event.entity.is_some_and(items::take_applied);
        if !already_applied && let Some(living) = living {
            behaviors::apply_eaten(host, event.stack, living);
        }
        foods::finish(host, event.stack, player, living);
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("someassemblyrequired", Box::new(super::SomeAssembly))]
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
