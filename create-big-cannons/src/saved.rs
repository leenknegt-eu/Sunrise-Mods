// Copied from shared/saved.rs by tools/sync_shared.py: edit it there.
//! The mod's machine state, saved with the world in one attachment on the overworld.
//!
//! It is read in the overworld's first tick and written at the end of an overworld tick: the one
//! after a player changed something (`changed`), or every 100 ticks while machines only run
//! (`running`), which bounds what a crash loses.
#![allow(dead_code)]

use mod_api::{
    AttachmentCodec, AttachmentDescriptor, AttachmentKey, Compound, Holder, Registrar, ServerHost,
    Tag,
};
use std::cell::Cell;
use std::sync::OnceLock;

const OVERWORLD: &str = "minecraft:overworld";
const INTERVAL: i64 = 100;

static KEY: OnceLock<AttachmentKey<Compound>> = OnceLock::new();

thread_local! {
    static LOADED: Cell<bool> = const { Cell::new(false) };
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    static RUNNING: Cell<bool> = const { Cell::new(false) };
}

pub fn register(r: &mut dyn Registrar, id: &'static str) {
    let descriptor = AttachmentDescriptor::new(id, Compound::new).serialize(AttachmentCodec {
        encode: |data| Ok(data.clone()),
        decode: |data| Ok(data.clone()),
    });
    if let Ok(key) = r.register_attachment_type(descriptor) {
        let _ = KEY.set(key);
    }
}

pub fn changed() {
    CHANGED.set(true);
}

pub fn running() {
    RUNNING.set(true);
}

/// The world closed: the next one is read again.
pub fn forget() {
    LOADED.set(false);
    CHANGED.set(false);
    RUNNING.set(false);
}

/// Reads the state once, before a level's machines tick.
pub fn load(host: &mut dyn ServerHost, dim: &str, read: impl FnOnce(&Compound)) {
    if LOADED.get() || dim != OVERWORLD {
        return;
    }
    let Some(key) = KEY.get() else {
        return;
    };
    // Unreadable now: the next tick asks again, and nothing is written over it before.
    if let Ok(()) = key.get_existing(host, Holder::Level, |data| {
        if let Some(data) = data {
            read(data);
        }
    }) {
        LOADED.set(true);
    }
}

/// Writes the state when it is due.
pub fn flush(host: &mut dyn ServerHost, dim: &str, now: i64, write: impl FnOnce() -> Compound) {
    let due = CHANGED.get() || (RUNNING.get() && now % INTERVAL == 0);
    if !due || !LOADED.get() || dim != OVERWORLD {
        return;
    }
    if let Some(key) = KEY.get()
        && key.set(host, Holder::Level, write()).is_ok()
    {
        CHANGED.set(false);
        RUNNING.set(false);
    }
}

/// A compound naming a block.
pub fn at(dim: &str, pos: [i32; 3]) -> Compound {
    Compound::from([
        ("Dim".into(), Tag::String(dim.into())),
        ("Pos".into(), Tag::IntArray(pos.to_vec())),
    ])
}

/// The block a compound names.
pub fn place(c: &Compound) -> Option<(String, [i32; 3])> {
    Some((text(c, "Dim")?, position(c, "Pos")?))
}

pub fn position(c: &Compound, key: &str) -> Option<[i32; 3]> {
    match c.get(&key.into()) {
        Some(Tag::IntArray(v)) => v.as_slice().try_into().ok(),
        _ => None,
    }
}

pub fn put(c: &mut Compound, key: &str, tag: Tag) {
    c.insert(key.into(), tag);
}

pub fn text(c: &Compound, key: &str) -> Option<String> {
    match c.get(&key.into()) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// An int, or 0.
pub fn int(c: &Compound, key: &str) -> i32 {
    match c.get(&key.into()) {
        Some(Tag::Int(v)) => *v,
        _ => 0,
    }
}

/// A long, or 0.
pub fn long(c: &Compound, key: &str) -> i64 {
    match c.get(&key.into()) {
        Some(Tag::Long(v)) => *v,
        _ => 0,
    }
}

pub fn list(entries: impl Iterator<Item = Compound>) -> Tag {
    Tag::List(entries.map(Tag::Compound).collect())
}

pub fn entries<'a>(c: &'a Compound, key: &str) -> Vec<&'a Compound> {
    match c.get(&key.into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::Compound(c) => Some(c),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_block_and_its_values_read_back() {
        let mut c = at("minecraft:the_nether", [1, -2, 3]);
        put(&mut c, "Fe", Tag::Long(1 << 40));
        let data = Compound::from([("Nodes".into(), list([c].into_iter()))]);
        let read = entries(&data, "Nodes");
        assert_eq!(
            place(read[0]),
            Some(("minecraft:the_nether".into(), [1, -2, 3]))
        );
        assert_eq!((long(read[0], "Fe"), int(read[0], "Fe")), (1 << 40, 0));
    }
}
