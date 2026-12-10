//! The currency denominations, ported from upstream's `content/backend/Coin.java`.
//!
//! A spur is the base unit; each coin is worth a fixed number of spurs. All
//! arithmetic is in spurs, as upstream's bank balances are.

/// Upstream's `Coin` enum, in ordinal order (the order saved in block entity data).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Coin {
    Spur,
    Bevel,
    Sprocket,
    Cog,
    Crown,
    Sun,
}

impl Coin {
    /// Every denomination, low to high (upstream's `values()` order).
    pub const ALL: [Coin; 6] = [
        Coin::Spur,
        Coin::Bevel,
        Coin::Sprocket,
        Coin::Cog,
        Coin::Crown,
        Coin::Sun,
    ];

    /// The denomination at upstream's ordinal, clamped to the ends: an
    /// out-of-range index is corrupt data, where upstream would throw.
    pub fn from_ordinal(ordinal: i32) -> Coin {
        if ordinal <= 0 {
            return Coin::Spur;
        }
        Coin::ALL
            .get(ordinal as usize)
            .copied()
            .unwrap_or(Coin::Sun)
    }

    pub fn ordinal(self) -> usize {
        self as usize
    }

    /// Worth in spurs: 1, 8, 16, 64, 512, 4096.
    pub const fn value(self) -> i32 {
        match self {
            Coin::Spur => 1,
            Coin::Bevel => 8,
            Coin::Sprocket => 16,
            Coin::Cog => 64,
            Coin::Crown => 512,
            Coin::Sun => 4096,
        }
    }

    /// The item id upstream registers for this coin.
    pub const fn item_id(self) -> &'static str {
        match self {
            Coin::Spur => "numismatics:spur",
            Coin::Bevel => "numismatics:bevel",
            Coin::Sprocket => "numismatics:sprocket",
            Coin::Cog => "numismatics:cog",
            Coin::Crown => "numismatics:crown",
            Coin::Sun => "numismatics:sun",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Coin::Spur => "spur",
            Coin::Bevel => "bevel",
            Coin::Sprocket => "sprocket",
            Coin::Cog => "cog",
            Coin::Crown => "crown",
            Coin::Sun => "sun",
        }
    }

    /// The translation key upstream uses for the coin's name.
    pub fn translation_key(self) -> String {
        format!("item.numismatics.{}", self.name())
    }

    /// Upstream's item rarity: common for the three small coins, uncommon for
    /// a cog, rare for a crown and epic for a sun. The item declarations in
    /// `data/` name it; no Rust caller reads it yet.
    #[allow(dead_code)]
    pub fn rarity(self) -> &'static str {
        match self {
            Coin::Spur | Coin::Bevel | Coin::Sprocket => "common",
            Coin::Cog => "uncommon",
            Coin::Crown => "rare",
            Coin::Sun => "epic",
        }
    }

    /// Upstream's `getCoinFromName`: an exact name match, or `None`.
    pub fn from_name(name: &str) -> Option<Coin> {
        Coin::ALL.into_iter().find(|coin| coin.name() == name)
    }

    /// Convert `amount` of this coin to spurs (`amount * value`).
    ///
    /// Java multiplies `int`s and wraps on overflow; this wraps the same way
    /// rather than panicking in a debug build.
    pub fn to_spurs(self, amount: i32) -> i32 {
        amount.wrapping_mul(self.value())
    }

    /// Convert a spur amount to this coin: `(coins, remainder spurs)`, as
    /// upstream's `convert(int)`. Java's `%` and `/` truncate toward zero, and
    /// so do Rust's.
    pub fn convert(self, amount: i32) -> (i32, i32) {
        if self == Coin::Spur {
            return (amount, 0);
        }
        let value = self.value();
        let remainder = amount % value;
        let converted = (amount - remainder) / value;
        (converted, remainder)
    }

    /// `convert(int)` capped at `max` of this coin: the rest stays in spurs.
    #[allow(dead_code)] // Part of the coin API; the machines that use it are not all ported.
    pub fn convert_capped(self, amount: i32, max: i32) -> (i32, i32) {
        if self == Coin::Spur {
            return (amount, 0);
        }
        let value = self.value();
        let remainder = amount % value;
        let mut converted = (amount - remainder) / value;
        let mut remainder = remainder;
        if converted > max {
            remainder += (converted - max) * value;
            converted = max;
        }
        (converted, remainder)
    }

    /// Upstream's `closest`: the denomination closest to `value` in spurs,
    /// preferring the later (larger) one on a tie.
    #[allow(dead_code)] // Part of the coin API; the machines that use it are not all ported.
    pub fn closest(value: i32) -> Coin {
        let mut closest = Coin::Spur;
        for coin in Coin::ALL {
            if (coin.value() - value).abs() <= (closest.value() - value).abs() {
                closest = coin;
            }
        }
        closest
    }

    /// Every denomination high to low (upstream's `valuesHighToLow`).
    pub fn values_high_to_low() -> impl Iterator<Item = Coin> {
        Coin::ALL.into_iter().rev()
    }

    /// Upstream's `getCoinsFromSpurAmount`: the amount broken into the fewest
    /// coins, as `(coin, count)` pairs high to low, one entry per denomination.
    #[allow(dead_code)] // Part of the coin API; the machines that use it are not all ported.
    pub fn coins_from_spur_amount(spur_amount: i32) -> Vec<(Coin, i32)> {
        let mut remaining = spur_amount;
        let mut coins = Vec::with_capacity(Coin::ALL.len());
        for coin in Coin::values_high_to_low() {
            let (amount, rest) = coin.convert(remaining);
            coins.push((coin, amount));
            remaining = rest;
        }
        coins
    }
}

#[cfg(test)]
mod tests {
    use super::Coin;

    #[test]
    fn values_follow_the_upstream_ladder() {
        let values: Vec<i32> = Coin::ALL.iter().map(|c| c.value()).collect();
        assert_eq!(values, vec![1, 8, 16, 64, 512, 4096]);
    }

    #[test]
    fn to_spurs_multiplies_and_wraps_like_java() {
        assert_eq!(Coin::Cog.to_spurs(3), 192);
        assert_eq!(Coin::Sun.to_spurs(0), 0);
        // Java int overflow wraps; a debug build must not panic.
        assert_eq!(Coin::Sun.to_spurs(i32::MAX), i32::MAX.wrapping_mul(4096));
    }

    #[test]
    fn convert_splits_into_coins_and_remainder() {
        assert_eq!(Coin::Cog.convert(130), (2, 2));
        assert_eq!(Coin::Crown.convert(511), (0, 511));
        assert_eq!(Coin::Spur.convert(7), (7, 0));
        // Java truncates toward zero for negative amounts.
        assert_eq!(Coin::Cog.convert(-130), (-2, -2));
    }

    #[test]
    fn convert_capped_keeps_the_excess_in_spurs() {
        assert_eq!(Coin::Cog.convert_capped(130, 1), (1, 66));
        assert_eq!(Coin::Cog.convert_capped(130, 5), (2, 2));
        assert_eq!(Coin::Spur.convert_capped(7, 2), (7, 0));
    }

    #[test]
    fn closest_prefers_the_larger_on_a_tie() {
        assert_eq!(Coin::closest(0), Coin::Spur);
        // Spur is 3 away and Bevel 4: no tie yet.
        assert_eq!(Coin::closest(4), Coin::Spur);
        // 12 is 4 from Sprocket and 4 from Bevel; the later one wins the tie.
        assert_eq!(Coin::closest(12), Coin::Sprocket);
        assert_eq!(Coin::closest(4100), Coin::Sun);
    }

    #[test]
    fn coins_from_spur_amount_uses_each_denomination_once() {
        let coins = Coin::coins_from_spur_amount(4096 + 512 + 64 + 3);
        assert_eq!(
            coins,
            vec![
                (Coin::Sun, 1),
                (Coin::Crown, 1),
                (Coin::Cog, 1),
                (Coin::Sprocket, 0),
                (Coin::Bevel, 0),
                (Coin::Spur, 3),
            ]
        );
        // Their spur total is the input.
        let total: i32 = coins.iter().map(|(c, n)| c.to_spurs(*n)).sum();
        assert_eq!(total, 4096 + 512 + 64 + 3);
    }

    #[test]
    fn name_lookups_round_trip() {
        for coin in Coin::ALL {
            assert_eq!(Coin::from_name(coin.name()), Some(coin));
            assert_eq!(Coin::from_ordinal(coin.ordinal() as i32), coin);
        }
        assert_eq!(Coin::from_name("dollar"), None);
        assert_eq!(Coin::from_ordinal(-1), Coin::Spur);
        assert_eq!(Coin::from_ordinal(99), Coin::Sun);
    }
}
