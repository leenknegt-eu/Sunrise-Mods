//! Stable handles for the nodes and wires of a network.
//!
//! Upstream holds Java objects in hash sets, so a node keeps its identity when
//! it moves from one network to another and removing one never invalidates the
//! wires that name it. Rust indices would shift on removal and restart at zero
//! for every network, so entries get ids from one process-wide counter: a
//! handle is unique across every network and stays valid until its own entry is
//! removed.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_ID: AtomicUsize = AtomicUsize::new(0);

/// A slot arena handing out process-wide unique ids.
#[derive(Clone, Debug)]
pub struct Arena<T> {
    slots: BTreeMap<usize, T>,
    live: usize,
}

impl<T> Default for Arena<T> {
    fn default() -> Self {
        Self {
            slots: BTreeMap::new(),
            live: 0,
        }
    }
}

impl<T> Arena<T> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, value: T) -> usize {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        self.insert_with_id(id, value);
        id
    }

    /// Puts `value` at an existing id, as a merge moving an entry keeps it.
    pub fn insert_with_id(&mut self, id: usize, value: T) {
        if self.slots.insert(id, value).is_none() {
            self.live += 1;
        }
    }

    pub fn get(&self, id: usize) -> Option<&T> {
        self.slots.get(&id)
    }

    pub fn get_mut(&mut self, id: usize) -> Option<&mut T> {
        self.slots.get_mut(&id)
    }

    pub fn contains(&self, id: usize) -> bool {
        self.slots.contains_key(&id)
    }

    pub fn remove(&mut self, id: usize) -> Option<T> {
        let value = self.slots.remove(&id);
        if value.is_some() {
            self.live -= 1;
        }
        value
    }

    pub fn len(&self) -> usize {
        self.live
    }

    pub fn is_empty(&self) -> bool {
        self.live == 0
    }

    pub fn clear(&mut self) {
        self.slots.clear();
        self.live = 0;
    }

    /// Live entries in id order (ids grow with insertion, so that is
    /// insertion order).
    pub fn iter(&self) -> impl Iterator<Item = (usize, &T)> {
        self.slots.iter().map(|(id, value)| (*id, value))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (usize, &mut T)> {
        self.slots.iter_mut().map(|(id, value)| (*id, value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_stay_stable_across_removals() {
        let mut arena = Arena::new();
        let a = arena.insert("a");
        let b = arena.insert("b");
        let c = arena.insert("c");
        assert_eq!(arena.remove(b), Some("b"));
        assert_eq!(arena.get(a), Some(&"a"));
        assert_eq!(arena.get(c), Some(&"c"));
        assert_eq!(arena.get(b), None);
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn a_removed_slot_is_never_reused() {
        let mut arena = Arena::new();
        let a = arena.insert(1);
        arena.remove(a);
        let b = arena.insert(2);
        assert_ne!(a, b);
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.get(b), Some(&2));
    }

    #[test]
    fn two_arenas_never_share_a_handle() {
        let mut first = Arena::new();
        let mut second = Arena::new();
        let a = first.insert(1);
        let b = second.insert(2);
        assert_ne!(a, b);
    }

    #[test]
    fn an_entry_moves_at_its_own_id() {
        let mut from = Arena::new();
        let id = from.insert(7);
        let mut to = Arena::new();
        to.insert_with_id(id, from.remove(id).unwrap());
        assert_eq!(to.get(id), Some(&7));
    }
}
