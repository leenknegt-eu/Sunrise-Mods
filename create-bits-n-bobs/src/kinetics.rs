//! The kinetic blocks that are Create's own in another skin (`create::api::blocks::acts_as`):
//! encased shafts, encased cogwheels and the truss shaft; and the gigantic cogwheel's centre,
//! a kinetic shaft on its axis (`create::api::kinetics::register_part`).
//!
//! The flanged cogwheels act as plain cogwheels: the chain drive that hangs off them is not
//! ported (see the README), so they are cogwheels that a chain cannot attach to yet.

use mod_api::{
    BlockPart, BlockState, Direction, LevelSide, PlacementSource, Registrar, StateForPlacementEvent,
};

pub const CHAIN_PULLEY: &str = "bits_n_bobs:chain_pulley";

pub const GIGANTIC_COGWHEEL: &str = "bits_n_bobs:gigantic_cogwheel";

/// The rotation axis of a gigantic cogwheel from its `axis` state
/// (`GiganticCogwheelBlock.getRotationAxis`); y is the state's default.
pub fn gigantic_axis(axis: Option<&str>) -> &'static str {
    match axis {
        Some("x") => "x",
        Some("z") => "z",
        _ => "y",
    }
}

/// The faces with a shaft end on a gigantic cogwheel on `axis`: the two along it
/// (`GiganticCogwheelBlock.hasShaftTowards`).
pub fn gigantic_shafts(axis: &str) -> [bool; 6] {
    let along = match axis {
        "x" => 0,
        "z" => 2,
        _ => 1,
    };
    let mut shafts = [false; 6];
    for (i, d) in Direction::ALL.into_iter().enumerate() {
        shafts[i] = crate::display::axis_of(d) == along;
    }
    shafts
}

/// The horizontal axis a chain pulley placed on `face` by a placer looking `yaw` takes
/// (`PulleyBlock.getStateForPlacement`): the clicked face's when it is horizontal, else the
/// placer's horizontal facing axis.
pub fn pulley_axis(face: Direction, yaw: f32) -> &'static str {
    let axis = if crate::display::axis_of(face) != 1 {
        crate::display::axis_of(face)
    } else {
        // `Direction.fromYRot`: 0 south, 90 west, 180 north, 270 east; x for west/east.
        let yaw = yaw.rem_euclid(360.0);
        if (45.0..135.0).contains(&yaw) || (225.0..315.0).contains(&yaw) { 0 } else { 2 }
    };
    if axis == 0 { "x" } else { "z" }
}

struct ChainPulleyPart;

#[mod_api::sunrise_part]
impl BlockPart for ChainPulleyPart {
    /// `PulleyBlock.getStateForPlacement`: only the horizontal axis is a state.
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let host = match level {
            LevelSide::Server(host) => host,
            LevelSide::Client(host) => host,
        };
        if host.state_block(event.state)? != CHAIN_PULLEY {
            return None;
        }
        let yaw = match event.context.source {
            PlacementSource::Player { yaw, .. } => yaw,
            PlacementSource::Directional { direction } => {
                // The horizontal axis of the direction, facing south for a vertical one.
                let n = direction.normal();
                if n[0] != 0 { 90.0 } else { 0.0 }
            }
            _ => return None,
        };
        let axis = pulley_axis(event.context.face, yaw);
        event.state.with(&host.block_states(), "axis", axis).ok().map(Some)
    }
}

/// `(block id, the Create block it acts as)` for blocks sharing one block entity type.
pub const ENCASED_SHAFTS: &[(&str, &str)] = &[
    ("bits_n_bobs:industrial_iron_encased_shaft", "create:andesite_encased_shaft"),
    ("bits_n_bobs:weathered_iron_encased_shaft", "create:andesite_encased_shaft"),
];

pub const ENCASED_COGWHEELS: &[(&str, &str)] = &[
    ("bits_n_bobs:industrial_iron_encased_cogwheel", "create:andesite_encased_cogwheel"),
    ("bits_n_bobs:weathered_iron_encased_cogwheel", "create:andesite_encased_cogwheel"),
    ("bits_n_bobs:andesite_encased_flanged_cogwheel", "create:andesite_encased_cogwheel"),
    ("bits_n_bobs:brass_encased_flanged_cogwheel", "create:andesite_encased_cogwheel"),
    ("bits_n_bobs:industrial_iron_encased_flanged_cogwheel", "create:andesite_encased_cogwheel"),
    ("bits_n_bobs:weathered_iron_encased_flanged_cogwheel", "create:andesite_encased_cogwheel"),
];

pub const ENCASED_LARGE_COGWHEELS: &[(&str, &str)] = &[
    ("bits_n_bobs:industrial_iron_encased_large_cogwheel", "create:andesite_encased_large_cogwheel"),
    ("bits_n_bobs:weathered_iron_encased_large_cogwheel", "create:andesite_encased_large_cogwheel"),
    ("bits_n_bobs:andesite_encased_large_flanged_cogwheel", "create:andesite_encased_large_cogwheel"),
    ("bits_n_bobs:brass_encased_large_flanged_cogwheel", "create:andesite_encased_large_cogwheel"),
    ("bits_n_bobs:industrial_iron_encased_large_flanged_cogwheel", "create:andesite_encased_large_cogwheel"),
    ("bits_n_bobs:weathered_iron_encased_large_flanged_cogwheel", "create:andesite_encased_large_cogwheel"),
];

pub const FLANGED_COGWHEELS: &[(&str, &str)] = &[
    ("bits_n_bobs:small_flanged_cogwheel", "create:cogwheel"),
    ("bits_n_bobs:large_flanged_cogwheel", "create:large_cogwheel"),
];

pub const TRUSS_SHAFT: &[(&str, &str)] = &[
    // The truss is a casing around Create's shaft, as Create's encased shaft is.
    ("bits_n_bobs:industrial_truss_shaft", "create:andesite_encased_shaft"),
];

pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    {
        // One block entity type per Create shape; each block in a group acts as the same Create
        // block. A refusal leaves the block a plain block, and the game's log says why.
        let groups: &[(&str, &[(&str, &str)])] = &[
            ("encased_shaft", ENCASED_SHAFTS),
            ("encased_cogwheel", ENCASED_COGWHEELS),
            ("encased_large_cogwheel", ENCASED_LARGE_COGWHEELS),
            ("flanged_cogwheel", FLANGED_COGWHEELS),
            ("truss_shaft", TRUSS_SHAFT),
        ];
        for (type_name, entries) in groups {
            let ids: Vec<&str> = entries.iter().map(|(id, _)| *id).collect();
            let kind = r.block_entity_type(type_name).blocks(&ids).build();
            for (id, create_block) in *entries {
                let _ = create::api::blocks::acts_as(r, id, &kind, create_block);
            }
        }
        // The gigantic cogwheel's centre is a shaft on its axis: shaft ends on the two faces
        // along it and no cog (`GiganticCogwheelBlock.hasShaftTowards`, `getRotationAxis`). Its
        // 5:1 drive of small cogwheels three blocks out is not a face ratio: it links blocks
        // that are not neighbours (`propagateRotationTo` + `addPropagationLocations`), which
        // `create::api` does not expose. The satellite multiblock and the material block entity
        // are unported too.
        let gigantic = r
            .block_entity_type("gigantic_cogwheel")
            .blocks(&[GIGANTIC_COGWHEEL])
            .build();
        let _ = create::api::kinetics::register_part(r, GIGANTIC_COGWHEEL, &gigantic, |q| {
            use create::api::kinetics::{Axis, KineticPart};
            let axis = gigantic_axis(q.property("axis"));
            let mut part = KineticPart::shaft(match axis {
                "x" => Axis::X,
                "z" => Axis::Z,
                _ => Axis::Y,
            });
            part.shafts = gigantic_shafts(axis);
            Some(part)
        });
    }
    #[cfg(test)]
    {
        let _ = r;
    }
    let key = r.block_key(CHAIN_PULLEY);
    r.block_part(key, ChainPulleyPart);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_acts_as_target_is_one_create_supports() {
        let supported = [
            "create:andesite_encased_shaft",
            "create:andesite_encased_cogwheel",
            "create:andesite_encased_large_cogwheel",
            "create:cogwheel",
            "create:large_cogwheel",
        ];
        for (id, create_block) in ENCASED_SHAFTS
            .iter()
            .chain(ENCASED_COGWHEELS)
            .chain(ENCASED_LARGE_COGWHEELS)
            .chain(FLANGED_COGWHEELS)
            .chain(TRUSS_SHAFT)
        {
            assert!(id.starts_with("bits_n_bobs:"), "{id}");
            assert!(supported.contains(create_block), "{id} -> {create_block}");
        }
    }

    #[test]
    fn no_block_acts_as_twice() {
        let mut seen = std::collections::BTreeSet::new();
        for (id, _) in ENCASED_SHAFTS
            .iter()
            .chain(ENCASED_COGWHEELS)
            .chain(ENCASED_LARGE_COGWHEELS)
            .chain(FLANGED_COGWHEELS)
            .chain(TRUSS_SHAFT)
        {
            assert!(seen.insert(*id), "{id} twice");
        }
    }

    #[test]
    fn a_pulley_takes_a_horizontal_axis() {
        // Clicking a horizontal face keeps it.
        assert_eq!(pulley_axis(Direction::North, 0.0), "z");
        assert_eq!(pulley_axis(Direction::East, 0.0), "x");
        // Clicking up or down takes the look's horizontal axis: yaw 0 looks south (z).
        assert_eq!(pulley_axis(Direction::Up, 0.0), "z");
        assert_eq!(pulley_axis(Direction::Down, 90.0), "x");
        assert_eq!(pulley_axis(Direction::Up, 180.0), "z");
        assert_eq!(pulley_axis(Direction::Up, 270.0), "x");
        // Wraps around.
        assert_eq!(pulley_axis(Direction::Up, -90.0), "x");
        assert_eq!(pulley_axis(Direction::Up, 450.0), "x");
    }

    #[test]
    fn seventeen_blocks_act_as_creates() {
        // The number the README states.
        let n = ENCASED_SHAFTS.len()
            + ENCASED_COGWHEELS.len()
            + ENCASED_LARGE_COGWHEELS.len()
            + FLANGED_COGWHEELS.len()
            + TRUSS_SHAFT.len();
        assert_eq!(n, 17);
    }

    #[test]
    fn flanged_cogwheels_keep_their_sizes() {
        assert_eq!(FLANGED_COGWHEELS[0], ("bits_n_bobs:small_flanged_cogwheel", "create:cogwheel"));
        assert_eq!(FLANGED_COGWHEELS[1], ("bits_n_bobs:large_flanged_cogwheel", "create:large_cogwheel"));
    }

    #[test]
    fn a_gigantic_cogwheel_turns_on_its_state_axis() {
        assert_eq!(GIGANTIC_COGWHEEL, "bits_n_bobs:gigantic_cogwheel");
        assert_eq!(gigantic_axis(Some("x")), "x");
        assert_eq!(gigantic_axis(Some("y")), "y");
        assert_eq!(gigantic_axis(Some("z")), "z");
        // The axis property's default, and anything unreadable.
        assert_eq!(gigantic_axis(None), "y");
        assert_eq!(gigantic_axis(Some("?")), "y");
    }

    #[test]
    fn a_gigantic_cogwheel_has_shaft_ends_only_along_its_axis() {
        // Directions in vanilla order: Down, Up, North, South, West, East.
        assert_eq!(gigantic_shafts("x"), [false, false, false, false, true, true]);
        assert_eq!(gigantic_shafts("y"), [true, true, false, false, false, false]);
        assert_eq!(gigantic_shafts("z"), [false, false, true, true, false, false]);
        // An unreadable axis is y's, as the blockstate default is.
        assert_eq!(gigantic_shafts("?"), gigantic_shafts("y"));
    }
}
