//! The storage items: a cloth sack or ration box in the inventory carries its
//! contents and, for the ration box by default, can be eaten from.
//!
//! Upstream's `StorageItem` keeps its inventory in the
//! `minecraft:block_entity_data` component, and a block broken into an item
//! keeps the block entity's saved data there (`BlockItem.setBlockEntityData`).
//! The game merges that component into the new block entity when the item is
//! placed, so the round trip is: read a block's saved data at its drop, and let
//! placement restore it. Eating reads the first food in the saved slots, feeds
//! the player it, and writes the reduced inventory back to the held stack.

use mod_api::{
    BlockDropsEvent, Component, Compound, Hand, Identifier, InteractionResult, ItemKey, ItemStack,
    JavaString, LivingRef, OnStopUsingEvent, PlayerRef, ServerHost, Tag, UseAnimation,
    UseAnimationEvent, UseDurationEvent, UseItemEvent,
};

use crate::util;

/// The component the storage items keep their contents in.
#[derive(Clone, Copy)]
pub struct BlockEntityData;

impl Component for BlockEntityData {
    type Value = Compound;

    fn id(&self) -> &str {
        "minecraft:block_entity_data"
    }

    fn decode(&self, value: &Tag) -> Option<Self::Value> {
        match value {
            Tag::Compound(data) => Some(data.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Self::Value) -> Tag {
        Tag::Compound(value)
    }
}

/// The block entity type id stored in the component, for a storage block.
pub fn block_entity_type(block: &str) -> Option<&'static str> {
    match block {
        "createfood:cloth_sack" => Some("createfood:cloth_sack"),
        "createfood:ration_box" => Some("createfood:ration_box"),
        _ => None,
    }
}

/// How long a stored food takes to eat, in ticks, from its
/// `minecraft:consumable` consume seconds; upstream's default 32 when absent.
pub fn use_ticks(consume_seconds: Option<f32>) -> i32 {
    match consume_seconds {
        Some(seconds) if seconds > 0.0 => ((seconds * 20.0) as i32).max(1),
        _ => 32,
    }
}

/// The animation a stored food draws: a drink for a drink, else eating.
pub fn animation(drink: bool) -> UseAnimation {
    if drink { UseAnimation::Drink } else { UseAnimation::Eat }
}

/// One saved item entry: its index in the `Items` list, its item and its count.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedFood {
    pub index: usize,
    pub item: ItemKey,
    pub count: u32,
    pub drink: bool,
    pub use_ticks: i32,
}

/// The first food in a storage item's saved inventory.
pub fn first_food(host: &dyn mod_api::Host, data: &Compound) -> Option<SavedFood> {
    let items = match data.get(&JavaString::from("Items"))? {
        Tag::List(items) => items,
        _ => return None,
    };
    for (index, entry) in items.iter().enumerate() {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        let Some(id) = string_field(entry, "id").or_else(|| string_field(entry, "item")) else {
            continue;
        };
        let Ok(id) = Identifier::parse(&id) else {
            continue;
        };
        let Some(item) = host.item_key(&id) else {
            continue;
        };
        if host
            .item_default_component(item, "minecraft:food")
            .is_none()
        {
            continue;
        }
        let count = match entry.get(&JavaString::from("count")) {
            Some(Tag::Int(count)) => u32::try_from(*count).ok()?,
            _ => 1,
        };
        let consumable = host.item_default_component(item, "minecraft:consumable");
        let (drink, consume_seconds) = consumable
            .as_ref()
            .map(read_consumable)
            .unwrap_or((false, None));
        return Some(SavedFood {
            index,
            item,
            count,
            drink,
            use_ticks: use_ticks(consume_seconds),
        });
    }
    None
}

fn read_consumable(tag: &Tag) -> (bool, Option<f32>) {
    let Tag::Compound(c) = tag else {
        return (false, None);
    };
    let drink = matches!(
        c.get(&JavaString::from("animation")),
        Some(Tag::String(s)) if s.to_string_lossy() == "drink"
    );
    let seconds = match c.get(&JavaString::from("consume_seconds")) {
        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits)),
        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits) as f32),
        Some(Tag::Int(v)) => Some(*v as f32),
        _ => None,
    };
    (drink, seconds)
}

fn string_field(compound: &Compound, key: &str) -> Option<String> {
    match compound.get(&JavaString::from(key)) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

/// Takes one of the food at `index` out of the saved inventory, returning the
/// reduced data (the entry leaves at its last item).
pub fn take_one(mut data: Compound, index: usize) -> Compound {
    let Some(Tag::List(items)) = data.get_mut(&JavaString::from("Items")) else {
        return data;
    };
    let Some(Tag::Compound(entry)) = items.get_mut(index) else {
        return data;
    };
    let key = JavaString::from("count");
    match entry.get_mut(&key) {
        Some(Tag::Int(count)) if *count > 1 => *count -= 1,
        _ => {
            items.remove(index);
        }
    }
    data
}

/// Writes `stack` into the player's hand, replacing what is there.
pub fn write_hand(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) {
    let slot = if hand == Hand::Off {
        40u32
    } else {
        match player.selected_slot(host) {
            Some(slot) => slot as u32,
            None => return,
        }
    };
    let _ = player.set_inventory_slot(host, slot, Some(stack));
}

/// The block-drop half of the round trip: a broken storage block's saved data
/// goes onto its dropped item, so placing it again restores the contents
/// (`BlockItem.setBlockEntityData` / `BlockEntity.saveToItem`).
pub fn keep_contents_on_drop(level: &dyn mod_api::LevelHost, event: &mut BlockDropsEvent<'_>) {
    let Some(metadata) = level.block_states().metadata() else {
        return;
    };
    let Ok(name) = metadata.name(event.state.block()) else {
        return;
    };
    let Some(kind) = block_entity_type(name) else {
        return;
    };
    let Some(saved) = event.block_entity_data else {
        return;
    };
    // One drop from the block's loot table: rewrite it with the contents.
    if event.drops.len() != 1 {
        return;
    }
    let mut data = saved.clone();
    data.insert(
        JavaString::from("id"),
        Tag::String(JavaString::from(kind)),
    );
    let Some(mut drop) = event.drops.get_mut(0) else {
        return;
    };
    let Some(view) = drop.stack() else {
        return;
    };
    let Some(mut stack) = view.project() else {
        return;
    };
    if stack.set(&BlockEntityData, data).is_err() {
        return;
    }
    let _ = drop.set_stack(stack);
}

/// A storage item's part.
pub struct StorageItemPart;

impl StorageItemPart {
    fn stored_food(host: &dyn mod_api::Host, stack: &ItemStack) -> Option<SavedFood> {
        let data = stack.get(&BlockEntityData)?;
        first_food(host, &data)
    }
}

#[mod_api::sunrise_part]
impl mod_api::ItemPart for StorageItemPart {
    /// `StorageItem.use`: start eating the first stored food.
    fn use_item(
        &self,
        host: mod_api::HostSide,
        event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        match host {
            mod_api::HostSide::Client(host) => {
                Self::stored_food(host, event.stack)?;
                Some(InteractionResult::Success)
            }
            mod_api::HostSide::Server(host) => {
                let food = Self::stored_food(host, event.stack)?;
                let player = host.player(event.player)?;
                let always = host
                    .item_default_component(food.item, "minecraft:food")
                    .is_some_and(|tag| always_eat(&tag));
                if player.can_eat(host, always) != Some(true) {
                    return Some(InteractionResult::Pass);
                }
                let living = LivingRef::new(player.entity());
                living.start_using_item(host, event.hand);
                Some(InteractionResult::Success)
            }
        }
    }

    /// `StorageItem.getUseDuration`: the stored food's own use time.
    fn use_duration(&self, host: &dyn mod_api::Host, event: &mut UseDurationEvent<'_>) {
        if let Some(food) = Self::stored_food(host, event.stack) {
            event.duration = food.use_ticks;
        }
    }

    /// `StorageItem.getUseAnimation`: drink if the stored food is a drink.
    fn use_animation(&self, host: &dyn mod_api::Host, event: &mut UseAnimationEvent<'_>) {
        if let Some(food) = Self::stored_food(host, event.stack) {
            *event.animation = animation(food.drink);
        }
    }

    /// `StorageItem.finishUsingItem`: eat the first food and save the rest.
    fn on_stop_using(
        &self,
        host: mod_api::HostSide,
        event: &mut OnStopUsingEvent<'_>,
    ) {
        if event.time_left > 0 {
            return;
        }
        let mod_api::HostSide::Server(host) = host else {
            return;
        };
        let Some(entity_id) = event.entity.and_then(|id| u32::try_from(id).ok()) else {
            return;
        };
        let Some(entity) = host.entity(entity_id) else {
            return;
        };
        let Some(uuid) = entity.uuid(host) else {
            return;
        };
        let Some(player) = host.player(uuid) else {
            return;
        };
        let Some(data) = event.stack.get(&BlockEntityData) else {
            return;
        };
        let Some(food) = first_food(host, &data) else {
            return;
        };
        let stored = ItemStack::of(food.item);
        util::eat(host, player, &stored);
        let data = take_one(data, food.index);
        let mut stack = event.stack.clone();
        if stack.set(&BlockEntityData, data).is_ok() {
            write_hand(host, player, event.hand, stack);
        }
    }
}

/// Whether a food component allows eating at full hunger (`can_always_eat`).
pub fn always_eat(tag: &Tag) -> bool {
    match tag {
        Tag::Compound(c) => matches!(
            c.get(&JavaString::from("can_always_eat")),
            Some(Tag::Byte(1))
        ),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compound(entries: &[(&str, Tag)]) -> Compound {
        entries
            .iter()
            .map(|(key, value)| (JavaString::from(*key), value.clone()))
            .collect()
    }

    #[test]
    fn one_item_is_taken_and_the_last_leaves() {
        let data = compound(&[(
            "Items",
            Tag::List(vec![
                Tag::Compound(compound(&[("id", Tag::String(JavaString::from("a"))), ("count", Tag::Int(2))])),
                Tag::Compound(compound(&[("id", Tag::String(JavaString::from("b"))), ("count", Tag::Int(1))])),
            ]),
        )]);
        let reduced = take_one(data.clone(), 0);
        let Tag::List(items) = reduced.get(&JavaString::from("Items")).unwrap() else {
            panic!()
        };
        assert_eq!(items.len(), 2);
        let Tag::Compound(first) = &items[0] else { panic!() };
        assert_eq!(first.get(&JavaString::from("count")), Some(&Tag::Int(1)));

        let reduced = take_one(reduced, 0);
        let Tag::List(items) = reduced.get(&JavaString::from("Items")).unwrap() else {
            panic!()
        };
        assert_eq!(items.len(), 1);

        let reduced = take_one(reduced, 0);
        let Tag::List(items) = reduced.get(&JavaString::from("Items")).unwrap() else {
            panic!()
        };
        assert!(items.is_empty());
    }

    #[test]
    fn a_missing_list_is_left_alone() {
        let data = compound(&[("other", Tag::Int(1))]);
        assert_eq!(take_one(data.clone(), 0), data);
    }

    #[test]
    fn use_time_comes_from_the_consumable() {
        assert_eq!(use_ticks(Some(1.6)), 32);
        assert_eq!(use_ticks(Some(0.8)), 16);
        assert_eq!(use_ticks(None), 32);
        assert_eq!(use_ticks(Some(0.0)), 32);
    }

    #[test]
    fn drinks_use_the_drink_animation() {
        assert_eq!(animation(true), UseAnimation::Drink);
        assert_eq!(animation(false), UseAnimation::Eat);
    }

    #[test]
    fn block_entity_data_round_trips_through_the_component() {
        let data = compound(&[("Items", Tag::List(Vec::new()))]);
        let encoded = BlockEntityData.encode(data.clone());
        assert_eq!(BlockEntityData.decode(&encoded), Some(data));
        assert_eq!(BlockEntityData.decode(&Tag::Int(3)), None);
        assert_eq!(BlockEntityData.id(), "minecraft:block_entity_data");
    }

    #[test]
    fn a_food_component_may_always_be_eaten() {
        let always = compound(&[("can_always_eat", Tag::Byte(1))]);
        let not = compound(&[("nutrition", Tag::Int(4))]);
        assert!(always_eat(&Tag::Compound(always)));
        assert!(!always_eat(&Tag::Compound(not)));
    }
}
