//! The dashboard (`DashboardBlock`): a small display with four lines, written by a clipboard, a
//! name tag or a display link, dyed like a sign, and shown over the hotbar of a player sitting in
//! front of it.

use crate::clicks::{is_wrench, offset};
use crate::create_kinetics::{client_level, direction_name, parse_direction};
use crate::engine::{nearest_directions, opposite_direction};
use crate::figures::translate;
use mod_api::text::TextStyle;
use mod_api::{
    BlockClick, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart,
    BlockState, BlockUpdateFlags, ClientHost, Compound, Direction, Flow, FluidKey, Hand, Host,
    HostBlockStates, HostSide, InteractionResult, LevelRef, LevelSide, PlacementSource, Registrar,
    RightClickBlockEvent, SoundSource, StateForPlacementEvent, Tag, Text,
    UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::sync::OnceLock;

pub const DASHBOARD: &str = "create_connected:dashboard";
/// The lines, their colour and their glow, under a sign's keys (`SignText.DIRECT_CODEC`).
const TEXT: &str = "text";
const LINES: usize = 4;
/// `getMaxTextLineWidth`: the characters a display link writes, and the pixels a line may take.
const WIDTH: usize = 90;
/// `DisplayTargetStats` of `DashboardDisplayTarget`.
#[cfg(not(test))]
const COLUMNS: i32 = 15;
/// The longest line kept from an item or a save.
const LONGEST: usize = 256;

/// `DyeColor.getTextColor`.
const COLORS: [(&str, u32); 16] = [
    ("white", 0xFF_FFFF),
    ("orange", 0xFF_681F),
    ("magenta", 0xFF_00FF),
    ("light_blue", 0x9A_C0CD),
    ("yellow", 0xFF_FF00),
    ("lime", 0xBF_FF00),
    ("pink", 0xFF_69B4),
    ("gray", 0x80_8080),
    ("light_gray", 0xD3_D3D3),
    ("cyan", 0x00_FFFF),
    ("purple", 0xA0_20F0),
    ("blue", 0x00_00FF),
    ("brown", 0x8B_4513),
    ("green", 0x00_FF00),
    ("red", 0xFF_0000),
    ("black", 0x00_0000),
];

#[derive(Clone, Debug, PartialEq, Eq)]
struct Shown {
    lines: [String; LINES],
    /// An index in [`COLORS`].
    color: usize,
    glowing: bool,
}

impl Default for Shown {
    fn default() -> Self {
        Self { lines: std::array::from_fn(|_| String::new()), color: 0, glowing: false }
    }
}

/// The plain text of a text component kept as NBT.
fn plain(tag: &Tag) -> String {
    match tag {
        Tag::String(s) => s.to_string_lossy(),
        Tag::List(parts) => parts.iter().map(plain).collect(),
        Tag::Compound(c) => {
            ["text", "extra"].iter().filter_map(|key| c.get(&(*key).into())).map(plain).collect()
        }
        _ => String::new(),
    }
}

fn cut(text: &str, longest: usize) -> String {
    text.chars().take(longest).collect()
}

impl Shown {
    fn read(data: &Compound) -> Self {
        let mut shown = Self::default();
        let Some(Tag::Compound(text)) = data.get(&TEXT.into()) else {
            return shown;
        };
        if let Some(Tag::List(messages)) = text.get(&"messages".into()) {
            for (line, message) in shown.lines.iter_mut().zip(messages.iter()) {
                *line = cut(&plain(message), LONGEST);
            }
        }
        if let Some(Tag::String(color)) = text.get(&"color".into()) {
            let color = color.to_string_lossy();
            shown.color = COLORS.iter().position(|(name, _)| *name == color).unwrap_or(0);
        }
        shown.glowing =
            matches!(text.get(&"has_glowing_text".into()), Some(Tag::Byte(b)) if *b != 0);
        shown
    }

    fn tag(&self) -> Compound {
        let messages = self.lines.iter().map(|line| Tag::String(line.as_str().into())).collect();
        let text = Compound::from([
            ("messages".into(), Tag::List(messages)),
            ("color".into(), Tag::String(COLORS[self.color].0.into())),
            ("has_glowing_text".into(), Tag::Byte(i8::from(self.glowing))),
        ]);
        Compound::from([(TEXT.into(), Tag::Compound(text))])
    }

    fn is_empty(&self) -> bool {
        self.lines.iter().all(String::is_empty)
    }

    /// `getStatusLine`: the lines beside each other, for the hotbar.
    fn status(&self) -> Option<String> {
        let lines: Vec<&str> =
            self.lines.iter().map(String::as_str).filter(|line| !line.is_empty()).collect();
        (!lines.is_empty()).then(|| lines.join("   "))
    }

    fn apply(&mut self, change: Change) {
        match change {
            Change::Clear => self.lines = Self::default().lines,
            Change::Write(lines) => {
                for (to, line) in self.lines.iter_mut().zip(lines) {
                    *to = cut(&line, LONGEST);
                }
            }
            Change::Dye(color) => self.color = color,
            Change::Glow(glowing) => self.glowing = glowing,
        }
    }

    /// `DashboardDisplayTarget.acceptText`.
    #[cfg_attr(test, allow(dead_code))]
    fn write_from(&mut self, line: i32, text: &[String]) {
        for (at, text) in (line..).zip(text) {
            if let Some(to) = usize::try_from(at).ok().and_then(|at| self.lines.get_mut(at)) {
                *to = cut(text, WIDTH);
            }
        }
    }
}

/// What an item does to the text.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Change {
    Clear,
    /// These lines are written from the first on; the others stay.
    Write(Vec<String>),
    Dye(usize),
    Glow(bool),
}

/// The entries of the page a clipboard was last open at, each split into its lines
/// (`ClipboardEntry.getLastViewedEntries`).
fn clipboard_lines(components: Option<&Compound>) -> Vec<String> {
    fn inside<'a>(c: &'a Compound, key: &str) -> Option<&'a Compound> {
        match c.get(&key.into())? {
            Tag::Compound(c) => Some(c),
            _ => None,
        }
    }
    let content = components
        .and_then(|c| inside(c, "minecraft:custom_data"))
        .and_then(|c| inside(c, "create:clipboard_content"));
    let Some(content) = content else {
        return Vec::new();
    };
    let pages: Vec<&Tag> = match content.get(&"pages".into()) {
        Some(Tag::List(pages)) => pages.iter().collect(),
        _ => return Vec::new(),
    };
    let page = match content.get(&"previously_opened_page".into()) {
        Some(Tag::Int(page)) => usize::try_from(*page).unwrap_or(0),
        _ => 0,
    };
    let Some(Tag::List(entries)) = pages.get(page.min(pages.len().saturating_sub(1))) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| match entry {
            Tag::Compound(entry) => {
                Some(entry.get(&"text".into()).map(plain).unwrap_or_default())
            }
            _ => None,
        })
        .flat_map(|text| text.split('\n').map(str::to_owned).collect::<Vec<_>>())
        .take(LINES)
        .collect()
}

/// `DashboardBlock.useItemOn`: what the held item does, or none when the click is left to it.
fn change_of(item: Option<&str>, components: Option<&Compound>) -> Option<Change> {
    let Some(item) = item else {
        return Some(Change::Clear);
    };
    match item {
        "minecraft:name_tag" => {
            let name = components?.get(&"minecraft:custom_name".into())?;
            Some(Change::Write(vec![plain(name)]))
        }
        "create:clipboard" => Some(Change::Write(clipboard_lines(components))),
        "minecraft:glow_ink_sac" => Some(Change::Glow(true)),
        "minecraft:ink_sac" => Some(Change::Glow(false)),
        _ => {
            let dye = item.strip_prefix("minecraft:")?.strip_suffix("_dye")?;
            COLORS.iter().position(|(name, _)| *name == dye).map(Change::Dye)
        }
    }
}

fn sound_of(change: &Change) -> Option<&'static str> {
    match change {
        Change::Dye(_) => Some("minecraft:item.dye.use"),
        Change::Glow(true) => Some("minecraft:item.glow_ink_sac.use"),
        Change::Glow(false) => Some("minecraft:item.ink_sac.use"),
        _ => None,
    }
}

fn use_dashboard(host: HostSide<'_>, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let change = {
        let host: &dyn Host = match &host {
            HostSide::Client(host) => &**host,
            HostSide::Server(host) => &**host,
        };
        let item = click.stack.map(|s| s.item().id(host).unwrap_or_default());
        change_of(item, click.stack.and_then(|s| s.components()).map(|c| c.as_nbt()))?
    };
    if let HostSide::Server(host) = host {
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let before = Shown::read(&entity.data(&*host).unwrap_or_default());
        let sound = sound_of(&change);
        // Dye and ink only take on written lines, as on a sign.
        if sound.is_none() || !before.is_empty() {
            let mut after = before.clone();
            after.apply(change);
            if after != before {
                let _ = entity.merge_data(host, after.tag());
                if let Some(sound) = sound {
                    let at = crate::center(click.pos);
                    level.play_sound(host, sound, at, SoundSource::Blocks, 1.0, 1.0, None);
                }
            }
        }
    }
    Some(InteractionResult::Success)
}

/// The `right_click_block` hook: a wrench opens or closes the dashboard to the hotbar
/// (`DashboardBlock.onWrenched`).
pub fn right_click(mut host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let state = {
        let host: &dyn Host = match &host {
            HostSide::Client(host) => &**host,
            HostSide::Server(host) => &**host,
        };
        wrenched(host, click)
    };
    let Some((level, state)) = state else {
        return Flow::Continue;
    };
    if let HostSide::Server(host) = host.reborrow() {
        let open = property(&*host, state, "open").as_deref() != Some("true");
        let next = state.with(&host.block_states(), "open", if open { "true" } else { "false" });
        if let Ok(next) = next {
            let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next, all);
            if let Some(player) = host.player(click.player) {
                let _ = player.action_bar(host, translate(status_key(open)));
            }
        }
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn wrenched(host: &dyn Host, click: &BlockClick<'_>) -> Option<(LevelRef, BlockState)> {
    if click.hand != Hand::Main || !is_wrench(click.stack?.item().id(host)?) {
        return None;
    }
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(host, click.pos)?;
    let player = host.player(click.player)?;
    let turned = state.block().id(host) == Some(DASHBOARD)
        && player.entity().is_shift_key_down(host) != Some(true)
        && player.may_build(host) == Some(true);
    turned.then_some((level, state))
}

fn status_key(open: bool) -> &'static str {
    if open {
        "create_connected.dashboard.activate_hud"
    } else {
        "create_connected.dashboard.deactivate_hud"
    }
}

fn property(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    state.property(&host.block_states(), name).ok().flatten().map(str::to_owned)
}

fn facing_of(host: &dyn Host, state: BlockState) -> Direction {
    property(host, state, "facing")
        .as_deref()
        .and_then(parse_direction)
        .unwrap_or(Direction::North)
}

// ---------------------------------------------------------------------------------------------
// The hotbar

/// What a sitting player's hotbar shows.
struct Hud {
    seat: [i32; 3],
    /// The dashboard shown last.
    dashboard: [i32; 3],
    ticks: usize,
}

thread_local! {
    static HUD: RefCell<(u32, Option<Hud>)> = const { RefCell::new((0, None)) };
}

const HUD_TICKS: usize = 4;
const CYCLE_TICKS: usize = 40;

/// The open dashboards with text around a seat, in the order they take turns.
fn dashboards(
    host: &dyn ClientHost,
    level: LevelRef,
    seat: [i32; 3],
) -> Vec<([i32; 3], Text)> {
    // `Iterate.horizontalDirections`.
    [Direction::South, Direction::West, Direction::North, Direction::East]
        .into_iter()
        .filter_map(|side| {
            let at = offset(seat, side);
            let state = level.block_state(host, at)?;
            if state.block().id(host)? != DASHBOARD
                || facing_of(host, state) != opposite_direction(side)
                || property(host, state, "open").as_deref() != Some("true")
            {
                return None;
            }
            let shown = Shown::read(&host.block_entity(level, at)?.data(host)?);
            let mut style = TextStyle::default();
            style.color = Some(format!("#{:06X}", COLORS[shown.color].1));
            Some((at, Text::literal(shown.status()?).with_style(style)))
        })
        .collect()
}

/// The blocks a player at `at` may be sitting on, the nearest first: their centres are within
/// `DashboardBlockEntity.displayStatus`'s reach.
fn seats(at: [f64; 3]) -> Vec<[i32; 3]> {
    let base = at.map(|v| v.floor() as i32);
    let mut near: Vec<(f64, [i32; 3])> = Vec::new();
    for dy in -1..=1 {
        for dz in -1..=1 {
            for dx in -1..=1 {
                let seat = [base[0] + dx, base[1] + dy, base[2] + dz];
                let away: f64 =
                    (0..3).map(|i| (f64::from(seat[i]) + 0.5 - at[i]).powi(2)).sum();
                if away <= 1.2 {
                    near.push((away, seat));
                }
            }
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    near.into_iter().map(|(_, seat)| seat).collect()
}

fn sitting_at(host: &dyn ClientHost) -> Option<(LevelRef, Vec<[i32; 3]>)> {
    let entity = host.local_player()?.entity();
    if entity.is_passenger(host) != Some(true) {
        return None;
    }
    Some((client_level(host)?, seats(entity.position(host)?)))
}

pub fn client_tick(host: &mut dyn ClientHost) {
    let (due, was) = HUD.with_borrow_mut(|(tick, hud)| {
        *tick = tick.wrapping_add(1);
        let due = *tick % HUD_TICKS as u32 == 0;
        (due, if due { hud.take() } else { None })
    });
    if !due {
        return;
    }
    let found = sitting_at(&*host).and_then(|(level, seats)| {
        seats.into_iter().find_map(|seat| {
            let all = dashboards(&*host, level, seat);
            (!all.is_empty()).then_some((seat, all))
        })
    });
    let Some((seat, all)) = found else {
        if let Some(was) = was {
            let closed = client_level(&*host)
                .and_then(|level| level.block_state(&*host, was.dashboard))
                .filter(|state| state.block().id(&*host) == Some(DASHBOARD))
                .is_some_and(|state| {
                    property(&*host, state, "open").as_deref() == Some("false")
                });
            let text =
                if closed { translate(status_key(false)) } else { Text::literal(String::new()) };
            let _ = host.set_overlay_message(text, false);
        }
        return;
    };
    let ticks = was.filter(|was| was.seat == seat).map_or(0, |was| was.ticks);
    let (dashboard, text) = all[ticks / CYCLE_TICKS % all.len()].clone();
    let _ = host.set_overlay_message(text, false);
    HUD.with_borrow_mut(|(_, hud)| {
        *hud = Some(Hud { seat, dashboard, ticks: ticks.wrapping_add(HUD_TICKS) });
    });
}

// ---------------------------------------------------------------------------------------------
// The block

static WATER: OnceLock<FluidKey> = OnceLock::new();

struct DashboardPart;

#[mod_api::sunrise_part]
impl BlockPart for DashboardPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let facing = match event.context.source {
            PlacementSource::Player { yaw, sneaking, .. } => {
                let look = nearest_directions(yaw, 0.0)[0];
                if sneaking { look } else { opposite_direction(look) }
            }
            _ => return None,
        };
        let placed = level
            .state_with_property(event.state, "facing", direction_name(facing))
            .unwrap_or(event.state);
        let water = event.fluid.source && WATER.get() == Some(&event.fluid.fluid);
        let logged = level.state_with_property(placed, "waterlogged", &water.to_string());
        Some(Some(logged.unwrap_or(placed)))
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        use_dashboard(host, event.click)
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        // An item the dashboard leaves alone also gets here.
        event.click.stack.is_none().then_some(())?;
        use_dashboard(host, event.click)
    }
}

/// `SignRenderer.getDarkColor`.
fn dark(color: u32) -> u32 {
    let part = |shift: u32| (f64::from((color >> shift) & 0xFF) * 0.4) as u32;
    part(16) << 16 | part(8) << 8 | part(0)
}

/// `AngleHelper`-free `-facing.toYRot()`.
fn yaw(facing: Direction) -> f32 {
    match facing {
        Direction::West => -90.0,
        Direction::North => -180.0,
        Direction::East => -270.0,
        _ => 0.0,
    }
}

/// The start of a line that fits, broken at a space where there is one (`Font.split`).
fn first_line(text: &str, fits: impl Fn(&str) -> bool) -> &str {
    if fits(text) {
        return text;
    }
    let ends = || text.char_indices().map(|(i, _)| i);
    let most = ends().take_while(|&i| fits(&text[..i])).last().unwrap_or(0);
    let space = text[..most].rfind(' ').filter(|i| *i > 0);
    // A space right after what fits is where the line ends anyway.
    if text[most..].starts_with(' ') { &text[..most] } else { &text[..space.unwrap_or(most)] }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DashboardPart {
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(Shown::read(event.entity.nbt()).tag())
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let shown = Shown::read(event.entity.nbt());
        if shown.is_empty() {
            return;
        }
        let near = host
            .camera_entity()
            .and_then(|camera| camera.position(host))
            .is_some_and(|at| {
                let center = crate::center(event.pos);
                (0..3).map(|i| (at[i] - center[i]).powi(2)).sum::<f64>() < 256.0
            });
        let color = COLORS[shown.color].1;
        let (color, outline) = if shown.glowing {
            (color, (near || color == 0).then_some(0))
        } else {
            (dark(color), None)
        };
        let facing = facing_of(host, event.state);
        let draw = &mut *event.draw;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], yaw(facing), [0.5; 3]);
        draw.translate([0.5, 0.75, 0.5625]);
        draw.rotate_about([1.0, 0.0, 0.0], -66.80141, [0.0; 3]);
        draw.translate([0.0, 0.21875, 0.009375]);
        draw.scale([0.008125, -0.008125, 0.008125]);
        for (i, line) in shown.lines.iter().enumerate() {
            let text = {
                let fits = |s: &str| {
                    draw.text_width(&Text::literal(s.to_owned())) <= WIDTH as f32
                };
                Text::literal(first_line(line, fits).to_owned())
            };
            let x = -(draw.text_width(&text) / 2.0).floor();
            let _ = draw.text(&text, [x, i as f32 * 10.0 - 20.0], color, shown.glowing, outline);
        }
        draw.pop();
        draw.keep();
    }
}

pub fn register(r: &mut dyn Registrar) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    let kind = r.block_entity_type("dashboard").blocks(&[DASHBOARD]).build();
    let _ = r.block_entity_part(&kind, DashboardPart);
    #[cfg(not(test))]
    {
        use create::api::display::{DisplayStats, DisplayTarget, register_target};
        let target = DisplayTarget::new(
            |_| DisplayStats::new(LINES as i32, COLUMNS),
            |t| {
                let Some(entity) = t.host.block_entity(t.level, t.pos) else {
                    return;
                };
                let before = Shown::read(&entity.data(&*t.host).unwrap_or_default());
                let mut after = before.clone();
                after.write_from(t.line, t.text);
                if after != before {
                    let _ = entity.merge_data(&mut *t.host, after.tag());
                }
            },
        );
        if let Err(error) = register_target(DASHBOARD, target) {
            log::error!("the dashboard was refused as a display target: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn string(text: &str) -> Tag {
        Tag::String(text.into())
    }

    fn clipboard(page: i32) -> Compound {
        let entry = |text: &str| Tag::Compound(Compound::from([("text".into(), string(text))]));
        let first = Tag::List([entry("other")].into_iter().collect());
        let second = Tag::List([entry("one\ntwo"), entry("three")].into_iter().collect());
        let content = Compound::from([
            ("pages".into(), Tag::List([first, second].into_iter().collect())),
            ("previously_opened_page".into(), Tag::Int(page)),
        ]);
        let data = Compound::from([("create:clipboard_content".into(), Tag::Compound(content))]);
        Compound::from([("minecraft:custom_data".into(), Tag::Compound(data))])
    }

    /// Any click opened and closed it.
    #[test]
    fn items_write_dye_and_clear_a_dashboard() {
        let item = |id, c: Option<&Compound>| change_of(Some(id), c);
        assert_eq!(change_of(None, None), Some(Change::Clear));
        assert_eq!(item("minecraft:stone", None), None);
        assert_eq!(item("minecraft:honeycomb", None), None);
        assert_eq!(item("minecraft:name_tag", Some(&Compound::new())), None);
        let named = Compound::from([("minecraft:custom_name".into(), string("Speed"))]);
        assert_eq!(
            item("minecraft:name_tag", Some(&named)),
            Some(Change::Write(vec!["Speed".into()]))
        );
        assert_eq!(
            item("create:clipboard", Some(&clipboard(1))),
            Some(Change::Write(vec!["one".into(), "two".into(), "three".into()]))
        );
        assert_eq!(
            item("create:clipboard", Some(&clipboard(9))),
            item("create:clipboard", Some(&clipboard(1)))
        );
        assert_eq!(item("minecraft:red_dye", None), Some(Change::Dye(14)));
        assert_eq!(item("minecraft:glow_ink_sac", None), Some(Change::Glow(true)));
        assert_eq!(item("minecraft:ink_sac", None), Some(Change::Glow(false)));
    }

    #[test]
    fn the_text_is_saved_and_read_again() {
        let mut shown = Shown::default();
        shown.apply(Change::Write(vec!["a".into(), String::new(), "c".into()]));
        shown.apply(Change::Dye(5));
        shown.apply(Change::Glow(true));
        assert_eq!(Shown::read(&shown.tag()), shown);
        assert_eq!(shown.status().as_deref(), Some("a   c"));
        shown.apply(Change::Clear);
        assert!(shown.is_empty() && shown.status().is_none());
        assert_eq!((shown.color, shown.glowing), (5, true));
        assert_eq!(Shown::read(&Compound::new()), Shown::default());
    }

    #[test]
    fn a_display_link_writes_only_the_four_lines() {
        let mut shown = Shown::default();
        let text: Vec<String> = ["a", "b", "c"].map(str::to_owned).into();
        shown.write_from(2, &text);
        assert_eq!(shown.lines, ["", "", "a", "b"].map(str::to_owned));
        shown.write_from(-1, &text);
        assert_eq!(shown.lines, ["b", "c", "a", "b"].map(str::to_owned));
        shown.write_from(0, &["x".repeat(200)]);
        assert_eq!(shown.lines[0].len(), WIDTH);
    }

    #[test]
    fn a_player_reads_the_dashboards_of_the_seat_they_are_on() {
        let seats = seats([10.5, 64.3, -3.5]);
        assert_eq!(seats[0], [10, 64, -4]);
        assert!(!seats.contains(&[11, 65, -4]));
        for side in Direction::ALL {
            assert_eq!(crate::engine::direction_offset(side), side.normal());
        }
    }

    #[test]
    fn a_line_too_long_ends_at_a_space() {
        let fits = |s: &str| s.len() <= 5;
        assert_eq!(first_line("abc", fits), "abc");
        assert_eq!(first_line("ab cdef", fits), "ab");
        assert_eq!(first_line("abcde fgh", fits), "abcde");
        assert_eq!(first_line("abcdefgh", fits), "abcde");
        assert_eq!((dark(0xFF_FFFF), dark(0)), (0x66_6666, 0));
    }
}
