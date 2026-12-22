//! What the schematicannon needs to print the blocks that have no item of their own, or that
//! upstream prices as what is inside them (`ISpecialBlockItemRequirement`).

use crate::kinetics as k;
use mod_api::Registrar;

/// The items an encased block costs, one of each. The rest cost their own item.
pub fn cost(block: &str) -> Option<Vec<&'static str>> {
    let lists = [k::ENCASED_SHAFTS, k::TRUSS_SHAFT, k::ENCASED_COGWHEELS, k::ENCASED_LARGE_COGWHEELS];
    if let Some(bare) = k::uncased(block) {
        return Some(vec![bare]);
    }
    if block == k::GIRDER_SHAFT {
        // `GirderEncasedShaftBlock.getRequiredItems`: the shaft and the girder.
        return Some(vec!["create:shaft", k::GIRDER]);
    }
    if block == crate::fluids::INDUSTRIAL_TRUSS_PIPE {
        // Upstream adds the pipe's own item too, which it doesn't have.
        return Some(vec!["create:fluid_pipe"]);
    }
    let bare = ["create:shaft", "create:shaft", "create:cogwheel", "create:large_cogwheel"];
    lists
        .iter()
        .zip(bare)
        .find(|(list, _)| list.iter().any(|(id, _)| *id == block))
        .map(|(_, bare)| vec![bare])
}

/// Every block with a cost of its own.
fn priced() -> Vec<&'static str> {
    [k::ENCASED_SHAFTS, k::TRUSS_SHAFT, k::ENCASED_COGWHEELS, k::ENCASED_LARGE_COGWHEELS]
        .into_iter()
        .flatten()
        .map(|(id, _)| *id)
        .chain([k::GIRDER_SHAFT, crate::fluids::INDUSTRIAL_TRUSS_PIPE])
        .collect()
}

pub fn register(_r: &mut dyn Registrar) {
    #[cfg(not(test))]
    for block in priced() {
        use create::api::schematics::{ItemRequirement, register_item_requirement};
        let _ = register_item_requirement(block, |q| {
            let items = cost(q.block)?.into_iter().map(|id| (id.to_owned(), 1));
            Some(ItemRequirement::Items(items.collect()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_encased_block_costs_what_is_inside() {
        assert_eq!(cost("bits_n_bobs:industrial_truss_shaft"), Some(vec!["create:shaft"]));
        assert_eq!(cost("bits_n_bobs:weathered_iron_encased_cogwheel"), Some(vec!["create:cogwheel"]));
        assert_eq!(
            cost("bits_n_bobs:industrial_iron_encased_large_cogwheel"),
            Some(vec!["create:large_cogwheel"])
        );
        assert_eq!(
            cost("bits_n_bobs:brass_encased_large_flanged_cogwheel"),
            Some(vec!["bits_n_bobs:large_flanged_cogwheel"])
        );
        assert_eq!(cost(k::GIRDER_SHAFT), Some(vec!["create:shaft", k::GIRDER]));
        assert_eq!(cost("bits_n_bobs:red_chair"), None);
    }

    #[test]
    fn every_kinetic_block_without_an_item_has_a_cost() {
        let blocks = priced();
        for file in std::fs::read_dir("data/bits_n_bobs/sunrise/block").unwrap() {
            let path = file.unwrap().path();
            let json: mod_api::serde_json::Value =
                mod_api::serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let id = format!("bits_n_bobs:{}", path.file_stem().unwrap().to_string_lossy());
            if json["item"] == false && (id.contains("shaft") || id.contains("pipe")) {
                assert!(blocks.contains(&id.as_str()), "{id} can't be printed");
            }
        }
        for block in blocks {
            assert!(cost(block).is_some(), "{block}");
        }
    }
}
