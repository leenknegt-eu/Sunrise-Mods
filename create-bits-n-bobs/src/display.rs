//! The nixie displays (`GenericNixieDisplayBlock`, `NixieBoardBlockNixie`,
//! `GenericNixieDisplayBlockEntity`): orientation and connection states, a block entity
//! keeping the display data, and the walk along a connected display that dyeing follows.
//!
//! The text comes from a display link (`GenericNixieDisplayTarget`), a named name tag or a
//! clipboard. Each block keeps the whole line and how many characters the blocks before it
//! show, and draws its own part. The wrench steps the display through its layouts.

use mod_api::{
    BlockClick, BlockEntityEvent, BlockEntityPart, BlockEntitySubmitEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, ClientHost,
    Compound, Direction, Host, HostBlockStates, HostSide, InteractionResult, ItemStack, LevelRef,
    LevelSide, PlacementSource, Registrar, ServerHost, SoundSource, StateForPlacementEvent, Tag,
    Text, UpdateShapeEvent, UseItemOnEvent,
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
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DisplayData {
    /// `CustomTextIndex`: how many characters of the line the blocks before this one show.
    pub text_index: i32,
    /// `CurrentDisplayOption`, one of [`DISPLAY_OPTIONS`].
    pub option: String,
    /// `CustomTextComponentTop` and `CustomTextComponentBottom`: the whole line of each row.
    pub text: [Option<String>; 2],
}

pub const TEXT_INDEX_KEY: &str = "CustomTextIndex";
pub const DISPLAY_OPTION_KEY: &str = "CurrentDisplayOption";
const TEXT_KEYS: [&str; 2] = ["CustomTextComponentTop", "CustomTextComponentBottom"];
/// `DynamicComponent`'s text, a JSON text component.
const RAW_TEXT_KEY: &str = "RawCustomText";
/// The longest line kept. A display is 100 blocks of three characters at most.
const MAX_TEXT: usize = 1024;

/// The plain text of a JSON text component.
fn plain_json(value: &mod_api::serde_json::Value) -> String {
    use mod_api::serde_json::Value;
    match value {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts.iter().map(plain_json).collect(),
        Value::Object(o) => {
            let own = o.get("text").and_then(Value::as_str).unwrap_or_default();
            own.to_owned() + &o.get("extra").map(plain_json).unwrap_or_default()
        }
        _ => String::new(),
    }
}

impl DisplayData {
    /// The data a nixie block entity starts with (`NONE`, index 0).
    pub fn new() -> Self {
        Self { option: DISPLAY_OPTIONS[0].to_owned(), ..Self::default() }
    }

    /// `GenericNixieDisplayBlockEntity.read`: an unknown option falls back to `NONE`, as
    /// upstream's catch does.
    pub fn read(tag: &Compound) -> Self {
        let text_index = match tag.get(&TEXT_INDEX_KEY.into()) {
            Some(Tag::Int(n)) => (*n).max(0),
            _ => 0,
        };
        let option = match tag.get(&DISPLAY_OPTION_KEY.into()) {
            Some(Tag::String(s)) => {
                let name = s.to_string_lossy();
                option_index(&name).map_or(DISPLAY_OPTIONS[0], |i| DISPLAY_OPTIONS[i]).to_owned()
            }
            _ => DISPLAY_OPTIONS[0].to_owned(),
        };
        let text = TEXT_KEYS.map(|key| {
            let Some(Tag::Compound(line)) = tag.get(&key.into()) else { return None };
            let Some(Tag::String(raw)) = line.get(&RAW_TEXT_KEY.into()) else { return None };
            let raw = mod_api::serde_json::from_str(&raw.to_string_lossy()).ok()?;
            Some(plain_json(&raw).chars().take(MAX_TEXT).collect())
        });
        Self { text_index, option, text }
    }

    /// `GenericNixieDisplayBlockEntity.write`.
    pub fn write(&self, tag: &mut Compound) {
        tag.insert(TEXT_INDEX_KEY.into(), Tag::Int(self.text_index));
        tag.insert(DISPLAY_OPTION_KEY.into(), Tag::String(self.option.as_str().into()));
        for (key, text) in TEXT_KEYS.into_iter().zip(&self.text) {
            if let Some(text) = text {
                let raw = mod_api::serde_json::Value::String(text.clone()).to_string();
                let mut line = Compound::new();
                line.insert(RAW_TEXT_KEY.into(), Tag::String(raw.as_str().into()));
                tag.insert(key.into(), Tag::Compound(line));
            }
        }
    }

    pub fn to_compound(&self) -> Compound {
        let mut tag = Compound::new();
        self.write(&mut tag);
        tag
    }

    /// The layout's characters per row and its rows (`ConfigurableDisplayOptions`).
    pub fn layout(&self) -> (usize, usize) {
        match option_index(&self.option) {
            Some(2) => (2, 1),
            Some(3) => (3, 2),
            _ => (1, 1),
        }
    }

    /// `displayCustomText`: row 0 is the top one, any other line the bottom one. Whether
    /// anything changed.
    pub fn set_text(&mut self, line: usize, text: &str, index: usize) -> bool {
        let text: String = text.chars().take(MAX_TEXT).collect();
        let index = i32::try_from(index).unwrap_or(i32::MAX);
        let row = &mut self.text[line.min(1)];
        if row.as_deref() == Some(text.as_str()) && self.text_index == index {
            return false;
        }
        *row = Some(text);
        self.text_index = index;
        true
    }
}

/// How many characters a block's open ends take from its row (`getEndClipping`): a board in the
/// two-row layout shows none at an end that joins no other board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clipping {
    pub left: usize,
    pub right: usize,
}

/// `calculateDisplayedCharacterWidth`.
pub fn shown_width(data: &DisplayData, ends: Clipping) -> usize {
    let (width, rows) = data.layout();
    if rows < 2 { width } else { width - ends.left - ends.right }
}

/// `charsOrEmpty`: the characters a block shows of row `row`.
pub fn shown_text(data: &DisplayData, ends: Clipping, row: usize) -> Vec<char> {
    let Some(text) = &data.text[row] else { return Vec::new() };
    let left = if data.layout().1 < 2 { 0 } else { ends.left };
    let start = usize::try_from(data.text_index).unwrap_or(0);
    let width = shown_width(data, ends);
    let part = text.chars().chain(std::iter::repeat(' ')).skip(start.min(MAX_TEXT)).take(width);
    std::iter::repeat_n(' ', left).chain(part).collect()
}

/// The layouts a display has (`getPossibleDisplayOptions`), as indices of [`DISPLAY_OPTIONS`],
/// and the one after `option` (`onWrenched`), or none when it has no such layout.
pub fn next_option(board: bool, option: &str) -> Option<&'static str> {
    let options: &[usize] = if board { &[0, 2, 3] } else { &[0, 1] };
    let at = options.iter().position(|i| DISPLAY_OPTIONS[*i] == option)?;
    Some(DISPLAY_OPTIONS[options[(at + 1) % options.len()]])
}

/// `getLineForPlacement`: the row a click writes, the lower one on the lower half of a two-row
/// board. `offset` is the click from the block's centre.
pub fn clicked_row(board: bool, rows: usize, up: Direction, offset: [f64; 3]) -> usize {
    let n = up.normal();
    let y: f64 = (0..3).map(|i| f64::from(n[i]) * offset[i]).sum();
    usize::from(board && rows == 2 && y < 0.0)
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
    pub ends: Clipping,
}

/// The end clipping a board's state asks for; a tube has none.
fn clipping_of(state: BlockState, facts: &dyn mod_api::BlockMetadata, board: bool) -> Clipping {
    let open = |name| usize::from(state.property(facts, name).ok().flatten() == Some("false"));
    if board { Clipping { left: open("left"), right: open("right") } } else { Clipping::default() }
}

/// Changes each block of the display `start` is in, given how many characters the blocks
/// before it show (`GenericNixieDisplayTarget.walkNixies`), and writes back what changed.
pub fn change_nixies(
    host: &mut dyn ServerHost,
    level: LevelRef,
    start: [i32; 3],
    mut change: impl FnMut(&mut DisplayData, usize),
) {
    let mut consumed = 0;
    for mut found in walk_nixies(host, level, start) {
        let before = found.data.clone();
        change(&mut found.data, consumed);
        consumed += shown_width(&found.data, found.ends);
        if found.data != before
            && let Some(entity) = host.block_entity(level, found.pos)
        {
            let _ = entity.merge_data(host, found.data.to_compound());
            let _ = entity.sync(host);
        }
    }
}

/// `GenericNixieDisplayBlockEntity.findControllerBlockEntity` and
/// `applyToEachElementOfThisStructure`, over a real level: the leftmost block of the display
/// the one at `start` belongs to, then every block rightward while the states stay comparable,
/// at most [`MAX_STRUCTURE_LENGTH`]. Returns the controller's position and the displays.
pub fn walk_nixies(host: &dyn ServerHost, level: LevelRef, start: [i32; 3]) -> Vec<FoundDisplay> {
    let Some(start_state) = level.block_state(host, start) else {
        return Vec::new();
    };
    let Some(start_display) = display_of(
        start_state.block().id(host).unwrap_or_default(),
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
            .block_state(host, pos)
            .and_then(|state| {
                display_of(
                    state.block().id(host).unwrap_or_default(),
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
        .block_state(host, controller)
        .and_then(|state| {
            display_of(
                state.block().id(host).unwrap_or_default(),
                state,
                &host.block_states(),
            )
        })
        .unwrap_or(start_display);
    let mut found = Vec::new();
    let mut pos = controller;
    for _ in 0..MAX_STRUCTURE_LENGTH {
        let Some(state) = level.block_state(host, pos) else { break };
        let Some(display) = display_of(
            state.block().id(host).unwrap_or_default(),
            state,
            &host.block_states(),
        ) else {
            break;
        };
        if !comparable_for_connection(controller_display, display) {
            break;
        }
        let Some(entity) = host.block_entity(level, pos) else { break };
        let Some(tag) = entity.data(host) else { break };
        let ends = clipping_of(state, &host.block_states(), display.board);
        found.push(FoundDisplay { pos, data: DisplayData::read(&tag), ends });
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
        let mut state = state.with(&facts, "orientation", facing_name(orientation)).ok()?;
        // `NixieBoardBlockNixie.getConnectedState`.
        if is_nixie_board(id) {
            let pos = [context.pos.x, context.pos.y, context.pos.z];
            for direction in Direction::ALL {
                if let Some(neighbour) = host.block_state(crate::grating::offset_pos(pos, direction)) {
                    let beside = host.state_block(neighbour).unwrap_or_default();
                    state = joined(&facts, (id, state), direction, (beside, neighbour)).unwrap_or(state);
                }
            }
        }
        Some(Some(state))
    }

    /// `NixieBoardBlockNixie.updateShape`: each side says whether its neighbour is comparable.
    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let id = level.state_block(event.state)?;
        let beside = level.state_block(event.neighbour).unwrap_or_default();
        let facts = level.block_states();
        joined(&facts, (id, event.state), event.direction, (beside, event.neighbour))
    }

    /// `GenericNixieDisplayBlock.useItemOn` and `onWrenched`.
    fn use_item_on(&self, host: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        // Upstream answers SUCCESS on the client without changing anything.
        match host {
            HostSide::Client(host) => nixie_use(host, click).map(|_| InteractionResult::Success),
            HostSide::Server(host) => {
                let action = nixie_use(&*host, click)?;
                use_nixie(host, click, action)
            }
        }
    }
}

/// A board's state with the side toward `direction` joined to `neighbour`, or left open.
fn joined(
    facts: &dyn mod_api::BlockMetadata,
    (id, state): (&str, BlockState),
    direction: Direction,
    (beside, neighbour): (&str, BlockState),
) -> Option<BlockState> {
    let display = display_of(id, state, facts).filter(|d| d.board)?;
    let connected = display_of(beside, neighbour, facts)
        .is_some_and(|n| comparable_for_connection(display, n));
    let property = side_property(display, direction)?;
    state.with(facts, property, if connected { "true" } else { "false" }).ok()
}

/// The connection a board keeps for its side toward `direction`.
fn side_property(display: DisplayState, direction: Direction) -> Option<&'static str> {
    let left = nixie_left(display.facing, display.orientation);
    [
        (left, "left"),
        (left.opposite(), "right"),
        (display.facing.opposite(), "bottom"),
        (display.facing, "top"),
    ]
    .into_iter()
    .find(|(side, _)| *side == direction)
    .map(|(_, name)| name)
}

/// What using an item on a display does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NixieUse {
    /// The base display item extends the display.
    Extend,
    /// The wrench steps the layout.
    NextLayout,
    /// A dye colours it.
    Dye,
    /// A named name tag or a clipboard writes it, one row or both.
    Write(String, Option<String>),
}

/// What `item` does to the display `block`, or none when the click passes.
pub fn nixie_use_of(
    block: &str,
    item: &str,
    may_build: bool,
    text: impl FnOnce() -> Option<(String, Option<String>)>,
) -> Option<NixieUse> {
    let base = if is_nixie_board(block) { NIXIE_BOARD } else { LARGE_NIXIE_TUBE };
    if !is_nixie(block) {
        None
    } else if item == base {
        may_build.then_some(NixieUse::Extend)
    } else if crate::clicks::is_wrench(item) {
        may_build.then_some(NixieUse::NextLayout)
    } else if dyed_variant(block, item).is_some() {
        Some(NixieUse::Dye)
    } else {
        text().map(|(top, bottom)| NixieUse::Write(top, bottom))
    }
}

/// The plain text of a text component kept as NBT.
fn plain_tag(tag: &Tag) -> String {
    match tag {
        Tag::String(s) => s.to_string_lossy(),
        Tag::List(parts) => parts.iter().map(plain_tag).collect(),
        Tag::Compound(c) => ["text", "extra"]
            .iter()
            .filter_map(|key| c.get(&(*key).into()))
            .map(plain_tag)
            .collect(),
        _ => String::new(),
    }
}

/// What a named name tag or a clipboard writes: the tag's name, or the first two entries of the
/// page the clipboard was last open at (`ClipboardEntry.getLastViewedEntries`). `components` are
/// the stack's own.
pub fn written_text(item: &str, components: Option<&Compound>) -> Option<(String, Option<String>)> {
    let get = |c: Option<&Compound>, key: &str| c?.get(&key.into()).cloned();
    match item {
        "minecraft:name_tag" => {
            get(components, "minecraft:custom_name").map(|name| (plain_tag(&name), None))
        }
        "create:clipboard" => {
            let content = match get(components, "minecraft:custom_data") {
                Some(Tag::Compound(data)) => match get(Some(&data), "create:clipboard_content") {
                    Some(Tag::Compound(content)) => Some(content),
                    _ => None,
                },
                _ => None,
            };
            let pages: Vec<Tag> = match get(content.as_ref(), "pages") {
                Some(Tag::List(pages)) => pages.iter().cloned().collect(),
                _ => Vec::new(),
            };
            let page = match get(content.as_ref(), "previously_opened_page") {
                Some(Tag::Int(page)) => usize::try_from(page).unwrap_or(0),
                _ => 0,
            };
            let mut entries = match pages.get(page.min(pages.len().saturating_sub(1))) {
                Some(Tag::List(entries)) => entries
                    .iter()
                    .filter_map(|entry| match entry {
                        Tag::Compound(entry) => {
                            Some(entry.get(&"text".into()).map(plain_tag).unwrap_or_default())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            }
            .into_iter();
            Some((entries.next().unwrap_or_default(), entries.next()))
        }
        _ => None,
    }
}

fn components(stack: &ItemStack) -> Option<&Compound> {
    stack.components().map(|c| c.as_nbt())
}

/// The use a click makes of the display at it. Vanilla asks this only of a player who isn't
/// sneaking.
fn nixie_use(host: &dyn Host, click: &BlockClick<'_>) -> Option<NixieUse> {
    let stack = click.stack?;
    let item = stack.item().id(host)?;
    let level = host.level(click.dimension.key().id())?;
    let block = level.block(host, click.pos)?.id(host)?;
    let may_build = host.player(click.player)?.may_build(host) == Some(true);
    nixie_use_of(block, item, may_build, || written_text(item, components(stack)))
}

fn use_nixie(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    action: NixieUse,
) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(&*host, click.pos)?;
    let display = {
        let id = state.block().id(&*host)?;
        display_of(id, state, &host.block_states())?
    };
    let start = host.block_entity(level, click.pos)?.data(&*host).map(|tag| DisplayData::read(&tag))?;
    match action {
        NixieUse::Extend => extend(host, level, click, state, display),
        NixieUse::Dye => {
            let item = click.stack?.item().id(&*host)?.to_owned();
            dye(host, level, click.pos, &item);
        }
        NixieUse::NextLayout => {
            let Some(next) = next_option(display.board, &start.option) else {
                return Some(InteractionResult::Pass);
            };
            change_nixies(host, level, click.pos, |data, consumed| {
                data.option = next.to_owned();
                data.text_index = i32::try_from(consumed).unwrap_or(i32::MAX);
            });
        }
        NixieUse::Write(top, bottom) => {
            let offset = crate::grating::hit_offset(click.pos, click.hit.point);
            // Two entries fill both rows; one line goes to the row clicked.
            let row = match bottom {
                Some(_) => 0,
                None => clicked_row(display.board, start.layout().1, display.facing, offset),
            };
            change_nixies(host, level, click.pos, |data, consumed| {
                data.option.clone_from(&start.option);
                data.set_text(row, &top, consumed);
                if let Some(bottom) = &bottom {
                    data.set_text(1, bottom, consumed);
                }
            });
        }
    }
    Some(InteractionResult::Success)
}

/// Recolours the whole display, each block's data kept.
fn dye(host: &mut dyn ServerHost, level: LevelRef, start: [i32; 3], item: &str) {
    for found in walk_nixies(host, level, start) {
        let Some(state) = level.block_state(&*host, found.pos) else { continue };
        let Some(current) = state.block().id(&*host).map(str::to_owned) else { continue };
        let Some(dyed) = dyed_variant(&current, item).filter(|dyed| *dyed != current) else {
            continue;
        };
        let Some(key) = host.block_key(&dyed) else { continue };
        let Some(mut next) = host.block_state_default(key) else { continue };
        let facts = host.block_states();
        let mut visit = |name: &str, value: &str| {
            if let Ok(s) = next.with(&facts, name, value) {
                next = s;
            }
        };
        let _ = state.visit_properties(&facts, &mut visit);
        let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        if level.set_block(host, found.pos, next, all).is_ok()
            && let Some(entity) = host.block_entity(level, found.pos)
        {
            let _ = entity.merge_data(host, found.data.to_compound());
            let _ = entity.sync(host);
        }
    }
}

/// The direction a click with the display's item extends it (each block's `PlacementHelper`):
/// a board to any side but its front and back, a tube along its row.
pub fn extension(
    display: DisplayState,
    offset: [f64; 3],
    replaceable: impl Fn(Direction) -> bool,
) -> Option<Direction> {
    if display.board {
        return crate::grating::placement_direction(display.orientation, offset, replaceable);
    }
    let left = nixie_left(display.facing, display.orientation);
    // The nearest of the row's two directions is the one the click leans to.
    let n = left.normal();
    let lean: f64 = (0..3).map(|i| f64::from(n[i]) * offset[i]).sum();
    let order = if lean < 0.0 { [left.opposite(), left] } else { [left, left.opposite()] };
    order.into_iter().find(|d| replaceable(*d))
}

/// `PlacementOffset.placeInWorld`: the same display beside the clicked one, for one item.
fn extend(
    host: &mut dyn ServerHost,
    level: LevelRef,
    click: &BlockClick<'_>,
    state: BlockState,
    display: DisplayState,
) {
    let offset = crate::grating::hit_offset(click.pos, click.hit.point);
    let to = extension(display, offset, |d| {
        level
            .block_state(&*host, crate::grating::offset_pos(click.pos, d))
            .and_then(|s| host.block_states().replaceable(s))
            == Some(true)
    });
    let Some(player) = host.player(click.player) else { return };
    let Some(at) = to.map(|d| crate::grating::offset_pos(click.pos, d)) else { return };
    let Ok(next) = level.update_from_neighbour_shapes(host, at, state) else { return };
    if level.is_unobstructed(&*host, at, next) != Ok(true) || !crate::held::use_one(host, player, click.hand) {
        return;
    }
    let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, at, next, all) != Ok(true) {
        return;
    }
    if let Some(sound) = host.block_states().sound(next) {
        level.play_sound(
            host,
            sound.place.as_str(),
            at.map(|v| f64::from(v) + 0.5),
            SoundSource::Blocks,
            (sound.volume + 1.0) / 2.0,
            sound.pitch * 0.8,
            None,
        );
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
        for key in [TEXT_INDEX_KEY, DISPLAY_OPTION_KEY].into_iter().chain(TEXT_KEYS) {
            if let Some(value) = nbt.get(&key.into()) {
                tag.insert(key.into(), value.clone());
            }
        }
        Some(tag)
    }

    /// `GenericNixieDisplayBoardRenderer`: the block's own characters, in its colour over a
    /// darker copy, readable from the front and seen through from behind.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        event.draw.keep();
        let facts = host.block_states();
        let id = event.block;
        let Some(display) = display_of(id, event.state, &facts) else { return };
        let data = DisplayData::read(event.entity.nbt());
        let ends = clipping_of(event.state, &facts, display.board);
        let up = display.facing == Direction::Up || data.option == DISPLAY_OPTIONS[1];
        let top = if up { Direction::Up } else { display.facing };
        let Some((axis, degrees)) = rotation(top, display.orientation) else { return };
        let glyphs = glyphs(&data, ends);
        if glyphs.is_empty() {
            return;
        }
        let [bright, dark] = colours(id);
        let draw = &mut *event.draw;
        draw.push();
        if up {
            let n = display.facing.normal();
            draw.translate(n.map(|v| v as f32 * 0.125));
        }
        draw.rotate_about(axis, degrees, [0.5; 3]);
        let lift = match (up, display.board) {
            (true, _) => -0.25,
            (false, true) => 0.0,
            (false, false) => -0.125,
        };
        draw.translate([0.5, 1.0 + lift, 0.5]);
        let scale = if display.board { 1.0 / 16.0 } else { 0.85 / 16.0 };
        draw.scale([-scale, -scale, scale]);
        for glyph in glyphs {
            let text = Text::literal(glyph.char.to_string());
            // A letter's advance has a blank column after it.
            let x = -(draw.text_width(&text) - 1.0) / 2.0;
            draw.push();
            draw.translate([glyph.at[0], glyph.at[1], 0.0]);
            draw.scale([glyph.scale, glyph.scale, 1.0]);
            for (offset, back, colour) in [(0.0, 0.0, bright), (0.5, 0.1, dark)] {
                draw.translate([0.0, 0.0, back]);
                for mirror in [1.0, -1.0] {
                    draw.push();
                    draw.scale([1.0, 1.0, mirror]);
                    let _ = draw.text(&text, [x + offset, offset], colour, true, None);
                    draw.pop();
                }
            }
            draw.pop();
        }
        draw.pop();
    }
}

/// A character as it is drawn: its place from the text's origin in sixteenths of a block, y
/// down, and its scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub char: char,
    pub at: [f32; 2],
    pub scale: f32,
}

/// `ConfigurableDisplayOptionTransform.render`: the characters a block shows, blanks left out.
pub fn glyphs(data: &DisplayData, ends: Clipping) -> Vec<Glyph> {
    let (width, rows) = data.layout();
    let scale = [0.9, 0.5, 0.4][width - 1];
    let step = [16.0 / width as f32, 16.0 / rows as f32];
    let mut out = Vec::new();
    for row in 0..rows {
        for (column, char) in shown_text(data, ends, row).into_iter().enumerate() {
            if char != ' ' {
                let x = step[0] * (column as f32 + 0.5) - 8.0;
                let y = step[1] * (row as f32 + 0.5) - 8.0 + rows as f32 * 2.0;
                out.push(Glyph { char, at: [x, y], scale });
            }
        }
    }
    out
}

/// `DoubleOrientedBlockModel.getRotation` as an axis and degrees: the turn that takes x to the
/// display's left, y to `up` and z away from its front. None when `up` and `front` share an
/// axis, which no turn does.
pub fn rotation(up: Direction, front: Direction) -> Option<([f32; 3], f32)> {
    if axis_of(up) == axis_of(front) {
        return None;
    }
    let columns = [
        nixie_left(up, front).normal(),
        up.normal(),
        front.opposite().normal(),
    ];
    // The entry in row r, column c.
    let m = |r: usize, c: usize| columns[c][r] as f32;
    let trace = m(0, 0) + m(1, 1) + m(2, 2);
    let turn = [m(2, 1) - m(1, 2), m(0, 2) - m(2, 0), m(1, 0) - m(0, 1)];
    let length = turn.iter().map(|v| v * v).sum::<f32>().sqrt();
    if length > 0.0 {
        let degrees = ((trace - 1.0) / 2.0).acos().to_degrees();
        return Some((turn.map(|v| v / length), degrees));
    }
    if trace > 0.0 {
        return Some(([0.0, 1.0, 0.0], 0.0));
    }
    // Half a turn: every vector plus its image lies along the axis.
    let axis = (0..3)
        .map(|c| std::array::from_fn(|r| m(r, c) + f32::from(u8::from(r == c))))
        .find(|v: &[f32; 3]| v.iter().any(|x| *x != 0.0))?;
    let length = axis.iter().map(|v| v * v).sum::<f32>().sqrt();
    Some((axis.map(|v| v / length), 180.0))
}

/// `DyeHelper.getDyeColors` of the display's dye, orange for an undyed one: bright and dark.
fn colours(id: &str) -> [u32; 2] {
    const TABLE: [[u32; 2]; 16] = [
        [15592165, 12302000],
        [15635014, 14240039],
        [15753904, 12600456],
        [6934226, 5278373],
        [15128406, 15313961],
        [10739541, 5222767],
        [14002379, 12086165],
        [6121071, 3224888],
        [9803419, 7368816],
        [4107188, 3962994],
        [10441902, 6501996],
        [5476833, 5262224],
        [11306332, 6837054],
        [2132550, 1925189],
        [11614519, 6498103],
        [4538427, 2170911],
    ];
    let name = id.strip_prefix("bits_n_bobs:").unwrap_or(id);
    let dye = crate::chairs::DYE_COLORS.iter().position(|c| {
        name.strip_prefix(c)
            .is_some_and(|rest| matches!(rest, "_nixie_board" | "_large_nixie_tube"))
    });
    TABLE[dye.unwrap_or(1)]
}

/// The display as a display link's target (`GenericNixieDisplayTarget`).
#[cfg(not(test))]
fn register_target(id: &str) {
    use create::api::display::{DisplayStats, DisplayTarget, register_target};
    let _ = register_target(
        id,
        DisplayTarget::new(
            |q| {
                let [rows, columns] = target_size(&walk_nixies(q.host, q.level, q.pos), q.pos);
                DisplayStats::new(rows as i32, columns as i32)
            },
            |t| {
                let first = usize::try_from(t.line).unwrap_or(0);
                for (i, text) in t.text.iter().enumerate() {
                    change_nixies(t.host, t.level, t.pos, |data, consumed| {
                        data.set_text(first + i, text, consumed);
                    });
                }
            },
        ),
    );
}

/// `provideStats`: the rows of the block at `pos` and the characters from it to the right end.
pub fn target_size(display: &[FoundDisplay], pos: [i32; 3]) -> [usize; 2] {
    let from = display.iter().position(|d| d.pos == pos).unwrap_or(0);
    let rows = display.get(from).map_or(1, |d| d.data.layout().1);
    let columns = display.iter().skip(from).map(|d| shown_width(&d.data, d.ends)).sum();
    [rows, columns]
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
        #[cfg(not(test))]
        register_target(id);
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
        let data = DisplayData {
            text_index: 7,
            option: "DOUBLE_CHAR".into(),
            text: [Some("5\" \u{e9}".into()), None],
        };
        let tag = data.to_compound();
        assert_eq!(tag.get(&TEXT_INDEX_KEY.into()), Some(&Tag::Int(7)));
        assert_eq!(tag.get(&DISPLAY_OPTION_KEY.into()), Some(&Tag::String("DOUBLE_CHAR".into())));
        assert_eq!(DisplayData::read(&tag), data);
    }

    /// Upstream's saves keep whatever text component the link sent.
    #[test]
    fn upstreams_text_components_are_read() {
        let mut line = Compound::new();
        let raw = r#"{"text":"12","extra":[" kg",{"text":"!"}]}"#;
        line.insert(RAW_TEXT_KEY.into(), Tag::String(raw.into()));
        let mut tag = Compound::new();
        tag.insert(TEXT_KEYS[1].into(), Tag::Compound(line));
        tag.insert(TEXT_INDEX_KEY.into(), Tag::Int(-4));
        let data = DisplayData::read(&tag);
        assert_eq!(data.text, [None, Some("12 kg!".into())]);
        assert_eq!(data.text_index, 0);
    }

    fn showing(option: &str, text: &str, index: i32) -> DisplayData {
        DisplayData {
            text_index: index,
            option: option.into(),
            text: [Some(text.into()), Some(text.into())],
        }
    }

    #[test]
    fn a_block_shows_its_own_part_of_the_line() {
        let ends = Clipping { left: 1, right: 0 };
        let part = |data: &DisplayData, ends| shown_text(data, ends, 0).into_iter().collect::<String>();
        assert_eq!(part(&showing("NONE", "hello", 1), ends), "e");
        assert_eq!(part(&showing("DOUBLE_CHAR", "hello", 4), ends), "o ");
        // Only the two-row layout leaves the open end blank.
        assert_eq!(part(&showing("DOUBLE_CHAR_DOUBLE_LINES", "hello", 0), ends), " he");
        let both = Clipping { left: 1, right: 1 };
        assert_eq!(part(&showing("DOUBLE_CHAR_DOUBLE_LINES", "hello", 2), both), " l");
        assert_eq!(part(&showing("NONE", "hi", 9), ends), " ");
        assert_eq!(part(&DisplayData::new(), ends), "");
    }

    #[test]
    fn a_link_sees_the_rows_and_the_width_from_its_block() {
        let row = |ends: [Clipping; 3], option: &str| {
            [0, 1, 2].map(|x| FoundDisplay {
                pos: [x, 0, 0],
                data: DisplayData { option: option.into(), ..DisplayData::new() },
                ends: ends[x as usize],
            })
        };
        let (l, r) = (Clipping { left: 1, right: 0 }, Clipping { left: 0, right: 1 });
        let ends = [l, Clipping::default(), r];
        assert_eq!(target_size(&row(ends, "DOUBLE_CHAR_DOUBLE_LINES"), [0, 0, 0]), [2, 7]);
        assert_eq!(target_size(&row(ends, "DOUBLE_CHAR_DOUBLE_LINES"), [1, 0, 0]), [2, 5]);
        assert_eq!(target_size(&row(ends, "NONE"), [0, 0, 0]), [1, 3]);
    }

    #[test]
    fn a_line_is_set_once_and_lines_past_the_first_are_the_bottom_row() {
        let mut data = DisplayData::new();
        assert!(data.set_text(0, "ab", 3));
        assert!(!data.set_text(0, "ab", 3));
        assert!(data.set_text(1, "cd", 3));
        assert!(data.set_text(2, "ef", 3));
        assert_eq!(data.text, [Some("ab".into()), Some("ef".into())]);
        assert_eq!(data.text_index, 3);
    }

    #[test]
    fn the_wrench_steps_through_the_layouts_a_display_has() {
        assert_eq!(next_option(true, "NONE"), Some("DOUBLE_CHAR"));
        assert_eq!(next_option(true, "DOUBLE_CHAR"), Some("DOUBLE_CHAR_DOUBLE_LINES"));
        assert_eq!(next_option(true, "DOUBLE_CHAR_DOUBLE_LINES"), Some("NONE"));
        assert_eq!(next_option(false, "NONE"), Some("ALWAYS_UP"));
        assert_eq!(next_option(false, "ALWAYS_UP"), Some("NONE"));
        assert_eq!(next_option(true, "ALWAYS_UP"), None);
    }

    /// The client used to answer success for any item held at a display, so blocks placed
    /// against one and food eaten at one did nothing.
    #[test]
    fn only_a_displays_own_items_are_used_on_it() {
        let used = |item: &str| nixie_use_of("bits_n_bobs:red_nixie_board", item, true, || None);
        assert_eq!(used("minecraft:stone"), None);
        assert_eq!(used("minecraft:bread"), None);
        assert_eq!(used("bits_n_bobs:large_nixie_tube"), None);
        assert_eq!(used(NIXIE_BOARD), Some(NixieUse::Extend));
        assert_eq!(used("create:wrench"), Some(NixieUse::NextLayout));
        assert_eq!(used("minecraft:red_dye"), Some(NixieUse::Dye));
        assert_eq!(nixie_use_of(NIXIE_BOARD, NIXIE_BOARD, false, || None), None);
        assert_eq!(nixie_use_of("minecraft:stone", "create:wrench", true, || None), None);
    }

    #[test]
    fn a_name_tag_needs_a_name_and_a_clipboard_writes_two_entries() {
        let compound = |entries: Vec<(&str, Tag)>| {
            let mut c = Compound::new();
            for (k, v) in entries {
                c.insert(k.into(), v);
            }
            c
        };
        assert_eq!(written_text("minecraft:name_tag", None), None);
        let named = compound(vec![("minecraft:custom_name", Tag::String("Platform 2".into()))]);
        assert_eq!(written_text("minecraft:name_tag", Some(&named)), Some(("Platform 2".into(), None)));
        assert_eq!(written_text("minecraft:stone", Some(&named)), None);

        let entry = |text: &str| Tag::Compound(compound(vec![("text", Tag::String(text.into()))]));
        let page = |texts: &[&str]| Tag::List(texts.iter().map(|t| entry(t)).collect::<Vec<_>>().into());
        let content = compound(vec![
            ("pages", Tag::List(vec![page(&["no"]), page(&["one", "two", "three"])].into())),
            ("previously_opened_page", Tag::Int(1)),
        ]);
        let data = compound(vec![("create:clipboard_content", Tag::Compound(content))]);
        let clipboard = compound(vec![("minecraft:custom_data", Tag::Compound(data))]);
        assert_eq!(
            written_text("create:clipboard", Some(&clipboard)),
            Some(("one".into(), Some("two".into())))
        );
        assert_eq!(written_text("create:clipboard", None), Some((String::new(), None)));
    }

    #[test]
    fn the_lower_half_of_a_two_row_board_is_the_bottom_row() {
        let low = [0.0, -0.2, 0.0];
        assert_eq!(clicked_row(true, 2, Direction::Up, low), 1);
        assert_eq!(clicked_row(true, 2, Direction::Down, low), 0);
        assert_eq!(clicked_row(true, 1, Direction::Up, low), 0);
        assert_eq!(clicked_row(false, 2, Direction::Up, low), 0);
    }

    #[test]
    fn a_tube_extends_along_its_row_and_a_board_off_its_front() {
        let board = DisplayState { board: true, facing: Direction::Up, orientation: Direction::North };
        let tube = DisplayState { board: false, ..board };
        let up = [0.1, 0.4, 0.0];
        assert_eq!(extension(board, up, |_| true), Some(Direction::Up));
        assert_eq!(extension(tube, up, |_| true), Some(Direction::East));
        assert_eq!(extension(tube, [-0.1, 0.4, 0.0], |_| true), Some(Direction::West));
        assert_eq!(extension(tube, up, |d| d == Direction::West), Some(Direction::West));
        assert_eq!(extension(tube, up, |d| d == Direction::Up), None);
        assert_eq!(extension(board, [0.0, 0.0, 0.5], |d| d == Direction::South), None);
    }

    #[test]
    fn a_boards_sides_follow_its_turn() {
        let d = DisplayState { board: true, facing: Direction::Up, orientation: Direction::North };
        assert_eq!(side_property(d, Direction::East), Some("left"));
        assert_eq!(side_property(d, Direction::West), Some("right"));
        assert_eq!(side_property(d, Direction::Down), Some("bottom"));
        assert_eq!(side_property(d, Direction::Up), Some("top"));
        assert_eq!(side_property(d, Direction::North), None);
    }

    #[test]
    fn letters_are_spread_over_the_block() {
        let two = glyphs(&showing("DOUBLE_CHAR", "ab", 0), Clipping::default());
        assert_eq!(two.len(), 2);
        assert_eq!((two[0].at, two[1].at), ([-4.0, 2.0], [4.0, 2.0]));
        let rows = glyphs(&showing("DOUBLE_CHAR_DOUBLE_LINES", "a", 0), Clipping::default());
        assert_eq!(rows.iter().map(|g| g.at[1]).collect::<Vec<_>>(), [0.0, 8.0]);
        assert!(glyphs(&DisplayData::new(), Clipping::default()).is_empty());
    }

    /// Turning x, y and z by each axis and angle gives the display's left, up and back.
    #[test]
    fn the_text_turns_with_the_display() {
        let turn = |v: [f32; 3], axis: [f32; 3], degrees: f32| -> [i32; 3] {
            let (s, c) = degrees.to_radians().sin_cos();
            let dot: f32 = (0..3).map(|i| axis[i] * v[i]).sum();
            let cross: [f32; 3] =
                std::array::from_fn(|i| axis[(i + 1) % 3] * v[(i + 2) % 3] - axis[(i + 2) % 3] * v[(i + 1) % 3]);
            std::array::from_fn(|i| (v[i] * c + cross[i] * s + axis[i] * dot * (1.0 - c)).round() as i32)
        };
        for up in Direction::ALL {
            for front in Direction::ALL {
                let Some((axis, degrees)) = rotation(up, front) else {
                    assert_eq!(axis_of(up), axis_of(front));
                    continue;
                };
                assert_eq!(turn([1.0, 0.0, 0.0], axis, degrees), nixie_left(up, front).normal());
                assert_eq!(turn([0.0, 1.0, 0.0], axis, degrees), up.normal());
                assert_eq!(turn([0.0, 0.0, 1.0], axis, degrees), front.opposite().normal());
            }
        }
    }

    #[test]
    fn a_display_is_orange_until_dyed() {
        assert_eq!(colours(NIXIE_BOARD), colours("bits_n_bobs:orange_nixie_board"));
        assert_eq!(colours("bits_n_bobs:light_blue_large_nixie_tube"), [6934226, 5278373]);
        assert_eq!(colours("bits_n_bobs:blue_nixie_board"), [5476833, 5262224]);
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
