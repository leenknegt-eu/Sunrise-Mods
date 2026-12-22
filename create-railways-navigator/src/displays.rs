//! The advanced displays and the station clock.
//!
//! A display joins the same displays beside, above and below it into one board; its controller is
//! the top block at the viewer's left. The controller's block entity holds the settings and the
//! lines the server wrote, which every client gets with the block entity.

use crate::engine::{DisplayLayout, clock, departures};
use crate::held;
use crate::railway::{self, text};
use crate::wrench::is_wrench;
use mod_api::{
    BlockChangedEvent, BlockEntityPart, BlockEntityRef, BlockEntityRenderBoundingBoxEvent,
    BlockEntitySubmitEvent, BlockEntityTickEvent, BlockKey, BlockMetadata, BlockPart, BlockState,
    BlockUpdateFlags, ClientHost, Compound, Direction, Host, HostBlockStates, HostSide,
    InteractionResult, LevelHost, LevelRef, LevelSide, PlacementSource, Registrar, ServerHost,
    SoundSource, StateForPlacementEvent, Tag, Text, UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub const DISPLAYS: [&str; 7] = [
    "createrailwaysnavigator:advanced_display_block",
    "createrailwaysnavigator:advanced_display",
    "createrailwaysnavigator:advanced_display_small",
    "createrailwaysnavigator:advanced_display_panel",
    "createrailwaysnavigator:advanced_display_half_panel",
    "createrailwaysnavigator:advanced_display_slab",
    "createrailwaysnavigator:advanced_display_sloped",
];
pub const CLOCK: &str = "createrailwaysnavigator:train_station_clock";

/// The most blocks a board spans each way.
const MAX_SIZE: i32 = 16;
/// `BasicDisplaySettings`: white text until it is dyed.
pub const DEFAULT_COLOR: i32 = 0xFFFFFF;
/// Unset background colour (`BgColor` NBT value when transparent).
pub const NO_BG_COLOR: i32 = -1;

/// Vanilla dye colors available for text & backgrounds (paired with CRN/Vanilla names).
pub const BG_PALETTE: [(&str, i32); 17] = [
    ("none", NO_BG_COLOR),
    ("black", 0x000000),
    ("gray", 0x808080),
    ("light_gray", 0xD3D3D3),
    ("white", 0xFFFFFF),
    ("blue", 0x0000FF),
    ("light_blue", 0x9AC0CD),
    ("cyan", 0x00FFFF),
    ("green", 0x00FF00),
    ("lime", 0xBFFF00),
    ("yellow", 0xFFFF00),
    ("orange", 0xFF9900),
    ("red", 0xFF0000),
    ("pink", 0xFF69B4),
    ("magenta", 0xFF00FF),
    ("purple", 0xA020F0),
    ("brown", 0x8B4513),
];

static DISPLAY_KEYS: OnceLock<Vec<BlockKey>> = OnceLock::new();

thread_local! {
    /// Display positions waiting for `up`/`down` connected-border state updates.
    static PENDING_BORDERS: RefCell<BTreeSet<(String, [i32; 3])>> = const { RefCell::new(BTreeSet::new()) };
}

pub fn register(r: &mut dyn Registrar) {
    let mut keys = Vec::with_capacity(DISPLAYS.len());
    for id in DISPLAYS {
        keys.push(r.block_key(id));
    }
    let _ = DISPLAY_KEYS.set(keys);
    // A block entity part is its blocks' part too: attaching it again with `block_part` is
    // refused at startup as attached twice.
    let kind = r
        .block_entity_type("advanced_display_block_entity")
        .blocks(&DISPLAYS)
        .build();
    if let Err(e) = r.block_entity_part(&kind, Display) {
        log::error!("the display's block entity was refused: {e:?}");
    }
    #[cfg(not(test))]
    for id in DISPLAYS {
        use create::api::contraptions::{register_movement_behaviour, register_moving_interaction};
        if let Err(e) = register_movement_behaviour(r, id, |_, _, _| {}) {
            log::error!("the moving display actor {id} was refused: {e}");
        }
        if let Err(e) = register_moving_interaction(r, id, |_, _| true) {
            log::error!("the moving display interaction for {id} was refused: {e}");
        }
        use create::api::display::{DisplayStats, DisplayTarget, TargetQuery, register_target};
        fn stats(q: &TargetQuery<'_>) -> DisplayStats {
            let (rows, columns) = room(q.host, q.level, q.pos).unwrap_or((1, 1));
            DisplayStats::new(rows, columns)
        }
        let target = DisplayTarget::new(stats, |t| {
            accept_text(t.host, t.level, t.pos, t.link, t.line, t.text);
        });
        if let Err(e) = register_target(id, target) {
            log::error!("{id} takes no text from display links: {e:?}");
        }
    }
    let kind = r
        .block_entity_type("train_station_clock_block_entity")
        .blocks(&[CLOCK])
        .build();
    if let Err(e) = r.block_entity_part(&kind, Clock) {
        log::error!("the clock's block entity was refused: {e:?}");
    }
}

fn side(facing: &str) -> [i32; 3] {
    // A viewer in front of a display facing south looks north: their right is east.
    match facing {
        "south" => [1, 0, 0],
        "west" => [0, 0, 1],
        "north" => [-1, 0, 0],
        _ => [0, 0, -1],
    }
}

fn add(p: [i32; 3], by: [i32; 3], n: i32) -> [i32; 3] {
    [p[0] + by[0] * n, p[1] + by[1] * n, p[2] + by[2] * n]
}

/// Whether two displays are parts of one board: the same block, turned and set the same way.
fn joined(m: &dyn BlockMetadata, a: BlockState, b: BlockState) -> bool {
    a.block() == b.block()
        && ["facing", "side", "y_alignment", "z_alignment"]
            .iter()
            .all(|p| a.property(m, p).ok() == b.property(m, p).ok())
}

/// The board `pos` is part of: its controller's position and its size in blocks.
struct Board {
    controller: [i32; 3],
    width: i32,
    height: i32,
    facing: String,
}

fn board(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Board> {
    let m = host.block_states();
    let state = level.block_state(host, pos)?;
    let facing = state.property(&m, "facing").ok()??.to_owned();
    let right = side(&facing);
    let same = |p| {
        level
            .block_state(host, p)
            .is_some_and(|s| joined(&m, state, s))
    };
    let reach = |from: [i32; 3], by: [i32; 3], sign: i32| {
        (1..MAX_SIZE)
            .take_while(|&n| same(add(from, by, n * sign)))
            .count() as i32
    };
    let top = add(pos, [0, 1, 0], reach(pos, [0, 1, 0], 1));
    let controller = add(top, right, -reach(top, right, -1));
    Some(Board {
        controller,
        width: reach(controller, right, 1) + 1,
        height: reach(controller, [0, 1, 0], -1) + 1,
        facing,
    })
}

/// The controller's block entity of the board at `pos`.
pub fn controller(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<BlockEntityRef> {
    host.block_entity(level, board(host, level, pos)?.controller)
}

/// Settings read from a display board's controller block entity and block state.
pub struct DisplaySettings {
    pub station: String,
    pub text: String,
    pub layout: DisplayLayout,
    pub bg_color: i32,
    pub double_sided: bool,
    pub supports_double_sided: bool,
    /// A block atlas sprite drawn across the board, connected from block to block ("" for none).
    pub bg_sprite: String,
    /// The block id whose texture frames the board, as a copycat does ("" for none).
    pub frame_material: String,
}

/// The controller's settings for the board at `pos`.
pub fn settings(host: &dyn Host, level: LevelRef, pos: [i32; 3], entity: BlockEntityRef) -> DisplaySettings {
    let data = entity.data(host).unwrap_or_default();
    let m = host.block_states();
    let state = level.block_state(host, pos);
    let side_prop = state.and_then(|s| s.property(&m, "side").ok().flatten());
    DisplaySettings {
        station: text(&data, "Station").unwrap_or_default(),
        text: text(&data, "StaticText").unwrap_or_default(),
        layout: DisplayLayout::from_name(&text(&data, "Layout").unwrap_or_default()),
        bg_color: int(&data, "BgColor").unwrap_or(NO_BG_COLOR),
        double_sided: side_prop == Some("both"),
        supports_double_sided: side_prop.is_some(),
        bg_sprite: text(&data, "BgSprite").unwrap_or_default(),
        frame_material: text(&data, "FrameMaterial").unwrap_or_default(),
    }
}

/// Updates `"side"` across every block in the board at `pos` when supported (`"front"` or `"both"`).
pub fn set_board_double_sided(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    both: bool,
) {
    let Some(board) = board(&*host, level, pos) else {
        return;
    };
    let value = if both { "both" } else { "front" };
    let right = side(&board.facing);
    let flags = BlockUpdateFlags::CLIENTS;
    for dy in 0..board.height {
        for dx in 0..board.width {
            let p = add(add(board.controller, right, dx), [0, -dy, 0], 1);
            let Some(state) = level.block_state(&*host, p) else {
                continue;
            };
            let next = {
                let m = host.block_states();
                state
                    .property(&m, "side")
                    .ok()
                    .flatten()
                    .and_then(|_| state.with(&m, "side", value).ok())
                    .filter(|&updated| updated != state)
            };
            if let Some(updated) = next {
                let _ = level.set_block(host, p, updated, flags);
            }
        }
    }
}

/// Queues vertical border (`up`/`down`) checks when a display block is placed, moved, or broken.
pub fn block_changed(_host: &dyn LevelHost, event: &BlockChangedEvent) {
    let is_disp = |s: BlockState| {
        DISPLAY_KEYS
            .get()
            .is_some_and(|keys| keys.contains(&s.block()))
    };
    if !is_disp(event.old) && !is_disp(event.new) {
        return;
    }
    let dim = event.dimension.key().id().to_owned();
    let p = event.pos;
    PENDING_BORDERS.with_borrow_mut(|set| {
        for dy in [-1, 0, 1] {
            set.insert((dim.clone(), [p.x, p.y + dy, p.z]));
        }
    });
}

/// Applies queued vertical border (`up`/`down`) property updates on display blocks in `dim`.
pub fn sync_borders(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let todo: Vec<[i32; 3]> = PENDING_BORDERS.with_borrow_mut(|set| {
        let matched: Vec<(String, [i32; 3])> = set
            .iter()
            .filter(|(d, _)| d == dim)
            .cloned()
            .collect();
        for item in &matched {
            set.remove(item);
        }
        matched.into_iter().map(|(_, p)| p).collect()
    });
    if todo.is_empty() {
        return;
    }
    let flags = BlockUpdateFlags::CLIENTS;
    for pos in todo {
        let Some(state) = level.block_state(&*host, pos) else {
            continue;
        };
        if !DISPLAY_KEYS
            .get()
            .is_some_and(|keys| keys.contains(&state.block()))
        {
            continue;
        }
        let above = level.block_state(&*host, [pos[0], pos[1] + 1, pos[2]]);
        let below = level.block_state(&*host, [pos[0], pos[1] - 1, pos[2]]);
        let next = {
            let m = host.block_states();
            let (has_up, has_down) = connected_borders(&m, state, above, below);
            let updated = state
                .with(&m, "up", if has_up { "true" } else { "false" })
                .unwrap_or(state);
            let updated = updated
                .with(&m, "down", if has_down { "true" } else { "false" })
                .unwrap_or(updated);
            (updated != state).then_some(updated)
        };
        if let Some(updated) = next {
            let _ = level.set_block(host, pos, updated, flags);
        }
    }
}

/// Computes whether a display block has joined vertical neighbors above (`up`) and below (`down`).
fn connected_borders(
    m: &dyn BlockMetadata,
    state: BlockState,
    above: Option<BlockState>,
    below: Option<BlockState>,
) -> (bool, bool) {
    let has_up = above.is_some_and(|s| joined(m, state, s));
    let has_down = below.is_some_and(|s| joined(m, state, s));
    (has_up, has_down)
}

fn int(c: &Compound, key: &str) -> Option<i32> {
    match c.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

/// `DyeColor.getTextColor`, with upstream's orange.
fn dye(item: &str) -> Option<i32> {
    Some(
        match item.strip_prefix("minecraft:")?.strip_suffix("_dye")? {
            "white" => 0xFFFFFF,
            "orange" => 0xFF9900,
            "magenta" => 0xFF00FF,
            "light_blue" => 0x9AC0CD,
            "yellow" => 0xFFFF00,
            "lime" => 0xBFFF00,
            "pink" => 0xFF69B4,
            "gray" => 0x808080,
            "light_gray" => 0xD3D3D3,
            "cyan" => 0x00FFFF,
            "purple" => 0xA020F0,
            "blue" => 0x0000FF,
            "brown" => 0x8B4513,
            "green" => 0x00FF00,
            "red" => 0xFF0000,
            "black" => 0x000000,
            _ => return None,
        },
    )
}

/// A dye, glow ink sac, or ink sac used on a display or clock: NBT change and sound.
fn colouring(item: &str, sneaking: bool, allow_bg: bool) -> Option<(Compound, &'static str)> {
    if item == "minecraft:glow_ink_sac" {
        let glow = Compound::from([("IsGlowing".into(), Tag::Byte(1))]);
        return Some((glow, "minecraft:item.glow_ink_sac.use"));
    }
    if item == "minecraft:ink_sac" {
        let clear = if sneaking && allow_bg {
            Compound::from([("BgColor".into(), Tag::Int(NO_BG_COLOR))])
        } else {
            Compound::from([
                ("IsGlowing".into(), Tag::Byte(0)),
                ("Color".into(), Tag::Int(DEFAULT_COLOR)),
            ])
        };
        return Some((clear, "minecraft:item.ink_sac.use"));
    }
    let rgb = dye(item)?;
    let key = if sneaking && allow_bg {
        "BgColor"
    } else {
        "Color"
    };
    let colour = Compound::from([(key.into(), Tag::Int(rgb))]);
    Some((colour, "minecraft:item.dye.use"))
}

fn colour(
    host: &mut dyn ServerHost,
    level: LevelRef,
    entity: BlockEntityRef,
    pos: [i32; 3],
    (change, sound): (Compound, &str),
) {
    if let Err(e) = entity.merge_data(host, change) {
        log::warn!("a display at {pos:?} was not coloured: {e:?}");
        return;
    }
    let at = pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0, None);
}

struct Display;

#[mod_api::sunrise_part]
impl BlockPart for Display {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        match host {
            HostSide::Client(host) => {
                let item = stack.item().id(&*host)?;
                let sneaks = host.local_player()?.entity().is_shift_key_down(&*host) == Some(true);
                let used = if is_wrench(&*host, stack) {
                    !sneaks
                } else {
                    colouring(item, sneaks, true).is_some()
                };
                used.then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let item = stack.item().id(&*host)?.to_owned();
                let level = host.level(click.dimension.key().id())?;
                let player = host.player(click.player)?;
                let sneaks = player.entity().is_shift_key_down(&*host) == Some(true);
                if is_wrench(&*host, stack) {
                    // Sneaking picks the block up, which is the wrench's own use.
                    if sneaks {
                        return None;
                    }
                    crate::navigator::open_display(host, player, level, click.pos);
                    return Some(InteractionResult::Success);
                }
                let change = colouring(&item, sneaks, true)?;
                let entity = controller(&*host, level, click.pos)?;
                if !held::use_one(host, player, click.hand) {
                    return Some(InteractionResult::Fail);
                }
                colour(host, level, entity, click.pos, change);
                Some(InteractionResult::Success)
            }
        }
    }

    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        placement(level, event)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Display {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick_display(event);
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        draw_display(host, event);
    }

    fn block_entity_render_bounding_box(
        &self,
        _host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        let reach = MAX_SIZE as f32;
        for (i, b) in event.bounds.iter_mut().enumerate() {
            *b += if i < 3 { -reach } else { reach };
        }
    }
}

/// `getStateForPlacement`: facing the player and aligned to where they clicked, or as the display
/// it is placed against (not while sneaking).
fn placement(level: LevelSide, event: &StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
    let c = event.context;
    let (yaw, sneaking) = match c.source {
        PlacementSource::Player { yaw, sneaking, .. } => (yaw, sneaking),
        _ => (180.0, false),
    };
    let looking = ["south", "west", "north", "east"]
        [((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize];
    let opposite = match looking {
        "south" => "north",
        "north" => "south",
        "west" => "east",
        _ => "west",
    };
    let with = |s: BlockState, k: &str, v: &str| level.state_with_property(s, k, v).unwrap_or(s);
    let face = face_name(c.face);
    let o = face_offset(c.face);
    let on = [c.pos.x - o[0], c.pos.y - o[1], c.pos.z - o[2]];
    if !sneaking
        && let Some(other) = level.block_state(on)
        && other.block() == event.state.block()
    {
        return Some(Some(other));
    }
    let state = with(event.state, "facing", opposite);
    // How far along the look the click was, 0 to 1 from the near side to the far side.
    let hit = [
        c.hit[0] - f64::from(c.pos.x),
        c.hit[1] - f64::from(c.pos.y),
        c.hit[2] - f64::from(c.pos.z),
    ];
    let depth = match looking {
        "south" => hit[2],
        "north" => 1.0 - hit[2],
        "east" => hit[0],
        _ => 1.0 - hit[0],
    };
    let z = if face == opposite || depth > 2.0 / 3.0 {
        "positive"
    } else if face == looking || depth < 1.0 / 3.0 {
        "negative"
    } else {
        "center"
    };
    let y = if face == "up" || hit[1] < 1.0 / 3.0 {
        "negative"
    } else if face == "down" || hit[1] > 2.0 / 3.0 {
        "positive"
    } else {
        "center"
    };
    // A block without the property keeps its state.
    Some(Some(with(with(state, "z_alignment", z), "y_alignment", y)))
}

fn face_name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

fn face_offset(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

/// The block's default state turned to the player.
fn facing_player(level: LevelSide, event: &StateForPlacementEvent<'_>) -> Option<BlockState> {
    let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
    let yaw = match event.context.source {
        PlacementSource::Player { yaw, .. } => yaw,
        _ => return None,
    };
    let facing = ["north", "east", "south", "west"]
        [((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize];
    level.state_with_property(event.state, "facing", facing)
}

/// Rows of text a board of this height has room for.
fn rows(height: i32, half: bool) -> usize {
    let height = height as usize;
    if half { height } else { height * 3 - 1 }
}

/// What a board shows, by its controller's data.
#[derive(Debug, PartialEq)]
enum Content {
    /// Fixed text on one line (`SIMPLE_TEXT`).
    Fixed(String),
    /// The departures of a station.
    Departures(String),
    /// Lines written by display links (`RICH_TEXT`).
    Linked,
}

fn content(data: &Compound) -> Content {
    let set = |key| text(data, key).filter(|t| !t.is_empty());
    match (set("StaticText"), set("Station")) {
        (Some(fixed), _) => Content::Fixed(fixed),
        (None, Some(station)) => Content::Departures(station),
        (None, None) => Content::Linked,
    }
}

/// The controller's data key of the lines display links wrote.
pub const LINKED: &str = "LinkText";
/// The longest line kept of a display link's text.
const MAX_LINKED: usize = 1024;

/// A line a display link wrote, and which link.
#[derive(Clone, Debug, Default, PartialEq)]
struct Linked {
    text: String,
    link: Option<[i32; 3]>,
}

fn linked(data: &Compound) -> Vec<Linked> {
    let Some(Tag::List(lines)) = data.get(&LINKED.into()) else {
        return Vec::new();
    };
    lines
        .iter()
        .map(|line| match line {
            Tag::Compound(line) => Linked {
                text: text(line, "Text").unwrap_or_default(),
                link: match line.get(&"Link".into()) {
                    Some(Tag::IntArray(at)) => at[..].try_into().ok(),
                    _ => None,
                },
            },
            _ => Linked::default(),
        })
        .collect()
}

fn linked_tag(lines: &[Linked]) -> Tag {
    let line = |l: &Linked| {
        let mut line = Compound::from([("Text".into(), Tag::String(l.text.as_str().into()))]);
        if let Some(link) = l.link {
            line.insert("Link".into(), Tag::IntArray(link.to_vec()));
        }
        Tag::Compound(line)
    };
    Tag::List(lines.iter().map(line).collect())
}

/// Puts what `link` sends into `lines` from line `first` on, of the `rows` there are, in place of
/// all it sent before. Lines of other links outside that stay.
fn write_linked(lines: &mut Vec<Linked>, link: [i32; 3], first: i32, sent: &[String], rows: usize) {
    for line in lines.iter_mut().filter(|l| l.link == Some(link)) {
        *line = Linked::default();
    }
    for (row, sent) in (i64::from(first)..).zip(sent) {
        let Some(row) = usize::try_from(row).ok().filter(|row| *row < rows) else {
            continue;
        };
        if lines.len() <= row {
            lines.resize(row + 1, Linked::default());
        }
        lines[row] = Linked {
            // A tab parts the columns of a departure.
            text: sent.replace('\t', " ").chars().take(MAX_LINKED).collect(),
            link: Some(link),
        };
    }
    lines.truncate(rows);
    while lines.last().is_some_and(|l| l.link.is_none()) {
        lines.pop();
    }
}

/// `AdvancedDisplayTarget.provideStats`: the rows a display link may write on a board, and how
/// many characters wide its progress bars are.
#[cfg_attr(test, allow(dead_code))]
fn room(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(i32, i32)> {
    let board = board(host, level, pos)?;
    let data = host.block_entity(level, board.controller)?.data(host)?;
    let (rows, scale) = match content(&data) {
        Content::Fixed(_) => (1, 0.75),
        _ => (rows(board.height, half_height(host, level, pos)) as i32, 0.4),
    };
    Some((rows, bar_columns(board.width, scale)))
}

fn bar_columns(width: i32, scale: f32) -> i32 {
    ((width * 16 - 3) as f32 / 9.0 / scale) as i32
}

/// `AdvancedDisplayTarget.acceptText`: a display link writes on the board at `pos`. A board that
/// shows departures takes no text, one with a fixed text takes the first line in its place.
#[cfg_attr(test, allow(dead_code))]
fn accept_text(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    link: [i32; 3],
    first: i32,
    sent: &[String],
) {
    let Some(board) = board(&*host, level, pos) else {
        return;
    };
    let Some(entity) = host.block_entity(level, board.controller) else {
        return;
    };
    let Some(data) = entity.data(&*host) else {
        return;
    };
    let rows = rows(board.height, half_height(&*host, level, pos));
    let Some(change) = sent_change(&data, link, first, sent, rows) else {
        return;
    };
    if let Err(e) = entity.merge_data(host, change) {
        log::warn!("the display at {pos:?} took no text: {e:?}");
    }
}

/// What a display link's text changes in the controller's data; None for nothing.
fn sent_change(
    data: &Compound,
    link: [i32; 3],
    first: i32,
    sent: &[String],
    rows: usize,
) -> Option<Compound> {
    let (key, new) = match content(data) {
        Content::Departures(_) => return None,
        Content::Fixed(_) => {
            // An empty text would make it another kind of board.
            let line = sent.first().filter(|l| !l.is_empty()).map_or(" ", |l| l);
            let line: String = line.replace('\t', " ").chars().take(MAX_LINKED).collect();
            ("StaticText", Tag::String(line.as_str().into()))
        }
        Content::Linked => {
            let mut lines = linked(data);
            write_linked(&mut lines, link, first, sent, rows);
            (LINKED, linked_tag(&lines))
        }
    };
    (data.get(&key.into()) != Some(&new)).then(|| Compound::from([(key.into(), new)]))
}

/// Writes the controller's lines when they changed: one a departure, its three columns apart.
fn tick_display(event: &mut BlockEntityTickEvent<'_>) {
    let Some((entity, pos, level)) = event
        .subject
        .with_view(|v| (v.handle(), v.position(), v.level()))
    else {
        return;
    };
    let host = event.subject.host();
    let now = level.game_time(&*host).unwrap_or(0);
    if now % railway::REFRESH_TICKS != 0 {
        return;
    }
    let data = entity.data(&*host).unwrap_or_default();
    let Some(board) = board(&*host, level, pos) else {
        return;
    };
    let max_rows = rows(board.height, half_height(&*host, level, pos));
    let lines = if board.controller != pos {
        Vec::new()
    } else {
        match content(&data) {
            Content::Fixed(fixed) => vec![fixed],
            Content::Departures(station) => {
                let time = level.day_time(&*host).unwrap_or(0);
                let layout = DisplayLayout::from_name(&text(&data, "Layout").unwrap_or_default());
                let deps = railway::with_trains(|trains| {
                    departures(trains, &station, layout.departure_limit(max_rows))
                });
                layout.format_departures(time, &station, &deps, max_rows)
            }
            Content::Linked => linked(&data)
                .into_iter()
                .take(max_rows)
                .map(|l| l.text)
                .collect(),
        }
    };
    let lines = lines
        .iter()
        .map(|line| Tag::String(line.as_str().into()))
        .collect();
    let lines = Tag::List(lines);
    let old = data.get(&"Lines".into());
    let same = match (old, &lines) {
        (None, Tag::List(l)) => l.is_empty(),
        (Some(old), new) => old == new,
        _ => false,
    };
    if !same && let Err(e) = entity.merge_data(host, Compound::from([("Lines".into(), lines)])) {
        log::warn!("the display at {pos:?} was not updated: {e:?}");
    }
}

/// `isSingleLined`: the displays half a block high.
fn half_height(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| s.block().id(host))
        .is_some_and(|id| {
            ["_small", "_half_panel", "_slab", "_sloped"]
                .iter()
                .any(|end| id.ends_with(end))
        })
}

/// Where a display's face is: `getRenderZOffset` (texels from the back, front and back face),
/// `getRenderOffset` (texels from the top).
fn face(block: &str, y: &str, z: &str) -> (f32, f32, f32) {
    let depth = |deep: f32, centre: f32| match z {
        "negative" => (16.05, deep),
        "positive" => (deep, 16.05),
        _ => (centre, centre),
    };
    let top = match y {
        "negative" => 8.0,
        "positive" => 0.0,
        _ => 4.0,
    };
    match block.rsplit(':').next().unwrap_or("") {
        "advanced_display" => {
            let (f, b) = depth(8.05, 13.05);
            (f, b, 0.0)
        }
        "advanced_display_small" => {
            let (f, b) = depth(8.05, 12.05);
            (f, b, top)
        }
        "advanced_display_panel" => {
            let (f, b) = depth(3.05, 9.55);
            (f, b, 0.0)
        }
        "advanced_display_half_panel" => {
            let (f, b) = depth(3.05, 9.55);
            (f, b, top)
        }
        "advanced_display_slab" => (16.05, 16.05, top),
        "advanced_display_sloped" => (14.0, 14.0, 0.75),
        _ => (16.05, 16.05, 0.0),
    }
}

fn turn(facing: &str) -> f32 {
    match facing {
        "north" => 180.0,
        "east" => 90.0,
        "west" => 270.0,
        _ => 0.0,
    }
}

/// A sprite or block id as a display setting may hold it: lowercase letters, digits and
/// `_ - . / :` only, one `:` at most, no `..`, at most 128 characters. Anything else is "".
/// A bare `oak_planks` gets the `minecraft:` namespace.
pub fn sanitize_resource_id(raw: &str) -> String {
    let id = raw.trim();
    let ok = !id.is_empty()
        && id.chars().count() <= 128
        && id.matches(':').count() <= 1
        && !id.contains("..")
        && !id.starts_with(['/', ':'])
        && !id.ends_with(['/', ':'])
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-./:".contains(c));
    match (ok, id.contains(':')) {
        (false, _) => String::new(),
        (true, true) => id.to_owned(),
        (true, false) => format!("minecraft:{id}"),
    }
}

/// The block atlas sprite a copycat frame material is drawn with: the block's own texture,
/// `namespace:block/path`. Blocks whose texture is named differently draw no frame.
pub fn material_sprite(block: &str) -> Option<String> {
    let id = sanitize_resource_id(block);
    let (namespace, path) = id.split_once(':')?;
    Some(format!("{namespace}:block/{path}"))
}

/// One block of a board with the part of a connected sprite it shows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteTile {
    /// Blocks right of the controller, and down from its top.
    pub x: i32,
    pub y: i32,
    /// `[u0, v0, u1, v1]` in texels of 16 per side.
    pub uv: [f32; 4],
}

/// The span of a sprite along one axis that block `i` of `n` shows. The sprite is read as three
/// cells: a board's first block gets the first, its last block the last, and the ones between
/// repeat the middle one, so that a board reads as one frame whatever its size; a single block
/// shows the whole sprite.
fn axis_span(i: i32, n: i32) -> (f32, f32) {
    let third = 16.0 / 3.0;
    if n <= 1 {
        (0.0, 16.0)
    } else if i == 0 {
        (0.0, third)
    } else if i == n - 1 {
        (2.0 * third, 16.0)
    } else {
        (third, 2.0 * third)
    }
}

/// How a `width` by `height` board is covered with one sprite that connects across its blocks.
pub fn connected_tiles(width: i32, height: i32) -> Vec<SpriteTile> {
    let mut tiles = Vec::new();
    for y in 0..height.max(0) {
        for x in 0..width.max(0) {
            let (u0, u1) = axis_span(x, width);
            let (v0, v1) = axis_span(y, height);
            tiles.push(SpriteTile {
                x,
                y,
                uv: [u0, v0, u1, v1],
            });
        }
    }
    tiles
}

/// The four strips of a frame `thickness` blocks wide round a `width` by `height` board, each
/// `[x0, y0, x1, y1]` in blocks from the board's top left, y down: top, bottom, left, right.
pub fn frame_strips(width: f32, height: f32, thickness: f32) -> [[f32; 4]; 4] {
    let t = thickness.min(width / 2.0).min(height / 2.0).max(0.0);
    [
        [0.0, 0.0, width, t],
        [0.0, height - t, width, height],
        [0.0, t, t, height - t],
        [width - t, t, width, height - t],
    ]
}

/// Draws the board's connected sprite and copycat frame behind its text. True when anything
/// backs the text (so a plain colour fill is not needed under the sprite).
fn draw_backing(
    draw: &mut dyn mod_api::BlockEntityDrawContext,
    board: (i32, i32),
    bg_h: f32,
    bg_color: i32,
    sprite: &str,
    material: Option<&str>,
) -> bool {
    let (w, h) = board;
    let tint = if bg_color >= 0 { bg_color as u32 & 0xFF_FFFF } else { 0xFF_FFFF };
    let tile_h = if h == 1 { bg_h } else { 1.0 };
    let mut backed = false;
    if !sprite.is_empty() {
        for tile in connected_tiles(w, h) {
            let (x0, y0) = (tile.x as f32, -(tile.y as f32) * tile_h);
            let (x1, y1) = (x0 + 1.0, y0 - tile_h);
            let z = -0.003;
            backed |= draw.quad(
                sprite,
                [[x0, y0, z], [x0, y1, z], [x1, y1, z], [x1, y0, z]],
                tile.uv,
                tint,
            );
        }
    }
    if let Some(material) = material {
        for [x0, y0, x1, y1] in frame_strips(w as f32, bg_h, 0.0625) {
            let z = -0.001;
            draw.quad(
                material,
                [[x0, -y0, z], [x0, -y1, z], [x1, -y1, z], [x1, -y0, z]],
                [x0 * 16.0, y0 * 16.0, x1 * 16.0, y1 * 16.0],
                0xFF_FFFF,
            );
        }
    }
    backed
}

fn draw_display(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let data = event.entity.nbt();
    let lines: Vec<String> = match data.get(&"Lines".into()) {
        Some(Tag::List(lines)) => lines
            .iter()
            .filter_map(|l| match l {
                Tag::String(s) => Some(s.to_string_lossy()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    let bg_color = int(data, "BgColor").unwrap_or(NO_BG_COLOR);
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let Some(board) = board(host, level, event.pos) else {
        return;
    };
    let bg_sprite = text(data, "BgSprite").unwrap_or_default();
    let material = text(data, "FrameMaterial").and_then(|m| material_sprite(&m));
    if (lines.is_empty() && bg_color < 0 && bg_sprite.is_empty() && material.is_none())
        || board.controller != event.pos
    {
        return;
    }
    let m = host.block_states();
    let get = |p| event.state.property(&m, p).ok().flatten().unwrap_or("");
    let (front, back, top) = face(event.block, get("y_alignment"), get("z_alignment"));
    let half = half_height(host, level, event.pos);
    let colour = int(data, "Color").unwrap_or(DEFAULT_COLOR) as u32 & 0xFF_FFFF;
    let glowing = int(data, "IsGlowing") == Some(1);
    let sloped = event.block.ends_with("_sloped");
    let both = get("side") == "both";
    let bg_h = if half && board.height == 1 {
        0.5
    } else {
        board.height as f32
    };
    let bg_w = board.width as f32;
    for (back_side, z) in [(false, front), (true, back)] {
        if back_side && !both {
            break;
        }
        let draw = &mut *event.draw;
        draw.push();
        let spin = turn(&board.facing) + if back_side { 180.0 } else { 0.0 };
        draw.rotate_about([0.0, 1.0, 0.0], spin, [0.5, 0.5, 0.5]);
        // From behind, the board goes on to the viewer's left of this block.
        let left = if back_side { 1 - board.width } else { 0 } as f32;
        draw.translate([left, 1.0 - top / 16.0, z / 16.0]);
        if sloped {
            draw.rotate_about([1.0, 0.0, 0.0], -22.5, [0.0, 0.0, 0.0]);
        }
        if glowing {
            draw.unlit(true);
        }
        let backed = draw_backing(
            draw,
            (board.width, board.height),
            bg_h,
            bg_color,
            &bg_sprite,
            material.as_deref(),
        );
        draw.unlit(false);
        if bg_color >= 0 && !backed {
            if glowing {
                draw.unlit(true);
            }
            let corners = [
                [0.02, -0.02, -0.002],
                [0.02, -bg_h + 0.02, -0.002],
                [bg_w - 0.02, -bg_h + 0.02, -0.002],
                [bg_w - 0.02, -0.02, -0.002],
            ];
            draw.quad(
                "minecraft:block/white_concrete",
                corners,
                [0.0, 0.0, 16.0, 16.0],
                bg_color as u32 & 0xFF_FFFF,
            );
            draw.unlit(false);
        }
        if !lines.is_empty() {
            draw.scale([1.0 / 64.0, -1.0 / 64.0, 1.0 / 64.0]);
            draw_lines(
                draw,
                &lines,
                board.width as f32 * 64.0,
                half,
                colour,
                glowing,
            );
        }
        draw.pop();
    }
}

/// The lines in font pixels, 64 to a block: 20 apart, 32 on the displays half a block high.
fn draw_lines(
    draw: &mut dyn mod_api::BlockEntityDrawContext,
    lines: &[String],
    width: f32,
    half: bool,
    colour: u32,
    glowing: bool,
) {
    let margin = 4.0;
    let mut put = |s: &str, x: f32, y: f32, room: f32| {
        let text = Text::literal(s);
        let natural = draw.text_width(&text).max(1.0);
        // A text too long for its column is squeezed, as upstream's `minXScale` does.
        let squeeze = (room / natural).clamp(0.4, 1.0);
        draw.push();
        draw.translate([x, y, 0.0]);
        draw.scale([squeeze, 1.0, 1.0]);
        let _ = draw.text(&text, [0.0, 0.0], colour, glowing, None);
        draw.pop();
    };
    for (i, line) in lines.iter().enumerate() {
        let y = if half { 12.0 } else { 8.0 + 20.0 * i as f32 };
        let y = if half { y + 64.0 * i as f32 } else { y };
        let cells: Vec<&str> = line.split('\t').collect();
        if let [time, train, to] = cells[..] {
            let room = width - 2.0 * margin - 32.0;
            put(time, margin, y, 28.0);
            put(train, margin + 32.0, y, room * 0.35 - 4.0);
            put(to, margin + 32.0 + room * 0.35, y, room * 0.65);
        } else {
            put(line, margin, y, width - 2.0 * margin);
        }
    }
}

struct Clock;

#[mod_api::sunrise_part]
impl BlockPart for Clock {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        match host {
            HostSide::Client(host) => {
                let item = stack.item().id(&*host)?;
                let double = item == CLOCK
                    && event.state.property(&host.block_states(), "double") == Ok(Some("false"));
                (double || colouring(item, false, false).is_some())
                    .then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let item = stack.item().id(&*host)?.to_owned();
                let level = host.level(click.dimension.key().id())?;
                if item == CLOCK {
                    return make_double(host, level, event);
                }
                let change = colouring(&item, false, false)?;
                let player = host.player(click.player)?;
                let entity = host.block_entity(level, click.pos)?;
                if !held::use_one(host, player, click.hand) {
                    return Some(InteractionResult::Fail);
                }
                colour(host, level, entity, click.pos, change);
                Some(InteractionResult::Success)
            }
        }
    }

    /// The time above the hotbar.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            let level = host.level(event.click.dimension.key().id())?;
            let player = host.player(event.click.player)?;
            let time = clock(level.day_time(&*host).unwrap_or(0), 0);
            let line = Text::translate(
                "gui.createrailwaysnavigator.time",
                vec![Text::literal(time)],
            );
            let _ = player.action_bar(host, line);
        }
        Some(InteractionResult::Success)
    }

    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        // Only turned to the player: the state of a clock it is placed against, double, is not
        // taken over, which would make two clocks of one.
        facing_player(level, event).map(Some)
    }
}

/// A clock used on a single one makes it show the time on all four sides.
fn make_double(
    host: &mut dyn ServerHost,
    level: LevelRef,
    event: &UseItemOnEvent<'_>,
) -> Option<InteractionResult> {
    let m = host.block_states();
    if event.state.property(&m, "double") != Ok(Some("false")) {
        return None;
    }
    let double = event.state.with(&m, "double", "true").ok()?;
    let player = host.player(event.click.player)?;
    if !held::use_one(host, player, event.click.hand) {
        return Some(InteractionResult::Fail);
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    let _ = level.set_block(host, event.click.pos, double, flags);
    Some(InteractionResult::Success)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Clock {
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let m = host.block_states();
        let get = |p| event.state.property(&m, p).ok().flatten().unwrap_or("");
        let double = get("double") == "true";
        let base = turn(get("facing"));
        let data = event.entity.nbt();
        let colour = int(data, "Color").unwrap_or(DEFAULT_COLOR) as u32 & 0xFF_FFFF;
        let glowing = int(data, "IsGlowing") == Some(1);
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let time = level.day_time(host).unwrap_or(0);
        let minutes = ((time + 6000).rem_euclid(24_000)) as f32 * 0.06;
        for side in 0..4 {
            if !double && side % 2 == 1 {
                continue;
            }
            let draw = &mut *event.draw;
            draw.push();
            draw.rotate_about([0.0, 1.0, 0.0], base + 90.0 * side as f32, [0.5, 0.5, 0.5]);
            draw.translate([0.5, 0.5, if double { 1.005 } else { 0.755 }]);
            if glowing {
                draw.unlit(true);
            }
            hand(draw, minutes / 2.0, 0.22, 0.03, colour);
            hand(draw, minutes * 6.0, 0.33, 0.02, colour);
            draw.unlit(false);
            draw.pop();
        }
    }
}

/// A clock hand `degrees` clockwise from 12, in the face's plane.
fn hand(
    draw: &mut dyn mod_api::BlockEntityDrawContext,
    degrees: f32,
    length: f32,
    half: f32,
    colour: u32,
) {
    draw.push();
    draw.rotate_about([0.0, 0.0, 1.0], -degrees, [0.0, 0.0, 0.0]);
    let corners = [
        [-half, length, 0.0],
        [-half, -0.04, 0.0],
        [half, -0.04, 0.0],
        [half, length, 0.0],
    ];
    draw.quad(
        "minecraft:block/white_concrete",
        corners,
        [0.0, 0.0, 16.0, 16.0],
        colour,
    );
    draw.pop();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moving_display_variants_exclude_the_station_clock() {
        assert_eq!(DISPLAYS.into_iter().collect::<BTreeSet<_>>().len(), 7);
        for id in DISPLAYS {
            assert_ne!(id, CLOCK);
            let name = id.strip_prefix("createrailwaysnavigator:").unwrap();
            assert!(std::path::Path::new("data/createrailwaysnavigator/sunrise/block")
                .join(format!("{name}.json"))
                .is_file());
        }
    }

    #[test]
    fn dyes_and_glow_ink_colour_and_nothing_else_does() {
        assert_eq!(dye("minecraft:orange_dye"), Some(0xFF9900));
        assert!(colouring("minecraft:glow_ink_sac", false, true).is_some());
        assert!(colouring("minecraft:ink_sac", false, true).is_some());
        assert!(colouring("minecraft:stick", false, true).is_none());
        assert!(colouring("other:red_dye", false, true).is_none());
    }

    #[test]
    fn sneak_dye_sets_background_and_sneak_ink_sac_clears_it() {
        let (bg, _) = colouring("minecraft:blue_dye", true, true).unwrap();
        assert_eq!(bg.get(&"BgColor".into()), Some(&Tag::Int(0x0000FF)));
        assert!(bg.get(&"Color".into()).is_none());

        let (clr, _) = colouring("minecraft:ink_sac", true, true).unwrap();
        assert_eq!(clr.get(&"BgColor".into()), Some(&Tag::Int(NO_BG_COLOR)));

        // Non-sneak ink sac resets glowing and text colour.
        let (rst, _) = colouring("minecraft:ink_sac", false, true).unwrap();
        assert_eq!(rst.get(&"IsGlowing".into()), Some(&Tag::Byte(0)));
        assert_eq!(rst.get(&"Color".into()), Some(&Tag::Int(DEFAULT_COLOR)));
    }

    #[test]
    fn a_board_has_room_for_rows_by_its_height() {
        assert_eq!(rows(1, false), 2);
        assert_eq!(rows(2, false), 5);
        assert_eq!(rows(3, true), 3);
    }

    fn sent(lines: &[&str]) -> Vec<String> {
        lines.iter().map(|l| (*l).to_owned()).collect()
    }

    fn shown(data: &Compound) -> Vec<String> {
        linked(data).into_iter().map(|l| l.text).collect()
    }

    #[test]
    fn display_links_write_their_own_lines_of_a_blank_board() {
        let mut data = Compound::new();
        let (a, b) = ([0, 0, 0], [5, 0, 0]);
        let mut send = |link, first, lines: &[&str]| {
            if let Some(change) = sent_change(&data, link, first, &sent(lines), 5) {
                data.extend(change);
            }
            shown(&data)
        };
        assert_eq!(send(a, 0, &["one", "two\tthree"]), ["one", "two three"]);
        assert_eq!(send(b, 3, &["four", "five", "six"]), ["one", "two three", "", "four", "five"]);
        // Fewer lines than before leave none of the old ones.
        assert_eq!(send(a, 0, &["1"]), ["1", "", "", "four", "five"]);
        // A link set to another line moves its text.
        assert_eq!(send(b, 1, &["2"]), ["1", "2"]);
        // Lines off the board are left out.
        assert_eq!(send(b, -1, &["x", "y"]), ["y"]);
        assert_eq!(send(b, i32::MAX, &["x", "y"]), Vec::<String>::new());
    }

    #[test]
    fn a_board_of_departures_takes_no_text_and_a_fixed_text_is_replaced() {
        let mut data = Compound::from([("Station".into(), Tag::String("North".into()))]);
        assert_eq!(content(&data), Content::Departures("North".into()));
        assert_eq!(sent_change(&data, [0; 3], 0, &sent(&["hi"]), 5), None);
        data.insert("StaticText".into(), Tag::String("old".into()));
        for (line, kept) in [("hi", "hi"), ("", " ")] {
            let change = sent_change(&data, [0; 3], 2, &sent(&[line, "more"]), 5).unwrap();
            data.extend(change);
            // It stays a board of fixed text.
            assert_eq!(content(&data), Content::Fixed(kept.into()));
        }
        // The same text again changes nothing.
        assert_eq!(sent_change(&data, [0; 3], 2, &sent(&[""]), 5), None);
    }

    #[test]
    fn a_progress_bar_is_as_wide_as_the_board() {
        assert_eq!(bar_columns(1, 0.4), 3);
        assert_eq!(bar_columns(4, 0.4), 16);
        assert_eq!(bar_columns(4, 0.75), 9);
    }

    #[test]
    fn faces_lie_just_outside_their_shapes() {
        // `AdvancedDisplayPanelBlock`: 3 texels deep.
        let at = face(
            "createrailwaysnavigator:advanced_display_panel",
            "",
            "positive",
        );
        assert_eq!(at, (3.05, 16.05, 0.0));
        let at = face(
            "createrailwaysnavigator:advanced_display_half_panel",
            "negative",
            "center",
        );
        assert_eq!(at, (9.55, 9.55, 8.0));
    }

    #[test]
    fn ids_are_sanitized_and_namespaced() {
        assert_eq!(sanitize_resource_id(" oak_planks "), "minecraft:oak_planks");
        assert_eq!(sanitize_resource_id("create:block/brass_casing"), "create:block/brass_casing");
        for bad in ["", "A:b", "a:b:c", "a/../b", "/a", "a:", "a b", "a\u{e9}"] {
            assert_eq!(sanitize_resource_id(bad), "", "{bad:?}");
        }
        assert_eq!(sanitize_resource_id(&"a".repeat(129)), "");
    }

    #[test]
    fn a_frame_material_is_drawn_with_its_block_texture() {
        assert_eq!(
            material_sprite("oak_planks").as_deref(),
            Some("minecraft:block/oak_planks")
        );
        assert_eq!(
            material_sprite("create:brass_casing").as_deref(),
            Some("create:block/brass_casing")
        );
        assert_eq!(material_sprite("Not Valid"), None);
    }

    #[test]
    fn a_connected_sprite_joins_across_a_board() {
        // One block shows the whole sprite.
        assert_eq!(
            connected_tiles(1, 1),
            vec![SpriteTile { x: 0, y: 0, uv: [0.0, 0.0, 16.0, 16.0] }]
        );
        // Three by two: corners at the corners, the middle column repeats the middle cell.
        let tiles = connected_tiles(3, 2);
        assert_eq!(tiles.len(), 6);
        let third = 16.0 / 3.0;
        assert_eq!(tiles[0].uv, [0.0, 0.0, third, third]);
        assert_eq!(tiles[1].uv, [third, 0.0, 2.0 * third, third]);
        assert_eq!(tiles[2].uv, [2.0 * third, 0.0, 16.0, third]);
        assert_eq!(tiles[5].uv, [2.0 * third, 2.0 * third, 16.0, 16.0]);
        assert!(connected_tiles(0, 3).is_empty());
    }

    #[test]
    fn a_frame_is_four_strips_that_do_not_overlap() {
        let [top, bottom, left, right] = frame_strips(3.0, 2.0, 0.0625);
        assert_eq!(top, [0.0, 0.0, 3.0, 0.0625]);
        assert_eq!(bottom, [0.0, 1.9375, 3.0, 2.0]);
        assert_eq!(left, [0.0, 0.0625, 0.0625, 1.9375]);
        assert_eq!(right, [2.9375, 0.0625, 3.0, 1.9375]);
        // A frame never grows past half the board.
        let [t, b, ..] = frame_strips(1.0, 0.5, 1.0);
        assert_eq!((t[3], b[1]), (0.25, 0.25));
    }
}
