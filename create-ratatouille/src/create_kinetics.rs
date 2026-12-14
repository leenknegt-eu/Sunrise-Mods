//! Thin `#[cfg(test)]`-safe wrapper around `create::api::kinetics`.
//!
//! Plain `cargo test --lib` builds a mod without linking the `create` native library (only
//! `cargo sunrise-mod` links it), so every call into `create::api::kinetics` lives behind
//! `#[cfg(not(test))]` here, with a stub for tests.

#![allow(dead_code)]

use mod_api::{BlockEntityTypeKey, LevelRef, Registrar, ServerHost};

/// A kinetic network's load (`create::api::kinetics::Stress`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkStress {
    pub applied: f32,
    pub capacity: f32,
    pub overstressed: bool,
}

/// `create::api::kinetics::speed`: signed RPM at `pos` (0 while overstressed or frozen).
#[cfg(not(test))]
pub fn speed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::speed(host, level, pos)
}

#[cfg(test)]
pub fn speed(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// `create::api::kinetics::stress`: the network's applied load, capacity and overstressed flag.
#[cfg(not(test))]
pub fn stress(level: LevelRef, pos: [i32; 3]) -> Option<NetworkStress> {
    create::api::kinetics::stress(level, pos).map(|s| NetworkStress {
        applied: s.applied,
        capacity: s.capacity,
        overstressed: s.overstressed,
    })
}

#[cfg(test)]
pub fn stress(_level: LevelRef, _pos: [i32; 3]) -> Option<NetworkStress> {
    None
}

/// Whether `facing` turns about the X axis: the thresher's rotation axis is the facing's
/// clockwise direction, so north and south (whose clockwise is east and west) turn about X.
pub fn turns_about_x(facing: &str) -> bool {
    matches!(facing, "north" | "south")
}

/// `create::api::kinetics::register_part` for the thresher: a shaft on its rotation axis
/// with a 4 SU/RPM impact (`ThresherBlockEntity#calculateStressApplied`).
#[cfg(not(test))]
pub fn register_thresher(r: &mut dyn Registrar, kind: &BlockEntityTypeKey) -> Result<(), String> {
    use create::api::kinetics::{Axis, KineticPart, PartQuery, register_part};

    fn part(query: &PartQuery<'_>) -> Option<KineticPart> {
        let facing = query.property("facing")?;
        let axis = if turns_about_x(facing) {
            Axis::X
        } else {
            Axis::Z
        };
        Some(KineticPart::shaft(axis).with_impact(4.0))
    }
    register_part(r, crate::blocks::thresher::ID, kind, part).map_err(|e| e.to_string())
}

#[cfg(test)]
pub fn register_thresher(_r: &mut dyn Registrar, _kind: &BlockEntityTypeKey) -> Result<(), String> {
    Ok(())
}

/// `create::api::kinetics::register_part` for the demolder: a shaft along its facing with an
/// 8 SU/RPM impact (`MechanicalDemolderBlockEntity#calculateStressApplied`).
#[cfg(not(test))]
pub fn register_demolder(r: &mut dyn Registrar, kind: &BlockEntityTypeKey) -> Result<(), String> {
    use create::api::kinetics::{Axis, KineticPart, PartQuery, register_part};

    fn part(query: &PartQuery<'_>) -> Option<KineticPart> {
        let facing = query.property("facing")?;
        let axis = if matches!(facing, "north" | "south") {
            Axis::Z
        } else {
            Axis::X
        };
        Some(KineticPart::shaft(axis).with_impact(8.0))
    }
    register_part(r, crate::blocks::demolder::ID, kind, part).map_err(|e| e.to_string())
}

#[cfg(test)]
pub fn register_demolder(_r: &mut dyn Registrar, _kind: &BlockEntityTypeKey) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_thresher_turns_across_its_facing() {
        assert!(turns_about_x("north"));
        assert!(turns_about_x("south"));
        assert!(!turns_about_x("east"));
        assert!(!turns_about_x("west"));
    }
}
