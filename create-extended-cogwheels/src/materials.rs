//! What a cogwheel is made of (`CogwheelMaterialManager`, `MaterialHelpers.getModelKey`): planks
//! or a metal used on it change its look and nothing is used up. The material is saved under
//! upstream's key, as the planks' item id or the metal's own id.
//!
//! Upstream's materials also have a speed and a stress limit, but none that a cogwheel can
//! reach, so there is nothing to limit here.

use mod_api::{Compound, Tag};

/// The block entity's key.
pub const KEY: &str = "Material";
/// What a cogwheel nothing was used on is made of.
pub const DEFAULT: &str = "minecraft:spruce_planks";

struct Metal {
    id: &'static str,
    item: Option<&'static str>,
    tags: [&'static str; 2],
    models: [&'static str; 2],
}

const METALS: [Metal; 4] = [
    Metal {
        id: "extendedgears:copper",
        item: Some("minecraft:copper_ingot"),
        tags: ["c:ingots/copper", "c:plates/copper"],
        models: [
            "extendedgears:block/material/copper",
            "extendedgears:block/material/large_copper",
        ],
    },
    Metal {
        id: "extendedgears:iron",
        item: Some("minecraft:iron_ingot"),
        tags: ["c:ingots/iron", "c:plates/iron"],
        models: [
            "extendedgears:block/material/iron",
            "extendedgears:block/material/large_iron",
        ],
    },
    Metal {
        id: "extendedgears:brass",
        item: Some("create:brass_ingot"),
        tags: ["c:ingots/brass", "c:plates/brass"],
        models: [
            "extendedgears:block/material/brass",
            "extendedgears:block/material/large_brass",
        ],
    },
    Metal {
        id: "extendedgears:steel",
        item: None,
        tags: ["c:ingots/steel", "c:plates/steel"],
        models: [
            "extendedgears:block/material/steel",
            "extendedgears:block/material/large_steel",
        ],
    },
];

/// The planks with a stripped log to draw the cog in, and their models.
const WOODS: [(&str, [&str; 2]); 11] = [
    (
        DEFAULT,
        [
            "extendedgears:block/shaftless_cogwheel",
            "extendedgears:block/large_shaftless_cogwheel",
        ],
    ),
    (
        "minecraft:oak_planks",
        [
            "extendedgears:block/material/oak",
            "extendedgears:block/material/large_oak",
        ],
    ),
    (
        "minecraft:birch_planks",
        [
            "extendedgears:block/material/birch",
            "extendedgears:block/material/large_birch",
        ],
    ),
    (
        "minecraft:jungle_planks",
        [
            "extendedgears:block/material/jungle",
            "extendedgears:block/material/large_jungle",
        ],
    ),
    (
        "minecraft:acacia_planks",
        [
            "extendedgears:block/material/acacia",
            "extendedgears:block/material/large_acacia",
        ],
    ),
    (
        "minecraft:dark_oak_planks",
        [
            "extendedgears:block/material/dark_oak",
            "extendedgears:block/material/large_dark_oak",
        ],
    ),
    (
        "minecraft:mangrove_planks",
        [
            "extendedgears:block/material/mangrove",
            "extendedgears:block/material/large_mangrove",
        ],
    ),
    (
        "minecraft:cherry_planks",
        [
            "extendedgears:block/material/cherry",
            "extendedgears:block/material/large_cherry",
        ],
    ),
    (
        "minecraft:pale_oak_planks",
        [
            "extendedgears:block/material/pale_oak",
            "extendedgears:block/material/large_pale_oak",
        ],
    ),
    (
        "minecraft:crimson_planks",
        [
            "extendedgears:block/material/crimson",
            "extendedgears:block/material/large_crimson",
        ],
    ),
    (
        "minecraft:warped_planks",
        [
            "extendedgears:block/material/warped",
            "extendedgears:block/material/large_warped",
        ],
    ),
];

/// Planks without a stripped log of their own: an oak log's bark (`getStrippedLogState`).
const OTHER_WOOD: [&str; 2] = [
    "extendedgears:block/material/other",
    "extendedgears:block/material/large_other",
];

/// Every model the materials draw.
pub fn models() -> Vec<&'static str> {
    let woods = WOODS.iter().map(|(_, models)| *models);
    let metals = METALS.iter().map(|metal| metal.models);
    woods.chain(metals).chain([OTHER_WOOD]).flatten().collect()
}

/// The material `item` makes a cogwheel of, if any.
pub fn of_item(item: &str, in_tag: impl Fn(&str) -> bool) -> Option<String> {
    let metal = METALS
        .iter()
        .find(|metal| metal.item == Some(item) || metal.tags.iter().any(|tag| in_tag(tag)));
    match metal {
        Some(metal) => Some(metal.id.to_owned()),
        None => in_tag("minecraft:planks").then(|| item.to_owned()),
    }
}

/// The material a block entity saved; one with none is of the default.
pub fn saved(data: &Compound) -> String {
    match data.get(&KEY.into()) {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => DEFAULT.to_owned(),
    }
}

/// The cog drawn for `material` (`DynamicCogwheelRenderer.generateModel`).
pub fn model(material: &str, large: bool) -> &'static str {
    let of = |models: &[&'static str; 2]| models[usize::from(large)];
    if let Some(metal) = METALS.iter().find(|metal| metal.id == material) {
        return of(&metal.models);
    }
    if let Some((_, models)) = WOODS.iter().find(|(planks, _)| *planks == material) {
        return of(models);
    }
    if material.ends_with("_planks") {
        return of(&OTHER_WOOD);
    }
    of(&WOODS[0].1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{Value, from_str};

    #[test]
    fn planks_and_metals_are_materials() {
        let none = |_: &str| false;
        let copper = Some("extendedgears:copper".to_owned());
        assert_eq!(of_item("minecraft:copper_ingot", none), copper);
        assert_eq!(of_item("create:copper_sheet", |t| t == "c:plates/copper"), copper);
        let planks = |tag: &str| tag == "minecraft:planks";
        let oak = Some("minecraft:oak_planks".to_owned());
        assert_eq!(of_item("minecraft:oak_planks", planks), oak);
        assert_eq!(of_item("minecraft:stick", none), None);
        assert_eq!(of_item("create:shaft", none), None);
    }

    #[test]
    fn a_cogwheel_keeps_its_material_and_an_old_one_is_of_spruce() {
        assert_eq!(saved(&Compound::new()), DEFAULT);
        let data = Compound::from([(KEY.into(), Tag::String("extendedgears:iron".into()))]);
        assert_eq!(saved(&data), "extendedgears:iron");
        assert_eq!(model(&saved(&data), true), "extendedgears:block/material/large_iron");
    }

    #[test]
    fn every_material_has_a_cog_of_both_sizes() {
        assert_eq!(model(DEFAULT, false), "extendedgears:block/shaftless_cogwheel");
        assert_eq!(model("minecraft:bamboo_planks", false), OTHER_WOOD[0]);
        assert_eq!(model("mymod:fig_planks", true), OTHER_WOOD[1]);
        // A material of a pack that is gone.
        assert_eq!(model("mymod:gold", true), WOODS[0].1[1]);
        assert_eq!(models().len(), 32);
        for id in models() {
            let Some(name) = id.strip_prefix("extendedgears:block/material/") else {
                continue;
            };
            let path = format!(
                "{}/assets/extendedgears/models/block/material/{name}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let json: Value = from_str(&std::fs::read_to_string(&path).expect(&path)).unwrap();
            let parent = json["parent"].as_str().unwrap();
            assert_eq!(parent.contains("/large_"), name.starts_with("large_"), "{name}");
            assert!(json.get("elements").is_none(), "{name}");
        }
    }
}
