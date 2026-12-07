//! Create: Power Loader native mod for Sunrise, compatible with `create-sunrise`.

mod create_kinetics;
mod engine;
mod placement;
mod saved;

use engine::{chunk_load_radius, loaded_chunks};
use mod_api::{
    self, BlockChangedEvent, Flow, Hand, Hooks, HostSide, InteractionResult, LevelHost, LevelRef,
    LevelTickPostEvent, RightClickBlockEvent, ServerHost, ServerStoppedEvent, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;

static TICKETS: std::sync::OnceLock<mod_api::TicketController> = std::sync::OnceLock::new();

thread_local! {
    static RELEASED: RefCell<Vec<(String, [i32; 3], Vec<[i32; 2]>)>> = const { RefCell::new(Vec::new()) };
    static LOADERS: RefCell<HashMap<(String, [i32; 3]), (String, Vec<[i32; 2]>)>> =
        RefCell::new(HashMap::new());
}

#[derive(Default)]
struct PowerLoader;

#[mod_api::sunrise_mod]
impl Hooks for PowerLoader {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        placement::register(r);
        let _ = TICKETS.set(r.register_ticket_controller("loaders", None));
        saved::register(r, "create_power_loader:machines");
        let loader_be = r
            .block_entity_type("chunk_loader")
            .blocks(&[
                "create_power_loader:andesite_chunk_loader",
                "create_power_loader:brass_chunk_loader",
            ])
            .build();
        let _ = &loader_be;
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
                        KineticPart::shaft(create_kinetics::axis_of_direction(face))
                            .with_impact(8.0),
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
                        KineticPart::shaft(create_kinetics::axis_of_direction(face))
                            .with_impact(16.0),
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
        RELEASED.with_borrow_mut(Vec::clear);
        LOADERS.with_borrow_mut(HashMap::clear);
    }

    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let dim = event.dimension.key().id().to_owned();
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let old_l = level
            .state_block(event.old)
            .is_some_and(|n| n.starts_with("create_power_loader:") && n.ends_with("_chunk_loader"));
        let new_l = level
            .state_block(event.new)
            .filter(|n| n.starts_with("create_power_loader:") && n.ends_with("_chunk_loader"))
            .map(str::to_owned);
        if old_l && new_l.is_none() {
            if let Some((_, chunks)) = LOADERS.with_borrow_mut(|m| m.remove(&(dim.clone(), pos))) {
                // Let go in the level's next tick, where the level can be written.
                RELEASED.with_borrow_mut(|r| r.push((dim, pos, chunks)));
            }
        } else if let Some(bid) = new_l {
            LOADERS.with_borrow_mut(|m| {
                // An empty frame filled, or the reverse, keeps its chunks until the next tick.
                m.entry((dim, pos))
                    .or_insert_with(|| (String::new(), Vec::new()))
                    .0 = bid;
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
        let entries: Vec<([i32; 3], String)> = LOADERS.with_borrow(|m| {
            m.iter()
                .filter(|((d, _), _)| d == &dim)
                .map(|((_, p), (bid, _))| (*p, bid.clone()))
                .collect()
        });
        let released =
            RELEASED.with_borrow_mut(|r| r.extract_if(.., |(d, ..)| *d == dim).collect::<Vec<_>>());
        for (_, pos, chunks) in released {
            hold(host, level, pos, &chunks, false);
        }
        for (pos, bid) in entries {
            // Its chunk is still loading: nothing is known of its shaft yet.
            if level.block_state(&*host, pos).is_none() {
                continue;
            }
            let rpm = create_kinetics::own_or_adjacent_rpm(level, pos);
            let want = chunk_load_radius(&bid, rpm)
                .map(|r| loaded_chunks(pos, r))
                .unwrap_or_default();
            let cur = LOADERS.with_borrow(|m| m.get(&(dim.clone(), pos)).map(|l| l.1.clone()));
            let cur = cur.unwrap_or_default();
            if cur == want {
                continue;
            }
            let of = |a: &[[i32; 2]], b: &[[i32; 2]]| -> Vec<[i32; 2]> {
                a.iter().filter(|c| !b.contains(c)).copied().collect()
            };
            hold(host, level, pos, &of(&want, &cur), true);
            hold(host, level, pos, &of(&cur, &want), false);
            LOADERS.with_borrow_mut(|m| {
                if let Some((_, cur)) = m.get_mut(&(dim.clone(), pos)) {
                    *cur = want;
                }
            });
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
        let rpm = create_kinetics::own_or_adjacent_rpm(level, click.pos);
        let msg = match chunk_load_radius(&block_id, rpm) {
            Some(r) => {
                let side = r * 2 + 1;
                format!("Power Loader active: {side}x{side} chunks at {rpm:.1} RPM")
            }
            None => format!("Power Loader idle (needs >= 16 RPM, currently {rpm:.1} RPM)"),
        };
        let _ = player.tell(host, Text::literal(msg));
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
        saved::list(m.iter().map(|((dim, pos), (block, chunks))| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Block", Tag::String(block.as_str().into()));
            let flat = chunks.iter().flatten().copied().collect();
            saved::put(&mut c, "Chunks", Tag::IntArray(flat));
            c
        }))
    });
    mod_api::Compound::from([("Loaders".into(), loaders)])
}

fn read_state(data: &mod_api::Compound) {
    LOADERS.with_borrow_mut(|m| {
        for c in saved::entries(data, "Loaders") {
            if let (Some(place), Some(block)) = (saved::place(c), saved::text(c, "Block")) {
                let chunks = match c.get(&"Chunks".into()) {
                    Some(Tag::IntArray(v)) => v.chunks_exact(2).map(|c| [c[0], c[1]]).collect(),
                    _ => Vec::new(),
                };
                m.insert(place, (block, chunks));
            }
        }
    });
}
