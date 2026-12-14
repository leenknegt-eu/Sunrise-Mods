//! The mod's config files: upstream's common (server) and client NeoForge specs, with their
//! keys, defaults and ranges.
//!
//! The engine hands each registered config's text back when it loads or reloads; the values
//! are parsed here and kept for the parts to read by key. Until a file loads, the defaults
//! below answer.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

/// The common config's default text: upstream's keys, defaults and file layout.
pub const COMMON_DEFAULT: &str = "\
[harvester]
\t# Whether contraption harvesters use a knife instead of an axe
\tuses_knife = true
[slicer]
\t# Whether cutting a recipe wears the tool
\tconsume_tool_durability = true
\t# Whether the Slicer works with either rotation direction
\tignore_rotation = false
\t# Whether converted recipes are listed in recipe viewers
\tjei_show_converted_recipes = false
[basin_cooking]
\t# Whether cooking pot recipes become Create mixing recipes
\tenabled = true
\t# Whether fluid containers in cooking recipes become their fluid
\treplace_fluid_containers = true
\t# The heat the generated mixing recipes need: none, heated or superheated
\theat_condition = \"heated\"
[sprinkler]
\t# Millibuckets the Sprinkler's tank holds
\tfluid_capacity = 300
\t# Millibuckets one sprinkle cycle drains
\tfluid_per_use = 100
\t# The Sprinkler's horizontal radius
\thorizontal_range = 5
";

/// The client config's default text.
pub const CLIENT_DEFAULT: &str = "\
[effects]
\t# Seasonal effects, such as Halloween's blood particles
\tseasonal = true
";

/// The tank capacity the Sprinkler is declared with. The capacity is part of the block's
/// fluid declaration, made once at registration, so a config change after startup does not
/// resize existing tanks; the default is what upstream's file starts with.
pub const SPRINKLER_CAPACITY: i32 = 300;

static COMMON: Mutex<Option<BTreeMap<String, String>>> = Mutex::new(None);
static CLIENT: Mutex<Option<BTreeMap<String, String>>> = Mutex::new(None);

/// Registers upstream's two config files, reading each on load and reload.
pub fn register(r: &mut dyn mod_api::Registrar) {
    use mod_api::{ConfigEvent, ConfigKind, ConfigSpec};
    use std::sync::Arc;
    let listener = |client: bool| {
        Arc::new(
            move |event: ConfigEvent<'_>, snapshot: &mod_api::ConfigSnapshot| {
                if matches!(event, ConfigEvent::Loading(_) | ConfigEvent::Reloading(_)) {
                    if client {
                        set_client(&snapshot.text);
                    } else {
                        set_common(&snapshot.text);
                    }
                }
                Ok(())
            },
        )
    };
    for (kind, default, client) in [
        (ConfigKind::Common, COMMON_DEFAULT, false),
        (ConfigKind::Client, CLIENT_DEFAULT, true),
    ] {
        if let Err(e) = r.register_config(ConfigSpec::new(kind, default), Some(listener(client))) {
            log::error!("sliceanddice: a config was refused: {e:?}");
        }
    }
}

/// Parses a config file's text into `section.key` values, as NeoForge's TOML spec reads it:
/// `[section]` headers, `key = value` lines, comments and blank lines skipped.
pub fn parse(text: &str) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    let mut section = String::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(header) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = header.trim().to_owned();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        // A trailing comment after a value is not part of it.
        let value = value
            .split('#')
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches('"');
        let full = if section.is_empty() {
            key.to_owned()
        } else {
            format!("{section}.{key}")
        };
        values.insert(full, value.to_owned());
    }
    values
}

/// Installs the common config's text.
pub fn set_common(text: &str) {
    *COMMON.lock().unwrap_or_else(PoisonError::into_inner) = Some(parse(text));
}

/// Installs the client config's text.
pub fn set_client(text: &str) {
    *CLIENT.lock().unwrap_or_else(PoisonError::into_inner) = Some(parse(text));
}

fn lookup(table: &Mutex<Option<BTreeMap<String, String>>>, default: &str, key: &str) -> String {
    let guard = table.lock().unwrap_or_else(PoisonError::into_inner);
    match guard.as_ref().and_then(|values| values.get(key)) {
        Some(value) => value.clone(),
        None => parse(default).get(key).cloned().unwrap_or_default(),
    }
}

fn common_bool(key: &str) -> bool {
    lookup(&COMMON, COMMON_DEFAULT, key) == "true"
}

fn common_int(key: &str, min: i32, max: i32) -> i32 {
    lookup(&COMMON, COMMON_DEFAULT, key)
        .parse()
        .unwrap_or(min)
        .clamp(min, max)
}

fn client_bool(key: &str) -> bool {
    lookup(&CLIENT, CLIENT_DEFAULT, key) == "true"
}

/// `harvester.uses_knife`: contraption harvesters use a knife. Read, but the feature
/// waits on contraption movement behaviours (`create::api` PR9a).
#[allow(dead_code)]
pub fn harvester_uses_knife() -> bool {
    common_bool("harvester.uses_knife")
}

/// `slicer.consume_tool_durability`: a cut wears the tool. Its reader is the belt
/// processing, which only builds with Create.
#[allow(dead_code)]
pub fn consume_tool_durability() -> bool {
    common_bool("slicer.consume_tool_durability")
}

/// `slicer.ignore_rotation`: the Slicer works in either direction.
pub fn ignore_rotation() -> bool {
    common_bool("slicer.ignore_rotation")
}

/// `slicer.jei_show_converted_recipes`: the recipe viewer lists converted recipes. Read,
/// but the JEI category waits on Slicer processing.
#[allow(dead_code)]
pub fn jei_show_converted_recipes() -> bool {
    common_bool("slicer.jei_show_converted_recipes")
}

/// `basin_cooking.enabled`: cooking pot recipes become mixing recipes.
pub fn basin_cooking() -> bool {
    common_bool("basin_cooking.enabled")
}

/// `basin_cooking.replace_fluid_containers`: a fluid container in a cooking recipe becomes
/// its fluid.
pub fn replace_fluid_containers() -> bool {
    common_bool("basin_cooking.replace_fluid_containers")
}

/// `basin_cooking.heat_condition`: the mixing recipes' heat, `none`, `heated` or
/// `superheated`.
pub fn cooking_heat_condition() -> String {
    let value = lookup(&COMMON, COMMON_DEFAULT, "basin_cooking.heat_condition");
    match value.as_str() {
        "none" | "heated" | "superheated" => value,
        _ => "heated".to_owned(),
    }
}

/// `sprinkler.fluid_per_use`: millibuckets one sprinkle cycle drains (0 to 2048).
pub fn sprinkler_fluid_per_use() -> i32 {
    common_int("sprinkler.fluid_per_use", 0, 2048)
}

/// `sprinkler.horizontal_range`: the Sprinkler's radius, before an entry's bonus (1 to 32).
pub fn sprinkler_range() -> i32 {
    common_int("sprinkler.horizontal_range", 1, 32)
}

/// `effects.seasonal`: seasonal effects (Halloween's blood particles) are on.
pub fn seasonal_effects() -> bool {
    client_bool("effects.seasonal")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_parse_to_upstreams_values() {
        let common = parse(COMMON_DEFAULT);
        assert_eq!(common["harvester.uses_knife"], "true");
        assert_eq!(common["slicer.ignore_rotation"], "false");
        assert_eq!(common["slicer.consume_tool_durability"], "true");
        assert_eq!(common["basin_cooking.heat_condition"], "heated");
        assert_eq!(common["sprinkler.fluid_capacity"], "300");
        assert_eq!(common["sprinkler.fluid_per_use"], "100");
        assert_eq!(common["sprinkler.horizontal_range"], "5");
        let client = parse(CLIENT_DEFAULT);
        assert_eq!(client["effects.seasonal"], "true");
    }

    #[test]
    fn a_files_values_replace_the_defaults() {
        let values = parse(
            "# a comment\n[sprinkler]\nfluid_per_use = 50\n\n[slicer]\nignore_rotation = true\n",
        );
        assert_eq!(values["sprinkler.fluid_per_use"], "50");
        assert_eq!(values["slicer.ignore_rotation"], "true");
        // Keys the file leaves out keep their defaults.
        assert_eq!(parse(COMMON_DEFAULT)["sprinkler.horizontal_range"], "5");
        assert_eq!(parse("").len(), 0);
        assert_eq!(parse("junk line\nkey = value")["key"], "value");
        // A trailing comment is not part of the value.
        assert_eq!(parse("key = value # trailing")["key"], "value");
    }

    /// The globals are process-wide; one test touches them.
    #[test]
    fn loaded_values_are_read_and_out_of_range_numbers_clamp() {
        set_common("[sprinkler]\nfluid_per_use = 99999\nhorizontal_range = 0\n");
        assert_eq!(sprinkler_fluid_per_use(), 2048);
        assert_eq!(sprinkler_range(), 1);
        set_common("[basin_cooking]\nheat_condition = \"silly\"\n");
        assert_eq!(cooking_heat_condition(), "heated");
        set_common(COMMON_DEFAULT);
        assert_eq!(sprinkler_fluid_per_use(), 100);
        assert_eq!(sprinkler_range(), 5);
        assert!(basin_cooking());
        assert!(!ignore_rotation());
        set_client("[effects]\nseasonal = false\n");
        assert!(!seasonal_effects());
        set_client(CLIENT_DEFAULT);
        assert!(seasonal_effects());
    }
}
