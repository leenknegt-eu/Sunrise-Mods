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
    tanks: HashMap<(String, [i32; 3]), XpTank>,
}

#[derive(Debug)]
pub struct XpTank {
    pub amount: u32,
    pub synced: Option<u32>,
}

impl Default for XpTank {
    fn default() -> Self {
        Self {
            amount: 0,
            synced: Some(0),
        }
    }
}

impl XpStore {
    pub fn iter(&self) -> impl Iterator<Item = (&(String, [i32; 3]), &XpTank)> {
        self.tanks.iter()
    }

    pub fn track(&mut self, dim: &str, pos: [i32; 3]) -> &mut XpTank {
        self.tanks.entry((dim.to_owned(), pos)).or_default()
    }

    pub fn attach(&mut self, dim: &str, pos: [i32; 3], local_mb: u32) {
        self.track(dim, pos).synced.get_or_insert(local_mb);
    }

    pub fn load(&mut self, dim: &str, pos: [i32; 3], amount: u32, synced: Option<u32>, cap: u32) {
        *self.track(dim, pos) = XpTank {
            amount: amount.min(cap),
            synced: synced.map(|value| value.min(cap)),
        };
    }

    pub fn tracked_in(&self, dim: &str) -> Vec<[i32; 3]> {
        self.tanks
            .keys()
            .filter(|(dimension, _)| dimension == dim)
            .map(|(_, pos)| *pos)
            .collect()
    }

    pub fn sync_tank(&mut self, dim: &str, pos: [i32; 3], local_mb: u32, cap_mb: u32) -> u32 {
        let tank = self.track(dim, pos);
        let prev = tank.synced.unwrap_or(local_mb);
        tank.amount = if local_mb > prev {
            tank.amount.saturating_add(local_mb - prev).min(cap_mb)
        } else {
            tank.amount.saturating_sub(prev - local_mb)
        };
        tank.synced = Some(tank.amount);
        tank.amount
    }

    /// The block is gone: true when it held a tank.
    pub fn remove(&mut self, dim: &str, pos: [i32; 3]) -> bool {
        self.tanks.remove(&(dim.to_owned(), pos)).is_some()
    }

    pub fn deposit(&mut self, dim: &str, pos: [i32; 3], amount_mb: u32, cap_mb: u32) -> u32 {
        let entry = &mut self.track(dim, pos).amount;
        let space = cap_mb.saturating_sub(*entry);
        let added = amount_mb.min(space);
        *entry += added;
        added
    }

    pub fn withdraw(&mut self, dim: &str, pos: [i32; 3], amount_mb: u32) -> u32 {
        let Some(tank) = self.tanks.get_mut(&(dim.to_owned(), pos)) else {
            return 0;
        };
        let taken = amount_mb.min(tank.amount);
        tank.amount -= taken;
        taken
    }

    pub fn amount(&self, dim: &str, pos: [i32; 3]) -> u32 {
        self.tanks
            .get(&(dim.to_owned(), pos))
            .map_or(0, |tank| tank.amount)
    }

    pub fn clear(&mut self) {
        self.tanks.clear();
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

/// What a printer template prints (`PrintingBehaviour` implementations).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrinterTemplate {
    EnchantedBook,
    WrittenBook,
    NameTag,
}

impl PrinterTemplate {
    /// `PrintingBehaviourRegistry.create`: the template item decides the behaviour.
    pub fn of(item_id: &str) -> Option<Self> {
        match item_id {
            "minecraft:enchanted_book" => Some(Self::EnchantedBook),
            "minecraft:written_book" => Some(Self::WrittenBook),
            "minecraft:name_tag" => Some(Self::NameTag),
            _ => None,
        }
    }
}

/// The printer's cost of one print in mB. Upstream's cost depends on the template
/// (enchantment levels, book pages, data maps); this port keeps the flat 100 mB its
/// clicking printer uses.
pub const PRINTER_COST_MB: u32 = 100;

/// Ticks one print takes (`PrinterBlockEntity.PROCESSING_TIME`).
pub const PRINT_TICKS: i32 = 50;

/// The tick a print finishes on (`onItemHeld`: `processingTicks == 5`).
pub const PRINT_AT: i32 = 5;

/// `PrintingBehaviour.getRequiredItemCount`: how many of the arriving stack one print takes.
pub fn printer_required_items(
    template: PrinterTemplate,
    stack_id: &str,
    named_like_template: bool,
) -> u32 {
    match template {
        PrinterTemplate::EnchantedBook | PrinterTemplate::WrittenBook => {
            u32::from(stack_id == "minecraft:book")
        }
        PrinterTemplate::NameTag => u32::from(!named_like_template),
    }
}

/// One answer of the printer's belt callbacks, before the game types are applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintStep {
    /// `PASS`: the item moves on.
    Pass,
    /// `HOLD`: the item stays where it is.
    Hold,
    /// Start the print: store the timer and play the spout sound.
    Start,
    /// Finish the print: convert the item.
    Print,
}

/// `onItemEnters`: an arriving item (`locked` false). `fluid_empty` is the tank's
/// `FluidStack.isEmpty`, whatever fluid it holds.
pub fn printer_received(valid: bool, required: u32, fluid_empty: bool, cost: u32) -> PrintStep {
    if !valid || required == 0 {
        return PrintStep::Pass;
    }
    if fluid_empty {
        return PrintStep::Hold;
    }
    if cost == 0 {
        return PrintStep::Pass;
    }
    PrintStep::Hold
}

/// `onItemHeld`: a held item, with the timer after this tick's decrement and that timer.
pub fn printer_held(
    valid: bool,
    required: u32,
    fluid: u32,
    cost: u32,
    ticks: i32,
) -> (PrintStep, i32) {
    let ticks = if ticks >= 0 { ticks - 1 } else { ticks };
    if ticks != -1 && ticks != PRINT_AT {
        return (PrintStep::Hold, ticks);
    }
    if !valid || required == 0 || cost == 0 {
        return (PrintStep::Pass, ticks);
    }
    if fluid < cost {
        return (PrintStep::Hold, ticks);
    }
    if ticks == -1 {
        return (PrintStep::Start, PRINT_TICKS);
    }
    (PrintStep::Print, ticks)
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

    #[test]
    fn printer_templates_and_their_required_items() {
        assert_eq!(
            PrinterTemplate::of("minecraft:enchanted_book"),
            Some(PrinterTemplate::EnchantedBook)
        );
        assert_eq!(
            PrinterTemplate::of("minecraft:written_book"),
            Some(PrinterTemplate::WrittenBook)
        );
        assert_eq!(
            PrinterTemplate::of("minecraft:name_tag"),
            Some(PrinterTemplate::NameTag)
        );
        assert_eq!(PrinterTemplate::of("minecraft:book"), None);

        use PrinterTemplate::*;
        assert_eq!(printer_required_items(EnchantedBook, "minecraft:book", false), 1);
        assert_eq!(printer_required_items(EnchantedBook, "minecraft:enchanted_book", false), 0);
        assert_eq!(printer_required_items(WrittenBook, "minecraft:book", false), 1);
        assert_eq!(printer_required_items(WrittenBook, "minecraft:name_tag", false), 0);
        assert_eq!(printer_required_items(NameTag, "minecraft:diamond_sword", false), 1);
        assert_eq!(printer_required_items(NameTag, "minecraft:diamond_sword", true), 0);
    }

    #[test]
    fn a_print_starts_after_arrival_and_finishes_at_tick_five() {
        // onItemEnters: an item it can print is held; an empty tank still holds (the printer
        // waits for fluid), and one it cannot print passes.
        assert_eq!(printer_received(true, 1, false, PRINTER_COST_MB), PrintStep::Hold);
        assert_eq!(printer_received(true, 1, true, PRINTER_COST_MB), PrintStep::Hold);
        assert_eq!(printer_received(true, 1, false, 0), PrintStep::Pass);
        assert_eq!(printer_received(true, 0, false, PRINTER_COST_MB), PrintStep::Pass);
        assert_eq!(printer_received(false, 1, false, PRINTER_COST_MB), PrintStep::Pass);

        // onItemHeld with no timer starts it...
        assert_eq!(
            printer_held(true, 1, 100, PRINTER_COST_MB, -1),
            (PrintStep::Start, PRINT_TICKS)
        );
        // ...holds for PRINT_TICKS - PRINT_AT - 1 asks...
        let mut ticks = PRINT_TICKS;
        for _ in 0..44 {
            let (step, next) = printer_held(true, 1, 100, PRINTER_COST_MB, ticks);
            assert_eq!(step, PrintStep::Hold);
            ticks = next;
        }
        assert_eq!(ticks, PRINT_AT + 1);
        // ...and prints on the ask that reaches PRINT_AT.
        assert_eq!(
            printer_held(true, 1, 100, PRINTER_COST_MB, ticks),
            (PrintStep::Print, PRINT_AT)
        );
    }

    #[test]
    fn a_finished_print_counts_down_to_restart() {
        // The block entity's tick counts a finished print down from PRINT_AT through zero to
        // -1; zero must not stick, or the printer holds every later item forever.
        assert_eq!(
            printer_held(true, 0, 100, PRINTER_COST_MB, 0),
            (PrintStep::Pass, -1),
            "a printed result has nothing more to print, and the timer restarts"
        );
        assert_eq!(
            printer_held(true, 1, 100, PRINTER_COST_MB, -1),
            (PrintStep::Start, PRINT_TICKS)
        );
    }

    #[test]
    fn a_print_waits_for_its_fluid_and_passes_what_it_cannot_print() {
        // Not enough fluid: held, the timer untouched.
        assert_eq!(
            printer_held(true, 1, PRINTER_COST_MB - 1, PRINTER_COST_MB, -1),
            (PrintStep::Hold, -1)
        );
        // Nothing to print, or no printing fluid: passed.
        assert_eq!(
            printer_held(false, 1, 100, PRINTER_COST_MB, -1),
            (PrintStep::Pass, -1)
        );
        assert_eq!(printer_held(true, 0, 100, PRINTER_COST_MB, -1), (PrintStep::Pass, -1));
        assert_eq!(printer_held(true, 1, 100, 0, -1), (PrintStep::Pass, -1));
        // A running timer holds before any other check, as onItemHeld does.
        assert_eq!(printer_held(false, 0, 0, 0, 20), (PrintStep::Hold, 19));
    }

    #[test]
    fn reload_sync_preserves_xp_without_duplicating() {
        let dim = "minecraft:overworld";
        let enchanter = [-1, 200, 0];
        let forger = [1, 200, 0];
        let cap = 8000;

        let mut store = XpStore::default();
        store.load(dim, enchanter, 700, Some(700), cap);
        store.load(dim, forger, 850, Some(850), cap);

        assert_eq!(store.sync_tank(dim, enchanter, 700, cap), 700);
        assert_eq!(store.sync_tank(dim, forger, 850, cap), 850);
        assert_eq!(store.sync_tank(dim, enchanter, 700, cap), 700);
        assert_eq!(store.sync_tank(dim, forger, 850, cap), 850);

        // Pipe deltas on the first tick after reload still apply on top of the loaded amount.
        let mut reloaded = XpStore::default();
        reloaded.load(dim, enchanter, 700, Some(700), cap);
        reloaded.load(dim, forger, 850, Some(850), cap);
        reloaded.attach(dim, enchanter, 850);
        reloaded.attach(dim, forger, 700);
        assert_eq!(reloaded.sync_tank(dim, enchanter, 850, cap), 850);
        assert_eq!(reloaded.sync_tank(dim, forger, 700, cap), 700);

        // A save taken between a store mutation and the tick sync keeps the store amount.
        let mut mid_tick = XpStore::default();
        mid_tick.load(dim, enchanter, 1700, Some(700), cap);
        mid_tick.load(dim, forger, 700, Some(850), cap);
        assert_eq!(mid_tick.sync_tank(dim, enchanter, 700, cap), 1700);
        assert_eq!(mid_tick.sync_tank(dim, forger, 850, cap), 700);
        assert_eq!(mid_tick.sync_tank(dim, enchanter, 1700, cap), 1700);
        assert_eq!(mid_tick.sync_tank(dim, forger, 700, cap), 700);
    }

    #[test]
    fn sync_handles_newly_placed_blocks_pipes_and_breaks() {
        let dim = "minecraft:overworld";
        let cap = 8000;
        let mut store = XpStore::default();

        // Newly placed empty block syncs pipe inflows and outflows.
        let empty = [0, 64, 0];
        store.track(dim, empty);
        assert_eq!(store.sync_tank(dim, empty, 0, cap), 0);
        assert_eq!(store.sync_tank(dim, empty, 250, cap), 250);
        assert_eq!(store.sync_tank(dim, empty, 150, cap), 150);

        // Newly placed block that already carries local fluid imports it on the first tick.
        let prefilled = [1, 64, 0];
        store.track(dim, prefilled);
        assert_eq!(store.sync_tank(dim, prefilled, 500, cap), 500);
        assert_eq!(store.amount(dim, prefilled), 500);

        // A store deposit on an untracked block (e.g. empty reloaded machine fed by bucket) pushes out.
        let fed = [2, 64, 0];
        store.deposit(dim, fed, 1000, cap);
        assert_eq!(store.sync_tank(dim, fed, 0, cap), 1000);
        assert_eq!(store.sync_tank(dim, fed, 1000, cap), 1000);

        // Breaking clears both stored and synced state so a replacement starts clean.
        assert!(store.remove(dim, prefilled));
        assert_eq!(store.amount(dim, prefilled), 0);
        assert!(!store.tracked_in(dim).contains(&prefilled));
        store.track(dim, prefilled);
        assert_eq!(store.sync_tank(dim, prefilled, 0, cap), 0);
    }
}
