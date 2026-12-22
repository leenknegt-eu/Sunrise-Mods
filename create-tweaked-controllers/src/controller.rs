//! The tweaked linked controller item, and the frequency data it carries.
//!
//! Upstream stores its 50 frequency slots in a data component of its own,
//! `create_tweaked_controllers:tweaked_controller_items`, holding an
//! `ItemContainerContents`. The SDK has no way for a mod to register a data
//! component type, so the same value is kept under the same key inside
//! `minecraft:custom_data`, which is what other ports do with mod-owned item
//! data. The encoded value is upstream's: a list of `{slot, item}` entries.

use mod_api::{
    Compound, Component, Hand, Host, HostBlockStates, HostSide, InteractionResult, ItemPart, ItemStack,
    JavaString, OnItemUseFirstEvent, Tag, UseItemEvent,
};

/// Upstream `TweakedLinkedControllerItem.FREQUENCY_SLOTS`: the 50 item slots,
/// two per frequency (a button or an axis).
pub const FREQUENCY_SLOTS: usize = 50;

/// The item's item id.
pub const ITEM: &str = "create_tweaked_controllers:tweaked_linked_controller";

/// Upstream's data component key, kept inside `minecraft:custom_data`.
pub const ITEMS_KEY: &str = "create_tweaked_controllers:tweaked_controller_items";

/// The most slots `ItemContainerContents` accepts (`sizeLimitedListOf(256)`).
const MAX_SLOTS: usize = 256;

/// `minecraft:custom_data` as a whole compound, so a write keeps other entries.
#[derive(Clone, Copy)]
pub(crate) struct CustomData;

impl Component for CustomData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(compound) => Some(compound.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

/// Upstream's `ItemContainerContents`: a size and the non-empty slots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ControllerData {
    /// Slot `i` holds the stack at `slots[i]`; the length is the contents' size.
    pub slots: Vec<Option<ItemStack>>,
}

impl ControllerData {
    /// `ItemContainerContents.fromItems`: the size is the list's length.
    pub fn from_handler(handler: &[Option<ItemStack>]) -> Self {
        let mut slots = handler.to_vec();
        while slots.last().is_some_and(|slot| slot.is_none()) {
            slots.pop();
        }
        Self { slots }
    }

    /// `ItemHelper.fillItemStackHandler`: a 50-slot handler filled by slot index.
    pub fn to_handler(&self) -> Vec<Option<ItemStack>> {
        let mut handler = vec![None; FREQUENCY_SLOTS];
        for (index, stack) in self.slots.iter().enumerate().take(FREQUENCY_SLOTS) {
            if let Some(stack) = stack {
                handler[index] = Some(stack.clone());
            }
        }
        handler
    }

    /// `ItemContainerContents.CODEC`'s decode: a list of `{slot, item}`. The
    /// whole value is empty when any entry is malformed, as a failed codec
    /// decode leaves the component absent: a negative or repeated slot, a slot
    /// past 255, or an item that does not resolve.
    pub fn decode(host: &dyn Host, tag: Option<&Tag>) -> Self {
        let Some(Tag::List(entries)) = tag else {
            return Self::default();
        };
        let mut slots: Vec<Option<ItemStack>> = Vec::new();
        for entry in entries {
            let Tag::Compound(entry) = entry else {
                return Self::default();
            };
            let Some(Tag::Int(index)) = entry.get(&"slot".into()) else {
                return Self::default();
            };
            let Some(item) = entry.get(&"item".into()) else {
                return Self::default();
            };
            let Tag::Compound(item) = item else {
                return Self::default();
            };
            // `ItemStack.OPTIONAL_CODEC` reads an empty compound as the empty stack.
            if item.is_empty() {
                continue;
            }
            let Some(stack) = ItemStack::from_nbt(host, item) else {
                return Self::default();
            };
            let Ok(index) = usize::try_from(*index) else {
                return Self::default();
            };
            if index >= MAX_SLOTS || slots.get(index).is_some_and(Option::is_some) {
                return Self::default();
            }
            if index >= slots.len() {
                slots.resize(index + 1, None);
            }
            slots[index] = Some(stack);
        }
        Self { slots }
    }

    /// `ItemContainerContents.CODEC`'s encode: only the non-empty slots, in
    /// slot order.
    pub fn encode(&self, host: &dyn Host) -> Tag {
        let mut entries = Vec::new();
        for (index, stack) in self.slots.iter().enumerate() {
            let Some(stack) = stack else {
                continue;
            };
            let Some(item) = stack.to_nbt(host) else {
                continue;
            };
            entries.push(Tag::Compound(Compound::from([
                ("slot".into(), Tag::Int(index as i32)),
                ("item".into(), Tag::Compound(item)),
            ])));
        }
        Tag::List(entries)
    }
}

/// `TweakedLinkedControllerItem.getFrequencyItems`: the controller's 50 slots.
pub fn frequency_items(host: &dyn Host, stack: &ItemStack) -> Vec<Option<ItemStack>> {
    let data = stack.get(&CustomData).unwrap_or_default();
    ControllerData::decode(host, data.get(&JavaString::from(ITEMS_KEY))).to_handler()
}

/// `TweakedLinkedControllerItem.setFrequencyItems`: writes the 50 slots back.
pub fn set_frequency_items(
    host: &dyn Host,
    stack: &mut ItemStack,
    items: &[Option<ItemStack>],
) -> bool {
    let mut data = stack.get(&CustomData).unwrap_or_default();
    let encoded = ControllerData::from_handler(items).encode(host);
    data.insert(ITEMS_KEY.into(), encoded);
    stack.set(&CustomData, data).is_ok()
}

/// The controller data a controller stack carries (`newController.getOrDefault`).
pub fn controller_contents(host: &dyn Host, stack: &ItemStack) -> ControllerData {
    let data = stack.get(&CustomData).unwrap_or_default();
    ControllerData::decode(host, data.get(&JavaString::from(ITEMS_KEY)))
}

/// `createLinkedController`: a controller item carrying `contents`.
pub fn controller_stack(host: &dyn Host, contents: &ControllerData) -> Option<ItemStack> {
    let item = host.item_key(&mod_api::Identifier::parse(ITEM).ok()?)?;
    let mut stack = ItemStack::new(item, 1)?;
    let mut data = Compound::new();
    data.insert(ITEMS_KEY.into(), contents.encode(host));
    stack.set(&CustomData, data).ok()?;
    Some(stack)
}

/// [`controller_stack`] from a lectern's saved `ControllerData`, which the item keeps in the same
/// form.
pub fn stack_of_saved(item: mod_api::ItemKey, contents: Option<Tag>) -> Option<ItemStack> {
    let mut stack = ItemStack::new(item, 1)?;
    let contents = contents.unwrap_or_else(|| Tag::List(Vec::new()));
    stack.set(&CustomData, Compound::from([(ITEMS_KEY.into(), contents)])).ok()?;
    Some(stack)
}

/// `TweakedLinkedControllerItem.toFrequency`: frequency `slot`'s two items.
pub fn to_frequency(items: &[Option<ItemStack>], slot: usize) -> (Option<ItemStack>, Option<ItemStack>) {
    (
        items.get(slot * 2).cloned().flatten(),
        items.get(slot * 2 + 1).cloned().flatten(),
    )
}

/// The controller item's behaviour: installing it on a lectern, swapping it
/// with the one held by a tweaked lectern, and opening the frequency menu.
pub struct ControllerItem;

/// Register the controller item's part.
pub fn register(r: &mut dyn mod_api::Registrar) {
    let item = r.item_key(ITEM);
    r.item_part(item, ControllerItem);
}


#[mod_api::sunrise_part]
impl ItemPart for ControllerItem {
    /// `TweakedLinkedControllerItem.onItemUseFirst`.
    fn on_item_use_first(
        &self,
        host: HostSide,
        event: &mut OnItemUseFirstEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            // The client's bind mode and active toggle are client code, unported.
            return None;
        };
        let player = host.player(click.player)?;
        if player.may_build(host) != Some(true) {
            return None;
        }
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let level = host.level(click.dimension.key().id())?;
        let state = level.block_state(&*host, click.pos)?;
        let block = state.block().id(&*host)?.to_owned();

        if sneaking {
            if block == crate::lectern::BLOCK {
                if let Some(entity) = host.block_entity(level, click.pos) {
                    crate::lectern::swap_controllers(
                        host,
                        entity,
                        event.stack,
                        player,
                        click.hand,
                        state,
                    );
                }
                return Some(InteractionResult::Success);
            }
            // `use()` in the main hand opens the frequency menu.
            if click.hand == Hand::Main && crate::menu::open(host, player, click.hand) {
                return Some(InteractionResult::Success);
            }
            return None;
        }

        #[cfg(not(test))]
        if create::api::links::frequencies(host, level, click.pos).is_some() {
            let _ = player.set_item_cooldown(host, ITEM, 2);
            return Some(InteractionResult::Success);
        }

        let facts = host.block_states();
        if block == "minecraft:lectern"
            && state.property(&facts, "has_book").ok().flatten() == Some("false")
        {
            crate::lectern::replace_lectern(host, level, click.pos, state, click.hand, event.stack, player);
            return Some(InteractionResult::Success);
        }

        if block == crate::lectern::BLOCK {
            return Some(InteractionResult::Pass);
        }
        None
    }

    /// `TweakedLinkedControllerItem.use`: a sneaking use in the main hand opens
    /// the menu; any other toggles the controller on the client and cools the
    /// item down, which the server does too.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(event.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        if sneaking && event.hand == Hand::Main {
            if player.may_build(host) == Some(true)
                && crate::menu::open(host, player, event.hand)
            {
                return Some(InteractionResult::Success);
            }
            return None;
        }
        if !sneaking {
            let _ = player.set_item_cooldown(host, ITEM, 2);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::FakeHost;
    use mod_api::prelude::ItemsHost;

    fn host(items: &[&str]) -> FakeHost {
        let mut host = FakeHost::new();
        host.registries
            .resolve_items(items.iter().map(|id| mod_api::Identifier::parse(id).unwrap()))
            .unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let id = mod_api::Identifier::parse(id).unwrap();
        ItemStack::new(host.item_key(&id).unwrap(), count).unwrap()
    }

    #[test]
    fn handler_round_trips_through_the_contents() {
        let host = host(&["create_tweaked_controllers:tweaked_linked_controller", "minecraft:redstone", "minecraft:iron_ingot", "minecraft:stone", "minecraft:gold_ingot"]);
        let mut handler: Vec<Option<ItemStack>> = vec![None; FREQUENCY_SLOTS];
        handler[0] = Some(stack(&host, "minecraft:redstone", 1));
        handler[49] = Some(stack(&host, "minecraft:iron_ingot", 3));
        let contents = ControllerData::from_handler(&handler);
        assert_eq!(contents.slots.len(), 50);
        let encoded = contents.encode(&host);
        let decoded = ControllerData::decode(&host, Some(&encoded));
        // What a removed lectern drops is what a controller with these contents is.
        let id = mod_api::Identifier::parse(ITEM).unwrap();
        let dropped = stack_of_saved(host.item_key(&id).unwrap(), Some(encoded.clone())).unwrap();
        assert_eq!(controller_stack(&host, &contents).as_ref(), Some(&dropped));
        assert_eq!(controller_contents(&host, &dropped), contents);
        assert_eq!(decoded, contents);
        let back = decoded.to_handler();
        assert_eq!(back.len(), FREQUENCY_SLOTS);
        assert_eq!(back[0], handler[0]);
        assert_eq!(back[49], handler[49]);
        assert_eq!(back[1], None);
    }

    #[test]
    fn trailing_empty_slots_are_not_part_of_the_contents() {
        let host = host(&["create_tweaked_controllers:tweaked_linked_controller", "minecraft:redstone", "minecraft:iron_ingot", "minecraft:stone", "minecraft:gold_ingot"]);
        let mut handler: Vec<Option<ItemStack>> = vec![None; FREQUENCY_SLOTS];
        handler[3] = Some(stack(&host, "minecraft:stone", 1));
        let contents = ControllerData::from_handler(&handler);
        assert_eq!(contents.slots.len(), 4);
        assert_eq!(ControllerData::from_handler(&[]), ControllerData::default());
    }

    #[test]
    fn a_malformed_list_decodes_to_empty() {
        let host = host(&["create_tweaked_controllers:tweaked_linked_controller", "minecraft:redstone", "minecraft:iron_ingot", "minecraft:stone", "minecraft:gold_ingot"]);
        let item = {
            let mut s = stack(&host, "minecraft:stone", 1);
            let _ = &mut s;
            s.to_nbt(&host).unwrap()
        };
        let entry = |slot: i32| {
            Tag::Compound(Compound::from([
                ("slot".into(), Tag::Int(slot)),
                ("item".into(), Tag::Compound(item.clone())),
            ]))
        };
        // Negative and out-of-range slots refuse the whole value.
        assert_eq!(ControllerData::decode(&host, Some(&Tag::List(vec![entry(-1)]))), ControllerData::default());
        assert_eq!(ControllerData::decode(&host, Some(&Tag::List(vec![entry(256)]))), ControllerData::default());
        // So does a repeated one.
        assert_eq!(
            ControllerData::decode(&host, Some(&Tag::List(vec![entry(2), entry(2)]))),
            ControllerData::default()
        );
        // A sparse list keeps its holes.
        let decoded = ControllerData::decode(&host, Some(&Tag::List(vec![entry(2)])));
        assert_eq!(decoded.slots.len(), 3);
        assert!(decoded.slots[..2].iter().all(Option::is_none));
        assert!(decoded.slots[2].is_some());
    }

    #[test]
    fn a_missing_key_reads_as_no_frequencies() {
        let host = host(&["create_tweaked_controllers:tweaked_linked_controller", "minecraft:redstone", "minecraft:iron_ingot", "minecraft:stone", "minecraft:gold_ingot"]);
        let mut controller = stack(&host, ITEM, 1);
        assert_eq!(frequency_items(&host, &controller), vec![None; FREQUENCY_SLOTS]);
        let mut handler: Vec<Option<ItemStack>> = vec![None; FREQUENCY_SLOTS];
        handler[1] = Some(stack(&host, "minecraft:gold_ingot", 2));
        assert!(set_frequency_items(&host, &mut controller, &handler));
        assert_eq!(frequency_items(&host, &controller), handler);
        let (first, second) = to_frequency(&handler, 0);
        assert_eq!(first, handler[0]);
        assert_eq!(second, handler[1]);
    }

    #[test]
    fn other_custom_data_is_kept() {
        let host = host(&["create_tweaked_controllers:tweaked_linked_controller", "minecraft:redstone", "minecraft:iron_ingot", "minecraft:stone", "minecraft:gold_ingot"]);
        let mut controller = stack(&host, ITEM, 1);
        let mut data = Compound::new();
        data.insert("other:key".into(), Tag::Int(7));
        assert!(controller.set(&CustomData, data).is_ok());
        let mut handler: Vec<Option<ItemStack>> = vec![None; FREQUENCY_SLOTS];
        handler[0] = Some(stack(&host, "minecraft:stone", 1));
        assert!(set_frequency_items(&host, &mut controller, &handler));
        let data = controller.get(&CustomData).unwrap();
        assert_eq!(data.get(&"other:key".into()), Some(&Tag::Int(7)));
        assert!(data.get(&JavaString::from(ITEMS_KEY)).is_some());
    }
}
