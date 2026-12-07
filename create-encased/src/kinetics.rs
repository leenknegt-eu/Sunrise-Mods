//! PR2 Create kinetic parts for all 574 kinetic blocks of Create Encased, plus `FLUIDS`
//! (`ModFluidTanks`) for its 3 encased fluid tanks (`andesite`, `brass`, `zinc`).

#[cfg(not(test))]
use crate::create_kinetics;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags, HostBlockStates,
    ModFluidTanks, Registrar,
};

const KINETIC_LIST: &str = include_str!("kinetic_blocks.txt");

const FLUID_TANKS: [&str; 3] = [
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
        let Some(id) = state.block().id(&*host) else {
            return;
        };
        if !(id.ends_with("_clutch") || id.ends_with("_gearshift"))
            || id.ends_with("_automatic_clutch")
            || id.ends_with("_adjustable_chain_gearshift")
        {
            return;
        }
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
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let entries: Vec<(&str, &str)> = KINETIC_LIST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .collect();
    let all_blocks: Vec<&str> = entries.iter().map(|(_, id)| *id).collect();
    let redstone_blocks: Vec<&str> = entries
        .iter()
        .filter(|(kind, _)| matches!(*kind, "clutch" | "gearshift"))
        .map(|(_, id)| *id)
        .collect();
    let passive_blocks: Vec<&str> = entries
        .iter()
        .filter(|(kind, _)| !matches!(*kind, "clutch" | "gearshift"))
        .map(|(_, id)| *id)
        .collect();
    let _ = all_blocks;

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

    for &(kind, block_id) in entries {
        let be = if matches!(kind, "clutch" | "gearshift") {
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
            _ => Ok(()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinetic_manifest_has_over_500_blocks() {
        let count = KINETIC_LIST.lines().filter(|l| l.contains(' ')).count();
        assert!(count >= 500, "expected >= 500 kinetic blocks, got {count}");
    }
}
