//! Thin `#[cfg(test)]`-safe wrapper around `create::api::kinetics` (PR1 reads, PR2 kinetic
//! parts, PR3 kinetic parts on the client: their speeds, spinning draws and overstress flash).
//!
//! Plain `cargo test --lib` builds a mod without linking the `create` native library (only
//! `cargo sunrise-mod` links it), so every call into `create::api::kinetics` lives behind
//! `#[cfg(not(test))]` here.
#![allow(dead_code)]

use mod_api::{
    BlockEntityDrawContext, BlockState, ClientHost, Compound, Direction, Identifier, LevelRef,
    ModelRef, ServerHost, StandaloneModelsEvent, TerrainModelOptions,
};
use std::sync::Mutex;

/// A kinetic network's load (`create::api::kinetics::Stress`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkStress {
    pub impact: f32,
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

/// `create::api::kinetics::theoretical_speed`: signed RPM at `pos`, overstressed or not.
#[cfg(not(test))]
pub fn theoretical_speed(level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::theoretical_speed(level, pos)
}

#[cfg(test)]
pub fn theoretical_speed(_level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// `create::api::kinetics::face_speed`: signed RPM on `face` of the kinetic block at `pos`.
#[cfg(not(test))]
pub fn face_speed(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
) -> Option<f32> {
    create::api::kinetics::face_speed(host, level, pos, face)
}

#[cfg(test)]
pub fn face_speed(
    _host: &dyn ServerHost,
    _level: LevelRef,
    _pos: [i32; 3],
    _face: Direction,
) -> Option<f32> {
    None
}

/// `create::api::kinetics::stress`: the network's stress impact, capacity, and overstressed flag.
#[cfg(not(test))]
pub fn stress(level: LevelRef, pos: [i32; 3]) -> Option<NetworkStress> {
    create::api::kinetics::stress(level, pos).map(|s| NetworkStress {
        impact: s.applied,
        capacity: s.capacity,
        overstressed: s.overstressed,
    })
}

#[cfg(test)]
pub fn stress(_level: LevelRef, _pos: [i32; 3]) -> Option<NetworkStress> {
    None
}

/// `create::api::kinetics::refresh`: re-query a registered addon kinetic part at `pos`.
#[cfg(not(test))]
pub fn refresh(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    create::api::kinetics::refresh(host, level, pos)
}

#[cfg(test)]
pub fn refresh(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> bool {
    false
}

/// Client-side synced kinetic speed (`create::api::kinetics::client::speed`).
#[cfg(not(test))]
pub fn client_speed(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::client::speed(host, level, pos)
}

#[cfg(test)]
pub fn client_speed(_host: &dyn ClientHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// Client-side synced theoretical speed (`create::api::kinetics::client::theoretical_speed`).
#[cfg(not(test))]
pub fn client_theoretical_speed(
    host: &dyn ClientHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<f32> {
    create::api::kinetics::client::theoretical_speed(host, level, pos)
}

#[cfg(test)]
pub fn client_theoretical_speed(
    _host: &dyn ClientHost,
    _level: LevelRef,
    _pos: [i32; 3],
) -> Option<f32> {
    None
}

/// Client-side synced overstressed flag (`create::api::kinetics::client::overstressed`).
#[cfg(not(test))]
pub fn client_overstressed(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> Option<bool> {
    create::api::kinetics::client::overstressed(host, level, pos)
}

#[cfg(test)]
pub fn client_overstressed(
    _host: &dyn ClientHost,
    _level: LevelRef,
    _pos: [i32; 3],
) -> Option<bool> {
    None
}

/// The fastest turning shaft end among the six neighbours facing `pos`, in absolute RPM.
pub fn adjacent_face_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0_f32;
    for (offset, facing_us) in [
        ([1, 0, 0], Direction::West),
        ([-1, 0, 0], Direction::East),
        ([0, 1, 0], Direction::Down),
        ([0, -1, 0], Direction::Up),
        ([0, 0, 1], Direction::North),
        ([0, 0, -1], Direction::South),
    ] {
        let nb = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if let Some(rpm) = face_speed(host, level, nb, facing_us) {
            best = best.max(rpm.abs());
        }
    }
    best
}

/// Absolute RPM at `pos` when `pos` itself is a kinetic part, falling back to `adjacent_face_rpm`
/// only if `pos` is not registered as a part. When `pos` IS a kinetic part (even overstressed at
/// 0 RPM), its own speed is authoritative!
pub fn own_or_adjacent_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    if let Some(rpm) = speed(host, level, pos) {
        rpm.abs()
    } else {
        adjacent_face_rpm(host, level, pos)
    }
}

/// Parse a `facing` blockstate property value into a `Direction`.
pub fn parse_direction(s: &str) -> Option<Direction> {
    match s {
        "down" => Some(Direction::Down),
        "up" => Some(Direction::Up),
        "north" => Some(Direction::North),
        "south" => Some(Direction::South),
        "west" => Some(Direction::West),
        "east" => Some(Direction::East),
        _ => None,
    }
}

/// Opposite of a `Direction`.
pub fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

/// Parse an `axis` blockstate property value (`"x"`, `"y"`, `"z"`) into `create::api::kinetics::Axis`.
#[cfg(not(test))]
pub fn parse_axis(s: &str) -> Option<create::api::kinetics::Axis> {
    use create::api::kinetics::Axis;
    match s {
        "x" => Some(Axis::X),
        "y" => Some(Axis::Y),
        "z" => Some(Axis::Z),
        _ => None,
    }
}

/// Axis perpendicular to a horizontal facing (the horizontal axis of a mill/press shaft).
#[cfg(not(test))]
pub fn horizontal_perpendicular_axis(facing: &str) -> create::api::kinetics::Axis {
    use create::api::kinetics::Axis;
    match facing {
        "north" | "south" => Axis::X,
        _ => Axis::Z,
    }
}

/// Axis aligned with a facing direction.
#[cfg(not(test))]
pub fn axis_of_direction(d: Direction) -> create::api::kinetics::Axis {
    use create::api::kinetics::Axis;
    match d {
        Direction::East | Direction::West => Axis::X,
        Direction::Up | Direction::Down => Axis::Y,
        Direction::North | Direction::South => Axis::Z,
    }
}

/// `KineticBlockEntity.convertToDirection`: a motor's speed setting as speed
/// along the axis of the face it turns, negated for a face on the axis'
/// negative side (down, north, west).
pub fn convert_to_direction(speed: f32, facing: Direction) -> f32 {
    match facing {
        Direction::Up | Direction::South | Direction::East => speed,
        Direction::Down | Direction::North | Direction::West => -speed,
    }
}

// ---------------------------------------------------------------------------------------------
// The client (`create::api::kinetics::client`, PR3): drawing a registered part turning in step
// with Create's own shafts and cogs, as `KineticBlockEntityRenderer` does.
// ---------------------------------------------------------------------------------------------

/// The axis a drawn part turns on (`create::api::kinetics::Axis`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnAxis {
    X,
    Y,
    Z,
}

impl TurnAxis {
    /// The axis `d` lies on.
    pub fn of(d: Direction) -> Self {
        match d {
            Direction::East | Direction::West => Self::X,
            Direction::Up | Direction::Down => Self::Y,
            Direction::North | Direction::South => Self::Z,
        }
    }

    /// An `axis` property's value (`"x"`, `"y"`, `"z"`).
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "x" => Some(Self::X),
            "y" => Some(Self::Y),
            "z" => Some(Self::Z),
            _ => None,
        }
    }

    /// The `axis` property's value.
    pub fn name(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }

    /// The face at the axis' positive end (`Direction.fromAxisAndDirection(axis, POSITIVE)`).
    pub fn positive(self) -> Direction {
        match self {
            Self::X => Direction::East,
            Self::Y => Direction::Up,
            Self::Z => Direction::South,
        }
    }

    /// The unit vector along the axis.
    pub fn vector(self) -> [f32; 3] {
        match self {
            Self::X => [1.0, 0.0, 0.0],
            Self::Y => [0.0, 1.0, 0.0],
            Self::Z => [0.0, 0.0, 1.0],
        }
    }
}

/// A `facing` property's value.
pub fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

/// The value of property `name` of `state` (`"north"` for `facing`), on a client.
pub fn state_property(host: &dyn ClientHost, state: BlockState, name: &str) -> Option<String> {
    use mod_api::HostBlockStates;
    state
        .property(&host.block_states(), name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

/// The `facing` (or, failing that, `horizontal_facing`) of `state`, on a client.
pub fn state_facing(host: &dyn ClientHost, state: BlockState) -> Option<Direction> {
    state_property(host, state, "facing")
        .or_else(|| state_property(host, state, "horizontal_facing"))
        .and_then(|f| parse_direction(&f))
}

/// The `axis` of `state`, on a client.
pub fn state_axis(host: &dyn ClientHost, state: BlockState) -> Option<TurnAxis> {
    state_property(host, state, "axis").and_then(|a| TurnAxis::parse(&a))
}

/// The client's level, as a block entity's draw reads it.
pub fn client_level(host: &dyn ClientHost) -> Option<LevelRef> {
    host.level(host.dimension())
}

/// `create::api::kinetics::client::face_speed`: the speed the block at `pos` was last sent,
/// with its ratio for `face` (a gearbox's reversed ends). `None` for a face without a shaft end.
#[cfg(not(test))]
pub fn client_face_speed(
    host: &dyn ClientHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
) -> Option<f32> {
    create::api::kinetics::client::face_speed(host, level, pos, face)
}

#[cfg(test)]
pub fn client_face_speed(
    _host: &dyn ClientHost,
    _level: LevelRef,
    _pos: [i32; 3],
    _face: Direction,
) -> Option<f32> {
    None
}

/// `create::api::kinetics::client::flash_color`: the ARGB overstress (red) or recovery (green)
/// tint Create gives turning parts for a few ticks; `None` while it isn't flashing.
#[cfg(not(test))]
pub fn flash_color(pos: [i32; 3]) -> Option<u32> {
    create::api::kinetics::client::flash_color(pos)
}

#[cfg(test)]
pub fn flash_color(_pos: [i32; 3]) -> Option<u32> {
    None
}

/// `create::api::kinetics::synced_keys`: Create's keys of a registered block's block entity
/// `data` its clients read. A block entity part that sends an update tag of its own puts these in
/// it, or the client sees no speed for the block (no spinning parts, no goggles).
#[cfg(not(test))]
pub fn synced_keys(data: &Compound) -> Compound {
    create::api::kinetics::synced_keys(data)
}

#[cfg(test)]
pub fn synced_keys(_data: &Compound) -> Compound {
    Compound::new()
}

/// An update tag of a block entity's own, with Create's keys put in (`synced_keys`).
pub fn with_synced_keys(data: &Compound, mut own: Compound) -> Compound {
    for (k, v) in synced_keys(data) {
        own.insert(k, v);
    }
    own
}

/// `create::api::kinetics::client::spin`: what is drawn next, until `draw.still()`, turns about
/// `axis` through the block's centre at `rpm`, from the angle Create's shaft (or, with
/// `large_cog`, large cogwheel) at `pos` starts from, so it meshes with Create's parts.
#[cfg(not(test))]
pub fn spin(
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    axis: TurnAxis,
    large_cog: bool,
    rpm: f32,
) {
    use create::api::kinetics::{Axis, Cog};
    let axis = match axis {
        TurnAxis::X => Axis::X,
        TurnAxis::Y => Axis::Y,
        TurnAxis::Z => Axis::Z,
    };
    let cog = if large_cog { Cog::Large } else { Cog::None };
    create::api::kinetics::client::spin(draw, pos, axis, cog, rpm);
}

#[cfg(test)]
pub fn spin(
    _draw: &mut dyn BlockEntityDrawContext,
    _pos: [i32; 3],
    _axis: TurnAxis,
    _large_cog: bool,
    _rpm: f32,
) {
}

/// `create::api::kinetics::client::rotation_offset`: the angle in degrees Create's shaft (or large
/// cogwheel) about `axis` at `pos` starts from.
#[cfg(not(test))]
pub fn rotation_offset(pos: [i32; 3], axis: TurnAxis, large_cog: bool) -> f32 {
    use create::api::kinetics::{Axis, Cog};
    let axis = match axis {
        TurnAxis::X => Axis::X,
        TurnAxis::Y => Axis::Y,
        TurnAxis::Z => Axis::Z,
    };
    let cog = if large_cog { Cog::Large } else { Cog::None };
    create::api::kinetics::client::rotation_offset(pos, axis, cog)
}

#[cfg(test)]
pub fn rotation_offset(_pos: [i32; 3], _axis: TurnAxis, _large_cog: bool) -> f32 {
    0.0
}

/// The angle in degrees, `0..360`, a part [`spin`] turns stands at this frame
/// (`KineticBlockEntityRenderer.getAngleForBe`), for what is drawn frame by frame from it.
pub fn turned_angle(
    draw: &dyn BlockEntityDrawContext,
    pos: [i32; 3],
    axis: TurnAxis,
    large_cog: bool,
    rpm: f32,
) -> f32 {
    let turned = (draw.animation_time() * f64::from(rpm) * 0.3).rem_euclid(360.0) as f32;
    (turned + rotation_offset(pos, axis, large_cog)).rem_euclid(360.0)
}

/// Draws block state `state` (`create:shaft[axis=x]`) under the pose, in the overstress flash's
/// tint while there is one (`kineticRotationTransform`'s colour). False for an unknown state.
pub fn draw_state(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    state: &str,
    pos: [i32; 3],
) -> bool {
    host.block_state_id(state)
        .is_some_and(|st| draw_block_state(host, draw, st, pos))
}

/// [`draw_state`] for a state already looked up.
pub fn draw_block_state(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    state: BlockState,
    pos: [i32; 3],
) -> bool {
    if let Some(color) = flash_color(pos)
        && let Ok(model) = host.render_assets().block_state_model(state)
        && draw
            .terrain_model(model, TerrainModelOptions::default().with_color(color))
            .is_ok()
    {
        return true;
    }
    draw.block(state)
}

/// The block's own state turning about `axis` at `rpm`, for a block the chunk doesn't draw
/// (`ENTITYBLOCK_ANIMATED`) whose whole model turns, as `KineticBlockEntityRenderer` draws
/// `getRenderedBlockState`.
pub fn draw_own_turning(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    state: BlockState,
    axis: TurnAxis,
    large_cog: bool,
    rpm: f32,
) -> bool {
    spin(draw, pos, axis, large_cog, rpm);
    let drew = draw_block_state(host, draw, state, pos);
    draw.still();
    drew
}

/// Draws `state` turning about `axis` at `rpm` (see [`spin`]).
pub fn draw_state_turning(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    state: &str,
    axis: TurnAxis,
    large_cog: bool,
    rpm: f32,
) -> bool {
    spin(draw, pos, axis, large_cog, rpm);
    let drew = draw_state(host, draw, state, pos);
    draw.still();
    drew
}

/// Create's shaft along `axis`, turning at `rpm` (`KineticBlockEntityRenderer.shaft`).
pub fn draw_shaft(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    axis: TurnAxis,
    rpm: f32,
) -> bool {
    let state = format!("create:shaft[axis={}]", axis.name());
    draw_state_turning(host, draw, pos, &state, axis, false, rpm)
}

/// Create's half shaft reaching out of `face`, turning at `rpm` (`AllPartialModels.SHAFT_HALF`
/// drawn with `CachedBuffers.partialFacing`).
pub fn draw_half_shaft(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    face: Direction,
    rpm: f32,
) -> bool {
    let state = format!("create:part_shaft_half[facing={}]", direction_name(face));
    draw_state_turning(host, draw, pos, &state, TurnAxis::of(face), false, rpm)
}

/// One of Create's partial models (`part_cogwheel_shaftless`, `part_bearing_top`), drawn as its
/// `create:part_*` block faces `facing`, turning about `axis` at `rpm`.
pub fn draw_create_partial(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    partial: &str,
    facing: Direction,
    axis: TurnAxis,
    large_cog: bool,
    rpm: f32,
) -> bool {
    let state = format!("create:{partial}[facing={}]", direction_name(facing));
    draw_state_turning(host, draw, pos, &state, axis, large_cog, rpm)
}

/// Create's cogwheel without its shaft (`AllPartialModels.SHAFTLESS_COGWHEEL`, or the large one),
/// about `axis` at `rpm`.
pub fn draw_shaftless_cog(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    axis: TurnAxis,
    large: bool,
    rpm: f32,
) -> bool {
    let partial = if large {
        "part_large_cogwheel_shaftless"
    } else {
        "part_cogwheel_shaftless"
    };
    draw_create_partial(host, draw, pos, partial, axis.positive(), axis, large, rpm)
}

/// A half shaft on every face of `faces` that has a shaft end, each turning at the speed the
/// block at `pos` gives that face (`client_face_speed`: a gearbox's ends turn back). True when
/// any was drawn.
pub fn draw_half_shafts(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    faces: &[Direction],
) -> bool {
    let Some(level) = client_level(host) else {
        return false;
    };
    let mut drew = false;
    for &face in faces {
        if let Some(rpm) = client_face_speed(host, level, pos, face) {
            drew |= draw_half_shaft(host, draw, pos, face, rpm);
        }
    }
    drew
}

/// Create's shaft through the block along each axis with a shaft end on either face, at the
/// block's speed (`ShaftRenderer`). True when any was drawn.
pub fn draw_shaft_through(
    host: &dyn ClientHost,
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
) -> bool {
    let Some(level) = client_level(host) else {
        return false;
    };
    let rpm = client_speed(host, level, pos).unwrap_or(0.0);
    let mut drew = false;
    for axis in [TurnAxis::X, TurnAxis::Y, TurnAxis::Z] {
        let positive = axis.positive();
        if client_face_speed(host, level, pos, positive).is_some()
            || client_face_speed(host, level, pos, opposite(positive)).is_some()
        {
            drew |= draw_shaft(host, draw, pos, axis, rpm);
        }
    }
    drew
}

/// Every direction, in `Direction`'s order.
pub const ALL_DIRECTIONS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// The speed in RPM the block at `pos` was last sent (0 when it has sent none).
pub fn client_rpm(host: &dyn ClientHost, pos: [i32; 3]) -> f32 {
    client_level(host)
        .and_then(|level| client_speed(host, level, pos))
        .unwrap_or(0.0)
}

/// Keeps what the draw drew (its spinning parts turn on the animation clock with no new submit)
/// unless the block is flashing, whose tint fades frame by frame.
pub fn keep_unless_flashing(draw: &mut dyn BlockEntityDrawContext, pos: [i32; 3]) {
    if flash_color(pos).is_none() {
        draw.keep();
    }
}

/// Turns what is drawn next from a model at rest facing south (as Create's partials are made) to
/// face `facing` (`CachedBuffers.rotateToFace`: `AngleHelper.horizontalAngle`, then
/// `verticalAngle`, about the block's centre).
pub fn rotate_to_face(draw: &mut dyn BlockEntityDrawContext, facing: Direction) {
    let horizontal = match facing {
        Direction::South | Direction::Up | Direction::Down => 0.0,
        Direction::West => 90.0,
        Direction::North => 180.0,
        Direction::East => 270.0,
    };
    // `horizontalAngle` negates an X-axis facing's `toYRot`.
    let horizontal = match facing {
        Direction::East | Direction::West => -horizontal,
        _ => horizontal,
    };
    let vertical = match facing {
        Direction::Up => -90.0,
        Direction::Down => 90.0,
        _ => 0.0,
    };
    if horizontal != 0.0 {
        draw.rotate_about([0.0, 1.0, 0.0], horizontal, [0.5; 3]);
    }
    if vertical != 0.0 {
        draw.rotate_about([1.0, 0.0, 0.0], vertical, [0.5; 3]);
    }
}

/// The mod's standalone (partial) models: registered in `standalone_models`, resolved in
/// `model_baking_completed`, drawn by [`draw_model`].
static MODELS: Mutex<Vec<(&'static str, ModelRef)>> = Mutex::new(Vec::new());

/// Asks the game to bake each of `ids` (`mymod:block/motor/rotor`), which no blockstate names.
pub fn register_models(event: &mut StandaloneModelsEvent<'_>, ids: &[&'static str]) {
    for id in ids {
        event.register_model(*id);
    }
}

/// Looks `ids` up again after a resource load (`model_baking_completed`).
pub fn resolve_models(host: &dyn ClientHost, ids: &[&'static str]) {
    let resolved: Vec<_> = ids
        .iter()
        .filter_map(|id| {
            let ident = Identifier::parse(id).ok()?;
            Some((*id, host.render_assets().model(&ident).ok()?))
        })
        .collect();
    if let Ok(mut models) = MODELS.lock() {
        *models = resolved;
    }
}

/// The resolved standalone model `id`.
pub fn model(id: &str) -> Option<ModelRef> {
    MODELS
        .lock()
        .ok()?
        .iter()
        .find(|(i, _)| *i == id)
        .map(|(_, m)| *m)
}

/// Draws standalone model `id` under the pose, in the overstress flash's tint while there is one.
pub fn draw_model(draw: &mut dyn BlockEntityDrawContext, id: &str, pos: [i32; 3]) -> bool {
    let Some(m) = model(id) else {
        return false;
    };
    if let Some(color) = flash_color(pos)
        && draw
            .terrain_model(m, TerrainModelOptions::default().with_color(color))
            .is_ok()
    {
        return true;
    }
    draw.model(m, 0xFFFF_FFFF).is_ok()
}

/// Draws standalone model `id`, turned from facing south to face `facing`, turning about `axis`
/// at `rpm` (see [`spin`]).
pub fn draw_model_turning(
    draw: &mut dyn BlockEntityDrawContext,
    pos: [i32; 3],
    id: &str,
    facing: Option<Direction>,
    axis: TurnAxis,
    large_cog: bool,
    rpm: f32,
) -> bool {
    spin(draw, pos, axis, large_cog, rpm);
    draw.push();
    if let Some(f) = facing {
        rotate_to_face(draw, f);
    }
    let drew = draw_model(draw, id, pos);
    draw.pop();
    draw.still();
    drew
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_motors_speed_follows_its_facing() {
        // Create's convertToDirection: faces on the positive side of their
        // axis keep the sign, the negative ones flip it.
        for face in [Direction::Up, Direction::South, Direction::East] {
            assert_eq!(convert_to_direction(16.0, face), 16.0, "{face:?}");
        }
        for face in [Direction::Down, Direction::North, Direction::West] {
            assert_eq!(convert_to_direction(16.0, face), -16.0, "{face:?}");
        }
    }
}
