//! Upstream's data-pack additions that a mod cannot ship as files in another
//! namespace: the Create and vanilla recipes and advancements it overrides, and the
//! Farmer's Delight conversion it injects into the recipe manager.
//!
//! Upstream injects recipes after the recipe manager loads (`RecipeInjection`), reading the
//! loaded recipe map. A Sunrise mod cannot mutate the recipe table, but it can add pack
//! files to the load that builds it (`data_pack_files`), so the same recipes are generated
//! from the recipe files the load will read. The conversion is upstream's
//! `FarmersDelightCompat` and `MixingRecipeGenerator`.

use mod_api::{Identifier, PackType, ServerHost};
use std::io::Read;

/// One item that empties into a fluid: an emptying recipe's item ingredient and its fluid.
#[derive(Clone, Debug, PartialEq)]
pub struct Emptying {
    /// The items the recipe empties.
    pub items: Vec<String>,
    /// The fluid it yields.
    pub fluid: String,
    /// The fluid's amount.
    pub amount: u32,
}

/// The pack files this mod contributes: `(path without .json, bytes)`.
pub fn pack_files(host: &mut dyn ServerHost) -> Vec<(String, Vec<u8>)> {
    let mut files = overrides();
    let recipes = read_recipes(host);
    if crate::config::basin_cooking() {
        let empties: Vec<Emptying> = recipes
            .iter()
            .filter_map(|(_, json)| emptying_recipe(json))
            .collect();
        let mut converted = 0;
        let before = files.len();
        for (id, json) in &recipes {
            if json.get("type").and_then(|t| t.as_str()) != Some("farmersdelight:cooking") {
                continue;
            }
            converted += 1;
            if id.ends_with("_manual_only") {
                continue;
            }
            let cooking_time = json
                .get("cookingtime")
                .and_then(|t| t.as_i64())
                .and_then(|t| i32::try_from(t).ok())
                .unwrap_or(200);
            let heat = crate::config::cooking_heat_condition();
            for (index, recipe) in convert_cooking(host, json, id, cooking_time, &heat, &empties)
                .into_iter()
                .enumerate()
            {
                let Some(id) = mixing_id(id, index) else {
                    continue;
                };
                files.push((
                    format!("recipe/{id}"),
                    mod_api::serde_json::to_vec(&recipe).unwrap_or_default(),
                ));
            }
        }
        if converted > 0 {
            log::info!(
                "sliceanddice: {converted} cooking recipes converted to {} mixing recipes",
                files.len() - before
            );
        }
    }
    // The cutting-board recipes become the Slicer's own cutting recipes, whether or not
    // basin cooking is on (`processingCutting`).
    for (id, json) in &recipes {
        if json.get("type").and_then(|t| t.as_str()) != Some("farmersdelight:cutting") {
            continue;
        }
        if id.ends_with("_manual_only") {
            continue;
        }
        let Some(target) = cutting_id(id) else {
            continue;
        };
        let Some(recipe) = convert_cutting(json) else {
            log::warn!("sliceanddice: cutting recipe {id} could not be converted");
            continue;
        };
        files.push((
            format!("recipe/{target}"),
            mod_api::serde_json::to_vec(&recipe).unwrap_or_default(),
        ));
    }
    files
}

/// The id of a converted cutting-board recipe, as upstream's
/// `modLoc("cutting/<namespace>/<path>")`.
pub fn cutting_id(recipe: &str) -> Option<String> {
    let (namespace, path) = recipe.split_once(':')?;
    Some(format!("sliceanddice:cutting/{namespace}/{path}"))
}

/// A Farmer's Delight cutting-board recipe as the Slicer's processing recipe
/// (`FarmersDelightCompatKt.toBasin`): each ingredient, each rollable result with its chance,
/// and the tool.
pub fn convert_cutting(json: &mod_api::serde_json::Value) -> Option<mod_api::serde_json::Value> {
    use mod_api::serde_json::{Map, Value};
    let ingredients = json.get("ingredients")?.as_array()?.clone();
    let results = json.get("result")?.as_array()?;
    let tool = cutting_tool(json.get("tool")?)?;
    let results: Vec<Value> = results
        .iter()
        .filter_map(|result| {
            let item = result.get("item")?;
            let id = item.get("id")?.as_str()?;
            let mut out = Map::new();
            out.insert("id".into(), Value::from(id));
            if let Some(count) = item.get("count") {
                out.insert("count".into(), count.clone());
            }
            if let Some(chance) = result.get("chance") {
                out.insert("chance".into(), chance.clone());
            }
            Some(Value::Object(out))
        })
        .collect();
    if results.is_empty() {
        return None;
    }
    let mut recipe = Map::new();
    recipe.insert("type".into(), Value::from("sliceanddice:cutting"));
    recipe.insert("ingredients".into(), Value::Array(ingredients));
    recipe.insert("results".into(), Value::Array(results));
    recipe.insert("tool".into(), tool);
    // processing_time and heat_requirement keep the codec defaults (0, none) and read back
    // when omitted.
    Some(Value::Object(recipe))
}

/// `ItemAbility.canPerformAction`: the item tag each Farmer's Delight tool ability checks.
pub fn ability_tag(action: &str) -> Option<&'static str> {
    Some(match action {
        "shears_carve" | "shears_harvest" | "shears_dig" => "#c:tools/shear",
        "sword_dig" => "#minecraft:swords",
        "shovel_dig" => "#minecraft:shovels",
        "pickaxe_dig" => "#minecraft:pickaxes",
        "axe_dig" | "axe_strip" => "#minecraft:axes",
        "hoe_dig" => "#minecraft:hoes",
        "knife_dig" | "knife_harvest" => "#c:tools/knife",
        _ => return None,
    })
}

/// A cutting-board tool ingredient as vanilla ingredient JSON: `fabric:any` is a union, an
/// item ability its tag, and plain values pass through. None for an unknown custom form.
pub fn cutting_tool(tool: &mod_api::serde_json::Value) -> Option<mod_api::serde_json::Value> {
    use mod_api::serde_json::Value;
    let mut alternatives = Vec::new();
    flatten_tool(tool, &mut alternatives).ok()?;
    let mut unique: Vec<Value> = Vec::new();
    for alternative in alternatives {
        if !unique.contains(&alternative) {
            unique.push(alternative);
        }
    }
    match unique.len() {
        0 => None,
        1 => unique.pop(),
        _ => Some(Value::Array(unique)),
    }
}

fn flatten_tool(
    value: &mod_api::serde_json::Value,
    out: &mut Vec<mod_api::serde_json::Value>,
) -> Result<(), ()> {
    use mod_api::serde_json::Value;
    match value.get("fabric:type").and_then(Value::as_str) {
        None => {
            out.push(value.clone());
            Ok(())
        }
        Some("fabric:any") => {
            for child in value
                .get("ingredients")
                .and_then(Value::as_array)
                .ok_or(())?
            {
                flatten_tool(child, out)?;
            }
            Ok(())
        }
        Some("farmersdelight:item_ability") => {
            let action = value.get("action").and_then(Value::as_str).ok_or(())?;
            let tag = ability_tag(action).ok_or(())?;
            out.push(Value::String(tag.into()));
            Ok(())
        }
        Some(_) => Err(()),
    }
}

/// The id of a converted cooking recipe's `index` variant, as upstream's
/// `modLoc("cooking/<namespace>/<path>_<index>")`.
pub fn mixing_id(recipe: &str, index: usize) -> Option<String> {
    let (namespace, path) = recipe.split_once(':')?;
    Some(format!("sliceanddice:cooking/{namespace}/{path}_{index}"))
}

/// The data-pack files the mod cannot ship in their namespaces, from
/// `src/overrides.json`: foreign recipes' advancements, which the data-pack loader keeps
/// below the world's packs.
fn overrides() -> Vec<(String, Vec<u8>)> {
    let text = include_str!("overrides.json");
    let Ok(mod_api::serde_json::Value::Object(map)) =
        mod_api::serde_json::from_str::<mod_api::serde_json::Value>(text)
    else {
        log::error!("sliceanddice: overrides.json is not an object");
        return Vec::new();
    };
    map.into_iter()
        .map(|(path, value)| {
            (
                path,
                mod_api::serde_json::to_vec(&value).unwrap_or_default(),
            )
        })
        .collect()
}

/// Every recipe file of the server data stack, as `(recipe id, JSON)`, in resource id
/// order. A file that doesn't parse is skipped, as the game would skip it.
fn read_recipes(host: &mut dyn ServerHost) -> Vec<(String, mod_api::serde_json::Value)> {
    let ids = host.list_resources(PackType::ServerData, "recipe", ".json");
    let mut out = Vec::new();
    for id in ids {
        let Some(bytes) = read_resource(host, &id) else {
            continue;
        };
        let Some(json) = mod_api::serde_json::from_slice(&bytes).ok() else {
            continue;
        };
        let path = id.path().strip_prefix("recipe/").unwrap_or(id.path());
        let path = path.strip_suffix(".json").unwrap_or(path);
        out.push((format!("{}:{path}", id.namespace()), json));
    }
    out
}

/// The winning bytes of one resource.
fn read_resource(host: &mut dyn ServerHost, id: &Identifier) -> Option<Vec<u8>> {
    let mut reader = host.open_resource(PackType::ServerData, id).ok()??;
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

/// An emptying recipe's item ingredient and fluid result, as
/// `getFromEmptying`/`resultingFluid` read it.
pub fn emptying_recipe(json: &mod_api::serde_json::Value) -> Option<Emptying> {
    if json.get("type").and_then(|t| t.as_str()) != Some("create:emptying") {
        return None;
    }
    let ingredient = json.get("ingredients")?.as_array()?.first()?.clone();
    let items = ingredient_items(&ingredient);
    if items.is_empty() {
        return None;
    }
    let results = json.get("results")?.as_array()?;
    let (fluid, amount) = results.iter().find_map(|result| {
        let fluid = result.get("id")?.as_str()?;
        let amount = result.get("amount")?.as_u64()?;
        Some((fluid.to_owned(), amount as u32))
    })?;
    Some(Emptying {
        items,
        fluid,
        amount,
    })
}

/// The item ids an ingredient JSON names, without tags expanded: a bare id, `#tag`
/// (none) or a list of them. Enough to compare an emptying recipe's item with a cooking
/// ingredient, which is what upstream's `Ingredient.test` decides on.
fn ingredient_items(json: &mod_api::serde_json::Value) -> Vec<String> {
    use mod_api::serde_json::Value;
    match json {
        Value::String(id) => {
            if id.starts_with('#') {
                Vec::new()
            } else {
                vec![id.clone()]
            }
        }
        Value::Array(list) => list.iter().flat_map(ingredient_items).collect(),
        Value::Object(map) => map
            .get("item")
            .and_then(|item| item.as_str())
            .map(|item| vec![item.to_owned()])
            .or_else(|| {
                map.get("id")
                    .and_then(|item| item.as_str())
                    .map(|item| vec![item.to_owned()])
            })
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

/// One ingredient's conversion: what it was, the fluids it can become and the items left.
#[derive(Clone, Debug, PartialEq)]
pub struct IngredientPlan {
    /// The original ingredient JSON, to drop when it becomes something else.
    pub original: mod_api::serde_json::Value,
    /// The fluids its items empty into, one per fluid type with the least amount.
    pub fluids: Vec<(String, u32)>,
    /// The ingredient of the items left, none when every item became a fluid.
    pub remainder: Option<mod_api::serde_json::Value>,
}

/// `MixingRecipeGenerator.findFluids`: split an ingredient's items into fluids and the rest.
/// `items` are the item ids the ingredient accepts and `fluid_of` what each empties into.
pub fn plan_ingredient(
    original: mod_api::serde_json::Value,
    items: &[String],
    fluid_of: impl Fn(&str) -> Option<(String, u32)>,
) -> IngredientPlan {
    let mut fluids: Vec<(String, u32)> = Vec::new();
    let mut rest: Vec<String> = Vec::new();
    for item in items {
        match fluid_of(item) {
            Some((fluid, amount)) => {
                // Grouped by fluid type, keeping the smallest amount.
                match fluids.iter_mut().find(|(id, _)| *id == fluid) {
                    Some((_, held)) => *held = (*held).min(amount),
                    None => fluids.push((fluid, amount)),
                }
            }
            None => rest.push(item.clone()),
        }
    }
    let remainder = (!rest.is_empty()).then(|| {
        mod_api::serde_json::Value::Array(
            rest.into_iter()
                .map(mod_api::serde_json::Value::String)
                .collect(),
        )
    });
    IngredientPlan {
        original,
        fluids,
        remainder,
    }
}

/// The recipe variants one cooking recipe converts to, as `resolveAll` folds them: one per
/// fluid choice, and one keeping the items when a fluid choice leaves some.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ingredients {
    /// The item ingredient JSONs.
    pub items: Vec<mod_api::serde_json::Value>,
    /// The fluid ingredients, id and amount.
    pub fluids: Vec<(String, u32)>,
}

impl Ingredients {
    /// `replaceItems`: the original dropped, the remainder added.
    fn replace_items(
        &self,
        original: &mod_api::serde_json::Value,
        new: &mod_api::serde_json::Value,
    ) -> Self {
        let mut items: Vec<_> = self
            .items
            .iter()
            .filter(|item| *item != original)
            .cloned()
            .collect();
        items.push(new.clone());
        Self {
            items,
            fluids: self.fluids.clone(),
        }
    }

    /// `replaceItemsWithFluid`: the original dropped, the fluid added or its amount added to
    /// the same fluid.
    fn replace_items_with_fluid(
        &self,
        original: &mod_api::serde_json::Value,
        fluid: &str,
        amount: u32,
    ) -> Self {
        let items: Vec<_> = self
            .items
            .iter()
            .filter(|item| *item != original)
            .cloned()
            .collect();
        let mut fluids = self.fluids.clone();
        match fluids.iter_mut().find(|(id, _)| id == fluid) {
            Some((_, held)) => *held += amount,
            None => fluids.push((fluid.to_owned(), amount)),
        }
        Self { items, fluids }
    }

    /// `createRecipe`: the mixing recipe JSON.
    pub fn create_recipe(
        &self,
        cook_time: i32,
        output: &mod_api::serde_json::Value,
        heat: &str,
    ) -> mod_api::serde_json::Value {
        use mod_api::serde_json::{Value, json};
        let mut ingredients: Vec<Value> = self.items.clone();
        for (fluid, amount) in &self.fluids {
            ingredients.push(json!({"type": "neoforge:single", "amount": amount, "fluid": fluid}));
        }
        let mut recipe = mod_api::serde_json::Map::new();
        recipe.insert("type".into(), Value::from("create:mixing"));
        if heat != "none" {
            recipe.insert("heat_requirement".into(), Value::from(heat));
        }
        recipe.insert("ingredients".into(), Value::Array(ingredients));
        recipe.insert("results".into(), Value::Array(vec![output.clone()]));
        recipe.insert("processing_time".into(), Value::from(cook_time));
        Value::Object(recipe)
    }
}

/// The item id of a cooking recipe's output container (`{"id": "minecraft:bowl"}`), if any.
fn container_item(container: &mod_api::serde_json::Value) -> Option<String> {
    let id = container
        .get("id")
        .or_else(|| container.get("item"))
        .and_then(|id| id.as_str())?;
    (!id.is_empty() && id != "minecraft:air").then(|| id.to_owned())
}

/// `MixingRecipeGenerator.resolveAll`'s fold: each ingredient that can become a fluid
/// branches the variants, keeping the remaining items as another branch when some are left.
pub fn mixing_variants(
    plans: &[IngredientPlan],
    initial: Ingredients,
    replace: bool,
) -> Vec<Ingredients> {
    plans.iter().fold(vec![initial], |previous, plan| {
        if !replace || plan.fluids.is_empty() {
            return previous;
        }
        let mut next: Vec<Ingredients> = plan
            .fluids
            .iter()
            .flat_map(|(fluid, amount)| {
                previous
                    .iter()
                    .map(move |held| held.replace_items_with_fluid(&plan.original, fluid, *amount))
            })
            .collect();
        if let Some(remainder) = &plan.remainder {
            next.extend(
                previous
                    .iter()
                    .map(|held| held.replace_items(&plan.original, remainder)),
            );
        }
        next
    })
}

/// Whether a recipe has ingredients and a result, as Create's `validate` requires.
fn valid(recipe: &mod_api::serde_json::Value) -> bool {
    let ingredients = recipe
        .get("ingredients")
        .and_then(|i| i.as_array())
        .is_some_and(|i| !i.is_empty());
    let results = recipe
        .get("results")
        .and_then(|r| r.as_array())
        .is_some_and(|r| !r.is_empty());
    ingredients && results
}

/// The mixing recipes one cooking recipe converts to, as `basinCookingRecipes` builds them:
/// the output container joins the ingredients, then each ingredient that can become a fluid
/// branches the recipe. If no variant validates, the unconverted recipe is kept.
pub fn convert_cooking(
    host: &mut dyn ServerHost,
    json: &mod_api::serde_json::Value,
    id: &str,
    cook_time: i32,
    heat: &str,
    empties: &[Emptying],
) -> Vec<mod_api::serde_json::Value> {
    let Some(output) = json.get("result") else {
        return Vec::new();
    };
    let Some(ingredients) = json.get("ingredients").and_then(|i| i.as_array()) else {
        return Vec::new();
    };
    let mut original: Vec<mod_api::serde_json::Value> = ingredients.clone();
    if let Some(container) = json.get("container").and_then(container_item) {
        original.push(mod_api::serde_json::Value::String(container));
    }
    let plans: Vec<IngredientPlan> = original
        .iter()
        .map(|ingredient| {
            let items = host
                .recipe_ingredient(&ingredient.to_string())
                .ok()
                .flatten()
                .map(|parsed| parsed.order.clone())
                .unwrap_or_default();
            let fluid_of = |item: &str| {
                empties
                    .iter()
                    .find(|emptying| emptying.items.iter().any(|it| it == item))
                    .map(|emptying| (emptying.fluid.clone(), emptying.amount))
            };
            plan_ingredient(ingredient.clone(), &items, fluid_of)
        })
        .collect();
    let initial = Ingredients {
        items: original,
        fluids: Vec::new(),
    };
    let variants = mixing_variants(
        &plans,
        initial.clone(),
        crate::config::replace_fluid_containers(),
    );
    let mut out = Vec::new();
    for variant in &variants {
        let recipe = variant.create_recipe(cook_time, output, heat);
        if valid(&recipe) {
            out.push(recipe);
        }
    }
    if out.is_empty() {
        let fallback = initial.create_recipe(cook_time, output, heat);
        if valid(&fallback) {
            out.push(fallback);
        } else {
            log::warn!("sliceanddice: cannot convert cooking recipe {id}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn an_emptying_recipe_reads_its_item_and_fluid() {
        let json = json!({
            "type": "create:emptying",
            "ingredients": ["create:builders_tea"],
            "results": [{"id": "minecraft:glass_bottle"}, {"amount": 250, "id": "create:tea"}]
        });
        assert_eq!(
            emptying_recipe(&json),
            Some(Emptying {
                items: vec!["create:builders_tea".into()],
                fluid: "create:tea".into(),
                amount: 250,
            })
        );
        assert_eq!(emptying_recipe(&json!({"type": "create:mixing"})), None);
    }

    #[test]
    fn a_fluid_ingredient_is_grouped_by_type_with_the_least_amount() {
        let plan = plan_ingredient(
            json!("bucket"),
            &[
                "a:water_bucket".into(),
                "b:water_bottle".into(),
                "a:apple".into(),
            ],
            |item| match item {
                "a:water_bucket" => Some(("minecraft:water".into(), 1000)),
                "b:water_bottle" => Some(("minecraft:water".into(), 250)),
                _ => None,
            },
        );
        assert_eq!(plan.fluids, vec![("minecraft:water".to_owned(), 250)]);
        assert_eq!(plan.remainder, Some(json!(["a:apple"])));
        // Every item a fluid: no remaining item ingredient.
        let all = plan_ingredient(json!("x"), &["a:water_bucket".into()], |_| {
            Some(("minecraft:water".into(), 1000))
        });
        assert_eq!(all.remainder, None);
    }

    #[test]
    fn replacing_keeps_order_and_adds_fluid_amounts() {
        let start = Ingredients {
            items: vec![json!("a"), json!("b"), json!("a")],
            fluids: vec![("minecraft:water".into(), 250)],
        };
        let with_fluid = start.replace_items_with_fluid(&json!("a"), "minecraft:water", 250);
        assert_eq!(with_fluid.items, vec![json!("b")]);
        assert_eq!(with_fluid.fluids, vec![("minecraft:water".to_owned(), 500)]);
        let with_item = start.replace_items(&json!("a"), &json!(["c", "d"]));
        assert_eq!(with_item.items, vec![json!("b"), json!(["c", "d"])]);
        assert_eq!(with_item.fluids, start.fluids);
    }

    #[test]
    fn a_converted_recipe_keeps_upstreams_id() {
        assert_eq!(
            mixing_id("farmersdelight:cooking/apple_cider", 0).as_deref(),
            Some("sliceanddice:cooking/farmersdelight/cooking/apple_cider_0")
        );
        assert_eq!(mixing_id("no_namespace", 1), None);
    }

    #[test]
    fn a_container_becomes_an_item_ingredient() {
        assert_eq!(
            container_item(&json!({"id": "minecraft:bowl"})),
            Some("minecraft:bowl".into())
        );
        assert_eq!(
            container_item(&json!({"item": "minecraft:bucket"})),
            Some("minecraft:bucket".into())
        );
        assert_eq!(container_item(&json!({"id": "minecraft:air"})), None);
        assert_eq!(container_item(&json!("junk")), None);
    }

    #[test]
    fn fluid_ingredients_branch_the_variants() {
        let plans = vec![
            plan_ingredient(json!("bucket"), &["a:water_bucket".into()], |_| {
                Some(("minecraft:water".into(), 1000))
            }),
            plan_ingredient(json!("apple"), &["a:apple".into()], |_| None),
        ];
        let initial = Ingredients {
            items: vec![json!("bucket"), json!("apple")],
            fluids: Vec::new(),
        };
        let variants = mixing_variants(&plans, initial.clone(), true);
        // The fluid variant only: the container became a fluid with no items left.
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].items, vec![json!("apple")]);
        assert_eq!(
            variants[0].fluids,
            vec![("minecraft:water".to_owned(), 1000)]
        );
        // With the config off, the recipe is unchanged.
        assert_eq!(
            mixing_variants(&plans, initial.clone(), false),
            vec![initial]
        );
    }

    #[test]
    fn a_converted_cooking_recipe_is_a_mixing_recipe() {
        let plan = Ingredients {
            items: vec![json!("#c:foods/raw_cod")],
            fluids: vec![("minecraft:water".into(), 250)],
        };
        let recipe = plan.create_recipe(
            200,
            &json!({"id": "farmersdelight:baked_cod_stew"}),
            "heated",
        );
        assert_eq!(recipe["type"], "create:mixing");
        assert_eq!(recipe["heat_requirement"], "heated");
        assert_eq!(recipe["processing_time"], 200);
        assert_eq!(
            recipe["ingredients"][1],
            json!({"type": "neoforge:single", "amount": 250, "fluid": "minecraft:water"})
        );
        assert_eq!(recipe["results"][0]["id"], "farmersdelight:baked_cod_stew");
        // No heat: the field is left out, as Create's serializer writes it.
        let plain = plan.create_recipe(100, &json!({"id": "x:y"}), "none");
        assert!(plain.get("heat_requirement").is_none());
    }

    #[test]
    fn a_converted_cutting_recipe_keeps_upstreams_id_and_shape() {
        assert_eq!(
            cutting_id("farmersdelight:cutting/acacia_log").as_deref(),
            Some("sliceanddice:cutting/farmersdelight/cutting/acacia_log")
        );
        let json = json!({
            "type": "farmersdelight:cutting",
            "ingredients": ["minecraft:acacia_log"],
            "result": [
                {"item": {"id": "minecraft:stripped_acacia_log"}},
                {"chance": 0.5, "item": {"id": "farmersdelight:tree_bark", "count": 2}}
            ],
            "tool": {"fabric:type": "farmersdelight:item_ability", "action": "axe_strip"}
        });
        let converted = convert_cutting(&json).unwrap();
        assert_eq!(converted["type"], "sliceanddice:cutting");
        assert_eq!(converted["ingredients"], json!(["minecraft:acacia_log"]));
        assert_eq!(converted["tool"], "#minecraft:axes");
        assert_eq!(
            converted["results"],
            json!([
                {"id": "minecraft:stripped_acacia_log"},
                {"id": "farmersdelight:tree_bark", "count": 2, "chance": 0.5}
            ])
        );
        // A recipe with no item results converts to nothing.
        let none = json!({"ingredients": ["a:b"], "result": [], "tool": "#minecraft:axes"});
        assert_eq!(convert_cutting(&none), None);
    }

    #[test]
    fn a_tool_ingredient_flattens_as_fd_reads_it() {
        assert_eq!(
            cutting_tool(&json!("#c:tools/knife")),
            Some(json!("#c:tools/knife"))
        );
        assert_eq!(
            cutting_tool(
                &json!({"fabric:type": "farmersdelight:item_ability", "action": "pickaxe_dig"})
            ),
            Some(json!("#minecraft:pickaxes"))
        );
        // fabric:any is a union, identical alternatives kept once.
        assert_eq!(
            cutting_tool(&json!({"fabric:type": "fabric:any", "ingredients": [
                {"fabric:type": "farmersdelight:item_ability", "action": "axe_dig"},
                "#minecraft:axes",
                "minecraft:iron_axe"
            ]})),
            Some(json!(["#minecraft:axes", "minecraft:iron_axe"]))
        );
        assert_eq!(
            cutting_tool(&json!({"fabric:type": "farmersdelight:item_ability", "action": "fly"})),
            None
        );
        assert_eq!(ability_tag("knife_dig"), Some("#c:tools/knife"));
        assert_eq!(ability_tag("fly"), None);
    }

    #[test]
    fn every_foreign_file_is_contributed_with_its_namespace_path() {
        let files = overrides();
        let paths: Vec<&str> = files.iter().map(|(path, _)| path.as_str()).collect();
        assert!(paths.contains(&"advancement/minecraft:recipes/misc/sprinkler_conversion_0"));
        assert!(paths.contains(&"advancement/minecraft:recipes/misc/sprinkler_conversion_1"));
        for (path, bytes) in &files {
            assert!(
                mod_api::serde_json::from_slice::<mod_api::serde_json::Value>(bytes).is_ok(),
                "{path}"
            );
        }
    }
}
