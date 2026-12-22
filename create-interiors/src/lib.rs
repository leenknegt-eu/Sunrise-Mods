//! Create: Interiors native mod for Sunrise, compatible with `create-sunrise`.
//!
//! 1:1 features:
//! - Accurate non-cube VoxelShapes for chairs, floor chairs, kelp seats, and wall-mounted tables.
//! - Real sitting via general seat entities (`interiors:seat` and `interiors:big_seat`), including
//!   players, leashed mobs, and mobs landing/walking onto chairs; a mob's seat is taken over by a
//!   player's click, a player's is not; clean dismount, seat cleanup on break/dismount, and world
//!   reload reclaim.
//! - Chair and cushion fall damage reduction (`fall_on` halving) and bounce (`CushionBlock`,
//!   `SeatBlock.updateEntityAfterFallOn`).
//! - Dye recolouring of chairs and floor chairs (the dye is not used up, as for Create's seats) and
//!   wrench armrest (clicked side), backrest (sneaking) and facing changes.

mod engine;
mod placement;

use engine::{
    SeatKind, can_mob_sit, dismount_at, is_cushion, recolor_furniture, seat_anchor, seat_kind,
    should_mob_sit_on_block, wrench_chair,
};
use mod_api::{
    self, BlockPart, BlockUpdateFlags, BounceRestitutionEvent, EntityInsideEvent,
    EntityJoinLevelEvent, EntityMountEvent, EntityRef, EntitySpawn, FallOnEvent, Flow,
    GeneralEntityCategory, GeneralSavePolicy, Hand, Hooks, HostBlockStates, HostSide,
    InteractionResult, LeashHolder, LevelRandomHost, LevelRef, LevelSide, LevelTickPostEvent,
    Registrar, RegistrationContext, RemovalReason, RightClickBlockEvent, ServerHost,
    ServerStoppedEvent, SoundSource, SpawnBody,
};
use std::cell::RefCell;
use std::collections::HashMap;

const SEAT_ENTITY: &str = "interiors:seat";
const BIG_SEAT_ENTITY: &str = "interiors:big_seat";

thread_local! {
    /// Active seat entities keyed by `(dimension, block_pos)` -> entity id.
    static SEATS: RefCell<HashMap<(String, [i32; 3]), u32>> = RefCell::new(HashMap::new());
    /// Queued sit clicks `(dimension, block_pos, player_uuid, kind)`.
    static PENDING_SITS: RefCell<Vec<(String, [i32; 3], u128, SeatKind)>> = const { RefCell::new(Vec::new()) };
    /// Seats loaded from disk to reclaim or discard on next tick `(dimension, entity_id)`.
    static LOADED: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
    /// Entities that landed on a seat block this tick `(dimension, block_pos, entity_id)`.
    static LANDED: RefCell<Vec<(String, [i32; 3], u32)>> = const { RefCell::new(Vec::new()) };
    /// Entities inside a seat block this tick `(dimension, block_pos, entity_id)`.
    static INSIDE: RefCell<Vec<(String, [i32; 3], u32)>> = const { RefCell::new(Vec::new()) };
}

struct CushionPart;

#[mod_api::sunrise_part]
impl BlockPart for CushionPart {
    fn bounce_restitution(&self, _level: LevelSide<'_>, event: &mut BounceRestitutionEvent<'_>) {
        // `CushionBlock.bounceUp`: `-vy * 0.66` (the game takes 0.8 of that for what is not living).
        event.factor = event.factor.max(0.66);
    }

    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.distance *= 0.5;
    }
}

struct ChairPart;

#[mod_api::sunrise_part]
impl BlockPart for ChairPart {
    /// `SeatBlock.updateEntityAfterFallOn`: what won't sit on the chair (a shulker, a player) or
    /// lands on a taken one bounces off at 0.66 of its speed; a mob that will sit doesn't bounce.
    fn bounce_restitution(&self, _level: LevelSide<'_>, event: &mut BounceRestitutionEvent<'_>) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let taken = SEATS.with_borrow(|s| s.keys().any(|(_, p)| *p == pos));
        if !can_mob_sit(event.kind) || taken {
            event.factor = event.factor.max(0.66);
        }
    }

    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.distance *= 0.5;
        if can_mob_sit(event.kind) {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dim = event.dimension.to_owned();
            LANDED.with_borrow_mut(|l| l.push((dim, pos, event.entity as u32)));
        }
    }

    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        if can_mob_sit(event.kind) {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dim = event.dimension.to_owned();
            INSIDE.with_borrow_mut(|i| i.push((dim, pos, event.entity as u32)));
        }
    }
}

fn seat_has_passenger(host: &dyn ServerHost, seat: EntityRef) -> bool {
    let mut has_passenger = false;
    let _ = seat.visit_passengers(host, &mut |_| {
        has_passenger = true;
        std::ops::ControlFlow::Break(())
    });
    has_passenger
}

/// `SeatBlock.useItemOn`: a seat a player sits on isn't taken over by another click.
fn is_seat_taken_by_player(host: &dyn ServerHost, dim: &str, pos: [i32; 3]) -> bool {
    let Some(id) = SEATS.with_borrow(|s| s.get(&(dim.to_owned(), pos)).copied()) else {
        return false;
    };
    let Some(seat) = host.entity(id) else {
        return false;
    };
    let mut player = false;
    let _ = seat.visit_passengers(host, &mut |rider| {
        player = rider
            .kind(host)
            .and_then(|k| k.id(host))
            .is_some_and(|id| id.as_str() == "minecraft:player");
        std::ops::ControlFlow::Break(())
    });
    player
}

fn is_seat_occupied(host: &dyn ServerHost, dim: &str, pos: [i32; 3]) -> bool {
    let Some(id) = SEATS.with_borrow(|s| s.get(&(dim.to_owned(), pos)).copied()) else {
        return false;
    };
    let Some(seat) = host.entity(id) else {
        return false;
    };
    seat_has_passenger(host, seat)
}

fn find_leashed_mob(
    host: &dyn ServerHost,
    level: LevelRef,
    player: EntityRef,
) -> Option<EntityRef> {
    let [min, max] = player.bounding_box(host)?;
    let mut found = None;
    let _ = level.visit_entities_in(
        host,
        min.map(|v| v - 10.0),
        max.map(|v| v + 10.0),
        &mut |e| {
            if e.id() != player.id() && host.mob(e).is_some() {
                let kind = e
                    .kind(host)
                    .and_then(|k| k.id(host))
                    .map(|id| id.as_str().to_owned())
                    .unwrap_or_default();
                if can_mob_sit(&kind)
                    && matches!(e.leash_holder(host), Some(LeashHolder::Entity(h)) if h.id() == player.id())
                {
                    found = Some(e);
                    return std::ops::ControlFlow::Break(());
                }
            }
            std::ops::ControlFlow::Continue(())
        },
    );
    found
}

fn sit_down(
    host: &mut dyn ServerHost,
    level: LevelRef,
    dim: &str,
    pos: [i32; 3],
    kind: SeatKind,
    rider: EntityRef,
) -> bool {
    if rider.vehicle(&*host).is_some() {
        rider.stop_riding(host);
    }
    if let Some(old_id) = SEATS.with_borrow_mut(|s| s.remove(&(dim.to_owned(), pos)))
        && let Some(old_seat) = host.entity(old_id)
    {
        old_seat.remove(host, RemovalReason::Discarded);
    }
    let entity_kind = rider
        .kind(&*host)
        .and_then(|k| k.id(&*host))
        .map(|id| id.as_str().to_owned())
        .unwrap_or_default();
    let spawn_pos = seat_anchor(pos, kind, &entity_kind);
    let Some(seat) = level.spawn_entity(
        host,
        kind.entity_type(),
        spawn_pos,
        &EntitySpawn::new(SpawnBody::General),
    ) else {
        return false;
    };
    if rider.start_riding(host, seat, true).is_ok() {
        if let Some(mob) = host.mob(rider) {
            mob.set_in_sitting_pose(host, true);
        }
        SEATS.with_borrow_mut(|s| s.insert((dim.to_owned(), pos), seat.id()));
        true
    } else {
        seat.discard(host);
        false
    }
}

#[derive(Default)]
struct CreateInteriors;

fn for_each_chair(mut visit: impl FnMut(&str)) {
    for color in engine::DYE_COLORS {
        visit(&format!("interiors:{color}_chair"));
        visit(&format!("interiors:{color}_floor_chair"));
    }
    for id in [
        "interiors:kelp_chair",
        "interiors:kelp_floor_chair",
        "interiors:kelp_seat",
    ] {
        visit(id);
    }
}

#[test]
fn moving_seat_ids_match_shipped_chairs() {
    use std::collections::BTreeSet;

    let mut registered = BTreeSet::new();
    for_each_chair(|id| assert!(registered.insert(id.to_owned())));
    let blocks = concat!(env!("CARGO_MANIFEST_DIR"), "/data/interiors/sunrise/block");
    let expected = std::fs::read_dir(blocks)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .map(|path| format!("interiors:{}", path.file_stem().unwrap().to_str().unwrap()))
        .filter(|id| seat_kind(id).is_some())
        .collect();
    assert_eq!(registered, expected);
}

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
            let cushion = r.block_key(&format!("interiors:{color}_cushion"));
            r.block_part(cushion, CushionPart);
        }
        for_each_chair(|id| {
            let key = r.block_key(id);
            r.block_part(key, ChairPart);
            #[cfg(not(test))]
            create::api::contraptions::register_seat(r, id).expect("valid Interiors seat id");
        });
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        SEATS.with_borrow_mut(HashMap::clear);
        PENDING_SITS.with_borrow_mut(Vec::clear);
        LOADED.with_borrow_mut(Vec::clear);
        LANDED.with_borrow_mut(Vec::clear);
        INSIDE.with_borrow_mut(Vec::clear);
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
        if let Some(pos) = found {
            if let Some(seat) = host.entity(event.vehicle) {
                let _ = seat.teleport_to(host, dismount_at(pos), None);
            }
            if let Some(rider) = host.entity(event.entity)
                && let Some(mob) = host.mob(rider)
            {
                mob.set_in_sitting_pose(host, false);
            }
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

        // 2. Process pending sit clicks (player or their leashed mob). A mob on the chair gives it up;
        // a player does not.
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
            if is_seat_taken_by_player(&*host, &dim, pos) {
                continue;
            }
            let still_valid = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host))
                .and_then(seat_kind)
                == Some(kind);
            if !still_valid {
                continue;
            }
            let Some(player) = host.player(uuid) else {
                continue;
            };
            let player_ent = player.entity();
            let rider = find_leashed_mob(&*host, level, player_ent).unwrap_or(player_ent);
            sit_down(host, level, &dim, pos, kind, rider);
        }

        // 3. Seat mobs that landed or walked onto a free chair/seat.
        let mut try_mob_sit = |pos: [i32; 3], entity_id: u32, landed: bool| {
            if is_seat_occupied(&*host, &dim, pos) {
                return;
            }
            let Some(kind) = level
                .block_state(&*host, pos)
                .and_then(|s| s.block().id(&*host))
                .and_then(seat_kind)
            else {
                return;
            };
            let Some(ent) = host.entity(entity_id) else {
                return;
            };
            if host.mob(ent).is_none() {
                return;
            }
            let entity_kind = ent
                .kind(&*host)
                .and_then(|k| k.id(&*host))
                .map(|id| id.as_str().to_owned())
                .unwrap_or_default();
            let feet = ent.position(&*host).unwrap_or_default();
            let on_ground = landed || ent.on_ground(&*host) == Some(true);
            let riding = ent.vehicle(&*host).is_some();
            if should_mob_sit_on_block(pos, &entity_kind, feet, on_ground, riding, false) {
                sit_down(host, level, &dim, pos, kind, ent);
            }
        };

        let mut landed: Vec<([i32; 3], u32)> = LANDED.with_borrow_mut(|l| {
            let mut mine = Vec::new();
            l.retain(|(d, pos, id)| {
                if d == &dim {
                    mine.push((*pos, *id));
                    false
                } else {
                    true
                }
            });
            mine
        });
        landed.sort();
        landed.dedup();
        for (pos, id) in landed {
            try_mob_sit(pos, id, true);
        }

        let mut inside: Vec<([i32; 3], u32)> = INSIDE.with_borrow_mut(|i| {
            let mut mine = Vec::new();
            i.retain(|(d, pos, id)| {
                if d == &dim {
                    mine.push((*pos, *id));
                    false
                } else {
                    true
                }
            });
            mine
        });
        inside.sort();
        inside.dedup();
        for (pos, id) in inside {
            try_mob_sit(pos, id, false);
        }

        // 4. Remove seat entities that have no passengers or whose block is gone.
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
            if !block_still_seat || !seat_has_passenger(&*host, seat) {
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

        // 1. Dye recolouring of chairs and floor chairs (not while sneaking; the dye is kept).
        if !sneaking
            && let Some(ref item_id) = held_id
            && let Some(new_id) = recolor_furniture(&block_id, item_id)
            && let Some(key) = host.block_key(&new_id)
        {
            let next_state = {
                let facts = host.block_states();
                facts
                    .states_of(key)
                    .and_then(|r| r.iter().next())
                    .map(|mut s| {
                        for prop in ["facing", "armrests", "cropped_back", "waterlogged"] {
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
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:item.dye.use",
                    center(click.pos),
                    SoundSource::Blocks,
                    1.0,
                    1.0,
                    None,
                );
                *event.cancellation_result = InteractionResult::Success;
                return Flow::Cancel;
            }
        }

        // 2. Wrench: chairs toggle the armrest on the clicked side (sneaking: the backrest); blocks
        // with only a facing turn on a top or bottom click.
        if held_id.as_deref().is_some_and(is_wrench_id) {
            let c = center(click.pos);
            let off = [
                c[0] - click.hit.point[0],
                c[1] - click.hit.point[1],
                c[2] - click.hit.point[2],
            ];
            let next_state = {
                let facts = host.block_states();
                wrench_chair(sneaking, click.hit.face, off, |p| {
                    state.property(&facts, p).ok().flatten()
                })
                .and_then(|(prop, val)| state.with(&facts, prop, &val).ok())
            };
            if let Some(next_state) = next_state {
                let _ = level.set_block(host, click.pos, next_state, flags);
                level.play_sound(
                    host,
                    "minecraft:block.wood.place",
                    c,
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

        // 3. Sitting on chairs, floor chairs, and kelp seats (not sneaking, any item in hand). A seat
        // a player sits on passes; a mob's is taken over at the level's next tick.
        if !sneaking
            && !is_cushion(&block_id)
            && let Some(kind) = seat_kind(&block_id)
            && !is_seat_taken_by_player(&*host, &dim, click.pos)
        {
            PENDING_SITS.with_borrow_mut(|q| q.push((dim, click.pos, click.player, kind)));
            *event.cancellation_result = InteractionResult::Success;
            return Flow::Cancel;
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

/// `create::api::wrench::is_wrench`: Create's wrench or any wrench registered by another mod.
fn is_wrench_id(id: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(id);
    #[cfg(test)]
    return id == "create:wrench";
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("interiors", Box::new(CreateInteriors))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
