//! Create: Extended Wrenches native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Upstream turns Create's wrench into a customizable tool: a per-part material component
//! (`extendedwrenches:wrench_material`), a datapack registry of materials, smithing recipes that
//! swap a part's material, augments, and a custom item renderer. The item is a wrench to Create
//! (`create::api::wrench`); what needs the client's custom item renderer is listed in the README.

mod cauldron;
mod material;
mod model;
mod smithing;

use mod_api::{
    self, BuildCreativeModeTabContentsEvent, ComponentType, ComponentTypesEvent,
    CreativeTabPlacement, CreativeTabVisibility, DatapackField, DatapackFieldKind,
    DatapackRegistrySync, Hooks, Host, HostSide, Identifier, ItemKey, ItemPart, ItemStack,
    LoopContext, PrepareSmithingEvent, Registrar, RegistrationContext, ServerHost, StatType, Text,
};
use std::sync::OnceLock;

/// The extended wrench item.
pub const WRENCH: &str = "extendedwrenches:extended_wrench";
/// The four augment items, in upstream's creative order: handle, head, cog, axis.
pub const AUGMENTS: [&str; 4] = [
    "extendedwrenches:wrench_handle_augment",
    "extendedwrenches:wrench_head_augment",
    "extendedwrenches:wrench_cog_augment",
    "extendedwrenches:wrench_axis_augment",
];
/// The sequenced assembly's transitional item.
pub const INCOMPLETE_HEAD_AUGMENT: &str = "extendedwrenches:incomplete_wrench_head_augment";
/// Create's own wrench, which the smithing and dye paths also take.
pub const CREATE_WRENCH: &str = "create:wrench";
/// The material registry, as upstream declares it (`ExtendedWrenchesData.WRENCH_MATERIAL`).
pub const MATERIAL_REGISTRY: &str = "extendedwrenches:wrench_material";
/// The recipe type and serializer of the material swap.
pub const SWAP_RECIPE: &str = "extendedwrenches:wrench_material_swap";

/// The water cauldron block, where a dyed wrench is cleaned.
static WATER_CAULDRON: OnceLock<mod_api::BlockKey> = OnceLock::new();
/// The extended wrench's key, for hooks that have no registrar.
static WRENCH_KEY: OnceLock<ItemKey> = OnceLock::new();
/// Create's wrench key, which the smithing base slot also accepts.
static CREATE_WRENCH_KEY: OnceLock<ItemKey> = OnceLock::new();
/// The four augment keys, the smithing template slot's items.
static AUGMENT_KEYS: OnceLock<[ItemKey; 4]> = OnceLock::new();

/// The extended wrench's key, once `register` ran.
pub(crate) fn wrench_key() -> Option<ItemKey> {
    WRENCH_KEY.get().copied()
}

/// Create's wrench key, once `register` ran.
pub(crate) fn create_wrench_key() -> Option<ItemKey> {
    CREATE_WRENCH_KEY.get().copied()
}

/// The augment keys, once `register` ran.
pub(crate) fn augment_keys() -> Option<&'static [ItemKey; 4]> {
    AUGMENT_KEYS.get()
}

#[derive(Default)]
struct ExtendedWrenches;

/// The extended wrench's name is Create's wrench name
/// (`ExtendedWrenchItem.getDescriptionId` returns `item.create.wrench`).
struct WrenchName;

#[mod_api::sunrise_part]
impl ItemPart for WrenchName {
    fn item_name(&self, _context: &dyn LoopContext, event: &mut mod_api::ItemNameEvent<'_>) {
        *event.name = Some(Text::translate("item.create.wrench", Vec::new()));
    }
}

#[mod_api::sunrise_mod]
impl Hooks for ExtendedWrenches {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let wrench = r.item_key(WRENCH);
        let mut augments = [wrench; 4];
        for (slot, id) in AUGMENTS.iter().enumerate() {
            augments[slot] = r.item_key(id);
        }
        r.item_key(INCOMPLETE_HEAD_AUGMENT);
        r.item_part(wrench, WrenchName);
        // `ExtendedWrenchItem extends WrenchItem`, and `ItemProviderEntryMixin`, which makes
        // Create's own `AllItems.WRENCH.isIn` checks take it too.
        #[cfg(not(test))]
        create::api::wrench::register_wrench(r, WRENCH).expect("the wrench id is valid");
        r.menu_part("minecraft:smithing", smithing::SmithingSlots);
        let _ = WRENCH_KEY.set(wrench);
        let _ = CREATE_WRENCH_KEY.set(r.item_key(CREATE_WRENCH));
        let _ = AUGMENT_KEYS.set(augments);
        let _ = WATER_CAULDRON.set(r.block_key("minecraft:water_cauldron"));

        // `ExtendedWrenchesData.registerDatapackRegistries`: a synced datapack registry whose
        // entries are `{"part": ..., "texture": ...}`.
        let _ = r.declare_datapack_registry(
            "wrench_material",
            DatapackRegistrySync::Required,
            vec![
                DatapackField::required("texture", DatapackFieldKind::Identifier),
                DatapackField::required("part", DatapackFieldKind::Text { max_len: 16 }),
            ],
        );

        // `ExtendedWrenchesRecipeSerializers.WRENCH_MATERIAL_SWAP`: upstream's serializer id,
        // bound here to the port's own recipe type (the smithing table is not a mod type).
        r.register_recipe_type("wrench_material_swap");
        r.register_raw_recipe_serializer("wrench_material_swap", SWAP_RECIPE);
        // Upstream ships `wrench_dye.json` but registers no serializer for it, so it is a
        // no-op there. Loaded read-only here so the file cannot fail the recipe load.
        r.register_recipe_type("wrench_dye");
        r.register_raw_recipe_serializer("wrench_dye", "extendedwrenches:wrench_dye");
    }

    /// `ExtendedWrenchesData.WRENCH_MATERIAL_COMPONENT`: the per-part material component.
    fn component_types(&self, _context: &RegistrationContext, event: &mut ComponentTypesEvent<'_>) {
        event.register(ComponentType::new(material::MATERIAL_COMPONENT));
    }

    /// The smithing slots take this port's augments, wrenches and material additions, as
    /// upstream's `SmithingRecipe` ingredients put them in the recipe property sets.
    fn recipe_property_sets(
        &self,
        _context: &dyn mod_api::DataLoadContext,
        event: &mut mod_api::RecipePropertySetsEvent<'_>,
    ) {
        event.register(mod_api::RecipePropertyAddition::new(
            "minecraft:smithing_template",
            AUGMENTS.iter().map(|id| (*id).to_owned()).collect(),
        ));
        event.register(mod_api::RecipePropertyAddition::new(
            "minecraft:smithing_base",
            vec![CREATE_WRENCH.to_owned(), WRENCH.to_owned()],
        ));
    }

    /// `WrenchMaterialSwapRecipe`: when the smithing table has no vanilla result, propose the
    /// swapped wrench for a matching template, wrench and addition.
    fn prepare_smithing(
        &self,
        host: &mut dyn ServerHost,
        event: &mut PrepareSmithingEvent<'_>,
    ) -> Option<ItemStack> {
        smithing::prepare(host, event)
    }

    /// `ExtendedWrenches.initExtra`: a water cauldron cleans a dyed wrench, as vanilla's
    /// `dyedItemIteration` does for dyeable items.
    fn register_cauldron_interaction(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterCauldronInteractionEvent<'_>,
    ) {
        let (Some(block), Some(item)) = (WATER_CAULDRON.get(), WRENCH_KEY.get()) else {
            return;
        };
        let _ =
            event
                .interactions
                .register(*block, *item, std::sync::Arc::new(cauldron::WrenchDye));
    }

    /// `ExtendedItems.addToCreative` and the wrench beside Create's.
    fn build_creative_mode_tab_contents(
        &self,
        host: HostSide,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        let host: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        let stack = |id: &str| -> Option<ItemStack> {
            let id = Identifier::parse(id).ok()?;
            ItemStack::new(host.item_key(&id)?, 1)
        };
        if event.tab == "minecraft:ingredients" {
            let mut anchor = stack("minecraft:bolt_armor_trim_smithing_template");
            for id in AUGMENTS {
                let Some(next) = stack(id) else { return };
                if let Some(anchor) = anchor.take() {
                    let _ = event.output.insert(
                        CreativeTabPlacement::After(anchor),
                        next.clone(),
                        CreativeTabVisibility::Both,
                    );
                }
                anchor = Some(next);
            }
        }
        if event.tab == "create:base"
            && let (Some(anchor), Some(wrench)) = (stack(CREATE_WRENCH), stack(WRENCH))
        {
            let _ = event.output.insert(
                CreativeTabPlacement::After(anchor),
                wrench,
                CreativeTabVisibility::Both,
            );
        }
    }

    fn register_item_models(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterItemModelsEvent<'_>,
    ) {
        model::register_item_models(event);
    }

    fn register_item_tint_sources(
        &self,
        _context: &RegistrationContext,
        event: &mut mod_api::RegisterItemTintSourcesEvent<'_>,
    ) {
        model::register_tints(event);
    }
}

/// `player.awardStat(Stats.CLEAN_ARMOR)`, ignoring a host that cannot reach the player.
pub(crate) fn award_clean_armor(host: &mut dyn ServerHost, player: mod_api::PlayerRef) {
    let _ = player.award_stat(host, StatType::Custom, "minecraft:clean_armor", 1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::WrenchPart;
    use std::fs;
    use std::path::Path;

    /// `data/extendedwrenches/extendedwrenches/wrench_material`, the registry's directory.
    fn materials_dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("data/extendedwrenches/extendedwrenches/wrench_material")
    }

    /// Every `(material id, part, texture)` the port ships.
    fn materials() -> Vec<(String, WrenchPart, String)> {
        let mut entries: Vec<_> = fs::read_dir(materials_dir())
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let json: serde_json::Value =
                    serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
                let stem = path.file_stem().unwrap().to_str().unwrap();
                (
                    format!("extendedwrenches:{stem}"),
                    WrenchPart::from_name(json["part"].as_str().unwrap()).unwrap(),
                    json["texture"].as_str().unwrap().to_owned(),
                )
            })
            .collect();
        entries.sort();
        entries
    }

    #[test]
    fn the_augment_order_is_upstreams_creative_order() {
        assert_eq!(
            AUGMENTS,
            [
                "extendedwrenches:wrench_handle_augment",
                "extendedwrenches:wrench_head_augment",
                "extendedwrenches:wrench_cog_augment",
                "extendedwrenches:wrench_axis_augment",
            ]
        );
    }

    fn data(path: &str) -> serde_json::Value {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("data").join(path);
        serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
    }

    /// `create::api::wrench` leaves the chain conveyor's checks to the tag.
    #[test]
    fn the_wrench_is_in_the_convention_tag() {
        let tag = data("c/tags/item/tools/wrench.json");
        assert!(tag["values"].as_array().unwrap().iter().any(|v| v == WRENCH));
    }

    /// `ArmorDyeRecipeMixin`: dyeing either wrench makes an extended wrench. Since 26.x the game
    /// dyes by recipe, one an item, and no longer by the `minecraft:dyeable` tag.
    #[test]
    fn both_wrenches_are_dyed_into_an_extended_wrench() {
        for (file, target) in [("dye_extended_wrench", WRENCH), ("dye_create_wrench", CREATE_WRENCH)] {
            let recipe = data(&format!("extendedwrenches/recipe/{file}.json"));
            assert_eq!(recipe["type"], "minecraft:crafting_dye", "{file}");
            assert_eq!(recipe["dye"], "#minecraft:dyes", "{file}");
            assert_eq!(recipe["target"], target, "{file}");
            assert_eq!(recipe["result"]["id"], WRENCH, "{file}");
        }
    }

    #[test]
    fn every_material_entry_names_a_known_part_and_a_texture() {
        let materials = materials();
        assert_eq!(materials.len(), 65);
        for (id, _, texture) in &materials {
            assert!(Identifier::parse(texture).is_ok(), "{id}: {texture}");
            assert!(
                texture.starts_with("extendedwrenches:item/extended_wrench/"),
                "{id}: {texture}"
            );
        }
        // Upstream's default look is a real entry for each part.
        for part in WrenchPart::ALL {
            assert!(
                materials
                    .iter()
                    .any(|(id, _, _)| id == part.default_material()),
                "{}",
                part.default_material()
            );
        }
    }

    #[test]
    fn the_item_definition_has_a_model_for_every_material() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/extendedwrenches/items/extended_wrench.json");
        let definition: serde_json::Value =
            serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        assert_eq!(definition["model"]["type"], "extendedwrenches:wrench");
        let models = definition["model"]["models"].as_object().unwrap();
        assert!(models.contains_key("base"));
        for part in WrenchPart::ALL {
            assert!(models.contains_key(&format!("{}/default", part.name())));
        }
        for (id, part, _) in materials() {
            let key = crate::model::model_key(part, &id);
            assert!(models.contains_key(&key), "{id}: {key}");
        }
    }
}

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("extendedwrenches", Box::new(ExtendedWrenches))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
