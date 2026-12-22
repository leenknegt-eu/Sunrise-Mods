//! Create: Escalated native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Walkways and escalators are endless moving floors: a chain of walkway blocks between
//! two terminals, driven by shafts, that carries entities along it. Handrails sit on top.
//! The chain, its geometry and its movement are upstream's
//! (`rbasamoyai/escalated/walkways`), ported here.

mod create_tags;
mod blocks;
mod chain;
mod connector;
mod create_api;
mod handrail;
mod input;
mod movement;
mod state;
mod travel;
mod walkway;

use mod_api::{
    self, ComponentType, Hooks,     RegistrationContext, ServerHost, };

#[derive(Default)]
struct Escalated;

#[mod_api::sunrise_mod]
impl Hooks for Escalated {
    /// The blocks and items the port adds to Create's tags.
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        create_tags::contribute(event.files);
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        walkway::register(r);
        handrail::register(r);
        connector::register(r);
    }

    /// `EscalatedDataComponents.WALKWAY_FIRST_TERMINAL`: the first terminal a steps item
    /// clicked, kept on the stack between clicks.
    fn component_types(&self, _context: &RegistrationContext, event: &mut mod_api::ComponentTypesEvent<'_>) {
        event.register(ComponentType::new(blocks::FIRST_TERMINAL_COMPONENT));
    }

    /// `CreateEscalated.onServerTick`: the walkway travel tracker.
    fn server_tick(&self, host: &mut dyn ServerHost, _event: &mut mod_api::ServerTickEvent<'_>) {
        travel::tick(host);
    }

    /// `AbstractWalkwayBlock.onRemove`: a broken walkway merges its sides and removes the
    /// neighbouring segments, and a walkway with a shaft drops it.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut mod_api::BreakBlockEvent<'_>) -> mod_api::Flow {
        if event.cancelled {
            return mod_api::Flow::Continue;
        }
        let Some(player) = host.players().acting_player() else {
            return mod_api::Flow::Continue;
        };
        let Some(level) = player.entity().level(&*host) else {
            return mod_api::Flow::Continue;
        };
        if let Some(info) = walkway::walk_at(level, &*host, event.pos) {
            if info.has_walkway_shaft() && player.is_creative(&*host) != Some(true) {
                if let Some(shaft) = walkway::shaft_stack(&*host) {
                    let _ = level.pop_resource(host, event.pos, shaft);
                }
            }
            walkway::on_walkway_removed(host, level, event.pos, event.state);
        } else if handrail::handrail_at_block(&*host, level, event.pos) {
            handrail::on_handrail_removed(host, level, event.pos);
        }
        mod_api::Flow::Continue
    }

    /// The keys a guest's `ServerboundPlayerInputPacket` reports, kept for the walkway
    /// movement assist (upstream reads `LivingEntity.zza`/`xxa`).
    fn player_input(&self, _host: &mut dyn ServerHost, event: &mut mod_api::PlayerInputEvent<'_>) {
        input::record(event.player, event.flags);
    }

    /// A player left: their input goes with them.
    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut mod_api::PlayerLoggedOutEvent<'_>) {
        input::forget(event.player);
    }

    /// `CreateEscalated.onServerStopping`.
    fn server_stopping(&self, _host: &mut dyn ServerHost, _event: &mut mod_api::ServerStoppingEvent) {
        travel::clear();
        state::clear_all();
        input::clear();
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("escalated", Box::new(Escalated))]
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
