//! The original jar's recipes, converted in memory from the player's own copy of it.
//!
//! The jar's licence statements disagree (the manifest says All Rights Reserved, the source
//! repository MIT), so by this repository's rule it is treated as All Rights Reserved and no
//! converted copy is shipped. The game also refuses its recipes as they are: they name an
//! ingredient `{"item": id}` or `{"tag": tag}`, which 26.3 writes `"id"` and `"#tag"`.
//! `data/create_pattern_schematics/recipe_filter/jar.json` removes them from every load.
//! Before a world's tables are built the reload listener here reads them, unfiltered, and
//! `data_pack_files` then adds the converted ones as `<mod>:jar/<path>`, which the filter
//! doesn't name.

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
                Some((format!("recipe/{}:jar/{}", self.0, id.path()), recipe))
            })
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

/// A recipe in 26.3's form; `None` when it isn't JSON.
fn convert(recipe: &[u8]) -> Option<Vec<u8>> {
    let mut recipe: Value = from_slice(recipe).ok()?;
    ingredients(&mut recipe);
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

    fn converted(old: Value) -> Value {
        from_slice(&convert(old.to_string().as_bytes()).unwrap()).unwrap()
    }

    #[test]
    fn ingredients_are_converted_and_results_kept() {
        let old = json!({
            "type": "minecraft:crafting_shaped",
            "key": {"A": {"item": "a:b"}, "B": [{"item": "a:c"}, {"tag": "c:d"}]},
            "ingredient": {"tag": "c:ingots/zinc"},
            "result": {"id": "a:e", "count": 2},
            "neoforge:conditions": [{"type": "a:feature", "feature": "a:e"}],
        });
        let new = converted(old.clone());
        assert_eq!(new["key"], json!({"A": "a:b", "B": ["a:c", "#c:d"]}));
        assert_eq!(new["ingredient"], "#c:ingots/zinc");
        assert_eq!(new["result"], old["result"]);
        assert_eq!(new["neoforge:conditions"], old["neoforge:conditions"]);
        assert_eq!(convert(b"not json"), None);
    }

    #[test]
    fn nested_results_are_flattened_with_their_chance() {
        let old = json!({
            "type": "create:mixing",
            "ingredients": [{"item": "minecraft:clay_ball"}],
            "results": [{"item": {"id": "create:asurine"}}, {"item": {"id": "create:zinc_nugget"}, "chance": 0.3}],
        });
        let new = converted(old);
        assert_eq!(new["ingredients"], json!(["minecraft:clay_ball"]));
        assert_eq!(
            new["results"],
            json!([{"id": "create:asurine"}, {"id": "create:zinc_nugget", "chance": 0.3}])
        );
    }
}
