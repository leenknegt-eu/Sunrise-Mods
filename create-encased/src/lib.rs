//! Create Encased native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod held;
mod kinetics;
mod placement;

use engine::{
    ChainDriveState, EncasedCogWrenchAction, configurable_gearbox_face_prop, cycle_axis,
    is_fluid_bucket,
    encased_cog_wrench_action, encasing_target, horizontal_facing, read_first_tank,
    recaser_next_block, rotate_horizontal, vertical_gearbox_axis, vertical_gearbox_target,
    write_first_tank,
};
use mod_api::{
    self, BlockChangedEvent, BlockMetadata, BlockState, BlockUpdateFlags, Compound, Direction,
    Flow, Hand, Hooks, HostBlockStates, HostSide, InteractionResult, ItemPart, LevelHost,
    LevelTickPostEvent, RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag,
    Text, UseOnEvent,
};
use std::cell::RefCell;

thread_local! {
    static PENDING_CHAIN_SHAPES: RefCell<Vec<(String, [i32; 3])>> = const { RefCell::new(Vec::new()) };
}

const VERTICAL_GEARBOX_ITEMS: [&str; 9] = [
    "createcasing:vertical_brass_gearbox",
    "createcasing:vertical_copper_gearbox",
    "createcasing:vertical_creative_gearbox",
    "createcasing:vertical_industrial_iron_gearbox",
    "createcasing:vertical_railway_gearbox",
    "createcasing:vertical_refined_radiance_gearbox",
    "createcasing:vertical_shadow_steel_gearbox",
    "createcasing:vertical_weathered_iron_gearbox",
    "createcasing:vertical_zinc_gearbox",
];

const TANK_CAPACITY_MB: u32 = 8_000;

struct VerticalGearboxItem;

#[mod_api::sunrise_part]
impl ItemPart for VerticalGearboxItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        if player.may_build(&*host) != Some(true) {
            return None;
        }
        let level = player.level(&*host)?;
        let item_id = event.stack.item().id(&*host).map(str::to_owned)?;
        let block_id = vertical_gearbox_target(&item_id)?;
        let block_key = host.block_key(&block_id)?;

        let at = {
            let facts = host.block_states();
            let replaceable = |p: [i32; 3]| {
                level
                    .block_state(&*host, p)
                    .is_some_and(|s| facts.replaceable(s) == Some(true))
            };
            if replaceable(event.pos) {
                event.pos
            } else {
                let candidate = [
                    event.pos[0] + event.face[0],
                    event.pos[1] + event.face[1],
                    event.pos[2] + event.face[2],
                ];
                if !replaceable(candidate) {
                    return None;
                }
                candidate
            }
        };

        let yaw = player.entity().rotation(&*host).map_or(0.0, |r| r[0]);
        let facing = horizontal_facing(yaw);
        let mut shafts = Vec::new();
        for (dir, offset) in [
            (Direction::South, [0, 0, 1]),
            (Direction::West, [-1, 0, 0]),
            (Direction::North, [0, 0, -1]),
            (Direction::East, [1, 0, 0]),
        ] {
            let nb = [at[0] + offset[0], at[1] + offset[1], at[2] + offset[2]];
            if create_kinetics::face_speed(&*host, level, nb, create_kinetics::opposite(dir))
                .is_some()
            {
                shafts.push(dir);
            }
        }
        let axis = vertical_gearbox_axis(&shafts, facing);

        let state = {
            let facts = host.block_states();
            let def = facts.default_state(block_key).ok()?;
            def.with(&facts, "axis", axis).ok()?
        };
        if !matches!(level.is_unobstructed(&*host, at, state), Ok(true)) {
            return None;
        }
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let before = level.block_state(&*host, at);
        if level.set_block(host, at, state, flags) != Ok(true) {
            return None;
        }
        if !held::use_one(host, player, event.hand) {
            if let Some(before) = before {
                let _ = level.set_block(host, at, before, flags);
            }
            return None;
        }
        level.play_sound(
            host,
            "minecraft:block.stone.place",
            center(at),
            SoundSource::Blocks,
            1.0,
            0.8,
            None,
        );
        Some(InteractionResult::Success)
    }
}

struct RecaserItem;

#[mod_api::sunrise_part]
impl ItemPart for RecaserItem {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        if player.may_build(&*host) != Some(true) {
            return None;
        }
        let level = player.level(&*host)?;
        let cur_state = level.block_state(&*host, event.pos)?;
        let cur_id = cur_state.block().id(&*host).map(str::to_owned)?;
        let next_id = recaser_next_block(&cur_id, |id| host.block_key(id).is_some())?;
        let next_key = host.block_key(&next_id)?;
        let next_state = copy_shared_properties(&*host, cur_state, next_key)?;

        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if level.set_block(host, event.pos, next_state, flags) != Ok(true) {
            return None;
        }
        let _ = create_kinetics::refresh(host, level, event.pos);
        level.play_sound(
            host,
            "minecraft:block.wood.place",
            center(event.pos),
            SoundSource::Blocks,
            0.8,
            1.1,
            None,
        );
        Some(InteractionResult::Success)
    }
}

#[derive(Default)]
struct CreateEncased;

#[mod_api::sunrise_mod]
impl Hooks for CreateEncased {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        kinetics::register(r);
        for item in VERTICAL_GEARBOX_ITEMS {
            let key = r.item_key(item);
            r.item_part(key, VerticalGearboxItem);
        }
        let recaser = r.item_key("createcasing:recaser");
        r.item_part(recaser, RecaserItem);
    }

    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, kinetics::partial_models());
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, kinetics::partial_models());
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        PENDING_CHAIN_SHAPES.with_borrow_mut(Vec::clear);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let old_id = level.state_block(event.old).map(str::to_owned);
        let new_id = level.state_block(event.new).map(str::to_owned);
        let was_chain = old_id.as_deref().is_some_and(is_any_chain_drive_block);
        let is_chain = new_id.as_deref().is_some_and(is_any_chain_drive_block);
        if !was_chain && !is_chain {
            return;
        }
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        PENDING_CHAIN_SHAPES.with_borrow_mut(|q| {
            // Create shapes its own drives; only this port's are reshaped here.
            if new_id.as_deref().is_some_and(is_chain_drive_block) {
                q.push((dim.clone(), pos));
            }
            for (_, offset) in DIRS {
                q.push((
                    dim.clone(),
                    [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]],
                ));
            }
        });
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(dim) = event.level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };
        let Some(level) = host.level(&dim) else {
            return;
        };
        let positions: Vec<[i32; 3]> = PENDING_CHAIN_SHAPES.with_borrow_mut(|q| {
            q.extract_if(.., |(d, _)| *d == dim)
                .map(|(_, p)| p)
                .collect()
        });
        for p in positions {
            let Some(st) = level.block_state(&*host, p) else {
                continue;
            };
            let Some(bid) = st.block().id(&*host) else {
                continue;
            };
            if !is_chain_drive_block(bid) {
                continue;
            }
            let Some(cur_drive) = read_chain_drive(&*host, st) else {
                continue;
            };
            let next_drive = cur_drive.shaped(|d| {
                let o = dir_offset(d);
                let np = [p[0] + o[0], p[1] + o[1], p[2] + o[2]];
                let nst = level.block_state(&*host, np)?;
                let nbid = nst.block().id(&*host)?;
                is_any_chain_drive_block(nbid)
                    .then(|| read_chain_drive(&*host, nst))
                    .flatten()
            });
            if next_drive != cur_drive {
                let updated = {
                    let facts = host.block_states();
                    st.with(&facts, "part", next_drive.part)
                        .and_then(|s| {
                            s.with(
                                &facts,
                                "axis_along_first",
                                if next_drive.along_first { "true" } else { "false" },
                            )
                        })
                        .ok()
                };
                if let Some(u) = updated {
                    let _ = level.set_block(host, p, u, BlockUpdateFlags::CLIENTS);
                    let _ = create_kinetics::refresh(host, level, p);
                }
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

        // 1. In-world encasing when clicking a shaft, cogwheel, or fluid pipe with a casing item.
        if let Some(ref item_id) = held_id
            && let Some(encased_id) =
                encasing_target(&block_id, item_id, |id| host.block_key(id).is_some())
            && player.may_build(&*host) == Some(true)
            && let Some(target_key) = host.block_key(&encased_id)
            && let Some(next_state) = copy_shared_properties(&*host, state, target_key)
        {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            if level.set_block(host, click.pos, next_state, flags) == Ok(true) {
                // The casing is used up (nothing in creative); without it the player could
                // encase for free and the encased block would drop its inner block.
                if !held::use_one(host, player, click.hand) {
                    let _ = level.set_block(host, click.pos, state, flags);
                    return Flow::Continue;
                }
                let _ = create_kinetics::refresh(host, level, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.wood.place",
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

        if !block_id.starts_with("createcasing:") {
            return Flow::Continue;
        }

        // 2. Valve handles: click to spin at 16 RPM for 40 ticks.
        if block_id.ends_with("_valve_handle") {
            if sneaking && held_id.as_deref() == Some("create:wrench") {
                return Flow::Continue;
            }
            if player.may_build(&*host) != Some(true) {
                return Flow::Continue;
            }
            if let Some(be) = host.block_entity(level, click.pos) {
                let spin_dir = if sneaking { -1 } else { 1 };
                let _ = be.merge_data(
                    host,
                    Compound::from([
                        ("SpinTicks".into(), Tag::Int(40)),
                        ("SpinDir".into(), Tag::Int(spin_dir)),
                    ]),
                );
                let _ = create_kinetics::refresh(host, level, click.pos);
                level.play_sound(
                    host,
                    "minecraft:block.wooden_button.click_on",
                    center(click.pos),
                    SoundSource::Blocks,
                    0.7,
                    if sneaking { 0.85 } else { 1.1 },
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 3. Encased fluid tanks (`FLUIDS`): bucket fill/drain and bare-hand inspection.
        if kinetics::FLUID_TANKS.contains(&block_id.as_str())
            && held_id.as_deref() != Some("create:wrench")
            && let Some(be) = host.block_entity(level, click.pos)
        {
            let data = be.data(&*host).unwrap_or_default();
            let (cur_f, cur_amt) = read_first_tank(&data);
            if let Some(ref item_id) = held_id {
                if is_fluid_bucket(item_id) {
                    let fid = item_id.trim_end_matches("_bucket");
                    if (cur_f.is_none() || cur_f.as_deref() == Some(fid))
                        && cur_amt + 1_000 <= TANK_CAPACITY_MB
                        && held::empty_one(host, player, click.hand, item_id)
                    {
                        let next_amt = cur_amt + 1_000;
                        let _ = be.merge_data(host, write_first_tank(Some(fid), next_amt));
                        level.play_sound(
                            host,
                            "minecraft:item.bucket.empty",
                            center(click.pos),
                            SoundSource::Blocks,
                            0.7,
                            1.0,
                            None,
                        );
                        *event.cancellation_result = InteractionResult::Success;
                        return Flow::Cancel;
                    }
                } else if item_id == "minecraft:bucket"
                    && let Some(ref fid) = cur_f
                    && cur_amt >= 1_000
                    && let Some(b_stack) = held::stack(&*host, &format!("{fid}_bucket"), 1)
                    && held::use_one(host, player, click.hand)
                {
                    let _ = player.give_stack(host, b_stack);
                    let rem = cur_amt - 1_000;
                    let _ = be.merge_data(
                        host,
                        write_first_tank((rem > 0).then_some(fid.as_str()), rem),
                    );
                    level.play_sound(
                        host,
                        "minecraft:item.bucket.fill",
                        center(click.pos),
                        SoundSource::Blocks,
                        0.7,
                        1.0,
                        None,
                    );
                    *event.cancellation_result = InteractionResult::Success;
                    return Flow::Cancel;
                }
            } else {
                let msg = match cur_f.as_deref() {
                    Some(fluid) => Text::translate(
                        "createcasing.sunrise.fluid_tank",
                        vec![
                            Text::literal(fluid.to_owned()),
                            Text::literal(cur_amt.to_string()),
                            Text::literal(TANK_CAPACITY_MB.to_string()),
                        ],
                    ),
                    None => Text::translate(
                        "createcasing.sunrise.fluid_tank_empty",
                        vec![Text::literal(TANK_CAPACITY_MB.to_string())],
                    ),
                };
                let _ = player.action_bar(host, msg);
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 4. Wrench interactions on Create Encased blocks. Those acting as Create's take Create's
        // wrench rules.
        if held_id.as_deref() != Some("create:wrench")
            || sneaking
            || kinetics::acts_as_create(&block_id)
        {
            return Flow::Continue;
        }

        let next_state = {
            let facts = host.block_states();
            if block_id.ends_with("_configurable_gearbox") {
                let prop = configurable_gearbox_face_prop(face_direction(click.hit.face));
                let cur = state.property(&facts, prop).ok().flatten() == Some("true");
                let next_val = if cur { "false" } else { "true" };
                state.with(&facts, prop, next_val).ok()
            } else if is_encased_cog_block(&block_id) {
                let axis = state.property(&facts, "axis").ok().flatten().unwrap_or("y");
                match encased_cog_wrench_action(axis, face_direction(click.hit.face)) {
                    EncasedCogWrenchAction::ToggleTopShaft => {
                        let cur = state.property(&facts, "top_shaft").ok().flatten() == Some("true");
                        state
                            .with(&facts, "top_shaft", if cur { "false" } else { "true" })
                            .ok()
                    }
                    EncasedCogWrenchAction::ToggleBottomShaft => {
                        let cur =
                            state.property(&facts, "bottom_shaft").ok().flatten() == Some("true");
                        state
                            .with(&facts, "bottom_shaft", if cur { "false" } else { "true" })
                            .ok()
                    }
                    EncasedCogWrenchAction::CycleAxis => {
                        state.with(&facts, "axis", cycle_axis(axis)).ok()
                    }
                }
            } else if let Ok(Some(axis)) = state.property(&facts, "axis") {
                if matches!(axis, "x" | "y" | "z") {
                    state.with(&facts, "axis", cycle_axis(axis)).ok()
                } else {
                    None
                }
            } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                if matches!(facing, "north" | "south" | "east" | "west") {
                    state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                } else {
                    None
                }
            } else {
                None
            }
        };

        if let Some(next_state) = next_state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next_state, flags);
            let _ = create_kinetics::refresh(host, level, click.pos);
            level.play_sound(
                host,
                "minecraft:block.wood.place",
                center(click.pos),
                SoundSource::Blocks,
                0.7,
                1.15,
                None,
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }
        Flow::Continue
    }
}

const DIRS: [(Direction, [i32; 3]); 6] = [
    (Direction::Down, [0, -1, 0]),
    (Direction::Up, [0, 1, 0]),
    (Direction::North, [0, 0, -1]),
    (Direction::South, [0, 0, 1]),
    (Direction::West, [-1, 0, 0]),
    (Direction::East, [1, 0, 0]),
];

fn dir_offset(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

fn is_chain_drive_block(id: &str) -> bool {
    id.starts_with("createcasing:")
        && (id.ends_with("_encased_chain_drive") || id.ends_with("_adjustable_chain_gearshift"))
}

/// Create's own chain drives, which shape their chains from this port's parts too.
fn is_create_chain_drive_block(id: &str) -> bool {
    matches!(
        id,
        "create:encased_chain_drive" | "create:adjustable_chain_gearshift"
    )
}

fn is_any_chain_drive_block(id: &str) -> bool {
    is_chain_drive_block(id) || is_create_chain_drive_block(id)
}

fn is_encased_cog_block(id: &str) -> bool {
    id.starts_with("createcasing:")
        && id.contains("_encased_")
        && (id.ends_with("_cogwheel") || id.ends_with("_large_cogwheel"))
}

fn read_chain_drive(host: &dyn ServerHost, state: BlockState) -> Option<ChainDriveState> {
    let facts = host.block_states();
    let axis = state.property(&facts, "axis").ok().flatten()?;
    let part = state.property(&facts, "part").ok().flatten()?;
    let along_first = state.property(&facts, "axis_along_first").ok().flatten() == Some("true");
    ChainDriveState::parse(axis, part, along_first)
}

fn copy_shared_properties(
    host: &dyn ServerHost,
    source: BlockState,
    target_key: mod_api::BlockKey,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut dst = facts.default_state(target_key).ok()?;
    for prop in [
        "axis",
        "facing",
        "face",
        "powered",
        "active",
        "top_shaft",
        "bottom_shaft",
        "north",
        "south",
        "east",
        "west",
        "up",
        "down",
        "axis_along_first",
        "part",
        "flipped",
        "enabled",
        "alt",
        "waterlogged",
    ] {
        if let Ok(Some(val)) = source.property(&facts, prop)
            && let Ok(updated) = dst.with(&facts, prop, val)
        {
            dst = updated;
        }
    }
    Some(dst)
}

fn face_direction(face: [i32; 3]) -> Direction {
    match face {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        _ => Direction::East,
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
mod tests {
    use super::engine::{cycle_axis, rotate_horizontal};
    use super::{is_any_chain_drive_block, is_chain_drive_block, is_create_chain_drive_block};

    #[test]
    fn cycles_encased_axes_and_facings() {
        assert_eq!(cycle_axis("y"), "x");
        assert_eq!(cycle_axis("z"), "y");
        assert_eq!(rotate_horizontal("east"), "south");
    }

    #[test]
    fn create_and_encased_chain_drives_are_recognised() {
        assert!(is_chain_drive_block(
            "createcasing:andesite_encased_chain_drive"
        ));
        assert!(is_chain_drive_block(
            "createcasing:brass_adjustable_chain_gearshift"
        ));
        assert!(!is_chain_drive_block("create:encased_chain_drive"));
        assert!(is_create_chain_drive_block("create:encased_chain_drive"));
        assert!(is_create_chain_drive_block(
            "create:adjustable_chain_gearshift"
        ));
        assert!(!is_create_chain_drive_block(
            "createcasing:andesite_encased_chain_drive"
        ));
        for id in [
            "createcasing:andesite_encased_chain_drive",
            "createcasing:brass_adjustable_chain_gearshift",
            "create:encased_chain_drive",
            "create:adjustable_chain_gearshift",
        ] {
            assert!(is_any_chain_drive_block(id), "{id}");
        }
        assert!(!is_any_chain_drive_block("create:shaft"));
        assert!(!is_any_chain_drive_block("createcasing:andesite_shaft"));
    }
}
