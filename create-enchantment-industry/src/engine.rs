//! Pure Rust rules for Create: Enchantment Industry (no game types, unit-tested directly).

use std::collections::HashMap;

/// Custom recipe types declared by Create: Enchantment Industry.
pub const CEI_RECIPE_TYPES: [&str; 2] = [
    "create_enchantment_industry:grinding",
    "create_enchantment_industry:infusing",
];

/// Blaze heat tiers for Blaze Enchanter / Forger / Composer.
pub const BLAZE_STATES: [&str; 4] = ["smouldering", "fading", "kindled", "seething"];

/// Liquid experience stored in mB per machine/tank position (1 XP point = 1 mB in CEI).
#[derive(Debug, Default)]
pub struct XpStore {
    pools: HashMap<(String, [i32; 3]), u32>,
}

impl XpStore {
    pub fn iter(&self) -> impl Iterator<Item = (&(String, [i32; 3]), &u32)> {
        self.pools.iter()
    }

    /// The block is gone: true when it held a tank.
    pub fn remove(&mut self, dim: &str, pos: [i32; 3]) -> bool {
        self.pools.remove(&(dim.to_owned(), pos)).is_some()
    }

    pub fn deposit(&mut self, dim: &str, pos: [i32; 3], amount_mb: u32, cap_mb: u32) -> u32 {
        let entry = self.pools.entry((dim.to_owned(), pos)).or_insert(0);
        let space = cap_mb.saturating_sub(*entry);
        let added = amount_mb.min(space);
        *entry += added;
        added
    }

    pub fn withdraw(&mut self, dim: &str, pos: [i32; 3], amount_mb: u32) -> u32 {
        let Some(entry) = self.pools.get_mut(&(dim.to_owned(), pos)) else {
            return 0;
        };
        let taken = amount_mb.min(*entry);
        *entry -= taken;
        taken
    }

    pub fn amount(&self, dim: &str, pos: [i32; 3]) -> u32 {
        self.pools.get(&(dim.to_owned(), pos)).copied().unwrap_or(0)
    }

    pub fn clear(&mut self) {
        self.pools.clear();
    }
}

/// Enchanting table power bonus contributed by CEI bookshelves.
pub fn bookshelf_power(block_id: &str) -> Option<f32> {
    match block_id {
        "create_enchantment_industry:brass_bookshelf" => Some(3.0),
        "create_enchantment_industry:creative_bookshelf" => Some(15.0),
        _ => None,
    }
}

/// XP points yielded by a consumable XP item or bucket.
pub fn xp_value_of_item(item_id: &str) -> Option<u32> {
    match item_id {
        "create_enchantment_industry:super_experience_nugget" => Some(3),
        "create_enchantment_industry:experience_bucket" => Some(1000),
        "create_enchantment_industry:experience_cake" => Some(300),
        "create_enchantment_industry:experience_cake_slice" => Some(75),
        "create:experience_nugget" => Some(3),
        "minecraft:experience_bottle" => Some(10),
        _ => None,
    }
}

/// Compute experience lantern light string `"0"`..=`"15"` from stored XP (0..=1500 mB).
pub fn lantern_light_from_xp(xp_mb: u32) -> &'static str {
    match (xp_mb / 100).min(15) {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        9 => "9",
        10 => "10",
        11 => "11",
        12 => "12",
        13 => "13",
        14 => "14",
        _ => "15",
    }
}

pub fn next_blaze_state(current: &str) -> &'static str {
    let idx = BLAZE_STATES.iter().position(|&v| v == current).unwrap_or(0);
    BLAZE_STATES[(idx + 1) % BLAZE_STATES.len()]
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deposits_and_withdraws_liquid_xp_within_capacity() {
        let mut store = XpStore::default();
        assert_eq!(
            store.deposit("minecraft:overworld", [0, 64, 0], 1000, 4000),
            1000
        );
        assert_eq!(
            store.deposit("minecraft:overworld", [0, 64, 0], 5000, 4000),
            3000
        );
        assert_eq!(store.amount("minecraft:overworld", [0, 64, 0]), 4000);
        assert_eq!(
            store.withdraw("minecraft:overworld", [0, 64, 0], 1500),
            1500
        );
        assert_eq!(store.amount("minecraft:overworld", [0, 64, 0]), 2500);
    }

    #[test]
    fn computes_bookshelf_power_and_lantern_light() {
        assert_eq!(
            bookshelf_power("create_enchantment_industry:brass_bookshelf"),
            Some(3.0)
        );
        assert_eq!(
            bookshelf_power("create_enchantment_industry:creative_bookshelf"),
            Some(15.0)
        );
        assert_eq!(lantern_light_from_xp(0), "0");
        assert_eq!(lantern_light_from_xp(750), "7");
        assert_eq!(lantern_light_from_xp(9999), "15");
        assert_eq!(next_blaze_state("kindled"), "seething");
    }
}
