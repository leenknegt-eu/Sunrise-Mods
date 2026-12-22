//! The zinc and creative casings on Create's belt (`BeltBlockMixin`, `BeltModelMixin`): the
//! casing puts on as Create's andesite and brass do, and the belt draws it from the casing's
//! sprite and covers.
//!
//! Upstream also takes Create's copper, railway, industrial iron, weathered iron, refined
//! radiance and shadow steel. `register_belt_casing` refuses another mod's blocks and items, so
//! those six can't be registered.
//!
//! No model names the sprites, so `assets/minecraft/atlases/blocks.json` does.

use mod_api::Registrar;

/// The port's own casings: the block, the sprite shifted onto Create's belt casing, and the
/// covers along x and z.
const CASINGS: [[&str; 4]; 2] = [
    [
        "createcasing:zinc_casing",
        "createcasing:block/belt_casing/zinc",
        "createcasing:block/belt_cover/zinc_belt_cover_x",
        "createcasing:block/belt_cover/zinc_belt_cover_z",
    ],
    [
        "createcasing:creative_casing",
        "createcasing:block/belt_casing/creative",
        "createcasing:block/belt_cover/creative_belt_cover_x",
        "createcasing:block/belt_cover/creative_belt_cover_z",
    ],
];

pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    for [block, sprite, cover_x, cover_z] in CASINGS {
        use create::api::blocks::{BeltCasing, register_belt_casing};
        // Refused only for an id outside the port's namespace.
        let _ = register_belt_casing(r, block, BeltCasing::new(block, sprite, cover_x, cover_z));
    }
    #[cfg(test)]
    let _ = r;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_belt_casing_is_declared_and_its_sprites_are_in_the_atlas() {
        let atlas = include_str!("../assets/minecraft/atlases/blocks.json");
        for [block, sprite, cover_x, cover_z] in CASINGS {
            let name = block.strip_prefix("createcasing:").unwrap();
            let casing = name.strip_suffix("_casing").unwrap();
            let file = format!("data/createcasing/sunrise/block/{name}.json");
            let text = std::fs::read_to_string(&file).expect(&file);
            assert!(text.contains("\"item\": true"), "{block}");
            assert_eq!(sprite, format!("createcasing:block/belt_casing/{casing}"));
            for (cover, axis) in [(cover_x, "x"), (cover_z, "z")] {
                let model = format!("createcasing:block/belt_cover/{casing}_belt_cover_{axis}");
                assert_eq!(cover, model);
            }
            for sprite in [sprite.to_owned(), format!("createcasing:block/belt_cover/{casing}")] {
                assert!(atlas.contains(&format!("\"{sprite}\"")), "{sprite}");
            }
        }
    }
}
