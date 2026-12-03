//! Create Ore Excavation native mod for Sunrise, compatible with `create-sunrise`.

mod engine;

use engine::{COE_RECIPE_TYPES, OreVein, rotate_horizontal};
use mod_api::{
    self, BlockUpdateFlags, Flow, Hand, Hooks, HostBlockStates, HostSide, Identifier,
    InteractionResult, ItemStack, Registrar, RegistrationContext, RightClickBlockEvent,
    RightClickItemEvent, ServerHost, SoundSource, Text,
};

#[derive(Default)]
struct OreExcavation;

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
impl Hooks for OreExcavation {
    /// The jar's loot tables and advancements in other mods' namespaces, in 26.3's form. A mod's
    /// `data/` may not hold them (`tools/upgrade-jar-data`).
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        event.files.extend(overrides());
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        for id in COE_RECIPE_TYPES {
            r.register_recipe_type(id);
            r.register_raw_recipe_serializer(id, id);
        }
    }

    fn right_click_item(&self, host: HostSide, event: &mut RightClickItemEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        let held_id = click.stack.item().id(&*host).map(str::to_owned);
        if held_id.as_deref() != Some("createoreexcavation:vein_finder") {
            return Flow::Continue;
        }
        if let Some(player) = host.player(click.player) {
            if let Some(pos) = player.entity().position(&*host) {
                let cx = (pos[0].floor() as i32).div_euclid(16);
                let cz = (pos[2].floor() as i32).div_euclid(16);
                let vein = OreVein::sample_chunk(cx, cz);
                let _ = player.tell(host, Text::literal(format!("Vein Finder: {}", vein.label())));
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        let click = event.click;
        if click.hand != Hand::Main {
            return Flow::Continue;
        }
        let dim = click.dimension.key().id().to_owned();
        let Some(level) = host.level(&dim) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(click.player) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Flow::Continue;
        };
        let block_id = state.block().id(&*host).map(str::to_owned).unwrap_or_default();
        if !block_id.starts_with("createoreexcavation:") {
            return Flow::Continue;
        }
        let held_id = click.stack.and_then(|s| s.item().id(&*host).map(str::to_owned));

        // Clicking Drilling Machine or Sample Drill extracts/reports the chunk's vein.
        if matches!(
            block_id.as_str(),
            "createoreexcavation:drilling_machine" | "createoreexcavation:sample_drill"
        ) && held_id.as_deref() != Some("create:wrench")
        {
            let cx = click.pos[0].div_euclid(16);
            let cz = click.pos[2].div_euclid(16);
            let vein = OreVein::sample_chunk(cx, cz);
            if block_id == "createoreexcavation:drilling_machine" {
                if let Some(drop_id) = vein.drop_item() {
                    if let Some(stack) = make_stack(host, drop_id, 1) {
                        let _ = player.give_stack(host, stack);
                        level.play_sound(
                            host,
                            "minecraft:block.stone.break",
                            [f64::from(click.pos[0]) + 0.5, f64::from(click.pos[1]) + 0.5, f64::from(click.pos[2]) + 0.5],
                            SoundSource::Blocks,
                            0.7,
                            0.9,
                            None,
                        );
                    }
                }
            }
            let _ = player.tell(host, Text::literal(format!("Excavator chunk vein: {}", vein.label())));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        if held_id.as_deref() == Some("create:wrench") {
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
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

#[cfg(test)]
mod overrides_tests {
    #[test]
    fn the_overrides_parse_and_are_keyed_for_the_hook() {
        let files = super::overrides();
        assert!(!files.is_empty());
        assert!(files.iter().all(|(key, _)| key.contains('/') && key.contains(':')));
    }
}
