//! Create: Copycats+ native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Material application, offhand auto-apply on placement, material orientation cycling,
//!   wrench extraction, connected-texture toggling, break-block material refunds, dynamic light,
//!   material place sounds, and ice/slime friction across all 43 placeable Copycats+ block shapes.
//! - Per-part multi-material support for `copycat_slab` (`bottom`/`top`), `copycat_board` /
//!   `copycat_box` / `copycat_catwalk` (6 faces), and `copycat_byte` (8 sub-voxels).
//! - Real visual material rendering on the client via `BlockEntityPart::block_entity_submit`,
//!   cutting each populated sub-part's material sprites to its exact bounds with biome tinting.

mod create_kinetics;
mod engine;
mod held;
mod jar_recipes;
mod placement;
mod saved;

use engine::{
    BOARD_FACES, BYTES_TAG, COPYCAT_BLOCKS, CopycatStore, DEFAULT_PART, MATERIAL_TAG,
    MATERIALS_TAG, aggregate_friction, board_face_box, build_sync_nbt, byte_octant_box,
    byte_octant_index, byte_octant_key, byte_shapes_for_mask, face_name, is_copycat_block,
    is_kinetic_copycat, is_valid_material, material_id_from_state, material_light_level,
    next_cycle_value, read_nbt_materials, resolve_board_part, resolve_byte_add_octant,
    resolve_byte_part, resolve_slab_part, rotate_axis_around_face, slab_active_parts,
    slab_part_box, sync_part_keys,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityPart, BlockEntityShapes, BlockEntitySubmitEvent,
    BlockEntityUpdateTagEvent, BlockFace, BlockMetadata, BlockPart, BlockState, BlockUpdateFlags,
    ClientHost, Compound, Direction, Flow, FrictionEvent, Hand, Hooks, Host, HostBlockStates,
    HostSide, Identifier, InteractionResult, ItemPart, ItemStack, LevelHost, LevelRef, LevelSide,
    LightEmissionEvent, OnBlockPlacedByEvent, Registrar, RegistrationContext, RightClickBlockEvent,
    ServerHost, ServerStoppedEvent, SoundSource, Tag, Text,
};
use std::cell::RefCell;

#[cfg(not(test))]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}

/// Schematic item cost for a copycat block: the block itself (2 for double slab, popcount for
/// `copycat_byte`) plus one item per applied material state in the block entity NBT.
fn schematic_cost(
    block: &str,
    properties: &[(&str, &str)],
    data: Option<&Compound>,
) -> Option<Vec<(String, u32)>> {
    if properties.contains(&("half", "upper")) {
        return None;
    }
    let mut counts: std::collections::BTreeMap<String, u32> = std::collections::BTreeMap::new();
    let (parts, legacy, bytes_mask) = data.map(read_nbt_materials).unwrap_or_default();
    let base_count = if block == "copycats:copycat_slab" && properties.contains(&("type", "double"))
    {
        2
    } else if block == "copycats:copycat_byte" && bytes_mask != 0 {
        bytes_mask.count_ones()
    } else {
        1
    };
    *counts.entry(block.to_owned()).or_default() += base_count;
    if !parts.is_empty() {
        for state_str in parts.values() {
            let mat_id = material_id_from_state(state_str);
            if !mat_id.is_empty() {
                *counts.entry(mat_id.to_owned()).or_default() += 1;
            }
        }
    } else if let Some(state_str) = legacy {
        let mat_id = material_id_from_state(&state_str);
        if !mat_id.is_empty() {
            *counts.entry(mat_id.to_owned()).or_default() += 1;
        }
    }
    Some(counts.into_iter().collect())
}

/// Small expansion so the material's quads sit cleanly over the copycat base model.
const OVER: f32 = 1.0 / 512.0;

thread_local! {
    static DROPS: RefCell<Vec<(String, [i32; 3], String)>> = const { RefCell::new(Vec::new()) };
    static STORE: RefCell<CopycatStore> = RefCell::new(CopycatStore::default());
}

#[derive(Default)]
struct CopycatsPlus;

/// `FeatureEnabledCondition`: every feature is on by default, and `invert` turns the answer.
struct FeatureEnabled;

impl mod_api::LoadCondition for FeatureEnabled {
    fn test(&self, args: &mod_api::serde_json::Value) -> Result<bool, mod_api::ConditionError> {
        Ok(args["invert"] != true)
    }
}

/// Sync a copycat block's per-part materials (and byte octant mask) to its block entity NBT.
fn sync_block_entity(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    dim: &str,
    block_id: &str,
) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let include_bytes = block_id == "copycats:copycat_byte";
    let data = STORE.with_borrow(|s| {
        build_sync_nbt(s.get_block(dim, pos), sync_part_keys(block_id), include_bytes)
    });
    let _ = be.replace_data(host, data);
}

/// Collect the enabled faces of a `copycat_board` state (falling back to `["down"]`).
fn board_enabled_faces(facts: &dyn BlockMetadata, state: BlockState) -> Vec<&'static str> {
    let mut enabled: Vec<&'static str> = BOARD_FACES
        .iter()
        .copied()
        .filter(|&face| state.property(facts, face).ok().flatten() == Some("true"))
        .collect();
    if enabled.is_empty() {
        enabled.push("down");
    }
    enabled
}

/// Resolve the sub-part key targeted by a click on `block_id` / `state`.
fn resolve_target_part(
    facts: &dyn BlockMetadata,
    block_id: &str,
    state: BlockState,
    bytes_mask: u8,
    local_hit: [f64; 3],
    face: [i32; 3],
) -> &'static str {
    match block_id {
        "copycats:copycat_slab" => {
            let slab_type = state.property(facts, "type").ok().flatten().unwrap_or("bottom");
            resolve_slab_part(slab_type, local_hit, face)
        }
        "copycats:copycat_board" => {
            let enabled = board_enabled_faces(facts, state);
            resolve_board_part(&enabled, local_hit, face).unwrap_or("down")
        }
        "copycats:copycat_byte" => resolve_byte_part(bytes_mask, local_hit, face),
        _ => DEFAULT_PART,
    }
}

/// Read the active `copycat_byte` mask from `STORE`, falling back to BE NBT if needed.
fn current_byte_mask(host: &dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3]) -> u8 {
    if let Some(m) = STORE.with_borrow(|s| s.byte_mask(dim, pos)) {
        return m;
    }
    if let Some(be) = host.block_entity(level, pos)
        && let Some(data) = be.data(host)
    {
        let (_, _, mask) = read_nbt_materials(&data);
        if mask != 0 {
            return mask;
        }
    }
    1
}

/// Cycle the first supported orientation property on `mat_state` (`CopycatBlock.cycleMaterial`).
fn cycle_block_state(host: &dyn Host, mat_state: BlockState) -> Option<BlockState> {
    let facts = host.block_states();
    for prop in ["facing", "axis", "half", "open", "lit"] {
        if let Ok(Some(cur)) = mat_state.property(&facts, prop) {
            let mut next_val = next_cycle_value(prop, cur)?;
            for _ in 0..6 {
                if let Ok(updated) = mat_state.with(&facts, prop, next_val) {
                    return Some(updated);
                }
                next_val = next_cycle_value(prop, next_val)?;
            }
        }
    }
    None
}

fn material_place_sound(host: &dyn Host, state_str: &str) -> String {
    host.block_state_id(state_str)
        .and_then(|s| host.block_states().sound(s))
        .map(|s| s.place.as_str().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "minecraft:block.stone.place".to_owned())
}

fn block_face_normal(face: BlockFace) -> [i32; 3] {
    match face {
        BlockFace::Down => [0, -1, 0],
        BlockFace::Up => [0, 1, 0],
        BlockFace::North => [0, 0, -1],
        BlockFace::South => [0, 0, 1],
        BlockFace::West => [-1, 0, 0],
        BlockFace::East => [1, 0, 0],
        _ => [0, 1, 0],
    }
}

#[mod_api::sunrise_mod]
impl Hooks for CopycatsPlus {
    fn level_tick_post(&self, host: HostSide, event: &mut mod_api::LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let gone =
            DROPS.with_borrow_mut(|d| d.extract_if(.., |(at, ..)| *at == dim).collect::<Vec<_>>());
        for (_, pos, id) in gone {
            held::drop_at(host, event.level, pos, &id, 1);
        }
    }

    /// The jar's recipes are read here and added, converted, by `data_pack_files`.
    fn add_server_reload_listeners(
        &self,
        _cx: &dyn mod_api::ReloadContext,
        event: &mut mod_api::AddServerReloadListenersEvent<'_>,
    ) {
        jar_recipes::listen("copycats", event);
    }

    fn data_pack_files(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        jar_recipes::contribute(event);
    }

    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        r.register_load_condition("copycats:feature_enabled", FeatureEnabled);
        saved::register(r, "copycats:machines");
        for block_id in COPYCAT_BLOCKS {
            let ik = r.item_key(block_id);
            r.item_part(ik, CopycatItemPart);
            #[cfg(not(test))]
            let _ = create::api::schematics::register_item_requirement(block_id, |query| {
                schematic_cost(query.block, query.properties, query.data)
                    .map(create::api::schematics::ItemRequirement::Items)
            });
        }
        // The fluid pipe has its own type so Create's pipe capabilities stay off other copycats.
        let others: Vec<&str> = COPYCAT_BLOCKS
            .iter()
            .copied()
            .filter(|id| *id != "copycats:copycat_fluid_pipe")
            .collect();
        let be_type = r.block_entity_type("copycat").blocks(&others).build();
        let _ = r.block_entity_part(&be_type, CopycatBlockPart);
        let pipe_type = r
            .block_entity_type("copycat_fluid_pipe")
            .blocks(&["copycats:copycat_fluid_pipe"])
            .build();
        let _ = r.block_entity_part(&pipe_type, CopycatBlockPart);
        #[cfg(not(test))]
        {
            // Upstream's copycat fluid pipe extends Create's `FluidPipeBlock`.
            if let Err(e) = create::api::blocks::acts_as(
                r,
                "copycats:copycat_fluid_pipe",
                &pipe_type,
                "create:fluid_pipe",
            ) {
                log::error!("the copycat fluid pipe was refused: {e:?}");
            }
        }
        #[cfg(not(test))]
        {
            use create::api::blocks::{AliasOptions, acts_as_with};
            for block_id in KINETIC_COPYCATS {
                let target = block_id.replacen("copycats:copycat_", "create:", 1);
                if let Err(e) = acts_as_with(
                    r,
                    block_id,
                    &be_type,
                    &target,
                    AliasOptions::new().keep_own_renderer(),
                ) {
                    log::error!("{block_id} cannot act as {target}: {e}");
                }
            }
        }
    }

    fn level_load(&self, host: &mut dyn ServerHost, event: &mut mod_api::LevelLoadEvent<'_>) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(&self, host: &mut dyn ServerHost, _event: &mut mod_api::WorldSavedEvent) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        DROPS.with_borrow_mut(Vec::clear);
        STORE.with_borrow_mut(CopycatStore::clear);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old_block = level.state_block(event.old).map(str::to_owned);
        let old_is_cc = old_block.as_deref().is_some_and(is_copycat_block);
        let new_is_cc = level.state_block(event.new).is_some_and(is_copycat_block);
        if old_is_cc && !new_is_cc {
            let dim = event.dimension.key().id();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            if let Some(block_entry) = STORE.with_borrow_mut(|s| s.remove_all(dim, pos)) {
                DROPS.with_borrow_mut(|d| {
                    for part in block_entry.parts.into_values() {
                        d.push((dim.to_owned(), pos, part.material_id));
                    }
                    if old_block.as_deref() == Some("copycats:copycat_byte")
                        && block_entry.byte_mask.count_ones() > 1
                    {
                        for _ in 0..(block_entry.byte_mask.count_ones() - 1) {
                            d.push((dim.to_owned(), pos, "copycats:copycat_byte".to_owned()));
                        }
                    }
                });
            }
        }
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
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let local_hit = [
            click.hit.point[0] - f64::from(click.pos[0]),
            click.hit.point[1] - f64::from(click.pos[1]),
            click.hit.point[2] - f64::from(click.pos[2]),
        ];

        // 1. copycat_box / copycat_catwalk placement, copycat_board face addition, and copycat_byte octant addition.
        if block_id == "copycats:copycat_board"
            && held_id.as_deref() == Some("copycats:copycat_board")
            && let Some(face_prop) = face_name(click.hit.face)
        {
            let facts = host.block_states();
            if state.property(&facts, face_prop).ok().flatten() == Some("false")
                && let Ok(next) = state.with(&facts, face_prop, "true")
                && held::use_one(host, player, click.hand)
            {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next, flags);
                level.play_sound(
                    host,
                    "minecraft:block.iron.place",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.8,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        if block_id == "copycats:copycat_byte"
            && held_id.as_deref() == Some("copycats:copycat_byte")
        {
            let mask = current_byte_mask(host, level, &dim, click.pos);
            if let Some([bx, by, bz]) = resolve_byte_add_octant(mask, local_hit, click.hit.face)
                && held::use_one(host, player, click.hand)
            {
                let new_mask = mask | (1u8 << byte_octant_index(bx, by, bz));
                STORE.with_borrow_mut(|s| s.set_byte_mask(&dim, click.pos, new_mask));
                if let Some(be) = host.block_entity(level, click.pos) {
                    let boxes = byte_shapes_for_mask(new_mask);
                    let _ = be.set_shapes(
                        host,
                        Some(BlockEntityShapes {
                            outline: boxes.clone(),
                            collision: boxes,
                            ..Default::default()
                        }),
                    );
                }
                sync_block_entity(host, level, click.pos, &dim, &block_id);
                level.play_sound(
                    host,
                    "minecraft:block.iron.place",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.8,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }
        if matches!(
            held_id.as_deref(),
            Some("copycats:copycat_box" | "copycats:copycat_catwalk")
        ) {
            let target_pos = [
                click.pos[0] + click.hit.face[0],
                click.pos[1] + click.hit.face[1],
                click.pos[2] + click.hit.face[2],
            ];
            let is_air = level
                .block_state(&*host, target_pos)
                .and_then(|s| s.block().id(&*host).map(str::to_owned))
                .is_some_and(|n| {
                    matches!(
                        n.as_str(),
                        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
                    )
                });
            if is_air && let Some(key) = host.block_key("copycats:copycat_board") {
                let is_box = held_id.as_deref() == Some("copycats:copycat_box");
                let next = {
                    let facts = host.block_states();
                    facts.states_of(key).and_then(|r| {
                        let mut s = r.iter().next()?;
                        let faces: &[(&str, &str)] = if is_box {
                            &[
                                ("up", "true"),
                                ("down", "true"),
                                ("north", "true"),
                                ("south", "true"),
                                ("east", "true"),
                                ("west", "true"),
                            ]
                        } else {
                            &[
                                ("up", "false"),
                                ("down", "true"),
                                ("north", "true"),
                                ("south", "true"),
                                ("east", "true"),
                                ("west", "true"),
                            ]
                        };
                        for &(p, v) in faces {
                            if let Ok(updated) = s.with(&facts, p, v) {
                                s = updated;
                            }
                        }
                        Some(s)
                    })
                };
                if let Some(next) = next {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    if !held::use_one(host, player, click.hand) {
                        return Flow::Continue;
                    }
                    let _ = level.set_block(host, target_pos, next, flags);
                    level.play_sound(
                        host,
                        "minecraft:block.iron.place",
                        center(target_pos),
                        SoundSource::Blocks,
                        0.8,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        if !is_copycat_block(&block_id) {
            return Flow::Continue;
        }

        let bytes_mask = if block_id == "copycats:copycat_byte" {
            current_byte_mask(host, level, &dim, click.pos)
        } else {
            0
        };
        let target_part = {
            let facts = host.block_states();
            resolve_target_part(&facts, &block_id, state, bytes_mask, local_hit, click.hit.face)
        };
        if target_part != DEFAULT_PART {
            STORE.with_borrow_mut(|s| s.migrate_legacy_default(&dim, click.pos, target_part));
        }

        // 2. Wrench extracts only the targeted part's material, toggles CT when sneaking, or rotates when empty.
        if click.stack.is_some_and(|s| is_wrench(&*host, s)) {
            let is_kinetic = is_kinetic_copycat(&block_id);
            if sneaking {
                if !is_kinetic
                    && let Some(ct) =
                        STORE.with_borrow_mut(|s| s.toggle_ct_part(&dim, click.pos, target_part))
                {
                    let key = if ct {
                        "copycats.sunrise.ct.enabled"
                    } else {
                        "copycats.sunrise.ct.disabled"
                    };
                    let _ = player.action_bar(host, Text::translate(key, vec![]));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
                return Flow::Continue;
            } else if let Some(entry) =
                STORE.with_borrow_mut(|s| s.remove_part(&dim, click.pos, target_part))
            {
                sync_block_entity(host, level, click.pos, &dim, &block_id);
                if player.is_creative(&*host) != Some(true)
                    && let Some(stack) = make_stack(host, &entry.material_id, 1)
                {
                    let _ = player.give_stack(host, stack);
                }
                let _ = level.check_light(host, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.stone.break",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.1,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            let rotated = if is_kinetic {
                let facts = host.block_states();
                state
                    .property(&facts, "axis")
                    .ok()
                    .flatten()
                    .and_then(|axis| rotate_axis_around_face(axis, click.hit.face))
                    .and_then(|next| state.with(&facts, "axis", next).ok())
            } else {
                cycle_block_state(&*host, state)
            };
            if let Some(rotated) = rotated {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, rotated, flags);
                level.play_sound(
                    host,
                    "minecraft:block.lever.click",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    1.2,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }

        // 3. Applying a held block item to the targeted sub-part (or cycling orientation if holding the same material).
        if let Some(ref item_id) = held_id {
            if let Some(existing) =
                STORE.with_borrow(|s| s.get_part(&dim, click.pos, target_part).cloned())
            {
                if existing.material_id == *item_id
                    && let Some(cur_state) = host.block_state_id(&existing.material_state)
                    && let Some(next_state) = cycle_block_state(&*host, cur_state)
                    && let Some(next_str) = host.block_state_string(next_state)
                {
                    STORE.with_borrow_mut(|s| {
                        s.set_part_state(&dim, click.pos, target_part, next_str.clone())
                    });
                    sync_block_entity(host, level, click.pos, &dim, &block_id);
                    let snd = material_place_sound(&*host, &next_str);
                    level.play_sound(
                        host,
                        &snd,
                        center(click.pos),
                        SoundSource::Blocks,
                        0.75,
                        1.1,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if host.block_key(item_id).is_some() {
                let applied = STORE.with_borrow_mut(|s| {
                    s.apply_part(&dim, click.pos, target_part, item_id)
                });
                if applied {
                    if !held::use_one(host, player, click.hand) {
                        STORE.with_borrow_mut(|s| s.remove_part(&dim, click.pos, target_part));
                        return Flow::Continue;
                    }
                    sync_block_entity(host, level, click.pos, &dim, &block_id);
                    let _ = level.check_light(host, click.pos);
                    let snd = material_place_sound(&*host, item_id);
                    level.play_sound(
                        host,
                        &snd,
                        center(click.pos),
                        SoundSource::Blocks,
                        0.75,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            }
        }

        Flow::Continue
    }
}

struct CopycatItemPart;

#[mod_api::sunrise_part]
impl ItemPart for CopycatItemPart {
    /// `CopycatBlock.setPlacedBy`: placing a copycat with a valid block in the offhand
    /// automatically applies that block as its material to the newly placed part.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(block_id) = event.stack.item().id(&*host).map(str::to_owned) else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        if block_id == "copycats:copycat_byte" {
            STORE.with_borrow_mut(|s| s.set_byte_mask(&dim, event.pos, 1));
            if let Some(be) = host.block_entity(event.level, event.pos) {
                let boxes = byte_shapes_for_mask(1);
                let _ = be.set_shapes(
                    host,
                    Some(BlockEntityShapes {
                        outline: boxes.clone(),
                        collision: boxes,
                        ..Default::default()
                    }),
                );
            }
        }
        let Some(player) = event.placer else {
            return;
        };
        let Some(living) = host.living(player.entity()) else {
            return;
        };
        let Some(offhand_id) = living
            .with_hand_item(&*host, Hand::Off, |s| s.item().id(&*host).map(str::to_owned))
            .flatten()
        else {
            return;
        };
        if host.block_key(&offhand_id).is_none() || !is_valid_material(&offhand_id) {
            return;
        }
        let local_click = [
            event.click[0] - f64::from(event.pos[0]),
            event.click[1] - f64::from(event.pos[1]),
            event.click[2] - f64::from(event.pos[2]),
        ];
        let target_part = if block_id == "copycats:copycat_slab" {
            let slab_type = {
                let facts = host.block_states();
                event
                    .state
                    .property(&facts, "type")
                    .ok()
                    .flatten()
                    .unwrap_or("bottom")
                    .to_owned()
            };
            if slab_type == "double" {
                STORE.with_borrow(|s| {
                    let has_bottom = s.get_part(&dim, event.pos, "bottom").is_some();
                    let has_top = s.get_part(&dim, event.pos, "top").is_some();
                    if has_bottom && !has_top {
                        "top"
                    } else if has_top && !has_bottom {
                        "bottom"
                    } else {
                        resolve_slab_part("double", local_click, block_face_normal(event.face))
                    }
                })
            } else {
                resolve_slab_part(&slab_type, local_click, block_face_normal(event.face))
            }
        } else {
            let facts = host.block_states();
            resolve_target_part(
                &facts,
                &block_id,
                event.state,
                1,
                local_click,
                block_face_normal(event.face),
            )
        };
        if !STORE.with_borrow_mut(|s| s.apply_part(&dim, event.pos, target_part, &offhand_id)) {
            return;
        }
        if !held::use_one(host, player, Hand::Off) {
            STORE.with_borrow_mut(|s| s.remove_part(&dim, event.pos, target_part));
            return;
        }
        sync_block_entity(host, event.level, event.pos, &dim, &block_id);
        let _ = event.level.check_light(host, event.pos);
    }
}

struct CopycatBlockPart;

#[mod_api::sunrise_part]
impl BlockPart for CopycatBlockPart {
    fn light_emission(&self, host: &dyn Host, event: &mut LightEmissionEvent) -> Option<u8> {
        let dim = event.dimension.key().id();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if let Some(level) = host.level(dim)
            && let Some(be) = host.block_entity(level, pos)
            && let Some(data) = be.data(host)
            && (data.get(&MATERIALS_TAG.into()).is_some()
                || data.get(&MATERIAL_TAG.into()).is_some())
        {
            let (parts, legacy, _) = read_nbt_materials(&data);
            let mut max_light = 0u8;
            let iter: Box<dyn Iterator<Item = &str>> = if !parts.is_empty() {
                Box::new(parts.values().map(String::as_str))
            } else {
                Box::new(legacy.as_deref().into_iter())
            };
            for mat_str in iter {
                let light = if let Some(mat_state) = host.block_state_id(mat_str)
                    && let Some(l) = host.block_states().light_emission(mat_state)
                {
                    l
                } else {
                    material_light_level(material_id_from_state(mat_str))
                };
                max_light = max_light.max(light);
            }
            return (max_light > 0).then_some(max_light);
        }
        let light = STORE.with_borrow(|s| s.light_at(dim, pos));
        (light > 0).then_some(light)
    }

    fn friction(&self, level: LevelSide<'_>, event: &mut FrictionEvent) {
        let (LevelSide::Server(lv) | LevelSide::Client(lv)) = level;
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(be) = lv.block_entity(pos) else {
            return;
        };
        let Some(data) = lv.block_entity_data(be) else {
            return;
        };
        let (parts, legacy, _) = read_nbt_materials(&data);
        let f = if !parts.is_empty() {
            aggregate_friction(parts.values().map(String::as_str))
        } else {
            aggregate_friction(legacy.as_deref())
        };
        if let Some(friction) = f {
            event.friction = friction;
        }
    }
}

/// Resolve `(part_key, boxes)` pairs for client rendering of a copycat block.
fn resolve_render_parts(
    block_id: &str,
    state: BlockState,
    facts: &dyn BlockMetadata,
    bytes_mask: u8,
) -> Vec<(&'static str, Vec<[f64; 6]>)> {
    match block_id {
        "copycats:copycat_slab" => {
            let slab_type = state.property(facts, "type").ok().flatten().unwrap_or("bottom");
            slab_active_parts(slab_type)
                .iter()
                .filter_map(|&part| Some((part, vec![slab_part_box(part)?])))
                .collect()
        }
        "copycats:copycat_board" => board_enabled_faces(facts, state)
            .into_iter()
            .filter_map(|face| Some((face, vec![board_face_box(face)?])))
            .collect(),
        "copycats:copycat_byte" => {
            let mask = if bytes_mask == 0 { 1 } else { bytes_mask };
            (0..8u8)
                .filter(|&idx| (mask & (1 << idx)) != 0)
                .map(|idx| (byte_octant_key(idx), vec![byte_octant_box(idx)]))
                .collect()
        }
        _ => Vec::new(),
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CopycatBlockPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        // A kinetic copycat's speed keys (Create's) ride in this tag, which the game sends in
        // place of Create's; other copycats have none.
        let nbt = event.entity.nbt();
        let tag = create_kinetics::with_synced_keys(
            nbt,
            engine::extract_update_tag(nbt).unwrap_or_default(),
        );
        (!tag.is_empty()).then_some(tag)
    }

    /// Cuts each populated sub-part's material sprites to its exact bounds (or the block's outline
    /// shape for single-part copycats), applying biome/block tinting.
    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntitySubmitEvent<'_>,
    ) {
        let (materials, legacy, bytes_mask) = read_nbt_materials(event.entity.nbt());
        let facts = host.block_states();
        let multi_parts = resolve_render_parts(event.block, event.state, &facts, bytes_mask);

        struct RenderPart {
            boxes: Vec<[f64; 6]>,
            state: BlockState,
            over: f32,
        }

        let mut render_parts: Vec<RenderPart> = Vec::new();
        if !multi_parts.is_empty() {
            let empty_byte_state = (event.block == "copycats:copycat_byte" && bytes_mask > 1)
                .then(|| {
                    host.block_state_id("copycats:copycat_base")
                        .or_else(|| host.block_state_id("minecraft:iron_block"))
                })
                .flatten();
            for (part_key, boxes) in multi_parts {
                let mat_str = materials
                    .get(part_key)
                    .map(String::as_str)
                    .or_else(|| materials.is_empty().then_some(legacy.as_deref()).flatten());
                if let Some(mat_str) = mat_str
                    && let Some(mat_state) = host.block_state_id(mat_str)
                {
                    render_parts.push(RenderPart {
                        boxes,
                        state: mat_state,
                        over: OVER,
                    });
                } else if event.block == "copycats:copycat_byte"
                    && part_key != "0_0_0"
                    && let Some(base_state) = empty_byte_state
                {
                    render_parts.push(RenderPart {
                        boxes,
                        state: base_state,
                        over: 0.0,
                    });
                }
            }
        } else {
            let mat_str = materials
                .get(DEFAULT_PART)
                .map(String::as_str)
                .or_else(|| materials.values().next().map(String::as_str))
                .or(legacy.as_deref());
            if let Some(mat_str) = mat_str
                && let Some(mat_state) = host.block_state_id(mat_str)
                && let Some(outline) = event.state.outline(&facts)
                && !outline.is_empty()
            {
                render_parts.push(RenderPart {
                    boxes: outline.to_vec(),
                    state: mat_state,
                    over: OVER,
                });
            }
        }

        if render_parts.is_empty() {
            return;
        }

        let mut unique_states: Vec<BlockState> = Vec::new();
        for rp in &render_parts {
            if !unique_states.contains(&rp.state) {
                unique_states.push(rp.state);
            }
        }
        let sprite_sets = host.block_sprites(&unique_states);
        let draw = &mut *event.draw;
        let mut drew_any = false;
        // A copycat shaft or cogwheel turns with Create's (`CopycatShaftRenderer`,
        // `CopycatCogWheelRenderer`): its material, cut to its shape, spins about its axis.
        let turning = KINETIC_COPYCATS.contains(&event.block).then(|| {
            let axis = create_kinetics::state_axis(host, event.state)
                .unwrap_or(create_kinetics::TurnAxis::Y);
            let large = event.block == "copycats:copycat_large_cogwheel";
            let rpm = create_kinetics::client_rpm(host, event.pos);
            (axis, large, rpm, create_kinetics::flash_color(event.pos))
        });

        for rp in &render_parts {
            let Some(pos_idx) = unique_states.iter().position(|&s| s == rp.state) else {
                continue;
            };
            let Some(Some(sprites)) = sprite_sets.get(pos_idx) else {
                continue;
            };
            for b in &rp.boxes {
                if let Some((axis, large, rpm, _)) = turning {
                    create_kinetics::spin(
                        draw, event.pos, axis, large && is_cog_rim(b, axis), rpm,
                    );
                }
                let from = [
                    b[0] as f32 - rp.over,
                    b[1] as f32 - rp.over,
                    b[2] as f32 - rp.over,
                ];
                let to = [
                    b[3] as f32 + rp.over,
                    b[4] as f32 + rp.over,
                    b[5] as f32 + rp.over,
                ];
                for side in Direction::ALL {
                    for face in &sprites.sides[side as usize] {
                        if face.inset != 0.0 {
                            continue;
                        }
                        let Some((corners, uv)) = face.quad_on(side, from, to) else {
                            continue;
                        };
                        let tint = if face.tint_index >= 0 {
                            host.block_tint_color(rp.state, face.tint_index, event.pos)
                                .unwrap_or(0xFF_FFFF)
                        } else {
                            0xFF_FFFF
                        };
                        let tint = match turning {
                            Some((_, _, _, Some(flash))) => multiply_rgb(tint, flash),
                            _ => tint,
                        };
                        draw.quad(&face.texture, corners, uv, tint & 0xFF_FFFF);
                        drew_any = true;
                    }
                }
            }
        }
        if turning.is_some() {
            draw.still();
        }
        match turning {
            _ if !drew_any => {}
            Some((_, _, _, Some(_))) => {} // flashing: drawn again next frame as the tint fades
            _ => draw.keep(),
        }
    }
}

fn is_cog_rim(bounds: &[f64; 6], axis: create_kinetics::TurnAxis) -> bool {
    let along = match axis {
        create_kinetics::TurnAxis::X => 0,
        create_kinetics::TurnAxis::Y => 1,
        create_kinetics::TurnAxis::Z => 2,
    };
    bounds[along + 3] - bounds[along] < 1.0
}

/// The copycats that are Create's kinetic parts.
const KINETIC_COPYCATS: [&str; 3] = [
    "copycats:copycat_shaft",
    "copycats:copycat_cogwheel",
    "copycats:copycat_large_cogwheel",
];

/// `a` times `b`, channel by channel, as `0xRRGGBB` (`b`'s alpha ignored).
fn multiply_rgb(a: u32, b: u32) -> u32 {
    let ch = |v: u32, shift: u32| (v >> shift) & 0xFF;
    [16, 8, 0]
        .into_iter()
        .map(|sh| (ch(a, sh) * ch(b, sh) / 255) << sh)
        .fold(0, |acc, c| acc | c)
}

fn write_state() -> Compound {
    let blocks = STORE.with_borrow(|s| {
        saved::list(s.iter().map(|((dim, pos), block)| {
            let mut c = saved::at(dim, *pos);
            if block.byte_mask != 0 {
                saved::put(&mut c, BYTES_TAG, Tag::Int(i32::from(block.byte_mask)));
            }
            let mut parts = Compound::new();
            for (key, e) in &block.parts {
                let mut pc = Compound::new();
                saved::put(&mut pc, "Material", Tag::String(e.material_id.as_str().into()));
                saved::put(
                    &mut pc,
                    "MaterialState",
                    Tag::String(e.material_state.as_str().into()),
                );
                saved::put(&mut pc, "Connected", Tag::Int(i32::from(e.ct_enabled)));
                parts.insert(key.as_str().into(), Tag::Compound(pc));
            }
            saved::put(&mut c, "Parts", Tag::Compound(parts));
            c
        }))
    });
    Compound::from([("Blocks".into(), blocks)])
}

fn read_state(data: &Compound) {
    STORE.with_borrow_mut(|s| {
        for c in saved::entries(data, "Blocks") {
            let Some((dim, pos)) = saved::place(c) else {
                continue;
            };
            let mask = saved::int(c, BYTES_TAG);
            if mask > 0 {
                s.set_byte_mask(&dim, pos, mask.clamp(0, 255) as u8);
            }
            if let Some(Tag::Compound(parts)) = c.get(&"Parts".into()) {
                for (part_key, tag) in parts.iter() {
                    if let Tag::Compound(pc) = tag
                        && let Some(material) = saved::text(pc, "Material")
                    {
                        let key = part_key.to_string_lossy();
                        let state =
                            saved::text(pc, "MaterialState").unwrap_or_else(|| material.clone());
                        if s.apply_part_with_state(&dim, pos, &key, &material, &state)
                            && saved::int(pc, "Connected") == 0
                        {
                            s.toggle_ct_part(&dim, pos, &key);
                        }
                    }
                }
            } else if let Some(material) = saved::text(c, "Material") {
                let state = saved::text(c, "MaterialState").unwrap_or_else(|| material.clone());
                if s.apply_with_state(&dim, pos, &material, &state)
                    && saved::int(c, "Connected") == 0
                {
                    s.toggle_ct(&dim, pos);
                }
            }
        }
    });
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

fn make_stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    let ident = Identifier::parse(id).ok()?;
    let key = host.item_key(&ident)?;
    ItemStack::new(key, count)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The copycat fluid pipe acts as Create's (`acts_as`), so its state carries every
    /// property Create's fluid pipe writes; a missing one makes the block act as nothing.
    #[test]
    fn the_copycat_fluid_pipe_has_create_fluid_pipe_properties() {
        let text = std::fs::read_to_string("data/copycats/sunrise/block/copycat_fluid_pipe.json")
            .expect("the fluid pipe's block data");
        for property in [
            "down", "east", "north", "south", "up", "waterlogged", "west",
        ] {
            assert!(
                text.contains(&format!("\"{property}\"")),
                "the copycat fluid pipe has no `{property}` property"
            );
        }
    }

    #[test]
    fn kinetic_copycats_have_create_shaft_and_cog_properties() {
        for id in KINETIC_COPYCATS {
            let name = id.strip_prefix("copycats:").unwrap();
            let text = std::fs::read_to_string(format!("data/copycats/sunrise/block/{name}.json"))
                .expect("kinetic block data");
            for property in ["axis", "waterlogged"] {
                assert!(text.contains(&format!("\"{property}\"")), "{id}: {property}");
            }
        }
    }

    #[test]
    fn large_cog_rim_uses_a_different_phase_from_its_shaft_on_each_axis() {
        use create_kinetics::TurnAxis;
        for (along, axis) in [TurnAxis::X, TurnAxis::Y, TurnAxis::Z].into_iter().enumerate() {
            let mut shaft = [0.375; 6];
            shaft[3..].fill(0.625);
            shaft[along] = 0.0;
            shaft[along + 3] = 1.0;
            let mut rim = [-0.125; 6];
            rim[3..].fill(1.125);
            rim[along] = 0.375;
            rim[along + 3] = 0.625;
            assert!(!is_cog_rim(&shaft, axis));
            assert!(is_cog_rim(&rim, axis));
        }
    }

    #[test]
    fn saved_state_round_trips_multipart_and_reads_legacy() {
        STORE.with_borrow_mut(CopycatStore::clear);
        let dim = "minecraft:overworld";
        STORE.with_borrow_mut(|s| {
            s.apply_part_with_state(
                dim,
                [1, 64, 2],
                "bottom",
                "minecraft:oak_log",
                "minecraft:oak_log[axis=x]",
            );
            s.apply_part(dim, [1, 64, 2], "top", "minecraft:glowstone");
            s.toggle_ct_part(dim, [1, 64, 2], "top");
            s.set_byte_mask(dim, [5, 64, 5], 0b11);
            s.apply_part(dim, [5, 64, 5], "0_0_0", "minecraft:stone");
            s.apply_part(dim, [5, 64, 5], "0_0_1", "minecraft:blue_ice");
        });

        let saved = write_state();
        STORE.with_borrow_mut(CopycatStore::clear);
        read_state(&saved);

        STORE.with_borrow(|s| {
            let bottom = s.get_part(dim, [1, 64, 2], "bottom").unwrap();
            assert_eq!(bottom.material_state, "minecraft:oak_log[axis=x]");
            assert!(bottom.ct_enabled);
            let top = s.get_part(dim, [1, 64, 2], "top").unwrap();
            assert_eq!(top.material_id, "minecraft:glowstone");
            assert!(!top.ct_enabled);
            assert_eq!(s.byte_mask(dim, [5, 64, 5]), Some(0b11));
            assert_eq!(
                s.get_part(dim, [5, 64, 5], "0_0_1").unwrap().material_id,
                "minecraft:blue_ice"
            );
        });

        // Legacy single-material world save without "Parts" still loads cleanly.
        STORE.with_borrow_mut(CopycatStore::clear);
        let mut legacy_entry = saved::at(dim, [9, 70, -3]);
        saved::put(&mut legacy_entry, "Material", Tag::String("minecraft:sea_lantern".into()));
        saved::put(&mut legacy_entry, "MaterialState", Tag::String("minecraft:sea_lantern".into()));
        saved::put(&mut legacy_entry, "Connected", Tag::Int(0));
        let legacy_root = Compound::from([("Blocks".into(), saved::list([legacy_entry].into_iter()))]);
        read_state(&legacy_root);

        STORE.with_borrow(|s| {
            let entry = s.get_part(dim, [9, 70, -3], DEFAULT_PART).unwrap();
            assert_eq!(entry.material_id, "minecraft:sea_lantern");
            assert!(!entry.ct_enabled);
        });
    }

    #[test]
    fn schematic_cost_includes_base_and_applied_materials() {
        assert_eq!(
            schematic_cost("copycats:copycat_step", &[], None),
            Some(vec![("copycats:copycat_step".to_owned(), 1)])
        );
        assert_eq!(
            schematic_cost("copycats:copycat_sliding_door", &[("half", "upper")], None),
            None
        );

        let mut parts = Compound::new();
        parts.insert("bottom".into(), Tag::String("minecraft:oak_planks".into()));
        parts.insert("top".into(), Tag::String("minecraft:oak_log[axis=x]".into()));
        let slab_nbt = Compound::from([(MATERIALS_TAG.into(), Tag::Compound(parts))]);
        assert_eq!(
            schematic_cost(
                "copycats:copycat_slab",
                &[("type", "double")],
                Some(&slab_nbt)
            ),
            Some(vec![
                ("copycats:copycat_slab".to_owned(), 2),
                ("minecraft:oak_log".to_owned(), 1),
                ("minecraft:oak_planks".to_owned(), 1),
            ])
        );

        let legacy_nbt =
            Compound::from([(MATERIAL_TAG.into(), Tag::String("minecraft:stone".into()))]);
        assert_eq!(
            schematic_cost("copycats:copycat_panel", &[], Some(&legacy_nbt)),
            Some(vec![
                ("copycats:copycat_panel".to_owned(), 1),
                ("minecraft:stone".to_owned(), 1),
            ])
        );

        let byte_nbt = Compound::from([(BYTES_TAG.into(), Tag::Int(0b1011))]);
        assert_eq!(
            schematic_cost("copycats:copycat_byte", &[], Some(&byte_nbt)),
            Some(vec![("copycats:copycat_byte".to_owned(), 3)])
        );
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("copycats", Box::new(super::CopycatsPlus))]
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
