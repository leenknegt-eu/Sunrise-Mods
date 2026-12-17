//! Registration of the mod's Parts, block entity types and recipe types.

use crate::blocks::frozen;
use crate::recipes::{Kind, RecipeTables};
use mod_api::*;
use std::sync::Arc;

pub fn register(registrar: &mut dyn Registrar, recipes: &Arc<RecipeTables>) {
    // Ratatouille's six processing types. A raw serializer of the same id loads their files
    // (the converted ones from the jar) without interpreting them; the mod reads them back
    // from the recipe manager.
    for kind in Kind::ALL {
        registrar.register_recipe_type(kind.id());
        registrar.register_raw_recipe_serializer(kind.id(), kind.id());
    }

    crate::blocks::declared::register(registrar);
    crate::blocks::demolder::register(registrar, recipes);
    crate::blocks::irrigation::register(registrar);

    // `ChefHatWithGogglesItem`: worn in the head slot it counts as Create's goggles
    // (`GogglesItem.addIsWearingPredicate`).
    #[cfg(not(test))]
    if let Err(e) = create::api::goggles::add_wearing_item("ratatouille:chef_hat_with_goggles") {
        log::error!("the chef hat with goggles was refused as goggles: {e}");
    }

    let bottle = registrar.item_key("ratatouille:compost_tea_bottle");
    registrar.item_part(bottle, crate::items::CompostTeaBottle);
    // NoPlaceBucketItem: the buckets of cake batter, egg yolk, bio gas and melon juice.
    for bucket in [
        "ratatouille:cake_batter_bucket",
        "ratatouille:egg_yolk_bucket",
        "ratatouille:bio_gas_bucket",
        "ratatouille:melon_juice_fluid_bucket",
    ] {
        let key = registrar.item_key(bucket);
        registrar.item_part(key, crate::items::NoPlaceBucket);
    }

    let end_rod = registrar.particle_key("minecraft:end_rod");
    crate::blocks::thresher::register(registrar, recipes);
    let frozen = registrar
        .block_entity_type(frozen::ID)
        .blocks(&[frozen::ID])
        .build();
    registrar
        .block_entity_part(
            &frozen,
            frozen::Frozen {
                recipes: recipes.clone(),
                end_rod,
            },
        )
        .expect("frozen block entity part");
}
