//! Registers the generated content tables as block behaviours.

use crate::content_data;
use crate::{
    bite, candle, conditions, display, empty, generic, handcraft, placement, remainders, storage,
    storage_items,
};
use mod_api::{ModFluidTanks, Registrar};

/// Attaches each block's behaviour. Called once at startup on both sides.
pub fn register(r: &mut dyn Registrar) {
    conditions::register(r);
    let particles = display::Particles::request(r);
    for def in content_data::DISPLAY {
        display::register(r, def, &particles);
        placement::register(r, def.block, false);
    }
    for def in content_data::BITES {
        bite::register(r, def);
        placement::register(r, def.block, false);
    }
    let smoke = r.particle_key("minecraft:smoke");
    let flame = r.particle_key("minecraft:small_flame");
    for def in content_data::CANDLES {
        candle::register(r, def, smoke, flame);
        placement::register(r, def.block, false);
    }
    for (kind, block) in [
        (empty::EmptyKind::Plate, "createfood:plate_block"),
        (empty::EmptyKind::SmallPlate, "createfood:small_plate_block"),
        (empty::EmptyKind::Bowl, "createfood:bowl_block"),
        (empty::EmptyKind::LargeBowl, "createfood:large_bowl_block"),
        (empty::EmptyKind::Bottle, "createfood:bottle_block"),
    ] {
        empty::register(r, kind, block);
        placement::register(r, block, false);
    }
    placement::register(r, "createfood:cloth_sack", true);
    placement::register(r, "createfood:ration_box", true);
    storage::register(r);
    remainders::register(r);
    handcraft::request_particles(r);
    // The ration box eats from the item by default; the cloth sack opens its
    // item menu instead, which this port does not have.
    let ration_box = r.item_key("createfood:ration_box");
    r.item_part(ration_box, storage_items::StorageItemPart);
    generic::register(r);
    placement::register(r, generic::PLATE, false);
    placement::register(r, generic::BOWL, false);
    // A lone large bowl holds four buckets of one fluid.
    let large_bowl = r.block_key("createfood:large_bowl_block");
    let bowl_type = r
        .block_entity_type("large_bowl")
        .blocks(&["large_bowl_block"])
        .build();
    let _ = r.block_entity_part(&bowl_type, crate::large_bowl::LargeBowlEntity);
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![4000];
    tanks.faces = std::array::from_fn(|_| vec![0]);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    r.block_fluids(&large_bowl, tanks);
}

#[cfg(test)]
mod tests {
    use crate::{content_data, tooltips_data};

    #[test]
    fn generated_tables_are_sorted_for_binary_search() {
        assert!(content_data::DISPLAY.windows(2).all(|w| w[0].block < w[1].block));
        assert!(content_data::BITES.windows(2).all(|w| w[0].block < w[1].block));
        assert!(content_data::CANDLES.windows(2).all(|w| w[0].block < w[1].block));
        assert!(tooltips_data::TIPS.windows(2).all(|w| w[0].item < w[1].item));
    }

    #[test]
    fn every_display_item_is_declared_or_foreign() {
        for def in content_data::DISPLAY {
            if let Some(path) = def.item.strip_prefix("createfood:") {
                let root = concat!(env!("CARGO_MANIFEST_DIR"), "/data/createfood/sunrise");
                assert!(
                    std::path::Path::new(&format!("{root}/item/{path}.json")).exists()
                        || std::path::Path::new(&format!("{root}/block/{path}.json")).exists(),
                    "{} shows undeclared {}",
                    def.block,
                    def.item
                );
            } else {
                assert!(def.item.contains(':'), "{} has no namespaced item", def.block);
            }
        }
    }

    #[test]
    fn every_candle_sits_on_a_seven_serving_cake() {
        for def in content_data::CANDLES {
            let cake = content_data::BITES
                .iter()
                .find(|b| b.block == def.cake)
                .unwrap();
            assert_eq!(cake.max_bites, 7, "{}", def.cake);
        }
    }

    #[test]
    fn every_display_block_id_is_a_declared_block() {
        for def in content_data::DISPLAY {
            assert!(
                std::path::Path::new(&format!(
                    "{}/data/createfood/sunrise/block/{}.json",
                    env!("CARGO_MANIFEST_DIR"),
                    def.block.strip_prefix("createfood:").unwrap()
                ))
                .exists(),
                "{} is not declared",
                def.block
            );
        }
    }
}
