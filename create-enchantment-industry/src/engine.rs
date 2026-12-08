//! Pure Rust rules for Create: Enchantment Industry (no game types, unit-tested directly).

use mod_api::{Compound, ItemStack, Tag};
use std::collections::HashMap;

/// Custom recipe types declared by Create: Enchantment Industry.
pub const CEI_RECIPE_TYPES: [&str; 2] = [
    "create_enchantment_industry:grinding",
    "create_enchantment_industry:infusing",
];

/// Blaze heat tiers for Blaze Enchanter / Forger / Composer.
pub const BLAZE_STATES: [&str; 4] = ["smouldering", "fading", "kindled", "seething"];

/// All CEI blocks that store liquid XP (`create_enchantment_industry:experience`).
pub const XP_FLUID_BLOCKS: [&str; 9] = [
    "create_enchantment_industry:printer",
    "create_enchantment_industry:blaze_enchanter",
    "create_enchantment_industry:classic_blaze_enchanter",
    "create_enchantment_industry:blaze_forger",
    "create_enchantment_industry:blaze_composer",
    "create_enchantment_industry:experience_hatch",
    "create_enchantment_industry:experience_lantern",
    "create_enchantment_industry:grindstone_drain",
    "create_enchantment_industry:infuser",
];

pub fn is_xp_fluid_block(block_id: &str) -> bool {
    XP_FLUID_BLOCKS.contains(&block_id)
}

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

/// Blank consumable required by the Printer to duplicate `item_id`.
pub fn printer_blank_cost(item_id: &str) -> Option<&'static str> {
    match item_id {
        "minecraft:enchanted_book" | "minecraft:written_book" => Some("minecraft:book"),
        "minecraft:name_tag" => Some("minecraft:name_tag"),
        _ => None,
    }
}

/// Amount of player XP (capped at 100 per click) to deposit into an Experience Hatch.
pub fn hatch_deposit_amount(player_total_xp: i32, hatch_current: u32, hatch_cap: u32) -> u32 {
    if player_total_xp <= 0 || hatch_current >= hatch_cap {
        return 0;
    }
    (player_total_xp as u32)
        .min(100)
        .min(hatch_cap.saturating_sub(hatch_current))
}

/// Read `(id, level)` pairs from `minecraft:enchantments` or `minecraft:stored_enchantments`.
pub fn read_enchantments(stack: &ItemStack) -> Vec<(String, i32)> {
    let Some(comps) = stack.components() else {
        return Vec::new();
    };
    let nbt = comps.as_nbt();
    let mut out = Vec::new();
    for key in ["minecraft:enchantments", "minecraft:stored_enchantments"] {
        if let Some(Tag::Compound(c)) = nbt.get(&key.into()) {
            let map = match c.get(&"levels".into()) {
                Some(Tag::Compound(inner)) => inner,
                _ => c,
            };
            for (k, v) in map.iter() {
                if let Tag::Int(lvl) = v
                    && *lvl > 0
                {
                    out.push((k.to_string_lossy(), *lvl));
                }
            }
        }
    }
    out
}

/// Build a component patch writing `enchants` to `minecraft:enchantments` (or `minecraft:stored_enchantments` for books).
pub fn enchantments_patch(comp_key: &str, enchants: &[(String, i32)]) -> Compound {
    let mut inner = Compound::new();
    for (id, lvl) in enchants {
        if *lvl > 0 {
            inner.insert(id.as_str().into(), Tag::Int(*lvl));
        }
    }
    Compound::from([(comp_key.into(), Tag::Compound(inner))])
}

/// Merge `sacrifice` enchantments onto `target` (forger anvil-style merge; seething allows +1 overcap).
pub fn merge_enchantments(
    target: &mut Vec<(String, i32)>,
    sacrifice: &[(String, i32)],
    allow_overcap: bool,
    max_level_of: impl Fn(&str) -> u32,
    compatible: impl Fn(&str, &str) -> bool,
) -> bool {
    let mut changed = false;
    for (id, sac_lvl) in sacrifice {
        if *sac_lvl <= 0 {
            continue;
        }
        let max_lvl = max_level_of(id).max(1) as i32 + i32::from(allow_overcap);
        if let Some((_, cur_lvl)) = target.iter_mut().find(|(eid, _)| eid == id) {
            let merged = if *cur_lvl == *sac_lvl {
                (*cur_lvl + 1).min(max_lvl)
            } else {
                (*cur_lvl).max(*sac_lvl).min(max_lvl)
            };
            if merged > *cur_lvl {
                *cur_lvl = merged;
                changed = true;
            }
        } else if target.iter().all(|(eid, _)| compatible(eid, id)) {
            target.push((id.clone(), (*sac_lvl).min(max_lvl)));
            changed = true;
        }
    }
    changed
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

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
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

    #[test]
    fn validates_xp_fluid_blocks_printer_blanks_and_hatch_deposit() {
        assert!(is_xp_fluid_block("create_enchantment_industry:infuser"));
        assert!(is_xp_fluid_block("create_enchantment_industry:experience_lantern"));
        assert!(!is_xp_fluid_block("create_enchantment_industry:brass_bookshelf"));
        assert!(!is_xp_fluid_block("create_enchantment_industry:creative_bookshelf"));

        assert_eq!(
            printer_blank_cost("minecraft:enchanted_book"),
            Some("minecraft:book")
        );
        assert_eq!(
            printer_blank_cost("minecraft:name_tag"),
            Some("minecraft:name_tag")
        );
        assert_eq!(printer_blank_cost("minecraft:diamond_sword"), None);

        assert_eq!(hatch_deposit_amount(250, 0, 8000), 100);
        assert_eq!(hatch_deposit_amount(40, 7980, 8000), 20);
        assert_eq!(hatch_deposit_amount(0, 0, 8000), 0);
    }

    #[test]
    fn merges_enchantments_with_compatibility_and_seething_overcap() {
        let mut base = vec![("minecraft:sharpness".into(), 5)];
        let sac = vec![
            ("minecraft:sharpness".into(), 5),
            ("minecraft:smite".into(), 5),
            ("minecraft:unbreaking".into(), 3),
        ];
        let compat = |a: &str, b: &str| {
            !((a == "minecraft:sharpness" && b == "minecraft:smite")
                || (b == "minecraft:sharpness" && a == "minecraft:smite"))
        };
        let changed = merge_enchantments(&mut base, &sac, true, |id| if id == "minecraft:sharpness" { 5 } else { 3 }, compat);
        assert!(changed);
        assert_eq!(
            base,
            vec![
                ("minecraft:sharpness".into(), 6),
                ("minecraft:unbreaking".into(), 3),
            ]
        );
    }
}
