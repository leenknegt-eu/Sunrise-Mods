//! What the experience machines work out from enchantments and levels: no game state, tested here.
//!
//! `EnchantmentProcessingRules`, `BlazeEnchanterBlockEntity`, `ClassicBlazeEnchanterBlockEntity`
//! and `BlazeForgerInventory`, with the default values of upstream's server settings.

use std::collections::BTreeMap;

pub const TEMPLATE: &str = "create_enchantment_industry:enchanting_template";
pub const SUPER_TEMPLATE: &str = "create_enchantment_industry:super_enchanting_template";
pub const BOOK: &str = "minecraft:book";
pub const ENCHANTED_BOOK: &str = "minecraft:enchanted_book";

/// Whether `item` is an enchanting template, and a super one.
pub fn template(item: &str) -> Option<bool> {
    match item {
        TEMPLATE => Some(false),
        SUPER_TEMPLATE => Some(true),
        _ => None,
    }
}

/// `random.nextInt(bound)`.
pub type Random<'a> = dyn FnMut(u32) -> u32 + 'a;

/// `Player.getXpNeededForNextLevel` at `level`.
pub fn next_level_xp(level: i32) -> i32 {
    match level {
        30.. => 9 * level - 158,
        15.. => 5 * level - 38,
        _ => 2 * level.max(0) + 7,
    }
}

/// The experience from nothing to `level` (`ExperienceHelper.getExperienceForTotalLevel`).
pub fn total_level_xp(level: i32) -> i32 {
    let l = i64::from(level.max(0));
    let xp = match l {
        31.. => (9 * l * l - 325 * l) / 2 + 2220,
        16.. => (5 * l * l - 81 * l) / 2 + 360,
        _ => l * l + 6 * l,
    };
    i32::try_from(xp).unwrap_or(i32::MAX)
}

/// The experience of the levels from `level` down, one for each started `per` levels.
fn stepped_cost(level: i32, per: i32) -> i32 {
    (0..(level.max(0) + per - 1) / per)
        .map(|i| next_level_xp(level - i))
        .fold(0, i32::saturating_add)
}

/// One enchantment of the registry, with its cost lines (base, per level above the first).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enchantment {
    pub id: String,
    pub max_level: i32,
    pub weight: u32,
    pub anvil_cost: i32,
    pub curse: bool,
    pub min_cost: [i32; 2],
    pub max_cost: [i32; 2],
}

impl Enchantment {
    fn at([base, per]: [i32; 2], level: i32) -> i32 {
        base.saturating_add(per.saturating_mul(level - 1))
    }

    pub fn min_cost(&self, level: i32) -> i32 {
        Self::at(self.min_cost, level)
    }

    pub fn max_cost(&self, level: i32) -> i32 {
        Self::at(self.max_cost, level)
    }

    /// Levels a super machine may go past the maximum (`levelExtension`, a data map upstream:
    /// all but Infinity and Mending get one).
    pub fn extension(&self) -> i32 {
        let none = ["minecraft:infinity", "minecraft:mending"];
        i32::from(!none.contains(&self.id.as_str()))
    }
}

/// An enchantment at a level.
pub type Leveled = (String, i32);

/// The game's enchantment rules, for one item where they ask of one.
pub trait Registry {
    fn get(&self, id: &str) -> Option<&Enchantment>;
    /// The registry's order.
    fn index(&self, id: &str) -> usize;
    /// `Enchantment.areCompatible`.
    fn compatible(&self, a: &str, b: &str) -> bool;
    /// `ItemStack.supportsEnchantment`: books and templates take every one.
    fn supports(&self, id: &str, item: &str) -> bool;
}

// Blaze Enchanter ---------------------------------------------------------------------------

/// The highest level the enchanter can be set to, plain and seething.
pub fn max_enchant_level(special: bool) -> i32 {
    if special { 60 } else { 30 }
}

/// What enchanting at `level` costs, in mB.
pub fn enchanting_cost(level: i32) -> i32 {
    stepped_cost(level, 10)
}

/// The level an item with enchantability `value` is enchanted at.
pub fn adjusted_level(level: i32, value: i32) -> i32 {
    let level = if value > 0 { level + 1 + value / 4 } else { level };
    ((level as f32 * 1.15).round() as i32).max(1)
}

/// The enchantments of `pool` an enchanter offers at `adjusted`, each at its highest level.
pub fn available<'a>(
    pool: impl IntoIterator<Item = &'a Enchantment>,
    adjusted: i32,
    special: bool,
) -> Vec<Leveled> {
    pool.into_iter()
        .filter_map(|e| {
            let top = e.max_level + if special { e.extension() } else { 0 };
            (1..=top)
                .rev()
                .find(|l| (e.min_cost(*l)..=e.max_cost(*l)).contains(&adjusted))
                .map(|l| (e.id.clone(), l))
        })
        .collect()
}

fn weighted(list: &[Leveled], registry: &dyn Registry, random: &mut Random<'_>) -> Option<Leveled> {
    let weight = |e: &Leveled| registry.get(&e.0).map_or(0, |e| e.weight);
    let total: u32 = list.iter().map(weight).sum();
    if total == 0 {
        return None;
    }
    let mut at = random(total);
    for entry in list {
        let weight = weight(entry);
        if at < weight {
            return Some(entry.clone());
        }
        at -= weight;
    }
    None
}

/// `selectEnchantments`: what comes out of what is offered. `level` halves with each further one;
/// `drop_one` takes one away again of several, as an enchanting table does for a book.
pub fn select(
    mut offered: Vec<Leveled>,
    mut level: i32,
    special: bool,
    drop_one: bool,
    registry: &dyn Registry,
    random: &mut Random<'_>,
) -> Vec<Leveled> {
    let mut out = Vec::new();
    let Some(first) = weighted(&offered, registry, random) else {
        return out;
    };
    out.push(first);
    while random(50) as i32 <= level {
        let last = out.last().map(|e: &Leveled| e.0.clone()).unwrap_or_default();
        offered.retain(|e| e.0 != last && (special || registry.compatible(&last, &e.0)));
        let Some(next) = weighted(&offered, registry, random) else {
            break;
        };
        out.push(next);
        level /= 2;
    }
    if drop_one && out.len() > 1 {
        out.remove(random(out.len() as u32) as usize);
    }
    out
}

/// What a blocked bolt does to a super enchanter's result: one time in two, a curse.
pub fn add_curse(result: &mut Vec<Leveled>, curses: &[String], random: &mut Random<'_>) {
    if random(2) != 0 {
        return;
    }
    let left: Vec<&String> = curses.iter().filter(|c| result.iter().all(|e| e.0 != **c)).collect();
    if !left.is_empty() {
        let curse = left[random(left.len() as u32) as usize].clone();
        result.push((curse, 1));
    }
}

// Classic Blaze Enchanter --------------------------------------------------------------------

fn classic_base(special: bool) -> i32 {
    stepped_cost(max_enchant_level(special), 20)
}

fn classic_cost_of(e: &Enchantment, level: i32, special: bool) -> i32 {
    let of = if special { e.min_cost(level) } else { e.max_cost(level) };
    classic_base(special).saturating_add(of).max(0)
}

/// What a template can put on an item: each enchantment's next level.
pub fn classic_targets(
    template: &[Leveled],
    item: &str,
    has: &[Leveled],
    special: bool,
    registry: &dyn Registry,
) -> Vec<Leveled> {
    template
        .iter()
        .filter_map(|(id, level)| {
            let e = registry.get(id)?;
            let current = level_in(has, id);
            let proposed = if special && current == *level { current + 1 } else { *level };
            let cap = e.max_level + if special { e.extension() } else { 0 };
            let fits = has.iter().all(|(other, _)| other == id || registry.compatible(id, other));
            (registry.supports(id, item) && proposed > current && proposed <= cap && fits)
                .then(|| (id.clone(), proposed))
        })
        .collect()
}

/// The dearest of the targets, in mB; 0 without one.
pub fn classic_cost(targets: &[Leveled], special: bool, registry: &dyn Registry) -> i32 {
    targets
        .iter()
        .filter_map(|(id, level)| Some(classic_cost_of(registry.get(id)?, *level, special)))
        .max()
        .unwrap_or(0)
}

/// The enchantment put on: under a blocked bolt one time in four at a level less.
pub fn classic_pick(
    targets: &[Leveled],
    template: &[Leveled],
    cursed: bool,
    registry: &dyn Registry,
    random: &mut Random<'_>,
) -> Option<Leveled> {
    let (id, level) = weighted(targets, registry, random)?;
    if cursed && random(4) == 0 {
        let level = (level_in(template, &id) - 1).max(1);
        return Some((id, level));
    }
    Some((id, level))
}

pub fn level_in(list: &[Leveled], id: &str) -> i32 {
    list.iter().find(|e| e.0 == id).map_or(0, |e| e.1)
}

/// Sets an enchantment's level in a list, 0 taking it off.
pub fn set_level(list: &mut Vec<Leveled>, id: &str, level: i32) {
    list.retain(|e| e.0 != id || level > 0);
    match list.iter_mut().find(|e| e.0 == id) {
        Some(entry) => entry.1 = level,
        None if level > 0 => list.push((id.to_owned(), level)),
        None => {}
    }
}

// Blaze Forger ---------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Merge,
    Apply,
    Extract,
}

impl Mode {
    pub fn of(value: i32) -> Self {
        match value {
            1 => Self::Apply,
            2 => Self::Extract,
            _ => Self::Merge,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Merge => "merge",
            Self::Apply => "apply",
            Self::Extract => "extract",
        }
    }
}

/// One item as the forger sees it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Piece {
    pub item: String,
    pub enchantments: Vec<Leveled>,
    pub damage: i32,
    pub max_damage: i32,
    pub repair_cost: i32,
}

impl Piece {
    pub fn is_template(&self) -> bool {
        template(&self.item).is_some()
    }

    pub fn is_book(&self) -> bool {
        self.item == ENCHANTED_BOOK
    }

    /// `isForgingAddition`.
    fn is_addition(&self, special: bool) -> bool {
        !self.enchantments.is_empty()
            && (template(&self.item) == Some(special) || self.is_book())
    }

    fn is_target(&self) -> bool {
        !self.is_template() && !self.is_book()
    }

    fn is_blank(&self) -> bool {
        self.is_template() && self.enchantments.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    CannotApply,
    Incompatible(Leveled),
    WouldNotImprove,
}

/// An enchantment that did not make it, and why.
pub type Refused = (Leveled, Refusal);

/// What two inputs come to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Forging {
    Empty,
    Missing(&'static str),
    Invalid(&'static str, Vec<Refused>),
    Ready(Forged),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Forged {
    pub primary: Piece,
    pub secondary: Option<Piece>,
    pub levels: i32,
    pub conflicting: bool,
    pub over_cap: bool,
    /// The repair cost before and after a blocked bolt.
    pub repair_cost: Option<(i32, i32)>,
    pub lost: Vec<Refused>,
}

impl Forged {
    /// What it costs, in mB.
    pub fn cost(&self) -> i32 {
        total_level_xp(self.levels)
    }
}

fn forging_levels(anvil_cost: i32, level: i32) -> i32 {
    // Java's integer half of the anvil cost.
    ((anvil_cost / 2).max(1) * level.max(1)).max(1)
}

/// `AnvilMenu.calculateIncreasedRepairCost`.
fn increased_repair_cost(cost: i32) -> i32 {
    i32::try_from(i64::from(cost.max(0)) * 2 + 1).unwrap_or(i32::MAX)
}

struct Forge<'a> {
    special: bool,
    registry: &'a dyn Registry,
    out: Forged,
}

impl Forge<'_> {
    fn conflicts(&self, id: &str, with: &[Leveled]) -> Vec<Leveled> {
        with.iter()
            .filter(|(other, _)| other != id && !self.registry.compatible(id, other))
            .cloned()
            .collect()
    }

    /// `applyEnchantments`; whether anything changed.
    fn apply(&mut self, base: &mut Piece, addition: &[Leveled]) -> bool {
        let mut changed = false;
        for (id, level) in addition {
            let Some(e) = self.registry.get(id) else {
                continue;
            };
            let refuse = |why| ((id.clone(), *level), why);
            if !self.registry.supports(id, &base.item) {
                self.out.lost.push(refuse(Refusal::CannotApply));
                continue;
            }
            let conflicts = self.conflicts(id, &base.enchantments);
            if let Some(first) = conflicts.first() {
                if !self.special {
                    self.out.lost.push(refuse(Refusal::Incompatible(first.clone())));
                    continue;
                }
                self.out.conflicting = true;
            }
            let has = level_in(&base.enchantments, id);
            let result = if has == *level { level + 1 } else { has.max(*level) };
            let cap = e.max_level + if self.special { e.extension() } else { 0 };
            let result = result.min(cap);
            if result <= has {
                self.out.lost.push(refuse(Refusal::WouldNotImprove));
                continue;
            }
            self.out.over_cap |= result > e.max_level;
            self.out.levels += conflicts.len() as i32 + forging_levels(e.anvil_cost, result);
            set_level(&mut base.enchantments, id, result);
            changed = true;
        }
        changed
    }

    /// `applyEnchantmentsToBook`: the levels as they are.
    fn write_book(&mut self, addition: &[Leveled]) -> Option<Piece> {
        let mut book = Piece {
            item: ENCHANTED_BOOK.into(),
            ..Piece::default()
        };
        for (id, level) in addition {
            let Some(e) = self.registry.get(id) else {
                continue;
            };
            let conflicts = self.conflicts(id, &book.enchantments);
            if let Some(first) = conflicts.first() {
                if !self.special {
                    let lost = ((id.clone(), *level), Refusal::Incompatible(first.clone()));
                    self.out.lost.push(lost);
                    continue;
                }
                self.out.conflicting = true;
            }
            self.out.levels += conflicts.len() as i32 + forging_levels(e.anvil_cost, *level);
            set_level(&mut book.enchantments, id, *level);
        }
        (!book.enchantments.is_empty()).then_some(book)
    }

    fn merge(&mut self, mut base: Piece, addition: &Piece) -> Result<Piece, &'static str> {
        if base.is_template() || addition.is_template() {
            let filled = |p: &Piece| p.is_template() && !p.enchantments.is_empty();
            if !filled(&base) || !filled(addition) {
                return Err("merge_requires_filled_templates");
            }
            if base.item != addition.item {
                return Err("template_type_mismatch");
            }
        } else if base.item != addition.item {
            return Err("merge_requires_matching_carriers");
        }
        let mut changed = false;
        if base.damage > 0 {
            let bonus = (i64::from(base.max_damage) * 12 / 100) as i32;
            let fix = (addition.max_damage - addition.damage).saturating_add(bonus);
            let damage = base.damage.saturating_sub(fix).max(0);
            if damage < base.damage {
                base.damage = damage;
                self.out.levels += 2;
                changed = true;
            }
        }
        changed |= self.apply(&mut base, &addition.enchantments);
        if changed { Ok(base) } else { Err("would_not_improve") }
    }

    fn put_on(&mut self, mut base: Piece, addition: &Piece) -> Result<Piece, &'static str> {
        if addition.is_template() {
            if addition.enchantments.is_empty() {
                return Err("requires_filled_template");
            }
            if base.is_template() {
                return Err("apply_requires_target_item");
            }
            if base.item == BOOK {
                return self
                    .write_book(&addition.enchantments)
                    .ok_or("enchantment_cannot_apply");
            }
        } else if addition.is_book() {
            if addition.enchantments.is_empty() {
                return Err("requires_enchanted_addition");
            }
            if base.item == BOOK || base.is_template() {
                return Err("apply_requires_target_item");
            }
        } else {
            return Err("apply_requires_enchanted_addition");
        }
        if self.apply(&mut base, &addition.enchantments) {
            Ok(base)
        } else {
            Err("enchantment_cannot_apply")
        }
    }

    fn extract(&mut self, mut base: Piece, addition: &Piece) -> Result<(Piece, Piece), &'static str> {
        if !addition.is_blank() {
            return Err("requires_blank_template");
        }
        if base.enchantments.is_empty() {
            return Err("source_has_no_enchantments");
        }
        let curse = |id: &str| self.registry.get(id).is_some_and(|e| e.curse);
        if !self.special && base.enchantments.iter().all(|e| curse(&e.0)) {
            return Err("curse_extraction_requires_super_mode");
        }
        let taken = base
            .enchantments
            .iter()
            .filter(|e| self.special || !curse(&e.0))
            .min_by_key(|e| self.registry.index(&e.0))
            .cloned();
        let Some((id, level)) = taken else {
            return Err("source_has_no_extractable_enchantments");
        };
        let Some(e) = self.registry.get(&id) else {
            return Err("source_has_no_extractable_enchantments");
        };
        let level = if self.special { level } else { level.min(e.max_level + e.extension()) };
        self.out.levels += forging_levels(e.anvil_cost, level);
        if base.is_book() && base.enchantments.len() == 1 {
            base = Piece {
                item: BOOK.into(),
                ..Piece::default()
            };
        } else {
            set_level(&mut base.enchantments, &id, 0);
        }
        let mut filled = addition.clone();
        filled.enchantments = vec![(id, level)];
        Ok((base, filled))
    }
}

/// `BlazeForgerInventory.calculateResult`.
pub fn forge(
    mode: Mode,
    special: bool,
    cursed: bool,
    first: Option<&Piece>,
    second: Option<&Piece>,
    registry: &dyn Registry,
) -> Forging {
    let (first, second) = match (first, second) {
        (None, None) => return Forging::Empty,
        (None, _) => return Forging::Missing("missing_first_input"),
        (_, None) => return Forging::Missing("missing_second_input"),
        (Some(first), Some(second)) => (first, second),
    };
    for piece in [first, second] {
        match template(&piece.item) {
            Some(true) if !special => {
                return Forging::Invalid("super_template_requires_super_mode", Vec::new());
            }
            Some(false) if special => {
                return Forging::Invalid("normal_template_requires_normal_mode", Vec::new());
            }
            _ => {}
        }
    }
    let mut forge = Forge {
        special,
        registry,
        out: Forged::default(),
    };
    let made = match mode {
        Mode::Merge => forge.merge(first.clone(), second).map(|p| (p, None)),
        Mode::Apply => forge.put_on(first.clone(), second).map(|p| (p, None)),
        Mode::Extract => forge.extract(first.clone(), second).map(|(p, t)| (p, Some(t))),
    };
    let mut out = forge.out;
    match made {
        Err(why) => Forging::Invalid(why, out.lost),
        Ok((mut primary, secondary)) => {
            if cursed {
                let before = primary.repair_cost;
                let other = secondary.as_ref().map_or(0, |s| s.repair_cost);
                primary.repair_cost = increased_repair_cost(before.max(other));
                out.repair_cost = Some((before, primary.repair_cost));
            }
            out.primary = primary;
            out.secondary = secondary;
            Forging::Ready(out)
        }
    }
}

/// The input slot an arm's item goes to (`getAutomationInsertionSlot`), whether or not it is free.
pub fn arm_slot(mode: Mode, special: bool, piece: &Piece, first_free: Option<u32>) -> Option<u32> {
    match mode {
        Mode::Merge => first_free,
        Mode::Apply if piece.is_addition(special) => Some(1),
        Mode::Apply => piece.is_target().then_some(0),
        Mode::Extract if piece.is_blank() && template(&piece.item) == Some(special) => Some(1),
        Mode::Extract => (!piece.enchantments.is_empty()).then_some(0),
    }
}

/// Whether an input is one the mode has a use for (`isExpectedAutomationInput`): an arm takes
/// back one that isn't.
pub fn expected_input(mode: Mode, special: bool, slot: u32, piece: &Piece) -> bool {
    match (mode, slot) {
        (Mode::Merge, _) => !piece.is_blank(),
        (Mode::Apply, 0) => piece.is_target(),
        (Mode::Apply, _) => piece.is_addition(special),
        (Mode::Extract, 0) => !piece.enchantments.is_empty(),
        (Mode::Extract, _) => piece.is_blank() && template(&piece.item) == Some(special),
    }
}

// Fuel -------------------------------------------------------------------------------------------

/// What an item gives a blaze machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fuel {
    pub experience: u32,
    pub special: bool,
    /// What it leaves behind.
    pub leaves: Option<&'static str>,
}

/// `ExperienceFuel.get`: upstream's data map, and an Experience Bottle emptied.
pub fn fuel(item: &str) -> Option<Fuel> {
    let of = |experience, special, leaves| {
        Some(Fuel {
            experience,
            special,
            leaves,
        })
    };
    match item {
        "create:experience_nugget" => of(3, false, None),
        "create:experience_block" => of(27, false, None),
        "create_enchantment_industry:experience_bucket" => of(1000, false, Some("minecraft:bucket")),
        "minecraft:experience_bottle" => of(10, false, Some("minecraft:glass_bottle")),
        "create_enchantment_industry:super_experience_nugget" => of(3, true, None),
        "create_enchantment_industry:super_experience_block" => of(27, true, None),
        "create_enchantment_industry:experience_cake" => of(1000, true, None),
        "create_enchantment_industry:experience_cake_slice" => of(250, true, None),
        _ => None,
    }
}

// Grindstone --------------------------------------------------------------------------------------

/// What grinding an item's enchantments off gives (`GrindstoneHelper`): half their cost, and up to
/// as much again.
pub fn grindstone_xp(cost: i32, random: &mut Random<'_>) -> i32 {
    if cost <= 0 {
        return 0;
    }
    let half = (cost + 1) / 2;
    half + random(half as u32) as i32
}

/// The repair cost left with `curses` curses that stay.
pub fn curses_repair_cost(curses: usize) -> i32 {
    (0..curses).fold(0, |cost, _| increased_repair_cost(cost))
}

/// The registry of tests, and of a world whose enchantments were not read.
#[derive(Default)]
pub struct Table {
    pub list: Vec<Enchantment>,
    pub index: BTreeMap<String, usize>,
}

impl Table {
    pub fn new(list: Vec<Enchantment>) -> Self {
        let index = list.iter().enumerate().map(|(i, e)| (e.id.clone(), i)).collect();
        Self { list, index }
    }

    pub fn get(&self, id: &str) -> Option<&Enchantment> {
        self.list.get(*self.index.get(id)?)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A few of the game's enchantments, by their own figures.
    pub struct Fake(Table);

    impl Registry for Fake {
        fn get(&self, id: &str) -> Option<&Enchantment> {
            self.0.get(id)
        }
        fn index(&self, id: &str) -> usize {
            self.0.index.get(id).copied().unwrap_or(usize::MAX)
        }
        fn compatible(&self, a: &str, b: &str) -> bool {
            let damage = ["minecraft:sharpness", "minecraft:smite"];
            a != b && !(damage.contains(&a) && damage.contains(&b))
        }
        fn supports(&self, id: &str, item: &str) -> bool {
            template(item).is_some()
                || item == ENCHANTED_BOOK
                || (item == "minecraft:diamond_sword" && id != "minecraft:infinity")
        }
    }

    pub fn fake() -> Fake {
        let e = |id: &str, max_level, weight, anvil_cost, min_cost, max_cost| Enchantment {
            id: format!("minecraft:{id}"),
            max_level,
            weight,
            anvil_cost,
            curse: id.ends_with("curse"),
            min_cost,
            max_cost,
        };
        Fake(Table::new(vec![
            e("sharpness", 5, 10, 1, [1, 11], [21, 11]),
            e("smite", 5, 5, 2, [5, 8], [25, 8]),
            e("unbreaking", 3, 5, 2, [5, 8], [55, 8]),
            e("vanishing_curse", 1, 1, 8, [25, 0], [50, 0]),
            e("infinity", 1, 1, 8, [20, 0], [50, 0]),
        ]))
    }

    fn sharp(level: i32) -> Leveled {
        ("minecraft:sharpness".into(), level)
    }

    fn smite(level: i32) -> Leveled {
        ("minecraft:smite".into(), level)
    }

    fn piece(item: &str, enchantments: &[Leveled]) -> Piece {
        Piece {
            item: item.into(),
            enchantments: enchantments.to_vec(),
            ..Piece::default()
        }
    }

    fn sword(enchantments: &[Leveled]) -> Piece {
        Piece {
            max_damage: 1561,
            ..piece("minecraft:diamond_sword", enchantments)
        }
    }

    fn run(mode: Mode, special: bool, a: &Piece, b: &Piece) -> Forging {
        forge(mode, special, false, Some(a), Some(b), &fake())
    }

    fn made(forging: Forging) -> Forged {
        match forging {
            Forging::Ready(forged) => forged,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn levels_cost_what_the_games_bar_shows() {
        // Player.getXpNeededForNextLevel and the totals the wiki's table gives.
        assert_eq!([0, 14, 15, 29, 30].map(next_level_xp), [7, 35, 37, 107, 112]);
        assert_eq!([0, 1, 16, 17, 31, 32].map(total_level_xp), [0, 7, 352, 394, 1507, 1628]);
        let mut sum = 0;
        for level in 0..60 {
            assert_eq!(total_level_xp(level), sum, "level {level}");
            sum += next_level_xp(level);
        }
    }

    #[test]
    fn enchanting_costs_a_level_for_each_ten() {
        assert_eq!(enchanting_cost(0), 0, "level 0 never runs");
        assert_eq!(enchanting_cost(10), next_level_xp(10));
        assert_eq!(enchanting_cost(11), next_level_xp(11) + next_level_xp(10));
        assert_eq!(enchanting_cost(30), 112 + 107 + 102);
    }

    #[test]
    fn the_enchanter_offers_each_enchantment_at_the_highest_level_in_reach() {
        let fake = fake();
        let sword_pool = || fake.0.list.iter().filter(|e| !e.curse && e.extension() > 0);
        // Level 30 on diamond (enchantability 10): 33 * 1.15 = 37.95.
        assert_eq!(adjusted_level(30, 10), 38);
        assert_eq!(adjusted_level(0, 0), 1);
        let plain = available(sword_pool(), 38, false);
        assert!(plain.contains(&sharp(4)) && plain.contains(&("minecraft:unbreaking".into(), 3)));
        // A super enchanter goes one past the maximum.
        assert_eq!(level_in(&available(sword_pool(), 60, true), "minecraft:sharpness"), 6);
        assert_eq!(level_in(&available(sword_pool(), 60, false), "minecraft:sharpness"), 5);
    }

    #[test]
    fn a_selection_has_no_conflicts_unless_super() {
        let fake = fake();
        let offered = vec![sharp(4), smite(4)];
        let mut zero = |_| 0;
        assert_eq!(select(offered.clone(), 38, false, false, &fake, &mut zero), [sharp(4)]);
        assert_eq!(
            select(offered.clone(), 38, true, false, &fake, &mut zero),
            [sharp(4), smite(4)]
        );
        assert_eq!(select(offered, 38, true, true, &fake, &mut zero), [smite(4)], "one off a book");
        assert!(select(Vec::new(), 38, true, true, &fake, &mut zero).is_empty());
    }

    #[test]
    fn a_blocked_bolt_curses_half_the_results_once() {
        let curses = ["minecraft:vanishing_curse".to_owned()];
        let mut result = vec![sharp(4)];
        add_curse(&mut result, &curses, &mut |_| 1);
        assert_eq!(result, [sharp(4)]);
        add_curse(&mut result, &curses, &mut |_| 0);
        assert_eq!(result.len(), 2);
        add_curse(&mut result, &curses, &mut |_| 0);
        assert_eq!(result.len(), 2, "it already has it");
    }

    #[test]
    fn a_classic_enchanter_only_offers_what_improves_the_item() {
        let fake = fake();
        let targets = |template: &[Leveled], has: &[Leveled], special| {
            classic_targets(template, "minecraft:diamond_sword", has, special, &fake)
        };
        assert_eq!(targets(&[sharp(3)], &[], false), [sharp(3)]);
        assert!(targets(&[sharp(3)], &[sharp(3)], false).is_empty());
        assert_eq!(targets(&[sharp(3)], &[sharp(3)], true), [sharp(4)]);
        assert_eq!(targets(&[sharp(5)], &[sharp(5)], true), [sharp(6)]);
        assert!(targets(&[sharp(6)], &[sharp(6)], true).is_empty(), "past the cap");
        assert!(targets(&[sharp(3)], &[smite(1)], true).is_empty(), "it conflicts");
        assert_eq!(classic_cost(&[], false, &fake), 0);
        // 112 + 107 for thirty levels, and Sharpness III's maximum cost.
        assert_eq!(classic_cost(&[sharp(3)], false, &fake), 219 + 43);
        let cursed = classic_pick(&[sharp(4)], &[sharp(3)], true, &fake, &mut |_| 0);
        assert_eq!(cursed, Some(sharp(2)));
    }

    #[test]
    fn merging_raises_equal_levels_and_only_a_super_forger_joins_what_conflicts() {
        let (a, b) = (sword(&[sharp(5)]), sword(&[sharp(5), smite(5)]));
        assert_eq!(
            run(Mode::Merge, false, &a, &b),
            Forging::Invalid(
                "would_not_improve",
                vec![
                    (sharp(5), Refusal::WouldNotImprove),
                    (smite(5), Refusal::Incompatible(sharp(5))),
                ]
            )
        );
        let forged = made(run(Mode::Merge, true, &a, &b));
        assert_eq!(forged.primary.enchantments, [sharp(6), smite(5)]);
        assert!(forged.conflicting && forged.over_cap);
        // Sharpness VI: 6; Smite V: 5, and 1 for the conflict.
        assert_eq!(forged.levels, 12);
        assert_eq!(forged.cost(), total_level_xp(12));
    }

    #[test]
    fn merging_repairs_equipment() {
        let worn = |damage| Piece {
            damage,
            ..sword(&[])
        };
        // 61 left of the second and 12% of 1561.
        let forged = made(run(Mode::Merge, false, &worn(1000), &worn(1500)));
        assert_eq!((forged.primary.damage, forged.levels), (1000 - 61 - 187, 2));
        assert_eq!(made(run(Mode::Merge, false, &worn(100), &worn(0))).primary.damage, 0);
        let other = piece("minecraft:stick", &[]);
        assert!(matches!(
            run(Mode::Merge, false, &worn(1000), &other),
            Forging::Invalid("merge_requires_matching_carriers", _)
        ));
    }

    #[test]
    fn templates_go_on_items_and_books_and_come_off_them() {
        let template_of = |list: &[Leveled]| piece(TEMPLATE, list);
        let forged = made(run(Mode::Apply, false, &sword(&[]), &template_of(&[sharp(3)])));
        assert_eq!(forged.primary.enchantments, [sharp(3)]);
        let forged = made(run(Mode::Apply, false, &piece(BOOK, &[]), &template_of(&[sharp(3)])));
        assert_eq!(forged.primary, piece(ENCHANTED_BOOK, &[sharp(3)]));

        let forged = made(run(Mode::Extract, false, &sword(&[smite(2), sharp(3)]), &template_of(&[])));
        assert_eq!(forged.primary.enchantments, [smite(2)], "the registry's first comes off");
        assert_eq!(forged.secondary, Some(template_of(&[sharp(3)])));
        let forged = made(run(
            Mode::Extract,
            false,
            &piece(ENCHANTED_BOOK, &[sharp(3)]),
            &template_of(&[]),
        ));
        assert_eq!(forged.primary, piece(BOOK, &[]));

        let cursed = sword(&[("minecraft:vanishing_curse".into(), 1)]);
        assert_eq!(
            run(Mode::Extract, false, &cursed, &template_of(&[])),
            Forging::Invalid("curse_extraction_requires_super_mode", Vec::new())
        );
        made(run(Mode::Extract, true, &cursed, &piece(SUPER_TEMPLATE, &[])));
        assert_eq!(
            run(Mode::Extract, true, &cursed, &template_of(&[])),
            Forging::Invalid("normal_template_requires_normal_mode", Vec::new())
        );
    }

    #[test]
    fn a_blocked_bolt_raises_the_repair_cost() {
        let mut worn = sword(&[]);
        worn.repair_cost = 3;
        let addition = piece(SUPER_TEMPLATE, &[sharp(3)]);
        let forged = made(forge(Mode::Apply, true, true, Some(&worn), Some(&addition), &fake()));
        assert_eq!((forged.primary.repair_cost, forged.repair_cost), (7, Some((3, 7))));
        assert_eq!(forge(Mode::Merge, false, false, None, None, &fake()), Forging::Empty);
        assert_eq!(
            forge(Mode::Merge, false, false, Some(&worn), None, &fake()),
            Forging::Missing("missing_second_input")
        );
    }

    #[test]
    fn arms_put_each_item_where_the_mode_wants_it() {
        let filled = piece(TEMPLATE, &[sharp(1)]);
        let blank = piece(TEMPLATE, &[]);
        let sword = sword(&[sharp(1)]);
        assert_eq!(arm_slot(Mode::Merge, false, &sword, Some(1)), Some(1));
        assert_eq!(arm_slot(Mode::Apply, false, &filled, None), Some(1));
        assert_eq!(arm_slot(Mode::Apply, true, &filled, None), None, "a plain template");
        assert_eq!(arm_slot(Mode::Apply, false, &sword, None), Some(0));
        assert_eq!(arm_slot(Mode::Extract, false, &blank, None), Some(1));
        assert_eq!(arm_slot(Mode::Extract, false, &sword, None), Some(0));
        assert!(!expected_input(Mode::Merge, false, 0, &blank));
        assert!(!expected_input(Mode::Apply, false, 0, &filled));
        assert!(expected_input(Mode::Extract, false, 1, &blank));
    }

    #[test]
    fn grinding_gives_half_the_cost_and_up_to_as_much_again() {
        assert_eq!(grindstone_xp(0, &mut |_| 0), 0);
        assert_eq!(grindstone_xp(21, &mut |_| 0), 11);
        assert_eq!(grindstone_xp(21, &mut |n| n - 1), 21);
        assert_eq!([0, 1, 2].map(curses_repair_cost), [0, 1, 3]);
    }

    #[test]
    fn super_experience_is_the_special_fuel() {
        assert_eq!(fuel("create:experience_nugget").map(|f| (f.experience, f.special)), Some((3, false)));
        assert_eq!(
            fuel("create_enchantment_industry:experience_cake").map(|f| (f.experience, f.special)),
            Some((1000, true))
        );
        assert_eq!(fuel("create:blaze_cake"), None);
    }
}
