//! The nixie displays (`GenericNixieDisplayBlock`, `NixieBoardBlockNixie`,
//! `GenericNixieDisplayBlockEntity`): orientation and connection states, a block entity
//! keeping the display data, and the walk along a connected display that dyeing follows.
//!
//! The text a nixie shows is not ported (see the README): the block entity keeps upstream's
//! display option and text index, and the text components (`DynamicComponent`) have no SDK
//! counterpart.

use mod_api::{
    BlockEntityEvent, BlockEntityPart, BlockEntityUpdateTagEvent, BlockPart, BlockState,
    BlockUpdateFlags, Compound, Direction, HostBlockStates, HostSide, InteractionResult,
    LevelRef, LevelSide, PlacementSource, Registrar, ServerHost,
    StateForPlacementEvent, Tag, UpdateShapeEvent, UseItemOnEvent,
};

pub const NIXIE_BOARD: &str = "bits_n_bobs:nixie_board";
pub const LARGE_NIXIE_TUBE: &str = "bits_n_bobs:large_nixie_tube";

/// `GenericNixieDisplayBlockEntity.MAX_STRUCTURE_LENGTH`: how far a display walk goes.
pub const MAX_STRUCTURE_LENGTH: usize = 100;

/// `GenericNixieDisplayBlockEntity.ConfigurableDisplayOptions`, by name.
pub const DISPLAY_OPTIONS: [&str; 4] = ["NONE", "ALWAYS_UP", "DOUBLE_CHAR", "DOUBLE_CHAR_DOUBLE_LINES"];

fn is_dye(name: &str) -> bool {
    crate::chairs::DYE_COLORS.contains(&name)
}

/// Whether `id` is a nixie board (the base or a dyed one).
pub fn is_nixie_board(id: &str) -> bool {
    id == NIXIE_BOARD
        || id
            .strip_prefix("bits_n_bobs:")
            .and_then(|p| p.strip_suffix("_nixie_board"))
            .is_some_and(is_dye)
}

/// Whether `id` is a large nixie tube (the base or a dyed one).
pub fn is_large_nixie_tube(id: &str) -> bool {
    id == LARGE_NIXIE_TUBE
        || id
            .strip_prefix("bits_n_bobs:")
            .and_then(|p| p.strip_suffix("_large_nixie_tube"))
            .is_some_and(is_dye)
}

/// Whether `id` is one of the nixie display blocks.
pub fn is_nixie(id: &str) -> bool {
    is_nixie_board(id) || is_large_nixie_tube(id)
}

/// The axis a direction lies on, as `Direction.Axis`.
pub fn axis_of(direction: Direction) -> u8 {
    let n = direction.normal();
    if n[0] != 0 { 0 } else if n[1] != 0 { 1 } else { 2 }
}

/// The look vector of `yaw`/`pitch` in degrees, as `Entity.getViewVector`.
pub fn look_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let yaw = f64::from(yaw).to_radians();
    let pitch = f64::from(pitch).to_radians();
    let cos_pitch = pitch.cos();
    [-yaw.sin() * cos_pitch, -pitch.sin(), yaw.cos() * cos_pitch]
}

/// `BlockPlaceContext.getNearestLookingDirection`: the direction closest to the look vector
/// (`Direction.approximateNearest`, vanilla's order and tie-breaking).
pub fn nearest_looking(look: [f64; 3]) -> Direction {
    let mut best = f32::from_bits(1);
    let mut result = Direction::North;
    for direction in Direction::ALL {
        let n = direction.normal();
        let dot =
            (look[0] * f64::from(n[0]) + look[1] * f64::from(n[1]) + look[2] * f64::from(n[2])) as f32;
        if dot > best {
            best = dot;
            result = direction;
        }
    }
    result
}

/// `GenericNixieDisplayBlock.getStateForPlacement`: the clicked surface is the facing, and
/// the orientation is the nearest looking direction, turned away from the player
/// (`getOpposite`), picked among the directions off the surface's axis when they share one.
pub fn nixie_placement(surface: Direction, look: [f64; 3]) -> (Direction, Direction) {
    let mut facing = nearest_looking(look);
    if axis_of(facing) == axis_of(surface) {
        // `Arrays.stream(Direction.values()).filter(axis != surface).min(distanceToSqr(look))`
        facing = Direction::ALL
            .into_iter()
            .filter(|dir| axis_of(*dir) != axis_of(surface))
            .min_by(|a, b| {
                let dist = |d: Direction| {
                    let n = d.normal();
                    let n = [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])];
                    let d = [n[0] - look[0], n[1] - look[1], n[2] - look[2]];
                    d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
                };
                dist(*a).total_cmp(&dist(*b))
            })
            .unwrap_or(Direction::North);
    }
    (surface, facing.opposite())
}

/// `DoubleOrientedDirections.getLeft`: the cross product of up and front, negated.
pub fn nixie_left(up: Direction, front: Direction) -> Direction {
    let cross = |a: [i32; 3], b: [i32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let c = cross(up.normal(), front.normal());
    Direction::ALL
        .into_iter()
        .find(|d| d.normal() == c)
        .unwrap_or(Direction::North)
        .opposite()
}

/// The parts of a nixie display state that decide connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisplayState {
    pub board: bool,
    pub facing: Direction,
    pub orientation: Direction,
}

/// `areStatesComprableForConnection`: same kind (board or tube), facing and orientation.
pub fn comparable_for_connection(a: DisplayState, b: DisplayState) -> bool {
    a.board == b.board && a.facing == b.facing && a.orientation == b.orientation
}

const FACING_NAMES: [&str; 6] = ["down", "up", "north", "south", "west", "east"];

pub fn direction_index(direction: Direction) -> Option<usize> {
    Direction::ALL.iter().position(|d| *d == direction)
}

pub fn index_direction(index: usize) -> Direction {
    Direction::ALL[index.min(5)]
}

pub fn facing_name(direction: Direction) -> &'static str {
    FACING_NAMES[direction_index(direction).unwrap_or(2)]
}

fn direction_property(
    state: BlockState,
    facts: &dyn mod_api::BlockMetadata,
    name: &str,
) -> Option<Direction> {
    state
        .property(facts, name)
        .ok()
        .flatten()
        .and_then(|v| FACING_NAMES.iter().position(|n| *n == v))
        .map(index_direction)
}

fn display_of(id: &str, state: BlockState, facts: &dyn mod_api::BlockMetadata) -> Option<DisplayState> {
    if !is_nixie(id) {
        return None;
    }
    Some(DisplayState {
        board: is_nixie_board(id),
        facing: direction_property(state, facts, "facing").unwrap_or(Direction::North),
        orientation: direction_property(state, facts, "orientation").unwrap_or(Direction::North),
    })
}

// ---------------------------------------------------------------------------------------------
// The block entity's data

/// The display data kept in the block entity's saved payload, under upstream's keys.
/// The text components are not ported.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplayData {
    /// `CustomTextIndex`: the display position's first character in the row.
    pub text_index: i32,
    /// `CurrentDisplayOption`, one of [`DISPLAY_OPTIONS`].
    pub option: String,
}

pub const TEXT_INDEX_KEY: &str = "CustomTextIndex";
pub const DISPLAY_OPTION_KEY: &str = "CurrentDisplayOption";

impl DisplayData {
    /// The data a nixie block entity starts with (`NONE`, index 0).
    pub fn new() -> Self {
        Self { text_index: 0, option: DISPLAY_OPTIONS[0].to_owned() }
    }

    /// `GenericNixieDisplayBlockEntity.read`, for the two ported fields: an unknown option
    /// falls back to `NONE`, as upstream's catch does.
    pub fn read(tag: &Compound) -> Self {
        let text_index = match tag.get(&TEXT_INDEX_KEY.into()) {
            Some(Tag::Int(n)) => *n,
            _ => 0,
        };
        let option = match tag.get(&DISPLAY_OPTION_KEY.into()) {
            Some(Tag::String(s)) => {
                let name = s.to_string_lossy();
                if DISPLAY_OPTIONS.contains(&name.as_str()) {
                    name
                } else {
                    DISPLAY_OPTIONS[0].to_owned()
                }
            }
            _ => DISPLAY_OPTIONS[0].to_owned(),
        };
        Self { text_index, option }
    }

    /// `GenericNixieDisplayBlockEntity.write`, for the two ported fields.
    pub fn write(&self, tag: &mut Compound) {
        tag.insert(TEXT_INDEX_KEY.into(), Tag::Int(self.text_index));
        tag.insert(DISPLAY_OPTION_KEY.into(), Tag::String(self.option.as_str().into()));
    }

    pub fn to_compound(&self) -> Compound {
        let mut tag = Compound::new();
        self.write(&mut tag);
        tag
    }
}

/// The reader of a saved payload, with upstream's option validation.
pub fn option_index(option: &str) -> Option<usize> {
    DISPLAY_OPTIONS.iter().position(|o| *o == option)
}

// ---------------------------------------------------------------------------------------------
// The walk along a connected display

/// A display found by [`walk_nixies`]: its position and data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundDisplay {
    pub pos: [i32; 3],
    pub data: DisplayData,
}

/// `GenericNixieDisplayBlockEntity.findControllerBlockEntity` and
/// `applyToEachElementOfThisStructure`, over a real level: the leftmost block of the display
/// the one at `start` belongs to, then every block rightward while the states stay comparable,
/// at most [`MAX_STRUCTURE_LENGTH`]. Returns the controller's position and the displays.
pub fn walk_nixies(host: &mut dyn ServerHost, level: LevelRef, start: [i32; 3]) -> Vec<FoundDisplay> {
    let Some(start_state) = level.block_state(&*host, start) else {
        return Vec::new();
    };
    let Some(start_display) = display_of(
        start_state.block().id(&*host).unwrap_or_default(),
        start_state,
        &host.block_states(),
    ) else {
        return Vec::new();
    };
    let left = nixie_left(start_display.facing, start_display.orientation);
    let right = left.opposite();

    // Find the controller: the last comparable display to the left.
    let mut controller = start;
    let mut pos = start;
    for _ in 0..MAX_STRUCTURE_LENGTH {
        let n = left.normal();
        pos = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
        let comparable = level
            .block_state(&*host, pos)
            .and_then(|state| {
                display_of(
                    state.block().id(&*host).unwrap_or_default(),
                    state,
                    &host.block_states(),
                )
            })
            .is_some_and(|display| comparable_for_connection(start_display, display));
        if !comparable {
            break;
        }
        controller = pos;
    }

    // Then walk right from it, comparing against the controller's state as upstream does.
    let controller_display = level
        .block_state(&*host, controller)
        .and_then(|state| {
            display_of(
                state.block().id(&*host).unwrap_or_default(),
                state,
                &host.block_states(),
            )
        })
        .unwrap_or(start_display);
    let mut found = Vec::new();
    let mut pos = controller;
    for _ in 0..MAX_STRUCTURE_LENGTH {
        let Some(state) = level.block_state(&*host, pos) else { break };
        let Some(display) = display_of(
            state.block().id(&*host).unwrap_or_default(),
            state,
            &host.block_states(),
        ) else {
            break;
        };
        if !comparable_for_connection(controller_display, display) {
            break;
        }
        let Some(entity) = host.block_entity(level, pos) else { break };
        let Some(tag) = entity.data(&*host) else { break };
        found.push(FoundDisplay { pos, data: DisplayData::read(&tag) });
        let n = right.normal();
        pos = [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]];
    }
    found
}

/// The pure part of the walk, for tests: from a start index along a row of states, the
/// controller's index and the indices walked right.
pub fn walk_indices(states: &[Option<DisplayState>], start: usize) -> Vec<usize> {
    let Some(start_display) = states.get(start).copied().flatten() else {
        return Vec::new();
    };
    let mut controller = start;
    let mut i = start;
    while i > 0 {
        i -= 1;
        match states.get(i).copied().flatten() {
            Some(display) if comparable_for_connection(start_display, display) => controller = i,
            _ => break,
        }
    }
    let mut out = Vec::new();
    let mut i = controller;
    while let Some(Some(display)) = states.get(i).copied() {
        if !comparable_for_connection(start_display, display) {
            break;
        }
        out.push(i);
        i += 1;
    }
    out
}

// ---------------------------------------------------------------------------------------------
// The parts

struct NixiePart;

#[mod_api::sunrise_part]
impl BlockPart for NixiePart {
    /// `GenericNixieDisplayBlock.getStateForPlacement`.
    fn state_for_placement(
        &self,
        level: LevelSide<'_>,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let host = match level {
            LevelSide::Server(host) => host,
            LevelSide::Client(host) => host,
        };
        let id = host.state_block(event.state)?;
        if !is_nixie(id) {
            return None;
        }
        let context = event.context;
        let look = match context.source {
            PlacementSource::Player { yaw, pitch, .. } => look_vector(yaw, pitch),
            PlacementSource::Directional { direction } => {
                let n = direction.normal();
                [f64::from(n[0]), f64::from(n[1]), f64::from(n[2])]
            }
            _ => return None,
        };
        let (facing, orientation) = nixie_placement(context.face, look);
        let facts = host.block_states();
        let state = event.state;
        let state = state.with(&facts, "facing", facing_name(facing)).ok()?;
        let state = state.with(&facts, "orientation", facing_name(orientation)).ok()?;
        Some(Some(state))
    }

    /// `NixieBoardBlockNixie.updateShape`: each side says whether its neighbour is comparable.
    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let id = level.state_block(event.state)?;
        if !is_nixie_board(id) {
            return None;
        }
        let facts = level.block_states();
        let display = display_of(id, event.state, &facts)?;
        let neighbour_id = level.state_block(event.neighbour)?;
        let neighbour = DisplayState {
            board: is_nixie_board(neighbour_id),
            facing: direction_property(event.neighbour, &facts, "facing")
                .unwrap_or(Direction::North),
            orientation: direction_property(event.neighbour, &facts, "orientation")
                .unwrap_or(Direction::North),
        };
        let connected = comparable_for_connection(display, neighbour);
        let left = nixie_left(display.facing, display.orientation);
        let property = if event.direction == left {
            "left"
        } else if event.direction == left.opposite() {
            "right"
        } else if event.direction == display.facing.opposite() {
            "bottom"
        } else if event.direction == display.facing {
            "top"
        } else {
            return None;
        };
        event
            .state
            .with(&facts, property, if connected { "true" } else { "false" })
            .ok()
    }

    /// `GenericNixieDisplayBlock.useItemOn`: a dye recolours the whole connected display,
    /// each block's display data kept.
    fn use_item_on(&self, host: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        let held = stack
            .item()
            .id(match &host {
                HostSide::Server(server) => *server,
                HostSide::Client(client) => *client,
            })
            .map(str::to_owned)?;
        let HostSide::Server(host) = host else {
            // Upstream answers SUCCESS on the client without changing anything.
            return Some(InteractionResult::Success);
        };
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        let id = state.block().id(&*host)?;
        if !is_nixie(id) {
            return None;
        }
        let new_id = dyed_variant(id, &held)?;
        if new_id == id {
            return None;
        }
        let mut changed = false;
        for found in walk_nixies(host, level, click.pos) {
            let Some(state) = level.block_state(&*host, found.pos) else { continue };
            let Some(current_id) = state.block().id(&*host).map(str::to_owned) else { continue };
            let Some(dyed_id) = dyed_variant(&current_id, &held) else { continue };
            if dyed_id == current_id {
                continue;
            }
            let Some(key) = host.block_key(&dyed_id) else { continue };
            let facts = host.block_states();
            let Some(mut next) = host.block_state_default(key) else { continue };
            let mut visit = |name: &str, value: &str| {
                if let Ok(s) = next.with(&facts, name, value) {
                    next = s;
                }
            };
            let _ = state.visit_properties(&facts, &mut visit);
            if level
                .set_block(
                    host,
                    found.pos,
                    next,
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                )
                .is_ok()
            {
                changed = true;
                if let Some(entity) = host.block_entity(level, found.pos) {
                    let _ = entity.merge_data(host, found.data.to_compound());
                }
            }
        }
        changed.then_some(InteractionResult::Success)
    }
}

/// The dyed variant of a nixie block for a dye item (`minecraft:red_dye` ->
/// `bits_n_bobs:red_nixie_board` or `.._large_nixie_tube`), or None.
pub fn dyed_variant(id: &str, dye_item: &str) -> Option<String> {
    let color = dye_item.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
    if !is_dye(color) {
        return None;
    }
    if is_nixie_board(id) {
        Some(format!("bits_n_bobs:{color}_nixie_board"))
    } else if is_large_nixie_tube(id) {
        Some(format!("bits_n_bobs:{color}_large_nixie_tube"))
    } else {
        None
    }
}

/// The block entity: its starting payload and its synced fields.
struct NixieEntityPart;

#[mod_api::sunrise_part]
impl BlockPart for NixieEntityPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for NixieEntityPart {
    /// A new display starts as `NONE` with no text.
    fn block_entity(&self, _level: LevelSide<'_>, event: &mut BlockEntityEvent<'_>) -> Option<Compound> {
        is_nixie(event.block).then(|| DisplayData::new().to_compound())
    }

    /// The display data a client needs.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let nbt = event.entity.nbt();
        let mut tag = Compound::new();
        for key in [TEXT_INDEX_KEY, DISPLAY_OPTION_KEY] {
            if let Some(value) = nbt.get(&key.into()) {
                tag.insert(key.into(), value.clone());
            }
        }
        Some(tag)
    }
}

pub fn register(r: &mut dyn Registrar) {
    let mut ids: Vec<String> = vec![NIXIE_BOARD.into(), LARGE_NIXIE_TUBE.into()];
    for color in crate::chairs::DYE_COLORS {
        ids.push(format!("bits_n_bobs:{color}_nixie_board"));
        ids.push(format!("bits_n_bobs:{color}_large_nixie_tube"));
    }
    for id in &ids {
        let key = r.block_key(id);
        r.block_part(key, NixiePart);
    }
    let id_refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    let kind = r.block_entity_type("nixie_display").blocks(&id_refs).build();
    let _ = r.block_entity_part(&kind, NixieEntityPart);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nixie_families_are_recognized() {
        assert!(is_nixie_board("bits_n_bobs:nixie_board"));
        assert!(is_nixie_board("bits_n_bobs:red_nixie_board"));
        assert!(is_large_nixie_tube("bits_n_bobs:large_nixie_tube"));
        assert!(is_large_nixie_tube("bits_n_bobs:black_large_nixie_tube"));
        assert!(!is_nixie("bits_n_bobs:red_chair"));
        assert!(!is_nixie_board("bits_n_bobs:red_large_nixie_tube"));
        assert!(!is_nixie_board("bits_n_bobs:nixie_board_extra"));
    }

    #[test]
    fn display_data_round_trips_through_a_compound() {
        let data = DisplayData { text_index: 7, option: "DOUBLE_CHAR".into() };
        let tag = data.to_compound();
        assert_eq!(tag.get(&TEXT_INDEX_KEY.into()), Some(&Tag::Int(7)));
        assert_eq!(tag.get(&DISPLAY_OPTION_KEY.into()), Some(&Tag::String("DOUBLE_CHAR".into())));
        assert_eq!(DisplayData::read(&tag), data);
    }

    #[test]
    fn an_empty_or_bad_payload_reads_as_none() {
        assert_eq!(DisplayData::read(&Compound::new()), DisplayData::new());
        let mut tag = Compound::new();
        tag.insert(TEXT_INDEX_KEY.into(), Tag::String("not an int".into()));
        tag.insert(DISPLAY_OPTION_KEY.into(), Tag::String("NO_SUCH_OPTION".into()));
        assert_eq!(DisplayData::read(&tag), DisplayData::new());
        assert_eq!(option_index("NONE"), Some(0));
        assert_eq!(option_index("NO_SUCH_OPTION"), None);
    }

    #[test]
    fn a_board_connects_only_to_a_board_of_the_same_facing_and_orientation() {
        let a = DisplayState { board: true, facing: Direction::Up, orientation: Direction::North };
        assert!(comparable_for_connection(a, a));
        assert!(!comparable_for_connection(a, DisplayState { board: false, ..a }));
        assert!(!comparable_for_connection(a, DisplayState { facing: Direction::Down, ..a }));
        assert!(!comparable_for_connection(a, DisplayState { orientation: Direction::East, ..a }));
    }

    #[test]
    fn the_walk_from_the_middle_covers_the_whole_row() {
        let d = DisplayState { board: true, facing: Direction::Up, orientation: Direction::North };
        let row = [Some(d), Some(d), Some(d), None];
        assert_eq!(walk_indices(&row, 1), vec![0, 1, 2]);
        assert_eq!(walk_indices(&row, 0), vec![0, 1, 2]);
        assert_eq!(walk_indices(&row, 2), vec![0, 1, 2]);
    }

    #[test]
    fn the_walk_stops_at_a_different_display() {
        let d = DisplayState { board: true, facing: Direction::Up, orientation: Direction::North };
        let other = DisplayState { orientation: Direction::East, ..d };
        let row = [Some(d), Some(d), Some(other), Some(d)];
        assert_eq!(walk_indices(&row, 0), vec![0, 1]);
        assert_eq!(walk_indices(&row, 3), vec![3]);
    }

    #[test]
    fn the_walk_of_a_non_display_is_empty() {
        assert_eq!(walk_indices(&[None, None], 0), Vec::<usize>::new());
    }

    #[test]
    fn placement_faces_the_clicked_surface_and_turns_the_glyphs_to_the_player() {
        let (facing, orientation) = nixie_placement(Direction::Up, [0.0, 0.0, -1.0]);
        assert_eq!(facing, Direction::Up);
        assert_eq!(orientation, Direction::South);
    }

    #[test]
    fn placement_on_a_wall_takes_the_look_when_it_is_off_the_wall_axis() {
        let (facing, orientation) = nixie_placement(Direction::North, [0.0, 0.0, 1.0]);
        assert_eq!(facing, Direction::North);
        assert_ne!(axis_of(orientation), axis_of(Direction::North));
    }

    #[test]
    fn looking_at_the_surface_picks_a_direction_off_its_axis() {
        let (facing, orientation) = nixie_placement(Direction::Up, [0.0, -1.0, 0.0]);
        assert_eq!(facing, Direction::Up);
        assert_ne!(axis_of(orientation), axis_of(Direction::Up));
    }

    #[test]
    fn left_of_a_display_is_the_negated_cross_product() {
        assert_eq!(nixie_left(Direction::Up, Direction::North), Direction::East);
        assert_eq!(nixie_left(Direction::North, Direction::Up), Direction::West);
    }

    #[test]
    fn left_is_always_perpendicular_to_facing() {
        for up in Direction::ALL {
            for front in Direction::ALL {
                if axis_of(up) == axis_of(front) {
                    continue;
                }
                let left = nixie_left(up, front);
                assert_ne!(axis_of(left), axis_of(up));
                assert_ne!(axis_of(left), axis_of(front));
            }
        }
    }

    #[test]
    fn the_look_vector_follows_yaw_and_pitch() {
        let v = look_vector(0.0, 0.0);
        assert!((v[2] - 1.0).abs() < 1e-9, "yaw 0 looks south: {v:?}");
        let v = look_vector(90.0, 0.0);
        assert!((v[0] + 1.0).abs() < 1e-9, "yaw 90 looks west: {v:?}");
        let v = look_vector(0.0, 90.0);
        assert!((v[1] + 1.0).abs() < 1e-9, "pitch 90 looks down: {v:?}");
    }

    #[test]
    fn dyes_name_their_nixie_variants() {
        assert_eq!(
            dyed_variant("bits_n_bobs:nixie_board", "minecraft:red_dye"),
            Some("bits_n_bobs:red_nixie_board".into())
        );
        assert_eq!(
            dyed_variant("bits_n_bobs:blue_large_nixie_tube", "minecraft:lime_dye"),
            Some("bits_n_bobs:lime_large_nixie_tube".into())
        );
        assert_eq!(dyed_variant("bits_n_bobs:nixie_board", "minecraft:bone_meal"), None);
        assert_eq!(dyed_variant("bits_n_bobs:red_chair", "minecraft:red_dye"), None);
    }

    #[test]
    fn facing_names_round_trip() {
        for d in Direction::ALL {
            assert_eq!(index_direction(direction_index(d).unwrap()), d);
            assert!(["down", "up", "north", "south", "west", "east"].contains(&facing_name(d)));
        }
    }
}
