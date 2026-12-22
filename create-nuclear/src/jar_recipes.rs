//! The original jar's recipes, converted in memory from the player's own copy of it.
//!
//! Create Nuclear's licence is all rights reserved (its statements disagree; the
//! repository's rule treats it so), and the game refuses its recipes as they are: they
//! name an ingredient `{"item": id}` or `{"tag": tag}`, which 26.3 writes `"id"` and
//! `"#tag"`. `data/createnuclear/recipe_filter/jar.json` removes them from every load.
//! Before a world's tables are built the reload listener here reads them, unfiltered,
//! and `data_pack_files` then adds the converted ones as `createnuclear:jar/<path>`,
//! which the filter doesn't name.
//!
//! Recipes with load conditions are converted only when the
//! conditions hold for this port's mod set (`neoforge:mod_loaded` is evaluated, other
//! condition types are left out).

use mod_api::serde_json::{Map, Value, from_slice};
use mod_api::{
    AddServerReloadListenersEvent, DataPackFilesEvent, FileToIdConverter, Identifier,
    ReloadResourceError, ServerReloadContext, ServerReloadListener,
};
use std::sync::{Arc, Mutex, PoisonError};

/// What the listener converted last, waiting for the tables' build that follows it.
static CONVERTED: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

struct JarRecipes(&'static str);

impl ServerReloadListener for JarRecipes {
    /// The tables are built between the prepares and the applies, so the result is left here.
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let converted: Vec<_> = context
            .list()
            .filter(|id| id.namespace() == self.0)
            .filter_map(|id| {
                let recipe = convert(context.read(id)?)?;
                Some(files(
                    id,
                    format!("recipe/{}:jar/{}", self.0, id.path()),
                    recipe,
                ))
            })
            .flatten()
            .collect();
        log::info!(
            "{}: {} of the jar's recipes converted",
            self.0,
            converted.len()
        );
        *CONVERTED.lock().unwrap_or_else(PoisonError::into_inner) = converted;
        Ok(Box::new(|| {}))
    }
}

/// Adds the listener for the jar of mod `id`.
pub fn listen(id: &'static str, event: &mut AddServerReloadListenersEvent<'_>) {
    let (Ok(name), Ok(recipes)) = (
        Identifier::parse(&format!("{id}:jar_recipes")),
        FileToIdConverter::json("recipe"),
    ) else {
        return;
    };
    if let Err(e) = event
        .listeners
        .add_listener(name, recipes, Arc::new(JarRecipes(id)))
    {
        log::error!("{id}: the jar's recipes won't load: {e:?}");
    }
}

/// Adds the converted recipes to the load.
pub fn contribute(event: &mut DataPackFilesEvent<'_>) {
    let converted = CONVERTED.lock().unwrap_or_else(PoisonError::into_inner);
    event.files.extend(converted.iter().cloned());
}

/// Whether a mod named by a `neoforge:mod_loaded` condition is on in this port.
/// Create and the mod itself are; TFMG is not ported (its licence forbids ports).
pub fn mod_loaded(id: &str) -> bool {
    matches!(id, "minecraft" | "create" | "createnuclear")
}

/// Whether a recipe's load conditions hold. Unknown condition types are false:
/// the recipe is left out rather than failing the whole data load.
fn conditions_hold(conditions: &Value) -> bool {
    let list = match conditions {
        Value::Array(list) => list,
        other => return condition_holds(other),
    };
    list.iter().all(condition_holds)
}

fn condition_holds(condition: &Value) -> bool {
    let Value::Object(o) = condition else {
        return false;
    };
    match o.get("type").and_then(Value::as_str) {
        Some("neoforge:mod_loaded") => o
            .get("modid")
            .and_then(Value::as_str)
            .is_some_and(mod_loaded),
        Some("neoforge:not") => o.get("value").is_some_and(|value| !condition_holds(value)),
        // `neoforge:and`/`or` and the rest are not used by this jar; leave them out.
        _ => false,
    }
}

/// What a converted recipe adds to the load: the recipe under the port's own id, and a smelting
/// recipe under its original id too. The game's loot reader (what smelts a drop) reads every
/// `minecraft:smelting` recipe without looking at recipe filters, and a world doesn't open over
/// one in the old form. The filter still keeps that second copy out of the furnaces.
fn files(id: &Identifier, own: String, recipe: Vec<u8>) -> Vec<(String, Vec<u8>)> {
    let smelting = from_slice::<Value>(&recipe).is_ok_and(|recipe| {
        recipe.get("type").and_then(Value::as_str) == Some("minecraft:smelting")
    });
    let mut files = Vec::new();
    if smelting {
        files.push((
            format!("recipe/{}:{}", id.namespace(), id.path()),
            recipe.clone(),
        ));
    }
    files.push((own, recipe));
    files
}

/// A recipe in 26.3's form; `None` when it isn't JSON or isn't ported.
fn convert(recipe: &[u8]) -> Option<Vec<u8>> {
    let mut recipe: Value = from_slice(recipe).ok()?;
    if let Some(conditions) = recipe.get("neoforge:conditions")
        && !conditions_hold(conditions)
    {
        return None;
    }
    ingredients(&mut recipe);
    // An empty list was how a smithing recipe said "no template"; now it leaves the key out.
    if let Some(recipe) = recipe.as_object_mut() {
        for slot in ["template", "addition"] {
            if recipe
                .get(slot)
                .and_then(Value::as_array)
                .is_some_and(Vec::is_empty)
            {
                recipe.remove(slot);
            }
        }
    }
    results(&mut recipe);
    Some(recipe.to_string().into_bytes())
}

fn ingredients(v: &mut Value) {
    match v {
        Value::Object(o) if o.len() == 1 && (o.contains_key("item") || o.contains_key("tag")) => {
            let new = match (o.get("item"), o.get("tag")) {
                (Some(Value::String(item)), _) => item.clone(),
                (_, Some(Value::String(tag))) => format!("#{tag}"),
                _ => return,
            };
            *v = Value::String(new);
        }
        Value::Object(o) => {
            for (key, v) in o.iter_mut() {
                // Results keep their form, and a load condition's arguments are its own.
                if !matches!(key.as_str(), "result" | "results" | "neoforge:conditions") {
                    ingredients(v);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(ingredients),
        _ => {}
    }
}

/// `{"item": {"id": ...}, "chance": ...}` is the 1.21.1 form of a result; 26.3 reads the item
/// stack itself, `{"id": ..., "chance": ...}`.
fn results(v: &mut Value) {
    match v {
        Value::Object(o) => {
            if let Some(Value::Array(list)) = o.get_mut("results") {
                for entry in list {
                    let Value::Object(entry) = entry else {
                        continue;
                    };
                    let Some(Value::Object(item)) = entry.get("item") else {
                        continue;
                    };
                    if !item.contains_key("id") {
                        continue;
                    }
                    let mut flat: Map<String, Value> = item.clone();
                    for (key, value) in std::mem::take(entry) {
                        if key != "item" {
                            flat.insert(key, value);
                        }
                    }
                    *entry = flat;
                }
            }
            for (key, v) in o.iter_mut() {
                if key != "results" {
                    results(v);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(results),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn converted(old: Value) -> Option<Value> {
        convert(old.to_string().as_bytes()).map(|bytes| from_slice(&bytes).unwrap())
    }

    #[test]
    fn ingredients_are_converted_and_results_kept() {
        let old = json!({
            "type": "minecraft:crafting_shaped",
            "key": {"A": {"item": "a:b"}, "B": [{"item": "a:c"}, {"tag": "c:d"}]},
            "ingredient": {"tag": "c:ingots/zinc"},
            "result": {"id": "a:e", "count": 2},
        });
        let new = converted(old.clone()).unwrap();
        assert_eq!(new["key"], json!({"A": "a:b", "B": ["a:c", "#c:d"]}));
        assert_eq!(new["ingredient"], "#c:ingots/zinc");
        assert_eq!(new["result"], old["result"]);
        assert_eq!(convert(b"not json"), None);
    }

    #[test]
    fn nested_results_are_flattened_with_their_chance() {
        let old = json!({
            "type": "create:mixing",
            "ingredients": [{"item": "minecraft:clay_ball"}],
            "results": [{"item": {"id": "create:asurine"}}, {"item": {"id": "create:zinc_nugget"}, "chance": 0.3}],
        });
        let new = converted(old).unwrap();
        assert_eq!(new["ingredients"], json!(["minecraft:clay_ball"]));
        assert_eq!(
            new["results"],
            json!([{"id": "create:asurine"}, {"id": "create:zinc_nugget", "chance": 0.3}])
        );
    }

    #[test]
    fn fan_processing_recipes_are_converted() {
        let old = json!({
            "type": "createnuclear:enriched",
            "ingredients": [{"item": "createnuclear:yellowcake"}],
            "results": [{"id": "createnuclear:enriched_yellowcake"}],
        });
        let new = converted(old).unwrap();
        assert_eq!(new["type"], "createnuclear:enriched");
        assert_eq!(new["ingredients"], json!(["createnuclear:yellowcake"]));
        assert_eq!(
            new["results"],
            json!([{"id":"createnuclear:enriched_yellowcake"}])
        );
    }

    #[test]
    fn load_conditions_are_evaluated_for_this_mod_set() {
        // TFMG isn't ported, so `not mod_loaded(tfmg)` holds and `mod_loaded(tfmg)` doesn't.
        let not_tfmg = json!({
            "type": "create:crushing",
            "ingredients": [{"item": "createnuclear:nitrate"}],
            "neoforge:conditions": [{"type": "neoforge:not", "value": {"type": "neoforge:mod_loaded", "modid": "tfmg"}}],
        });
        assert!(converted(not_tfmg).is_some());
        let tfmg = json!({
            "type": "create:splashing",
            "ingredients": [{"item": "minecraft:limesand"}],
            "neoforge:conditions": [{"type": "neoforge:mod_loaded", "modid": "tfmg"}],
        });
        assert_eq!(converted(tfmg), None);
        // An unknown condition type is left out rather than loaded wrongly.
        let unknown = json!({
            "type": "create:crushing",
            "ingredients": [{"item": "minecraft:stone"}],
            "neoforge:conditions": [{"type": "some:condition"}],
        });
        assert_eq!(converted(unknown), None);
    }

    #[test]
    fn the_mechanical_crafting_shape_is_kept() {
        let old = json!({
            "type": "create:mechanical_crafting",
            "accept_mirrored": true,
            "key": {"C": {"item": "createnuclear:reactor_casing"}, "S": {"tag": "c:ingots/steel"}},
            "pattern": ["CCC", "CSC", "CCC"],
            "result": {"count": 1, "id": "createnuclear:reactor_core"},
        });
        let new = converted(old).unwrap();
        assert_eq!(new["key"]["C"], "createnuclear:reactor_casing");
        assert_eq!(new["key"]["S"], "#c:ingots/steel");
        assert_eq!(new["pattern"], json!(["CCC", "CSC", "CCC"]));
        assert_eq!(new["result"]["id"], "createnuclear:reactor_core");
    }
}

#[cfg(test)]
mod smelting_tests {
    use super::*;

    #[test]
    fn a_smelting_recipe_also_replaces_its_original() {
        let id = Identifier::parse("createnuclear:smelting/x").unwrap();
        let of = |json: &str| {
            let recipe = convert(json.as_bytes()).unwrap();
            files(&id, "recipe/own:jar/x".into(), recipe)
        };
        let smelted = of(
            r#"{"type":"minecraft:smelting","ingredient":{"tag":"c:ores"},"result":{"id":"a:b"}}"#,
        );
        assert_eq!(smelted.len(), 2);
        assert_eq!(smelted[0].0, "recipe/createnuclear:smelting/x");
        let recipe: Value = from_slice(&smelted[0].1).unwrap();
        assert_eq!(recipe["ingredient"], "#c:ores");
        assert_eq!(smelted[1].0, "recipe/own:jar/x");
        let blasted = of(
            r#"{"type":"minecraft:blasting","ingredient":{"item":"a:c"},"result":{"id":"a:b"}}"#,
        );
        assert_eq!(blasted.len(), 1);
    }

    #[test]
    fn an_empty_smithing_template_is_left_out() {
        let recipe = convert(
            br#"{"type":"minecraft:smithing_transform","template":[],"base":{"item":"a:b"},"addition":{"item":"a:c"},"result":{"id":"a:d"}}"#,
        )
        .unwrap();
        let recipe: Value = from_slice(&recipe).unwrap();
        assert!(recipe.get("template").is_none());
        assert_eq!(recipe["base"], "a:b");
        assert_eq!(recipe["addition"], "a:c");
    }
}
