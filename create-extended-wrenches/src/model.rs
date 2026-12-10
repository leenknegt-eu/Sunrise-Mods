//! The wrench's client look: a layered item model and the grip tint.
//!
//! Upstream's `ExtendedWrenchItemRenderer` swaps texture sprites inside Create's baked wrench
//! model per part, and turns the cog with the scroll value. Sunrise's item model API selects
//! whole child models per stack, so this port draws one layer per part: each layer is a small
//! model of our own that inherits the jar's wrench model and overrides the one texture that
//! part uses (the others point at a transparent texture). The cog layers inherit the jar's
//! gear model. The layer choice is made from the stack's material component.

use crate::material::{WrenchMaterialComponent, WrenchPart};
use mod_api::{
    ClientHost, Identifier, ItemModelChildren, ItemModelConfig, ItemModelLayer,
    ItemModelUpdateInput, ItemTintInput, RegisterItemModelsEvent, RegisterItemTintSourcesEvent,
    Tag,
};
use std::collections::HashSet;

/// `ExtendedWrenchItem.DEFAULT_GRIP_COLOR` (`-0x38b0b9`).
pub const DEFAULT_GRIP_COLOR: i32 = -0x38b0b9;

/// The grip's default colour as packed RGB.
pub const DEFAULT_GRIP_RGB: u32 = DEFAULT_GRIP_COLOR as u32 & 0x00FF_FFFF;

/// The model node type this port adds.
pub const MODEL_TYPE: &str = "extendedwrenches:wrench";
/// The tint source type this port adds.
pub const TINT_SOURCE: &str = "extendedwrenches:grip";

/// The model key of `material` on `part`, matching the item definition's names: a material
/// of this mod is `<part>/<path>`, another namespace `<part>/<namespace>/<path>`.
pub fn model_key(part: WrenchPart, material: &str) -> String {
    match material.split_once(':') {
        Some(("extendedwrenches", path)) => format!("{}/{path}", part.name()),
        Some((namespace, path)) => format!("{}/{namespace}/{path}", part.name()),
        None => format!("{}/{}", part.name(), material),
    }
}

/// The layers to draw for `materials`, in draw order, from the model keys the item
/// definition declares: the grip, one layer per part (the material's model or the part's
/// default), then the cog. The cog comes last because upstream's renderer draws the gear
/// after the body model.
pub fn layer_keys(materials: &WrenchMaterialComponent, known: &HashSet<String>) -> Vec<String> {
    let mut layers = Vec::with_capacity(6);
    let mut push = |key: String| {
        if known.contains(&key) {
            layers.push(key);
        }
    };
    push("base".to_owned());
    for part in [
        WrenchPart::Head,
        WrenchPart::Handle,
        WrenchPart::Axis,
        WrenchPart::Cog,
    ] {
        let key = match materials.material(part) {
            Some(material) => model_key(part, material),
            None => format!("{}/default", part.name()),
        };
        if known.contains(&key) {
            push(key);
        } else {
            push(format!("{}/default", part.name()));
        }
    }
    layers
}

/// The grip's packed ARGB: the dyed colour when present, else `default` (RGB).
pub fn grip_color(dyed: Option<i32>, default: u32) -> u32 {
    match dyed {
        Some(rgb) => 0xFF00_0000 | (rgb as u32 & 0x00FF_FFFF),
        None => 0xFF00_0000 | (default & 0x00FF_FFFF),
    }
}

/// Register the `extendedwrenches:wrench` item model type.
pub fn register_item_models(event: &mut RegisterItemModelsEvent<'_>) {
    let Ok(id) = Identifier::parse(MODEL_TYPE) else {
        return;
    };
    event.register(
        id,
        |_config: &ItemModelConfig<'_>, children: &mut dyn ItemModelChildren| {
            let known: HashSet<String> = children.add_named_models()?.into_iter().collect();
            let update = move |_host: &dyn ClientHost,
                               input: &ItemModelUpdateInput<'_>,
                               layers: &mut Vec<ItemModelLayer>| {
                let materials = crate::material::materials(input.stack);
                for key in layer_keys(&materials, &known) {
                    layers.push(ItemModelLayer::new(key));
                }
            };
            Ok::<_, String>(update)
        },
    );
}

/// Register the `extendedwrenches:grip` tint source: `ExtendedWrenchesClient`'s item colour.
pub fn register_tints(event: &mut RegisterItemTintSourcesEvent<'_>) {
    let Ok(id) = Identifier::parse(TINT_SOURCE) else {
        return;
    };
    event.register(id, |config: &Tag| {
        let default = match config.get("default") {
            Some(Tag::Int(rgb)) => *rgb as u32,
            _ => DEFAULT_GRIP_RGB,
        };
        let tint = move |_host: &dyn ClientHost, input: &ItemTintInput<'_>| {
            let dyed = input
                .stack
                .components()
                .and_then(|components| components.as_nbt().get(&"minecraft:dyed_color".into()))
                .and_then(|tag| match tag {
                    Tag::Int(rgb) => Some(*rgb),
                    _ => None,
                });
            grip_color(dyed, default)
        };
        Ok::<_, String>(tint)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(keys: &[&str]) -> HashSet<String> {
        keys.iter().map(|key| (*key).to_owned()).collect()
    }

    #[test]
    fn an_untouched_wrench_draws_the_default_part_models() {
        let layers = layer_keys(
            &WrenchMaterialComponent::empty(),
            &known(&[
                "base",
                "head/default",
                "handle/default",
                "cog/default",
                "axis/default",
            ]),
        );
        // The cog is drawn last, after the body, as upstream's renderer draws the gear.
        assert_eq!(
            layers,
            [
                "base",
                "head/default",
                "handle/default",
                "axis/default",
                "cog/default"
            ]
        );
    }

    #[test]
    fn a_chosen_material_draws_its_own_layer_and_unknown_ones_fall_back() {
        let materials = WrenchMaterialComponent::empty()
            .with_changed_material(WrenchPart::Head, "extendedwrenches:iron_head")
            .with_changed_material(WrenchPart::Axis, "extendedwrenches:missing_axis");
        let layers = layer_keys(
            &materials,
            &known(&[
                "base",
                "head/default",
                "head/iron_head",
                "handle/default",
                "cog/default",
                "axis/default",
            ]),
        );
        assert_eq!(
            layers,
            [
                "base",
                "head/iron_head",
                "handle/default",
                "axis/default",
                "cog/default"
            ]
        );
    }

    #[test]
    fn a_material_key_names_its_part_and_namespace() {
        assert_eq!(
            model_key(WrenchPart::Head, "extendedwrenches:iron_head"),
            "head/iron_head"
        );
        assert_eq!(
            model_key(WrenchPart::Cog, "othermod:bone_cog"),
            "cog/othermod/bone_cog"
        );
        assert_eq!(
            model_key(WrenchPart::Axis, "andesite_axis"),
            "axis/andesite_axis"
        );
    }

    #[test]
    fn missing_base_and_cog_models_are_skipped() {
        let layers = layer_keys(&WrenchMaterialComponent::empty(), &known(&["head/default"]));
        assert_eq!(layers, ["head/default"]);
    }

    #[test]
    fn the_grip_uses_the_dyed_colour_or_upstreams_default() {
        assert_eq!(grip_color(None, DEFAULT_GRIP_RGB), 0xFFC7_4F47);
        assert_eq!(grip_color(Some(0x12_3456), DEFAULT_GRIP_RGB), 0xFF12_3456);
        // Only the low 24 bits of a dyed colour are kept.
        assert_eq!(grip_color(Some(-1), DEFAULT_GRIP_RGB), 0xFFFF_FFFF);
        assert_eq!(grip_color(None, 0x00FF_00FF), 0xFFFF_00FF);
    }
}
