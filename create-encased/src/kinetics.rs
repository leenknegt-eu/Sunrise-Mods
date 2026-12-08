//! PR2 Create kinetic parts for Create Encased blocks (including valve handles, chain drives,
//! adjustable chain gearshifts, automatic clutches, configurable gearboxes, encased cogwheels),
//! plus `FLUIDS` (`ModFluidTanks`) for its 3 encased fluid tanks (`andesite`, `brass`, `zinc`).

use crate::create_kinetics;
#[cfg(not(test))]
use crate::engine::{chain_drive_faces, chain_gearshift_modifier, valve_rpm};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, Compound,
    HostBlockStates, ModFluidTanks, Registrar, Tag,
};

const KINETIC_LIST: &str = include_str!("kinetic_blocks.txt");

pub(crate) const FLUID_TANKS: [&str; 3] = [
    "createcasing:andesite_fluid_tank",
    "createcasing:brass_fluid_tank",
    "createcasing:zinc_fluid_tank",
];

struct RedstoneKineticPart;

#[mod_api::sunrise_part]
impl BlockPart for RedstoneKineticPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for RedstoneKineticPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let Some(id) = state.block().id(&*host).map(str::to_owned) else {
            return;
        };

        // 1. Valve handles: count down SpinTicks and refresh kinetics when returning to rest.
        if id.ends_with("_valve_handle") {
            let Some(be) = host.block_entity(level, pos) else {
                return;
            };
            let ticks = match be.data(&*host).and_then(|d| d.get(&"SpinTicks".into()).cloned()) {
                Some(Tag::Int(t)) if t > 0 => t,
                _ => return,
            };
            let next_ticks = ticks - 1;
            let _ = be.merge_data(host, Compound::from([("SpinTicks".into(), Tag::Int(next_ticks))]));
            if next_ticks == 0 {
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        // 2. Adjustable chain gearshifts: track 0..=15 redstone signal + `powered` property.
        if id.ends_with("_adjustable_chain_gearshift") {
            let sig = level.best_neighbor_signal(&*host, pos).unwrap_or(0).clamp(0, 15);
            let want_powered = if sig > 0 { "true" } else { "false" };
            let next = {
                let facts = host.block_states();
                if state.property(&facts, "powered").ok().flatten() != Some(want_powered) {
                    state.with(&facts, "powered", want_powered).ok()
                } else {
                    None
                }
            };
            let mut changed = false;
            if let Some(u) = next {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
                changed = true;
            }
            if let Some(be) = host.block_entity(level, pos) {
                let old_sig = match be.data(&*host).and_then(|d| d.get(&"Signal".into()).cloned()) {
                    Some(Tag::Int(s)) => s,
                    _ => -1,
                };
                if old_sig != sig {
                    let _ = be.merge_data(host, Compound::from([("Signal".into(), Tag::Int(sig))]));
                    changed = true;
                }
            }
            if changed {
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        // 3. Automatic clutches: active when receiving a redstone signal.
        if id.ends_with("_automatic_clutch") {
            let sig = level.has_neighbor_signal(&*host, pos);
            let want = if sig { "true" } else { "false" };
            let next = {
                let facts = host.block_states();
                if state.property(&facts, "active").ok().flatten() != Some(want) {
                    state.with(&facts, "active", want).ok()
                } else {
                    None
                }
            };
            if let Some(u) = next {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        // 4. Standard clutches & gearshifts: powered when receiving a redstone signal.
        if id.ends_with("_clutch") || id.ends_with("_gearshift") {
            let sig = level.has_neighbor_signal(&*host, pos);
            let want = if sig { "true" } else { "false" };
            let next = {
                let facts = host.block_states();
                if state.property(&facts, "powered").ok().flatten() != Some(want) {
                    state.with(&facts, "powered", want).ok()
                } else {
                    None
                }
            };
            if let Some(u) = next {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
                let _ = create_kinetics::refresh(host, level, pos);
            }
        }
    }
}

fn is_ticked_kinetic(kind: &str) -> bool {
    matches!(
        kind,
        "clutch" | "gearshift" | "auto_clutch" | "chain_gearshift" | "valve_handle"
    )
}

pub fn register(r: &mut dyn Registrar) {
    let entries: Vec<(&str, &str)> = KINETIC_LIST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .collect();
    let redstone_blocks: Vec<&str> = entries
        .iter()
        .filter(|(kind, _)| is_ticked_kinetic(kind))
        .map(|(_, id)| *id)
        .collect();
    let passive_blocks: Vec<&str> = entries
        .iter()
        .filter(|(kind, _)| !is_ticked_kinetic(kind))
        .map(|(_, id)| *id)
        .collect();

    let passive_be = r
        .block_entity_type("encased_kinetic")
        .blocks(&passive_blocks)
        .build();
    let redstone_be = r
        .block_entity_type("encased_redstone_kinetic")
        .blocks(&redstone_blocks)
        .build();
    let _ = r.block_entity_part(&redstone_be, RedstoneKineticPart);
    let _ = &passive_be;

    for id in FLUID_TANKS {
        let key = r.block_key(id);
        let mut ft = ModFluidTanks::default();
        ft.tanks = vec![8_000];
        ft.faces = std::array::from_fn(|_| vec![0]);
        ft.inputs = vec![0];
        ft.outputs = vec![0];
        r.block_fluids(&key, ft);
    }
    let _ = r
        .block_entity_type("encased_fluid_tank")
        .blocks(&FLUID_TANKS)
        .build();

    #[cfg(not(test))]
    register_parts(r, &entries, &passive_be, &redstone_be);
}

#[cfg(not(test))]
fn register_parts(
    r: &mut dyn Registrar,
    entries: &[(&str, &str)],
    passive_be: &mod_api::BlockEntityTypeKey,
    redstone_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, Cog, KineticPart, PartQuery, Rotation, register_part};

    fn encased_cog_part(q: &PartQuery<'_>, cog: Cog) -> Option<KineticPart> {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let mut p = KineticPart::shaft(axis).with_cog(cog);
        let top = q.property("top_shaft") == Some("true");
        let bot = q.property("bottom_shaft") == Some("true");
        p.shafts = [false; 6];
        match axis {
            Axis::X => {
                p.shafts[mod_api::Direction::West as usize] = bot;
                p.shafts[mod_api::Direction::East as usize] = top;
            }
            Axis::Y => {
                p.shafts[mod_api::Direction::Down as usize] = bot;
                p.shafts[mod_api::Direction::Up as usize] = top;
            }
            Axis::Z => {
                p.shafts[mod_api::Direction::North as usize] = bot;
                p.shafts[mod_api::Direction::South as usize] = top;
            }
        }
        Some(p)
    }

    fn chain_part(q: &PartQuery<'_>, signal: i32) -> Option<KineticPart> {
        let axis_str = q.property("axis").unwrap_or("y");
        let axis = create_kinetics::parse_axis(axis_str).unwrap_or(Axis::Y);
        let part = q.property("part").unwrap_or("none");
        let along_first = q.property("axis_along_first") == Some("true");
        let mut p = KineticPart::shaft(axis);
        p.shafts = chain_drive_faces(axis_str, part, along_first);
        if part != "none" && signal > 0 {
            p = p.with_rotation(Rotation::Split(chain_gearshift_modifier(signal)));
        }
        Some(p)
    }

    for &(kind, block_id) in entries {
        let be = if is_ticked_kinetic(kind) {
            redstone_be
        } else {
            passive_be
        };
        let _ = match kind {
            "shaft" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis))
            }),
            "cog" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis).with_cog(Cog::Small))
            }),
            "large_cog" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::shaft(axis).with_cog(Cog::Large))
            }),
            "encased_cog" => {
                register_part(r, block_id, be, |q| encased_cog_part(q, Cog::Small))
            }
            "encased_large_cog" => {
                register_part(r, block_id, be, |q| encased_cog_part(q, Cog::Large))
            }
            "gearbox" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                Some(KineticPart::gearbox(axis))
            }),
            "configurable_gearbox" => register_part(r, block_id, be, |q| {
                let mut p = KineticPart::gearbox(Axis::Y);
                p.shafts = [
                    q.property("down") == Some("true"),
                    q.property("up") == Some("true"),
                    q.property("north") == Some("true"),
                    q.property("south") == Some("true"),
                    q.property("west") == Some("true"),
                    q.property("east") == Some("true"),
                ];
                Some(p)
            }),
            "clutch" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let powered = q.property("powered") == Some("true");
                let rot = if powered {
                    Rotation::Split(0.0)
                } else {
                    Rotation::Straight
                };
                Some(KineticPart::shaft(axis).with_rotation(rot))
            }),
            "auto_clutch" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let active = q.property("active") == Some("true");
                let rot = if active {
                    Rotation::Straight
                } else {
                    Rotation::Split(0.0)
                };
                Some(KineticPart::shaft(axis).with_rotation(rot))
            }),
            "gearshift" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let powered = q.property("powered") == Some("true");
                let rot = if powered {
                    Rotation::Split(-1.0)
                } else {
                    Rotation::Straight
                };
                Some(KineticPart::shaft(axis).with_rotation(rot))
            }),
            "chain_drive" => register_part(r, block_id, be, |q| chain_part(q, 0)),
            "chain_gearshift" => register_part(r, block_id, be, |q| {
                let signal = match q.data.get(&"Signal".into()) {
                    Some(Tag::Int(s)) => *s,
                    _ if q.property("powered") == Some("true") => 15,
                    _ => 0,
                };
                chain_part(q, signal)
            }),
            "valve_handle" => register_part(r, block_id, be, |q| {
                let face = q
                    .property("facing")
                    .and_then(create_kinetics::parse_direction)
                    .unwrap_or(mod_api::Direction::Up);
                let spin_ticks = match q.data.get(&"SpinTicks".into()) {
                    Some(Tag::Int(t)) => *t,
                    _ => 0,
                };
                let spin_dir = match q.data.get(&"SpinDir".into()) {
                    Some(Tag::Int(d)) => *d,
                    _ => 1,
                };
                let part = KineticPart::half(create_kinetics::opposite(face));
                if spin_ticks > 0 {
                    Some(part.generating(valve_rpm(spin_ticks, spin_dir, face), 8.0))
                } else {
                    Some(part)
                }
            }),
            _ => Ok(()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinetic_manifest_has_all_expected_blocks_including_valves_and_chains() {
        let entries: Vec<(&str, &str)> = KINETIC_LIST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .collect();
        assert!(entries.len() >= 577, "expected >= 577, got {}", entries.len());
        assert_eq!(entries.iter().filter(|(k, _)| *k == "valve_handle").count(), 3);
        assert_eq!(entries.iter().filter(|(k, _)| *k == "chain_drive").count(), 9);
        assert_eq!(
            entries
                .iter()
                .filter(|(k, _)| *k == "chain_gearshift")
                .count(),
            9
        );
    }
}
