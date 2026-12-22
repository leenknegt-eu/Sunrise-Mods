//! Create Encased native mod for Sunrise, compatible with `create-sunrise`.

mod arms;
mod belts;
mod clicks;
mod clutch;
mod create_kinetics;
mod engine;
mod held;
mod kinetics;
mod machines;
mod placement;
mod schematics;
mod valve;

use engine::{
    ChainDriveState, horizontal_facing, recaser_next_block, vertical_gearbox_axis,
    vertical_gearbox_target,
};
use mod_api::{
    self, BlockChangedEvent, BlockMetadata, BlockState, BlockUpdateFlags, ClientHost, Direction,
    Flow, Hooks, HostBlockStates, HostSide, InteractionResult, ItemPart, LevelHost,
    LevelTickPostEvent, RightClickBlockEvent, ScreenInitPostEvent, ScreenRenderPostEvent,
    ServerHost, ServerStoppedEvent, SoundSource, UseOnEvent,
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
        let next_state = clicks::copied(&*host, cur_state, &next_id)?;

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
        machines::register(r);
        schematics::register();
        arms::register();
        belts::register(r);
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

    fn right_click_block(&self, mut host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        match valve::right_click(host.reborrow(), event) {
            Flow::Continue => clicks::right_click(host, event),
            cancelled => cancelled,
        }
    }

    fn screen_init_post(&self, host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        clutch::screen_init(host, event);
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        clutch::screen_render(host, event);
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

fn read_chain_drive(host: &dyn ServerHost, state: BlockState) -> Option<ChainDriveState> {
    let facts = host.block_states();
    let axis = state.property(&facts, "axis").ok().flatten()?;
    let part = state.property(&facts, "part").ok().flatten()?;
    let along_first = state.property(&facts, "axis_along_first").ok().flatten() == Some("true");
    ChainDriveState::parse(axis, part, along_first)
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
    use super::{is_any_chain_drive_block, is_chain_drive_block, is_create_chain_drive_block};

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

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createcasing", Box::new(super::CreateEncased))]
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
