//! Thin wrappers around the Create API calls the port makes, so that plain
//! `cargo test --lib` (which does not link Create) still builds.

#![allow(dead_code)]

/// Register the reactor output as a kinetic generating part.
#[cfg(not(test))]
pub fn register_output_kinetic_part(
    r: &mut dyn mod_api::Registrar,
    kind: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{self, Axis, KineticPart, PartQuery};
    fn part(q: &PartQuery<'_>) -> Option<KineticPart> {
        let axis = match q.property("facing") {
            Some("up") | Some("down") => Axis::Y,
            Some("east") | Some("west") => Axis::X,
            _ => Axis::Z,
        };
        let speed = match q.data.get(&"generatedSpeed".into()) {
            Some(mod_api::Tag::Int(n)) => *n as f32,
            Some(mod_api::Tag::Float(f)) => f32::from_bits(*f),
            _ => 0.0,
        };
        // `BlockStressValues.CAPACITIES.register(block, () -> 64000.0)`.
        Some(KineticPart::shaft(axis).generating(speed, 64000.0))
    }
    if let Err(e) = kinetics::register_part(
        r,
        crate::reactor::blocks::OUTPUT,
        kind,
        part,
    ) {
        log::error!("createnuclear: the reactor output was refused as a kinetic part: {e:?}");
    }
}

/// Test builds have no Create library.
#[cfg(test)]
pub fn register_output_kinetic_part(
    _r: &mut dyn mod_api::Registrar,
    _kind: &mod_api::BlockEntityTypeKey,
) {
}

/// Tell Create the output's generated speed changed.
#[cfg(not(test))]
pub fn refresh_output(
    host: &mut dyn mod_api::ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
) {
    create::api::kinetics::refresh(host, level, pos);
}

#[cfg(test)]
pub fn refresh_output(
    _host: &mut dyn mod_api::ServerHost,
    _level: mod_api::LevelRef,
    _pos: [i32; 3],
) {
}

/// Create's synchronized kinetic keys for a block entity update tag.
#[cfg(not(test))]
pub fn synced_keys(nbt: &mod_api::Compound) -> mod_api::Compound {
    create::api::kinetics::synced_keys(nbt)
}

#[cfg(test)]
pub fn synced_keys(_nbt: &mod_api::Compound) -> mod_api::Compound {
    mod_api::Compound::new()
}
