//! The mod's blocks and how they pair with Create's.
//!
//! Upstream registers three families of blocks: glass casings (`GlassCasing`, in a normal
//! and a clear form for the andesite, brass, copper and train materials), metal scaffolding,
//! and Create's encased shaft and cogwheel forms (`GlassEncasedShaft`, `GlassEncasedCogwheel`)
//! in a glass and a clear glass form for the andesite, brass and train casings. Copper has
//! casings and scaffolding but no encased forms upstream.

/// `CCCBlocks.GLASS_CASINGS`: the glass casings, one per material.
pub const GLASS_CASINGS: [&str; 4] = [
    "crystal_clear:andesite_glass_casing",
    "crystal_clear:brass_glass_casing",
    "crystal_clear:copper_glass_casing",
    "crystal_clear:train_glass_casing",
];

/// `CCCBlocks.CLEAR_GLASS`: the clear glass casings.
pub const CLEAR_GLASS_CASINGS: [&str; 4] = [
    "crystal_clear:andesite_clear_glass_casing",
    "crystal_clear:brass_clear_glass_casing",
    "crystal_clear:copper_clear_glass_casing",
    "crystal_clear:train_clear_glass_casing",
];

/// `MetalScaffoldingBlock`s, from `CasingTypes.SCAFFOLDING` (no train scaffolding upstream).
pub const SCAFFOLDS: [&str; 6] = [
    "crystal_clear:andesite_glass_scaffolding",
    "crystal_clear:brass_glass_scaffolding",
    "crystal_clear:copper_glass_scaffolding",
    "crystal_clear:andesite_clear_glass_scaffolding",
    "crystal_clear:brass_clear_glass_scaffolding",
    "crystal_clear:copper_clear_glass_scaffolding",
];

/// `CCCBlocks.GLASS_ENCASED_SHAFTS`.
pub const GLASS_SHAFTS: [&str; 3] = [
    "crystal_clear:andesite_glass_encased_shaft",
    "crystal_clear:brass_glass_encased_shaft",
    "crystal_clear:train_glass_encased_shaft",
];

/// `CCCBlocks.CLEAR_GLASS_ENCASED_SHAFTS`.
pub const CLEAR_GLASS_SHAFTS: [&str; 3] = [
    "crystal_clear:andesite_clear_glass_encased_shaft",
    "crystal_clear:brass_clear_glass_encased_shaft",
    "crystal_clear:train_clear_glass_encased_shaft",
];

/// `CCCBlocks.SMALL_GLASS_ENCASED_COGWHEELS`.
pub const GLASS_COGWHEELS: [&str; 3] = [
    "crystal_clear:andesite_glass_encased_cogwheel",
    "crystal_clear:brass_glass_encased_cogwheel",
    "crystal_clear:train_glass_encased_cogwheel",
];

/// `CCCBlocks.SMALL_CLEAR_GLASS_ENCASED_COGWHEELS`.
pub const CLEAR_GLASS_COGWHEELS: [&str; 3] = [
    "crystal_clear:andesite_clear_glass_encased_cogwheel",
    "crystal_clear:brass_clear_glass_encased_cogwheel",
    "crystal_clear:train_clear_glass_encased_cogwheel",
];

/// `CCCBlocks.LARGE_GLASS_ENCASED_COGWHEELS`.
pub const GLASS_LARGE_COGWHEELS: [&str; 3] = [
    "crystal_clear:andesite_glass_encased_large_cogwheel",
    "crystal_clear:brass_glass_encased_large_cogwheel",
    "crystal_clear:train_glass_encased_large_cogwheel",
];

/// `CCCBlocks.LARGE_CLEAR_GLASS_ENCASED_COGWHEELS`.
pub const CLEAR_GLASS_LARGE_COGWHEELS: [&str; 3] = [
    "crystal_clear:andesite_clear_glass_encased_large_cogwheel",
    "crystal_clear:brass_clear_glass_encased_large_cogwheel",
    "crystal_clear:train_clear_glass_encased_large_cogwheel",
];

/// The encased shafts: the blocks of `CCCBlockEntities.GLASS_ENCASED_SHAFT`.
pub const SHAFTS: [&str; 6] = [
    GLASS_SHAFTS[0],
    GLASS_SHAFTS[1],
    GLASS_SHAFTS[2],
    CLEAR_GLASS_SHAFTS[0],
    CLEAR_GLASS_SHAFTS[1],
    CLEAR_GLASS_SHAFTS[2],
];

/// The encased small cogwheels: the blocks of `CCCBlockEntities.GLASS_ENCASED_COG`.
pub const COGWHEELS: [&str; 6] = [
    GLASS_COGWHEELS[0],
    GLASS_COGWHEELS[1],
    GLASS_COGWHEELS[2],
    CLEAR_GLASS_COGWHEELS[0],
    CLEAR_GLASS_COGWHEELS[1],
    CLEAR_GLASS_COGWHEELS[2],
];

/// The encased large cogwheels: the blocks of `CCCBlockEntities.GLASS_ENCASED_LARGE_COG`.
pub const LARGE_COGWHEELS: [&str; 6] = [
    GLASS_LARGE_COGWHEELS[0],
    GLASS_LARGE_COGWHEELS[1],
    GLASS_LARGE_COGWHEELS[2],
    CLEAR_GLASS_LARGE_COGWHEELS[0],
    CLEAR_GLASS_LARGE_COGWHEELS[1],
    CLEAR_GLASS_LARGE_COGWHEELS[2],
];

/// Every encased shaft and cogwheel: the blocks with a block entity.
pub const ENCASED: [&str; 18] = [
    SHAFTS[0],
    SHAFTS[1],
    SHAFTS[2],
    SHAFTS[3],
    SHAFTS[4],
    SHAFTS[5],
    COGWHEELS[0],
    COGWHEELS[1],
    COGWHEELS[2],
    COGWHEELS[3],
    COGWHEELS[4],
    COGWHEELS[5],
    LARGE_COGWHEELS[0],
    LARGE_COGWHEELS[1],
    LARGE_COGWHEELS[2],
    LARGE_COGWHEELS[3],
    LARGE_COGWHEELS[4],
    LARGE_COGWHEELS[5],
];

/// Every block the mod adds.
pub const ALL_BLOCKS: [&str; 32] = [
    GLASS_CASINGS[0],
    GLASS_CASINGS[1],
    GLASS_CASINGS[2],
    GLASS_CASINGS[3],
    CLEAR_GLASS_CASINGS[0],
    CLEAR_GLASS_CASINGS[1],
    CLEAR_GLASS_CASINGS[2],
    CLEAR_GLASS_CASINGS[3],
    SCAFFOLDS[0],
    SCAFFOLDS[1],
    SCAFFOLDS[2],
    SCAFFOLDS[3],
    SCAFFOLDS[4],
    SCAFFOLDS[5],
    ENCASED[0],
    ENCASED[1],
    ENCASED[2],
    ENCASED[3],
    ENCASED[4],
    ENCASED[5],
    ENCASED[6],
    ENCASED[7],
    ENCASED[8],
    ENCASED[9],
    ENCASED[10],
    ENCASED[11],
    ENCASED[12],
    ENCASED[13],
    ENCASED[14],
    ENCASED[15],
    ENCASED[16],
    ENCASED[17],
];

/// The Create block an encased block of ours acts as (`create::api::blocks::acts_as`).
///
/// Upstream's classes are the same for every casing: `GlassEncasedShaft` extends
/// `EncasedShaftBlock`, `GlassEncasedCogwheel` extends `EncasedCogwheelBlock`. Create has
/// encased forms of its own only in andesite and brass, so the train casing acts as the
/// andesite form, as Create Encased does.
pub fn create_block_for(id: &str) -> Option<&'static str> {
    let brass = id.starts_with("crystal_clear:brass_");
    let encased = |andesite: &'static str, brass_form: &'static str| {
        Some(if brass { brass_form } else { andesite })
    };
    if SHAFTS.contains(&id) {
        encased(
            "create:andesite_encased_shaft",
            "create:brass_encased_shaft",
        )
    } else if COGWHEELS.contains(&id) {
        encased(
            "create:andesite_encased_cogwheel",
            "create:brass_encased_cogwheel",
        )
    } else if LARGE_COGWHEELS.contains(&id) {
        encased(
            "create:andesite_encased_large_cogwheel",
            "create:brass_encased_large_cogwheel",
        )
    } else {
        None
    }
}

/// What a casing item is: its material and form.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CasingForm {
    /// `*_glass_casing`.
    Glass,
    /// `*_clear_glass_casing`.
    ClearGlass,
}

/// The material and form of a casing item id, or `None` for anything else.
pub fn casing_form(item: &str) -> Option<(&'static str, CasingForm)> {
    let path = item.strip_prefix("crystal_clear:")?;
    for material in ["andesite", "brass", "copper", "train"] {
        let Some(rest) = path
            .strip_prefix(material)
            .and_then(|r| r.strip_prefix('_'))
        else {
            continue;
        };
        let form = match rest {
            "glass_casing" => CasingForm::Glass,
            "clear_glass_casing" => CasingForm::ClearGlass,
            _ => continue,
        };
        return Some((material, form));
    }
    None
}

/// What kind of kinetic block a casing can enclose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Enclosed {
    Shaft,
    Cogwheel,
    LargeCogwheel,
}

impl Enclosed {
    /// The Create block a casing encloses, or `None` for something else.
    pub fn of(block: &str) -> Option<Self> {
        match block {
            "create:shaft" => Some(Self::Shaft),
            "create:cogwheel" => Some(Self::Cogwheel),
            "create:large_cogwheel" => Some(Self::LargeCogwheel),
            _ => None,
        }
    }

    /// `_encased_shaft`, `_encased_cogwheel` or `_encased_large_cogwheel`.
    fn suffix(self) -> &'static str {
        match self {
            Self::Shaft => "_encased_shaft",
            Self::Cogwheel => "_encased_cogwheel",
            Self::LargeCogwheel => "_encased_large_cogwheel",
        }
    }
}

/// The block a casing item makes of a Create kinetic block: `EncasingRegistry`'s variants,
/// matched by the casing each encased block holds (`EncasedBlock.getCasing`).
///
/// Upstream registers encased forms of the shafts and cogwheels for the casings of
/// `GENERAL_ENCASED` (andesite, brass and train); copper has casings but no encased forms.
pub fn encased_target(block: &str, casing_item: &str) -> Option<&'static str> {
    let enclosed = Enclosed::of(block)?;
    let (material, form) = casing_form(casing_item)?;
    if !matches!(material, "andesite" | "brass" | "train") {
        return None;
    }
    let prefix = match form {
        CasingForm::Glass => format!("{material}_glass"),
        CasingForm::ClearGlass => format!("{material}_clear_glass"),
    };
    let wanted = format!("crystal_clear:{prefix}{}", enclosed.suffix());
    ENCASED.iter().copied().find(|id| *id == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_block_is_listed_once() {
        assert_eq!(ALL_BLOCKS.len(), 32);
        let mut sorted = ALL_BLOCKS;
        sorted.sort_unstable();
        for pair in sorted.windows(2) {
            assert_ne!(pair[0], pair[1], "duplicate {}", pair[0]);
        }
        assert_eq!(
            ENCASED.len(),
            SHAFTS.len() + COGWHEELS.len() + LARGE_COGWHEELS.len()
        );
        assert_eq!(ENCASED[0], SHAFTS[0]);
        assert_eq!(ENCASED[6], COGWHEELS[0]);
        assert_eq!(ENCASED[12], LARGE_COGWHEELS[0]);
        assert_eq!(ALL_BLOCKS[14], ENCASED[0]);
        for id in ALL_BLOCKS {
            assert!(id.starts_with("crystal_clear:"), "{id}");
        }
    }

    #[test]
    fn every_encased_block_acts_as_one_of_creates() {
        for id in ENCASED {
            let create = create_block_for(id).expect(id);
            assert!(create.starts_with("create:"), "{id} -> {create}");
        }
        for id in ALL_BLOCKS {
            if ENCASED.contains(&id) {
                continue;
            }
            assert_eq!(create_block_for(id), None, "{id}");
        }
    }

    #[test]
    fn brass_casings_act_as_brass_and_the_rest_as_andesite() {
        assert_eq!(
            create_block_for("crystal_clear:brass_glass_encased_shaft"),
            Some("create:brass_encased_shaft")
        );
        assert_eq!(
            create_block_for("crystal_clear:brass_clear_glass_encased_large_cogwheel"),
            Some("create:brass_encased_large_cogwheel")
        );
        assert_eq!(
            create_block_for("crystal_clear:train_clear_glass_encased_cogwheel"),
            Some("create:andesite_encased_cogwheel")
        );
        assert_eq!(
            create_block_for("crystal_clear:andesite_glass_encased_large_cogwheel"),
            Some("create:andesite_encased_large_cogwheel")
        );
    }

    #[test]
    fn casings_are_read_by_material_and_form() {
        assert_eq!(
            casing_form("crystal_clear:andesite_glass_casing"),
            Some(("andesite", CasingForm::Glass))
        );
        assert_eq!(
            casing_form("crystal_clear:train_clear_glass_casing"),
            Some(("train", CasingForm::ClearGlass))
        );
        assert_eq!(
            casing_form("crystal_clear:copper_glass_casing"),
            Some(("copper", CasingForm::Glass))
        );
        assert_eq!(
            casing_form("crystal_clear:andesite_glass_encased_shaft"),
            None
        );
        assert_eq!(casing_form("create:andesite_casing"), None);
    }

    #[test]
    fn a_casing_encases_every_kinetic_shape_it_has_a_variant_for() {
        for (casing, prefix) in [
            ("crystal_clear:andesite_glass_casing", "andesite_glass"),
            (
                "crystal_clear:brass_clear_glass_casing",
                "brass_clear_glass",
            ),
            ("crystal_clear:train_glass_casing", "train_glass"),
        ] {
            for (block, suffix) in [
                ("create:shaft", "encased_shaft"),
                ("create:cogwheel", "encased_cogwheel"),
                ("create:large_cogwheel", "encased_large_cogwheel"),
            ] {
                assert_eq!(
                    encased_target(block, casing),
                    Some(
                        ENCASED
                            .iter()
                            .copied()
                            .find(|id| *id == format!("crystal_clear:{prefix}_{suffix}"))
                            .unwrap()
                    ),
                    "{block} with {casing}"
                );
            }
        }
    }

    #[test]
    fn copper_casings_encase_nothing() {
        for casing in [
            "crystal_clear:copper_glass_casing",
            "crystal_clear:copper_clear_glass_casing",
        ] {
            for block in ["create:shaft", "create:cogwheel", "create:large_cogwheel"] {
                assert_eq!(encased_target(block, casing), None, "{block} {casing}");
            }
        }
    }

    #[test]
    fn only_shafts_and_cogwheels_are_encased() {
        for block in [
            "create:gearbox",
            "create:andesite_encased_shaft",
            "crystal_clear:andesite_glass_encased_shaft",
            "minecraft:glass",
        ] {
            assert_eq!(
                encased_target(block, "crystal_clear:andesite_glass_casing"),
                None,
                "{block}"
            );
        }
        assert_eq!(
            encased_target("create:shaft", "create:andesite_casing"),
            None
        );
    }

    #[test]
    fn the_creative_tab_lists_every_casing_and_scaffolding_in_order() {
        let text = std::fs::read_to_string(format!(
            "{}/data/crystal_clear/sunrise/creative_tab/main.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let mut from = 0;
        for id in GLASS_CASINGS
            .iter()
            .chain(&CLEAR_GLASS_CASINGS)
            .chain(&SCAFFOLDS)
        {
            let quoted = format!("\"{id}\"");
            let at = text[from..]
                .find(&quoted)
                .unwrap_or_else(|| panic!("{id} missing or out of order"));
            from += at + quoted.len();
        }
        for id in ENCASED {
            assert!(!text.contains(id), "{id} should be hidden from the tab");
        }
    }

    #[test]
    fn every_block_has_a_declaration_a_loot_table_and_an_item_definition() {
        for id in ALL_BLOCKS {
            let path = id.strip_prefix("crystal_clear:").unwrap();
            let data = ["sunrise/block"].map(|kind| {
                format!(
                    "{}/data/crystal_clear/{kind}/{path}.json",
                    env!("CARGO_MANIFEST_DIR")
                )
            });
            let assets = format!(
                "{}/assets/crystal_clear/items/{path}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            for file in data.iter().chain([&assets]) {
                assert!(std::path::Path::new(file).exists(), "{file}");
            }
            // The loot tables are generated at load, not shipped.
            assert!(crate::loot::loot_table(id).is_some(), "{id}");
        }
    }
}
