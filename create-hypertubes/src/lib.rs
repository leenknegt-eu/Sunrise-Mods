//! Create: Hypertubes native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Hypertubes are a tube network: tube blocks join to each other with Bezier
//! connections, an entrance sucks travelling entities in when its cogwheel turns,
//! accelerators speed them up, and junctions send them out one of three ways.
//!
//! The blocks, block entities, connection and travel logic are ported from
//! upstream. Textures, models, sounds and translations come from the player's
//! own copy of the jar.

mod block_entities;
mod blocks;
mod client_render;
mod collision;
mod connection;
mod create_kinetics;
mod engine;
mod filler;
mod items;
mod machines;
mod math;
mod state;
mod travel;
mod travel_runtime;

use mod_api::{
    AddSectionGeometryEvent, BreakBlockEvent, ClientHost, ClientLevelLoadEvent,
    ClientLevelUnloadEvent, ClientTickPostEvent, EntityPlaceEvent, EntitySizeEvent,
    EntityTickPreEvent, Flow, HitHost, Hooks, Host, HostSide, LivingDamagePreEvent,
    LivingTravelEvent, LoopContext, PlayerLoggedOutEvent, PlayerMoveEvent, Registrar,
    RegistrationContext, ServerHost, ServerStoppedEvent,
};

#[derive(Default)]
struct Hypertube;

#[mod_api::sunrise_mod]
impl Hooks for Hypertube {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let kinds = block_entities::register(r);
        blocks::register(r);
        items::register(r);
        create_kinetics::register_parts(
            r,
            &create_kinetics::KineticKinds {
                entrance: kinds.entrance,
                accelerator: kinds.accelerator,
                junction: kinds.junction,
            },
        );
    }

    /// `ModServerEvents.onEntityTick`: `TravelManager.entityTick` at `EntityTickEvent.Pre`.
    fn entity_tick_pre(&self, host: HostSide<'_>, event: &mut EntityTickPreEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let Some(entity) = host.entity(event.entity) else {
            return Flow::Continue;
        };
        travel_runtime::entity_tick(host, entity, event.kind);
        Flow::Continue
    }

    /// The player's own movement reports are vetoed while a tube carries them,
    /// as upstream's client mover owns the movement.
    fn player_move(&self, _host: &mut dyn ServerHost, event: &mut PlayerMoveEvent) -> Flow {
        if travel_runtime::is_travelling_uuid(event.player) {
            event.cancelled = true;
        }
        Flow::Continue
    }

    /// `EntityTravelingMixin.getGravity`: no gravity, and no input, while travelling.
    fn living_travel(&self, _context: &dyn LoopContext, event: &mut LivingTravelEvent<'_>) -> Flow {
        if travel_runtime::is_travelling(event.entity) {
            *event.input = [0.0; 3];
            *event.velocity = [0.0; 3];
            event.cancelled = true;
        }
        Flow::Continue
    }

    /// `ModServerEvents.entityHitBoxChangesWhenInHypertube`: 0.5 by 0.5.
    fn entity_size(&self, _host: &dyn Host, event: &mut EntitySizeEvent<'_>) {
        travel_runtime::entity_size(event.entity, event.size);
    }

    /// `ModServerEvents.onEntityHurt`: nothing hurts a traveller, nor the first hit just after.
    fn living_damage_pre(&self, _level: &mut dyn HitHost, event: &mut LivingDamagePreEvent<'_>) {
        if travel_runtime::shrugs_off_damage(event.entity as u32) {
            let _ = event.container.set_new_damage(0.0);
        }
    }

    /// `ModServerEvents.playerBreakBlock`: no breaking blocks while travelling.
    fn break_block(&self, host: &mut dyn ServerHost, _event: &mut BreakBlockEvent<'_>) -> Flow {
        match host.players().acting_player() {
            Some(player) if travel_runtime::is_travelling_uuid(player.uuid()) => Flow::Cancel,
            _ => Flow::Continue,
        }
    }

    /// `ModServerEvents.playerPlaceBlock`: no placing blocks while travelling.
    fn entity_place(&self, _host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        match event.placer {
            Some(placer) if travel_runtime::is_travelling(placer.id()) => Flow::Cancel,
            _ => Flow::Continue,
        }
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        travel_runtime::player_logged_out(host, event.player);
    }

    fn add_section_geometry(
        &self,
        _context: &RegistrationContext,
        event: &mut AddSectionGeometryEvent<'_>,
    ) {
        event
            .renderers
            .register(std::sync::Arc::new(client_render::TubeSectionGeometry));
    }

    fn client_level_load(&self, _host: &mut dyn ClientHost, event: &mut ClientLevelLoadEvent<'_>) {
        client_render::set_current_dimension(event.dimension);
    }

    fn client_level_unload(
        &self,
        _host: &mut dyn ClientHost,
        event: &mut ClientLevelUnloadEvent<'_>,
    ) {
        client_render::level_unloaded(event.dimension);
    }

    /// Sections whose tube data changed are re-meshed once a tick.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        client_render::flush_dirty(host);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        travel_runtime::clear_all();
        block_entities::clear_all();
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("create_hypertube", Box::new(Hypertube))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
