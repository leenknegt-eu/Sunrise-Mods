//! Create: Copycats+ native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Material application, offhand auto-apply on placement, material orientation cycling,
//!   wrench extraction, connected-texture toggling, break-block material refunds, dynamic light,
//!   material place sounds, and ice/slime friction across all 43 placeable Copycats+ block shapes.
//! - Real visual material rendering on the client via `BlockEntityPart::block_entity_submit`,
//!   cutting the applied block's sprites to each copycat's exact outline boxes with biome tinting.

mod create_kinetics;
mod engine;
mod held;
mod jar_recipes;
mod placement;
mod saved;

use engine::{
    COPYCAT_BLOCKS, CopycatStore, is_copycat_block, material_friction, material_id_from_state,
    material_light_level, next_cycle_value,
};
use mod_api::{
    self, BlockChangedEvent, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent,
    BlockPart, BlockState, BlockUpdateFlags, ClientHost, Compound, Direction, Flow, FrictionEvent,
    Hand, Hooks, Host, HostBlockStates, HostSide, Identifier, InteractionResult, ItemPart,
    ItemStack, LevelHost, LevelRef, LevelSide, LightEmissionEvent, OnBlockPlacedByEvent, Registrar,
    RegistrationContext, RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag,
    Text,
};
use std::cell::RefCell;

const MATERIAL_TAG: &str = "Material";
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

/// Sync a copycat's material string to its block entity so clients immediately draw it.
fn sync_block_entity(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], material: &str) {
    if let Some(be) = host.block_entity(level, pos) {
        let data = Compound::from([(MATERIAL_TAG.into(), Tag::String(material.into()))]);
        let _ = be.merge_data(host, data);
    }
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
            let key = r.block_key(block_id);
            r.block_part(key, CopycatBlockPart);
            let ik = r.item_key(block_id);
            r.item_part(ik, CopycatItemPart);
        }
        let be_type = r
            .block_entity_type("copycat")
            .blocks(&COPYCAT_BLOCKS)
            .build();
        let _ = r.block_entity_part(&be_type, CopycatBlockPart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, Cog, KineticPart, register_part};
            let _ = register_part(r, "copycats:copycat_shaft", &be_type, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis))
            });
            let _ = register_part(r, "copycats:copycat_cogwheel", &be_type, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis).with_cog(Cog::Small))
            });
            let _ = register_part(r, "copycats:copycat_large_cogwheel", &be_type, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis).with_cog(Cog::Large))
            });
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
        let old_is_cc = level.state_block(event.old).is_some_and(is_copycat_block);
        let new_is_cc = level.state_block(event.new).is_some_and(is_copycat_block);
        if old_is_cc && !new_is_cc {
            let dim = event.dimension.key().id();
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            if let Some(entry) = STORE.with_borrow_mut(|s| s.remove(dim, pos)) {
                DROPS.with_borrow_mut(|d| d.push((dim.to_owned(), pos, entry.material_id)));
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

        // 1. copycat_box / copycat_catwalk multi-board placement, and adding faces to copycat_board.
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
            if is_air
                && let Some(key) = host.block_key("copycats:copycat_board")
            {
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

        // 2. Wrench extracts material, toggles CT when sneaking, or rotates axis/facing when empty.
        if held_id.as_deref() == Some("create:wrench") {
            if sneaking {
                if let Some(ct) = STORE.with_borrow_mut(|s| s.toggle_ct(&dim, click.pos)) {
                    let key = if ct {
                        "copycats.sunrise.ct.enabled"
                    } else {
                        "copycats.sunrise.ct.disabled"
                    };
                    let _ = player.action_bar(host, Text::translate(key, vec![]));
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else if let Some(entry) = STORE.with_borrow_mut(|s| s.remove(&dim, click.pos)) {
                sync_block_entity(host, level, click.pos, "");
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
            if let Some(rotated) = cycle_block_state(&*host, state) {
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

        // 3. Applying a held block item (or cycling orientation if holding the same material).
        if let Some(ref item_id) = held_id {
            if let Some(existing) = STORE.with_borrow(|s| s.get(&dim, click.pos).cloned()) {
                if existing.material_id == *item_id
                    && let Some(cur_state) = host.block_state_id(&existing.material_state)
                    && let Some(next_state) = cycle_block_state(&*host, cur_state)
                    && let Some(next_str) = host.block_state_string(next_state)
                {
                    STORE.with_borrow_mut(|s| s.set_state(&dim, click.pos, next_str.clone()));
                    sync_block_entity(host, level, click.pos, &next_str);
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
                let applied = STORE.with_borrow_mut(|s| s.apply(&dim, click.pos, item_id));
                if applied {
                    if !held::use_one(host, player, click.hand) {
                        STORE.with_borrow_mut(|s| s.remove(&dim, click.pos));
                        return Flow::Continue;
                    }
                    sync_block_entity(host, level, click.pos, item_id);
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
    /// automatically applies that block as its material.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let Some(player) = event.placer else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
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
        if host.block_key(&offhand_id).is_none() {
            return;
        }
        if !STORE.with_borrow_mut(|s| s.apply(&dim, event.pos, &offhand_id)) {
            return;
        }
        if !held::use_one(host, player, Hand::Off) {
            STORE.with_borrow_mut(|s| s.remove(&dim, event.pos));
            return;
        }
        sync_block_entity(host, event.level, event.pos, &offhand_id);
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
            && let Some(Tag::String(s)) = data.get(&MATERIAL_TAG.into())
        {
            let mat_str = s.to_string_lossy();
            if mat_str.is_empty() {
                return None;
            }
            if let Some(mat_state) = host.block_state_id(&mat_str)
                && let Some(light) = host.block_states().light_emission(mat_state)
            {
                return (light > 0).then_some(light);
            }
            let light = material_light_level(material_id_from_state(&mat_str));
            return (light > 0).then_some(light);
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
        if let Some(Tag::String(s)) = data.get(&MATERIAL_TAG.into()) {
            let mat_str = s.to_string_lossy();
            if let Some(f) = material_friction(material_id_from_state(&mat_str)) {
                event.friction = f;
            }
        }
    }
}

fn face_name(normal: [i32; 3]) -> Option<&'static str> {
    match normal {
        [0, 1, 0] => Some("up"),
        [0, -1, 0] => Some("down"),
        [0, 0, -1] => Some("north"),
        [0, 0, 1] => Some("south"),
        [-1, 0, 0] => Some("west"),
        [1, 0, 0] => Some("east"),
        _ => None,
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CopycatBlockPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let material = event.entity.nbt().get(&MATERIAL_TAG.into())?.clone();
        Some(Compound::from([(MATERIAL_TAG.into(), material)]))
    }

    /// Cuts the applied material's block sprites to every box of this copycat block's outline
    /// shape, applying biome/block tinting (mirrors Create's `CopycatModel`).
    fn block_entity_submit(
        &self,
        host: &dyn ClientHost,
        event: &mut BlockEntitySubmitEvent<'_>,
    ) {
        let text = match event.entity.nbt().get(&MATERIAL_TAG.into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => return,
        };
        if text.is_empty() {
            return;
        }
        let Some(material) = host.block_state_id(&text) else {
            return;
        };
        let Some(Some(sprites)) = host.block_sprites(&[material]).pop() else {
            return;
        };
        let outline: Vec<[f64; 6]> = event
            .state
            .outline(&host.block_states())
            .map(<[_]>::to_vec)
            .unwrap_or_default();
        if outline.is_empty() {
            return;
        }
        let draw = &mut *event.draw;
        for b in &outline {
            let from = [b[0] as f32 - OVER, b[1] as f32 - OVER, b[2] as f32 - OVER];
            let to = [b[3] as f32 + OVER, b[4] as f32 + OVER, b[5] as f32 + OVER];
            for side in Direction::ALL {
                for face in &sprites.sides[side as usize] {
                    if face.inset != 0.0 {
                        continue;
                    }
                    let Some((corners, uv)) = face.quad_on(side, from, to) else {
                        continue;
                    };
                    let tint = if face.tint_index >= 0 {
                        host.block_tint_color(material, face.tint_index, event.pos)
                            .unwrap_or(0xFF_FFFF)
                    } else {
                        0xFF_FFFF
                    };
                    draw.quad(&face.texture, corners, uv, tint & 0xFF_FFFF);
                }
            }
        }
        draw.keep();
    }
}

fn write_state() -> Compound {
    let blocks = STORE.with_borrow(|s| {
        saved::list(s.iter().map(|((dim, pos), e)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Material", Tag::String(e.material_id.as_str().into()));
            saved::put(
                &mut c,
                "MaterialState",
                Tag::String(e.material_state.as_str().into()),
            );
            saved::put(&mut c, "Connected", Tag::Int(i32::from(e.ct_enabled)));
            c
        }))
    });
    Compound::from([("Blocks".into(), blocks)])
}

fn read_state(data: &Compound) {
    STORE.with_borrow_mut(|s| {
        for c in saved::entries(data, "Blocks") {
            if let (Some((dim, pos)), Some(material)) =
                (saved::place(c), saved::text(c, "Material"))
            {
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
