//! The casing variants of Create's machines act as Create's own blocks
//! (`create::api::blocks::acts_as`): upstream's machine casings extend Create's machine block
//! and block entity classes, so their behaviour is Create's block entity logic.
//!
//! Each Create block gets one block entity type of the port's, shared by its casing variants.
//! The slicer casings are Slice & Dice's machine, not Create's, and stay plain blocks.

use mod_api::Registrar;

/// `<create block> <family suffix> <block id>` a line, the casing variants of each of
/// Create's machines.
const MACHINES: &str = include_str!("machines.txt");

/// Create's machines whose casings' items upstream tags `#create:contraption_controlled`
/// (`EncasedBlocks`: deployers, portable storage and fluid interfaces, harvesters, ploughs,
/// rollers, saws and drills), so contraption controls take them as their filter.
const CONTROLLED: [&str; 8] = [
    "create:deployer",
    "create:portable_storage_interface",
    "create:portable_fluid_interface",
    "create:mechanical_harvester",
    "create:mechanical_plough",
    "create:mechanical_roller",
    "create:mechanical_saw",
    "create:mechanical_drill",
];

/// The casing items contraption controls take as their filter (each casing's block item has
/// its block's id).
pub fn controlled_items() -> impl Iterator<Item = &'static str> {
    MACHINES.lines().filter_map(|line| {
        let mut parts = line.splitn(3, ' ');
        let (create_block, _, id) = (parts.next()?, parts.next()?, parts.next()?);
        CONTROLLED.contains(&create_block).then_some(id)
    })
}

/// What Create's wrench makes of a pipe instead of Create's own: a cased pipe of the port's
/// comes out as that pipe (`EncasedCustomPipeBlock`), and its plain and glass pipes turn into
/// each other (`CustomFluidPipeBlock`, `CustomGlassFluidPipeBlock`). A cased `create:fluid_pipe`
/// comes out as Create's.
pub fn replacement(create_block: &str, id: &str) -> Option<String> {
    let name = id.strip_prefix("createcasing:")?;
    let metal = |suffix: &str| name.strip_suffix(suffix);
    match create_block {
        "create:encased_fluid_pipe" => {
            let (_, pipe) = name.split_once("_encased_")?;
            (pipe != "fluid_pipe").then(|| format!("createcasing:{pipe}"))
        }
        "create:fluid_pipe" => Some(format!("createcasing:{}_glass_fluid_pipe", metal("_fluid_pipe")?)),
        "create:glass_fluid_pipe" => {
            Some(format!("createcasing:{}_fluid_pipe", metal("_glass_fluid_pipe")?))
        }
        _ => None,
    }
}

pub fn register(r: &mut dyn Registrar) {
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in MACHINES.lines() {
        let mut parts = line.splitn(3, ' ');
        let (Some(create_block), Some(_), Some(id)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        match groups.iter_mut().find(|(b, _)| *b == create_block) {
            Some((_, ids)) => ids.push(id),
            None => groups.push((create_block, vec![id])),
        }
    }
    #[cfg(not(test))]
    for (create_block, ids) in &groups {
        let type_name = create_block.trim_start_matches("create:");
        let kind = r.block_entity_type(type_name).blocks(ids).build();
        for id in ids {
            // A refusal leaves the block a plain block; the game's log says why.
            use create::api::blocks::{AliasOptions, acts_as_with};
            let mut options = AliasOptions::new();
            if let Some(block) = replacement(create_block, id) {
                options = options.with_replacement(block);
            }
            let _ = acts_as_with(r, id, &kind, create_block, options);
        }
    }
    // Contraption controls turn an actor off by its block's own item, so opt the casings' items
    // in, as upstream's tag does (a mod can't add to `#create:contraption_controlled` here).
    #[cfg(not(test))]
    for item in controlled_items() {
        let _ = create::api::contraptions::controlled(r, item);
    }
    #[cfg(test)]
    {
        let _ = r;
        let _ = &groups;
    }
}

#[cfg(test)]
mod tests {
    use super::{MACHINES, controlled_items, replacement};
    use std::collections::BTreeMap;

    /// A casing that keeps the port's own block instead of acting as Create's.
    fn kept(name: &str) -> bool {
        name.ends_with("_slicer") || name.ends_with("_tank")
    }

    /// Create's state properties for each block acted as, from create-sunrise's block data.
    /// `acts_as` checks at world open that the block has all of them and takes each value;
    /// a missing one makes the block act as nothing.
    const CREATE_PROPERTIES: &[(&str, &[&str])] = &[
        ("create:chain_conveyor", &[]),
        ("create:deployer", &["axis_along_first", "facing"]),
        ("create:depot", &[]),
        ("create:encased_fan", &["facing"]),
        ("create:encased_fluid_pipe", &["down", "east", "north", "south", "up", "west"]),
        (
            "create:fluid_pipe",
            &["down", "east", "north", "south", "up", "waterlogged", "west"],
        ),
        ("create:fluid_valve", &["axis_along_first", "enabled", "facing"]),
        ("create:glass_fluid_pipe", &["alt", "axis"]),
        ("create:hose_pulley", &["facing"]),
        ("create:item_drain", &[]),
        ("create:mechanical_drill", &["facing", "waterlogged"]),
        ("create:mechanical_harvester", &["facing", "waterlogged"]),
        ("create:mechanical_mixer", &[]),
        ("create:mechanical_plough", &["facing", "waterlogged"]),
        ("create:mechanical_press", &["facing"]),
        ("create:mechanical_pump", &["facing", "waterlogged"]),
        ("create:mechanical_roller", &["facing", "waterlogged"]),
        ("create:mechanical_saw", &["axis_along_first", "facing", "flipped"]),
        ("create:portable_fluid_interface", &["facing"]),
        ("create:portable_storage_interface", &["facing"]),
        ("create:smart_fluid_pipe", &["face", "facing"]),
        ("create:spout", &[]),
        ("create:steam_engine", &["face", "facing", "waterlogged"]),
        ("create:steam_whistle", &["facing", "powered", "size", "wall"]),
    ];

    /// Each casing has every state property of the Create block it acts as.
    #[test]
    fn every_machine_casing_has_creates_state_properties() {
        for line in MACHINES.lines() {
            let mut parts = line.splitn(3, ' ');
            let (Some(create_block), Some(_), Some(id)) =
                (parts.next(), parts.next(), parts.next())
            else {
                panic!("{line} is not a triple");
            };
            let (_, required) = CREATE_PROPERTIES
                .iter()
                .find(|(b, _)| *b == create_block)
                .unwrap_or_else(|| panic!("no property table for {create_block}"));
            let path = format!(
                "data/createcasing/sunrise/block/{}.json",
                id.trim_start_matches("createcasing:")
            );
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            if required.is_empty() {
                continue;
            }
            let start = text
                .find("\"state_properties\"")
                .unwrap_or_else(|| panic!("{path} declares no state properties"));
            let declared = &text[start..];
            let declared = &declared[..declared
                .find("\"default_state\"")
                .or_else(|| declared.find("\"shapes\""))
                .unwrap_or(declared.len())];
            for required in *required {
                assert!(
                    declared.contains(&format!("\"{required}\"")),
                    "{id} has no `{required}` property, which {create_block} writes"
                );
            }
        }
    }

    /// Every machine casing the mod declares is listed (a new variant must be added), every
    /// listed block is declared, and no block is listed twice.
    #[test]
    fn every_machine_casing_is_listed() {
        let declared: Vec<String> = std::fs::read_dir("data/createcasing/sunrise/block")
            .expect("the block data")
            .filter_map(|e| {
                let name = e.ok()?.file_name().into_string().ok()?;
                Some(name.strip_suffix(".json")?.to_owned())
            })
            .collect();
        let listed: Vec<&str> = MACHINES
            .lines()
            .filter_map(|l| l.splitn(3, ' ').nth(2))
            .collect();
        let families: Vec<&str> = MACHINES
            .lines()
            .filter_map(|l| l.splitn(3, ' ').nth(1))
            .collect();
        let missing: Vec<String> = declared
            .iter()
            .filter(|name| !kept(name))
            .filter(|name| families.iter().any(|suffix| name.ends_with(suffix)))
            .map(|name| format!("createcasing:{name}"))
            .filter(|id| !listed.contains(&id.as_str()))
            .collect();
        assert_eq!(missing, Vec::<String>::new(), "machine casings not listed");
        for id in &listed {
            let name = id.trim_start_matches("createcasing:");
            assert!(declared.iter().any(|d| d == name), "{id} is not declared");
        }
        let mut by_block: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for line in MACHINES.lines() {
            let mut parts = line.splitn(3, ' ');
            let (Some(create_block), Some(_), Some(id)) = (parts.next(), parts.next(), parts.next())
            else {
                panic!("{line} is not a triple");
            };
            by_block.entry(create_block).or_default().push(id);
        }
        let mut seen = Vec::new();
        for ids in by_block.values() {
            for id in ids {
                assert!(!seen.contains(id), "{id} is listed twice");
                seen.push(*id);
            }
        }
    }

    /// The wrench leaves the port's own pipes, each a declared block, and Create's only where
    /// Create's was cased.
    #[test]
    fn the_wrench_keeps_a_pipes_own_metal() {
        let mut own = 0;
        for line in MACHINES.lines() {
            let parts: Vec<&str> = line.splitn(3, ' ').collect();
            let Some(block) = replacement(parts[0], parts[2]) else {
                let pipe = parts[2].ends_with("fluid_pipe") && !parts[2].contains("_smart_");
                assert!(!pipe || parts[1] == "_encased_fluid_pipe", "{line}");
                continue;
            };
            own += 1;
            let name = block.strip_prefix("createcasing:").expect("one of the port's");
            let file = format!("data/createcasing/sunrise/block/{name}.json");
            assert!(std::path::Path::new(&file).is_file(), "{line}: {block}");
        }
        assert_eq!(own, 30 + 3 + 3);
        assert_eq!(
            replacement("create:encased_fluid_pipe", "createcasing:copper_encased_zinc_fluid_pipe")
                .as_deref(),
            Some("createcasing:zinc_fluid_pipe")
        );
    }

    /// The items opted into contraption controls are upstream's tagged casings, each a
    /// declared block with a block item.
    #[test]
    fn contraption_controlled_items_are_the_actor_casings_with_items() {
        let items: Vec<&str> = controlled_items().collect();
        // 9 each of deployers, storage interfaces, harvesters, ploughs, rollers, saws and
        // drills, and 3 fluid interfaces.
        assert_eq!(items.len(), 7 * 9 + 3);
        assert!(items.contains(&"createcasing:brass_mechanical_drill"));
        assert!(items.contains(&"createcasing:andesite_portable_fluid_interface"));
        assert!(!items.iter().any(|id| id.ends_with("_press") || id.ends_with("_depot")));
        for id in items {
            let path = format!(
                "data/createcasing/sunrise/block/{}.json",
                id.trim_start_matches("createcasing:")
            );
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert!(text.contains("\"item\": true"), "{id} has no block item");
        }
    }
}
