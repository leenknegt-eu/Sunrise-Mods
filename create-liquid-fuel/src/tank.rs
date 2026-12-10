//! The blaze burner's liquid "stomach": a 1000 mB tank saved in the burner's block entity data.
//!
//! The upstream mixes a `SmartFluidTank` into `BlazeBurnerBlockEntity` and saves it under
//! `Stomach` as a fluid stack. This port keeps the same key and shape
//! (`{FluidName, Amount}`) in the block entity's own compound, so its contents save and load
//! with the chunk; the plain model here is unit-tested apart from the game.

use mod_api::{Compound, Tag};

/// What the stomach holds, in millibuckets (the upstream's `SmartFluidTank(1000)`).
pub const CAPACITY: u32 = 1000;
/// The compound's key in the block entity's saved data.
pub const TANK_KEY: &str = "Stomach";
const FLUID_KEY: &str = "FluidName";
const AMOUNT_KEY: &str = "Amount";

/// One fluid tank: a fluid id and an amount, empty when either is missing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tank {
    fluid: Option<String>,
    amount: u32,
}

impl Tank {
    /// The fluid and amount held, or `None` when empty.
    pub fn fluid(&self) -> Option<(&str, u32)> {
        self.fluid
            .as_deref()
            .filter(|_| self.amount > 0)
            .map(|fluid| (fluid, self.amount))
    }

    /// The amount of `fluid` that still fits: the whole capacity when empty, the rest only for
    /// the fluid already held.
    pub fn space(&self, fluid: &str) -> u32 {
        if self.amount == 0 {
            CAPACITY
        } else if self.fluid.as_deref() == Some(fluid) {
            CAPACITY - self.amount
        } else {
            0
        }
    }

    /// The tank's capacity for `fluid`, not its free space (`getCapacityAsLong`): the whole
    /// capacity for `None` and for a fluid it is empty or holds, nothing for another fluid.
    pub fn capacity_for(&self, fluid: Option<&str>) -> u32 {
        match fluid {
            None => CAPACITY,
            Some(fluid) if self.amount == 0 || self.fluid.as_deref() == Some(fluid) => CAPACITY,
            Some(_) => 0,
        }
    }

    /// Puts up to `amount` of `fluid` in, answering how much went in. The caller decides
    /// whether `fluid` is a fuel.
    pub fn insert(&mut self, fluid: &str, amount: u32) -> u32 {
        let accepted = amount.min(self.space(fluid));
        if accepted == 0 {
            return 0;
        }
        self.fluid = Some(fluid.to_owned());
        self.amount += accepted;
        accepted
    }

    /// Takes up to `amount` of `fluid` out, answering how much came out.
    pub fn extract(&mut self, fluid: &str, amount: u32) -> u32 {
        if self.fluid.as_deref() != Some(fluid) || self.amount == 0 {
            return 0;
        }
        let taken = amount.min(self.amount);
        self.amount -= taken;
        if self.amount == 0 {
            self.fluid = None;
        }
        taken
    }

    /// Reads the tank from a block entity's saved data; empty when absent or malformed.
    pub fn read(data: &Compound) -> Self {
        let Some(Tag::Compound(stomach)) = data.get(&TANK_KEY.into()) else {
            return Self::default();
        };
        let fluid = match stomach.get(&FLUID_KEY.into()) {
            Some(Tag::String(id)) => id.to_string_lossy(),
            _ => return Self::default(),
        };
        let amount = match stomach.get(&AMOUNT_KEY.into()) {
            Some(Tag::Int(amount)) => (*amount).clamp(0, CAPACITY as i32) as u32,
            _ => 0,
        };
        // A nameless amount would wedge the tank: nothing could be inserted into it or
        // drained from it, since no resource names what it holds.
        if fluid.is_empty() {
            return Self::default();
        }
        Self {
            fluid: (amount > 0).then_some(fluid),
            amount,
        }
    }

    /// The compound to merge into the block entity's saved data.
    pub fn write(&self) -> Compound {
        Compound::from([(
            TANK_KEY.into(),
            Tag::Compound(Compound::from([
                (
                    FLUID_KEY.into(),
                    Tag::String(self.fluid.as_deref().unwrap_or_default().into()),
                ),
                (AMOUNT_KEY.into(), Tag::Int(self.amount.min(CAPACITY) as i32)),
            ])),
        )])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tank_fills_to_capacity_with_one_fluid() {
        let mut tank = Tank::default();
        assert_eq!(tank.insert("minecraft:lava", 400), 400);
        assert_eq!(tank.fluid(), Some(("minecraft:lava", 400)));
        assert_eq!(tank.insert("minecraft:water", 100), 0, "another fluid is refused");
        assert_eq!(tank.insert("minecraft:lava", 1000), 600, "only the room left");
        assert_eq!(tank.fluid(), Some(("minecraft:lava", 1000)));
        assert_eq!(tank.insert("minecraft:lava", 1), 0);
    }

    #[test]
    fn extracting_empties_the_tank_and_its_fluid() {
        let mut tank = Tank::default();
        tank.insert("minecraft:lava", 500);
        assert_eq!(tank.extract("minecraft:water", 10), 0);
        assert_eq!(tank.extract("minecraft:lava", 200), 200);
        assert_eq!(tank.fluid(), Some(("minecraft:lava", 300)));
        assert_eq!(tank.extract("minecraft:lava", 1000), 300);
        assert_eq!(tank.fluid(), None);
        assert_eq!(tank.space("minecraft:water"), CAPACITY);
    }

    #[test]
    fn a_tank_round_trips_through_saved_data() {
        let mut tank = Tank::default();
        tank.insert("createaddition:seed_oil", 321);
        let data = tank.write();
        assert_eq!(Tank::read(&data), tank);
        // Another mod's key is left alone by a merge of ours.
        let mut other = Compound::from([("BurnerState".into(), Tag::Int(7))]);
        for (key, value) in tank.write() {
            other.insert(key, value);
        }
        assert_eq!(Tank::read(&other), tank);
        assert_eq!(other.get(&"BurnerState".into()), Some(&Tag::Int(7)));
    }

    #[test]
    fn malformed_or_absent_data_reads_empty() {
        assert_eq!(Tank::read(&Compound::new()), Tank::default());
        let wrong_amount = Compound::from([(
            TANK_KEY.into(),
            Tag::Compound(Compound::from([
                (FLUID_KEY.into(), Tag::String("minecraft:lava".into())),
                (AMOUNT_KEY.into(), Tag::String("lots".into())),
            ])),
        )]);
        assert_eq!(Tank::read(&wrong_amount), Tank::default());
        let negative = Compound::from([(
            TANK_KEY.into(),
            Tag::Compound(Compound::from([
                (FLUID_KEY.into(), Tag::String("minecraft:lava".into())),
                (AMOUNT_KEY.into(), Tag::Int(-5)),
            ])),
        )]);
        assert_eq!(Tank::read(&negative), Tank::default());
        // A nameless amount is dropped rather than kept: no resource names it, so keeping
        // it would refuse every later insert and extract.
        let nameless = Compound::from([(
            TANK_KEY.into(),
            Tag::Compound(Compound::from([
                (FLUID_KEY.into(), Tag::String("".into())),
                (AMOUNT_KEY.into(), Tag::Int(500)),
            ])),
        )]);
        let mut tank = Tank::read(&nameless);
        assert_eq!(tank, Tank::default());
        assert_eq!(tank.insert("minecraft:lava", 100), 100);
    }

    #[test]
    fn capacity_is_the_tank_limit_not_the_free_space() {
        let mut tank = Tank::default();
        assert_eq!(tank.capacity_for(None), CAPACITY);
        assert_eq!(tank.capacity_for(Some("minecraft:lava")), CAPACITY);
        tank.insert("minecraft:lava", 400);
        // Not the 600 mB left: capacity is what the tank holds of the fluid, not free space.
        assert_eq!(tank.space("minecraft:lava"), 600);
        assert_eq!(tank.capacity_for(Some("minecraft:lava")), CAPACITY);
        assert_eq!(tank.capacity_for(None), CAPACITY);
        assert_eq!(tank.capacity_for(Some("minecraft:water")), 0);
    }
}
