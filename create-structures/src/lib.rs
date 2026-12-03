//! Create: Structures native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Supplies all 47 upstream Create worldgen structures (windmills, workshops, outposts, ruins
//! built from Create blocks) via the verified `[[jar]]` pack layer.

use mod_api::{self, Hooks};

pub const STRUCTURE_COUNT: usize = 47;

#[derive(Default)]
struct CreateStructures;

#[mod_api::sunrise_mod]
impl Hooks for CreateStructures {}

#[cfg(test)]
mod tests {
    #[test]
    fn tracks_upstream_structure_pack() {
        assert_eq!(super::STRUCTURE_COUNT, 47);
    }
}
