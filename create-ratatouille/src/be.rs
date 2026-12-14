//! Bridge from the SDK's scoped block-entity views to a tick body's local data.
//!
//! `with_view` lends the resident storage under one loan; a tick body reads what it needs,
//! works on locals, and writes the changed fields back under another loan.

use mod_api::*;

/// One block entity's state as a tick body works on it locally.
pub struct TickData {
    pub pos: [i32; 3],
    pub state: BlockState,
    pub items: Vec<Option<ItemStack>>,
    pub nbt: Compound,
    saved_nbt: Compound,
}

/// Keys the engine owns: never written through `set_nbt` (item slots are written as slots).
const ENGINE_KEYS: [&str; 5] = ["Items", "id", "x", "y", "z"];

impl TickData {
    /// Read the server tick's subject under one view loan.
    pub fn read_tick(event: &mut BlockEntityTickEvent<'_>, slots: usize) -> Option<Self> {
        event.subject.with_view(|view| {
            let items = (0..slots as u32)
                .map(|i| view.item_slot(i).and_then(|s| s.to_owned()))
                .collect();
            Self {
                pos: view.position(),
                state: view.state(),
                items,
                nbt: view.nbt().clone(),
                saved_nbt: view.nbt().clone(),
            }
        })
    }

    /// Write changed item slots and NBT fields back under one view loan, mark the entity
    /// changed, and return its handle for a sync after the loan.
    pub fn write_tick(
        event: &mut BlockEntityTickEvent<'_>,
        entity: &TickData,
    ) -> Option<BlockEntityRef> {
        let (handle, changed) = event.subject.with_view(|mut view| {
            let mut changed = false;
            for (i, wanted) in entity.items.iter().enumerate() {
                let slot = i as u32;
                if view.item_slot(slot).and_then(|s| s.to_owned()) != *wanted {
                    changed |= view.set_item_slot(slot, wanted.clone()).unwrap_or(false);
                }
            }
            for (key, new) in nbt_writes(&entity.nbt, &entity.saved_nbt) {
                changed |= view.set_nbt(key, new);
            }
            (view.handle(), changed)
        })?;
        if changed {
            // The view never marks the chunk unsaved itself.
            let _ = handle.set_changed(event.subject.host());
        }
        Some(handle)
    }
}

/// The saved fields a tick writes: changed values in `nbt`'s order, then the keys `saved`
/// has and `nbt` lost, as `None` to remove them. The engine's identity fields are its own.
fn nbt_writes(nbt: &Compound, saved: &Compound) -> Vec<(JavaString, Option<Tag>)> {
    let engine_owned = |key: &JavaString| ENGINE_KEYS.contains(&key.to_string_lossy().as_str());
    let mut writes = Vec::new();
    for key in nbt.keys() {
        if engine_owned(key) {
            continue;
        }
        let new = nbt.get(key);
        if new != saved.get(key) {
            writes.push((key.clone(), new.cloned()));
        }
    }
    for key in saved.keys() {
        if !engine_owned(key) && !nbt.contains_key(key) {
            writes.push((key.clone(), None));
        }
    }
    writes
}

/// An `int` from a compound, 0 when absent or another type.
pub fn int(nbt: &Compound, key: &str) -> i32 {
    match nbt.get(&key.into()) {
        Some(Tag::Int(value)) => *value,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_reads_only_ints() {
        let mut nbt = Compound::new();
        assert_eq!(int(&nbt, "Timer"), 0);
        nbt.insert("Timer".into(), Tag::Int(7));
        assert_eq!(int(&nbt, "Timer"), 7);
        nbt.insert("Timer".into(), Tag::Short(7));
        assert_eq!(int(&nbt, "Timer"), 0);
    }

    #[test]
    fn nbt_writes_are_the_changed_and_removed_fields_only() {
        let mut saved = Compound::new();
        saved.insert("Timer".into(), Tag::Int(7));
        saved.insert("Keep".into(), Tag::Int(1));
        saved.insert("Gone".into(), Tag::Int(2));
        saved.insert("id".into(), Tag::String("ratatouille:thresher".into()));
        let mut nbt = saved.clone();
        nbt.insert("Timer".into(), Tag::Int(3));
        nbt.remove(&"Gone".into());
        nbt.remove(&"id".into());
        let mut writes = nbt_writes(&nbt, &saved);
        writes.sort_by_key(|(key, _)| key.to_string_lossy());
        assert_eq!(
            writes,
            vec![("Gone".into(), None), ("Timer".into(), Some(Tag::Int(3))),]
        );
        assert!(nbt_writes(&saved, &saved).is_empty());
    }
}
