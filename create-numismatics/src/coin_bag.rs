//! The coin bags the machines move money through, ported from upstream's
//! `content/coins/CoinBag.java`, `DiscreteCoinBag`, `MergingCoinBag` and
//! `LinkedMergingCoinBag`.
//!
//! A *discrete* bag counts each denomination separately (a depositor's slot
//! storage); a *merging* bag is one spur total that converts on demand (a bank
//! account's balance).

#![allow(dead_code)] // The coin-bag model is exercised by its tests; the menus that use it are not all ported.

use crate::coin::Coin;
use mod_api::{Compound, Tag};
use std::collections::BTreeMap;

/// Upstream's `CoinBag`: a store of coin counts and their spur value.
pub trait CoinBag {
    fn add(&mut self, coin: Coin, count: i32);
    fn subtract(&mut self, coin: Coin, count: i32);
    fn set(&mut self, coin: Coin, count: i32, spur_remainder: i32);
    /// `(amount of this coin, remainder spurs)`.
    fn get(&self, coin: Coin) -> (i32, i32);
    fn value(&self) -> i32;
    fn is_empty(&self) -> bool {
        self.value() == 0
    }
    fn save(&self) -> Compound;
    fn load(&mut self, tag: &Compound);
    fn clear(&mut self);
}

/// Upstream's `DiscreteCoinBag`: one count per denomination.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DiscreteCoinBag {
    coins: BTreeMap<Coin, i32>,
    value: i32,
}

impl DiscreteCoinBag {
    pub fn new() -> DiscreteCoinBag {
        DiscreteCoinBag::default()
    }

    pub fn of(coins: impl IntoIterator<Item = (Coin, i32)>) -> DiscreteCoinBag {
        let mut bag = DiscreteCoinBag::default();
        for (coin, count) in coins {
            bag.add(coin, count);
        }
        bag
    }

    /// The count of one denomination, without the conversion `get` does.
    pub fn get_discrete(&self, coin: Coin) -> i32 {
        self.coins.get(&coin).copied().unwrap_or(0)
    }

    /// `setDiscrete`.
    pub fn set_discrete(&mut self, coin: Coin, count: i32) {
        self.set(coin, count, 0);
    }

    fn calculate_value(&mut self) {
        self.value = self
            .coins
            .iter()
            .map(|(coin, count)| coin.to_spurs(*count))
            .sum();
    }
}

impl CoinBag for DiscreteCoinBag {
    fn add(&mut self, coin: Coin, count: i32) {
        let current = self.get_discrete(coin);
        self.coins.insert(coin, current + count);
        self.calculate_value();
    }

    fn subtract(&mut self, coin: Coin, count: i32) {
        let current = self.get_discrete(coin);
        self.coins.insert(coin, (current - count).max(0));
        self.calculate_value();
    }

    fn set(&mut self, coin: Coin, count: i32, spur_remainder: i32) {
        // Upstream logs a warning for a nonzero remainder; the count is all a
        // discrete bag can hold.
        let _ = spur_remainder;
        self.coins.insert(coin, count.max(0));
        self.calculate_value();
    }

    fn get(&self, coin: Coin) -> (i32, i32) {
        (self.get_discrete(coin), 0)
    }

    fn value(&self) -> i32 {
        self.value
    }

    /// Upstream's `save`: one int per non-empty denomination, named by the coin.
    fn save(&self) -> Compound {
        let mut tag = Compound::new();
        for (coin, count) in &self.coins {
            if *count > 0 {
                tag.insert(coin.name().into(), Tag::Int(*count));
            }
        }
        tag
    }

    fn load(&mut self, tag: &Compound) {
        self.coins.clear();
        for coin in Coin::ALL {
            if let Some(Tag::Int(count)) = tag.get(&coin.name().into()) {
                self.coins.insert(coin, *count);
            }
        }
        self.calculate_value();
    }

    fn clear(&mut self) {
        self.coins.clear();
        self.value = 0;
    }
}

/// Upstream's `MergingCoinBag`: one spur total.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergingCoinBag {
    value: i32,
}

impl MergingCoinBag {
    pub fn new(value: i32) -> MergingCoinBag {
        MergingCoinBag { value }
    }

    /// `setRaw`, which a linked bag overrides.
    fn set_raw(&mut self, value: i32) {
        self.value = value;
    }
}

impl CoinBag for MergingCoinBag {
    fn add(&mut self, coin: Coin, count: i32) {
        let value = self.value() + coin.to_spurs(count);
        self.set_raw(value);
    }

    fn subtract(&mut self, coin: Coin, count: i32) {
        let value = (self.value() - coin.to_spurs(count)).max(0);
        self.set_raw(value);
    }

    fn set(&mut self, coin: Coin, count: i32, spur_remainder: i32) {
        self.set_raw(coin.to_spurs(count.max(0)) + spur_remainder);
    }

    fn get(&self, coin: Coin) -> (i32, i32) {
        coin.convert(self.value())
    }

    fn value(&self) -> i32 {
        self.value
    }

    /// Upstream saves it under `CoinValue`.
    fn save(&self) -> Compound {
        Compound::from([("CoinValue".into(), Tag::Int(self.value()))])
    }

    fn load(&mut self, tag: &Compound) {
        let value = match tag.get(&"CoinValue".into()) {
            Some(Tag::Int(value)) => *value,
            _ => 0,
        };
        self.set_raw(value);
    }

    fn clear(&mut self) {
        self.set_raw(0);
    }
}

/// Upstream's `LinkedMergingCoinBag.FunctionalLinkedMergingCoinBag`: a merging
/// bag whose value is another store's, read and written through closures.
pub struct LinkedMergingCoinBag<G, S> {
    getter: G,
    setter: S,
}

impl<G: Fn() -> i32, S: Fn(i32)> LinkedMergingCoinBag<G, S> {
    pub fn new(getter: G, setter: S) -> Self {
        Self { getter, setter }
    }
}

impl<G: Fn() -> i32, S: Fn(i32)> CoinBag for LinkedMergingCoinBag<G, S> {
    fn add(&mut self, coin: Coin, count: i32) {
        let value = self.value() + coin.to_spurs(count);
        (self.setter)(value);
    }

    fn subtract(&mut self, coin: Coin, count: i32) {
        let value = (self.value() - coin.to_spurs(count)).max(0);
        (self.setter)(value);
    }

    fn set(&mut self, coin: Coin, count: i32, spur_remainder: i32) {
        (self.setter)(coin.to_spurs(count.max(0)) + spur_remainder);
    }

    fn get(&self, coin: Coin) -> (i32, i32) {
        coin.convert(self.value())
    }

    fn value(&self) -> i32 {
        (self.getter)()
    }

    fn save(&self) -> Compound {
        Compound::from([("CoinValue".into(), Tag::Int(self.value()))])
    }

    fn load(&mut self, tag: &Compound) {
        let value = match tag.get(&"CoinValue".into()) {
            Some(Tag::Int(value)) => *value,
            _ => 0,
        };
        (self.setter)(value);
    }

    fn clear(&mut self) {
        (self.setter)(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_discrete_bag_counts_each_denomination() {
        let mut bag = DiscreteCoinBag::new();
        assert!(bag.is_empty());
        bag.add(Coin::Cog, 2);
        bag.add(Coin::Spur, 3);
        assert_eq!(bag.get_discrete(Coin::Cog), 2);
        assert_eq!(bag.value(), 131);
        bag.subtract(Coin::Cog, 1);
        assert_eq!(bag.value(), 67);
        // Subtracting more than it holds floors at zero.
        bag.subtract(Coin::Spur, 100);
        assert_eq!(bag.get_discrete(Coin::Spur), 0);
        assert_eq!(bag.value(), 64);
        bag.set_discrete(Coin::Crown, 1);
        assert_eq!(bag.value(), 576);
    }

    #[test]
    fn a_discrete_bag_round_trips_through_nbt() {
        let bag = DiscreteCoinBag::of([(Coin::Bevel, 3), (Coin::Sun, 1)]);
        let tag = bag.save();
        let mut read = DiscreteCoinBag::new();
        read.load(&tag);
        assert_eq!(read, bag);
        read.clear();
        assert!(read.is_empty());
    }

    #[test]
    fn a_merging_bag_converts_its_total() {
        let mut bag = MergingCoinBag::new(0);
        bag.add(Coin::Cog, 2);
        bag.add(Coin::Spur, 5);
        assert_eq!(bag.value(), 133);
        assert_eq!(bag.get(Coin::Cog), (2, 5));
        assert_eq!(bag.get(Coin::Sun), (0, 133));
        bag.subtract(Coin::Cog, 3);
        assert_eq!(bag.value(), 0);
        bag.set(Coin::Bevel, 2, 1);
        assert_eq!(bag.value(), 17);
    }

    #[test]
    fn a_merging_bag_round_trips_through_nbt() {
        let bag = MergingCoinBag::new(4096 + 7);
        let tag = bag.save();
        let mut read = MergingCoinBag::new(0);
        read.load(&tag);
        assert_eq!(read, bag);
        read.load(&Compound::new());
        assert_eq!(read.value(), 0);
    }

    #[test]
    fn a_linked_bag_reads_and_writes_its_delegate() {
        use std::cell::Cell;
        let store = Cell::new(64);
        let mut bag = LinkedMergingCoinBag::new(|| store.get(), |value| store.set(value));
        assert_eq!(bag.value(), 64);
        bag.add(Coin::Cog, 1);
        assert_eq!(store.get(), 128);
        assert_eq!(bag.get(Coin::Cog), (2, 0));
        bag.load(&Compound::from([("CoinValue".into(), Tag::Int(9))]));
        assert_eq!(store.get(), 9);
        bag.clear();
        assert_eq!(store.get(), 0);
    }

    #[test]
    fn a_bag_and_its_total_stay_in_step() {
        // Every mutation keeps the cached spur total equal to the counts.
        let mut bag = DiscreteCoinBag::new();
        for coin in Coin::ALL {
            bag.add(coin, 3);
        }
        let recomputed: i32 = Coin::ALL
            .into_iter()
            .map(|c| c.to_spurs(bag.get_discrete(c)))
            .sum();
        assert_eq!(bag.value(), recomputed);
    }
}
