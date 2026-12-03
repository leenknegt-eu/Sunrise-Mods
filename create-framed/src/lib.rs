//! Create: Framed native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Declares all 489 colored, tinted, and reinforced framed glass blocks, panes, doors, and
//! trapdoors, with `create:wrench` horizontal rotation support.

mod placement;

use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult,
    RightClickBlockEvent, SoundSource,
};

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

#[derive(Default)]
struct CreateFramed;

/// `overrides.json` as `data_pack_files` takes it: each file by its key.
fn overrides() -> Vec<(String, Vec<u8>)> {
    let files: mod_api::serde_json::Map<String, mod_api::serde_json::Value> =
        mod_api::serde_json::from_str(include_str!("overrides.json")).unwrap_or_default();
    files
        .into_iter()
        .map(|(key, file)| (key, file.to_string().into_bytes()))
        .collect()
}

#[mod_api::sunrise_mod]
impl Hooks for CreateFramed {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
    }

    /// The jar's loot tables and advancements in other mods' namespaces, in 26.3's form. A mod's
    /// `data/` may not hold them (`tools/upgrade-jar-data`).
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        event.files.extend(overrides());
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        if held_id.as_deref() != Some("create:wrench") {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        if !block_id.starts_with("createframed:") {
            return Flow::Continue;
        }
        let next_state = {
            let facts = host.block_states();
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .and_then(|f| state.with(&facts, "facing", rotate_horizontal(f)).ok())
        };
        if let Some(next_state) = next_state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next_state, flags);
            level.play_sound(
                host,
                "minecraft:block.glass.place",
                [
                    f64::from(click.pos[0]) + 0.5,
                    f64::from(click.pos[1]) + 0.5,
                    f64::from(click.pos[2]) + 0.5,
                ],
                SoundSource::Blocks,
                0.7,
                1.1,
                None,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn rotates_framed_doors_and_trapdoors() {
        assert_eq!(super::rotate_horizontal("north"), "east");
        assert_eq!(super::rotate_horizontal("west"), "north");
    }
}

#[cfg(test)]
mod overrides_tests {
    #[test]
    fn the_overrides_parse_and_are_keyed_for_the_hook() {
        let files = super::overrides();
        assert!(!files.is_empty());
        assert!(
            files
                .iter()
                .all(|(key, _)| key.contains('/') && key.contains(':'))
        );
    }
}
