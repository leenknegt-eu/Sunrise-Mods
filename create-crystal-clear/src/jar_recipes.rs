//! The original jar's recipes, converted in memory from the player's own copy of it.
//!
//! The jar is All Rights Reserved, so no upstream data is shipped: the jar's recipes are read
//! from the player's own copy and converted at runtime.
//!
//! The upstream is a 1.20.1 Fabric build, so its recipes sit under the legacy `recipes/`
//! directory, which 26.3 never loads (`recipe/` is the modern one). Registering the listener on
//! `recipes` still lists them, and `data_pack_files` adds the converted files as
//! `recipe/crystal_clear:jar/<path>`. No `recipe_filter` is needed for them: nothing the jar
//! ships under `recipe/` can load in the first place. The filter in
//! `data/crystal_clear/recipe_filter/jar.json` names the same recipe ids in their modern paths,
//! so a future jar that ships them there is removed rather than loaded unconverted.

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

/// Adds the listener for the jar of mod `id`, over the legacy `recipes/` directory.
pub fn listen(id: &'static str, event: &mut AddServerReloadListenersEvent<'_>) {
    let (Ok(name), Ok(recipes)) = (
        Identifier::parse(&format!("{id}:jar_recipes")),
        FileToIdConverter::json("recipes"),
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
    items(&mut recipe);
    Some(recipe.to_string().into_bytes())
}

/// `{"item": id}` and `{"tag": id}` as `"id"` and `"#id"`, everywhere but in results.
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

/// A result's item stack: 1.20.1 writes `{"item": id, "count": n}`, 26.3 reads `{"id": id,
/// "count": n}`; 1.21.1's nested `{"item": {"id": ...}}` is flattened too.
fn items(v: &mut Value) {
    match v {
        Value::Object(o) => {
            match o.get("item").cloned() {
                Some(Value::String(id)) => {
                    o.remove("item");
                    o.insert("id".into(), Value::String(id));
                }
                Some(Value::Object(item)) if item.contains_key("id") => {
                    let mut flat: Map<String, Value> = item;
                    for (key, value) in std::mem::take(o) {
                        if key != "item" {
                            flat.insert(key, value);
                        }
                    }
                    *o = flat;
                }
                _ => {}
            }
            for (key, v) in o.iter_mut() {
                if key != "id" {
                    items(v);
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(items),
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
    fn the_jars_shapeless_recipes_take_26_3_ingredients_and_results() {
        // data/crystal_clear/recipes/crafting/glass_casing/andesite_glass_casing.json
        let old = json!({
            "type": "minecraft:crafting_shapeless",
            "category": "misc",
            "ingredients": [
                {"item": "create:andesite_casing"},
                {"item": "create:framed_glass"}
            ],
            "result": {"item": "crystal_clear:andesite_glass_casing"}
        });
        let new = converted(old);
        assert_eq!(
            new["ingredients"],
            json!(["create:andesite_casing", "create:framed_glass"])
        );
        assert_eq!(
            new["result"],
            json!({"id": "crystal_clear:andesite_glass_casing"})
        );
        assert_eq!(new["category"], "misc");
    }

    #[test]
    fn a_tag_ingredient_becomes_a_hash_string() {
        let old = json!({
            "type": "minecraft:crafting_shapeless",
            "ingredients": [{"tag": "c:glass_blocks"}],
            "result": {"item": "crystal_clear:brass_glass_casing", "count": 2}
        });
        let new = converted(old);
        assert_eq!(new["ingredients"], json!(["#c:glass_blocks"]));
        assert_eq!(
            new["result"],
            json!({"id": "crystal_clear:brass_glass_casing", "count": 2})
        );
    }

    #[test]
    fn a_shaped_recipe_keeps_its_pattern() {
        let old = json!({
            "type": "minecraft:crafting_shaped",
            "pattern": ["A", "P", "A"],
            "key": {"A": {"item": "create:andesite_alloy"}, "P": {"tag": "minecraft:planks"}},
            "result": {"item": "create:piston_extension_pole", "count": 8}
        });
        let new = converted(old.clone());
        assert_eq!(new["pattern"], old["pattern"]);
        assert_eq!(
            new["key"],
            json!({"A": "create:andesite_alloy", "P": "#minecraft:planks"})
        );
        assert_eq!(
            new["result"],
            json!({"id": "create:piston_extension_pole", "count": 8})
        );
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
