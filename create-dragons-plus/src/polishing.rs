//! The sandpaper polishing recipes the mod makes for whatever blocks the game has
//! (`CDPRuntimeRecipeProvider`): stone into its polished block, and copper out of its rust and
//! its wax. Create's sandpaper, deployers and the mod's bulk sanding all read them.

use mod_api::serde_json::json;
use std::collections::BTreeSet;

/// `(recipe id, taken, made)` for the blocks `ids`, each of which has an item of its name.
fn recipes(ids: &BTreeSet<String>) -> Vec<(String, String, String)> {
    let mut made = Vec::new();
    for id in ids {
        let Some((namespace, path)) = id.split_once(':') else {
            continue;
        };
        if path.contains("polished_") {
            let base = format!("{namespace}:{}", path.replace("polished_", ""));
            if ids.contains(&base) {
                made.push((base.clone(), base, id.clone()));
            }
        }
        if let Some(cleaner) = cleaned(path)
            .map(|path| format!("{namespace}:{path}"))
            .into_iter()
            // The one block whose clean form is named otherwise (`minecraft:copper_block`).
            .flat_map(|cleaner| [format!("{cleaner}_block"), cleaner])
            .find(|cleaner| ids.contains(cleaner))
        {
            made.push((id.clone(), id.clone(), cleaner));
        }
    }
    made
}

/// The block one step cleaner: without its wax, or one stage less oxidized.
fn cleaned(path: &str) -> Option<String> {
    if let Some(unwaxed) = path.strip_prefix("waxed_") {
        return Some(unwaxed.to_owned());
    }
    let (stage, copper) = path.split_once('_')?;
    if !copper.contains("copper") && !copper.contains("lightning_rod") {
        return None;
    }
    match stage {
        "exposed" => Some(copper.to_owned()),
        "weathered" => Some(format!("exposed_{copper}")),
        "oxidized" => Some(format!("weathered_{copper}")),
        _ => None,
    }
}

/// The vanilla blocks with a rougher or a cleaner form. The mod API can't list the blocks there
/// are, so only these are asked for, and those of other mods get no recipe.
pub fn known() -> impl Iterator<Item = &'static str> {
    include_str!("polishable.txt").lines()
}

/// Adds the recipes to the data packs being read.
pub fn contribute(files: &mut Vec<(String, Vec<u8>)>, ids: &BTreeSet<String>) {
    for (id, taken, made) in recipes(ids) {
        let recipe = json!({
            "type": "create:sandpaper_polishing",
            "ingredients": [taken],
            "results": [{"id": made}],
        });
        let path = format!("recipe/create_dragons_plus:{}", id.replace(':', "/"));
        files.push((path, recipe.to_string().into_bytes()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stone_is_polished_and_copper_cleaned() {
        let ids = [
            "minecraft:granite",
            "minecraft:polished_granite",
            "minecraft:polished_blackstone_button",
            "minecraft:copper_block",
            "minecraft:exposed_copper",
            "minecraft:weathered_copper",
            "minecraft:waxed_copper_block",
            "minecraft:waxed_exposed_copper",
            "minecraft:cut_copper",
            "minecraft:exposed_cut_copper",
            "minecraft:oxidized_cut_copper",
        ];
        let ids: BTreeSet<String> = ids.map(str::to_owned).into();
        let made: Vec<(String, String)> =
            recipes(&ids).into_iter().map(|(_, from, to)| (from, to)).collect();
        let want = |from: &str, to: &str| {
            made.contains(&(format!("minecraft:{from}"), format!("minecraft:{to}")))
        };
        assert!(want("granite", "polished_granite"));
        assert!(want("exposed_copper", "copper_block"));
        assert!(want("weathered_copper", "exposed_copper"));
        assert!(want("waxed_copper_block", "copper_block"));
        assert!(want("waxed_exposed_copper", "exposed_copper"));
        assert!(want("exposed_cut_copper", "cut_copper"));
        assert_eq!(made.len(), 6, "nothing for a block whose other form is missing: {made:?}");
    }

    #[test]
    fn every_known_block_takes_part_in_a_recipe() {
        let ids: BTreeSet<String> = known().map(str::to_owned).collect();
        let made = recipes(&ids);
        for id in &ids {
            assert!(made.iter().any(|(_, from, to)| from == id || to == id), "{id}");
        }
    }

    #[test]
    fn they_join_the_data_packs_under_the_mods_name() {
        let ids = ["minecraft:tuff", "minecraft:polished_tuff"].map(str::to_owned).into();
        let mut files = Vec::new();
        contribute(&mut files, &ids);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "recipe/create_dragons_plus:minecraft/tuff");
        let json: mod_api::serde_json::Value = mod_api::serde_json::from_slice(&files[0].1).unwrap();
        assert_eq!(json["ingredients"][0], "minecraft:tuff");
        assert_eq!(json["results"][0]["id"], "minecraft:polished_tuff");
    }
}
