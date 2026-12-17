//! Create: Power Loader native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod held;
mod moving;
mod placement;
mod saved;

use core::ops::ControlFlow;
use engine::{
    chunk_load_radius, cycle_facing, filled_loader_for_empty, is_active_loader_block,
    loaded_chunks, ticket_delta,
};
use mod_api::{
    self, BlockChangedEvent, BlockUpdateFlags, EntityRef, Flow, Hand, Hooks, HostBlockStates,
    HostSide, InteractionResult, ItemInteractMobEvent, ItemPart, LevelHost, LevelRef,
    LevelTickPostEvent, RightClickBlockEvent, ServerHost, ServerStoppedEvent, SoundSource, Tag,
    Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

static TICKETS: std::sync::OnceLock<mod_api::TicketController> = std::sync::OnceLock::new();

#[derive(Clone, Debug)]
struct LoaderEntry {
    block: String,
    chunks: Vec<[i32; 2]>,
    synced: bool,
}

thread_local! {
    static RELEASED: RefCell<Vec<(String, [i32; 3], Vec<[i32; 2]>)>> = const { RefCell::new(Vec::new()) };
    static LOADERS: RefCell<HashMap<(String, [i32; 3]), LoaderEntry>> =
        RefCell::new(HashMap::new());
}

struct GhastCaptureItem;

#[mod_api::sunrise_part]
impl ItemPart for GhastCaptureItem {
    fn item_interact_mob(
        &self,
        host: HostSide,
        event: &mut ItemInteractMobEvent<'_>,
    ) -> Option<InteractionResult> {
        if event.kind != "minecraft:ghast" {
            return None;
        }
        let item_id = match host {
            HostSide::Server(ref h) => event.stack.item().id(&**h).map(str::to_owned),
            HostSide::Client(ref h) => event.stack.item().id(&**h).map(str::to_owned),
        }?;
        let filled_id = filled_loader_for_empty(&item_id)?;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.players().acting_player()?;
        let level = player.level(&*host)?;
        let target_id = u32::try_from(event.entity).ok()?;
        let mut ghast: Option<EntityRef> = None;
        let _ = level.visit_all_entities(&*host, &mut |e| {
            if e.id() == target_id {
                ghast = Some(e);
                ControlFlow::Break(())
            } else {
                ControlFlow::Continue(())
            }
        });
        let ghast = ghast?;
        if ghast.is_alive(&*host) == Some(false) {
            return None;
        }
        let sound_pos = ghast
            .position(&*host)
            .or_else(|| player.entity().position(&*host));
        let filled_stack = held::stack(&*host, filled_id, 1)?;
        if !ghast.discard(host) {
            return None;
        }
        let creative = player.is_creative(&*host) == Some(true);
        if creative {
            let _ = player.give_stack(host, filled_stack);
        } else {
            if !held::use_one(host, player, event.hand) {
                return None;
            }
            if let Ok(Some(leftover)) = player.give_stack(host, filled_stack)
                && let Some(pos) = sound_pos
            {
                let block_pos = [
                    pos[0].floor() as i32,
                    pos[1].floor() as i32,
                    pos[2].floor() as i32,
                ];
                let _ = level.pop_resource(host, block_pos, leftover);
            }
        }
        if let Some(pos) = sound_pos {
            level.play_sound(
                host,
                "minecraft:block.respawn_anchor.charge",
                pos,
                SoundSource::Players,
                0.8,
                1.2,
                None,
            );
        }
        let _ = player.action_bar(
            host,
            Text::translate("create_power_loader.sunrise.ghast_captured", vec![]),
        );
        Some(InteractionResult::Success)
    }
}

/// The chunk loaders' partial models: each core, attached or not, active or not, and the station
/// attachment (`CPLPartialModels`).
const PARTIAL_MODELS: [&str; 9] = [
    "create_power_loader:block/andesite_chunk_loader/core_active",
    "create_power_loader:block/andesite_chunk_loader/core_inactive",
    "create_power_loader:block/andesite_chunk_loader/core_attached_active",
    "create_power_loader:block/andesite_chunk_loader/core_attached_inactive",
    "create_power_loader:block/brass_chunk_loader/core_active",
    "create_power_loader:block/brass_chunk_loader/core_inactive",
    "create_power_loader:block/brass_chunk_loader/core_attached_active",
    "create_power_loader:block/brass_chunk_loader/core_attached_inactive",
    "create_power_loader:block/station_attachment",
];

/// The core a loader shows (`getCorePartial`).
fn core_model(brass: bool, attached: bool, active: bool) -> &'static str {
    let i = usize::from(brass) * 4 + usize::from(attached) * 2 + usize::from(!active);
    PARTIAL_MODELS[i]
}

/// The core's turning speed for a loader turning at `rpm` (`AbstractChunkLoaderRenderer`: a
/// sixteenth of it, at most half an RPM while idle, between 0.1 and 8 either way).
fn core_rpm(rpm: f32, active: bool) -> f32 {
    let mut speed = rpm / 16.0;
    if !active {
        speed = speed.clamp(-0.5, 0.5);
    }
    if speed > 0.0 {
        speed.clamp(0.1, 8.0)
    } else if speed < 0.0 {
        speed.clamp(-8.0, 0.1)
    } else {
        speed
    }
}

/// `AbstractChunkLoaderRenderer`: the half shaft behind the loader (or, attached to a station,
/// the attachment) at its speed, and the core turning slowly about its facing, active while
/// the loader's speed loads chunks. (A station attachment's loading needs trains: it shows
/// inactive.)
struct LoaderDraw;

#[mod_api::sunrise_part]
impl mod_api::BlockPart for LoaderDraw {}

#[mod_api::sunrise_part]
impl mod_api::BlockEntityPart for LoaderDraw {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let pos = event.pos;
        let facing = create_kinetics::state_facing(host, event.state).unwrap_or(mod_api::Direction::Up);
        let attached =
            create_kinetics::state_property(host, event.state, "attached").as_deref() == Some("true");
        let brass = event.block == "create_power_loader:brass_chunk_loader";
        let rpm = create_kinetics::client_rpm(host, pos);
        let active = !attached && engine::chunk_load_radius(event.block, rpm).is_some();
        let axis = create_kinetics::TurnAxis::of(facing);
        let back = create_kinetics::opposite(facing);
        let draw = &mut *event.draw;
        let shaft = if attached {
            create_kinetics::draw_model_turning(draw, pos, PARTIAL_MODELS[8], Some(back), axis, false, rpm)
        } else {
            create_kinetics::draw_half_shaft(host, draw, pos, back, rpm)
        };
        let core = create_kinetics::draw_model_turning(
            draw,
            pos,
            core_model(brass, attached, active),
            Some(facing),
            axis,
            false,
            core_rpm(rpm, active),
        );
        if shaft || core {
            create_kinetics::keep_unless_flashing(draw, pos);
        }
    }
}

#[derive(Default)]
struct PowerLoader;

#[mod_api::sunrise_mod]
impl Hooks for PowerLoader {
    fn standalone_models(
        &self,
        _cx: &mod_api::RegistrationContext,
        event: &mut mod_api::StandaloneModelsEvent<'_>,
    ) {
        create_kinetics::register_models(event, &PARTIAL_MODELS);
    }

    fn model_baking_completed(
        &self,
        host: &mut dyn mod_api::ClientHost,
        _event: &mut mod_api::ModelBakingCompletedEvent,
    ) {
        create_kinetics::resolve_models(&*host, &PARTIAL_MODELS);
    }

    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        let _ = TICKETS.set(r.register_ticket_controller("loaders", None));
        moving::register(r);
        saved::register(r, "create_power_loader:machines");
        for empty_item in [
            "create_power_loader:empty_andesite_chunk_loader",
            "create_power_loader:empty_brass_chunk_loader",
        ] {
            let key = r.item_key(empty_item);
            r.item_part(key, GhastCaptureItem);
        }
        let loader_be = r
            .block_entity_type("chunk_loader")
            .blocks(&[
                "create_power_loader:andesite_chunk_loader",
                "create_power_loader:brass_chunk_loader",
            ])
            .build();
        if let Err(e) = r.block_entity_part(&loader_be, LoaderDraw) {
            log::error!("the chunk loaders' draw was refused: {e:?}");
        }
        #[cfg(not(test))]
        {
            use create::api::kinetics::{KineticPart, register_part};
            let _ = register_part(
                r,
                "create_power_loader:andesite_chunk_loader",
                &loader_be,
                |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::Up);
                    Some(
                        KineticPart::half(create_kinetics::opposite(face)).with_impact(8.0),
                    )
                },
            );
            let _ = register_part(
                r,
                "create_power_loader:brass_chunk_loader",
                &loader_be,
                |q| {
                    let face = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(mod_api::Direction::Up);
                    Some(
                        KineticPart::half(create_kinetics::opposite(face)).with_impact(16.0),
                    )
                },
            );
        }
    }

    fn level_load(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::LevelLoadEvent<'_>,
    ) {
        saved::open(host, event.dimension, read_state);
    }

    fn world_saved(
        &self,
        host: &mut dyn mod_api::ServerHost,
        _event: &mut mod_api::WorldSavedEvent,
    ) {
        saved::save(host, write_state);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        saved::forget();
        moving::forget();
        RELEASED.with_borrow_mut(Vec::clear);
        LOADERS.with_borrow_mut(HashMap::clear);
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut mod_api::ServerTickEvent<'_>) {
        if let mod_api::ServerTickPhase::ServerTickEnd { world_running, .. } = event.phase {
            moving::finish_tick(host, world_running);
        }
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_l = level
            .state_block(event.old)
            .is_some_and(is_active_loader_block);
        let new_l = level
            .state_block(event.new)
            .filter(|n| is_active_loader_block(n))
            .map(str::to_owned);
        if old_l && new_l.is_none() {
            if let Some(entry) = LOADERS.with_borrow_mut(|m| m.remove(&(dim.clone(), pos))) {
                // Let go in the level's next tick, where the level can be written.
                RELEASED.with_borrow_mut(|r| r.push((dim, pos, entry.chunks)));
            }
        } else if let Some(bid) = new_l {
            LOADERS.with_borrow_mut(|m| {
                let entry = m.entry((dim, pos)).or_insert_with(|| LoaderEntry {
                    block: String::new(),
                    chunks: Vec::new(),
                    synced: false,
                });
                entry.block = bid;
                entry.synced = false;
            });
        }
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
        let entries: Vec<([i32; 3], LoaderEntry)> = LOADERS.with_borrow(|m| {
            m.iter()
                .filter(|((d, _), _)| d == &dim)
                .map(|((_, p), e)| (*p, e.clone()))
                .collect()
        });
        let released =
            RELEASED.with_borrow_mut(|r| r.extract_if(.., |(d, ..)| *d == dim).collect::<Vec<_>>());
        for (_, pos, chunks) in released {
            hold(host, level, pos, &chunks, false);
        }
        for (pos, entry) in entries {
            let Some(state) = level.block_state(&*host, pos) else {
                // On server restart, re-assert previously active chunk tickets immediately so
                // unloaded loader chunks wake up on the first tick.
                if !entry.synced && !entry.chunks.is_empty() {
                    hold(host, level, pos, &entry.chunks, true);
                }
                continue;
            };
            let actual_id = state.block().id(&*host).map(str::to_owned).unwrap_or_default();
            if !is_active_loader_block(&actual_id) {
                hold(host, level, pos, &entry.chunks, false);
                LOADERS.with_borrow_mut(|m| m.remove(&(dim.clone(), pos)));
                continue;
            }
            let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, pos);
            let want = chunk_load_radius(&actual_id, rpm)
                .map(|r| loaded_chunks(pos, r))
                .unwrap_or_default();
            if !entry.synced || entry.chunks != want || entry.block != actual_id {
                let (added, removed) = ticket_delta(&entry.chunks, &want, !entry.synced);
                hold(host, level, pos, &added, true);
                hold(host, level, pos, &removed, false);
                LOADERS.with_borrow_mut(|m| {
                    if let Some(cur) = m.get_mut(&(dim.clone(), pos)) {
                        cur.block = actual_id;
                        cur.chunks = want;
                        cur.synced = true;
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
        if !block_id.starts_with("create_power_loader:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        if held_id.as_deref() == Some("create:wrench") {
            if sneaking {
                return Flow::Continue;
            }
            let next_state = {
                let facts = host.block_states();
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .and_then(|f| state.with(&facts, "facing", cycle_facing(f)).ok())
            };
            if let Some(next_state) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.wood.place",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.7,
                    1.15,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }

        // Only inspect with an empty hand; holding any block/shaft/item lets normal placement run.
        if held_id.is_some() {
            return Flow::Continue;
        }

        if !is_active_loader_block(&block_id) {
            let _ = player.tell(
                host,
                Text::translate("create_power_loader.sunrise.empty", vec![]),
            );
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        let rpm = create_kinetics::own_or_adjacent_rpm(&*host, level, click.pos);
        let msg = match chunk_load_radius(&block_id, rpm) {
            Some(r) => {
                let side = r * 2 + 1;
                Text::translate(
                    "create_power_loader.sunrise.active",
                    vec![
                        Text::literal(side.to_string()),
                        Text::literal(side.to_string()),
                        Text::literal(format!("{rpm:.1}")),
                    ],
                )
            }
            None => Text::translate(
                "create_power_loader.sunrise.idle",
                vec![Text::literal(format!("{rpm:.1}"))],
            ),
        };
        let _ = player.tell(host, msg);
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }
}

/// Takes or lets go the loader's tickets on `chunks`.
fn hold(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], chunks: &[[i32; 2]], on: bool) {
    let Some(&tickets) = TICKETS.get() else {
        return;
    };
    for &chunk in chunks {
        if let Some(chunk) = level.chunk_ref(&*host, chunk) {
            chunk.set_mod_forced(host, tickets, mod_api::TicketOwner::Block(pos), on, false);
        }
    }
}

fn write_state() -> mod_api::Compound {
    let loaders = LOADERS.with_borrow(|m| {
        saved::list(
            m.iter()
                .filter(|(_, entry)| is_active_loader_block(&entry.block))
                .map(|((dim, pos), entry)| {
                    let mut c = saved::at(dim, *pos);
                    saved::put(&mut c, "Block", Tag::String(entry.block.as_str().into()));
                    let flat = entry.chunks.iter().flatten().copied().collect();
                    saved::put(&mut c, "Chunks", Tag::IntArray(flat));
                    c
                }),
        )
    });
    mod_api::Compound::from([("Loaders".into(), loaders)])
}

fn read_state(data: &mod_api::Compound) {
    LOADERS.with_borrow_mut(|m| {
        for c in saved::entries(data, "Loaders") {
            if let (Some(place), Some(block)) = (saved::place(c), saved::text(c, "Block"))
                && is_active_loader_block(&block)
            {
                let chunks = match c.get(&"Chunks".into()) {
                    Some(Tag::IntArray(v)) => v.chunks_exact(2).map(|c| [c[0], c[1]]).collect(),
                    _ => Vec::new(),
                };
                m.insert(
                    place,
                    LoaderEntry {
                        block,
                        chunks,
                        synced: false,
                    },
                );
            }
        }
    });
}

#[cfg(test)]
mod draw_tests {
    use super::*;

    #[test]
    fn the_core_turns_a_sixteenth_as_fast_within_its_bounds() {
        assert_eq!(core_rpm(0.0, false), 0.0);
        assert_eq!(core_rpm(32.0, true), 2.0);
        assert_eq!(core_rpm(256.0, true), 8.0);
        assert_eq!(core_rpm(256.0, false), 0.5);
        assert_eq!(core_rpm(0.5, true), 0.1);
        assert_eq!(core_rpm(-32.0, true), -2.0);
    }

    #[test]
    fn each_loader_state_has_its_core() {
        assert_eq!(core_model(false, false, true), PARTIAL_MODELS[0]);
        assert_eq!(core_model(false, true, false), PARTIAL_MODELS[3]);
        assert_eq!(core_model(true, false, false), PARTIAL_MODELS[5]);
        assert_eq!(core_model(true, true, true), PARTIAL_MODELS[6]);
    }
}
