//! The original jar's recipes, converted in memory from the player's own copy of it.
//!
//! The jar's licence forbids shipping converted copies, and the game refuses its recipes as they
//! are: they name an ingredient `{"item": id}` or `{"tag": tag}`, which 26.3 writes `"id"` and
//! `"#tag"`, and their results are nested `{"item": {"id": ...}}`, which Create's recipe loader
//! does not read. `data/create_ratatouille/recipe_filter/jar.json` removes them from every
//! load. Before a world's tables are built the reload listener here reads them, unfiltered, and
//! `data_pack_files` then adds the converted ones as
//! `create_ratatouille:jar/<source namespace>/<path>`. Recipes of the port's own namespace are
//! filed under the port's package namespace instead: the filter removes every `ratatouille`
//! recipe from the merged set, converted copies included, so a copy left in that namespace
//! would never load.
//!
//! Most of the addon's recipes live under `data/ratatouille/`, but a few of its own recipe types
//! are filed under `data/create/` (`create:freezing/*`, `create:demolding/*`); those exact
//! files are filtered and converted too, listed in [`ELSEWHERE`].

use mod_api::serde_json::{Map, Value, from_slice};
use mod_api::{
    AddServerReloadListenersEvent, DataPackFilesEvent, FileToIdConverter, Identifier,
    ReloadResourceError, ServerReloadContext, ServerReloadListener,
};
use std::sync::{Arc, Mutex, PoisonError};

/// What the listener converted last, waiting for the tables' build that follows it.
static CONVERTED: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(Vec::new());

/// Recipes of the jar filed under another mod's namespace, as `(namespace, path)`, which the
/// recipe filter removes by id and this listener converts. A recipe's type, not its folder,
/// says whose it is.
pub const ELSEWHERE: &[(&str, &str)] = &[
    ("create", "freezing/chocolate_mold_filled"),
    ("create", "freezing/melon_popsicle_mold_filled"),
    ("create", "freezing/packed_ice"),
    ("create", "demolding/cake_mold_baked"),
    ("create", "demolding/chocolate_mold_solid"),
    ("create", "demolding/melon_popsicle_mold_solid"),
];

/// The filter entries that keep [`ELSEWHERE`]'s originals from loading beside the converted
/// copies, as `recipe_filter` ids.
pub fn elsewhere_ids() -> impl Iterator<Item = String> {
    ELSEWHERE
        .iter()
        .map(|(namespace, path)| format!("{namespace}:{path}"))
}

struct JarRecipes {
    /// The upstream jar's content namespace, whose recipes convert.
    source: &'static str,
    /// The namespace the converted recipes are filed under: the port's own.
    output: &'static str,
}

impl ServerReloadListener for JarRecipes {
    /// The tables are built between the prepares and the applies, so the result is left here.
    fn prepare(
        &self,
        context: &ServerReloadContext,
    ) -> Result<Box<dyn FnOnce() + Send + 'static>, ReloadResourceError> {
        let converted: Vec<_> = context
            .list()
            .filter(|id| self.converts(id))
            .filter_map(|id| {
                let recipe = convert(context.read(id)?)?;
                Some(files(id, self.converted(id), recipe))
            })
            .flatten()
            .collect();
        log::info!(
            "{}: {} of the jar's recipes converted",
            self.source,
            converted.len()
        );
        *CONVERTED.lock().unwrap_or_else(PoisonError::into_inner) = converted;
        Ok(Box::new(|| {}))
    }
}

impl JarRecipes {
    /// The jar's whole namespace, and the exact files of [`ELSEWHERE`] in another's.
    fn converts(&self, id: &Identifier) -> bool {
        id.namespace() == self.source
            || ELSEWHERE
                .iter()
                .any(|(namespace, path)| id.namespace() == *namespace && id.path() == *path)
    }

    /// The contributed path of a converted recipe. It keeps the source namespace in its path:
    /// two namespaces' recipes of one path must not meet.
    fn converted(&self, id: &Identifier) -> String {
        format!(
            "recipe/{}:jar/{}/{}",
            self.output,
            id.namespace(),
            id.path()
        )
    }
}

/// Adds the listener for the jar of mod `source`, filing the converted recipes under
/// `output` (the port's own namespace, which its recipe filter does not name).
pub fn listen(
    source: &'static str,
    output: &'static str,
    event: &mut AddServerReloadListenersEvent<'_>,
) {
    let (Ok(name), Ok(recipes)) = (
        Identifier::parse(&format!("{source}:jar_recipes")),
        FileToIdConverter::json("recipe"),
    ) else {
        return;
    };
    if let Err(e) =
        event
            .listeners
            .add_listener(name, recipes, Arc::new(JarRecipes { source, output }))
    {
        log::error!("{source}: the jar's recipes won't load: {e:?}");
    }
}

/// Adds the converted recipes to the load.
pub fn contribute(event: &mut DataPackFilesEvent<'_>) {
    let converted = CONVERTED.lock().unwrap_or_else(PoisonError::into_inner);
    event.files.extend(converted.iter().cloned());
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

    #[test]
    fn elsewhere_paths_are_namespaced_ids() {
        assert_eq!(
            elsewhere_ids().collect::<Vec<_>>(),
            vec![
                "create:freezing/chocolate_mold_filled",
                "create:freezing/melon_popsicle_mold_filled",
                "create:freezing/packed_ice",
                "create:demolding/cake_mold_baked",
                "create:demolding/chocolate_mold_solid",
                "create:demolding/melon_popsicle_mold_solid",
            ]
        );
    }

    /// The filter file removes exactly the originals of [`ELSEWHERE`], so none loads twice.
    #[test]
    fn the_filter_file_names_every_elsewhere_recipe() {
        let filter: Value = from_slice(include_bytes!(
            "../data/create_ratatouille/recipe_filter/jar.json"
        ))
        .unwrap();
        let ids: Vec<&str> = filter["filters"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|f| f.get("id").and_then(Value::as_str))
            .filter(|id| id.starts_with("create:"))
            .collect();
        assert_eq!(ids, elsewhere_ids().collect::<Vec<_>>());
    }

    #[test]
    fn the_listener_reads_its_namespace_and_elsewhere_only() {
        let listener = JarRecipes {
            source: "ratatouille",
            output: "create_ratatouille",
        };
        assert!(listener.converts(&Identifier::parse("ratatouille:threshing/rice").unwrap()));
        assert!(listener.converts(&Identifier::parse("create:freezing/packed_ice").unwrap()));
        assert!(!listener.converts(&Identifier::parse("create:mixing/brass_ingot").unwrap()));
        assert!(!listener.converts(&Identifier::parse("minecraft:smelting/iron").unwrap()));
    }

    /// The engine applies recipe filters to every recipe of the merged set, the files mods
    /// add through `data_pack_files` included. The port's filter removes its upstream
    /// namespace, so a converted copy filed there would be removed as well.
    #[test]
    fn converted_ids_survive_the_shipped_filter() {
        fn glob(pattern: &str, s: &str) -> bool {
            let mut parts = pattern.split('*');
            let Some(mut rest) = s.strip_prefix(parts.next().unwrap_or("")) else {
                return false;
            };
            let parts: Vec<&str> = parts.collect();
            let Some((last, middle)) = parts.split_last() else {
                return rest.is_empty();
            };
            for part in middle {
                match rest.find(part) {
                    Some(at) => rest = &rest[at + part.len()..],
                    None => return false,
                }
            }
            rest.len() >= last.len() && rest.ends_with(last)
        }
        fn removed(filter: &Value, id: &str) -> bool {
            filter["filters"].as_array().unwrap().iter().any(|f| {
                let namespace = f.get("namespace").and_then(Value::as_str);
                let pattern = f.get("id").and_then(Value::as_str);
                namespace.is_none_or(|ns| id.split_once(':').is_some_and(|(n, _)| n == ns))
                    && pattern.is_none_or(|p| glob(p, id))
            })
        }

        let filter: Value = from_slice(include_bytes!(
            "../data/create_ratatouille/recipe_filter/jar.json"
        ))
        .unwrap();
        let listener = JarRecipes {
            source: "ratatouille",
            output: "create_ratatouille",
        };
        for original in [
            "ratatouille:threshing/rice",
            "ratatouille:crafting/oven",
            "create:freezing/packed_ice",
            "create:demolding/cake_mold_baked",
        ] {
            let id = listener.converted(&Identifier::parse(original).unwrap());
            let id = id.strip_prefix("recipe/").unwrap();
            assert!(
                !removed(&filter, id),
                "{original} converts to filtered {id}"
            );
        }
        // The source namespace stays in the path, so two namespaces' recipes of one path
        // never meet.
        assert_ne!(
            listener.converted(&Identifier::parse("ratatouille:freezing/packed_ice").unwrap()),
            listener.converted(&Identifier::parse("create:freezing/packed_ice").unwrap())
        );
    }
}

#[cfg(test)]
mod smelting_tests {
    use super::*;

    #[test]
    fn a_smelting_recipe_also_replaces_its_original() {
        let id = Identifier::parse("ratatouille:smelting/x").unwrap();
        let of = |json: &str| {
            let recipe = convert(json.as_bytes()).unwrap();
            files(&id, "recipe/own:jar/x".into(), recipe)
        };
        let smelted = of(
            r#"{"type":"minecraft:smelting","ingredient":{"tag":"c:ores"},"result":{"id":"a:b"}}"#,
        );
        assert_eq!(smelted.len(), 2);
        assert_eq!(smelted[0].0, "recipe/ratatouille:smelting/x");
        let recipe: Value = from_slice(&smelted[0].1).unwrap();
        assert_eq!(recipe["ingredient"], "#c:ores");
        assert_eq!(smelted[1].0, "recipe/own:jar/x");
        let blasted = of(
            r#"{"type":"minecraft:blasting","ingredient":{"item":"a:c"},"result":{"id":"a:b"}}"#,
        );
        assert_eq!(blasted.len(), 1);
    }
}
