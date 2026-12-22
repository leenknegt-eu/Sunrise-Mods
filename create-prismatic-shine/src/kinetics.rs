//! The encased shafts and cogwheels: one block entity type whose blocks act as Create's own
//! encased forms (`create::api::blocks::acts_as`, `create::api` PR4), so Create gives them its
//! kinetic network, wrench rules and turning drawing.

use crate::content;
use mod_api::Registrar;

pub fn register(r: &mut dyn Registrar) {
    let kind = r
        .block_entity_type("encased_kinetic")
        .blocks(&content::ENCASED)
        .build();
    #[cfg(not(test))]
    for id in content::ENCASED {
        let Some(create_block) = content::create_block_for(id) else {
            continue;
        };
        if let Err(error) = create::api::blocks::acts_as(r, id, &kind, create_block) {
            log::error!("{id} does not act as {create_block}: {error}");
        }
        if let Some(requirement) = requirement_fn_for(id)
            && let Err(error) = create::api::schematics::register_item_requirement(id, requirement)
        {
            log::error!("{id} schematic requirement was refused: {error}");
        }
    }
    #[cfg(test)]
    let _ = &kind;
}

/// The item Create's schematicannon charges for an encased shaft or cogwheel:
/// upstream's classes extend `EncasedShaftBlock` / `EncasedCogwheelBlock`, whose
/// `getRequiredItems` charges the bare shaft or cogwheel (matching their loot tables).
pub fn requirement_item_for(id: &str) -> Option<&'static str> {
    if content::GLASS_SHAFTS.contains(&id) || content::ILLUMINATION_SHAFTS.contains(&id) {
        Some("create:shaft")
    } else if content::GLASS_LARGE_COGWHEELS.contains(&id)
        || content::ILLUMINATION_LARGE_COGWHEELS.contains(&id)
    {
        Some("create:large_cogwheel")
    } else if content::GLASS_COGWHEELS.contains(&id)
        || content::ILLUMINATION_COGWHEELS.contains(&id)
    {
        Some("create:cogwheel")
    } else {
        None
    }
}

#[cfg(not(test))]
fn requirement_fn_for(id: &str) -> Option<create::api::schematics::ItemRequirementFn> {
    use create::api::schematics::{ItemRequirement, RequirementQuery};

    fn shaft(_: &RequirementQuery<'_>) -> Option<ItemRequirement> {
        Some(ItemRequirement::Items(vec![("create:shaft".into(), 1)]))
    }
    fn cogwheel(_: &RequirementQuery<'_>) -> Option<ItemRequirement> {
        Some(ItemRequirement::Items(vec![("create:cogwheel".into(), 1)]))
    }
    fn large_cogwheel(_: &RequirementQuery<'_>) -> Option<ItemRequirement> {
        Some(ItemRequirement::Items(vec![(
            "create:large_cogwheel".into(),
            1,
        )]))
    }

    match requirement_item_for(id)? {
        "create:shaft" => Some(shaft),
        "create:cogwheel" => Some(cogwheel),
        "create:large_cogwheel" => Some(large_cogwheel),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_encased_block_has_its_base_schematic_item() {
        for id in content::ENCASED {
            let expected = if id.ends_with("_large_cogwheel") {
                "create:large_cogwheel"
            } else if id.ends_with("_cogwheel") {
                "create:cogwheel"
            } else {
                "create:shaft"
            };
            assert_eq!(requirement_item_for(id), Some(expected), "{id}");
        }
        assert_eq!(requirement_item_for("createprism:andesite_glass_casing"), None);
    }
}
