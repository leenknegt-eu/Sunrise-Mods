//! PR2 Create kinetic parts for Create Encased blocks (including valve handles, chain drives,
//! adjustable chain gearshifts, automatic clutches, configurable gearboxes, encased cogwheels),
//! plus `FLUIDS` (`ModFluidTanks`) for its 3 encased fluid tanks (`andesite`, `brass`, `zinc`).

use crate::create_kinetics;
#[cfg(not(test))]
use crate::engine::{chain_drive_faces, chain_gearshift_modifier, valve_rpm};
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockPart, BlockUpdateFlags,
    ClientHost, Compound, Direction, HostBlockStates, ModFluidTanks, Registrar, Tag,
};

const KINETIC_LIST: &str = include_str!("kinetic_blocks.txt");

pub(crate) const FLUID_TANKS: [&str; 3] = [
    "createcasing:andesite_fluid_tank",
    "createcasing:brass_fluid_tank",
    "createcasing:zinc_fluid_tank",
];

/// Woods (and metals) with their own shaftless cogwheel models (`EncasedPartialModels
/// .SHAFTLESS_COGS_MODELS` / `SHAFTLESS_LARGE_COGS_MODELS`), drawn inside wooden encased cogs.
const COG_WOODS: [&str; 14] = [
    "acacia", "andesite", "bamboo", "birch", "brass", "cherry", "copper", "crimson", "dark_oak",
    "jungle", "mangrove", "oak", "warped", "zinc",
];

/// Standalone models the encased cogs draw: each wood's shaftless cogwheel, then its large one.
pub fn partial_models() -> &'static [&'static str] {
    static MODELS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    MODELS.get_or_init(|| {
        let small = COG_WOODS
            .iter()
            .map(|w| format!("createcasing:block/cogwheel_shaftless/{w}"));
        let large = COG_WOODS
            .iter()
            .map(|w| format!("createcasing:block/large_cogwheel_shaftless/{w}"));
        small
            .chain(large)
            .map(|m| &*Box::leak(m.into_boxed_str()))
            .collect()
    })
}

fn kind_of(id: &str) -> Option<&'static str> {
    KINETIC_LIST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .find(|(_, b)| *b == id)
        .map(|(kind, _)| kind)
}

/// The wood of a wooden encased block (`andesite_encased_acacia_cogwheel` -> `acacia`), or `None`
/// for one of Create's own (`copper_encased_cogwheel`).
fn encased_wood<'a>(id: &'a str, suffix: &str) -> Option<&'a str> {
    let name = id.strip_prefix("createcasing:")?.strip_suffix(suffix)?;
    name.split_once("_encased_").map(|(_, wood)| wood)
}

/// Draws what upstream's block entity renderers draw for `event.block`; true when anything drew.
///
/// - Bare shafts and cogwheels (`ShaftRenderer`, `WoodenCogwheelBlockEntityRenderer`): the
///   block's own state turning (`ENTITYBLOCK_ANIMATED`, as Create's).
/// - The glass shaft (`GlassShaftRenderer`): its own state turning over its static model.
/// - Encased shafts (`CustomEncasedShaftRenderer`): the wood's bare shaft, or Create's.
/// - Encased cogwheels (`EncasedCustomCogRenderer`): the wood's shaftless cogwheel (or Create's)
///   and a half shaft toward each open end.
/// - The creative cogwheel (`CreativeCogwheelRenderer`): Create's shaftless cogwheel.
/// - Valve handles (`HandCrankRenderer`): their own state turning about `facing`.
/// - Gearboxes, clutches, gearshifts, chain drives: a half shaft per shaft end.
fn draw_kinetic(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) -> bool {
    use create_kinetics::{ALL_DIRECTIONS, TurnAxis, client_rpm, draw_half_shafts};
    let pos = event.pos;
    let id = event.block;
    let state = event.state;
    let draw = &mut *event.draw;
    let rpm = client_rpm(host, pos);
    let axis = create_kinetics::state_axis(host, state).unwrap_or(TurnAxis::Y);
    match kind_of(id).unwrap_or("") {
        "shaft" => {
            if let Some(wood) = encased_wood(id, "_shaft") {
                let shaft = format!("createcasing:{wood}_shaft[axis={}]", axis.name());
                create_kinetics::draw_state_turning(host, draw, pos, &shaft, axis, false, rpm)
            } else if id.ends_with("_encased_shaft") {
                create_kinetics::draw_shaft(host, draw, pos, axis, rpm)
            } else {
                create_kinetics::draw_own_turning(host, draw, pos, state, axis, false, rpm)
            }
        }
        "cog" if id == "createcasing:creative_cogwheel" => {
            create_kinetics::draw_shaftless_cog(host, draw, pos, axis, false, rpm)
        }
        "cog" => create_kinetics::draw_own_turning(host, draw, pos, state, axis, false, rpm),
        "large_cog" => create_kinetics::draw_own_turning(host, draw, pos, state, axis, true, rpm),
        kind @ ("encased_cog" | "encased_large_cog") => {
            let large = kind == "encased_large_cog";
            let suffix = if large { "_large_cogwheel" } else { "_cogwheel" };
            let cog = match encased_wood(id, suffix) {
                Some(wood) => {
                    let model = format!(
                        "createcasing:block/{}cogwheel_shaftless/{wood}",
                        if large { "large_" } else { "" }
                    );
                    // The shaftless cogs rest about Y (`partialFacingVertical` toward +axis).
                    create_kinetics::spin(draw, pos, axis, large, rpm);
                    draw.push();
                    match axis {
                        TurnAxis::X => draw.rotate_about([0.0, 0.0, 1.0], 90.0, [0.5; 3]),
                        TurnAxis::Z => draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.5; 3]),
                        TurnAxis::Y => {}
                    }
                    let drew = create_kinetics::draw_model(draw, &model, pos);
                    draw.pop();
                    draw.still();
                    drew
                }
                None => create_kinetics::draw_shaftless_cog(host, draw, pos, axis, large, rpm),
            };
            draw_half_shafts(host, draw, pos, &ALL_DIRECTIONS) | cog
        }
        "valve_handle" => {
            let facing = create_kinetics::state_facing(host, state).unwrap_or(Direction::Up);
            let axis = TurnAxis::of(facing);
            create_kinetics::draw_own_turning(host, draw, pos, state, axis, false, rpm)
        }
        _ => draw_half_shafts(host, draw, pos, &ALL_DIRECTIONS),
    }
}

fn submit_kinetic(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    if draw_kinetic(host, event) {
        create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
    }
}

/// Draws the passive encased blocks (shafts, cogwheels, gearboxes, chain drives).
struct KineticDraw;

#[mod_api::sunrise_part]
impl BlockPart for KineticDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for KineticDraw {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        submit_kinetic(host, event);
    }
}

struct RedstoneKineticPart;

#[mod_api::sunrise_part]
impl BlockPart for RedstoneKineticPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for RedstoneKineticPart {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        submit_kinetic(host, event);
    }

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
    let _ = r.block_entity_part(&passive_be, KineticDraw);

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
    fn every_wooden_encased_cog_has_a_shaftless_model() {
        assert_eq!(encased_wood("createcasing:andesite_encased_acacia_cogwheel", "_cogwheel"), Some("acacia"));
        assert_eq!(encased_wood("createcasing:copper_encased_cogwheel", "_cogwheel"), None);
        assert_eq!(encased_wood("createcasing:copper_encased_shaft", "_shaft"), None);
        assert_eq!(encased_wood("createcasing:brass_encased_mldeg_shaft", "_shaft"), Some("mldeg"));
        for (kind, id) in KINETIC_LIST.lines().filter_map(|l| l.split_once(' ')) {
            let (suffix, dir) = match kind {
                "encased_cog" => ("_cogwheel", "cogwheel_shaftless"),
                "encased_large_cog" => ("_large_cogwheel", "large_cogwheel_shaftless"),
                _ => continue,
            };
            if let Some(wood) = encased_wood(id, suffix) {
                let model = format!("createcasing:block/{dir}/{wood}");
                assert!(partial_models().contains(&model.as_str()), "{id}: {model}");
            }
        }
    }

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
