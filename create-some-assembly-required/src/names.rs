//! Sandwich names (J/common/item/sandwich/SandwichNameHelper.java): the name of a sandwich
//! from its layers, in translatable pieces.
//!
//! Layers are read as saved item NBT, so a name needs no host. Tag membership comes from the
//! item-id sets refreshed on every tag reload ([`crate::tags`]).

use crate::contents::Layer;
use crate::ids;
use crate::ingredients;
use mod_api::*;

/// `item.someassemblyrequired.sandwich` with the given key parts.
pub fn translation_key(parts: &[&str]) -> String {
    let mut key = format!("item.{}.sandwich", ids::NAMESPACE);
    for part in parts {
        key.push('.');
        key.push_str(part);
    }
    key
}

fn translate(parts: &[&str]) -> Text {
    Text::translate(translation_key(parts), vec![])
}

fn translate_with_arg(parts: &[&str], argument: Text) -> Text {
    Text::translate(translation_key(&parts[..parts.len() - 1]), vec![argument])
}

fn count_in_tag(is_in_tag: &dyn Fn(&str, &str) -> bool, layers: &[Layer], tag: &str) -> usize {
    layers
        .iter()
        .filter(|layer| is_in_tag(&layer.id(), tag))
        .count()
}

/// Distinct ingredient layers other than bread, compared by item and components
/// (`ItemStack.matches`).
fn unique_ingredients_excluding_bread(
    is_in_tag: &dyn Fn(&str, &str) -> bool,
    layers: &[Layer],
) -> Vec<Layer> {
    let mut result: Vec<Layer> = Vec::new();
    for layer in layers {
        if !is_in_tag(&layer.id(), ids::SANDWICH_BREAD)
            && !result.iter().any(|seen| seen.matches(layer))
        {
            result.push(layer.clone());
        }
    }
    result
}

pub(crate) fn hover_name(layer: &Layer) -> Text {
    if let Some(name) = layer.component("minecraft:custom_name") {
        return crate::json::text_from_json(&crate::json::json_from_tag(name));
    }
    if let Some(name) = layer.component("minecraft:item_name") {
        return crate::json::text_from_json(&crate::json::json_from_tag(name));
    }
    let id = layer.id();
    if id == "minecraft:potion"
        && let Some(Tag::Compound(potion)) = layer.component("minecraft:potion_contents")
        && let Some(Tag::String(effect)) = potion.get(&"potion".into())
    {
        let effect = effect.to_string_lossy();
        let path = effect
            .split_once(':')
            .map_or(effect.as_str(), |(_, path)| path);
        return Text::translate(format!("item.minecraft.potion.effect.{path}"), vec![]);
    }
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id.as_str()));
    Text::translate(format!("item.{namespace}.{path}"), vec![])
}

/// The ingredient list as one text, `tooltip.ingredient_list.<n>`.
pub fn list_ingredients(layers: &[Layer]) -> Text {
    let names: Vec<Text> = layers
        .iter()
        .map(|layer| ingredients::name_of(&layer.id(), hover_name(layer)))
        .collect();
    Text::translate(
        format!("{}.tooltip.ingredient_list.{}", ids::NAMESPACE, names.len()),
        names,
    )
}

/// `getBreadSandwichName`: a three-layer sandwich with toast in the middle names the toast.
fn bread_sandwich_name(layers: &[Layer], sandwich_type: &str) -> Text {
    let toasted = |layer: &Layer| layer.id() == ids::TOASTED_BREAD_SLICE;
    if layers.len() == 3 && !toasted(&layers[0]) && toasted(&layers[1]) && !toasted(&layers[2]) {
        return translate_with_arg(
            &["base", "with_ingredients", sandwich_type],
            ingredients::name_of(&layers[1].id(), hover_name(&layers[1])),
        );
    }
    translate(&["only_bread", sandwich_type])
}

/// The potion id of a layer's `minecraft:potion_contents`.
fn potion_id(layer: &Layer) -> Option<String> {
    match layer.component("minecraft:potion_contents")? {
        Tag::Compound(compound) => match compound.get(&"potion".into()) {
            Some(Tag::String(text)) => Some(text.to_string_lossy()),
            _ => None,
        },
        Tag::String(text) => Some(text.to_string_lossy()),
        _ => None,
    }
}

/// The potion sandwich name: `potion.with_id.<ns>.<path>.<type>` for water (the one upstream
/// ships a translation for), else the `%s Sandwich` fallback with the potion's name.
fn potion_sandwich_name(potion: &Layer, sandwich_type: &str) -> Text {
    if let Some(potion_id) = potion_id(potion) {
        let (namespace, path) = potion_id
            .split_once(':')
            .unwrap_or(("minecraft", &potion_id));
        if potion_id == "minecraft:water" {
            return Text::translate(
                translation_key(&["potion", "with_id", namespace, path, sandwich_type]),
                vec![],
            );
        }
    }
    translate_with_arg(
        &["base", "with_ingredients", sandwich_type],
        list_ingredients(std::slice::from_ref(potion)),
    )
}

/// `SandwichNameHelper.getSandwichDisplayName`: the name of a sandwich stack.
pub fn sandwich_display_name(is_in_tag: &dyn Fn(&str, &str) -> bool, layers: &[Layer]) -> Text {
    if layers.is_empty() {
        return translate(&["base", "sandwich"]);
    }

    let bread_count = count_in_tag(is_in_tag, layers, ids::SANDWICH_BREAD);
    let bun_count = count_in_tag(is_in_tag, layers, ids::BURGER_BUNS);
    let sandwich_type = if bun_count > bread_count.saturating_sub(bun_count) {
        "burger"
    } else {
        "sandwich"
    };

    if layers.len() == bread_count {
        return bread_sandwich_name(layers, sandwich_type);
    }

    let unique = unique_ingredients_excluding_bread(is_in_tag, layers);
    let potions: Vec<&Layer> = unique
        .iter()
        .filter(|layer| layer.id() == "minecraft:potion")
        .collect();
    if potions.len() == 1 {
        return potion_sandwich_name(potions[0], sandwich_type);
    }

    let open_faced = bread_count == 1 && layers.len() > 1;
    let double_decker = crate::contents::is_double_decker_of(is_in_tag, layers);
    let listed = if unique.is_empty() || unique.len() > 3 {
        None
    } else {
        Some(list_ingredients(&unique))
    };

    match (listed, double_decker, open_faced) {
        (Some(list), true, _) => {
            translate_with_arg(&["double_decker", "with_ingredients", sandwich_type], list)
        }
        (Some(list), _, true) => {
            translate_with_arg(&["open_faced", "with_ingredients", sandwich_type], list)
        }
        (Some(list), _, _) => {
            translate_with_arg(&["base", "with_ingredients", sandwich_type], list)
        }
        (None, true, _) => translate(&["double_decker", sandwich_type]),
        (None, _, true) => translate(&["open_faced", sandwich_type]),
        (None, _, _) => translate(&["base", sandwich_type]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::Compound;

    fn layer(id: &str) -> Layer {
        Layer::new(Compound::from_iter([
            ("id".into(), Tag::String(id.into())),
            ("count".into(), Tag::Int(1)),
        ]))
    }

    fn no_tags(_: &str, _: &str) -> bool {
        false
    }

    #[test]
    fn an_empty_sandwich_is_just_a_sandwich() {
        assert_eq!(
            sandwich_display_name(&no_tags, &[]),
            Text::translate(translation_key(&["base", "sandwich"]), vec![])
        );
    }

    #[test]
    fn only_bread_names_itself() {
        let tags = |id: &str, tag: &str| {
            tag == ids::SANDWICH_BREAD && id == "someassemblyrequired:bread_slice"
        };
        let items = [
            layer("someassemblyrequired:bread_slice"),
            layer("someassemblyrequired:bread_slice"),
        ];
        assert_eq!(
            sandwich_display_name(&tags, &items),
            Text::translate(translation_key(&["only_bread", "sandwich"]), vec![])
        );
    }

    #[test]
    fn the_translation_key_shape_is_upstreams() {
        assert_eq!(
            translation_key(&["double_decker", "with_ingredients", "sandwich"]),
            "item.someassemblyrequired.sandwich.double_decker.with_ingredients.sandwich"
        );
    }
}
