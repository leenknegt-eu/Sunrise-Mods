//! Writes 26.3 overrides for an older jar's recipes, loot tables and advancements.
//!
//!     cargo run -- [--runtime] <jar> <mod folder> [mod ids that count as installed...]
//!
//! Sunrise reads a `[[jar]]`'s data as it is and refuses a recipe in the old ingredient form, so
//! a port ships the same ids in the new form. Only data is written: no textures, models, sounds
//! or lang. Vanilla-type rules are `sunrise_port_pack::carry`'s; the recipe types of Create and
//! its addons keep their layout and only have their ingredients rewritten, as `create-sunrise` does.
//!
//! One file the game refuses keeps it from starting or a world from opening, so every recipe and
//! advancement of the jar that is not converted is overridden by a file whose condition never
//! holds: those for mods that aren't installed, those with a load condition not known here, and
//! every advancement, as `create-sunrise` does with recipe unlocks.
//!
//! A mod's `data/` may only hold its own namespaces. A jar's recipe in another one
//! (`data/create/recipe/...`) is removed by `data/<id>/recipe_filter/jar.json` and shipped as
//! `<id>:<namespace>/<path>`: the game's first recipe load, at startup, knows only the mods' own
//! files. Loot tables and advancements load with a world, so theirs go into
//! `src/overrides.json`, by the key the `data_pack_files` hook takes, and the mod adds them there.
//!
//! `--runtime` is for a jar whose licence forbids copies: its recipes are only filtered out, for
//! the mod to convert in memory, and its loot tables are left for the port to write.

use serde_json::{Map, Value, json};
use std::{collections::BTreeSet, error::Error, fs, path::Path, process::Command};
use sunrise_port_pack::carry;

/// `{"item": id}` and `{"tag": id}` as `"id"` and `"#id"`, everywhere but in results.
fn ingredients(v: &mut Value) {
    match v {
        Value::Object(o) if o.len() == 1 && (o.contains_key("item") || o.contains_key("tag")) => {
            if let Some(new) = carry::ingredient(v) {
                *v = new;
            }
        }
        Value::Object(o) => {
            for (k, v) in o.iter_mut() {
                if k != "result" && k != "results" {
                    ingredients(v);
                }
            }
        }
        Value::Array(a) => {
            a.iter_mut().for_each(ingredients);
        }
        _ => {}
    }
}

/// Vanilla tags renamed after 1.21.1.
const RENAMED_TAGS: [(&str, &str); 1] = [(
    "minecraft:convertable_to_mud",
    "minecraft:convertible_to_mud",
)];

/// What `carry` leaves in the older form: renamed tags, and the `block_state_property` condition,
/// which the pinned build's data writes as `match_block` with `blocks` and `state`.
fn remaining(v: &mut Value) {
    match v {
        Value::Object(o) => {
            if o.get("type").and_then(Value::as_str) == Some("minecraft:block_state_property") {
                o.insert("type".into(), "minecraft:match_block".into());
                for (old, new) in [("block", "blocks"), ("properties", "state")] {
                    if let Some(v) = o.shift_remove(old) {
                        o.insert(new.into(), v);
                    }
                }
            }
            o.values_mut().for_each(remaining);
        }
        Value::Array(a) => a.iter_mut().for_each(remaining),
        Value::String(s) => {
            for (old, new) in RENAMED_TAGS {
                if s.strip_prefix('#').unwrap_or(s) == old {
                    *s = s.replace(old, new);
                }
            }
        }
        _ => {}
    }
}

/// A file left out: its override in the mod's own data.
fn blocked() -> Value {
    json!({"neoforge:conditions": [{"type": "neoforge:never"}]})
}

/// Whether the port at `out` declares an item `id`: an item, a block with one or a fluid's bucket.
fn declares(out: &Path, id: &str) -> bool {
    let Some((ns, path)) = id.split_once(':') else {
        return false;
    };
    let read = |kind: &str, path: &str| -> Option<Value> {
        let file = out.join(format!("data/{ns}/sunrise/{kind}/{path}.json"));
        serde_json::from_slice(&fs::read(file).ok()?).ok()
    };
    read("item", path).is_some()
        || read("block", path).is_some_and(|b| b["item"] != false)
        || path
            .strip_suffix("_bucket")
            .is_some_and(|fluid| read("fluid", fluid).is_some())
}

/// The ids a recipe or loot table names where an item goes (a fluid sits beside an `amount`).
fn named<'a>(v: &'a Value, out: &mut Vec<&'a str>) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                let skipped = matches!(
                    k.as_str(),
                    "type"
                        | "neoforge:conditions"
                        | "pattern"
                        | "group"
                        | "category"
                        | "components"
                        | "tag"
                        | "fluid"
                        | "fluids"
                        | "random_sequence"
                        | "condition"
                        | "modifier"
                );
                if !(skipped || k == "id" && o.contains_key("amount")) {
                    named(v, out);
                }
            }
        }
        Value::Array(a) => a.iter().for_each(|v| named(v, out)),
        Value::String(s) if !s.starts_with('#') && s.contains(':') => out.push(s),
        _ => {}
    }
}

/// The game refuses a vanilla-type recipe or a loot table naming an item nobody registers: one
/// the port lacks is an error, and one of another port makes the file need that port.
fn check_items(
    v: &mut Value,
    kind: &str,
    own: &str,
    installed: &BTreeSet<String>,
    out: &Path,
) -> Result<(), String> {
    let vanilla = v["type"]
        .as_str()
        .is_some_and(|t| t.starts_with("minecraft:"));
    let mut ids = Vec::new();
    named(v, &mut ids);
    let mut needs = BTreeSet::new();
    for id in ids {
        let ns = id.split(':').next().unwrap_or("");
        if ns == own {
            if (vanilla || kind == "loot_table") && !declares(out, id) {
                return Err(format!("the port declares no item {id}"));
            }
        } else if ns != "create" && installed.contains(ns) {
            needs.insert(ns.to_owned());
        }
    }
    if !needs.is_empty() {
        let mut list = v["neoforge:conditions"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for modid in needs {
            let condition = json!({"type": "neoforge:mod_loaded", "modid": modid});
            if !list.contains(&condition) {
                list.push(condition);
            }
        }
        v["neoforge:conditions"] = list.into();
    }
    Ok(())
}

/// 1.20's results: an `item` key or a bare id, with the count beside it.
fn old_results(v: &mut Value) {
    if let Some(id) = v["result"].as_str().map(str::to_owned) {
        let count = v["count"].as_u64();
        if let Some(o) = v.as_object_mut() {
            o.shift_remove("count");
        }
        v["result"] = json!({"id": id, "count": count.unwrap_or(1)});
    }
    let one = |r: &mut Value| {
        if let Some(o) = r.as_object_mut()
            && let Some(item) = o.shift_remove("item")
        {
            o.insert("id".into(), item);
        }
    };
    if let Some(r) = v.get_mut("result") {
        one(r);
    }
    if let Some(list) = v.get_mut("results").and_then(Value::as_array_mut) {
        list.iter_mut().for_each(one);
    }
}

/// A load condition as the pinned build knows it: 26.3's names, and the ports' own conditions as
/// their default settings answer them. The error names a condition with no such form.
fn condition(c: &Value, out: &Path) -> Result<Value, String> {
    let loaded = |id: &str| json!({"type": "neoforge:mod_loaded", "modid": id});
    let kind = c["type"].as_str().unwrap_or("");
    let (always, never) = (
        json!({"type": "neoforge:always"}),
        json!({"type": "neoforge:never"}),
    );
    Ok(match kind {
        "neoforge:true" | "create_connected:feature_enabled" => always,
        "neoforge:false" => never,
        // The startup load has no item registry to ask: the port's own declarations answer.
        "neoforge:item_exists" => match c["item"].as_str() {
            Some(item) if declares(out, item) => always,
            _ => never,
        },
        "neoforge:not" => json!({"type": kind, "value": condition(&c["value"], out)?}),
        "neoforge:and" | "neoforge:or" => {
            let values = c["values"].as_array().ok_or("no values")?;
            let values: Vec<Value> = values
                .iter()
                .map(|c| condition(c, out))
                .collect::<Result<_, _>>()?;
            json!({"type": kind, "values": values})
        }
        "neoforge:mod_loaded" | "neoforge:tag_empty" | "neoforge:always" | "neoforge:never" => {
            c.clone()
        }
        // `CopycatsManager.isFeatureEnabled`, false without Copycats+.
        "create_connected:feature_enabled_in_copycats" => loaded("copycats"),
        // `CEIFeaturesConfig` and `CDPFeaturesConfig`: on by default but these two.
        "create_dragons_plus:config_feature" => match c["feature"].as_str() {
            Some(
                "create_enchantment_industry:processing/classic_blaze_enchanter"
                | "create_dragons_plus:item/blaze_upgrade_smithing_template",
            ) => never,
            Some(f) if f.starts_with("create_dragons_plus:") => always,
            _ => return Err(format!("{kind} {}", c["feature"])),
        },
        // The tags Create: Diesel Generators fills; nothing on Sunrise fills another.
        "createaddition:has_fluid_tag" => match c["fluidTag"].as_str() {
            Some("c:biodiesel" | "c:crude_oil" | "c:diesel" | "c:ethanol" | "c:gasoline") => {
                loaded("createdieselgenerators")
            }
            _ => never,
        },
        _ => return Err(kind.to_owned()),
    })
}

/// Whether every `mod_loaded` condition of the file names an installed mod.
fn applies(v: &Value, installed: &BTreeSet<String>) -> bool {
    fn holds(c: &Value, installed: &BTreeSet<String>) -> bool {
        match c["type"].as_str().unwrap_or("") {
            "neoforge:mod_loaded" => c["modid"].as_str().is_some_and(|m| installed.contains(m)),
            "neoforge:not" => !holds(&c["value"], installed),
            "neoforge:and" => c["values"]
                .as_array()
                .is_none_or(|l| l.iter().all(|c| holds(c, installed))),
            "neoforge:or" => c["values"]
                .as_array()
                .is_none_or(|l| l.iter().any(|c| holds(c, installed))),
            "neoforge:never" => false,
            _ => true,
        }
    }
    v["neoforge:conditions"]
        .as_array()
        .is_none_or(|l| l.iter().all(|c| holds(c, installed)))
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let runtime = args.first().is_some_and(|a| a == "--runtime");
    if runtime {
        args.remove(0);
    }
    let [jar, out, installed @ ..] = args.as_slice() else {
        return Err("usage: upgrade-jar-data [--runtime] <jar> <mod folder> [ids...]".into());
    };
    let installed: BTreeSet<String> = installed.iter().cloned().collect();
    let listing = Command::new("unzip").args(["-Z1", jar]).output()?;
    let (mut converted, mut left_out) = (0, 0);
    let manifest = fs::read_to_string(Path::new(out).join("sunrise-mod.toml"))?;
    let own = manifest
        .lines()
        .find_map(|l| l.strip_prefix("id = \"")?.strip_suffix('"'))
        .ok_or("sunrise-mod.toml has no id")?;
    let out = Path::new(out);
    let mut foreign = Map::new();
    let mut filters = Vec::new();
    let listing = String::from_utf8(listing.stdout)?;
    let names: BTreeSet<&str> = listing.lines().collect();
    for name in &names {
        let mut parts = name.splitn(4, '/');
        let (Some("data"), Some(namespace), Some(folder), Some(rest)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // 1.20's folders, which 26.3 doesn't read: a file also there under its new name wins.
        let (kind, old) = match folder {
            "recipe" | "loot_table" | "advancement" => (folder, false),
            "recipes" => ("recipe", true),
            "loot_tables" => ("loot_table", true),
            _ => continue,
        };
        let Some(path) = rest.strip_suffix(".json") else {
            continue;
        };
        let file = format!("data/{namespace}/{kind}/{rest}");
        if (old && names.contains(file.as_str())) || (runtime && kind == "loot_table") {
            continue;
        }
        if runtime && kind == "recipe" {
            filters.push(json!({"id": format!("{namespace}:{path}"), "remove": true}));
            continue;
        }
        let new = if kind == "advancement" {
            blocked()
        } else {
            let bytes = Command::new("unzip")
                .args(["-p", jar, name])
                .output()?
                .stdout;
            match convert(&bytes, kind, old, own, &installed, out) {
                Ok(Some(v)) => v,
                Ok(None) => blocked(),
                Err(e) => {
                    eprintln!("left out: {name}: {e}");
                    blocked()
                }
            }
        };
        if new == blocked() {
            left_out += 1;
        } else {
            converted += 1;
        }
        let file = match (namespace == own, kind) {
            (true, _) => file,
            (false, "recipe") => {
                if !old {
                    filters.push(json!({"id": format!("{namespace}:{path}"), "remove": true}));
                }
                if new == blocked() {
                    continue;
                }
                format!("data/{own}/recipe/{namespace}/{rest}")
            }
            (false, _) => {
                foreign.insert(format!("{kind}/{namespace}:{path}"), new);
                continue;
            }
        };
        write(&out.join(file), &new)?;
    }
    if !foreign.is_empty() {
        write(&out.join("src/overrides.json"), &foreign.clone().into())?;
    }
    if !filters.is_empty() {
        write(
            &out.join(format!("data/{own}/recipe_filter/jar.json")),
            &json!({"filters": filters}),
        )?;
    }
    println!(
        "{converted} files converted, {left_out} left out, {} in overrides.json, {} filtered",
        foreign.len(),
        filters.len()
    );
    Ok(())
}

fn write(path: &Path, v: &Value) -> Result<(), Box<dyn Error>> {
    fs::create_dir_all(path.parent().ok_or("no parent")?)?;
    fs::write(path, serde_json::to_string_pretty(v)? + "\n")?;
    Ok(())
}

/// A recipe or loot table in 26.3's form; `None` when its conditions don't hold.
fn convert(
    bytes: &[u8],
    kind: &str,
    old: bool,
    own: &str,
    installed: &BTreeSet<String>,
    out: &Path,
) -> Result<Option<Value>, Box<dyn Error>> {
    let mut v: Value = serde_json::from_slice(bytes)?;
    if let Some(list) = v["neoforge:conditions"].as_array() {
        let list: Vec<Value> = list
            .iter()
            .map(|c| condition(c, out))
            .collect::<Result<_, _>>()?;
        v["neoforge:conditions"] = list.into();
    }
    if !applies(&v, installed) {
        return Ok(None);
    }
    match kind {
        "recipe" => {
            ingredients(&mut v);
            if old {
                old_results(&mut v);
            }
        }
        _ => carry::upgrade_loot(&mut v),
    }
    carry::renamed_ids(&mut v);
    remaining(&mut v);
    // 26.3 names the pattern in the recipe; 1.21.1 found it by the template.
    if v["type"] == "minecraft:smithing_trim" && v.get("pattern").is_none() {
        return Err("a trim recipe without its pattern".into());
    }
    check_items(&mut v, kind, own, installed, out)?;
    Ok(Some(v))
}
