//! Create: Escalated native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Walkways and escalators are endless moving floors: a chain of walkway blocks between
//! two terminals, driven by shafts, that carries entities along it. Handrails sit on top.
//! The chain, its geometry and its movement are upstream's
//! (`rbasamoyai/escalated/walkways`), ported here.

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
    self, ComponentType, Hooks, Identifier, PackPosition, PackRegistration, PackSource, PackType,
    RegistrationContext, ServerHost, Text,
};

#[derive(Default)]
struct Escalated;

#[mod_api::sunrise_mod]
impl Hooks for Escalated {
    /// A hidden, always-active data pack adding the walkways and handrails to
    /// `create:safe_nbt`: a mod may not ship files in Create's namespace itself.
    fn add_pack_finders(
        &self,
        _context: &mut dyn mod_api::PackDiscoveryContext,
        event: &mut mod_api::AddPackFindersEvent<'_>,
    ) {
        if event.packs.pack_type() != PackType::ServerData {
            return;
        }
        let Ok(location) =
            Identifier::parse("escalated:data/escalated/datapacks/walkway_safe_nbt")
        else {
            return;
        };
        let mut pack = PackRegistration::new(
            location,
            PackType::ServerData,
            Text::literal("Walkways and handrails as Create safe NBT blocks"),
        );
        pack.source = PackSource::BuiltIn;
        pack.always_active = true;
        pack.position = PackPosition::Top;
        pack.hidden = true;
        let _ = event.packs.add_pack_finders(pack);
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
