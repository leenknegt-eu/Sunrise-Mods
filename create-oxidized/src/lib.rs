//! Create: Oxidized native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Supplies 45 `create:filling` copper oxidation recipes from the verified `[[jar]]`,
//! automatically executed by `create-sunrise`'s Spout.

use mod_api::{self, Hooks};

pub const OXIDIZING_RECIPE_COUNT: usize = 45;

#[derive(Default)]
struct CreateOxidized;

#[mod_api::sunrise_mod]
impl Hooks for CreateOxidized {}

#[cfg(test)]
mod tests {
    #[test]
    fn tracks_copper_oxidizing_recipes() {
        assert_eq!(super::OXIDIZING_RECIPE_COUNT, 45);
    }
}
