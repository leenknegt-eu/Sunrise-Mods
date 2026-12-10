//! The mod's configuration values. Upstream reads them from Create's config
//! files; the port keeps upstream's defaults, which are what a fresh install
//! has, and does not read config files yet.

use crate::coin::Coin;

/// `CServer.starter_*`: how many of each coin a player's first account gets.
/// Upstream's defaults are all zero.
pub fn starter_coins() -> [(Coin, i32); 6] {
    [
        (Coin::Spur, 0),
        (Coin::Bevel, 0),
        (Coin::Sprocket, 0),
        (Coin::Cog, 0),
        (Coin::Crown, 0),
        (Coin::Sun, 0),
    ]
}

/// `CCommon.referenceCoin`: the coin a value is described in.
pub fn reference_coin() -> Coin {
    Coin::Cog
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_upstream() {
        assert_eq!(
            starter_coins().map(|(coin, n)| (coin, n)),
            [
                (Coin::Spur, 0),
                (Coin::Bevel, 0),
                (Coin::Sprocket, 0),
                (Coin::Cog, 0),
                (Coin::Crown, 0),
                (Coin::Sun, 0),
            ]
        );
        assert_eq!(reference_coin(), Coin::Cog);
    }
}
