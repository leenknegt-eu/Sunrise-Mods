//! `WrenchMaterialSwapRecipe`: the smithing-table swap of one wrench part's material.
//!
//! Upstream registers the recipe as a `SmithingRecipe` and the smithing table matches it
//! through its recipe manager. Sunrise's `prepare_smithing` hook runs when the smithing table
//! has no vanilla result, so this port matches the loaded swap recipes itself against the
//! menu's template, base and addition slots, and proposes the result. Taking it consumes the
//! three inputs through vanilla's own `SmithingMenu.onTake`, as upstream's does.

use crate::material;
use mod_api::{Host, ItemStack, PrepareSmithingEvent, Recipe, ServerHost};

/// One decoded `extendedwrenches:wrench_material_swap` recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwapRecipe {
    /// `<namespace>:<path>` of the recipe file.
    pub id: String,
    /// The part it dresses (`WrenchMaterialSwapRecipe.part`).
    pub part: material::WrenchPart,
    /// The material registry id it applies (`materialLocation`).
    pub material: String,
    /// Its template ingredient, as the recipe file's JSON text.
    pub template: String,
    /// Its addition ingredient, as the recipe file's JSON text.
    pub addition: String,
}

/// Decode one loaded swap recipe from the recipe's JSON.
pub fn parse_swap(recipe: &Recipe) -> Option<SwapRecipe> {
    let part = material::WrenchPart::from_name(recipe.json.get("part")?.as_str()?)?;
    let material = recipe.json.get("material")?.as_str()?.to_owned();
    let template = recipe.json.get("template")?.to_string();
    let addition = recipe.json.get("addition")?.to_string();
    Some(SwapRecipe {
        id: recipe.id.clone(),
        part,
        material,
        template,
        addition,
    })
}

/// The first recipe, in the order given, whose template and addition match and whose material
/// is not already on `base` (`WrenchMaterialSwapRecipe.matches`' `!hasMaterial`).
pub fn matching_swap<'a>(
    recipes: &'a [SwapRecipe],
    base: &ItemStack,
    template: &ItemStack,
    addition: &ItemStack,
    test: impl Fn(&str, &ItemStack) -> bool,
) -> Option<&'a SwapRecipe> {
    recipes.iter().find(|recipe| {
        !material::has_material(base, recipe.part, Some(&recipe.material))
            && test(&recipe.template, template)
            && test(&recipe.addition, addition)
    })
}

/// The smithing menu's input slots take this port's items: the augments as templates, both
/// wrenches as bases, and any item a swap recipe takes as its addition.
pub struct SmithingSlots;

#[mod_api::sunrise_part]
impl mod_api::MenuPart for SmithingSlots {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut mod_api::MenuSlotRulesEvent<'_>) {
        if event.menu != "minecraft:smithing"
            || event.container != mod_api::MenuContainer::Main
            || event.may_place
        {
            return;
        }
        let item = event.stack.item();
        let accepts = match event.slot {
            0 => crate::augment_keys().is_some_and(|keys| keys.contains(&item)),
            1 => crate::wrench_key() == Some(item) || crate::create_wrench_key() == Some(item),
            2 => addition_matches(host, event.stack),
            _ => false,
        };
        if accepts {
            event.may_place = true;
        }
    }
}

/// Whether `stack` fits any swap recipe's addition ingredient.
fn addition_matches(host: &dyn Host, stack: &ItemStack) -> bool {
    host.recipes_of_type(crate::SWAP_RECIPE)
        .iter()
        .filter_map(parse_swap)
        .any(|recipe| {
            host.recipe_ingredient(&recipe.addition)
                .ok()
                .flatten()
                .is_some_and(|ingredient| ingredient.test(host, stack))
        })
}

/// Whether the material registry has `material`: upstream's `assemble` returns `EMPTY` for an
/// id the registry lacks. When the level or registry cannot be read, the material is kept.
fn material_exists(host: &mut dyn ServerHost, player: u128, material: &str) -> bool {
    let Some(player) = host.player(player) else {
        return true;
    };
    let Some(dimension) = player.dimension(host) else {
        return true;
    };
    let Some(level) = host.level(&dimension.to_string()) else {
        return true;
    };
    let mut found = false;
    match level.datapack_read(host, crate::MATERIAL_REGISTRY, material, &mut |entry| {
        found = material::WrenchMaterial::from_values(entry.get("texture"), entry.get("part"))
            .is_some();
    }) {
        Ok(()) => found,
        Err(_) => true,
    }
}

/// The `prepare_smithing` answer: the swapped wrench when a swap recipe matches.
pub fn prepare(
    host: &mut dyn ServerHost,
    event: &mut PrepareSmithingEvent<'_>,
) -> Option<ItemStack> {
    let menu = host.player(event.player)?.container_menu(host)?;
    if menu.kind(host)?? != "minecraft:smithing" {
        return None;
    }
    let template = menu.slot(host, 0)??;
    let base = menu.slot(host, 1)??;
    let addition = menu.slot(host, 2)??;
    let create = {
        let id = mod_api::Identifier::parse(crate::CREATE_WRENCH).ok()?;
        host.item_key(&id)?
    };
    let extended = crate::WRENCH_KEY.get().copied().or_else(|| {
        let id = mod_api::Identifier::parse(crate::WRENCH).ok()?;
        host.item_key(&id)
    })?;
    if base.item() != create && base.item() != extended {
        return None;
    }

    let mut recipes: Vec<SwapRecipe> = host
        .recipes_of_type(crate::SWAP_RECIPE)
        .iter()
        .filter_map(parse_swap)
        .collect();
    // The game's recipe table is a map; match in id order so the answer is stable.
    recipes.sort_by(|a, b| a.id.cmp(&b.id));
    let swap = matching_swap(&recipes, &base, &template, &addition, |json, stack| {
        let host: &dyn Host = &*host;
        host.recipe_ingredient(json)
            .ok()
            .flatten()
            .is_some_and(|ingredient| ingredient.test(host, stack))
    })?;

    if !material_exists(host, event.player, &swap.material) {
        return None;
    }
    let mut wrench = material::convert_wrench(&base, create, extended);
    material::swap_material(&mut wrench, swap.part, &swap.material).ok()?;
    Some(wrench)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;
    use std::sync::Arc;

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids = [
            "extendedwrenches:extended_wrench",
            "extendedwrenches:wrench_head_augment",
            "extendedwrenches:wrench_handle_augment",
            "minecraft:iron_ingot",
            "minecraft:gold_ingot",
        ]
        .iter()
        .map(|id| mod_api::Identifier::parse(id).unwrap())
        .collect::<Vec<mod_api::Identifier>>();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str) -> ItemStack {
        let key = host
            .item_key(&mod_api::Identifier::parse(id).unwrap())
            .unwrap();
        ItemStack::new(key, 1).unwrap()
    }

    fn recipe(id: &str, json: &str) -> Recipe {
        let json: serde_json::Value = serde_json::from_str(json).unwrap();
        Recipe::new(id, crate::SWAP_RECIPE, Arc::new(json))
    }

    #[test]
    fn a_swap_recipe_decodes_its_part_material_and_ingredients() {
        let recipe = recipe(
            "extendedwrenches:wrench/head/iron_head_swap",
            r##"{"type":"extendedwrenches:wrench_material_swap","addition":"#c:ingots/iron",
                "material":"extendedwrenches:iron_head","part":"head",
                "template":"extendedwrenches:wrench_head_augment"}"##,
        );
        let swap = parse_swap(&recipe).unwrap();
        assert_eq!(swap.id, "extendedwrenches:wrench/head/iron_head_swap");
        assert_eq!(swap.part, material::WrenchPart::Head);
        assert_eq!(swap.material, "extendedwrenches:iron_head");
        assert_eq!(swap.template, "\"extendedwrenches:wrench_head_augment\"");
        assert_eq!(swap.addition, "\"#c:ingots/iron\"");
    }

    #[test]
    fn an_unknown_part_or_missing_field_decodes_to_nothing() {
        for json in [
            r#"{"material":"extendedwrenches:iron_head","part":"not_a_part","template":"x","addition":"x"}"#,
            r#"{"material":"extendedwrenches:iron_head","template":"x","addition":"x"}"#,
            r#"{"part":"head","template":"x","addition":"x"}"#,
            r#"{"part":"head","material":"extendedwrenches:iron_head","addition":"x"}"#,
            r#"{"part":"head","material":"extendedwrenches:iron_head","template":"x"}"#,
        ] {
            assert_eq!(
                parse_swap(&recipe("extendedwrenches:a", json)),
                None,
                "{json}"
            );
        }
    }

    #[test]
    fn matching_checks_template_current_material_and_addition() {
        let host = host();
        let base = stack(&host, "extendedwrenches:extended_wrench");
        let head_template = stack(&host, "extendedwrenches:wrench_head_augment");
        let handle_template = stack(&host, "extendedwrenches:wrench_handle_augment");
        let iron = stack(&host, "minecraft:iron_ingot");
        let gold = stack(&host, "minecraft:gold_ingot");
        let recipes = vec![
            SwapRecipe {
                id: "extendedwrenches:a".into(),
                part: material::WrenchPart::Head,
                material: "extendedwrenches:iron_head".into(),
                template: "head_template".into(),
                addition: "iron".into(),
            },
            SwapRecipe {
                id: "extendedwrenches:b".into(),
                part: material::WrenchPart::Head,
                material: "extendedwrenches:gold_head".into(),
                template: "head_template".into(),
                addition: "gold".into(),
            },
            SwapRecipe {
                id: "extendedwrenches:c".into(),
                part: material::WrenchPart::Handle,
                material: "extendedwrenches:oak_handle".into(),
                template: "handle_template".into(),
                addition: "iron".into(),
            },
        ];
        let test = |json: &str, stack: &ItemStack| {
            (json == "head_template" && stack.item() == head_template.item())
                || (json == "handle_template" && stack.item() == handle_template.item())
                || (json == "iron" && stack.item() == iron.item())
                || (json == "gold" && stack.item() == gold.item())
        };
        let found = matching_swap(&recipes, &base, &head_template, &iron, test).unwrap();
        assert_eq!(found.id, "extendedwrenches:a");
        // gold_head is the head's default look, so the gold swap is refused.
        assert_eq!(
            matching_swap(&recipes, &base, &head_template, &gold, test),
            None
        );
        // The handle template takes the handle recipe with the same iron addition.
        let found = matching_swap(&recipes, &base, &handle_template, &iron, test).unwrap();
        assert_eq!(found.id, "extendedwrenches:c");
        // A template no recipe takes matches nothing.
        assert_eq!(matching_swap(&recipes, &base, &iron, &iron, test), None);
    }

    #[test]
    fn the_first_recipe_in_id_order_wins() {
        let host = host();
        let base = stack(&host, "extendedwrenches:extended_wrench");
        let addition = stack(&host, "minecraft:iron_ingot");
        let recipes = vec![
            SwapRecipe {
                id: "extendedwrenches:a".into(),
                part: material::WrenchPart::Head,
                material: "extendedwrenches:iron_head".into(),
                template: "t".into(),
                addition: "iron".into(),
            },
            SwapRecipe {
                id: "extendedwrenches:b".into(),
                part: material::WrenchPart::Head,
                material: "extendedwrenches:iron_head".into(),
                template: "t".into(),
                addition: "iron".into(),
            },
        ];
        let test = |_: &str, _: &ItemStack| true;
        assert_eq!(
            matching_swap(&recipes, &base, &addition, &addition, test)
                .unwrap()
                .id,
            "extendedwrenches:a"
        );
    }

    #[test]
    fn every_converted_swap_recipe_decodes_and_names_a_registered_material() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let materials: std::collections::HashSet<String> =
            std::fs::read_dir(root.join("data/extendedwrenches/extendedwrenches/wrench_material"))
                .unwrap()
                .map(|entry| {
                    format!(
                        "extendedwrenches:{}",
                        entry.unwrap().path().file_stem().unwrap().to_str().unwrap()
                    )
                })
                .collect();
        let augment = |part| match part {
            material::WrenchPart::Head => "wrench_head_augment",
            material::WrenchPart::Handle => "wrench_handle_augment",
            material::WrenchPart::Cog => "wrench_cog_augment",
            material::WrenchPart::Axis => "wrench_axis_augment",
        };
        let mut count = 0;
        for dir in ["head", "handle", "cog", "axis"] {
            for entry in
                std::fs::read_dir(root.join("data/extendedwrenches/recipe/wrench").join(dir))
                    .unwrap()
            {
                let path = entry.unwrap().path();
                let json: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
                let id = format!(
                    "extendedwrenches:{}",
                    path.file_stem().unwrap().to_str().unwrap()
                );
                let swap = parse_swap(&Recipe::new(id.clone(), crate::SWAP_RECIPE, Arc::new(json)))
                    .unwrap_or_else(|| panic!("{id} does not decode"));
                assert!(
                    materials.contains(&swap.material),
                    "{id}: {}",
                    swap.material
                );
                assert!(
                    swap.template.contains(augment(swap.part)),
                    "{id}: {} is not a {} template",
                    swap.template,
                    augment(swap.part)
                );
                count += 1;
            }
        }
        assert_eq!(count, 65);
    }
}
