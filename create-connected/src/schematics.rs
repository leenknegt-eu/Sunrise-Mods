//! What a schematicannon pays for the blocks that are made in the world
//! (`ISpecialBlockItemRequirement`): what they were made of.

use crate::{clicks, linked_inputs};

const ENCASED: [&str; 2] = [
    "create_connected:andesite_encased_cross_connector",
    "create_connected:brass_encased_cross_connector",
];

/// The items a block costs, or none for one that costs its own.
pub fn required(block: &str) -> Option<Vec<&'static str>> {
    if clicks::is_encased_connector(block) {
        return Some(vec![clicks::CROSS_CONNECTOR]);
    }
    linked_inputs::base_of(block).map(|base| vec![base, linked_inputs::TRANSMITTER])
}

fn priced() -> impl Iterator<Item = &'static str> {
    ENCASED.into_iter().chain(linked_inputs::BLOCKS).filter(|id| required(id).is_some())
}

pub fn register() {
    for id in priced() {
        #[cfg(not(test))]
        {
            use create::api::schematics::{ItemRequirement, register_item_requirement};
            let registered = register_item_requirement(id, |q| {
                let items = required(q.block)?;
                Some(ItemRequirement::Items(
                    items.into_iter().map(|item| (item.to_owned(), 1)).collect(),
                ))
            });
            if let Err(error) = registered {
                log::error!("the schematic cost of {id} was refused: {error}");
            }
        }
        #[cfg(test)]
        let _ = id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_made_in_the_world_cost_what_they_were_made_of() {
        assert_eq!(priced().count(), 17);
        assert_eq!(required(ENCASED[0]), Some(vec![clicks::CROSS_CONNECTOR]));
        assert_eq!(
            required("create_connected:linked_lever"),
            Some(vec!["minecraft:lever", linked_inputs::TRANSMITTER])
        );
        assert_eq!(required(clicks::CROSS_CONNECTOR), None);
        assert_eq!(required("create_connected:linked_throttle_lever"), None);
    }
}
