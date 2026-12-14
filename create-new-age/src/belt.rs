//! Energisers over belts and depots (`EnergiserBehaviour`'s `BeltProcessingBehaviour`).
//!
//! Upstream's energiser works the item on the belt segment or depot two below it: an FE item
//! with room is filled (`capacitorMode`), and an item with an energising recipe is held while
//! the energiser's buffer charges it, then converted (or removed). The charge lives with the
//! machine's other state in the world model (`MachineNode::belt_*`), and is mirrored into the
//! block entity's saved data through `ProcessingQuery::host_mut`, as upstream's `sendData`
//! does. The level tick gives a leftover charge back after ten ticks without the belt asking.

#[cfg(not(test))]
use crate::engine::{
    CapacitorAfter, EnergiserEnter, MachineKind, MachineNode, capacitor_after, energiser_enter,
    energiser_needed,
};
#[cfg(not(test))]
use mod_api::{Compound, ItemStack, LevelRef, ServerHost, Tag};

/// Registers the energisers as machines over a belt or depot (`BeltProcessingBehaviour`).
pub fn register() {
    #[cfg(not(test))]
    register_energisers();
}

#[cfg(not(test))]
fn register_energisers() {
    for id in crate::ENERGISERS {
        if let Err(e) = create::api::processing::register_belt_processing(id, process) {
            log::error!("{id}'s belt processing was refused: {e}");
        }
    }
}

/// The charge an Energiser shows in its block entity, as upstream saves it.
#[cfg(not(test))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Mirror {
    charged: u64,
    needed: u64,
    capacitor: bool,
    particles: bool,
}

#[cfg(not(test))]
impl Mirror {
    fn read(node: &MachineNode) -> Self {
        Self {
            charged: node.belt_charged,
            needed: node.belt_needed,
            capacitor: node.belt_capacitor,
            particles: false,
        }
    }

    fn data(self) -> Compound {
        Compound::from([
            (
                "charged".into(),
                Tag::Long(self.charged.min(i64::MAX as u64) as i64),
            ),
            (
                "needed".into(),
                Tag::Long(self.needed.min(i64::MAX as u64) as i64),
            ),
            (
                "capacitorMode".into(),
                Tag::Byte(if self.capacitor { 1 } else { 0 }),
            ),
            (
                "shouldCreateParticles".into(),
                Tag::Byte(if self.particles { 1 } else { 0 }),
            ),
        ])
    }
}

/// Changes the machine node of `dim` at `pos`, if the world has it.
#[cfg(not(test))]
fn with_node<R>(dim: &str, pos: [i32; 3], f: impl FnOnce(&mut MachineNode) -> R) -> Option<R> {
    crate::WORLDS.with_borrow_mut(|worlds| {
        worlds
            .get_mut(dim)
            .and_then(|world| world.nodes.get_mut(&pos))
            .map(f)
    })
}

/// Writes the charge into the Energiser's block entity (`blockEntity.sendData`), and its
/// update tag when `sync`.
#[cfg(not(test))]
fn mirror(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], shown: Mirror, sync: bool) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let _ = entity.merge_data_quiet(host, shown.data());
    if sync {
        let _ = entity.sync(host);
    }
}

#[cfg(not(test))]
fn clear(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3]) {
    with_node(dim, pos, MachineNode::belt_reset);
    mirror(host, level, pos, Mirror::default(), true);
}

/// The energy of an item as an FE item holds it (`EnergyStorage.findForItem`): stored and
/// capacity, if it answers `ITEM_ENERGY` at all.
#[cfg(not(test))]
fn item_energy(host: &mut dyn ServerHost, stack: ItemStack) -> Option<(u64, u64)> {
    use mod_api::{EnergyHandler as _, HostTransaction as _, ITEM_ENERGY};
    let (found, _) = host
        .scratch_stack(stack, |host, _tx, place| -> Result<(u64, u64), ()> {
            let Some(storage) = place.capability(host, &ITEM_ENERGY) else {
                return Ok((0, 0));
            };
            Ok((
                u64::from(storage.amount(host)),
                u64::from(storage.capacity(host)),
            ))
        })
        .ok()?;
    (found.1 > 0).then_some(found)
}

/// Puts up to `max` FE into an item, as `EnergyHelper.moveEnergy` does from the Energiser's
/// storage: how much went, and the charged item.
#[cfg(not(test))]
fn charge_item(host: &mut dyn ServerHost, stack: ItemStack, max: u64) -> Option<(u64, ItemStack)> {
    use mod_api::{EnergyHandler as _, HostTransaction as _, ITEM_ENERGY};
    let (moved, charged) = host
        .scratch_stack(stack, |host, tx, place| -> Result<u64, ()> {
            let Some(storage) = place.capability(host, &ITEM_ENERGY) else {
                return Ok(0);
            };
            let room = u64::from(storage.capacity(host).saturating_sub(storage.amount(host)));
            let want = max.min(room).min(u64::from(u32::MAX)) as u32;
            if want == 0 {
                return Ok(0);
            }
            storage
                .insert(host, tx, want)
                .map(u64::from)
                .map_err(|_| ())
        })
        .ok()?;
    Some((moved, charged?))
}

/// The Energiser's answer for the item on the belt segment or depot below it
/// (`itemEnter` and `itemHeld`).
#[cfg(not(test))]
fn process(
    q: &mut create::api::processing::ProcessingQuery<'_>,
) -> create::api::processing::Process {
    use create::api::processing::Process;

    // Everything is copied out of the query before the server is borrowed.
    let level = q.level();
    let belt_pos = q.pos();
    let machine_pos = q.block_pos();
    let locked = q.locked();
    let item = q.item().clone();
    let dim = level.dimension().id(q.host()).map(str::to_owned);
    let Some(kind) = level
        .block_state(q.host(), machine_pos)
        .and_then(|state| state.block().id(q.host()))
        .and_then(MachineKind::from_block_id)
        .filter(|kind| kind.is_energiser())
    else {
        return Process::Pass;
    };
    let speed = crate::create_kinetics::speed(q.host(), level, machine_pos).unwrap_or(0.0);
    let rate = kind.energiser_rate_at(speed);
    let item_id = item.item().id(q.host()).map(str::to_owned);
    let Some(dim) = dim else {
        return Process::Pass;
    };
    let host = q.host_mut();

    if !locked {
        // `handleReceivedItem`: a standstill passes; an FE item with room is charged, else a
        // single-ingredient recipe is held, else it passes.
        let before = with_node(&dim, machine_pos, |node| Mirror::read(node)).unwrap_or_default();
        let after = match energiser_enter(
            speed,
            item_energy(host, item),
            item_id
                .as_deref()
                .and_then(crate::lookup_energising)
                .map(|(_, cost)| cost),
        ) {
            EnergiserEnter::Pass => return Process::Pass,
            EnergiserEnter::Charge { stored, capacity } => {
                with_node(&dim, machine_pos, |node| {
                    node.belt_charged = stored;
                    node.belt_needed = capacity;
                    node.belt_capacitor = true;
                    node.belt_touch();
                });
                Mirror {
                    charged: stored,
                    needed: capacity,
                    capacitor: true,
                    particles: false,
                }
            }
            EnergiserEnter::Energise { .. } => {
                with_node(&dim, machine_pos, |node| {
                    node.belt_capacitor = false;
                    node.belt_touch();
                });
                with_node(&dim, machine_pos, |node| Mirror::read(node)).unwrap_or_default()
            }
        };
        if after != before {
            mirror(host, level, machine_pos, after, false);
        }
        return Process::Hold;
    }

    if speed == 0.0 {
        return Process::Pass;
    }
    // Every ask keeps the charge alive (`sinceUpdate = 10`).
    with_node(&dim, machine_pos, MachineNode::belt_touch);
    let Some((capacitor, _, available)) = with_node(&dim, machine_pos, |node| {
        (node.belt_capacitor, node.belt_charged, node.stored_fe)
    }) else {
        return Process::Pass;
    };

    if capacitor {
        // `capacitorMode`: move the energiser's FE into the item until it is full.
        let Some((stored, capacity)) = item_energy(host, item.clone()) else {
            clear(host, level, &dim, machine_pos);
            return Process::Pass;
        };
        if stored >= capacity {
            clear(host, level, &dim, machine_pos);
            return Process::Pass;
        }
        let want = rate.min(capacity - stored).min(available);
        if want == 0 {
            return Process::Hold;
        }
        let Some((moved, charged_item)) = charge_item(host, item, want) else {
            return Process::Hold;
        };
        if moved == 0 {
            return Process::Hold;
        }
        let after = capacitor_after(stored, moved, capacity);
        with_node(&dim, machine_pos, |node| {
            node.stored_fe = node.stored_fe.saturating_sub(moved);
            match after {
                CapacitorAfter::Charging { charged, needed } => {
                    node.belt_charged = charged;
                    node.belt_needed = needed;
                    node.belt_touch();
                }
                CapacitorAfter::Full => node.belt_reset(),
            }
        });
        match after {
            CapacitorAfter::Charging { charged, needed } => mirror(
                host,
                level,
                machine_pos,
                Mirror {
                    charged,
                    needed,
                    capacitor: true,
                    particles: false,
                },
                false,
            ),
            CapacitorAfter::Full => mirror(
                host,
                level,
                machine_pos,
                Mirror {
                    particles: true,
                    ..Mirror::default()
                },
                true,
            ),
        }
        // The belt has no way to change its own stack in place, so the charged item goes back
        // as an output: locked, it is offered as held again next tick, and keeps charging. A
        // full item goes back too: dropping it would lose the energy just moved into it.
        return Process::convert(None, vec![charged_item]);
    }

    // Recipe mode: charge the energiser's buffer until the item's cost is paid, then convert
    // it (`handleProcessingOnItem` with the rolled results).
    let Some((out_id, cost)) = item_id.as_deref().and_then(crate::lookup_energising) else {
        return Process::Pass;
    };
    let needed = energiser_needed(item.count(), cost);
    let charged = with_node(&dim, machine_pos, |node| {
        node.belt_needed = needed;
        node.belt_capacitor = false;
        node.belt_touch();
        node.belt_extract(rate);
        node.belt_charged
    })
    .unwrap_or(0);
    if charged < needed {
        mirror(
            host,
            level,
            machine_pos,
            Mirror {
                charged,
                needed,
                capacitor: false,
                particles: false,
            },
            false,
        );
        return Process::Hold;
    }
    with_node(&dim, machine_pos, |node| {
        let excess = node.belt_charged.saturating_sub(needed);
        let cap = node.kind.energy_capacity() + node.extra_energy_cap;
        node.stored_fe = node.stored_fe.saturating_add(excess).min(cap);
        node.belt_reset();
    });
    mirror(
        host,
        level,
        machine_pos,
        Mirror {
            particles: true,
            ..Mirror::default()
        },
        true,
    );
    level.play_sound(
        host,
        "minecraft:entity.ender_eye.death",
        crate::center(belt_pos),
        mod_api::SoundSource::Blocks,
        0.3,
        2.0,
        None,
    );
    match crate::make_stack(&*host, &out_id, item.count()) {
        Some(stack) => Process::convert(None, vec![stack]),
        None => Process::Remove,
    }
}
