//! The 19 world fluids' client sprites (`dev.flomik.delightfulcreators.fluid.ModFluidsTypes`).
//!
//! A fluid's look (`data/delightfulcreators/sunrise/fluid/<name>.json`) holds its tint and the
//! surface-at-rest sprite; the flowing and overlay sprites are registered here, as upstream
//! passes them to its `BaseFluidType`. Melon juice and apple cider reuse vanilla water's
//! textures; every other fluid draws its own.

use mod_api::FluidModel;

/// One fluid's three sprites, after `ModFluidsTypes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sprites {
    /// The fluid's registry path in this mod's namespace (`tomato_sauce`).
    pub name: &'static str,
    /// Surface-at-rest sprite.
    pub still: &'static str,
    /// Flowing and side sprite.
    pub flowing: &'static str,
    /// Side sprite against glass or leaves.
    pub overlay: &'static str,
}

const WATER_STILL: &str = "minecraft:block/water_still";
const WATER_FLOW: &str = "minecraft:block/water_flow";

/// Every fluid in registration order, with the sprites upstream gives it.
pub const SPRITES: [Sprites; 19] = [
    Sprites {
        name: "tomato_sauce",
        still: "delightfulcreators:block/tomato_sauce_still",
        flowing: "delightfulcreators:block/tomato_sauce_flow",
        overlay: "delightfulcreators:block/tomato_sauce_still",
    },
    Sprites {
        name: "hot_cocoa",
        still: "delightfulcreators:block/hot_cocoa_still",
        flowing: "delightfulcreators:block/hot_cocoa_flow",
        overlay: "delightfulcreators:block/hot_cocoa_still",
    },
    Sprites {
        name: "melon_juice",
        still: WATER_STILL,
        flowing: WATER_FLOW,
        overlay: WATER_STILL,
    },
    Sprites {
        name: "apple_cider",
        still: WATER_STILL,
        flowing: WATER_FLOW,
        overlay: WATER_STILL,
    },
    Sprites {
        name: "beetroot_soup",
        still: "delightfulcreators:block/beetroot_soup_still",
        flowing: "delightfulcreators:block/beetroot_soup_flow",
        overlay: "delightfulcreators:block/beetroot_soup_still",
    },
    Sprites {
        name: "chicken_soup",
        still: "delightfulcreators:block/chicken_soup_still",
        flowing: "delightfulcreators:block/chicken_soup_flow",
        overlay: "delightfulcreators:block/chicken_soup_still",
    },
    Sprites {
        name: "noodle_soup",
        still: "delightfulcreators:block/noodle_soup_still",
        flowing: "delightfulcreators:block/noodle_soup_flow",
        overlay: "delightfulcreators:block/noodle_soup_still",
    },
    Sprites {
        name: "pumpkin_soup",
        still: "delightfulcreators:block/pumpkin_soup_still",
        flowing: "delightfulcreators:block/pumpkin_soup_flow",
        overlay: "delightfulcreators:block/pumpkin_soup_still",
    },
    Sprites {
        name: "vegetable_soup",
        still: "delightfulcreators:block/vegetable_soup_still",
        flowing: "delightfulcreators:block/vegetable_soup_flow",
        overlay: "delightfulcreators:block/vegetable_soup_still",
    },
    Sprites {
        name: "fish_stew",
        still: "delightfulcreators:block/fish_stew_still",
        flowing: "delightfulcreators:block/fish_stew_flow",
        overlay: "delightfulcreators:block/fish_stew_still",
    },
    Sprites {
        name: "beef_stew",
        still: "delightfulcreators:block/beef_stew_still",
        flowing: "delightfulcreators:block/beef_stew_flow",
        overlay: "delightfulcreators:block/beef_stew_still",
    },
    Sprites {
        name: "rabbit_stew",
        still: "delightfulcreators:block/rabbit_stew_still",
        flowing: "delightfulcreators:block/rabbit_stew_flow",
        overlay: "delightfulcreators:block/rabbit_stew_still",
    },
    Sprites {
        name: "mushroom_stew",
        still: "delightfulcreators:block/mushroom_stew_still",
        flowing: "delightfulcreators:block/mushroom_stew_flow",
        overlay: "delightfulcreators:block/mushroom_stew_still",
    },
    Sprites {
        name: "glow_berry_custard",
        still: "delightfulcreators:block/glow_berry_custard_still",
        flowing: "delightfulcreators:block/glow_berry_custard_flow",
        overlay: "delightfulcreators:block/glow_berry_custard_still",
    },
    Sprites {
        name: "ratatouille",
        still: "delightfulcreators:block/ratatouille_still",
        flowing: "delightfulcreators:block/ratatouille_flow",
        overlay: "delightfulcreators:block/ratatouille_still",
    },
    Sprites {
        name: "dog_food",
        still: "delightfulcreators:block/dog_food_still",
        flowing: "delightfulcreators:block/dog_food_flow",
        overlay: "delightfulcreators:block/dog_food_still",
    },
    Sprites {
        name: "baked_cod_stew",
        still: "delightfulcreators:block/baked_cod_stew_still",
        flowing: "delightfulcreators:block/baked_cod_stew_flow",
        overlay: "delightfulcreators:block/baked_cod_stew_still",
    },
    Sprites {
        name: "bone_broth",
        still: "delightfulcreators:block/bone_broth_still",
        flowing: "delightfulcreators:block/bone_broth_flow",
        overlay: "delightfulcreators:block/bone_broth_still",
    },
    Sprites {
        name: "cooked_rice",
        still: "delightfulcreators:block/cooked_rice_still",
        flowing: "delightfulcreators:block/cooked_rice_flow",
        overlay: "delightfulcreators:block/cooked_rice_still",
    },
];

/// The `FluidModel` of `sprites`, naming the fluid by its full registry id.
pub fn model(sprites: Sprites) -> FluidModel {
    let mut model = FluidModel::default();
    model.fluid = format!("delightfulcreators:{}", sprites.name);
    model.still = Some(sprites.still.to_owned());
    model.flowing = Some(sprites.flowing.to_owned());
    model.overlay = Some(sprites.overlay.to_owned());
    model
}

/// `Hooks::register_fluid_models`: one model per fluid, in registration order.
pub fn models() -> impl Iterator<Item = FluidModel> {
    SPRITES.into_iter().map(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fluid_has_one_model() {
        let models: Vec<_> = models().collect();
        assert_eq!(models.len(), 19);
        for (model, sprites) in models.iter().zip(SPRITES) {
            assert_eq!(model.fluid, format!("delightfulcreators:{}", sprites.name));
        }
    }

    #[test]
    fn fluid_names_are_unique() {
        let mut seen = std::collections::BTreeSet::new();
        for sprites in SPRITES {
            assert!(seen.insert(sprites.name), "{} twice", sprites.name);
        }
    }

    #[test]
    fn melon_juice_and_apple_cider_draw_water() {
        for sprites in SPRITES {
            let water = matches!(sprites.name, "melon_juice" | "apple_cider");
            assert_eq!(sprites.still == WATER_STILL, water, "{}", sprites.name);
            assert_eq!(sprites.flowing == WATER_FLOW, water, "{}", sprites.name);
        }
    }

    #[test]
    fn every_other_fluid_draws_its_own_sprites() {
        for sprites in SPRITES {
            if matches!(sprites.name, "melon_juice" | "apple_cider") {
                continue;
            }
            assert_eq!(
                sprites.still,
                format!("delightfulcreators:block/{}_still", sprites.name)
            );
            assert_eq!(
                sprites.flowing,
                format!("delightfulcreators:block/{}_flow", sprites.name)
            );
            assert_eq!(sprites.overlay, sprites.still);
        }
    }

    #[test]
    fn a_model_keeps_all_three_sprites() {
        let sprites = SPRITES[0];
        let model = model(sprites);
        assert_eq!(model.still.as_deref(), Some(sprites.still));
        assert_eq!(model.flowing.as_deref(), Some(sprites.flowing));
        assert_eq!(model.overlay.as_deref(), Some(sprites.overlay));
    }
}
