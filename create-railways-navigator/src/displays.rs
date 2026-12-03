//! The advanced displays and the station clock.
//!
//! A display joins the same displays beside, above and below it into one board; its controller is
//! the top block at the viewer's left. The controller's block entity holds the settings and the
//! lines the server wrote, which every client gets with the block entity.

use crate::engine::{clock, departures};
use crate::railway::{self, text};
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntityRenderBoundingBoxEvent, BlockEntitySubmitEvent,
    BlockEntityTickEvent, BlockMetadata, BlockPart, BlockState, BlockUpdateFlags, ClientHost,
    Compound, Direction, Host, HostBlockStates, HostSide, InteractionResult, LevelRef, LevelSide,
    PlacementSource, Registrar, ServerHost, SoundSource, StateForPlacementEvent, Tag, Text,
    UseItemOnEvent, UseWithoutItemEvent,
};

const DISPLAYS: [&str; 7] = [
    "createrailwaysnavigator:advanced_display_block",
    "createrailwaysnavigator:advanced_display",
    "createrailwaysnavigator:advanced_display_small",
    "createrailwaysnavigator:advanced_display_panel",
    "createrailwaysnavigator:advanced_display_half_panel",
    "createrailwaysnavigator:advanced_display_slab",
    "createrailwaysnavigator:advanced_display_sloped",
];
const CLOCK: &str = "createrailwaysnavigator:train_station_clock";

/// The most blocks a board spans each way.
const MAX_SIZE: i32 = 16;
/// `BasicDisplaySettings`: white text until it is dyed.
pub const DEFAULT_COLOR: i32 = 0xFFFFFF;

pub fn register(r: &mut dyn Registrar) {
    for id in DISPLAYS {
        let key = r.block_key(id);
        r.block_part(key, Display);
    }
    let kind = r
        .block_entity_type("advanced_display_block_entity")
        .blocks(&DISPLAYS)
        .build();
    if let Err(e) = r.block_entity_part(&kind, Display) {
        log::error!("the display's block entity was refused: {e:?}");
    }
    let key = r.block_key(CLOCK);
    r.block_part(key, Clock);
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

pub fn settings(host: &dyn Host, entity: BlockEntityRef) -> (String, String) {
    let data = entity.data(host).unwrap_or_default();
    (
        text(&data, "Station").unwrap_or_default(),
        text(&data, "StaticText").unwrap_or_default(),
    )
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

/// A dye or a glow ink sac used on a display or clock: what changes and the sound.
fn colouring(item: &str) -> Option<(Compound, &'static str)> {
    if item == "minecraft:glow_ink_sac" {
        let glow = Compound::from([("IsGlowing".into(), Tag::Byte(1))]);
        return Some((glow, "minecraft:item.glow_ink_sac.use"));
    }
    let colour = Compound::from([("Color".into(), Tag::Int(dye(item)?))]);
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
                let used = item == "create:wrench" || colouring(item).is_some();
                let sneaks = host.local_player()?.entity().is_shift_key_down(&*host) == Some(true);
                (used && !(item == "create:wrench" && sneaks)).then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let item = stack.item().id(&*host)?.to_owned();
                let level = host.level(click.dimension.key().id())?;
                let player = host.player(click.player)?;
                if item == "create:wrench" {
                    // Sneaking picks the block up, which is the wrench's own use.
                    if player.entity().is_shift_key_down(&*host) == Some(true) {
                        return None;
                    }
                    crate::navigator::open_display(host, player, level, click.pos);
                    return Some(InteractionResult::Success);
                }
                let change = colouring(&item)?;
                let entity = controller(&*host, level, click.pos)?;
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
    let lines: Vec<Tag> = if board.controller != pos {
        Vec::new()
    } else if let Some(fixed) = text(&data, "StaticText").filter(|t| !t.is_empty()) {
        vec![Tag::String(fixed.as_str().into())]
    } else if let Some(station) = text(&data, "Station").filter(|t| !t.is_empty()) {
        let time = level.day_time(&*host).unwrap_or(0);
        let half = half_height(&*host, level, pos);
        railway::with_trains(|trains| departures(trains, &station, rows(board.height, half)))
            .into_iter()
            .map(|d| {
                let line = format!(
                    "{}\t{}\t{}",
                    clock(time, d.departure),
                    d.train,
                    d.destination
                );
                Tag::String(line.as_str().into())
            })
            .collect()
    } else {
        Vec::new()
    };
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

fn draw_display(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let data = event.entity.nbt();
    let Some(Tag::List(lines)) = data.get(&"Lines".into()) else {
        return;
    };
    let lines: Vec<String> = lines
        .iter()
        .filter_map(|l| match l {
            Tag::String(s) => Some(s.to_string_lossy()),
            _ => None,
        })
        .collect();
    let Some(level) = host.level(host.dimension()) else {
        return;
    };
    let Some(board) = board(host, level, event.pos) else {
        return;
    };
    if lines.is_empty() || board.controller != event.pos {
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
        draw.scale([1.0 / 64.0, -1.0 / 64.0, 1.0 / 64.0]);
        draw_lines(
            draw,
            &lines,
            board.width as f32 * 64.0,
            half,
            colour,
            glowing,
        );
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
                (double || colouring(item).is_some()).then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let item = stack.item().id(&*host)?.to_owned();
                let level = host.level(click.dimension.key().id())?;
                if item == CLOCK {
                    return make_double(host, level, event);
                }
                let change = colouring(&item)?;
                let entity = host.block_entity(level, click.pos)?;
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
    if !crate::navigator::use_one(host, player, event.click.hand) {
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
    fn dyes_and_glow_ink_colour_and_nothing_else_does() {
        assert_eq!(dye("minecraft:orange_dye"), Some(0xFF9900));
        assert!(colouring("minecraft:glow_ink_sac").is_some());
        assert!(colouring("minecraft:stick").is_none());
        assert!(colouring("other:red_dye").is_none());
    }

    #[test]
    fn a_board_has_room_for_rows_by_its_height() {
        assert_eq!(rows(1, false), 2);
        assert_eq!(rows(2, false), 5);
        assert_eq!(rows(3, true), 3);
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
}
