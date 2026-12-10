//! Thin `#[cfg(test)]`-safe wrapper around the `create::api::kinetics` calls this port
//! makes.
//!
//! Plain `cargo test --lib` builds the mod without linking the `create` native library
//! (only `cargo sunrise-mod` links it), so every call into `create::api` lives behind
//! `#[cfg(not(test))]` here. The pattern follows the repository's shared
//! `create_kinetics.rs`.

#[cfg(not(test))]
use mod_api::Direction;
use mod_api::{BlockEntityTypeKey, LevelRef, Registrar, ServerHost};

/// The block entity types that carry kinetic parts.
pub struct KineticKinds {
    pub entrance: BlockEntityTypeKey,
    pub accelerator: BlockEntityTypeKey,
    pub junction: BlockEntityTypeKey,
}

/// Signed RPM at `pos` (`KineticBlockEntity.getSpeed`).
#[cfg(not(test))]
pub fn speed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::speed(host, level, pos)
}

#[cfg(test)]
pub fn speed(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// The stress impact of the entrance and accelerator blocks (`entranceStressImpact`,
/// `acceleratorStressImpact`, both 4 by default).
pub const STRESS_IMPACT: f32 = 4.0;

/// The axis of a facing direction.
#[cfg(not(test))]
fn axis_of(direction: Direction) -> create::api::kinetics::Axis {
    use create::api::kinetics::Axis;
    match direction {
        Direction::East | Direction::West => Axis::X,
        Direction::Up | Direction::Down => Axis::Y,
        Direction::North | Direction::South => Axis::Z,
    }
}

/// Register the kinetic parts of the entrance, accelerator and junction.
#[cfg(not(test))]
fn facing_of(q: &create::api::kinetics::PartQuery<'_>) -> Direction {
    q.property("facing")
        .and_then(crate::math::direction_from_name)
        .unwrap_or(Direction::North)
}

#[cfg(not(test))]
pub fn register_parts(r: &mut dyn Registrar, kinds: &KineticKinds) {
    use create::api::kinetics::{Cog, KineticPart, register_part};

    // HyperEntranceBlock is an ICogWheel (small) on its facing axis and applies stress.
    let entrance = register_part(
        r,
        "create_hypertube:hypertube_entrance",
        &kinds.entrance,
        |q| {
            Some(
                KineticPart::shaft(axis_of(facing_of(q)))
                    .with_cog(Cog::Small)
                    .with_impact(STRESS_IMPACT),
            )
        },
    );
    if let Err(error) = entrance {
        log::error!("create_hypertube: entrance kinetic part refused: {error:?}");
    }

    // HyperAcceleratorBlock is also a small cogwheel.
    let accelerator = register_part(
        r,
        "create_hypertube:hypertube_accelerator",
        &kinds.accelerator,
        |q| {
            Some(
                KineticPart::shaft(axis_of(facing_of(q)))
                    .with_cog(Cog::Small)
                    .with_impact(STRESS_IMPACT),
            )
        },
    );
    if let Err(error) = accelerator {
        log::error!("create_hypertube: accelerator kinetic part refused: {error:?}");
    }

    // HyperJunctionBlock is a plain kinetic block on its facing axis.
    let junction = register_part(
        r,
        "create_hypertube:hypertube_junction",
        &kinds.junction,
        |q| Some(KineticPart::shaft(axis_of(facing_of(q))).with_impact(STRESS_IMPACT)),
    );
    if let Err(error) = junction {
        log::error!("create_hypertube: junction kinetic part refused: {error:?}");
    }
}

#[cfg(test)]
pub fn register_parts(_r: &mut dyn Registrar, kinds: &KineticKinds) {
    let _ = (kinds.entrance, kinds.accelerator, kinds.junction);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stress_matches_upstream_defaults() {
        assert_eq!(STRESS_IMPACT, 4.0);
    }
}
