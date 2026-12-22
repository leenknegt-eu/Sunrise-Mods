//! The four extended cogwheels: small and large half-shaft and shaftless cogwheels.
//!
//! Each is a kinetic part of Create's network with a cog, like Create's own cogwheel, but with
//! its shaft ends arranged differently: a half-shaft cogwheel has one shaft end, on the face its
//! `axis_direction` property points at, and a shaftless cogwheel has none. A shaftless cogwheel
//! turns back into Create's cogwheel when a shaft is used on it.
//!
//! The models, textures and translations come from the player's own copy of the upstream jar.

use crate::create_kinetics::{self, TurnAxis};
use crate::materials;
use mod_api::{
    BlockEntityDrawContext, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent,
    BlockMetadata, BlockPart,
    BlockState, BlockUpdateFlags, ClientHost, Compound, Direction, FluidKey, HostBlockStates,
    ItemPart, LevelSide, OnBlockPlacedByEvent, PlacementSource, Registrar, ServerHost,
    StateForPlacementEvent, Tag,
};
use std::cell::Cell;
use std::sync::OnceLock;

/// The mod's blocks, small before large, half-shaft before shaftless.
pub const BLOCKS: [&str; 4] = [
    "extendedgears:half_shaft_cogwheel",
    "extendedgears:large_half_shaft_cogwheel",
    "extendedgears:shaftless_cogwheel",
    "extendedgears:large_shaftless_cogwheel",
];

/// Whether `id` is one of the large cogwheels.
pub fn is_large(id: &str) -> bool {
    id.starts_with("extendedgears:large_")
}

/// Whether `id` is one of the shaftless cogwheels.
pub fn is_shaftless(id: &str) -> bool {
    id.ends_with("shaftless_cogwheel")
}

static WATER: OnceLock<FluidKey> = OnceLock::new();

thread_local! {
    /// Where a shaftless cogwheel is being placed along the clicked face's axis for want of
    /// another: the shafts beside it are known only once it stands there.
    static ASKS_SHAFTS: Cell<Option<[i32; 3]>> = const { Cell::new(None) };
}

/// Registers the cogwheels' block entity, its parts and their kinetic parts.
pub fn register(r: &mut dyn Registrar) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    let be = r
        .block_entity_type("extended_cogwheel")
        .blocks(&BLOCKS)
        .build();
    let _ = r.block_entity_part(&be, CogwheelPart);
    for id in BLOCKS.into_iter().filter(|id| is_shaftless(id)) {
        let item = r.item_key(id);
        r.item_part(item, ShaftlessItem);
    }
    #[cfg(not(test))]
    {
        use create::api::kinetics::{PartFn, register_part};
        let parts: [(&str, PartFn); 4] = [
            (BLOCKS[0], parts::half_small),
            (BLOCKS[1], parts::half_large),
            (BLOCKS[2], parts::shaftless_small),
            (BLOCKS[3], parts::shaftless_large),
        ];
        for (id, part) in parts {
            if let Err(e) = register_part(r, id, &be, part) {
                log::error!("{id} kinetic part refused: {e:?}");
            }
        }
    }
}

/// The axis property's value for a face (`"x"`, `"y"` or `"z"`).
pub fn axis_of_face(face: Direction) -> &'static str {
    match face {
        Direction::East | Direction::West => "x",
        Direction::Up | Direction::Down => "y",
        Direction::North | Direction::South => "z",
    }
}

/// Whether `face` lies at the positive end of its axis (east, up or south).
pub fn face_is_positive(face: Direction) -> bool {
    matches!(face, Direction::East | Direction::Up | Direction::South)
}

/// The direction a face normal (`BlockHit.face`) points, if it is one of the six.
pub fn direction_from_normal(normal: [i32; 3]) -> Option<Direction> {
    Direction::ALL.into_iter().find(|d| d.normal() == normal)
}

/// The face at the positive (`positive`) or negative end of `axis`.
pub fn face_of(axis: &str, positive: bool) -> Direction {
    match (axis, positive) {
        ("x", true) => Direction::East,
        ("x", false) => Direction::West,
        ("y", true) => Direction::Up,
        ("y", false) => Direction::Down,
        ("z", true) => Direction::South,
        _ => Direction::North,
    }
}

/// The axis and `axis_direction` a half-shaft cogwheel is placed with: the shaft points at the
/// block clicked, and sneaking turns it the other way. With no player (a dispenser) the default
/// direction stays. Upstream sets the opposite clicked face as its direction and flips it when
/// sneaking, which is `sneaking == clicked face is positive`.
pub fn placement(face: Direction, sneaking: Option<bool>) -> (&'static str, bool) {
    let axis = axis_of_face(face);
    let direction = match sneaking {
        Some(sneaking) => sneaking == face_is_positive(face),
        None => true,
    };
    (axis, direction)
}

/// The axis across `axis` (Create's `axis == X ? Z : X`).
pub fn across(axis: TurnAxis) -> TurnAxis {
    if axis == TurnAxis::X {
        TurnAxis::Z
    } else {
        TurnAxis::X
    }
}

/// The axis Create's `CogWheelBlock.getAxisForPlacement` gives a shaftless cogwheel: sneaking,
/// the clicked face's; a large cog on a speed controller, across it; on a small cog, that cog's
/// axis. None where it asks the shafts beside it ([`preferred_axis`]).
pub fn shaftless_axis(
    face: Direction,
    sneaking: bool,
    large: bool,
    controller_below: Option<TurnAxis>,
    small_cog_clicked: Option<TurnAxis>,
) -> Option<TurnAxis> {
    if sneaking {
        return Some(TurnAxis::of(face));
    }
    controller_below.filter(|_| large).map(across).or(small_cog_clicked)
}

/// `RotatedPillarKineticBlock.getPreferredAxis`: the axis of the shaft ends that point at the
/// block, when they are all along one. `has_shaft` tells whether the block on a side has one.
pub fn preferred_axis(has_shaft: impl Fn(Direction) -> bool) -> Option<TurnAxis> {
    let mut axes = Direction::ALL.into_iter().filter(|side| has_shaft(*side)).map(TurnAxis::of);
    let axis = axes.next()?;
    axes.all(|other| other == axis).then_some(axis)
}

/// The axis of the rotation speed controller `state`, if it is one.
fn controller_axis(facts: &dyn mod_api::BlockMetadata, state: BlockState) -> Option<TurnAxis> {
    if facts.name(state.block()).ok()? != "create:rotation_speed_controller" {
        return None;
    }
    TurnAxis::parse(state.property(facts, "axis").ok().flatten()?)
}

/// The axis of `state` when it is a small cogwheel (`ICogWheel.isSmallCog`). Create's plain and
/// encased cogwheels and this port's own are recognised; the API cannot ask another mod's.
fn small_cog_axis(facts: &dyn mod_api::BlockMetadata, state: BlockState) -> Option<TurnAxis> {
    let id = facts.name(state.block()).ok()?;
    let small = match id {
        "create:cogwheel"
        | "create:andesite_encased_cogwheel"
        | "create:brass_encased_cogwheel" => true,
        "create:large_cogwheel"
        | "create:andesite_encased_large_cogwheel"
        | "create:brass_encased_large_cogwheel" => false,
        id if BLOCKS.contains(&id) => !is_large(id),
        _ => return None,
    };
    if !small {
        return None;
    }
    TurnAxis::parse(state.property(facts, "axis").ok().flatten()?)
}

/// A quarter turn of `d` about `about`'s axis, clockwise looking from its positive end
/// (Create's `Direction.getClockWise`).
pub fn clockwise(d: Direction, about: Direction) -> Direction {
    if axis_of_face(d) == axis_of_face(about) {
        return d;
    }
    match axis_of_face(about) {
        "x" => match d {
            Direction::Down => Direction::South,
            Direction::South => Direction::Up,
            Direction::Up => Direction::North,
            _ => Direction::Down,
        },
        "y" => match d {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            _ => Direction::North,
        },
        _ => match d {
            Direction::Down => Direction::West,
            Direction::West => Direction::Up,
            Direction::Up => Direction::East,
            _ => Direction::Down,
        },
    }
}

/// The axis `axis` turns to when a wrench is used on `about`'s face (Create's
/// `IWrenchable.getRotatedBlockState`: `axisAsFace(axis).getClockWise(face).getAxis()`).
pub fn turn_axis(axis: &str, about: Direction) -> &'static str {
    axis_of_face(clockwise(face_of(axis, true), about))
}

/// The wrench's turn of an `axis` property, as Create turns its own shaft blocks.
pub fn turn_state(
    facts: &dyn mod_api::BlockMetadata,
    state: BlockState,
    face: Direction,
) -> Option<BlockState> {
    let axis = state.property(facts, "axis").ok().flatten()?;
    state.with(facts, "axis", turn_axis(axis, face)).ok()
}

struct CogwheelPart;

#[mod_api::sunrise_part]
impl BlockPart for CogwheelPart {
    /// Placed as Create's cogwheel is: along the clicked face's axis, with the half shaft
    /// pointing at the clicked block unless the player sneaks, and waterlogged in water. A
    /// shaftless cogwheel follows Create's `getAxisForPlacement` as far as the API sees it.
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let face = event.context.face;
        let sneaking = match event.context.source {
            PlacementSource::Player { sneaking, .. } => Some(sneaking),
            _ => None,
        };
        let facts = level.block_states();
        let block = facts.name(event.state.block()).unwrap_or_default();
        let (default_axis, direction) = placement(face, sneaking);
        let mut placed = event.state;
        if is_shaftless(block) {
            let pos = event.context.pos;
            let controller_below = level
                .block_state([pos.x, pos.y - 1, pos.z])
                .and_then(|s| controller_axis(&facts, s));
            // Create reads the block behind the clicked face, not the clicked block itself:
            // the two differ when the click replaces the block.
            let normal = face.normal();
            let small_cog_clicked = level
                .block_state([pos.x - normal[0], pos.y - normal[1], pos.z - normal[2]])
                .and_then(|s| small_cog_axis(&facts, s));
            let axis = shaftless_axis(
                face,
                sneaking.unwrap_or(false),
                is_large(block),
                controller_below,
                small_cog_clicked,
            );
            // Which neighbours have a shaft end is the kinetic network's to say, which a
            // placement can't read: `ShaftlessItem` turns it once it is placed.
            ASKS_SHAFTS.set(axis.is_none().then_some([pos.x, pos.y, pos.z]));
            let axis = axis.unwrap_or_else(|| TurnAxis::of(face));
            if let Some(s) = level.state_with_property(placed, "axis", axis_name(axis)) {
                placed = s;
            }
        } else if let Some(s) = level.state_with_property(placed, "axis", default_axis) {
            placed = s;
        }
        if let Some(s) = level.state_with_property(
            placed,
            "axis_direction",
            if direction { "true" } else { "false" },
        ) {
            placed = s;
        }
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        if let Some(s) =
            level.state_with_property(placed, "waterlogged", if water { "true" } else { "false" })
        {
            placed = s;
        }
        Some(Some(placed))
    }
}

/// The item of a shaftless cogwheel.
struct ShaftlessItem;

#[mod_api::sunrise_part]
impl ItemPart for ShaftlessItem {
    /// Lines a cogwheel up with the shafts beside it.
    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let (level, pos) = (event.level, event.pos);
        if ASKS_SHAFTS.take() != Some(pos) {
            return;
        }
        let axis = preferred_axis(|side| {
            let n = side.normal();
            let at = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
            create_kinetics::face_speed(&*host, level, at, side.opposite()).is_some()
        });
        let Some((axis, state)) = axis.zip(level.block_state(&*host, pos)) else {
            return;
        };
        let ours = state.block().id(&*host).is_some_and(|id| BLOCKS.contains(&id));
        let turned = state.with(&host.block_states(), "axis", axis_name(axis));
        if ours && let Ok(turned) = turned && turned != state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, pos, turned, flags);
            let _ = create_kinetics::refresh(host, level, pos);
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for CogwheelPart {
    /// What it is made of, beside Create's own keys.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let data = event.entity.nbt();
        let made = Tag::String(materials::saved(data).as_str().into());
        let own = Compound::from([(materials::KEY.into(), made)]);
        Some(create_kinetics::with_synced_keys(data, own))
    }

    /// Draws the cog in what it is made of and, for a half shaft, its shaft end, turning in step
    /// with Create's own parts.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let pos = event.pos;
        let id = event.block;
        let axis = create_kinetics::state_axis(host, event.state).unwrap_or(TurnAxis::Y);
        let rpm = create_kinetics::client_rpm(host, pos);
        let large = is_large(id);
        let model = materials::model(&materials::saved(event.entity.nbt()), large);
        let mut drew = draw_cog(&mut *event.draw, pos, model, axis, large, rpm)
            || create_kinetics::draw_shaftless_cog(host, &mut *event.draw, pos, axis, large, rpm);
        if !is_shaftless(id) {
            let positive = create_kinetics::state_property(host, event.state, "axis_direction")
                .as_deref()
                != Some("false");
            let face = face_of(axis_name(axis), positive);
            drew |= create_kinetics::draw_half_shafts(host, &mut *event.draw, pos, &[face]);
        }
        if drew {
            create_kinetics::keep_unless_flashing(&mut *event.draw, pos);
        }
    }
}

/// The cog `model`, which lies flat, turning about `axis`. False when it isn't there to draw.
fn draw_cog(
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    model: &str,
    axis: TurnAxis,
    large: bool,
    rpm: f32,
) -> bool {
    create_kinetics::spin(draw, pos, axis, large, rpm);
    draw.push();
    match axis {
        TurnAxis::X => draw.rotate_about([0.0, 0.0, 1.0], 90.0, [0.5; 3]),
        TurnAxis::Y => {}
        TurnAxis::Z => draw.rotate_about([1.0, 0.0, 0.0], 90.0, [0.5; 3]),
    }
    let drew = create_kinetics::draw_model(draw, model, pos);
    draw.pop();
    draw.still();
    drew
}

/// A turn axis' `axis` property value.
pub fn axis_name(axis: TurnAxis) -> &'static str {
    match axis {
        TurnAxis::X => "x",
        TurnAxis::Y => "y",
        TurnAxis::Z => "z",
    }
}

/// The kinetic parts, only with the game's `create` library linked (`cargo sunrise-mod`).
#[cfg(not(test))]
mod parts {
    use super::*;
    use create::api::kinetics::{Axis, Cog, KineticPart, PartQuery};

    fn axis(q: &PartQuery<'_>) -> Axis {
        match q.property("axis") {
            Some("x") => Axis::X,
            Some("z") => Axis::Z,
            _ => Axis::Y,
        }
    }

    fn axis_name_of(axis: Axis) -> &'static str {
        match axis {
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }

    /// A cog part whose shaft ends are exactly those `shafts` sets.
    fn cog(q: &PartQuery<'_>, large: bool, shafts: [bool; 6]) -> Option<KineticPart> {
        let mut part =
            KineticPart::shaft(axis(q)).with_cog(if large { Cog::Large } else { Cog::Small });
        part.shafts = shafts;
        Some(part)
    }

    /// A half shaft: one shaft end, on the side `axis_direction` points at.
    fn half(q: &PartQuery<'_>, large: bool) -> Option<KineticPart> {
        let positive = q.property("axis_direction") != Some("false");
        let face = face_of(axis_name_of(axis(q)), positive);
        let mut shafts = [false; 6];
        shafts[face as usize] = true;
        cog(q, large, shafts)
    }

    pub fn half_small(q: &PartQuery<'_>) -> Option<KineticPart> {
        half(q, false)
    }
    pub fn half_large(q: &PartQuery<'_>) -> Option<KineticPart> {
        half(q, true)
    }
    pub fn shaftless_small(q: &PartQuery<'_>) -> Option<KineticPart> {
        cog(q, false, [false; 6])
    }
    pub fn shaftless_large(q: &PartQuery<'_>) -> Option<KineticPart> {
        cog(q, true, [false; 6])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn axes_and_faces_round_trip() {
        for axis in ["x", "y", "z"] {
            for positive in [false, true] {
                let face = face_of(axis, positive);
                assert_eq!(axis_of_face(face), axis);
                assert_eq!(face_is_positive(face), positive);
                assert_eq!(face_of(axis, positive), face);
                assert_eq!(direction_from_normal(face.normal()), Some(face));
            }
        }
        assert_eq!(direction_from_normal([1, 1, 0]), None);
    }

    #[test]
    fn a_half_shaft_points_at_the_clicked_block_unless_sneaking() {
        // Clicking a block's top face places the shaft pointing down into it.
        assert_eq!(placement(Direction::Up, Some(false)), ("y", false));
        assert_eq!(placement(Direction::Up, Some(true)), ("y", true));
        assert_eq!(placement(Direction::North, Some(false)), ("z", true));
        assert_eq!(placement(Direction::North, Some(true)), ("z", false));
        assert_eq!(placement(Direction::West, Some(false)), ("x", true));
        // A dispenser keeps the default direction.
        assert_eq!(placement(Direction::Down, None), ("y", true));
    }

    #[test]
    fn a_wrench_turns_the_axis_about_the_clicked_face() {
        // A shaft along x clicked on top: about y, x becomes z (Create's test).
        assert_eq!(turn_axis("x", Direction::Up), "z");
        // Clicked on its end (x): it stays.
        assert_eq!(turn_axis("x", Direction::East), "x");
        assert_eq!(turn_axis("y", Direction::North), "x");
        assert_eq!(turn_axis("z", Direction::Up), "x");
        // Four turns about one face come back.
        let mut axis = "x";
        for _ in 0..4 {
            axis = turn_axis(axis, Direction::Up);
        }
        assert_eq!(axis, "x");
    }

    #[test]
    fn a_shaftless_cogwheel_is_placed_as_create_places_its_cogwheel() {
        use TurnAxis::{X, Y, Z};
        let up = Direction::Up;
        // Sneaking: the clicked face's axis, whatever is around.
        assert_eq!(shaftless_axis(up, true, true, Some(X), Some(Z)), Some(Y));
        // A large cog above a speed controller turns across it, even against a small cog.
        assert_eq!(shaftless_axis(up, false, true, Some(X), None), Some(Z));
        assert_eq!(shaftless_axis(up, false, true, Some(Z), Some(Y)), Some(X));
        // The controller rule is for large cogs only; on a small cog, its axis.
        assert_eq!(shaftless_axis(up, false, false, Some(X), Some(Z)), Some(Z));
        // Else the shafts beside it are asked.
        assert_eq!(shaftless_axis(up, false, false, Some(X), None), None);
    }

    #[test]
    fn the_shafts_beside_it_line_a_cogwheel_up() {
        use Direction::{Down, East, Up, West};
        assert_eq!(preferred_axis(|_| false), None);
        assert_eq!(preferred_axis(|side| side == East), Some(TurnAxis::X));
        assert_eq!(preferred_axis(|side| matches!(side, East | West)), Some(TurnAxis::X));
        // Along two axes: neither.
        assert_eq!(preferred_axis(|side| matches!(side, Up | East)), None);
        assert_eq!(preferred_axis(|side| matches!(side, Up | Down)), Some(TurnAxis::Y));
    }

    #[test]
    fn the_block_lists_are_consistent() {
        assert!(is_large(BLOCKS[1]) && is_large(BLOCKS[3]));
        assert!(!is_large(BLOCKS[0]) && !is_large(BLOCKS[2]));
        assert!(is_shaftless(BLOCKS[2]) && is_shaftless(BLOCKS[3]));
        assert!(!is_shaftless(BLOCKS[0]) && !is_shaftless(BLOCKS[1]));
    }

    /// Each block's declared shapes cover every state its shape properties select, and its
    /// collision is its outline.
    #[test]
    fn every_shape_state_is_declared() {
        use mod_api::serde_json::{Value, from_str};
        let directions = [
            "x,false", "x,true", "y,false", "y,true", "z,false", "z,true",
        ];
        let axes = ["x", "y", "z"];
        let files: [(&str, &[&str]); 4] = [
            ("half_shaft_cogwheel", &directions),
            ("large_half_shaft_cogwheel", &directions),
            ("shaftless_cogwheel", &axes),
            ("large_shaftless_cogwheel", &axes),
        ];
        for (file, tuples) in files {
            let path = format!(
                "{}/data/extendedgears/sunrise/block/{file}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let json: Value = from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
            let shapes = json["shapes"]["values"].as_object().unwrap();
            let collision = json["collision_shapes"]["values"].as_object().unwrap();
            for tuple in tuples {
                assert!(shapes.contains_key(*tuple), "{file}: {tuple}");
                assert_eq!(shapes[*tuple], collision[*tuple], "{file}: {tuple}");
            }
            assert_eq!(shapes.len(), tuples.len(), "{file}");
        }
    }
}
