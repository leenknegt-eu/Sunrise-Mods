use core::ops::ControlFlow;
use mod_api::{LevelRef, Registrar, ServerHost, TicketController, TicketOwner, TicketValidation};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, OnceLock};

type Chunks = BTreeSet<[i32; 2]>;

static TICKETS: OnceLock<TicketController> = OnceLock::new();
const OWNER_POS: [i32; 3] = [0; 3];

thread_local! {
    static REQUESTED: RefCell<HashMap<LevelRef, Chunks>> = RefCell::new(HashMap::new());
}

pub fn register(registrar: &mut dyn Registrar) {
    let validator = |_: &mut dyn ServerHost, _: LevelRef, tickets: &mut dyn TicketValidation| {
        tickets.remove_block_tickets(OWNER_POS);
    };
    let _ = TICKETS
        .set(registrar.register_ticket_controller("moving_loaders", Some(Arc::new(validator))));
    #[cfg(not(test))]
    {
        use create::api::contraptions::{self, MovementEvent};

        const BRASS: &str = "create_power_loader:brass_chunk_loader";
        contraptions::register_movement_behaviour(registrar, BRASS, |_, actor, event| {
            if event == MovementEvent::Tick {
                REQUESTED.with_borrow_mut(|requested| {
                    request_chunks(requested.entry(actor.level).or_default(), actor.position);
                });
            }
        })
        .expect("valid brass chunk loader block id");
        contraptions::controlled(registrar, BRASS).expect("valid brass chunk loader item id");
    }
}

fn request_chunks(requested: &mut Chunks, position: [f64; 3]) {
    let block = position.map(|axis| axis.floor() as i32);
    requested.extend(crate::engine::loaded_chunks(block, 1));
}

pub fn forget() {
    REQUESTED.with_borrow_mut(HashMap::clear);
}

/// Union the requests from this tick before changing tickets. Missing callbacks (for example on
/// disassembly or unload) expire naturally; overlapping loaders cannot release each other's chunks.
pub fn finish_tick(host: &mut dyn ServerHost, world_running: bool) {
    let mut requested = REQUESTED.with_borrow_mut(std::mem::take);
    let Some(&controller) = TICKETS.get().filter(|_| world_running) else {
        return;
    };
    let mut levels = Vec::new();
    let _ = host.levels().visit_levels(&mut |level| {
        levels.push(level);
        ControlFlow::Continue(())
    });
    let owner = TicketOwner::Block(OWNER_POS);
    for level in levels {
        let wanted = requested.remove(&level).unwrap_or_default();
        let mut held = Chunks::new();
        if level
            .visit_mod_forced_chunks(host, controller, &mut |ticket_owner, chunk, natural| {
                if ticket_owner == owner && !natural {
                    held.insert(chunk);
                }
                ControlFlow::Continue(())
            })
            .is_err()
        {
            continue;
        }
        reconcile(&held, &wanted, |position, forced| {
            if let Some(chunk) = level.chunk_ref(host, position) {
                chunk.set_mod_forced(host, controller, owner, forced, false);
            }
        });
    }
}

fn reconcile(held: &Chunks, wanted: &Chunks, mut set_forced: impl FnMut([i32; 2], bool)) {
    for &chunk in wanted.difference(held) {
        set_forced(chunk, true);
    }
    for &chunk in held.difference(wanted) {
        set_forced(chunk, false);
    }
}

#[test]
fn moving_loaders_share_tickets_and_release_stale_chunks() {
    let mut held = Chunks::new();
    let mut wanted = Chunks::new();
    request_chunks(&mut held, [-0.5, 64.0, 0.5]);
    request_chunks(&mut wanted, [0.5, 64.0, 0.5]);
    assert_eq!(held.len(), 9);
    let mut changes = Vec::new();
    reconcile(&held, &wanted, |chunk, forced| {
        changes.push((chunk, forced))
    });
    assert_eq!(
        changes,
        vec![
            ([1, -1], true),
            ([1, 0], true),
            ([1, 1], true),
            ([-2, -1], false),
            ([-2, 0], false),
            ([-2, 1], false),
        ]
    );

    request_chunks(&mut wanted, [-0.5, 64.0, 0.5]);
    assert_eq!(wanted.len(), 12);
    let mut released = Chunks::new();
    reconcile(&wanted, &Chunks::new(), |chunk, forced| {
        assert!(!forced);
        released.insert(chunk);
    });
    assert_eq!(released, wanted);
}
