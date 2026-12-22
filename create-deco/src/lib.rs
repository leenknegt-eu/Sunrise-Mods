//! Create Deco native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Handles coinstack stacking (1..=8 layers), cage lamp toggling/inversion, catwalk/railing/
//! wedge/shipping container wrench interactions, and placard/decal orientation.

mod engine;
mod held;
mod placement;

use engine::{
    CAGE_LAMP_BLOCKS, TRAPDOOR_BLOCKS, UNLOCKED_DOOR_BLOCKS, lamp_lit_for_power,
    next_coinstack_layer, should_apply_lamp_redstone, wrench_deco,
};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, DataPackFilesEvent, Flow, Hand, Hooks, Host,
    HostBlockStates, HostSide, InteractionResult, ItemStack, LevelWriteHost, ModContainer,
    NeighborChangedEvent, OnPlaceEvent, RightClickBlockEvent, ServerHost, SoundSource, Text,
    UseWithoutItemEvent,
};

#[cfg(not(test))]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static LAMP_POWERED: RefCell<HashMap<(String, [i32; 3]), bool>> = RefCell::new(HashMap::new());
}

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
            Text::translate(
                "createdeco.sunrise.container_status",
                vec![
                    Text::literal(items.to_string()),
                    Text::literal(used.to_string()),
                ],
            ),
        );
        Some(InteractionResult::Success)
    }
}

struct CageLampPart;

#[mod_api::sunrise_part]
impl BlockPart for CageLampPart {
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dim = event.dimension.key().id().to_owned();
        let Some(now_powered) = level.has_neighbor_signal(pos) else {
            return;
        };
        LAMP_POWERED.with(|m| {
            m.borrow_mut().insert((dim, pos), now_powered);
        });
        if now_powered {
            let (inverted, lit) = {
                let facts = level.block_states();
                (
                    event.state.property(&facts, "inverted").ok().flatten() == Some("true"),
                    event.state.property(&facts, "lit").ok().flatten() == Some("true"),
                )
            };
            let desired = lamp_lit_for_power(now_powered, inverted);
            if (desired == "true") != lit {
                let _ = level.set_block_property(
                    pos,
                    "lit",
                    desired,
                    BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
                );
            }
        }
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let dim = event.dimension.key().id().to_owned();
        let Some(now_powered) = level.has_neighbor_signal(pos) else {
            return;
        };
        let prev = LAMP_POWERED.with(|m| {
            let mut m = m.borrow_mut();
            let prev = m.get(&(dim.clone(), pos)).copied();
            m.insert((dim, pos), now_powered);
            prev
        });
        if should_apply_lamp_redstone(prev, now_powered) {
            let (inverted, lit) = {
                let facts = level.block_states();
                (
                    event.state.property(&facts, "inverted").ok().flatten() == Some("true"),
                    event.state.property(&facts, "lit").ok().flatten() == Some("true"),
                )
            };
            let desired = lamp_lit_for_power(now_powered, inverted);
            if (desired == "true") != lit {
                let _ = level.set_block_property(
                    pos,
                    "lit",
                    desired,
                    BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
                );
            }
        }
    }
}

struct DecoDoorPart;

#[mod_api::sunrise_part]
impl BlockPart for DecoDoorPart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        let (open, next, other_pos, next_open_str) = {
            let facts = host.block_states();
            let open = state.property(&facts, "open").ok().flatten()? != "true";
            let next_open = if open { "true" } else { "false" };
            let half = state
                .property(&facts, "half")
                .ok()
                .flatten()
                .map(str::to_owned);
            let next = state.with(&facts, "open", next_open).ok();
            let other_pos = match half.as_deref() {
                Some("lower") => Some([click.pos[0], click.pos[1] + 1, click.pos[2]]),
                Some("upper") => Some([click.pos[0], click.pos[1] - 1, click.pos[2]]),
                _ => None,
            };
            (open, next, other_pos, next_open)
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if let Some(next) = next {
            let _ = level.set_block(host, click.pos, next, flags);
        }
        if let Some(other_pos) = other_pos
            && let Some(other_state) = level.block_state(&*host, other_pos)
            && other_state.block() == state.block()
        {
            let next_other = {
                let facts = host.block_states();
                other_state.with(&facts, "open", next_open_str).ok()
            };
            if let Some(next_other) = next_other {
                let _ = level.set_block(host, other_pos, next_other, flags);
            }
        }
        let sound = if open {
            "minecraft:block.iron_door.open"
        } else {
            "minecraft:block.iron_door.close"
        };
        level.play_sound(
            host,
            sound,
            center(click.pos),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

struct DecoTrapdoorPart;

#[mod_api::sunrise_part]
impl BlockPart for DecoTrapdoorPart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        let (open, next) = {
            let facts = host.block_states();
            let open = state.property(&facts, "open").ok().flatten()? != "true";
            let next_open = if open { "true" } else { "false" };
            (open, state.with(&facts, "open", next_open).ok())
        };
        if let Some(next) = next {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next, flags);
        }
        let sound = if open {
            "minecraft:block.iron_trapdoor.open"
        } else {
            "minecraft:block.iron_trapdoor.close"
        };
        level.play_sound(
            host,
            sound,
            center(click.pos),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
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
            #[cfg(not(test))]
            let _ = create::api::contraptions::register_simple_storage(r, block_id);
        }
        let _ = r
            .block_entity_type("shipping_container")
            .blocks(&SHIPPING_CONTAINERS)
            .build();

        for block_id in CAGE_LAMP_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, CageLampPart);
        }
        for block_id in UNLOCKED_DOOR_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, DecoDoorPart);
        }
        for block_id in TRAPDOOR_BLOCKS {
            let key = r.block_key(block_id);
            r.block_part(key, DecoTrapdoorPart);
        }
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
        if click.stack.is_some_and(|s| is_wrench(&*host, s)) {
            let powered = level.has_neighbor_signal(&*host, click.pos);
            let (next_state, feedback) = {
                let facts = host.block_states();
                match wrench_deco(&block_id, sneaking, |p| {
                    state.property(&facts, p).ok().flatten()
                }) {
                    Some(m) => {
                        let updated = state.with(&facts, m.property, m.value).ok();
                        let updated = if m.property == "inverted" {
                            let lit = lamp_lit_for_power(powered, m.value == "true");
                            updated.and_then(|s| s.with(&facts, "lit", lit).ok())
                        } else {
                            updated
                        };
                        (updated, m.feedback)
                    }
                    None => (None, None),
                }
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                if let Some(msg) = feedback {
                    let _ = player.tell(host, Text::translate(msg, Vec::new()));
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

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createdeco", Box::new(super::CreateDeco))]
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
