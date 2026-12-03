//! Create Deco native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Handles coinstack stacking (1..=8 layers), cage lamp toggling/inversion, catwalk/railing/
//! wedge/shipping container wrench interactions, and placard/decal orientation.

mod engine;
mod held;
mod placement;

use engine::{next_coinstack_layer, wrench_deco};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, DataPackFilesEvent, Flow, Hand, Hooks, HostBlockStates,
    HostSide, InteractionResult, ModContainer, RightClickBlockEvent, ServerHost, SoundSource, Text,
    UseWithoutItemEvent,
};

const SHIPPING_CONTAINERS: [&str; 16] = [
    "createdeco:white_shipping_container",
    "createdeco:orange_shipping_container",
    "createdeco:magenta_shipping_container",
    "createdeco:light_blue_shipping_container",
    "createdeco:yellow_shipping_container",
    "createdeco:lime_shipping_container",
    "createdeco:pink_shipping_container",
    "createdeco:gray_shipping_container",
    "createdeco:light_gray_shipping_container",
    "createdeco:cyan_shipping_container",
    "createdeco:purple_shipping_container",
    "createdeco:blue_shipping_container",
    "createdeco:brown_shipping_container",
    "createdeco:green_shipping_container",
    "createdeco:red_shipping_container",
    "createdeco:black_shipping_container",
];

struct ContainerPart;

#[mod_api::sunrise_part]
impl BlockPart for ContainerPart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let be = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let mut items = 0u32;
        let mut used = 0u32;
        for slot in 0..27u32 {
            if let Ok(Some(s)) = be.item_slot(&*host, slot) {
                items += s.count();
                used += 1;
            }
        }
        let _ = player.action_bar(
            host,
            Text::literal(format!("Shipping Container: {items} items ({used}/27 slots)")),
        );
        Some(InteractionResult::Success)
    }
}

#[derive(Default)]
struct CreateDeco;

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
impl Hooks for CreateDeco {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        let every: Vec<usize> = (0..27).collect();
        for block_id in SHIPPING_CONTAINERS {
            let key = r.block_key(block_id);
            r.block_container(
                &key,
                ModContainer {
                    slots: 27,
                    faces: std::array::from_fn(|_| every.clone()),
                    inputs: every.clone(),
                    outputs: every.clone(),
                    insert_rules: Vec::new(),
                    menu: None,
                },
            );
            r.block_part(key, ContainerPart);
        }
        let _ = r
            .block_entity_type("shipping_container")
            .blocks(&SHIPPING_CONTAINERS)
            .build();
    }

    /// The jar's advancements in other mods' namespaces, left out. A mod's `data/` may not hold
    /// them (`tools/upgrade-jar-data`).
    fn data_pack_files(&self, _host: &mut dyn ServerHost, event: &mut DataPackFilesEvent<'_>) {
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
        let block_id = state
            .block()
            .id(&*host)
            .map(str::to_owned)
            .unwrap_or_default();
        if !block_id.starts_with("createdeco:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Coin stacking onto matching coinstack block (1 -> 8 layers).
        if block_id.ends_with("_coinstack") {
            if let Some(ref item_id) = held_id {
                let next_state = {
                    let facts = host.block_states();
                    let cur = state
                        .property(&facts, "layers")
                        .ok()
                        .flatten()
                        .unwrap_or("1");
                    next_coinstack_layer(&block_id, item_id, cur)
                        .and_then(|next| state.with(&facts, "layers", next).ok())
                };
                if let Some(next_state) = next_state {
                    if !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, click.pos, next_state, flags);
                    level.play_sound(
                        host,
                        "minecraft:block.chain.place",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.3,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        // 2. Bare-hand click on Cage Lamps toggles lit state.
        if held_id.is_none() && block_id.ends_with("_lamp") {
            let next_state = {
                let facts = host.block_states();
                let lit = state
                    .property(&facts, "lit")
                    .ok()
                    .flatten()
                    .unwrap_or("true");
                let next = if lit == "true" { "false" } else { "true" };
                state.with(&facts, "lit", next).ok()
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.6,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Create Wrench interactions on Create Deco blocks.
        if held_id.as_deref() == Some("create:wrench") {
            let (next_state, feedback) = {
                let facts = host.block_states();
                match wrench_deco(&block_id, sneaking, |p| {
                    state.property(&facts, p).ok().flatten()
                }) {
                    Some(m) => (state.with(&facts, m.property, m.value).ok(), m.feedback),
                    None => (None, None),
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                if let Some(msg) = feedback {
                    let _ = player.tell(host, Text::literal(msg));
                }
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        Flow::Continue
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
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
