//! The tag entries Create: Central Kitchen adds to Create's and Farmer's Delight's
//! tags, as data-pack files.
//!
//! Sources:
//! - `integration/farmersdelight/data/FDTagsProvider.java` (upstream):
//!   `create:passive_boiler_heaters` += `#farmersdelight:heat_sources`;
//!   `farmersdelight:heat_conductors` += Create's chute, smart chute, packager and
//!   repackager; `farmersdelight:tray_heat_sources` += Create's blaze burners.
//! - `data/create/tags/item/handheld_in_deployer_use.json` and
//!   `data/create/tags/item/upright_on_belt.json` in the upstream jar.
//!
//! Upstream generates and ships these files in the two other mods' namespaces. A
//! Sunrise add-on cannot ship files in another mod's namespace (Farmer's Delight port
//! README, "For add-on authors"), so the same files are pushed to the server's data
//! load through the `data_pack_files` hook. Tag files of one id merge across packs,
//! so the entries join the base mods' own.

use mod_api::serde_json::{Value, json};

/// One data-pack file the mod contributes: the overlay key the hook takes
/// (`<kind>/<namespace>:<path>`, no `.json`) and its JSON.
#[derive(Debug, Clone, PartialEq)]
pub struct TagFile {
    pub path: &'static str,
    pub json: Value,
}

/// Every tag file, in a fixed order.
pub fn tag_files() -> Vec<TagFile> {
    vec![
        TagFile {
            path: "tags/create:block/passive_boiler_heaters",
            json: json!({
                "values": [
                    {"id": "#farmersdelight:heat_sources", "required": false}
                ]
            }),
        },
        TagFile {
            path: "tags/create:item/handheld_in_deployer_use",
            json: json!({
                "remove": ["#c:tools/bow", "#c:tools/crossbow", "#c:tools/shield"],
                "values": ["#c:tools"]
            }),
        },
        TagFile {
            path: "tags/create:item/upright_on_belt",
            json: json!({
                "values": [
                    "#c:foods/edible_when_placed",
                    "minecraft:pumpkin_pie",
                    {"id": "brewinandchewin:tankard", "required": false},
                    {"id": "#brewinandchewin:cheese_wheels/unripe", "required": false},
                    {"id": "trailsandtails_delight:pottery_bowl", "required": false},
                    {"id": "trailsandtails_delight:sniffer_eggshell", "required": false}
                ]
            }),
        },
        TagFile {
            path: "tags/farmersdelight:block/heat_conductors",
            json: json!({
                "values": [
                    "create:chute",
                    "create:smart_chute",
                    "create:packager",
                    "create:repackager"
                ]
            }),
        },
        TagFile {
            path: "tags/farmersdelight:block/tray_heat_sources",
            json: json!({
                "values": ["create:blaze_burner", "create:lit_blaze_burner"]
            }),
        },
    ]
}

/// The files encoded for `DataPackFilesEvent::files`.
pub fn pack_files() -> Vec<(String, Vec<u8>)> {
    tag_files()
        .into_iter()
        .map(|file| (file.path.to_owned(), file.json.to_string().into_bytes()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn file(path: &str) -> Value {
        tag_files()
            .into_iter()
            .find(|file| file.path == path)
            .unwrap_or_else(|| panic!("no {path}"))
            .json
    }

    fn strings(value: &Value) -> Vec<String> {
        match value {
            Value::String(s) => vec![s.clone()],
            Value::Object(o) => o
                .get("id")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .into_iter()
                .collect(),
            Value::Array(a) => a.iter().flat_map(strings).collect(),
            _ => vec![],
        }
    }

    /// Each key is `<kind>/<namespace>:<path>`, a tag under `tags/`.
    #[test]
    fn paths_are_tag_overlay_keys() {
        let files = tag_files();
        assert_eq!(files.len(), 5);
        let mut seen = BTreeSet::new();
        for file in &files {
            let (kind, id) = file.path.split_once('/').expect("kind/id");
            assert_eq!(kind, "tags", "{}", file.path);
            let (namespace, path) = id.split_once(':').expect("namespace:path");
            assert!(!namespace.is_empty() && !path.is_empty(), "{}", file.path);
            assert!(
                namespace
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_'),
                "{}",
                file.path
            );
            assert!(path.contains('/'), "a registry and a name: {}", file.path);
            assert!(seen.insert(file.path), "duplicate {}", file.path);
            assert!(file.json.is_object(), "{}", file.path);
        }
    }

    /// `FDTagsProvider`: `create:passive_boiler_heaters` += `#farmersdelight:heat_sources`,
    /// optional because an add-on may lack Farmer's Delight.
    #[test]
    fn boiler_heaters_take_farmers_delight_heat_sources() {
        let values = &file("tags/create:block/passive_boiler_heaters")["values"];
        assert_eq!(
            values,
            &json!([{"id": "#farmersdelight:heat_sources", "required": false}])
        );
    }

    /// `FDTagsProvider`: the Create logistics blocks conduct heat to a pot below them.
    #[test]
    fn heat_conductors_take_create_logistics_blocks() {
        let values = strings(&file("tags/farmersdelight:block/heat_conductors")["values"]);
        assert_eq!(
            values,
            [
                "create:chute",
                "create:smart_chute",
                "create:packager",
                "create:repackager"
            ]
        );
    }

    /// `FDTagsProvider`: both blaze burner blocks count as a tray heat source.
    #[test]
    fn tray_heat_sources_take_blaze_burners() {
        let values = strings(&file("tags/farmersdelight:block/tray_heat_sources")["values"]);
        assert_eq!(values, ["create:blaze_burner", "create:lit_blaze_burner"]);
    }

    /// The carried upstream file: all tools are held in use, except ranged weapons and
    /// shields, which keep their own pose.
    #[test]
    fn handheld_in_deployer_use_is_tools_without_ranged_weapons() {
        let tag = file("tags/create:item/handheld_in_deployer_use");
        assert_eq!(strings(&tag["values"]), ["#c:tools"]);
        assert_eq!(
            strings(&tag["remove"]),
            ["#c:tools/bow", "#c:tools/crossbow", "#c:tools/shield"]
        );
    }

    /// The carried upstream file: placed foods and drinks stand upright on a belt;
    /// the other mods' entries are optional.
    #[test]
    fn upright_on_belt_lists_placed_foods_and_optional_drinks() {
        let values = &file("tags/create:item/upright_on_belt")["values"];
        assert_eq!(
            values,
            &json!([
                "#c:foods/edible_when_placed",
                "minecraft:pumpkin_pie",
                {"id": "brewinandchewin:tankard", "required": false},
                {"id": "#brewinandchewin:cheese_wheels/unripe", "required": false},
                {"id": "trailsandtails_delight:pottery_bowl", "required": false},
                {"id": "trailsandtails_delight:sniffer_eggshell", "required": false}
            ])
        );
    }

    /// The hook takes encoded JSON; every file decodes back to its value.
    #[test]
    fn pack_files_encode_the_tag_files() {
        let encoded = pack_files();
        assert_eq!(encoded.len(), tag_files().len());
        for ((path, bytes), file) in encoded.into_iter().zip(tag_files()) {
            assert_eq!(path, file.path);
            let decoded: Value = mod_api::serde_json::from_slice(&bytes).expect("JSON");
            assert_eq!(decoded, file.json, "{path}");
        }
    }
}
