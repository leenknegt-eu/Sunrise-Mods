//! The items a wire or a fuse takes from a player, and what a wire gives back.

use mod_api::{Hand, Identifier, ItemStack, LevelRef, PlayerRef, ServerHost};

/// What is left in each slot after `count` items are taken out of them. None if there are too few.
fn taken(slots: &[(u32, u32)], count: u32) -> Option<Vec<(u32, u32)>> {
    let mut left = count;
    let mut out = Vec::new();
    for &(slot, held) in slots {
        if left == 0 {
            break;
        }
        let part = held.min(left);
        left -= part;
        out.push((slot, held - part));
    }
    (left == 0).then_some(out)
}

/// The sizes of the stacks `count` items make.
fn stacks(count: u32) -> impl Iterator<Item = u32> {
    (0..count.div_ceil(64)).map(move |i| (count - i * 64).min(64))
}

/// Takes `count` of an item out of the whole inventory, nothing from a player with infinite
/// materials. False, with nothing taken, when there are too few.
#[must_use]
pub fn pay(host: &mut dyn ServerHost, player: PlayerRef, item: &str, count: u32) -> bool {
    if player.has_infinite_materials(&*host) == Some(true) {
        return true;
    }
    let held: Vec<(u32, ItemStack)> = player
        .with_inventory(&*host, |slots| {
            slots.iter().filter_map(|(slot, stack)| Some((slot, stack.project()?))).collect()
        })
        .unwrap_or_default();
    let held: Vec<(u32, ItemStack)> =
        held.into_iter().filter(|(_, stack)| stack.item().id(&*host) == Some(item)).collect();
    let counts: Vec<(u32, u32)> = held.iter().map(|(slot, stack)| (*slot, stack.count())).collect();
    let Some(left) = taken(&counts, count) else {
        return false;
    };
    for ((slot, stack), (_, left)) in held.into_iter().zip(left) {
        let used = stack.count() - left;
        if player.set_inventory_slot(host, slot, stack.shrink(used)).is_err() {
            return false;
        }
    }
    true
}

/// Takes one of the held stack, nothing from a player with infinite materials.
#[must_use]
pub fn use_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    if player.has_infinite_materials(&*host) == Some(true) {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(held)) = living.with_hand_item(&*host, hand, |held| held.project()) else {
        return false;
    };
    living.set_hand_item(host, hand, held.shrink(1)) == Ok(true)
}

/// Drops `count` of an item at a block.
pub fn drop_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &str, count: u32) {
    let Some(key) = Identifier::parse(item).ok().and_then(|id| host.item_key(&id)) else {
        return;
    };
    for count in stacks(count) {
        if let Some(stack) = ItemStack::new(key, count) {
            let _ = level.pop_resource(host, pos, stack);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_is_paid_from_several_slots_or_not_at_all() {
        assert_eq!(taken(&[(0, 2), (5, 64), (9, 3)], 10), Some(vec![(0, 0), (5, 56)]));
        assert_eq!(taken(&[(0, 2)], 2), Some(vec![(0, 0)]));
        assert_eq!(taken(&[(0, 2), (5, 7)], 10), None);
        assert_eq!(taken(&[], 1), None);
    }

    #[test]
    fn dropped_items_fit_in_stacks() {
        assert_eq!(stacks(130).collect::<Vec<_>>(), [64, 64, 2]);
        assert_eq!(stacks(64).collect::<Vec<_>>(), [64]);
        assert_eq!(stacks(0).count(), 0);
    }
}
