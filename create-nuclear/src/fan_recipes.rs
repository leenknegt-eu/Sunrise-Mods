//! The fan processing recipes (`ProcessingRecipe` JSON with `ingredients` and `results`), read at
//! each data load and applied as Create's `RecipeApplier.applyRecipeOn` does.

use mod_api::serde_json::Value;
#[cfg(not(test))]
use mod_api::{Host, Tag};
use mod_api::{Ingredient, ItemStack, ReloadContext};
use std::collections::HashMap;
#[cfg(not(test))]
use std::hash::{BuildHasher, RandomState};
use std::sync::RwLock;

static RECIPES: RwLock<Option<HashMap<&'static str, Vec<Recipe>>>> = RwLock::new(None);

#[cfg_attr(test, allow(dead_code))]
struct Recipe {
    ingredient: Ingredient,
    outputs: Vec<(ItemStack, f64)>,
}

/// Adds `ids` to `create:fan_transparent` in the data-pack files (`DataPackFilesEvent::files`),
/// joining a file of that tag another mod already contributed.
pub fn contribute_transparency(files: &mut Vec<(String, Vec<u8>)>, ids: &[&str]) {
    const PATH: &str = "tags/create:block/fan_transparent";
    let existing = files.iter_mut().rfind(|(path, _)| path == PATH);
    let mut tag = existing
        .as_ref()
        .and_then(|(_, bytes)| mod_api::serde_json::from_slice::<Value>(bytes).ok())
        .unwrap_or_else(|| mod_api::serde_json::json!({"values": []}));
    let Some(values) = tag.get_mut("values").and_then(Value::as_array_mut) else {
        return;
    };
    values.extend(ids.iter().map(|&id| Value::String(id.into())));
    let bytes = tag.to_string().into_bytes();
    if let Some((_, existing)) = existing {
        *existing = bytes;
    } else {
        files.push((PATH.into(), bytes));
    }
}

fn ingredient_json(value: &Value) -> Value {
    if let Some(item) = value.get("item").and_then(Value::as_str) {
        Value::String(item.to_owned())
    } else if let Some(tag) = value.get("tag").and_then(Value::as_str) {
        Value::String(format!("#{tag}"))
    } else if let Some(alternatives) = value.as_array() {
        Value::Array(alternatives.iter().map(ingredient_json).collect())
    } else {
        value.clone()
    }
}

/// Reads every recipe of `types` (single-ingredient processing recipes), replacing the last load.
pub fn load(cx: &dyn ReloadContext, types: &[&'static str]) {
    let recipes = types
        .iter()
        .map(|&kind| {
            let recipes = cx
                .recipes_of_type(kind)
                .iter()
                .filter_map(|recipe| {
                    let [ingredient] = recipe.json.get("ingredients")?.as_array()?.as_slice()
                    else {
                        return None;
                    };
                    let ingredient = cx
                        .recipe_ingredient(&ingredient_json(ingredient).to_string())
                        .ok()??;
                    let outputs = recipe
                        .json
                        .get("results")?
                        .as_array()?
                        .iter()
                        .map(|value| {
                            let result = value
                                .get("item")
                                .filter(|item| item.is_object())
                                .unwrap_or(value);
                            let stack = cx.recipe_result(&result.to_string()).ok()??;
                            let chance = value.get("chance").and_then(Value::as_f64).unwrap_or(1.0);
                            Some((stack, chance))
                        })
                        .collect::<Option<Vec<_>>>()?;
                    (!outputs.is_empty()).then_some(Recipe {
                        ingredient,
                        outputs,
                    })
                })
                .collect();
            (kind, recipes)
        })
        .collect();
    *RECIPES
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(recipes);
}

#[cfg(not(test))]
fn with_recipe<T>(
    kind: &str,
    host: &dyn Host,
    stack: &ItemStack,
    use_recipe: impl FnOnce(&Recipe) -> T,
) -> Option<T> {
    let recipes = RECIPES
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    recipes
        .as_ref()?
        .get(kind)?
        .iter()
        .find(|recipe| recipe.ingredient.test(host, stack))
        .map(use_recipe)
}

/// Whether a recipe of `kind` takes `stack` (`getRecipeFor(...).isPresent()`).
#[cfg(not(test))]
pub fn can_process(kind: &str, host: &dyn Host, stack: &ItemStack) -> bool {
    with_recipe(kind, host, stack, |_| ()).is_some()
}

/// `RecipeApplier.applyRecipeOn(level, stack, recipe, returnProcessingRemainder)`: every item of
/// the stack rolls each result's chance; equal results join up to their stack limit, in the order
/// they first appear. With `remainder`, the input's crafting remainder (a bucket for a water
/// bucket) comes back too, one per input item.
#[cfg(not(test))]
pub fn process(
    kind: &str,
    host: &dyn Host,
    stack: &ItemStack,
    remainder: bool,
) -> Option<Vec<ItemStack>> {
    let outputs = with_recipe(kind, host, stack, |recipe| recipe.outputs.clone())?;
    let random = RandomState::new();
    let mut rolled = Vec::new();
    for (index, (output, chance)) in outputs.into_iter().enumerate() {
        let count = roll_count(stack.count(), chance, |roll| {
            ((random.hash_one((index, roll)) >> 11) as f64) / (1_u64 << 53) as f64
        });
        let total = count.checked_mul(output.count())?;
        rolled.push((single(output)?, total));
    }
    if remainder && let Some(left) = host.item_crafting_remainder(stack) {
        rolled.push((single(left)?, stack.count()));
    }
    let mut result = Vec::new();
    for (template, count) in merge_counts(rolled) {
        let limit = stack_limit(host, &template);
        for count in stack_sizes(count, limit) {
            let mut part = template.clone();
            part.set_count(count).ok()?;
            result.push(part);
        }
    }
    Some(result)
}

/// The stack as one item, so equal results compare equal (`isSameItemSameComponents`).
#[cfg(not(test))]
fn single(mut stack: ItemStack) -> Option<ItemStack> {
    stack.set_count(1).ok()?;
    Some(stack)
}

/// The smaller of the item's default limit and the stack's own `max_stack_size` component.
#[cfg(not(test))]
fn stack_limit(host: &dyn Host, stack: &ItemStack) -> u32 {
    let limit = host.max_stack_size(stack.item()).unwrap_or(64).clamp(1, 64);
    match stack
        .components()
        .and_then(|patch| patch.as_nbt().get(&"minecraft:max_stack_size".into()))
    {
        Some(Tag::Int(own)) => limit.min((*own).clamp(1, 64) as u32),
        _ => limit,
    }
}

/// Joins the counts of equal results, keeping the order each first appears; empty rolls go.
fn merge_counts<T: PartialEq>(rolled: Vec<(T, u32)>) -> Vec<(T, u32)> {
    let mut merged: Vec<(T, u32)> = Vec::new();
    for (stack, count) in rolled {
        if count == 0 {
            continue;
        }
        match merged.iter_mut().find(|(seen, _)| *seen == stack) {
            Some((_, total)) => *total = total.saturating_add(count),
            None => merged.push((stack, count)),
        }
    }
    merged
}

fn roll_count(count: u32, chance: f64, sample: impl Fn(u32) -> f64) -> u32 {
    if chance >= 1.0 {
        return count;
    }
    if chance <= 0.0 {
        return 0;
    }
    (0..count).filter(|&roll| sample(roll) < chance).count() as u32
}

fn stack_sizes(mut left: u32, limit: u32) -> impl Iterator<Item = u32> {
    std::iter::from_fn(move || {
        let count = left.min(limit);
        left -= count;
        (count > 0).then_some(count)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn transparency_joins_an_existing_tag_file() {
        let mut files = Vec::new();
        contribute_transparency(&mut files, &["minecraft:a"]);
        let mut other = vec![(
            "tags/create:block/fan_transparent".to_owned(),
            br#"{"values":["x:y"]}"#.to_vec(),
        )];
        contribute_transparency(&mut other, &["minecraft:a"]);
        let values = |files: &[(String, Vec<u8>)]| -> Value {
            assert_eq!(files.len(), 1);
            mod_api::serde_json::from_slice::<Value>(&files[0].1).unwrap()["values"].clone()
        };
        assert_eq!(values(&files), json!(["minecraft:a"]));
        assert_eq!(values(&other), json!(["x:y", "minecraft:a"]));
    }

    #[test]
    fn converts_legacy_ingredient_lists() {
        assert_eq!(
            ingredient_json(&json!([{"item":"minecraft:ice"}, {"tag":"c:leathers"}])),
            json!(["minecraft:ice", "#c:leathers"])
        );
    }

    #[test]
    fn rolls_per_output_item_and_respects_stack_limits() {
        assert_eq!(roll_count(10, 0.3, |index| f64::from(index) / 10.0), 3);
        assert_eq!(roll_count(10, 1.0, |_| unreachable!()), 10);
        assert_eq!(roll_count(10, 0.0, |_| unreachable!()), 0);
        assert_eq!(stack_sizes(35, 16).collect::<Vec<_>>(), [16, 16, 3]);
        assert_eq!(stack_sizes(0, 16).next(), None);
    }

    #[test]
    fn equal_results_join_in_first_appearance_order() {
        // A guaranteed ingot, a 50% bonus ingot and a nugget: the ingots share stacks.
        let merged = merge_counts(vec![
            ("ingot", 10),
            ("nugget", 3),
            ("ingot", 5),
            ("dust", 0),
        ]);
        assert_eq!(merged, [("ingot", 15), ("nugget", 3)]);
    }
}
