//! The mod's blocks and how they pair with Create's.
//!
//! Upstream registers four families of blocks: casings (`GlassCasing`,
//! `IlluminationCasing`), encased shafts and cogwheels (`GlassEncasedShaft`,
//! `GlassEncasedCogwheel`, and their illumination forms), and metal scaffolding.

/// `CPBlocks.GLASS_CASINGS`: the opaque-cased glass casings.
pub const GLASS_CASINGS: [&str; 4] = [
    "createprism:andesite_glass_casing",
    "createprism:brass_glass_casing",
    "createprism:copper_glass_casing",
    "createprism:train_glass_casing",
];

/// `CPBlocks.CLEAR_GLASS_CASINGS`: the clear glass casings.
pub const CLEAR_GLASS_CASINGS: [&str; 4] = [
    "createprism:andesite_clear_glass_casing",
    "createprism:brass_clear_glass_casing",
    "createprism:copper_clear_glass_casing",
    "createprism:train_clear_glass_casing",
];

/// `CPBlocks.ILLUMINATION_CASINGS`: casings that emit light 15.
pub const ILLUMINATION_CASINGS: [&str; 4] = [
    "createprism:andesite_illumination_casing",
    "createprism:brass_illumination_casing",
    "createprism:copper_illumination_casing",
    "createprism:train_illumination_casing",
];

/// `CPBlocks.GLASS_ENCASED_SHAFTS`.
pub const GLASS_SHAFTS: [&str; 6] = [
    "createprism:andesite_glass_encased_shaft",
    "createprism:andesite_clear_glass_encased_shaft",
    "createprism:brass_glass_encased_shaft",
    "createprism:brass_clear_glass_encased_shaft",
    "createprism:train_glass_encased_shaft",
    "createprism:train_clear_glass_encased_shaft",
];

/// `CPBlocks.ILLUMINATION_ENCASED_SHAFTS`.
pub const ILLUMINATION_SHAFTS: [&str; 3] = [
    "createprism:andesite_illumination_encased_shaft",
    "createprism:brass_illumination_encased_shaft",
    "createprism:train_illumination_encased_shaft",
];

/// `CPBlocks.SMALL_GLASS_ENCASED_COGWHEELS` and
/// `CPBlocks.SMALL_CLEAR_GLASS_ENCASED_COGWHEELS`.
pub const GLASS_COGWHEELS: [&str; 6] = [
    "createprism:andesite_glass_encased_cogwheel",
    "createprism:andesite_clear_glass_encased_cogwheel",
    "createprism:brass_glass_encased_cogwheel",
    "createprism:brass_clear_glass_encased_cogwheel",
    "createprism:train_glass_encased_cogwheel",
    "createprism:train_clear_glass_encased_cogwheel",
];

/// `CPBlocks.LARGE_GLASS_ENCASED_COGWHEELS` and
/// `CPBlocks.LARGE_CLEAR_GLASS_ENCASED_COGWHEELS`.
pub const GLASS_LARGE_COGWHEELS: [&str; 6] = [
    "createprism:andesite_glass_encased_large_cogwheel",
    "createprism:andesite_clear_glass_encased_large_cogwheel",
    "createprism:brass_glass_encased_large_cogwheel",
    "createprism:brass_clear_glass_encased_large_cogwheel",
    "createprism:train_glass_encased_large_cogwheel",
    "createprism:train_clear_glass_encased_large_cogwheel",
];

/// `CPBlocks.SMALL_ILLUMINATION_ENCASED_COGWHEELS`.
pub const ILLUMINATION_COGWHEELS: [&str; 3] = [
    "createprism:andesite_illumination_encased_cogwheel",
    "createprism:brass_illumination_encased_cogwheel",
    "createprism:train_illumination_encased_cogwheel",
];

/// `CPBlocks.LARGE_ILLUMINATION_ENCASED_COGWHEELS`.
pub const ILLUMINATION_LARGE_COGWHEELS: [&str; 3] = [
    "createprism:andesite_illumination_encased_large_cogwheel",
    "createprism:brass_illumination_encased_large_cogwheel",
    "createprism:train_illumination_encased_large_cogwheel",
];

/// The metal scaffolding blocks, all `MetalScaffoldingBlock`.
pub const SCAFFOLDS: [&str; 6] = [
    "createprism:andesite_glass_scaffolding",
    "createprism:andesite_clear_glass_scaffolding",
    "createprism:brass_glass_scaffolding",
    "createprism:brass_clear_glass_scaffolding",
    "createprism:copper_glass_scaffolding",
    "createprism:copper_clear_glass_scaffolding",
];

/// Every encased shaft and cogwheel: the blocks with a block entity.
pub const ENCASED: [&str; 27] = [
    "createprism:andesite_glass_encased_shaft",
    "createprism:andesite_clear_glass_encased_shaft",
    "createprism:brass_glass_encased_shaft",
    "createprism:brass_clear_glass_encased_shaft",
    "createprism:train_glass_encased_shaft",
    "createprism:train_clear_glass_encased_shaft",
    "createprism:andesite_illumination_encased_shaft",
    "createprism:brass_illumination_encased_shaft",
    "createprism:train_illumination_encased_shaft",
    "createprism:andesite_glass_encased_cogwheel",
    "createprism:andesite_clear_glass_encased_cogwheel",
    "createprism:brass_glass_encased_cogwheel",
    "createprism:brass_clear_glass_encased_cogwheel",
    "createprism:train_glass_encased_cogwheel",
    "createprism:train_clear_glass_encased_cogwheel",
    "createprism:andesite_glass_encased_large_cogwheel",
    "createprism:andesite_clear_glass_encased_large_cogwheel",
    "createprism:brass_glass_encased_large_cogwheel",
    "createprism:brass_clear_glass_encased_large_cogwheel",
    "createprism:train_glass_encased_large_cogwheel",
    "createprism:train_clear_glass_encased_large_cogwheel",
    "createprism:andesite_illumination_encased_cogwheel",
    "createprism:brass_illumination_encased_cogwheel",
    "createprism:train_illumination_encased_cogwheel",
    "createprism:andesite_illumination_encased_large_cogwheel",
    "createprism:brass_illumination_encased_large_cogwheel",
    "createprism:train_illumination_encased_large_cogwheel",
];

/// The Create block an encased block of ours acts as (`create::api::blocks::acts_as`).
///
/// Upstream's classes are the same for every casing: `GlassEncasedShaft` extends
/// `EncasedShaftBlock`, `GlassEncasedCogwheel` extends `EncasedCogwheelBlock`. Create has
/// encased forms of its own only in andesite and brass, so the other casings act as the
/// andesite form (brass for brass), as Create Encased does.
pub fn create_block_for(id: &str) -> Option<&'static str> {
    let brass = id.starts_with("createprism:brass_");
    let encased = |andesite: &'static str, brass_form: &'static str| {
        Some(if brass { brass_form } else { andesite })
    };
    if GLASS_SHAFTS.contains(&id) || ILLUMINATION_SHAFTS.contains(&id) {
        encased(
            "create:andesite_encased_shaft",
            "create:brass_encased_shaft",
        )
    } else if GLASS_COGWHEELS.contains(&id) || ILLUMINATION_COGWHEELS.contains(&id) {
        encased(
            "create:andesite_encased_cogwheel",
            "create:brass_encased_cogwheel",
        )
    } else if GLASS_LARGE_COGWHEELS.contains(&id) || ILLUMINATION_LARGE_COGWHEELS.contains(&id) {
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
    /// `*_illumination_casing`.
    Illumination,
}

/// The material and form of a casing item id, or `None` for anything else.
pub fn casing_form(item: &str) -> Option<(&'static str, CasingForm)> {
    let path = item.strip_prefix("createprism:")?;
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
            "illumination_casing" => CasingForm::Illumination,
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
/// `GENERAL_ENCASED` and `ILLUMINATION_ENCASED` (andesite, brass and train); copper has
/// casings but no encased forms.
pub fn encased_target(block: &str, casing_item: &str) -> Option<&'static str> {
    let enclosed = Enclosed::of(block)?;
    let (material, form) = casing_form(casing_item)?;
    if !matches!(material, "andesite" | "brass" | "train") {
        return None;
    }
    let prefix = match form {
        CasingForm::Glass => format!("{material}_glass"),
        CasingForm::ClearGlass => format!("{material}_clear_glass"),
        CasingForm::Illumination => format!("{material}_illumination"),
    };
    let wanted = format!("createprism:{prefix}{}", enclosed.suffix());
    ENCASED.iter().copied().find(|id| *id == wanted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_encased_block_acts_as_one_of_creates() {
        for id in ENCASED {
            let create = create_block_for(id).expect(id);
            assert!(create.starts_with("create:"), "{id} -> {create}");
        }
        assert_eq!(create_block_for("createprism:andesite_glass_casing"), None);
        assert_eq!(create_block_for("minecraft:glass"), None);
    }

    #[test]
    fn brass_casings_act_as_brass_and_the_rest_as_andesite() {
        assert_eq!(
            create_block_for("createprism:brass_glass_encased_shaft"),
            Some("create:brass_encased_shaft")
        );
        assert_eq!(
            create_block_for("createprism:train_clear_glass_encased_large_cogwheel"),
            Some("create:andesite_encased_large_cogwheel")
        );
        assert_eq!(
            create_block_for("createprism:andesite_illumination_encased_cogwheel"),
            Some("create:andesite_encased_cogwheel")
        );
    }

    #[test]
    fn casings_are_read_by_material_and_form() {
        assert_eq!(
            casing_form("createprism:andesite_glass_casing"),
            Some(("andesite", CasingForm::Glass))
        );
        assert_eq!(
            casing_form("createprism:train_clear_glass_casing"),
            Some(("train", CasingForm::ClearGlass))
        );
        assert_eq!(
            casing_form("createprism:copper_illumination_casing"),
            Some(("copper", CasingForm::Illumination))
        );
        assert_eq!(
            casing_form("createprism:andesite_glass_encased_shaft"),
            None
        );
        assert_eq!(casing_form("create:andesite_casing"), None);
    }

    #[test]
    fn a_casing_encases_every_kinetic_shape_it_has_a_variant_for() {
        for (casing, prefix) in [
            ("createprism:andesite_glass_casing", "andesite_glass"),
            ("createprism:brass_clear_glass_casing", "brass_clear_glass"),
            (
                "createprism:train_illumination_casing",
                "train_illumination",
            ),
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
                            .find(|id| *id == format!("createprism:{prefix}_{suffix}"))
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
            "createprism:copper_glass_casing",
            "createprism:copper_clear_glass_casing",
            "createprism:copper_illumination_casing",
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
            "createprism:andesite_glass_encased_shaft",
            "minecraft:glass",
        ] {
            assert_eq!(
                encased_target(block, "createprism:andesite_glass_casing"),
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
            "{}/data/createprism/sunrise/creative_tab/main.json",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap();
        let mut from = 0;
        for id in GLASS_CASINGS
            .iter()
            .chain(&CLEAR_GLASS_CASINGS)
            .chain(&ILLUMINATION_CASINGS)
            .chain(&SCAFFOLDS)
        {
            let quoted = format!("\"{id}\"");
            let at = text[from..]
                .find(&quoted)
                .unwrap_or_else(|| panic!("{id} missing or out of order"));
            from += at + quoted.len();
        }
    }

    #[test]
    fn every_block_has_a_declaration_a_loot_table_and_an_item_definition() {
        for id in GLASS_CASINGS
            .iter()
            .chain(&CLEAR_GLASS_CASINGS)
            .chain(&ILLUMINATION_CASINGS)
            .chain(&ENCASED)
            .chain(&SCAFFOLDS)
        {
            let path = id.strip_prefix("createprism:").unwrap();
            let data = ["sunrise/block", "loot_table/blocks"].map(|kind| {
                format!(
                    "{}/data/createprism/{kind}/{path}.json",
                    env!("CARGO_MANIFEST_DIR")
                )
            });
            let assets = format!(
                "{}/assets/createprism/items/{path}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            for file in data.iter().chain([&assets]) {
                assert!(std::path::Path::new(file).exists(), "{file}");
            }
        }
    }
}
