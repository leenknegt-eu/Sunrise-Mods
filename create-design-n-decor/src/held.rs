// Copied from shared/held.rs by tools/sync_shared.py: edit it there.
//! What a player gives up for what a click does, and what a block gives back.
#![allow(dead_code)]

use mod_api::{Hand, Identifier, ItemStack, LevelRef, PlayerRef, ServerHost};

pub fn stack(host: &dyn ServerHost, id: &str, count: u32) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, count)
}

/// Takes one of the held stack (nothing in creative). False when it could not be taken: the
/// caller then does nothing.
#[must_use]
pub fn use_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    if player.is_creative(&*host) == Some(true) {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(held)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return false;
    };
    living.set_hand_item(host, hand, held.shrink(1)) == Ok(true)
}

/// Takes one of the held stack and leaves its container, as emptying a bucket or bottle does.
#[must_use]
pub fn empty_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, item: &str) -> bool {
    if !use_one(host, player, hand) {
        return false;
    }
    if player.is_creative(&*host) != Some(true)
        && let Some(container) = container(item)
        && let Some(stack) = stack(&*host, container, 1)
    {
        let _ = player.give_stack(host, stack);
    }
    true
}

fn container(item: &str) -> Option<&'static str> {
    if item.ends_with("_bucket") && item != "minecraft:bucket" {
        Some("minecraft:bucket")
    } else if matches!(
        item,
        "minecraft:dragon_breath" | "minecraft:experience_bottle" | "minecraft:honey_bottle"
    ) {
        Some("minecraft:glass_bottle")
    } else {
        None
    }
}

/// Drops `count` of item `id` at a block, a full stack at a time.
pub fn drop_at(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], id: &str, count: u32) {
    let mut left = count;
    while left > 0 {
        let n = left.min(64);
        if let Some(stack) = stack(&*host, id, n) {
            let _ = level.pop_resource(host, pos, stack);
        }
        left -= n;
    }
}

#[cfg(test)]
mod tests {
    use super::container;

    #[test]
    fn buckets_and_bottles_are_left_behind() {
        assert_eq!(container("a:diesel_bucket"), Some("minecraft:bucket"));
        assert_eq!(container("minecraft:bucket"), None);
        assert_eq!(
            container("minecraft:dragon_breath"),
            Some("minecraft:glass_bottle")
        );
        assert_eq!(container("minecraft:iron_ingot"), None);
    }
}
