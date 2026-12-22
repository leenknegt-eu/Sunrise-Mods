//! The fan processing recipes (`ProcessingRecipe` JSON with `ingredients` and `results`), read at
//! each data load and applied as Create's `RecipeApplier.applyRecipeOn` does.

use mod_api::serde_json::Value;
use mod_api::{Ingredient, ItemStack, ReloadContext};
use mod_api::{Host, Tag};
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The mod's recipes for coloured air: each names its `color`.
const COLORING: &str = "create_dragons_plus:coloring";

/// How many times the recipes were loaded, for what is kept from them elsewhere.
static LOADS: AtomicU64 = AtomicU64::new(0);

pub fn generation() -> u64 {
    LOADS.load(Ordering::Relaxed)
}

static RECIPES: RwLock<Option<HashMap<&'static str, Vec<Recipe>>>> = RwLock::new(None);

struct Recipe {
    ingredient: Ingredient,
    outputs: Vec<(ItemStack, f64)>,
    /// The dye variant a `coloring` recipe is for.
    color: Option<String>,
    /// `AllRecipeTypes.CAN_BE_AUTOMATED` refuses it: only a player's hands run it.
    by_hand: bool,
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

pub fn ingredient_json(value: &Value) -> Value {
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
                    let [ingredient] = recipe.json.get("ingredients")?.as_array()?.as_slice() else {
                        return None;
                    };
                    let ingredient = cx.recipe_ingredient(&ingredient_json(ingredient).to_string()).ok()??;
                    let outputs = recipe
                        .json
                        .get("results")?
                        .as_array()?
                        .iter()
                        .map(|value| {
                            let result = value.get("item").filter(|item| item.is_object()).unwrap_or(value);
                            let stack = cx.recipe_result(&result.to_string()).ok()??;
                            let chance = value.get("chance").and_then(Value::as_f64).unwrap_or(1.0);
                            Some((stack, chance))
                        })
                        .collect::<Option<Vec<_>>>()?;
                    let color = recipe.json.get("color").and_then(Value::as_str).map(str::to_owned);
                    let by_hand = recipe.id.ends_with("_manual_only");
                    (!outputs.is_empty()).then_some(Recipe { ingredient, outputs, color, by_hand })
                })
                .collect();
            (kind, recipes)
        })
        .collect();
    *RECIPES.write().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(recipes);
    LOADS.fetch_add(1, Ordering::Relaxed);
}

/// The first recipe of `kind`, for the dye variant `color` if one is given, that takes `stack`.
fn with_recipe<T>(
    kind: &str,
    color: Option<&str>,
    host: &dyn Host,
    stack: &ItemStack,
    use_recipe: impl FnOnce(&Recipe) -> T,
) -> Option<T> {
    let recipes = RECIPES.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    let takes = |recipe: &&Recipe| {
        recipe.color.as_deref() == color && recipe.ingredient.test(host, stack)
    };
    recipes.as_ref()?.get(kind)?.iter().find(takes).map(use_recipe)
}

/// Whether a recipe of `kind` takes `stack` (`getRecipeFor(...).isPresent()`).
#[cfg(not(test))]
pub fn can_process(kind: &str, host: &dyn Host, stack: &ItemStack) -> bool {
    with_recipe(kind, None, host, stack, |_| ()).is_some()
}

/// `SandingFanProcessingType`: a sanding recipe, or else a sandpaper polishing, that a machine
/// may run.
#[cfg(not(test))]
fn sanding(host: &dyn Host, stack: &ItemStack) -> Option<Vec<(ItemStack, f64)>> {
    ["create_dragons_plus:sanding", "create:sandpaper_polishing"]
        .into_iter()
        .find_map(|kind| {
            with_recipe(kind, None, host, stack, |recipe| (!recipe.by_hand).then(|| recipe.outputs.clone()))
        })?
}

#[cfg(not(test))]
pub fn can_sand(host: &dyn Host, stack: &ItemStack) -> bool {
    sanding(host, stack).is_some()
}

#[cfg(not(test))]
pub fn sand(host: &dyn Host, stack: &ItemStack) -> Option<Vec<ItemStack>> {
    apply(host, sanding(host, stack)?, stack, false)
}

/// Whether a coloring recipe of the dye variant `color` takes `stack`.
pub fn can_colour(color: &str, host: &dyn Host, stack: &ItemStack) -> bool {
    with_recipe(COLORING, Some(color), host, stack, |_| ()).is_some()
}

/// What a coloring recipe makes of a whole stack.
pub fn colour(color: &str, host: &dyn Host, stack: &ItemStack) -> Option<Vec<ItemStack>> {
    let outputs = with_recipe(COLORING, Some(color), host, stack, |recipe| recipe.outputs.clone())?;
    apply(host, outputs, stack, false)
}

/// The first result of a coloring recipe (`ProcessingRecipe.assemble`).
pub fn first(color: &str, host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    with_recipe(COLORING, Some(color), host, stack, |recipe| {
        recipe.outputs.first().map(|(stack, _)| stack.clone())
    })?
}

/// `ItemHelper.multipliedOutput`: `made` as often as there were inputs, in whole stacks.
pub fn multiplied(host: &dyn Host, made: ItemStack, times: u32) -> Option<Vec<ItemStack>> {
    let total = made.count().checked_mul(times)?;
    let limit = stack_limit(host, &made);
    stack_sizes(total, limit)
        .map(|count| {
            let mut part = made.clone();
            part.set_count(count).ok()?;
            Some(part)
        })
        .collect()
}

/// `RecipeApplier.applyRecipeOn(level, stack, recipe, returnProcessingRemainder)`: every item of
/// the stack rolls each result's chance; equal results join up to their stack limit, in the order
/// they first appear. With `remainder`, the input's crafting remainder (a bucket for a water
/// bucket) comes back too, one per input item.
#[cfg(not(test))]
pub fn process(kind: &str, host: &dyn Host, stack: &ItemStack, remainder: bool) -> Option<Vec<ItemStack>> {
    apply(host, with_recipe(kind, None, host, stack, |recipe| recipe.outputs.clone())?, stack, remainder)
}

fn apply(
    host: &dyn Host,
    outputs: Vec<(ItemStack, f64)>,
    stack: &ItemStack,
    remainder: bool,
) -> Option<Vec<ItemStack>> {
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
fn single(mut stack: ItemStack) -> Option<ItemStack> {
    stack.set_count(1).ok()?;
    Some(stack)
}

/// The smaller of the item's default limit and the stack's own `max_stack_size` component.
fn stack_limit(host: &dyn Host, stack: &ItemStack) -> u32 {
    let limit = host.max_stack_size(stack.item()).unwrap_or(64).clamp(1, 64);
    match stack.components().and_then(|patch| patch.as_nbt().get(&"minecraft:max_stack_size".into())) {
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
        let mut other = vec![("tags/create:block/fan_transparent".to_owned(), br#"{"values":["x:y"]}"#.to_vec())];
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
    fn a_result_comes_once_for_every_input() {
        let mut host = mod_api::testing::FakeHost::new();
        let wool = crate::filter::tests::stack(&mut host, "minecraft:red_wool", 1);
        let made = multiplied(&host, wool, 130).unwrap();
        assert_eq!(made.iter().map(ItemStack::count).collect::<Vec<_>>(), [64, 64, 2]);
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
        let merged = merge_counts(vec![("ingot", 10), ("nugget", 3), ("ingot", 5), ("dust", 0)]);
        assert_eq!(merged, [("ingot", 15), ("nugget", 3)]);
    }
}
