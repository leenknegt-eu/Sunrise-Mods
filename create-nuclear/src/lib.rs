//! Create Nuclear native mod for Sunrise, compatible with `create-sunrise`.

pub mod components;
pub mod content;
pub mod create_api;
mod fan;
mod fan_recipes;
pub mod fluid_util;
pub mod jar_recipes;
pub mod radiation;
pub mod reactor;

use mod_api::{self, Flow, Hooks, HostSide};

/// The fan processing recipe types (`CNRecipeTypes.ENRICHED`, `SNOW_POWDER`), one per fan type.
const FAN_TYPES: [&str; 2] = ["createnuclear:enriched", "createnuclear:snow_powder"];

#[derive(Default)]
struct CreateNuclear;

#[mod_api::sunrise_mod]
impl Hooks for CreateNuclear {
    fn register(&self, r: &mut dyn mod_api::Registrar, cx: &mod_api::RegistrationContext) {
        content::register(r, cx);
        content::register_attachment(r);
        reactor::blocks::register(r);
        for id in FAN_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
        #[cfg(not(test))]
        {
            fan::register(r);
            reactor::display::register();
        }
    }

    fn tags_updated(&self, cx: &dyn mod_api::ReloadContext, event: &mut mod_api::TagsUpdatedEvent) {
        if matches!(event.cause, mod_api::TagsUpdateCause::ServerDataLoad { .. }) {
            fan_recipes::load(cx, &FAN_TYPES);
        }
    }

    fn component_types(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::ComponentTypesEvent<'_>,
    ) {
        components::register(event);
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _context: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("createnuclear", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    /// `RadiationCapability.onEntityTick`: every living entity's dose runs
    /// before its own tick.
    fn entity_tick_pre(&self, host: HostSide, event: &mut mod_api::EntityTickPreEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(entity) = host.entity(event.entity) else {
            return Flow::Continue;
        };
        let kind = event.kind.to_owned();
        let dimension = event.dimension.to_owned();
        radiation::tick(host, entity, &kind, &dimension);
        Flow::Continue
    }

    /// `ReactorBluePrintItem.appendHoverText`: the blueprint's hint lines.
    fn item_tooltip(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::ItemTooltipEvent<'_>,
    ) {
        reactor::menus::blueprint_tooltip(host, event);
    }

    /// `/cn radiationinfo <targets>`.
    fn register_commands(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::RegisterCommandsEvent<'_>,
    ) {
        radiation::register_commands(event);
    }

    /// `ReactorBluePrintItem.use`: a right click with the blueprint opens its
    /// pattern menu (shift-right-click upstream only sends a chat link).
    fn right_click_item(
        &self,
        host: HostSide,
        event: &mut mod_api::RightClickItemEvent<'_>,
    ) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != mod_api::Hand::Main {
            return Flow::Continue;
        }
        if click.stack.item().id(&*host) != Some("createnuclear:reactor_blueprint_item") {
            return Flow::Continue;
        }
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            // `ReactorBluePrintItem.use` with Shift: the wiki link in chat.
            let _ = player.tell(host, reactor::menus::blueprint_chat_link());
            *event.cancellation_result = mod_api::InteractionResult::Success;
            return Flow::Cancel;
        }
        if reactor::menus::open_blueprint_menu(host, player, click.hand, click.stack) {
            *event.cancellation_result = mod_api::InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The world closed: drop the per-session caches.
    fn server_stopped(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        _event: &mut mod_api::ServerStoppedEvent,
    ) {
        radiation::forget_world_state();
        reactor::controller::forget_all_sims();
        reactor::blocks::forget_sent();
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new(
            "createnuclear",
            Box::new(super::CreateNuclear),
        )]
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
