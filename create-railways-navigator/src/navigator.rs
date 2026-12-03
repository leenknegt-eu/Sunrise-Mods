//! The Navigator: the item and its lectern, the payloads and the two screens.
//!
//! The server owns the railway and does the search. A screen asks and draws what comes back.

use crate::engine::{clock, connections};
use crate::{displays, railway};
use mod_api::client::widgets::{Button, TextField};
use mod_api::{
    BlockPart, BlockUpdateFlags, ClientHost, Compound, DrawContext, Hand, Host, HostBlockStates,
    HostSide, Identifier, InteractionResult, ItemPart, ItemStack, LevelRef, PayloadId, PlayerRef,
    Registrar, ScreenInitPostEvent, ScreenRenderPostEvent, ServerHost, StateConstraint, Tag, Text,
    ToClient, ToServer, UseItemEvent, UseItemOnEvent, UseOnEvent, UseWithoutItemEvent, Wire,
};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

/// The mod's id, which names its screen.
const ID: &str = "createrailwaysnavigator";
const NAVIGATOR: &str = "createrailwaysnavigator:navigator";
const LECTERN: &str = "createrailwaysnavigator:navigator_lectern";
/// The longest station name or text a client may send.
const MAX_TEXT: usize = 128;
/// Connections shown for one search.
const MAX_ROUTES: usize = 6;
/// How far a player may be from the display they set (`Player.canInteractWithBlock`).
const REACH: f64 = 8.0;

#[derive(Clone, Debug, Wire)]
enum ToServerMessage {
    Stations,
    Search {
        from: String,
        to: String,
    },
    SetDisplay {
        pos: [i32; 3],
        station: String,
        text: String,
    },
}

#[derive(Clone, Debug, Wire)]
enum ToClientMessage {
    Stations(Vec<String>),
    /// The connections found, each a list of lines ready to draw.
    Routes(Vec<Vec<String>>),
    EditDisplay {
        pos: [i32; 3],
        station: String,
        text: String,
        stations: Vec<String>,
    },
}

static TO_SERVER: OnceLock<ToServer<ToServerMessage>> = OnceLock::new();
static TO_CLIENT: OnceLock<ToClient<ToClientMessage>> = OnceLock::new();

/// What the open screen is for.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Mode {
    #[default]
    Search,
    Display([i32; 3]),
}

#[derive(Debug, Default)]
struct Screen {
    mode: Mode,
    /// The two fields: from and to, or the station and the fixed text.
    fields: [String; 2],
    stations: Vec<String>,
    /// None before a search.
    routes: Option<Vec<Vec<String>>>,
    /// A translation key shown in place of the results.
    notice: Option<&'static str>,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);

fn screen() -> MutexGuard<'static, Option<Screen>> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.item_key(NAVIGATOR);
    r.item_part(key, Navigator);
    let key = r.block_key(LECTERN);
    r.block_part(key, Lectern);

    let mut payloads = r.payload_handlers();
    let mut view = payloads.registrar("1");
    let to_server = view.play_to_server_typed::<ToServerMessage>(
        PayloadId("createrailwaysnavigator:ask".into()),
        |message, cx| {
            let player = cx.player().map_err(|e| format!("{e:?}"))?;
            let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
            answer(host, player, message);
            Ok(())
        },
    );
    let to_client = view.play_to_client_typed::<ToClientMessage>(
        PayloadId("createrailwaysnavigator:answer".into()),
        |message, cx| {
            let host = cx.client_host().map_err(|e| format!("{e:?}"))?;
            received(host, message);
            Ok(())
        },
    );
    let _ = TO_SERVER.set(to_server);
    let _ = TO_CLIENT.set(to_client);
}

fn tell(host: &mut dyn ServerHost, player: PlayerRef, message: &ToClientMessage) {
    if let Some(channel) = TO_CLIENT.get()
        && let Err(e) = channel.send(host, player, message)
    {
        log::warn!("the navigator's answer was not sent: {e:?}");
    }
}

fn ask(host: &mut dyn ClientHost, message: &ToServerMessage) {
    if let Some(channel) = TO_SERVER.get()
        && let Err(e) = channel.send(host, message)
    {
        log::warn!("the navigator's question was not sent: {e:?}");
    }
}

fn bounded(s: &str) -> bool {
    s.chars().count() <= MAX_TEXT
}

fn answer(host: &mut dyn ServerHost, player: PlayerRef, message: ToServerMessage) {
    match message {
        ToServerMessage::Stations => {
            tell(
                host,
                player,
                &ToClientMessage::Stations(railway::stations()),
            );
        }
        ToServerMessage::Search { from, to } => {
            if !bounded(&from) || !bounded(&to) {
                return;
            }
            let time = player
                .entity()
                .level(&*host)
                .and_then(|l| l.day_time(&*host))
                .unwrap_or(0);
            let routes = railway::with_trains(|t| connections(t, &from, &to, MAX_ROUTES));
            let routes = routes.iter().map(|r| describe(time, r)).collect();
            tell(host, player, &ToClientMessage::Routes(routes));
        }
        ToServerMessage::SetDisplay { pos, station, text } => {
            if bounded(&station) && bounded(&text) {
                set_display(host, player, pos, &station, &text);
            }
        }
    }
}

/// A connection's lines: the whole journey, then each train.
fn describe(time: i64, legs: &[crate::engine::Leg]) -> Vec<String> {
    let (Some(first), Some(last)) = (legs.first(), legs.last()) else {
        return Vec::new();
    };
    let minutes = (last.arrival - first.departure) * 60 / 1000;
    let mut lines = vec![format!(
        "{} → {}  ({}:{:02})",
        clock(time, first.departure),
        clock(time, last.arrival),
        minutes / 60,
        minutes % 60
    )];
    lines.extend(legs.iter().map(|l| {
        format!(
            "{}  {} {} → {} {}",
            l.train,
            clock(time, l.departure),
            l.from,
            clock(time, l.arrival),
            l.to
        )
    }));
    lines
}

fn set_display(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    pos: [i32; 3],
    station: &str,
    text: &str,
) {
    let Some(at) = player.entity().position(&*host) else {
        return;
    };
    let near = (0..3)
        .map(|i| (at[i] - f64::from(pos[i]) - 0.5).powi(2))
        .sum::<f64>()
        <= REACH * REACH;
    let Some(level) = player.entity().level(&*host) else {
        return;
    };
    if !near {
        return;
    }
    // `controller` answers only for a display.
    let Some(entity) = displays::controller(&*host, level, pos) else {
        return;
    };
    let data = Compound::from([
        ("Station".into(), Tag::String(station.into())),
        ("StaticText".into(), Tag::String(text.into())),
    ]);
    if let Err(e) = entity.merge_data(host, data) {
        log::warn!("the display at {pos:?} was not set: {e:?}");
    }
}

/// A wrench on a display opens its settings.
pub fn open_display(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) {
    let Some(entity) = displays::controller(&*host, level, pos) else {
        return;
    };
    let (station, text) = displays::settings(&*host, entity);
    let message = ToClientMessage::EditDisplay {
        pos,
        station,
        text,
        stations: railway::stations(),
    };
    tell(host, player, &message);
}

fn received(host: &mut dyn ClientHost, message: ToClientMessage) {
    match message {
        ToClientMessage::Stations(stations) => {
            if let Some(s) = screen().as_mut() {
                s.stations = stations;
            }
        }
        ToClientMessage::Routes(routes) => {
            if let Some(s) = screen().as_mut() {
                s.notice = routes
                    .is_empty()
                    .then_some("gui.createrailwaysnavigator.navigator.no_connections");
                s.routes = Some(routes);
            }
        }
        ToClientMessage::EditDisplay {
            pos,
            station,
            text,
            stations,
        } => {
            *screen() = Some(Screen {
                mode: Mode::Display(pos),
                fields: [station, text],
                stations,
                ..Screen::default()
            });
            host.mod_screen_open(ID);
        }
    }
}

fn open_navigator(host: &mut dyn ClientHost) {
    *screen() = Some(Screen {
        notice: Some("gui.createrailwaysnavigator.navigator.not_searched"),
        ..Screen::default()
    });
    ask(host, &ToServerMessage::Stations);
    host.mod_screen_open(ID);
}

/// The stations a field's text may mean, best first.
fn suggestions<'a>(stations: &'a [String], typed: &str) -> Vec<&'a String> {
    let typed = typed.to_lowercase();
    let mut found: Vec<&String> = stations
        .iter()
        .filter(|s| s.to_lowercase().contains(&typed) && s.to_lowercase() != typed)
        .collect();
    found.sort_by_key(|s| !s.to_lowercase().starts_with(&typed));
    found.truncate(3);
    found
}

fn submit(host: &mut dyn ClientHost) {
    let message = {
        let mut guard = screen();
        let Some(s) = guard.as_mut() else {
            return;
        };
        let [a, b] = s.fields.clone();
        match s.mode {
            Mode::Display(pos) => ToServerMessage::SetDisplay {
                pos,
                station: a,
                text: b,
            },
            Mode::Search => {
                s.routes = None;
                if a.trim().is_empty() || b.trim().is_empty() {
                    s.notice = Some("gui.createrailwaysnavigator.navigator.start_end_null");
                    return;
                }
                if a == b {
                    s.notice = Some("gui.createrailwaysnavigator.navigator.start_end_equal");
                    return;
                }
                s.notice = Some("gui.createrailwaysnavigator.navigator.searching");
                ToServerMessage::Search { from: a, to: b }
            }
        }
    };
    ask(host, &message);
    if matches!(message, ToServerMessage::SetDisplay { .. }) {
        host.close_screen();
    }
}

pub fn screen_init(host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if host.mod_screen() != Some(ID) {
        return;
    }
    let (mode, fields) = match screen().as_ref() {
        Some(s) => (s.mode, s.fields.clone()),
        None => return,
    };
    let x = (event.screen.rect[2] / 2.0 - 130.0).floor();
    let hints = match mode {
        Mode::Search => ["hint.from", "hint.to"],
        Mode::Display(_) => ["hint.station", "hint.text"],
    };
    for (i, (value, hint)) in fields.into_iter().zip(hints).enumerate() {
        let id = event.widgets.add_text_field(
            TextField::new([x, 34.0 + 34.0 * i as f32, 260.0, 18.0], MAX_TEXT)
                .value(value)
                .hint(Text::translate(format!("{ID}.sunrise.{hint}"), vec![]))
                .on_change(move |text, _host| {
                    if let Some(s) = screen().as_mut() {
                        s.fields[i] = text.to_owned();
                    }
                })
                .on_submit(|_text, host| submit(host)),
        );
        if i == 0 {
            event.widgets.set_initial_focus(id);
        }
    }
    let label = match mode {
        Mode::Search => "gui.createrailwaysnavigator.common.search",
        Mode::Display(_) => "gui.done",
    };
    event.widgets.add_button(Button::new(
        [x + 160.0, 102.0, 100.0, 18.0],
        Text::translate(label, vec![]),
        |_state, host| submit(host),
    ));
}

pub fn screen_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(ID) {
        return;
    }
    let guard = screen();
    let Some(s) = guard.as_ref() else {
        return;
    };
    let say = |key: &str| host.translate(key).unwrap_or_else(|| key.to_owned());
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let x = (width / 2.0 - 130.0).floor();
    let title = say(match s.mode {
        Mode::Search => "gui.createrailwaysnavigator.navigator.title",
        Mode::Display(_) => "gui.createrailwaysnavigator.advanced_display_settings.title",
    });
    let centred = (width - draw.text_width(&title)) / 2.0;
    draw.text(&title, [centred, 16.0], 0xFFFF_FFFF, true);
    for (i, typed) in s.fields.iter().enumerate() {
        // The fixed text is no station.
        if i == 1 && s.mode != Mode::Search {
            continue;
        }
        let names: Vec<&str> = suggestions(&s.stations, typed)
            .into_iter()
            .map(String::as_str)
            .collect();
        draw.text(
            &names.join("  ·  "),
            [x + 2.0, 55.0 + 34.0 * i as f32],
            0xFFA0_A0A0,
            false,
        );
    }
    if let Some(key) = s.notice {
        draw.text(&say(key), [x, 128.0], 0xFFE0_E0E0, true);
        return;
    }
    draw_routes(draw, s.routes.as_deref().unwrap_or(&[]), x, height);
}

fn draw_routes(draw: &mut dyn DrawContext, routes: &[Vec<String>], x: f32, height: f32) {
    let mut y = 126.0;
    for route in routes {
        let tall = 6.0 + 11.0 * route.len() as f32;
        if y + tall > height {
            break;
        }
        draw.fill([x, y, 260.0, tall - 2.0], 0xA000_0000);
        for (i, line) in route.iter().enumerate() {
            let colour = if i == 0 { 0xFFFF_FFFF } else { 0xFFC0_C0C0 };
            draw.text(line, [x + 4.0, y + 3.0 + 11.0 * i as f32], colour, false);
        }
        y += tall;
    }
}

/// One of the held stack is used up (not in creative). False when it could not be taken.
pub fn use_one(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    if player.is_creative(&*host) == Some(true) {
        return true;
    }
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(Some(stack)) = living.with_hand_item(&*host, hand, |s| s.project()) else {
        return false;
    };
    living.set_hand_item(host, hand, stack.shrink(1)) == Ok(true)
}

/// The block `to` in place of the lectern at `pos`, turned and powered as it was.
fn swap_lectern(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    to: &str,
    has_book: &str,
) -> bool {
    let m = host.block_states();
    let Some(old) = level.block_state(&*host, pos) else {
        return false;
    };
    let Some(mut new) = host
        .block_key(to)
        .and_then(|key| mod_api::BlockState::of(&m, key, &[] as &[StateConstraint]).ok())
    else {
        return false;
    };
    for property in ["facing", "powered"] {
        if let Ok(Some(value)) = old.property(&m, property) {
            new = new.with(&m, property, value).unwrap_or(new);
        }
    }
    new = new.with(&m, "has_book", has_book).unwrap_or(new);
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level.set_block(host, pos, new, flags) == Ok(true)
}

struct Navigator;

#[mod_api::sunrise_part]
impl ItemPart for Navigator {
    /// On an empty lectern the navigator is put on it.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let level = host.level(host.dimension())?;
                let sneaking =
                    host.local_player()?.entity().is_shift_key_down(&*host) == Some(true);
                if sneaking {
                    return Some(InteractionResult::Fail);
                }
                if empty_lectern(&*host, level, event.pos) {
                    return Some(InteractionResult::Success);
                }
                open_navigator(host);
                Some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let player = host.player(event.player)?;
                if player.entity().is_shift_key_down(&*host) == Some(true) {
                    return Some(InteractionResult::Fail);
                }
                let level = player.entity().level(&*host)?;
                if empty_lectern(&*host, level, event.pos) {
                    if !swap_lectern(host, level, event.pos, LECTERN, "true") {
                        return Some(InteractionResult::Fail);
                    }
                    let _ = use_one(host, player, event.hand);
                }
                Some(InteractionResult::Success)
            }
        }
    }

    fn use_item(&self, host: HostSide, _event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Client(host) = host {
            open_navigator(host);
        }
        Some(InteractionResult::Success)
    }
}

fn empty_lectern(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block_state(host, pos).is_some_and(|s| {
        s.block().id(host) == Some("minecraft:lectern")
            && s.property(&host.block_states(), "has_book") == Ok(Some("false"))
    })
}

struct Lectern;

impl Lectern {
    /// The screen, or, sneaking, the navigator back and a plain lectern.
    fn used(host: HostSide, click: &mod_api::BlockClick<'_>) -> Option<InteractionResult> {
        match host {
            HostSide::Client(host) => {
                let sneaking =
                    host.local_player()?.entity().is_shift_key_down(&*host) == Some(true);
                if !sneaking {
                    open_navigator(host);
                }
            }
            HostSide::Server(host) => {
                let player = host.player(click.player)?;
                if player.entity().is_shift_key_down(&*host) == Some(true) {
                    let level = host.level(click.dimension.key().id())?;
                    let item = host.item_key(&Identifier::parse(NAVIGATOR).ok()?)?;
                    if swap_lectern(host, level, click.pos, "minecraft:lectern", "false") {
                        let _ = player.give_stack(host, ItemStack::of(item));
                    }
                }
            }
        }
        Some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Lectern {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Lectern::used(host, event.click)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Lectern::used(host, event.click)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Leg;

    #[test]
    fn suggestions_put_names_that_start_alike_first() {
        let s = ["East North", "North", "Northgate", "South"].map(String::from);
        assert_eq!(suggestions(&s, "north"), ["Northgate", "East North"]);
        assert!(suggestions(&s, "zzz").is_empty());
    }

    #[test]
    fn a_connection_is_described_by_its_journey_and_trains() {
        let leg = Leg {
            train: "IC 1".into(),
            from: "A".into(),
            to: "B".into(),
            departure: 1000,
            arrival: 2500,
        };
        assert_eq!(
            describe(0, &[leg]),
            ["07:00 → 08:30  (1:30)", "IC 1  07:00 A → 08:30 B"]
        );
        assert!(describe(0, &[]).is_empty());
    }
}
