//! Create: Interiors native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Accurate non-cube VoxelShapes for chairs, floor chairs, kelp seats, and wall-mounted tables.
//! - Real sitting via general seat entities (`interiors:seat` and `interiors:big_seat`), with
//!   clean dismount, seat cleanup on break/dismount, and world reload reclaim.
//! - Cushion fall damage reduction and bounce (`CushionBlock`).
//! - Dye recoloring and wrench armrest/backrest/rotation cycling.

mod engine;
mod held;
mod placement;

use engine::{
    SeatKind, is_cushion, next_armrest, recolor_furniture, rotate_horizontal, seat_kind,
};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, BounceRestitutionEvent, EntityJoinLevelEvent,
    EntityMountEvent, EntitySpawn, FallOnEvent, Flow, GeneralEntityCategory, GeneralSavePolicy,
    Hand, Hooks, HostBlockStates, HostSide, InteractionResult, LevelRandomHost, LevelSide,
    LevelTickPostEvent, Registrar, RegistrationContext, RemovalReason, RightClickBlockEvent,
    ServerHost, ServerStoppedEvent, SoundSource, SpawnBody,
};
use std::cell::RefCell;
use std::collections::HashMap;

const SEAT_ENTITY: &str = "interiors:seat";
const BIG_SEAT_ENTITY: &str = "interiors:big_seat";

thread_local! {
    /// Active seat entities keyed by `(dimension, block_pos)` -> entity id.
    static SEATS: RefCell<HashMap<(String, [i32; 3]), u32>> = RefCell::new(HashMap::new());
    /// Queued sit requests `(dimension, block_pos, player_uuid, kind)`.
    static PENDING_SITS: RefCell<Vec<(String, [i32; 3], u128, SeatKind)>> = const { RefCell::new(Vec::new()) };
    /// Seats loaded from disk to reclaim or discard on next tick `(dimension, entity_id)`.
    static LOADED: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
}

struct CushionPart;

#[mod_api::sunrise_part]
impl BlockPart for CushionPart {
    fn bounce_restitution(&self, _level: LevelSide<'_>, event: &mut BounceRestitutionEvent<'_>) {
        event.factor = event.factor.max(0.8);
    }

    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.distance *= 0.5;
    }
}

#[derive(Default)]
struct CreateInteriors;

#[mod_api::sunrise_mod]
impl Hooks for CreateInteriors {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        let _ = r.declare_general_entity(
            "seat",
            GeneralEntityCategory::Misc,
            0.25,
            0.35,
            Some([0.0, 0.35, 0.0]),
            GeneralSavePolicy::Save,
            true,
            false,
            true,
            None,
            5,
            i32::MAX,
            1,
            &[],
        );
        let _ = r.declare_general_entity(
            "big_seat",
            GeneralEntityCategory::Misc,
            0.25,
            0.65,
            Some([0.0, 0.65, 0.0]),
            GeneralSavePolicy::Save,
            true,
            false,
            true,
            None,
            5,
            i32::MAX,
            1,
            &[],
        );
        for color in engine::DYE_COLORS {
            let key = r.block_key(&format!("interiors:{color}_cushion"));
            r.block_part(key, CushionPart);
        }
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        SEATS.with_borrow_mut(HashMap::clear);
        PENDING_SITS.with_borrow_mut(Vec::clear);
        LOADED.with_borrow_mut(Vec::clear);
    }

    fn entity_join_level(
        &self,
        _host: &mut dyn ServerHost,
        event: &mut EntityJoinLevelEvent<'_>,
    ) -> Flow {
        if event.kind == SEAT_ENTITY || event.kind == BIG_SEAT_ENTITY {
            LOADED.with_borrow_mut(|l| {
                l.push((event.dimension.to_owned(), event.subject.id()));
            });
        }
        Flow::Continue
    }

    fn entity_mount(&self, host: &mut dyn ServerHost, event: &mut EntityMountEvent<'_>) -> Flow {
        if event.mounting {
            return Flow::Continue;
        }
        let dim = event.dimension.to_owned();
        let found = SEATS.with_borrow(|s| {
            s.iter()
                .find(|((d, _), id)| d == &dim && **id == event.vehicle)
                .map(|((_, pos), _)| *pos)
        });
        if let Some(pos) = found
            && let Some(seat) = host.entity(event.vehicle)
        {
            let _ = seat.teleport_to(
                host,
                [
                    f64::from(pos[0]) + 0.5,
                    f64::from(pos[1]) + 1.0,
                    f64::from(pos[2]) + 0.5,
                ],
                None,
            );
        }
        Flow::Continue
    }

    fn level_tick_post(&self, host: HostSide<'_>, event: &mut LevelTickPostEvent) {
        let HostSide::Server(host) = host else {
            return;
        };
        let level = event.level;
        let Some(dim) = level.dimension().id(&*host).map(str::to_owned) else {
            return;
        };

        // 1. Reclaim or discard loaded seat entities.
        let loaded: Vec<u32> = LOADED.with_borrow_mut(|l| {
            let mut mine = Vec::new();
            l.retain(|(d, id)| {
                if d == &dim {
                    mine.push(*id);
                    false
                } else {
                    true
                }
            });
            mine
        });
        for id in loaded {
            if SEATS.with_borrow(|s| s.values().any(|&v| v == id)) {
                continue;
            }
            let Some(ent) = host.entity(id) else {
                continue;
            };
            let Some(at) = ent.position(&*host) else {
                continue;
            };
            let pos = [
                at[0].floor() as i32,
                at[1].floor() as i32,
                at[2].floor() as i32,
            ];
            let valid = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host))
                .and_then(seat_kind)
                .is_some();
            let free = valid && !SEATS.with_borrow(|s| s.contains_key(&(dim.clone(), pos)));
            if free {
                SEATS.with_borrow_mut(|s| s.insert((dim.clone(), pos), id));
            } else {
                ent.remove(host, RemovalReason::Discarded);
            }
        }

        // 2. Process pending sit clicks.
        let pending: Vec<([i32; 3], u128, SeatKind)> = PENDING_SITS.with_borrow_mut(|q| {
            let mut mine = Vec::new();
            q.retain(|(d, pos, uuid, kind)| {
                if d == &dim {
                    mine.push((*pos, *uuid, *kind));
                    false
                } else {
                    true
                }
            });
            mine
        });
        for (pos, uuid, kind) in pending {
            let Some(player) = host.player(uuid) else {
                continue;
            };
            let rider = player.entity();
            if rider.vehicle(&*host).is_some() {
                rider.stop_riding(host);
            }
            if let Some(old_id) = SEATS.with_borrow_mut(|s| s.remove(&(dim.clone(), pos)))
                && let Some(old_seat) = host.entity(old_id)
            {
                old_seat.remove(host, RemovalReason::Discarded);
            }
            let spawn_pos = [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + kind.spawn_y_offset(),
                f64::from(pos[2]) + 0.5,
            ];
            let Some(seat) = level.spawn_entity(
                host,
                kind.entity_type(),
                spawn_pos,
                &EntitySpawn::new(SpawnBody::General),
            ) else {
                continue;
            };
            if rider.start_riding(host, seat, true).is_ok() {
                SEATS.with_borrow_mut(|s| s.insert((dim.clone(), pos), seat.id()));
            } else {
                seat.discard(host);
            }
        }

        // 3. Remove seat entities that have no passengers or whose block is gone.
        let tracked: Vec<([i32; 3], u32)> = SEATS.with_borrow(|s| {
            s.iter()
                .filter(|((d, _), _)| d == &dim)
                .map(|((_, pos), &id)| (*pos, id))
                .collect()
        });
        for (pos, id) in tracked {
            let Some(seat) = host.entity(id) else {
                SEATS.with_borrow_mut(|s| s.remove(&(dim.clone(), pos)));
                continue;
            };
            let block_still_seat = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host))
                .and_then(seat_kind)
                .is_some();
            let mut has_passenger = false;
            let _ = seat.visit_passengers(&*host, &mut |_| {
                has_passenger = true;
                std::ops::ControlFlow::Break(())
            });
            if !block_still_seat || !has_passenger {
                seat.remove(host, RemovalReason::Discarded);
                SEATS.with_borrow_mut(|s| s.remove(&(dim.clone(), pos)));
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
        if !block_id.starts_with("interiors:") {
            return Flow::Continue;
        }
        let held_id = click
            .stack
            .and_then(|s| s.item().id(&*host).map(str::to_owned));
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;

        // 1. Dye recoloring on chairs, floor chairs, and cushions.
        if let Some(ref item_id) = held_id
            && let Some(new_id) = recolor_furniture(&block_id, item_id)
            && let Some(key) = host.block_key(&new_id)
        {
            let next_state = {
                let facts = host.block_states();
                facts
                    .states_of(key)
                    .and_then(|r| r.iter().next())
                    .map(|mut s| {
                        for prop in ["facing", "armrests", "cropped_back"] {
                            if let Ok(Some(v)) = state.property(&facts, prop)
                                && let Ok(u) = s.with(&facts, prop, v)
                            {
                                s = u;
                            }
                        }
                        s
                    })
            };
            if let Some(next_state) = next_state {
                if !held::use_one(host, player, click.hand) {
                    return Flow::Continue;
                }
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:item.dye.use",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    0.7,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2. Wrench cycles armrests, toggles cropped_back (sneaking), or rotates facing.
        if held_id.as_deref() == Some("create:wrench") {
            let next_state = {
                let facts = host.block_states();
                if sneaking {
                    if let Ok(Some(cb)) = state.property(&facts, "cropped_back") {
                        state
                            .with(
                                &facts,
                                "cropped_back",
                                if cb == "true" { "false" } else { "true" },
                            )
                            .ok()
                    } else if let Ok(Some(ar)) = state.property(&facts, "armrests") {
                        state.with(&facts, "armrests", next_armrest(ar)).ok()
                    } else {
                        None
                    }
                } else if let Ok(Some(ar)) = state.property(&facts, "armrests") {
                    state.with(&facts, "armrests", next_armrest(ar)).ok()
                } else if let Ok(Some(facing)) = state.property(&facts, "facing") {
                    state.with(&facts, "facing", rotate_horizontal(facing)).ok()
                } else {
                    None
                }
            };
            if let Some(next_state) = next_state {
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
        }

        // 3. Sitting on chairs, floor chairs, and kelp seats (empty hand, not sneaking).
        if held_id.is_none()
            && !sneaking
            && !is_cushion(&block_id)
            && let Some(kind) = seat_kind(&block_id)
        {
            PENDING_SITS.with_borrow_mut(|q| q.push((dim, click.pos, click.player, kind)));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
        }

        Flow::Continue
    }
}
