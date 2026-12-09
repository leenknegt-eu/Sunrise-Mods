//! The jar tank: 4,000 mB holding one fluid at a time.
//!
//! The placed jar's tank is the block entity's engine-managed `fluids` list
//! (`Registrar::block_fluids`); the jar item carries the same contents in its
//! `minecraft:custom_data` under `Tank`, as `{Fluid: "<id>", Amount: <mB>}`.
//! This module is the plain logic both sides share, so `cargo test` runs it
//! without the game.

use mod_api::{Compound, JavaString, Tag};

/// The jar's capacity in millibuckets (upstream `JarBlockEntity.CAPACITY`).
pub const CAPACITY: u32 = 4000;
/// The most one jar-to-jar hand transfer moves (upstream drains cap at 1,000 mB).
pub const TRANSFER: u32 = 1000;
/// The block entity compound key the engine keeps the tanks under.
pub const BLOCK_TANKS: &str = "fluids";
/// The item custom-data key the jar item keeps its tank under.
pub const ITEM_TANK: &str = "Tank";

/// One jar's tank contents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tank {
    /// The fluid's canonical id, `None` when empty.
    pub fluid: Option<String>,
    /// Millibuckets, 0 when empty.
    pub amount: u32,
}

impl Tank {
    /// A tank holding `amount` mB of `fluid`, bounded by [`CAPACITY`].
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn of(fluid: &str, amount: u32) -> Self {
        let mut tank = Self::default();
        tank.fill(fluid, amount);
        tank
    }

    /// Whether it holds nothing.
    pub fn is_empty(&self) -> bool {
        self.fluid.is_none() || self.amount == 0
    }

    /// How much more of `fluid` it can take: 0 when it holds another fluid.
    pub fn space(&self, fluid: &str) -> u32 {
        match &self.fluid {
            Some(held) if held != fluid => 0,
            _ => CAPACITY.saturating_sub(self.amount),
        }
    }

    /// Puts up to `amount` of `fluid` in: how much went. A tank holding another fluid takes none.
    pub fn fill(&mut self, fluid: &str, amount: u32) -> u32 {
        if amount == 0 || fluid == "minecraft:empty" {
            return 0;
        }
        let accepted = amount.min(self.space(fluid));
        if accepted == 0 {
            return 0;
        }
        self.fluid = Some(fluid.to_owned());
        self.amount = self.amount.saturating_add(accepted);
        accepted
    }

    /// Takes up to `amount` of `fluid` out: how much came out. Another fluid takes nothing.
    pub fn drain(&mut self, fluid: &str, amount: u32) -> u32 {
        if self.fluid.as_deref() != Some(fluid) {
            return 0;
        }
        let out = amount.min(self.amount);
        self.amount -= out;
        if self.amount == 0 {
            self.fluid = None;
        }
        out
    }

    /// Reads `key` from an NBT compound, as the item's `Tank` or one `fluids` entry.
    pub fn read(compound: &Compound, key: &str) -> Self {
        let Some(Tag::Compound(entry)) = compound.get(&JavaString::from(key)) else {
            return Self::default();
        };
        Self::read_entry(entry)
    }

    /// Reads one `{Fluid, Amount}` entry.
    pub fn read_entry(entry: &Compound) -> Self {
        let amount = match entry.get(&JavaString::from("Amount")) {
            Some(Tag::Int(amount)) if *amount > 0 => (*amount as u32).min(CAPACITY),
            _ => 0,
        };
        let fluid = match entry.get(&JavaString::from("Fluid")) {
            Some(Tag::String(fluid)) if amount > 0 => {
                let fluid = fluid.to_string_lossy();
                (fluid != "minecraft:empty").then_some(fluid)
            }
            _ => None,
        };
        match fluid {
            Some(fluid) => Self {
                fluid: Some(fluid),
                amount,
            },
            None => Self::default(),
        }
    }

    /// Reads the first tank of a block entity's engine-managed `fluids` list.
    pub fn read_block(compound: &Compound) -> Self {
        let Some(Tag::List(list)) = compound.get(&JavaString::from(BLOCK_TANKS)) else {
            return Self::default();
        };
        match list.first() {
            Some(Tag::Compound(entry)) => Self::read_entry(entry),
            _ => Self::default(),
        }
    }

    /// Writes `key` as `{Fluid, Amount}`, an empty tank as `minecraft:empty` and 0.
    pub fn write(&self, compound: &mut Compound, key: &str) {
        let mut entry = Compound::new();
        entry.insert(
            JavaString::from("Fluid"),
            Tag::String(JavaString::from(
                self.fluid.as_deref().unwrap_or("minecraft:empty"),
            )),
        );
        entry.insert(
            JavaString::from("Amount"),
            Tag::Int(i32::try_from(self.amount).unwrap_or(i32::MAX)),
        );
        compound.insert(JavaString::from(key), Tag::Compound(entry));
    }

    /// Writes the block entity's `fluids` list with this one tank.
    pub fn write_block(&self, compound: &mut Compound) {
        let mut entry = Compound::new();
        entry.insert(
            JavaString::from("Fluid"),
            Tag::String(JavaString::from(
                self.fluid.as_deref().unwrap_or("minecraft:empty"),
            )),
        );
        entry.insert(
            JavaString::from("Amount"),
            Tag::Int(i32::try_from(self.amount).unwrap_or(i32::MAX)),
        );
        compound.insert(
            JavaString::from(BLOCK_TANKS),
            Tag::List(vec![Tag::Compound(entry)]),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_to_capacity_and_refuses_another_fluid() {
        let mut tank = Tank::default();
        assert_eq!(tank.fill("create_factory:nectar", 500), 500);
        assert_eq!(tank.amount, 500);
        assert_eq!(tank.fill("create_factory:nectar", 5000), 3500);
        assert_eq!(tank.amount, CAPACITY);
        assert_eq!(tank.fill("create_factory:spread", 100), 0);
        assert_eq!(tank.fluid.as_deref(), Some("create_factory:nectar"));
    }

    #[test]
    fn drains_only_what_it_holds_and_empties() {
        let mut tank = Tank::of("create_factory:sweet_berries_jam", 250);
        assert_eq!(tank.drain("create_factory:spread", 100), 0);
        assert_eq!(tank.drain("create_factory:sweet_berries_jam", 100), 100);
        assert_eq!(tank.amount, 150);
        assert_eq!(tank.drain("create_factory:sweet_berries_jam", 1000), 150);
        assert!(tank.is_empty());
        assert_eq!(tank.fluid, None);
    }

    #[test]
    fn the_item_tank_round_trips_through_nbt() {
        let mut compound = Compound::new();
        let tank = Tank::of("create_factory:glow_berries_jam", 1234);
        tank.write(&mut compound, ITEM_TANK);
        assert_eq!(Tank::read(&compound, ITEM_TANK), tank);
        // An empty tank reads back empty, not as a fluid named minecraft:empty.
        Tank::default().write(&mut compound, ITEM_TANK);
        assert_eq!(Tank::read(&compound, ITEM_TANK), Tank::default());
    }

    #[test]
    fn the_block_tank_reads_the_first_fluids_entry() {
        let mut compound = Compound::new();
        Tank::of("create_factory:spread", 750).write_block(&mut compound);
        assert_eq!(
            Tank::read_block(&compound),
            Tank::of("create_factory:spread", 750)
        );
        // A missing or malformed list is empty rather than a panic.
        assert_eq!(Tank::read_block(&Compound::new()), Tank::default());
        compound.insert(JavaString::from(BLOCK_TANKS), Tag::Int(0));
        assert_eq!(Tank::read_block(&compound), Tank::default());
    }

    #[test]
    fn a_saved_amount_is_bounded_by_capacity() {
        let mut entry = Compound::new();
        entry.insert(
            JavaString::from("Fluid"),
            Tag::String(JavaString::from("create_factory:nectar")),
        );
        entry.insert(JavaString::from("Amount"), Tag::Int(999_999));
        assert_eq!(Tank::read_entry(&entry).amount, CAPACITY);
    }
}
