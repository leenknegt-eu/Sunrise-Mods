//! Experience the port's earlier versions kept beside the block entities.
//!
//! Up to 2.5.4-sunrise.1 a machine's experience was in the world's `machines.nbt` and copied to
//! and from its tank each tick. Now the tank alone holds it. An entry of an old world is given to
//! its machine once, the first time that ticks; entries of machines not loaded since stay saved.

use crate::saved;
use mod_api::{Compound, Tag};
use std::cell::RefCell;
use std::collections::HashMap;

/// No machine held more.
const CAP: u32 = 8000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    amount: u32,
    /// What the tank held when the two were last made equal; `None` in the oldest worlds.
    synced: Option<u32>,
}

impl Entry {
    /// The machine's experience, its tank holding `tank` now: what pipes changed counts, and so
    /// does what the machine had spent or taken in and not yet written to its tank.
    fn settle(self, tank: u32) -> u32 {
        let synced = self.synced.unwrap_or(tank);
        (self.amount + tank.saturating_sub(synced))
            .saturating_sub(synced.saturating_sub(tank))
            .min(CAP)
    }
}

thread_local! {
    static ENTRIES: RefCell<HashMap<(String, [i32; 3]), Entry>> = RefCell::new(HashMap::new());
}

/// The experience of the machine at `pos`, if an old world still has an entry for it. `fresh` is
/// a block entity the game made new, whose tank says nothing of what the old one held.
pub fn take(dim: &str, pos: [i32; 3], tank: u32, fresh: bool) -> Option<u32> {
    ENTRIES.with_borrow_mut(|entries| {
        if entries.is_empty() {
            return None;
        }
        let entry = entries.remove(&(dim.to_owned(), pos))?;
        Some(if fresh && tank == 0 { entry.amount } else { entry.settle(tank) })
    })
}

/// The machines of a chunk still to be given their experience.
pub fn in_chunk(dim: &str, chunk: [i32; 2]) -> Vec<[i32; 3]> {
    ENTRIES.with_borrow(|entries| {
        entries
            .keys()
            .filter(|(at, [x, _, z])| at == dim && [x >> 4, z >> 4] == chunk)
            .map(|(_, pos)| *pos)
            .collect()
    })
}

/// The block at `pos` changed before its machine ticked.
pub fn forget_at(dim: &str, pos: [i32; 3]) {
    ENTRIES.with_borrow_mut(|entries| {
        if !entries.is_empty() {
            entries.remove(&(dim.to_owned(), pos));
        }
    });
}

pub fn clear() {
    ENTRIES.with_borrow_mut(HashMap::clear);
}

pub fn write() -> Compound {
    let tanks = ENTRIES.with_borrow(|entries| {
        saved::list(entries.iter().map(|((dim, pos), entry)| {
            let mut c = saved::at(dim, *pos);
            saved::put(&mut c, "Amount", Tag::Int(entry.amount as i32));
            if let Some(synced) = entry.synced {
                saved::put(&mut c, "Synced", Tag::Int(synced as i32));
            }
            c
        }))
    });
    Compound::from([("Tanks".into(), tanks)])
}

pub fn read(data: &Compound) {
    let clamp = |amount: i32| (amount.max(0) as u32).min(CAP);
    ENTRIES.with_borrow_mut(|entries| {
        entries.clear();
        for c in saved::entries(data, "Tanks") {
            let Some(place) = saved::place(c) else {
                continue;
            };
            let entry = Entry {
                amount: clamp(saved::int(c, "Amount")),
                synced: match c.get(&"Synced".into()) {
                    Some(Tag::Int(synced)) => Some(clamp(*synced)),
                    _ => None,
                },
            };
            entries.insert(place, entry);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIM: &str = "minecraft:overworld";

    fn world(tanks: &[([i32; 3], i32, Option<i32>)]) -> Compound {
        let entries = tanks.iter().map(|(pos, amount, synced)| {
            let mut entry = saved::at(DIM, *pos);
            saved::put(&mut entry, "Amount", Tag::Int(*amount));
            if let Some(synced) = synced {
                saved::put(&mut entry, "Synced", Tag::Int(*synced));
            }
            entry
        });
        Compound::from([("Tanks".into(), saved::list(entries))])
    }

    #[test]
    fn a_machine_gets_its_old_worlds_experience_once() {
        let (at, spent, dear) = ([0, 64, 0], [1, 64, 0], [2, 64, 0]);
        // No `Synced`: the machine's own amount wins, whatever its tank held.
        read(&world(&[(at, 1000, None), (spent, 400, None), (dear, 850, Some(850))]));
        // Machines nobody was near are still there after another save.
        read(&write());
        assert_eq!(take(DIM, at, 0, false), Some(1000));
        assert_eq!(take(DIM, at, 0, false), None, "once");
        assert_eq!(take(DIM, spent, 700, false), Some(400));
        assert_eq!(take(DIM, dear, 850, false), Some(850), "not doubled");
        assert_eq!(saved::entries(&write(), "Tanks").len(), 0);
        clear();
    }

    #[test]
    fn what_pipes_and_the_machine_changed_since_both_count() {
        let (filled, drained, paid) = ([0, 0, 0], [1, 0, 0], [2, 0, 0]);
        read(&world(&[
            (filled, 700, Some(700)),
            (drained, 850, Some(850)),
            (paid, 1700, Some(700)),
        ]));
        assert_eq!(take(DIM, filled, 850, false), Some(850));
        assert_eq!(take(DIM, drained, 700, false), Some(700));
        assert_eq!(take(DIM, paid, 700, false), Some(1700));
        clear();
    }

    #[test]
    fn a_machine_whose_block_entity_is_new_keeps_its_experience() {
        let at = [0, 0, 0];
        read(&world(&[(at, 700, Some(700))]));
        assert_eq!(take(DIM, at, 0, true), Some(700));
        read(&world(&[(at, 700, Some(700))]));
        assert_eq!(take(DIM, at, 0, false), Some(0), "a pipe had emptied it");
        read(&world(&[(at, 700, Some(700))]));
        assert_eq!(in_chunk(DIM, [0, 0]), [at]);
        assert!(in_chunk(DIM, [0, -1]).is_empty() && in_chunk("a:b", [0, 0]).is_empty());
        forget_at(DIM, at);
        assert_eq!(take(DIM, at, 0, false), None);
        read(&world(&[(at, -5, None)]));
        assert_eq!(take(DIM, at, 0, false), Some(0));
        clear();
    }
}
