//! The standard-gauge tracks (`CRTrackMaterials`): each is one of Create's track materials, so its
//! block takes curves, stations and trains as Create's own track does, and its curves are laid,
//! drawn and given back in it. The narrow, wide and monorail tracks are not: Create's track API
//! has one gauge.

/// The materials, as `railways:<name>`, whose block and item are `railways:track_<name>`.
pub const MATERIALS: [&str; 108] = [
    "acacia",
    "bamboo",
    "biomesoplenty_dead",
    "biomesoplenty_fir",
    "biomesoplenty_hellbark",
    "biomesoplenty_jacaranda",
    "biomesoplenty_magic",
    "biomesoplenty_mahogany",
    "biomesoplenty_palm",
    "biomesoplenty_redwood",
    "biomesoplenty_umbran",
    "biomesoplenty_willow",
    "birch",
    "blackstone",
    "blue_skies_bluebright",
    "blue_skies_dusk",
    "blue_skies_frostbright",
    "blue_skies_lunar",
    "blue_skies_maple",
    "blue_skies_starlit",
    "byg_aspen",
    "byg_baobab",
    "byg_blue_enchanted",
    "byg_bulbis",
    "byg_cika",
    "byg_cypress",
    "byg_ebony",
    "byg_embur",
    "byg_ether",
    "byg_fir",
    "byg_green_enchanted",
    "byg_holly",
    "byg_imparius",
    "byg_jacaranda",
    "byg_lament",
    "byg_mahogany",
    "byg_maple",
    "byg_nightshade",
    "byg_palm",
    "byg_pine",
    "byg_rainbow_eucalyptus",
    "byg_redwood",
    "byg_skyris",
    "byg_sythian",
    "byg_white_mangrove",
    "byg_willow",
    "byg_witch_hazel",
    "byg_zelkova",
    "cherry",
    "create_dd_rose",
    "create_dd_rubber",
    "create_dd_smoked",
    "create_dd_spirit",
    "crimson",
    "dark_oak",
    "ender",
    "hexcasting_edified",
    "jungle",
    "mangrove",
    "natures_spirit_aspen",
    "natures_spirit_cypress",
    "natures_spirit_fir",
    "natures_spirit_ghaf",
    "natures_spirit_joshua",
    "natures_spirit_maple",
    "natures_spirit_olive",
    "natures_spirit_palo_verde",
    "natures_spirit_redwood",
    "natures_spirit_sugi",
    "natures_spirit_willow",
    "natures_spirit_wisteria",
    "oak",
    "phantom",
    "quark_ancient",
    "quark_azalea",
    "quark_blossom",
    "spruce",
    "stripped_bamboo",
    "tfc_acacia",
    "tfc_ash",
    "tfc_aspen",
    "tfc_birch",
    "tfc_blackwood",
    "tfc_chestnut",
    "tfc_douglas_fir",
    "tfc_hickory",
    "tfc_kapok",
    "tfc_mangrove",
    "tfc_maple",
    "tfc_oak",
    "tfc_palm",
    "tfc_pine",
    "tfc_rosewood",
    "tfc_sequoia",
    "tfc_spruce",
    "tfc_sycamore",
    "tfc_white_cedar",
    "tfc_willow",
    "tieless",
    "twilightforest_canopy",
    "twilightforest_darkwood",
    "twilightforest_mangrove",
    "twilightforest_minewood",
    "twilightforest_sortingwood",
    "twilightforest_timewood",
    "twilightforest_transwood",
    "twilightforest_twilight_oak",
    "warped",
];

/// The block and item of a material.
pub fn block(material: &str) -> String {
    format!("railways:track_{material}")
}

/// The blocks a material's curves are drawn with: its tie, left rail and right rail. They have no
/// item and are placed by nothing; each shows one of the jar's models for the material.
pub fn curve_blocks(material: &str) -> [String; 3] {
    ["tie", "left", "right"].map(|part| format!("railways:curve_{material}_{part}"))
}

/// Register every material, their blocks sharing one block entity type, which holds a track's
/// curves.
#[cfg(not(test))]
pub fn register(r: &mut dyn mod_api::Registrar) {
    use create::api::trains::track::{Material, register_material};

    let blocks: Vec<String> = MATERIALS.iter().map(|m| block(m)).collect();
    let ids: Vec<&str> = blocks.iter().map(String::as_str).collect();
    let kind = r.block_entity_type("track").blocks(&ids).build();
    for name in MATERIALS {
        let id = format!("railways:{name}");
        let [tie, left, right] = curve_blocks(name);
        let material = Material::new(block(name), block(name)).with_curve_models(tie, left, right);
        if let Err(e) = register_material(r, &id, &kind, material) {
            log::error!("{id} is not a track material: {e}");
        }
    }
}

/// Whether a track of Create's or another mod's stands at `pos`.
#[cfg(not(test))]
pub fn is_track(host: &dyn mod_api::ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) -> bool {
    create::api::trains::track::material_at(host, level, pos).is_some()
}

#[cfg(test)]
pub fn register(_: &mut dyn mod_api::Registrar) {}

#[cfg(test)]
pub fn is_track(_: &dyn mod_api::ServerHost, _: mod_api::LevelRef, _: [i32; 3]) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;

    const ROOT: &str = env!("CARGO_MANIFEST_DIR");

    fn declaration(id: &str) -> String {
        let path = id.strip_prefix("railways:").unwrap();
        fs::read_to_string(format!("{ROOT}/data/railways/sunrise/block/{path}.json"))
            .unwrap_or_else(|e| panic!("{id}: {e}"))
    }

    /// A track's declaration without its white space.
    fn packed(id: &str) -> String {
        declaration(id).split_whitespace().collect()
    }

    #[test]
    fn every_standard_gauge_track_is_a_material() {
        let declared: BTreeSet<String> =
            fs::read_dir(format!("{ROOT}/data/railways/sunrise/block"))
                .unwrap()
                .filter_map(|entry| {
                    let name = entry.unwrap().file_name().into_string().unwrap();
                    let name = name
                        .strip_suffix(".json")?
                        .strip_prefix("track_")?
                        .to_owned();
                    let other = ["_narrow", "_wide"]
                        .iter()
                        .any(|gauge| name.ends_with(gauge))
                        || ["coupler", "monorail", "switch_andesite", "switch_brass"]
                            .contains(&name.as_str());
                    (!other).then_some(name)
                })
                .collect();
        assert_eq!(declared, MATERIALS.map(str::to_owned).into());
    }

    /// Create reads a material's states as its own track's, so a missing one leaves the whole
    /// material out of the railway.
    #[test]
    fn the_tracks_have_creates_states_and_an_item() {
        for material in MATERIALS {
            let json = packed(&block(material));
            assert!(
                json.contains(concat!(
                    r#""values":["zo","none","xo","pd","nd","an","as","ae","aw","tn","ts","te","#,
                    r#""tw","cr_o","cr_d","cr_pdx","cr_pdz","cr_ndx","cr_ndz"]"#
                )),
                "{material}"
            );
            assert!(json.contains(r#""turn":{"type":"boolean"}"#), "{material}");
            assert!(
                json.contains(r#""waterlogged":{"type":"boolean"}"#),
                "{material}"
            );
            assert!(json.contains(r#""item":true"#), "{material}");
        }
    }

    /// The four slopes had no outline, so they could not be pointed at or broken by hand.
    #[test]
    fn a_slope_has_an_outline() {
        for material in MATERIALS {
            let json = packed(&block(material));
            let (outline, _) = json.split_once(r#""collision_shapes""#).unwrap();
            for shape in ["an", "as", "ae", "aw"] {
                assert!(outline.contains(&format!(r#""{shape}":[["#)), "{material}");
            }
        }
    }

    #[test]
    fn every_curve_piece_is_declared_and_has_a_model() {
        let mut models = BTreeMap::new();
        for material in MATERIALS {
            for id in curve_blocks(material) {
                assert!(declaration(&id).contains(r#""item": false"#), "{id}");
                let path = id.strip_prefix("railways:").unwrap();
                let state =
                    fs::read_to_string(format!("{ROOT}/assets/railways/blockstates/{path}.json"))
                        .unwrap();
                assert!(state.contains("railways:block/track/"), "{id}");
                assert_eq!(models.insert(state, id), None);
            }
        }
    }
}
