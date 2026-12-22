//! What a schematicannon pays for the encased shafts and cogwheels
//! (`EncasedShaftBlock.getRequiredItems`): the shaft or cogwheel inside, as upstream makes them
//! in the world and hides their items.

use crate::content;

/// The item an encased block costs, or none for a block that costs its own.
pub fn required(block: &str) -> Option<&'static str> {
    if content::SHAFTS.contains(&block) {
        Some("create:shaft")
    } else if content::COGWHEELS.contains(&block) {
        Some("create:cogwheel")
    } else if content::LARGE_COGWHEELS.contains(&block) {
        Some("create:large_cogwheel")
    } else {
        None
    }
}

pub fn register() {
    #[cfg(not(test))]
    for id in content::ENCASED {
        use create::api::schematics::{ItemRequirement, register_item_requirement};
        let registered = register_item_requirement(id, |q| {
            Some(ItemRequirement::Items(vec![(required(q.block)?.to_owned(), 1)]))
        });
        if let Err(error) = registered {
            log::error!("the schematic cost of {id} was refused: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encased_block_costs_what_is_inside_it() {
        for id in content::ALL_BLOCKS {
            assert_eq!(required(id).is_some(), content::ENCASED.contains(&id), "{id}");
        }
        let cost = |name: &str| required(&format!("crystal_clear:{name}"));
        assert_eq!(cost("train_clear_glass_encased_shaft"), Some("create:shaft"));
        assert_eq!(cost("brass_glass_encased_cogwheel"), Some("create:cogwheel"));
        let large = cost("andesite_glass_encased_large_cogwheel");
        assert_eq!(large, Some("create:large_cogwheel"));
    }
}
