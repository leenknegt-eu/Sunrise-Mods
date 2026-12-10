//! Runtime state of the walkway and handrail block entities, keyed by level and position.
//!
//! Upstream keeps these fields on the Java block entity itself; a Sunrise mod block entity
//! keeps its saved data as NBT, so this table holds the live fields between ticks, fills
//! from NBT on load and writes back on save. Dropped with the block entity.

use crate::blocks::WalkInfo;
use mod_api::{BlockState, DimensionKey};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// One entity riding a walkway, upstream's `TransportedEntityInfo`.
#[derive(Clone, Copy, Debug)]
pub struct Passenger {
    pub ticks_since_last_collision: i32,
    pub last_collided_pos: [i32; 3],
    pub last_collided_state: BlockState,
    pub last_collided_walk: WalkInfo,
}

impl Passenger {
    pub fn new(pos: [i32; 3], state: BlockState, walk: WalkInfo) -> Self {
        Self {
            ticks_since_last_collision: 0,
            last_collided_pos: pos,
            last_collided_state: state,
            last_collided_walk: walk,
        }
    }

    pub fn refresh(&mut self, pos: [i32; 3], state: BlockState, walk: WalkInfo) {
        self.ticks_since_last_collision = 0;
        self.last_collided_pos = pos;
        self.last_collided_state = state;
        self.last_collided_walk = walk;
    }

    pub fn tick(&mut self) {
        self.ticks_since_last_collision += 1;
    }
}

/// Upstream's `WalkwayBlockEntity` fields.
#[derive(Clone, Debug, Default)]
pub struct WalkwayState {
    pub controller: Option<[i32; 3]>,
    pub length: i32,
    pub width: i32,
    pub visual_progress: f32,
    pub color: Option<String>,
    pub width_reference: [i32; 3],
    pub update_count: i32,
    pub passengers: HashMap<u32, Passenger>,
}

/// Upstream's `HandrailBlockEntity` fields.
#[derive(Clone, Debug)]
pub struct HandrailState {
    pub width: i32,
    pub propagate_break: bool,
    pub color: Option<String>,
}

impl Default for HandrailState {
    fn default() -> Self {
        Self {
            width: 1,
            propagate_break: true,
            color: None,
        }
    }
}

type Key = (DimensionKey, [i32; 3]);

fn walkways() -> &'static Mutex<HashMap<Key, WalkwayState>> {
    static MAP: OnceLock<Mutex<HashMap<Key, WalkwayState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn handrails() -> &'static Mutex<HashMap<Key, HandrailState>> {
    static MAP: OnceLock<Mutex<HashMap<Key, HandrailState>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in an earlier callback must not turn every later read into a panic.
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Reads a walkway's state, inserting the default when absent.
pub fn with_walkway<R>(dimension: DimensionKey, pos: [i32; 3], f: impl FnOnce(&mut WalkwayState) -> R) -> R {
    let mut map = lock(walkways());
    let state = map
        .entry((dimension, pos))
        .or_insert_with(|| WalkwayState {
            width: 1,
            width_reference: pos,
            ..WalkwayState::default()
        });
    f(state)
}

/// Reads a walkway's state without inserting.
pub fn walkway<R>(dimension: DimensionKey, pos: [i32; 3], f: impl FnOnce(&WalkwayState) -> R) -> Option<R> {
    let map = lock(walkways());
    map.get(&(dimension, pos)).map(f)
}

/// Replaces a walkway's state from saved data.
pub fn set_walkway(dimension: DimensionKey, pos: [i32; 3], state: WalkwayState) {
    lock(walkways()).insert((dimension, pos), state);
}

pub fn remove_walkway(dimension: DimensionKey, pos: [i32; 3]) {
    lock(walkways()).remove(&(dimension, pos));
}

/// Removes every dimension's walkway and handrail entry at `pos`, for callbacks that carry
/// no dimension.
pub fn remove_everywhere(pos: [i32; 3]) {
    lock(walkways()).retain(|(_, p), _| *p != pos);
    lock(handrails()).retain(|(_, p), _| *p != pos);
}

/// Drops every entry of a dimension (a level unloading).
/// Drops every entry (server stopping).
pub fn clear_all() {
    lock(walkways()).clear();
    lock(handrails()).clear();
}

/// Reads a handrail's state, inserting the default when absent.
pub fn with_handrail<R>(dimension: DimensionKey, pos: [i32; 3], f: impl FnOnce(&mut HandrailState) -> R) -> R {
    let mut map = lock(handrails());
    let state = map
        .entry((dimension, pos))
        .or_insert_with(HandrailState::default);
    f(state)
}

/// Reads a handrail's state without inserting.
pub fn handrail<R>(dimension: DimensionKey, pos: [i32; 3], f: impl FnOnce(&HandrailState) -> R) -> Option<R> {
    let map = lock(handrails());
    map.get(&(dimension, pos)).map(f)
}

pub fn set_handrail(dimension: DimensionKey, pos: [i32; 3], state: HandrailState) {
    lock(handrails()).insert((dimension, pos), state);
}

pub fn remove_handrail(dimension: DimensionKey, pos: [i32; 3]) {
    lock(handrails()).remove(&(dimension, pos));
}
