//! Bridge from the SDK's scoped block-entity views to the port's local tick data.
//!
//! The SDK lends a block entity through `with_view` and the Host through `host()`, never both
//! at once. The port's tick bodies were written against one mutable view holding `items`,
//! `nbt` and `data`; these helpers read that state under one loan and write it back under
//! another, so the bodies keep working on locals in between.
use mod_api::*;

/// One block entity's state as the port's tick bodies work on it locally.
pub struct EntityData {
    pub pos: [i32; 3],
    pub state: BlockState,
    pub items: Vec<Option<ItemStack>>,
    pub nbt: Compound,
    pub data: Vec<i32>,
    saved_nbt: Compound,
    slots: usize,
}

/// Keys the engine owns: never written through `set_nbt` (the item slots are written as slots).
const ENGINE_KEYS: [&str; 5] = ["Items", "id", "x", "y", "z"];

impl EntityData {
    /// Read a server scope's subject under one view loan.
    pub fn read_scope(subject: &mut BlockEntityScope<'_>, slots: usize) -> Option<Self> {
        subject.with_view(|view| {
            let items = (0..slots as u32)
                .map(|i| view.item_slot(i).and_then(|s| s.to_owned()))
                .collect();
            Self {
                pos: view.position(),
                state: view.state(),
                items,
                nbt: view.nbt().clone(),
                saved_nbt: view.nbt().clone(),
                data: view.data_slots().to_vec(),
                slots,
            }
        })
    }

    /// Read the server tick's subject under one view loan.
    pub fn read_tick(event: &mut BlockEntityTickEvent<'_>, slots: usize) -> Option<Self> {
        Self::read_scope(&mut event.subject, slots)
    }

    /// Read the client tick's subject (the client copy is read-only).
    pub fn read_client_tick(
        event: &mut BlockEntityClientTickEvent<'_>,
        slots: usize,
    ) -> Option<Self> {
        event.subject.with_view(|view| {
            let items = (0..slots as u32)
                .map(|i| view.copy_item_slot(i))
                .collect();
            Self {
                pos: view.position(),
                state: view.state(),
                items,
                nbt: view.nbt().clone(),
                saved_nbt: view.nbt().clone(),
                data: view.data_slots().to_vec(),
                slots,
            }
        })
    }

    /// Write the changed slots, data slots and NBT fields back under one view loan.
    /// Returns the subject's handle, for a sync after the loan.
    pub fn write_scope(
        subject: &mut BlockEntityScope<'_>,
        entity: &EntityData,
    ) -> Option<BlockEntityRef> {
        subject.with_view(|mut view| {
            for i in 0..entity.slots as u32 {
                let wanted = entity.items.get(i as usize).cloned().flatten();
                if view.item_slot(i).and_then(|s| s.to_owned()) != wanted {
                    let _ = view.set_item_slot(i, wanted);
                }
            }
            if view.data_slots() != entity.data.as_slice() {
                view.set_data_slots(&entity.data);
            }
            for key in entity.nbt.keys() {
                if ENGINE_KEYS.contains(&key.to_string_lossy().as_str()) {
                    continue;
                }
                let new = entity.nbt.get(key);
                if new != entity.saved_nbt.get(key) {
                    view.set_nbt(key.clone(), new.cloned());
                }
            }
            for key in entity.saved_nbt.keys() {
                if !entity.nbt.contains_key(key) {
                    view.set_nbt(key.clone(), None);
                }
            }
            view.handle()
        })
    }

    /// Write a server tick's subject back.
    pub fn write_tick(
        event: &mut BlockEntityTickEvent<'_>,
        entity: &EntityData,
    ) -> Option<BlockEntityRef> {
        Self::write_scope(&mut event.subject, entity)
    }
}
