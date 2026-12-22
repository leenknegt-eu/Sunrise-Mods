//! PR2 Create kinetic parts for Create Encased blocks (including valve handles, chain drives,
//! adjustable chain gearshifts, automatic clutches, configurable gearboxes, encased cogwheels),
//! plus the 3 encased fluid tanks (`andesite`, `brass`, `zinc`), which act as Create's.

use crate::create_kinetics;
#[cfg(not(test))]
use crate::engine::{
    chain_drive_faces, chain_gearshift_modifier, chain_sides, connection_axis,
};
use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent,
    BlockPart, BlockState, BlockUpdateFlags, ClientHost, Compound, Direction, HostBlockStates,
    LevelSide, PlacementSource, Registrar, StateForPlacementEvent, Tag,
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

/// The Create block a Create Encased block acts as (`create::api::blocks::acts_as`, PR4): the
/// blocks whose upstream classes extend Create's (`CustomShaftBlock`, `WoodenCogwheelBlock`,
/// `PublicEncasedShaftBlock`, `PublicEncasedCogwheelBlock`, `CustomGearboxBlock`,
/// `CustomClutchBlock`, `CustomGearshiftBlock`, ...) get Create's own rules, drawing and
/// contraption handling.
///
/// Wooden encased variants additionally keep their standing renderer and uncase into their
/// own transmission part. The creative cogwheel is not a Create class.
pub fn create_block_for(kind: &str, id: &str) -> Option<&'static str> {
    let brass = id.starts_with("createcasing:brass_");
    let encased = |andesite: &'static str, brass_form: &'static str| {
        Some(if brass { brass_form } else { andesite })
    };
    match kind {
        "shaft" if !id.contains("_encased") => Some("create:shaft"),
        "shaft" => {
            encased("create:andesite_encased_shaft", "create:brass_encased_shaft")
        }
        "cog" if id != "createcasing:creative_cogwheel" => Some("create:cogwheel"),
        "large_cog" => Some("create:large_cogwheel"),
        "encased_cog" => {
            encased("create:andesite_encased_cogwheel", "create:brass_encased_cogwheel")
        }
        "encased_large_cog" => encased(
            "create:andesite_encased_large_cogwheel",
            "create:brass_encased_large_cogwheel",
        ),
        "gearbox" => Some("create:gearbox"),
        "clutch" => Some("create:clutch"),
        "gearshift" => Some("create:gearshift"),
        _ => None,
    }
}

/// Whether `id` acts as one of Create's blocks (see [`create_block_for`]).
pub fn acts_as_create(id: &str) -> bool {
    kind_of(id).is_some_and(|kind| create_block_for(kind, id).is_some())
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

fn uncased_part(kind: &str, id: &str) -> Option<String> {
    let suffix = match kind {
        "shaft" => "_shaft",
        "encased_cog" => "_cogwheel",
        "encased_large_cog" => "_large_cogwheel",
        _ => return None,
    };
    let wood = encased_wood(id, suffix)?;
    Some(format!("createcasing:{wood}{suffix}"))
}

/// Draws what upstream's block entity renderers draw; true when anything drew.
///
/// - Wooden encased shafts (`CustomEncasedShaftRenderer`): the wood's bare shaft turning.
/// - Wooden encased cogwheels (`EncasedCustomCogRenderer`): the wood's shaftless cogwheel and a
///   half shaft toward each open end.
/// - The creative cogwheel (`CreativeCogwheelRenderer`): Create's shaftless cogwheel.
/// - Valve handles (`HandCrankRenderer`): their own state turning about `facing`.
/// - Automatic clutches, configurable gearboxes, chain drives: a half shaft per shaft end.
fn draw_kinetic(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) -> bool {
    use create_kinetics::{ALL_DIRECTIONS, TurnAxis, client_rpm, draw_half_shafts};
    let pos = event.pos;
    let id = event.block;
    let state = event.state;
    let draw = &mut *event.draw;
    let rpm = client_rpm(host, pos);
    let axis = create_kinetics::state_axis(host, state).unwrap_or(TurnAxis::Y);
    match kind_of(id).unwrap_or("") {
        "shaft" => match encased_wood(id, "_shaft") {
            Some(wood) => {
                let shaft = format!("createcasing:{wood}_shaft[axis={}]", axis.name());
                create_kinetics::draw_state_turning(host, draw, pos, &shaft, axis, false, rpm)
            }
            None => false,
        },
        "cog" => create_kinetics::draw_shaftless_cog(host, draw, pos, axis, false, rpm),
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
                None => false,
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

/// Draws passive custom parts and wooden aliases.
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

        if crate::valve::is_valve(&id) {
            crate::valve::tick(host, level, pos);
            return;
        }
        if crate::clutch::is_clutch(&id) {
            crate::clutch::tick(host, level, pos, state);
            return;
        }

        // Adjustable chain gearshifts: track 0..=15 redstone signal + `powered` property.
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
    }

    /// The clutch's screen opens with the settings the server last sent.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let data = event.entity.nbt();
        let own = crate::clutch::synced(data)?;
        Some(create_kinetics::with_synced_keys(data, own))
    }
}

/// The creative cogwheel (`CreativeCogwheelBlock.getStateForPlacement`): along the small cogwheel
/// it is put on, else along the look. (`RotatedPillarKineticBlock` first looks for a shaft end
/// beside it, which a placement can't read here.)
struct CreativeCog;

fn is_small_cog(id: &str) -> bool {
    matches!(
        id,
        "create:cogwheel" | "create:andesite_encased_cogwheel" | "create:brass_encased_cogwheel"
    ) || matches!(kind_of(id), Some("cog" | "encased_cog"))
}

/// `Direction.orderedByNearest`: the axis nearest to the look.
fn look_axis(yaw: f32, pitch: f32) -> &'static str {
    let (yaw, pitch) = (yaw.to_radians(), pitch.to_radians());
    let (x, y, z) = (yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos());
    if y.abs() > x.abs().max(z.abs()) {
        "y"
    } else if x.abs() > z.abs() {
        "x"
    } else {
        "z"
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CreativeCog {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let PlacementSource::Player { yaw, pitch, .. } = event.context.source else {
            return None;
        };
        let (at, to) = (event.context.pos, event.context.face.normal());
        let facts = level.block_states();
        let on = level.block_state([at.x - to[0], at.y - to[1], at.z - to[2]]);
        let axis = on
            .filter(|on| level.state_block(*on).is_some_and(is_small_cog))
            .and_then(|on| on.property(&facts, "axis").ok().flatten())
            .unwrap_or_else(|| look_axis(yaw, pitch));
        Some(Some(level.state_with_property(event.state, "axis", axis)?))
    }
}

/// `BlockMovementChecks.isBlockAttachedTowards` for a valve handle (`ValveHandleBlock` extends
/// `HandCrankBlock`): it hangs on to the block behind it, opposite its `facing`, so a moving
/// structure takes it along with that block ([`create::api::contraptions::register_attachment`]).
pub fn valve_handle_attached(props: &[(String, String)], toward: Direction) -> bool {
    props
        .iter()
        .find(|(name, _)| name == "facing")
        .and_then(|(_, value)| create_kinetics::parse_direction(value))
        .is_some_and(|facing| toward == create_kinetics::opposite(facing))
}

fn is_ticked_kinetic(kind: &str) -> bool {
    matches!(
        kind,
        "auto_clutch" | "chain_gearshift" | "valve_handle"
    )
}

pub fn register(r: &mut dyn Registrar) {
    let (aliases, entries): (Vec<(&str, &str)>, Vec<(&str, &str)>) = KINETIC_LIST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .partition(|(kind, id)| create_block_for(kind, id).is_some());
    let (wooden_aliases, aliases): (Vec<_>, Vec<_>) = aliases
        .into_iter()
        .partition(|(kind, id)| uncased_part(kind, id).is_some());
    let alias_blocks: Vec<&str> = aliases.iter().map(|(_, id)| *id).collect();
    let wooden_blocks: Vec<&str> = wooden_aliases.iter().map(|(_, id)| *id).collect();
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

    let of_kind = |kind: &str| -> Vec<&'static str> {
        KINETIC_LIST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter(|(k, _)| *k == kind)
            .map(|(_, id)| id)
            .collect()
    };
    crate::valve::register(r, &of_kind("valve_handle"));
    crate::clutch::register(r, &of_kind("auto_clutch"));
    let creative = r.block_key("createcasing:creative_cogwheel");
    r.block_part(creative, CreativeCog);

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
    // Blocks acting as Create's: Create gives this type its kinetic parts and drawing.
    let alias_be = r
        .block_entity_type("encased_create_kinetic")
        .blocks(&alias_blocks)
        .build();
    let wooden_be = r
        .block_entity_type("encased_wooden_kinetic")
        .blocks(&wooden_blocks)
        .build();
    let _ = r.block_entity_part(&wooden_be, KineticDraw);
    #[cfg(not(test))]
    for &(kind, id) in &aliases {
        // A refusal leaves the block a plain block; the tests check every mapping is one
        // `acts_as` takes, and the game's log says why a block fails its state check.
        if let Some(create_block) = create_block_for(kind, id) {
            let _ = create::api::blocks::acts_as(r, id, &alias_be, create_block);
        }
    }
    #[cfg(not(test))]
    for (kind, id) in wooden_aliases {
        use create::api::blocks::{AliasOptions, acts_as_with};
        if let (Some(create_block), Some(replacement)) =
            (create_block_for(kind, id), uncased_part(kind, id))
        {
            let _ = acts_as_with(
                r,
                id,
                &wooden_be,
                create_block,
                AliasOptions::new().keep_own_renderer().with_replacement(replacement),
            );
        }
    }
    #[cfg(test)]
    let _ = (&alias_be, &aliases);

    // The fluid tanks act as Create's own (`acts_as`): Create registers the tank's fluid
    // handler and joins neighbouring tanks into one multi-block tank. What a world saved
    // under the port's own tank keys before this is not read into Create's tank.
    let tank_be = r
        .block_entity_type("encased_fluid_tank")
        .blocks(&FLUID_TANKS)
        .build();
    #[cfg(not(test))]
    for id in FLUID_TANKS {
        let _ = create::api::blocks::acts_as(r, id, &tank_be, "create:fluid_tank");
    }
    #[cfg(test)]
    let _ = &tank_be;

    #[cfg(not(test))]
    register_parts(r, &entries, &passive_be, &redstone_be);

    // On a moving structure the valve handles hang on to the block behind them, as Create's
    // `HandCrankBlock` rule takes upstream's subclasses. The other kinetic blocks have no moving
    // behaviour upstream: they ride as blocks.
    #[cfg(not(test))]
    for &(kind, id) in &entries {
        if kind == "valve_handle" {
            // Refused only for an id outside the port's namespace, which the manifest has none of.
            let _ = create::api::contraptions::register_attachment(r, id, valve_handle_attached);
        }
    }
}

#[cfg(not(test))]
fn register_parts(
    r: &mut dyn Registrar,
    entries: &[(&str, &str)],
    passive_be: &mod_api::BlockEntityTypeKey,
    redstone_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, Chain, Cog, KineticPart, PartQuery, Rotation, register_part};

    fn chain_part(q: &PartQuery<'_>, signal: i32) -> Option<KineticPart> {
        let axis_str = q.property("axis").unwrap_or("y");
        let axis = create_kinetics::parse_axis(axis_str).unwrap_or(Axis::Y);
        let part = q.property("part").unwrap_or("none");
        let along_first = q.property("axis_along_first") == Some("true");
        let along =
            create_kinetics::parse_axis(connection_axis(axis_str, along_first)).unwrap_or(Axis::X);
        let (positive, negative) = chain_sides(part);
        let mut p = KineticPart::shaft(axis);
        p.shafts = chain_drive_faces(axis_str);
        // `ChainDriveBlock.getRotationSpeedModifier`: the chain connects the drives on the
        // sides `part` reaches, at the gearshift's modifier over the other's (1 for a plain
        // drive). A gearshift's signal scales its chain, not its own shaft ends.
        Some(p.with_chain(
            Chain::new(along, positive, negative).with_modifier(chain_gearshift_modifier(signal)),
        ))
    }

    for &(kind, block_id) in entries {
        let be = if is_ticked_kinetic(kind) {
            redstone_be
        } else {
            passive_be
        };
        let _ = match kind {
            "cog" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::Y);
                // `CreativeCogwheelBlockEntity`: Create's creative motor as a cogwheel, 16 RPM
                // until set, with no shaft end.
                let mut part = KineticPart::shaft(axis).with_cog(Cog::Small);
                part.shafts = [false; 6];
                Some(part.generating(16.0, 16384.0))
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
            "auto_clutch" => register_part(r, block_id, be, |q| {
                let axis = q
                    .property("axis")
                    .and_then(create_kinetics::parse_axis)
                    .unwrap_or(Axis::X);
                let active = q.property("active") == Some("true");
                let rot = if active { Rotation::Split(0.0) } else { Rotation::Straight };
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
                let part = KineticPart::half(create_kinetics::opposite(face));
                let rpm = crate::valve::Turn::read(q.data).rpm(face);
                Some(if rpm == 0.0 { part } else { part.generating(rpm, 8.0) })
            }),
            _ => Ok(()),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encased_aliases_use_create_states_and_their_own_uncased_parts() {
        // `create::api::blocks::acts_as` takes these (its `SUPPORTED`).
        const SUPPORTED: [&str; 12] = [
            "create:shaft",
            "create:cogwheel",
            "create:large_cogwheel",
            "create:andesite_encased_shaft",
            "create:brass_encased_shaft",
            "create:andesite_encased_cogwheel",
            "create:brass_encased_cogwheel",
            "create:andesite_encased_large_cogwheel",
            "create:brass_encased_large_cogwheel",
            "create:gearbox",
            "create:clutch",
            "create:gearshift",
        ];
        let mut aliases = 0;
        let mut wooden = 0;
        for (kind, id) in KINETIC_LIST.lines().filter_map(|l| l.split_once(' ')) {
            if let Some(create_block) = create_block_for(kind, id) {
                assert!(SUPPORTED.contains(&create_block), "{id}: {create_block}");
                aliases += 1;
                if let Some(inner) = uncased_part(kind, id) {
                    assert!(kind_of(&inner).is_some(), "{id} uncases into missing {inner}");
                    wooden += 1;
                }
            }
        }
        assert_eq!(aliases - wooden, 95);
        assert_eq!(wooden, 440);
        assert_eq!(create_block_for("shaft", "createcasing:acacia_shaft"), Some("create:shaft"));
        assert_eq!(
            create_block_for("shaft", "createcasing:copper_encased_shaft"),
            Some("create:andesite_encased_shaft")
        );
        assert_eq!(
            create_block_for("shaft", "createcasing:andesite_encased_acacia_shaft"),
            Some("create:andesite_encased_shaft")
        );
        assert_eq!(
            uncased_part("shaft", "createcasing:andesite_encased_acacia_shaft").as_deref(),
            Some("createcasing:acacia_shaft")
        );
        assert_eq!(
            create_block_for("encased_large_cog", "createcasing:zinc_encased_large_cogwheel"),
            Some("create:andesite_encased_large_cogwheel")
        );
        assert_eq!(
            create_block_for("encased_large_cog", "createcasing:brass_encased_oak_large_cogwheel"),
            Some("create:brass_encased_large_cogwheel")
        );
        assert_eq!(
            uncased_part("encased_large_cog", "createcasing:brass_encased_oak_large_cogwheel")
                .as_deref(),
            Some("createcasing:oak_large_cogwheel")
        );
        assert_eq!(create_block_for("cog", "createcasing:creative_cogwheel"), None);
        assert!(!acts_as_create("createcasing:brass_configurable_gearbox"));
        assert!(acts_as_create("createcasing:brass_clutch"));
    }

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

    #[test]
    fn the_creative_cogwheel_follows_the_cog_it_is_put_on_or_the_look() {
        assert!(is_small_cog("create:cogwheel"));
        assert!(is_small_cog("createcasing:oak_cogwheel"));
        assert!(is_small_cog("createcasing:creative_cogwheel"));
        assert!(is_small_cog("createcasing:brass_encased_oak_cogwheel"));
        assert!(!is_small_cog("create:large_cogwheel"));
        assert!(!is_small_cog("createcasing:oak_large_cogwheel"));
        assert_eq!(look_axis(0.0, 0.0), "z");
        assert_eq!(look_axis(90.0, 30.0), "x");
        assert_eq!(look_axis(-90.0, -80.0), "y");
        assert_eq!(look_axis(45.0, 40.0), "y");
    }

    #[test]
    fn valve_handles_hang_on_to_the_block_behind_them() {
        let props = |facing: &str| vec![("facing".to_owned(), facing.to_owned())];
        for (facing, behind) in [
            ("up", Direction::Down),
            ("down", Direction::Up),
            ("north", Direction::South),
            ("south", Direction::North),
            ("west", Direction::East),
            ("east", Direction::West),
        ] {
            for toward in Direction::ALL {
                assert_eq!(
                    valve_handle_attached(&props(facing), toward),
                    toward == behind,
                    "{facing} toward {toward:?}"
                );
            }
        }
        assert!(!valve_handle_attached(&[], Direction::Down));
    }
}
