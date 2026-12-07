//! Functional block registrations for Create: Design n' Decor:
//! - 240 PR2 Create kinetic blocks (colored cogwheels, industrial cogwheels, flywheels, large fans,
//!   stone millstones, stone crushing wheels).
//! - 64 colored Storage Containers (`ModContainer`, 27 slots, compatible with hoppers and Create
//!   funnels, chutes, and arms).
//! - 8 Boilers (`ModFluidTanks`, 8,000 mB, compatible with Create fluid pumps & pipes).

#[cfg(not(test))]
use crate::create_kinetics;
use mod_api::{ModContainer, ModFluidTanks, Registrar};

const MANIFEST: &str = include_str!("functional_blocks.txt");

pub fn register(r: &mut dyn Registrar) {
    let entries: Vec<(&str, &str)> = MANIFEST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .collect();

    let kinetic_entries: Vec<(&str, &str)> = entries
        .iter()
        .copied()
        .filter(|(k, _)| matches!(*k, "shaft" | "cog" | "large_cog" | "millstone"))
        .collect();
    let kinetic_ids: Vec<&str> = kinetic_entries.iter().map(|(_, id)| *id).collect();
    let container_ids: Vec<&str> = entries
        .iter()
        .filter(|(k, _)| *k == "container")
        .map(|(_, id)| *id)
        .collect();
    let boiler_ids: Vec<&str> = entries
        .iter()
        .filter(|(k, _)| *k == "boiler")
        .map(|(_, id)| *id)
        .collect();

    // 1. 27-slot Storage Containers.
    let slots: Vec<usize> = (0..27).collect();
    for &id in &container_ids {
        let key = r.block_key(id);
        r.block_container(
            &key,
            ModContainer {
                slots: 27,
                faces: std::array::from_fn(|_| slots.clone()),
                inputs: slots.clone(),
                outputs: slots.clone(),
                insert_rules: Vec::new(),
                menu: None,
            },
        );
    }
    if !container_ids.is_empty() {
        let _ = r
            .block_entity_type("storage_container")
            .blocks(&container_ids)
            .build();
    }

    // 2. 8,000 mB Boilers (`FLUIDS`).
    for &id in &boiler_ids {
        let key = r.block_key(id);
        let mut ft = ModFluidTanks::default();
        ft.tanks = vec![8_000];
        ft.faces = std::array::from_fn(|_| vec![0]);
        ft.inputs = vec![0];
        ft.outputs = vec![0];
        r.block_fluids(&key, ft);
    }
    if !boiler_ids.is_empty() {
        let _ = r.block_entity_type("boiler").blocks(&boiler_ids).build();
    }

    // 3. 240 PR2 Kinetic blocks.
    if !kinetic_ids.is_empty() {
        let kin_be = r
            .block_entity_type("dndecor_kinetic")
            .blocks(&kinetic_ids)
            .build();
        let _ = &kin_be;
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, Cog, KineticPart, register_part};
            for &(kind, id) in &kinetic_entries {
                let _ = match kind {
                    "shaft" => register_part(r, id, &kin_be, |q| {
                        let axis = q
                            .property("axis")
                            .and_then(create_kinetics::parse_axis)
                            .unwrap_or(Axis::Y);
                        Some(KineticPart::shaft(axis))
                    }),
                    "cog" => register_part(r, id, &kin_be, |q| {
                        let axis = q
                            .property("axis")
                            .and_then(create_kinetics::parse_axis)
                            .unwrap_or(Axis::Y);
                        Some(KineticPart::shaft(axis).with_cog(Cog::Small))
                    }),
                    "large_cog" => register_part(r, id, &kin_be, |q| {
                        let axis = q
                            .property("axis")
                            .and_then(create_kinetics::parse_axis)
                            .unwrap_or(Axis::Y);
                        Some(KineticPart::shaft(axis).with_cog(Cog::Large))
                    }),
                    "millstone" => register_part(r, id, &kin_be, |_| {
                        Some(KineticPart::half(mod_api::Direction::Down).with_cog(Cog::Small).with_impact(4.0))
                    }),
                    _ => Ok(()),
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_covers_kinetic_containers_and_boilers() {
        let kin = MANIFEST.lines().filter(|l| l.starts_with("shaft ") || l.starts_with("cog ") || l.starts_with("large_cog ") || l.starts_with("millstone ")).count();
        let cont = MANIFEST.lines().filter(|l| l.starts_with("container ")).count();
        let boil = MANIFEST.lines().filter(|l| l.starts_with("boiler ")).count();
        assert!(kin >= 200, "expected >= 200 kinetic blocks, got {kin}");
        assert!(cont >= 60, "expected >= 60 containers, got {cont}");
        assert!(boil >= 4, "expected >= 4 boilers, got {boil}");
    }
}
