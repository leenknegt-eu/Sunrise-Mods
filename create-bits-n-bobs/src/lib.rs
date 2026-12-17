//! Create: Bits 'n' Bobs native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Ported from upstream 2.3.5 (MIT): the dyed chairs, the lights, and the kinetic blocks that
//! are Create's own in another skin. The rest of the mod is listed with its reason in the
//! README.

mod chairs;
mod display;
mod fluids;
mod grating;
mod kinetics;
mod lights;
mod load_conditions;

use mod_api::{
    self, DataPackFilesEvent, EntityJoinLevelEvent, EntityMountEvent, Flow, Hooks, HostSide,
    LevelTickPostEvent, Registrar, RegistrationContext, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent,
};

#[derive(Default)]
struct BitsNBobs;

/// `overrides.json` as `data_pack_files` takes it: each file by its key. It holds the jar's
/// loot tables and advancements in other mods' namespaces, which a mod's `data/` may not.
fn overrides() -> Vec<(String, Vec<u8>)> {
    let files: mod_api::serde_json::Map<String, mod_api::serde_json::Value> =
        mod_api::serde_json::from_str(include_str!("overrides.json")).unwrap_or_default();
    files
        .into_iter()
        .map(|(key, file)| (key, file.to_string().into_bytes()))
        .collect()
}

#[mod_api::sunrise_mod]
impl Hooks for BitsNBobs {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        chairs::register(r);
        display::register(r);
        grating::register(r);
        lights::register(r);
        load_conditions::register(r);
        kinetics::register(r);
        fluids::register(r);
    }

    /// The jar's data in other mods' namespaces, which `data/` may not hold.
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
        event.files.extend(overrides());
    }

    /// Chair clicks: dye and sitting, answered on the client too.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        chairs::right_click_chair(host, event)
    }

    /// Seats are entities: reclaim them when loaded, and drop them when their rider leaves.
    fn entity_join_level(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        chairs::on_entity_join(event)
    }

    fn entity_mount(&self, host: &mut dyn ServerHost, event: &mut EntityMountEvent<'_>) -> Flow {
        chairs::on_mount(host, event)
    }

    /// Seat placement and cleanup once per level tick.
    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let dim = event.level.dimension_id().to_owned();
        chairs::tick_seats(host, event.level, &dim);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        chairs::clear_on_stop();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_overrides_parse_and_are_keyed_for_the_hook() {
        let files = super::overrides();
        assert!(!files.is_empty());
        for (key, body) in files {
            assert!(key.contains('/'), "{key}");
            assert!(!body.is_empty(), "{key}");
        }
    }
}
