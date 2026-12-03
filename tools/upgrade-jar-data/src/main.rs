//! Writes 26.3 overrides for a 1.21.1 jar's recipes, loot tables and advancements.
//!
//!     cargo run -- <jar> <mod folder> [mod ids that count as installed...]
//!
//! Sunrise reads a `[[jar]]`'s data as it is and refuses a recipe in the old ingredient form, so
//! a port ships the same ids in the new form. Only data is written: no textures, models, sounds
//! or lang. Vanilla-type rules are `sunrise_port_pack::carry`'s; the recipe types of Create and
//! its addons keep their layout and only have their ingredients rewritten, as `create-sunrise` does.

use serde_json::Value;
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
            _ => true,
        }
    }
    v["neoforge:conditions"]
        .as_array()
        .is_none_or(|l| l.iter().all(|c| holds(c, installed)))
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [jar, out, installed @ ..] = args.as_slice() else {
        return Err("usage: upgrade-jar-data <jar> <mod folder> [installed mod ids...]".into());
    };
    let installed: BTreeSet<String> = installed.iter().cloned().collect();
    let listing = Command::new("unzip").args(["-Z1", jar]).output()?;
    let (mut written, mut skipped) = (0, 0);
    for name in String::from_utf8(listing.stdout)?.lines() {
        let mut parts = name.splitn(4, '/');
        let (Some("data"), Some(_), Some(kind), Some(rest)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if !rest.ends_with(".json") || !matches!(kind, "recipe" | "loot_table" | "advancement") {
            continue;
        }
        let bytes = Command::new("unzip")
            .args(["-p", jar, name])
            .output()?
            .stdout;
        let mut v: Value = match serde_json::from_slice(&bytes) {
            Ok(v) => v,
            Err(e) => {
                eprintln!("unreadable: {name}: {e}");
                continue;
            }
        };
        if !applies(&v, &installed) {
            skipped += 1;
            continue;
        }
        match kind {
            "recipe" => ingredients(&mut v),
            "loot_table" => carry::upgrade_loot(&mut v),
            _ => {
                if !carry::upgrade_advancement(&mut v) {
                    continue;
                }
            }
        }
        carry::renamed_ids(&mut v);
        remaining(&mut v);
        let path = Path::new(out).join(name);
        fs::create_dir_all(path.parent().ok_or("no parent")?)?;
        fs::write(path, serde_json::to_string_pretty(&v)? + "\n")?;
        written += 1;
    }
    println!("{written} files written, {skipped} skipped (their mod is not installed)");
    Ok(())
}
