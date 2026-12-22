//! What a schematicannon pays for the cased blocks (`ISpecialBlockItemRequirement`): the block
//! inside, as the casing isn't given back by breaking one either.

/// Every kinetic block and machine casing, by kind.
const KINETICS: &str = include_str!("kinetic_blocks.txt");
const MACHINES: &str = include_str!("machines.txt");

/// The item a cased block costs, or none for one that costs its own.
///
/// A wooden cogwheel's casings cost Create's plain cogwheel: upstream's
/// `EncasedCustomCogwheelBlock` keeps `EncasedCogwheelBlock.getRequiredItems` as it is.
pub fn required(id: &str) -> Option<String> {
    let name = id.strip_prefix("createcasing:")?;
    if let Some(metal) = name.strip_suffix("_glass_fluid_pipe") {
        return (!metal.is_empty()).then(|| "create:fluid_pipe".to_owned());
    }
    let (_, inner) = name.split_once("_encased_")?;
    if inner.ends_with("large_cogwheel") {
        return Some("create:large_cogwheel".to_owned());
    }
    if inner.ends_with("cogwheel") {
        return Some("create:cogwheel".to_owned());
    }
    match inner {
        "shaft" | "fluid_pipe" => Some(format!("create:{inner}")),
        _ if inner.ends_with("_shaft") || inner.ends_with("_fluid_pipe") => {
            Some(format!("createcasing:{inner}"))
        }
        // An encased fan or chain drive is a machine of its own.
        _ => None,
    }
}

/// The blocks with a cost of their own.
fn priced() -> impl Iterator<Item = &'static str> {
    KINETICS
        .lines()
        .chain(MACHINES.lines())
        .filter_map(|line| line.rsplit(' ').next())
        .filter(|id| required(id).is_some())
}

pub fn register() {
    for id in priced() {
        #[cfg(not(test))]
        {
            use create::api::schematics::{ItemRequirement, register_item_requirement};
            // Refused only for an id outside the port's namespace, which the lists have none of.
            let _ = register_item_requirement(id, |q| {
                Some(ItemRequirement::Items(vec![(required(q.block)?, 1)]))
            });
        }
        #[cfg(test)]
        let _ = id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cased_blocks_cost_what_is_inside() {
        for (id, item) in [
            ("createcasing:copper_encased_shaft", "create:shaft"),
            ("createcasing:brass_encased_oak_shaft", "createcasing:oak_shaft"),
            ("createcasing:zinc_encased_cogwheel", "create:cogwheel"),
            ("createcasing:zinc_encased_oak_cogwheel", "create:cogwheel"),
            ("createcasing:zinc_encased_large_cogwheel", "create:large_cogwheel"),
            ("createcasing:brass_encased_oak_large_cogwheel", "create:large_cogwheel"),
            ("createcasing:brass_encased_fluid_pipe", "create:fluid_pipe"),
            ("createcasing:brass_encased_zinc_fluid_pipe", "createcasing:zinc_fluid_pipe"),
            ("createcasing:zinc_glass_fluid_pipe", "create:fluid_pipe"),
        ] {
            assert_eq!(required(id).as_deref(), Some(item), "{id}");
        }
        for id in [
            "createcasing:oak_shaft",
            "createcasing:brass_encased_fan",
            "createcasing:brass_encased_chain_drive",
            "createcasing:zinc_smart_fluid_pipe",
            "createcasing:brass_depot",
        ] {
            assert_eq!(required(id), None, "{id}");
        }
    }

    /// Every cost is a declared block of the port's or one of Create's, and none is a cased one.
    #[test]
    fn every_cost_can_be_paid() {
        let mut count = 0;
        for id in priced() {
            count += 1;
            let item = required(id).unwrap();
            assert!(!item.contains("_encased_"), "{id}: {item}");
            if let Some(name) = item.strip_prefix("createcasing:") {
                let file = format!("data/createcasing/sunrise/block/{name}.json");
                assert!(std::path::Path::new(&file).is_file(), "{id}: {item}");
            }
        }
        // 168 shafts, 296 cogwheels, 39 cased and 3 glass pipes.
        assert_eq!(count, 168 + 296 + 39 + 3);
    }
}
