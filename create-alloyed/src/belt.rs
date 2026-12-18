//! Bronze and steel casings on Create's belt.
//!
//! Upstream mixes into Create's `BeltBlock`, `BeltBlockEntity` and `BeltModel`
//! (`BeltBlockMixin`, `ModSpriteShifts`): its casing items case a belt as
//! Create's andesite and brass do, the belt keeps the casing, and its model
//! shifts `create:block/belt/brass_belt_casing` to the metal's belt-casing
//! sprite with the metal's own cover over a covered horizontal belt. Here
//! that is `create::api::blocks::register_belt_casing`, once per casing.
//!
//! The sprites are in the block atlas through `assets/minecraft/atlases/blocks.json`
//! (no model of the jar uses them); the cover models are the jar's own
//! `models/block/belt_cover/*`.

use crate::encasing::{BRONZE_CASING, STEEL_CASING};
use mod_api::Registrar;

/// One casing: its block (and item, the same id), the sprite shifted onto
/// Create's casing models, and the cover models along x and z.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Casing {
    pub block: &'static str,
    pub sprite: &'static str,
    pub cover_x: &'static str,
    pub cover_z: &'static str,
}

/// `ModSpriteShifts` and the jar's `belt_cover` models.
pub const CASINGS: [Casing; 2] = [
    Casing {
        block: BRONZE_CASING,
        sprite: "alloyed:block/bronze_belt_casing",
        cover_x: "alloyed:block/belt_cover/bronze_belt_cover_x",
        cover_z: "alloyed:block/belt_cover/bronze_belt_cover_z",
    },
    Casing {
        block: STEEL_CASING,
        sprite: "alloyed:block/steel_belt_casing",
        cover_x: "alloyed:block/belt_cover/steel_belt_cover_x",
        cover_z: "alloyed:block/belt_cover/steel_belt_cover_z",
    },
];

/// Called on both sides from `Hooks::register`.
pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    for c in CASINGS {
        use create::api::blocks::{BeltCasing, register_belt_casing};
        let casing = BeltCasing::new(c.block, c.sprite, c.cover_x, c.cover_z);
        if let Err(e) = register_belt_casing(r, c.block, casing) {
            log::warn!("alloyed: belt casing {}: {e}", c.block);
        }
    }
    #[cfg(test)]
    let _ = r;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_id(id: &str) -> bool {
        let Some((ns, path)) = id.split_once(':') else {
            return false;
        };
        !ns.is_empty()
            && !path.is_empty()
            && ns.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(c))
            && path
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./".contains(c))
    }

    #[test]
    fn both_casings_are_registered_with_their_own_metal() {
        let blocks: Vec<_> = CASINGS.iter().map(|c| c.block).collect();
        assert_eq!(blocks, [BRONZE_CASING, STEEL_CASING]);
        for c in CASINGS {
            let metal = c.block.strip_prefix("alloyed:").unwrap().strip_suffix("_casing").unwrap();
            assert_eq!(c.sprite, format!("alloyed:block/{metal}_belt_casing"));
            assert_eq!(c.cover_x, format!("alloyed:block/belt_cover/{metal}_belt_cover_x"));
            assert_eq!(c.cover_z, format!("alloyed:block/belt_cover/{metal}_belt_cover_z"));
            for id in [c.block, c.sprite, c.cover_x, c.cover_z] {
                assert!(is_id(id), "{id}");
                assert!(id.starts_with("alloyed:"), "{id}: the API refuses other namespaces");
            }
        }
    }

    /// No model of the jar names the belt-casing sprites, so the port's atlas
    /// file must, or the shifted casing draws as the missing texture.
    #[test]
    fn the_block_atlas_holds_every_casing_sprite() {
        let atlas = include_str!("../assets/minecraft/atlases/blocks.json");
        for c in CASINGS {
            assert!(atlas.contains(&format!("\"resource\": \"{}\"", c.sprite)), "{}", c.sprite);
        }
    }

    /// The casings are declared blocks of the port (with their items), so
    /// the world-open check finds both block and item.
    #[test]
    fn the_casings_are_declared_blocks() {
        for c in CASINGS {
            let path = c.block.strip_prefix("alloyed:").unwrap();
            let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join(format!("data/alloyed/sunrise/block/{path}.json"));
            assert!(file.is_file(), "{} has no declaration", c.block);
        }
    }
}
