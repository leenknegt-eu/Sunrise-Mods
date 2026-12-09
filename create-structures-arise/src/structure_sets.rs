//! The structure sets, as the converted data ships them, and the config's rewrite of
//! their placement.
//!
//! Upstream wraps every Create Structures Arise placement in a
//! `DynamicRandomSpreadStructurePlacement` that reads spacing and separation from its
//! config, and refuses a structure entirely when a switch or multiplier blocks it. Sunrise
//! has no hook at a structure start, but a native mod may contribute data-pack files, so the
//! same decisions are written into the structure sets before a world loads them: a blocked
//! structure's set lists no structures, and an allowed one gets the config's spacing and
//! separation. A world's own data pack still overrides these files.

use crate::config::{Settings, StructureConfig};
use mod_api::serde_json::{Value, from_str, json, to_vec};

/// The mod's structure sets, committed under
/// `data/create_structures_arise/worldgen/structure_set/`, by structure name.
pub const SETS: &[(&str, &str)] = &[
    (
        "chocolate_pit",
        include_str!("../data/create_structures_arise/worldgen/structure_set/chocolate_pit.json"),
    ),
    (
        "create_bastion",
        include_str!("../data/create_structures_arise/worldgen/structure_set/create_bastion.json"),
    ),
    (
        "create_copper_statue",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/create_copper_statue.json"
        ),
    ),
    (
        "create_dungeon_base",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/create_dungeon_base.json"
        ),
    ),
    (
        "create_ruined_castle",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/create_ruined_castle.json"
        ),
    ),
    (
        "createairdrop",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createairdrop.json"),
    ),
    (
        "createcontainer",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createcontainer.json"),
    ),
    (
        "createcushercrane",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/createcushercrane.json"
        ),
    ),
    (
        "createdesertwell",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/createdesertwell.json"
        ),
    ),
    (
        "createfluidtank",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createfluidtank.json"),
    ),
    (
        "createhouse",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createhouse.json"),
    ),
    (
        "createlittleman",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createlittleman.json"),
    ),
    (
        "createlosttrainstation",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/createlosttrainstation.json"
        ),
    ),
    (
        "createminiskyvillage",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/createminiskyvillage.json"
        ),
    ),
    (
        "createmonsterroom",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/createmonsterroom.json"
        ),
    ),
    (
        "createoldruine",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createoldruine.json"),
    ),
    (
        "createpickaxestatue",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/createpickaxestatue.json"
        ),
    ),
    (
        "createwitchhut",
        include_str!("../data/create_structures_arise/worldgen/structure_set/createwitchhut.json"),
    ),
    (
        "crimsite_tower",
        include_str!("../data/create_structures_arise/worldgen/structure_set/crimsite_tower.json"),
    ),
    (
        "darkcastle",
        include_str!("../data/create_structures_arise/worldgen/structure_set/darkcastle.json"),
    ),
    (
        "deadlordshouse",
        include_str!("../data/create_structures_arise/worldgen/structure_set/deadlordshouse.json"),
    ),
    (
        "honey_pit",
        include_str!("../data/create_structures_arise/worldgen/structure_set/honey_pit.json"),
    ),
    (
        "minetrain",
        include_str!("../data/create_structures_arise/worldgen/structure_set/minetrain.json"),
    ),
    (
        "obsidiantemple",
        include_str!("../data/create_structures_arise/worldgen/structure_set/obsidiantemple.json"),
    ),
    (
        "pillager_boat",
        include_str!("../data/create_structures_arise/worldgen/structure_set/pillager_boat.json"),
    ),
    (
        "pillagersteampunkairship",
        include_str!(
            "../data/create_structures_arise/worldgen/structure_set/pillagersteampunkairship.json"
        ),
    ),
    (
        "towerofochrum",
        include_str!("../data/create_structures_arise/worldgen/structure_set/towerofochrum.json"),
    ),
    (
        "windmill",
        include_str!("../data/create_structures_arise/worldgen/structure_set/windmill.json"),
    ),
];

/// A structure set's shipped `(spacing, separation)`.
pub fn base_placement(json: &str) -> Option<(i64, i64)> {
    let value: Value = from_str(json).ok()?;
    Some((
        value["placement"]["spacing"].as_i64()?,
        value["placement"]["separation"].as_i64()?,
    ))
}

/// Whether the config lets this structure generate at all (upstream's `canGenerate`
/// checks the switches and the weight, not the per-world biome and dimension lists).
pub fn allowed(settings: &Settings, structure: &StructureConfig) -> bool {
    settings.global_enabled
        && settings.spawn_multiplier > 0.0
        && settings.structure_multiplier > 0.0
        && structure.enabled
        && structure.weight != 0
}

/// upstream's `effectiveSpacing`: the weight and the global multipliers divide the
/// spacing, and the separation always fits inside it.
pub fn effective_spacing(settings: &Settings, structure: &StructureConfig) -> i64 {
    let factor =
        settings.spawn_multiplier * settings.structure_multiplier * structure.weight.max(1) as f64;
    if factor <= 0.0 {
        structure.spacing.max(structure.separation + 1)
    } else {
        1.max((structure.separation + 1).max((structure.spacing as f64 / factor).round() as i64))
    }
}

/// The structure set files the config writes, as `data_pack_files` keys and bytes.
pub fn files(settings: &Settings) -> Vec<(String, Vec<u8>)> {
    SETS.iter()
        .filter_map(|(name, text)| {
            let mut value: Value = from_str(text).ok()?;
            let structure = settings.structures.get(*name)?.clone();
            if allowed(settings, &structure) {
                // The codec refuses a spacing of 0, one above 4096, or one not above
                // the separation, so the config's numbers are kept inside them.
                let spacing = effective_spacing(settings, &structure).clamp(1, 4096);
                let separation = structure.separation.clamp(0, 4096).min(spacing - 1);
                value["placement"]["spacing"] = json!(spacing);
                value["placement"]["separation"] = json!(separation);
            } else {
                value["structures"] = json!([]);
            }
            Some((
                format!("worldgen/structure_set/create_structures_arise:{name}"),
                to_vec(&value).ok()?,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(files: &[(String, Vec<u8>)], name: &str) -> Value {
        let key = format!("worldgen/structure_set/create_structures_arise:{name}");
        let (_, bytes) = files.iter().find(|(k, _)| *k == key).unwrap();
        from_str(std::str::from_utf8(bytes).unwrap()).unwrap()
    }

    #[test]
    fn every_committed_set_has_a_spacing_above_its_separation() {
        assert_eq!(SETS.len(), 28);
        for (name, json) in SETS {
            let (spacing, separation) = base_placement(json).unwrap();
            assert!(spacing > separation, "{name}: {spacing} <= {separation}");
        }
    }

    #[test]
    fn the_defaults_keep_every_set_as_shipped() {
        let files = files(&Settings::defaults());
        assert_eq!(files.len(), 28);
        for (name, json) in SETS {
            let (spacing, separation) = base_placement(json).unwrap();
            let value = text(&files, name);
            assert_eq!(value["placement"]["spacing"], spacing, "{name}");
            assert_eq!(value["placement"]["separation"], separation, "{name}");
            assert_eq!(
                value["structures"][0]["structure"],
                format!("create_structures_arise:{name}")
            );
        }
    }

    #[test]
    fn a_disabled_structure_has_an_empty_set() {
        let mut settings = Settings::defaults();
        settings.structures.get_mut("windmill").unwrap().enabled = false;
        let files = files(&settings);
        assert_eq!(text(&files, "windmill")["structures"], json!([]));
        assert_eq!(text(&files, "honey_pit")["structures"][0]["weight"], 1);
    }

    #[test]
    fn the_global_switch_and_zero_multipliers_block_everything() {
        for change in [0, 1, 2] {
            let mut settings = Settings::defaults();
            match change {
                0 => settings.global_enabled = false,
                1 => settings.spawn_multiplier = 0.0,
                _ => settings.structure_multiplier = 0.0,
            }
            let files = files(&settings);
            for (name, _) in SETS {
                assert_eq!(
                    text(&files, name)["structures"],
                    json!([]),
                    "{name} {change}"
                );
            }
        }
    }

    #[test]
    fn multipliers_and_weight_shrink_the_spacing() {
        let mut settings = Settings::defaults();
        settings.spawn_multiplier = 2.0;
        assert_eq!(
            effective_spacing(&settings, &settings.structures["windmill"]),
            45
        );
        settings.spawn_multiplier = 1.0;
        settings.structure_multiplier = 0.5;
        assert_eq!(
            effective_spacing(&settings, &settings.structures["windmill"]),
            180
        );
        settings.structure_multiplier = 1.0;
        settings.structures.get_mut("windmill").unwrap().weight = 3;
        assert_eq!(
            effective_spacing(&settings, &settings.structures["windmill"]),
            30
        );
        // The separation is never reached: spacing stays above it.
        settings.structures.get_mut("windmill").unwrap().weight = 1000;
        assert_eq!(
            effective_spacing(&settings, &settings.structures["windmill"]),
            11
        );
    }

    #[test]
    fn the_config_spacing_and_separation_are_written() {
        let settings = Settings::from_text("[structures.windmill]\nspacing = 40\nseparation = 5\n");
        let value = text(&files(&settings), "windmill");
        assert_eq!(value["placement"]["spacing"], 40);
        assert_eq!(value["placement"]["separation"], 5);
    }

    #[test]
    fn out_of_range_numbers_stay_loadable() {
        let settings =
            Settings::from_text("[structures.windmill]\nspacing = 9999999\nseparation = 9999999\n");
        let value = text(&files(&settings), "windmill");
        assert_eq!(value["placement"]["spacing"], 4096);
        assert_eq!(value["placement"]["separation"], 4095);
    }
}
