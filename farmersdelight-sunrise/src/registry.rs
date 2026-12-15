//! Registration: load conditions now; block-entity types, parts and payloads in later tasks.
use crate::{config, ids};
use mod_api::*;

/// `ported_farmersdelight:vanilla_crates_enabled`: true while the crop crates are enabled.
/// Takes no arguments; the reference's Fabric condition is argument-free too.
pub struct VanillaCratesEnabled;

impl LoadCondition for VanillaCratesEnabled {
    fn test(&self, _args: &serde_json::Value) -> Result<bool, ConditionError> {
        Ok(config::vanilla_crop_crates_enabled())
    }
}

pub fn register_load_conditions(registrar: &mut dyn mod_api::Registrar) {
    registrar.register_load_condition(
        ids::VANILLA_CRATES_ENABLED,
        VanillaCratesEnabled,
    );
}

/// Block-entity types and their Parts (PORT_PLAN §6.4 step 4).
pub fn register(
    registrar: &mut dyn Registrar,
    recipes: &std::sync::Arc<crate::recipes::RecipeTables>,
    removed_skillets: &crate::blocks::skillet::Removed,
    pots: &crate::blocks::cooking_pot::SharedRef,
) {
    use crate::blocks::cutting_board;
    let board = registrar
        .block_entity_type(cutting_board::ID)
        .blocks(&[cutting_board::ID])
        .build();
    let item_particle = registrar.particle_key("minecraft:item");
    registrar
        .block_entity_part(
            &board,
            cutting_board::CuttingBoard {
                recipes: recipes.clone(),
                item_particle,
            },
        )
        .expect("cutting board block entity type");
    let stove = registrar
        .block_entity_type(crate::blocks::stove::ID)
        .blocks(&[crate::blocks::stove::ID])
        .build();
    let smoke = registrar.particle_key("minecraft:smoke");
    let flame = registrar.particle_key("minecraft:flame");
    registrar
        .block_entity_part(
            &stove,
            crate::blocks::stove::Stove {
                smoke,
                flame,
                client_ticks: Default::default(),
            },
        )
        .expect("stove block entity type");
    let skillet_block = registrar
        .block_entity_type(crate::blocks::skillet::ID)
        .blocks(&[crate::blocks::skillet::ID])
        .build();
    registrar
        .block_entity_part(
            &skillet_block,
            crate::blocks::skillet::Skillet {
                removed: removed_skillets.clone(),
            },
        )
        .expect("skillet block entity type");
    use crate::blocks::cooking_pot;
    let pot = registrar
        .block_entity_type(cooking_pot::ID)
        .blocks(&[cooking_pot::ID])
        .build();
    // FD's three particle types, registered at their first use (M3-09); providers are carried.
    let steam = registrar.particle_key("farmersdelight:steam");
    let _ = crate::items::foods::STAR.set(registrar.particle_key("farmersdelight:star"));
    let _ = registrar.particle_key("farmersdelight:sparkle");
    let bubble_pop = registrar.particle_key("minecraft:bubble_pop");
    registrar
        .block_entity_part(
            &pot,
            cooking_pot::CookingPot {
                recipes: recipes.clone(),
                shared: pots.clone(),
                bubble_pop,
                steam,
                client_ticks: Default::default(),
            },
        )
        .expect("cooking pot block entity type");
    registrar.menu_part(cooking_pot::MENU, cooking_pot::CookingPotMenu);
    cooking_pot::register_screen(registrar);
    let skillet = registrar.item_key(crate::items::skillet::ITEM);
    registrar.item_part(skillet, crate::items::skillet::SkilletItem);
    let pot_item = registrar.item_key(crate::blocks::cooking_pot::ID);
    registrar.item_part(pot_item, crate::blocks::cooking_pot::CookingPotItem);
}

/// Item storage of the mod's block entities (`ModContainer`).
/// Every block `container` answers for, declared at registration (Sunrise's
/// `DefaultCapabilitiesRegistrar::block_container`; at Horizon this was the `block_entity_container` hook).
pub fn register_containers(registrar: &mut dyn Registrar) {
    use crate::blocks::{basket, cabinet, cooking_pot, cutting_board, skillet, stove};
    let ids = [
        cutting_board::ID,
        stove::ID,
        skillet::ID,
        cooking_pot::ID,
        basket::WOODEN,
        basket::BAMBOO,
    ]
    .into_iter()
    .chain(cabinet::IDS.iter().copied());
    for id in ids {
        let container = container(id).expect("every listed block has a container");
        let key = registrar.block_key(id);
        registrar.block_container(&key, container);
    }
}

pub fn container(block: &str) -> Option<ModContainer> {
    match block {
        // One slot, open to automation on every face (Fabric Transfer, all sides).
        crate::blocks::cutting_board::ID => Some(ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![0],
            menu: None,
            ..Default::default()
        }),
        // Six one-item slots used as the block entity's storage only. Refabricated registers no
        // `ItemStorage.SIDED` for the stove (only the cutting board, cabinet, pot and basket), so no
        // face reaches them: a hopper could otherwise stack items past FD's one-item slot limit.
        crate::blocks::stove::ID => Some(ModContainer {
            slots: crate::blocks::stove::SLOTS,
            menu: None,
            ..Default::default()
        }),
        // The skillet's one slot is storage only too (no `ItemStorage.SIDED` in Refabricated).
        crate::blocks::skillet::ID => Some(ModContainer {
            slots: 1,
            menu: None,
            ..Default::default()
        }),
        // CookingPotItemHandler: the top reaches the ingredients (in and out), every other side
        // puts into the container slot and takes from the output.
        crate::blocks::cooking_pot::ID => {
            use crate::blocks::cooking_pot::{CONTAINER, INPUTS, MENU, OUTPUT, SLOTS};
            let sides = vec![CONTAINER, OUTPUT];
            Some(ModContainer {
                slots: SLOTS,
                faces: [
                    sides.clone(),
                    (0..INPUTS).collect(),
                    sides.clone(),
                    sides.clone(),
                    sides.clone(),
                    sides,
                ],
                inputs: (0..INPUTS).chain([CONTAINER]).collect(),
                outputs: (0..INPUTS).chain([OUTPUT]).collect(),
                menu: Some(MENU.into()),
                ..Default::default()
            })
        }
        crate::blocks::basket::WOODEN | crate::blocks::basket::BAMBOO => {
            Some(crate::blocks::basket::container())
        }
        id if crate::blocks::cabinet::is_cabinet(id) => Some(crate::blocks::cabinet::container()),
        _ => None,
    }
}
