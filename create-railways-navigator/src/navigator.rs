//! The Navigator: the item and its lectern, the payloads, screens, saved routes, and route HUD.
//!
//! The server owns the railway, saved routes/tags, and live route tracking. A screen asks and
//! draws what comes back.

use crate::engine::{
    DisplayLayout, Leg, RouteAlert, clock, connections, evaluate_tracked, format_delay,
};
use crate::{anchor, displays, held, railway};
use mod_api::client::widgets::{Button, TextField};
use mod_api::{
    BlockPart, BlockUpdateFlags, ClientHost, Compound, DrawContext, Flow, Host, HostBlockStates,
    HostSide, Identifier, InteractionResult, ItemPart, ItemStack, LevelRef, PayloadId, PlayerRef,
    Registrar, RenderGuiPostEvent, ScreenInitPostEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseScrolledPreEvent, ScreenRenderPostEvent, ServerHost, StateConstraint, Tag, Text,
    ToClient, ToServer, UseItemEvent, UseItemOnEvent, UseOnEvent, UseWithoutItemEvent, Wire,
};
use std::collections::{BTreeMap, HashMap};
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
pub struct WireLeg {
    /// The train's durable key.
    key: u128,
    train: String,
    from: String,
    to: String,
    departure: i64,
    arrival: i64,
    delay: i64,
}

#[derive(Clone, Debug, Wire)]
pub struct WireRoute {
    lines: Vec<String>,
    legs: Vec<WireLeg>,
}

#[derive(Clone, Debug, Wire)]
struct WireSavedRoute {
    from: String,
    to: String,
}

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
        layout: String,
        bg_color: i32,
        double_sided: bool,
        station_tag: String,
        bg_sprite: String,
        frame_material: String,
    },
    SetAnchor {
        pos: [i32; 3],
        penalty: i32,
    },
    SaveRoute {
        from: String,
        to: String,
    },
    DeleteSavedRoute {
        index: usize,
    },
    TrackRoute {
        legs: Vec<WireLeg>,
    },
    StopTracking,
}

#[derive(Clone, Debug, Wire)]
enum ToClientMessage {
    State {
        stations: Vec<String>,
        saved_routes: Vec<WireSavedRoute>,
        station_tags: Vec<(String, String)>,
        tracking: bool,
    },
    /// The connections found, each a list of lines plus its machine legs for tracking.
    Routes(Vec<WireRoute>),
    EditDisplay {
        pos: [i32; 3],
        station: String,
        text: String,
        layout: String,
        bg_color: i32,
        double_sided: bool,
        supports_double_sided: bool,
        stations: Vec<String>,
        station_tag: String,
        bg_sprite: String,
        frame_material: String,
    },
    EditAnchor {
        pos: [i32; 3],
        penalty: i32,
    },
    Hud {
        active: bool,
        current_leg: usize,
        total_legs: usize,
        train: String,
        from: String,
        to: String,
        dep_clock: String,
        arr_clock: String,
        delay: i64,
        remaining_ticks: i64,
        boarding: bool,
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
    /// A penalty anchor's cost.
    Anchor([i32; 3]),
}

#[derive(Debug, Default)]
struct Screen {
    mode: Mode,
    /// `[from, to]` in Search, `[station, static_text]` in Display.
    fields: [String; 2],
    station_tag: String,
    bg_sprite: String,
    frame_material: String,
    layout: DisplayLayout,
    bg_color: i32,
    double_sided: bool,
    supports_double_sided: bool,
    penalty: i32,
    stations: Vec<String>,
    station_tags: BTreeMap<String, String>,
    saved_routes: Vec<(String, String)>,
    /// None before a search.
    routes: Option<Vec<WireRoute>>,
    scroll: usize,
    tracking: bool,
    tracked_idx: Option<usize>,
    /// Hitboxes collected during render for interactive clicks.
    suggestion_boxes: Vec<([f32; 4], usize, String)>,
    route_boxes: Vec<([f32; 4], usize)>,
    saved_boxes: Vec<([f32; 4], usize)>,
    saved_del_boxes: Vec<([f32; 4], usize)>,
    /// A translation key shown in place of the results.
    notice: Option<&'static str>,
}

#[derive(Clone, Debug)]
struct HudState {
    current_leg: usize,
    total_legs: usize,
    train: String,
    from: String,
    to: String,
    dep_clock: String,
    arr_clock: String,
    delay: i64,
    remaining_ticks: i64,
    boarding: bool,
}

#[derive(Clone, Debug)]
struct TrackedJourney {
    start_time: i64,
    legs: Vec<Leg>,
    current_leg: usize,
    notified_mask: u8,
}

static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
static HUD: Mutex<Option<HudState>> = Mutex::new(None);
static TRACKED: Mutex<Option<HashMap<u128, TrackedJourney>>> = Mutex::new(None);

fn screen() -> MutexGuard<'static, Option<Screen>> {
    SCREEN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn hud() -> MutexGuard<'static, Option<HudState>> {
    HUD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn tracked() -> MutexGuard<'static, Option<HashMap<u128, TrackedJourney>>> {
    TRACKED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn forget() {
    *tracked() = None;
    *hud() = None;
    *screen() = None;
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.item_key(NAVIGATOR);
    r.item_part(key, Navigator);
    let key = r.block_key(LECTERN);
    r.block_part(key, Lectern);
    #[cfg(not(test))]
    {
        use create::api::schematics::{ItemRequirement, register_item_requirement};
        // `NavigatorLecternBlock.getRequiredItems`.
        if let Err(e) = register_item_requirement(LECTERN, |_| {
            Some(ItemRequirement::Items(vec![
                ("minecraft:lectern".into(), 1),
                (NAVIGATOR.into(), 1),
            ]))
        }) {
            log::error!("the navigator lectern has no schematic price: {e}");
        }
    }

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

fn player_uuid(host: &mut dyn ServerHost, player: PlayerRef) -> Option<u128> {
    player.entity().uuid(host)
}

fn send_state(host: &mut dyn ServerHost, player: PlayerRef) {
    let Some(uuid) = player_uuid(host, player) else {
        return;
    };
    let saved_routes = railway::saved_routes(uuid)
        .into_iter()
        .map(|r| WireSavedRoute {
            from: r.from,
            to: r.to,
        })
        .collect();
    let station_tags = railway::station_tags().into_iter().collect();
    let is_tracking = tracked()
        .as_ref()
        .is_some_and(|m| m.contains_key(&uuid));
    tell(
        host,
        player,
        &ToClientMessage::State {
            stations: railway::stations(),
            saved_routes,
            station_tags,
            tracking: is_tracking,
        },
    );
}

fn answer(host: &mut dyn ServerHost, player: PlayerRef, message: ToServerMessage) {
    match message {
        ToServerMessage::Stations => send_state(host, player),
        ToServerMessage::Search { from, to } => {
            if !bounded(&from) || !bounded(&to) {
                return;
            }
            let time = player
                .entity()
                .level(&*host)
                .and_then(|l| l.day_time(&*host))
                .unwrap_or(0);
            let found = railway::with_trains(|t| connections(t, &from, &to, MAX_ROUTES));
            let tags = railway::station_tags();
            let routes = found
                .into_iter()
                .map(|r| WireRoute {
                    lines: describe_with_tags(time, &r, &tags),
                    legs: r
                        .into_iter()
                        .map(|l| WireLeg {
                            key: l.key,
                            train: l.train,
                            from: l.from,
                            to: l.to,
                            departure: l.departure,
                            arrival: l.arrival,
                            delay: l.delay,
                        })
                        .collect(),
                })
                .collect();
            tell(host, player, &ToClientMessage::Routes(routes));
        }
        ToServerMessage::SetDisplay {
            pos,
            station,
            text,
            layout,
            bg_color,
            double_sided,
            station_tag,
            bg_sprite,
            frame_material,
        } => {
            if bounded(&station)
                && bounded(&text)
                && bounded(&station_tag)
                && bounded(&bg_sprite)
                && bounded(&frame_material)
            {
                set_display(
                    host,
                    player,
                    pos,
                    &station,
                    &text,
                    &layout,
                    bg_color,
                    double_sided,
                    &station_tag,
                    &bg_sprite,
                    &frame_material,
                );
            }
        }
        ToServerMessage::SetAnchor { pos, penalty } => {
            if player.may_build(&*host) != Some(false)
                && let Some(level) = in_reach(&*host, player, pos)
            {
                anchor::set(host, level, pos, penalty);
            }
        }
        ToServerMessage::SaveRoute { from, to } => {
            let from = from.trim();
            let to = to.trim();
            if from.is_empty() || to.is_empty() || from == to || !bounded(from) || !bounded(to) {
                return;
            }
            if let Some(uuid) = player_uuid(host, player) {
                railway::add_saved_route(uuid, from.to_owned(), to.to_owned());
                send_state(host, player);
            }
        }
        ToServerMessage::DeleteSavedRoute { index } => {
            if let Some(uuid) = player_uuid(host, player) {
                railway::remove_saved_route(uuid, index);
                send_state(host, player);
            }
        }
        ToServerMessage::TrackRoute { legs } => {
            if legs.is_empty() || legs.len() > 8 {
                return;
            }
            let level = player.entity().level(&*host);
            let now = level.and_then(|l| l.game_time(&*host)).unwrap_or(0);
            let day_time = level.and_then(|l| l.day_time(&*host)).unwrap_or(0);
            let converted: Vec<Leg> = legs
                .into_iter()
                .map(|l| Leg {
                    key: l.key,
                    train: l.train,
                    from: l.from,
                    to: l.to,
                    departure: l.departure,
                    arrival: l.arrival,
                    delay: l.delay,
                })
                .collect();
            if let Some(uuid) = player_uuid(host, player) {
                let first = &converted[0];
                let hud_msg = ToClientMessage::Hud {
                    active: true,
                    current_leg: 0,
                    total_legs: converted.len(),
                    train: first.train.clone(),
                    from: first.from.clone(),
                    to: first.to.clone(),
                    dep_clock: clock(day_time, first.departure + first.delay),
                    arr_clock: clock(day_time, first.arrival + first.delay),
                    delay: first.delay,
                    remaining_ticks: (first.departure + first.delay).max(0),
                    boarding: true,
                };
                tracked().get_or_insert_with(HashMap::new).insert(
                    uuid,
                    TrackedJourney {
                        start_time: now,
                        legs: converted,
                        current_leg: 0,
                        notified_mask: 0,
                    },
                );
                tell(host, player, &hud_msg);
                send_state(host, player);
            }
        }
        ToServerMessage::StopTracking => {
            if let Some(uuid) = player_uuid(host, player) {
                if let Some(map) = tracked().as_mut() {
                    map.remove(&uuid);
                }
                tell(
                    host,
                    player,
                    &ToClientMessage::Hud {
                        active: false,
                        current_leg: 0,
                        total_legs: 0,
                        train: String::new(),
                        from: String::new(),
                        to: String::new(),
                        dep_clock: String::new(),
                        arr_clock: String::new(),
                        delay: 0,
                        remaining_ticks: 0,
                        boarding: false,
                    },
                );
                send_state(host, player);
            }
        }
    }
}

/// Evaluates tracked routes for all online players and sends HUD updates / milestone notifications.
pub fn tick_tracking(host: &mut dyn ServerHost, level: LevelRef, now: i64) {
    let has_any = tracked().as_ref().is_some_and(|m| !m.is_empty());
    if !has_any {
        return;
    }
    let day_time = level.day_time(&*host).unwrap_or(0);
    let players = host.players().server_players();
    for player in players {
        let Some(uuid) = player_uuid(host, player) else {
            continue;
        };
        let Some(journey) = tracked().as_ref().and_then(|m| m.get(&uuid).cloned()) else {
            continue;
        };
        let progress = railway::with_trains(|trains| {
            evaluate_tracked(
                now,
                day_time,
                journey.start_time,
                &journey.legs,
                journey.current_leg,
                trains,
                journey.notified_mask,
            )
        });
        let Some(p) = progress else {
            continue;
        };
        if let Some(map) = tracked().as_mut() {
            if p.completed {
                map.remove(&uuid);
            } else if let Some(entry) = map.get_mut(&uuid) {
                entry.current_leg = p.current_leg;
                entry.notified_mask = p.notified_mask;
            }
        }
        if let Some(alert) = &p.alert {
            let text = match alert {
                RouteAlert::DepartingSoon {
                    train,
                    station,
                    eta_clock,
                } => Text::translate(
                    "createrailwaysnavigator.sunrise.notify.departing",
                    vec![
                        Text::literal(train),
                        Text::literal(station),
                        Text::literal(eta_clock),
                    ],
                ),
                RouteAlert::ApproachingStop {
                    train,
                    station,
                    eta_clock,
                } => Text::translate(
                    "createrailwaysnavigator.sunrise.notify.approaching",
                    vec![
                        Text::literal(train),
                        Text::literal(station),
                        Text::literal(eta_clock),
                    ],
                ),
                RouteAlert::TransferReady {
                    station,
                    next_train,
                    next_clock,
                } => Text::translate(
                    "createrailwaysnavigator.sunrise.notify.transfer",
                    vec![
                        Text::literal(station),
                        Text::literal(next_train),
                        Text::literal(next_clock),
                    ],
                ),
                RouteAlert::JourneyComplete { station } => Text::translate(
                    "createrailwaysnavigator.sunrise.notify.arrived",
                    vec![Text::literal(station)],
                ),
            };
            let _ = player.action_bar(host, text.clone());
            let _ = player.tell(host, text);
        }
        tell(
            host,
            player,
            &ToClientMessage::Hud {
                active: !p.completed,
                current_leg: p.current_leg,
                total_legs: p.total_legs,
                train: p.train,
                from: p.from,
                to: p.to,
                dep_clock: p.departure_clock,
                arr_clock: p.arrival_clock,
                delay: p.delay,
                remaining_ticks: p.remaining_ticks,
                boarding: p.boarding,
            },
        );
    }
}

/// Formats a connection with optional delay suffixes and station tags.
#[cfg_attr(not(test), allow(dead_code))]
fn describe(time: i64, legs: &[Leg]) -> Vec<String> {
    describe_with_tags(time, legs, &BTreeMap::new())
}

fn describe_with_tags(time: i64, legs: &[Leg], tags: &BTreeMap<String, String>) -> Vec<String> {
    let (Some(first), Some(last)) = (legs.first(), legs.last()) else {
        return Vec::new();
    };
    let minutes = (last.arrival - first.departure) * 60 / 1000;
    let total_delay = last.delay.max(first.delay);
    let delay_note = format_delay(total_delay)
        .map(|d| format!(" {d}"))
        .unwrap_or_default();
    let mut lines = vec![format!(
        "{} → {}  ({}:{:02}){}",
        clock(time, first.departure),
        clock(time, last.arrival),
        minutes / 60,
        minutes % 60,
        delay_note
    )];
    let tag_for = |station: &str| {
        tags.get(station)
            .map(|t| format!(" [{t}]"))
            .unwrap_or_default()
    };
    lines.extend(legs.iter().map(|l| {
        let leg_delay = format_delay(l.delay)
            .map(|d| format!(" {d}"))
            .unwrap_or_default();
        format!(
            "{}{}  {} {}{} → {} {}{}",
            l.train,
            leg_delay,
            clock(time, l.departure),
            l.from,
            tag_for(&l.from),
            clock(time, l.arrival),
            l.to,
            tag_for(&l.to)
        )
    }));
    lines
}

/// The player's level, if the block at `pos` is near enough to set.
fn in_reach(host: &dyn ServerHost, player: PlayerRef, pos: [i32; 3]) -> Option<LevelRef> {
    let at = player.entity().position(host)?;
    let far: f64 = (0..3)
        .map(|i| (at[i] - f64::from(pos[i]) - 0.5).powi(2))
        .sum();
    (far <= REACH * REACH)
        .then(|| player.entity().level(host))
        .flatten()
}

/// A wrench on a penalty anchor opens its cost.
pub fn open_anchor(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) {
    if let Some(penalty) = anchor::setting(&*host, level, pos) {
        tell(host, player, &ToClientMessage::EditAnchor { pos, penalty });
    }
}

#[allow(clippy::too_many_arguments)]
fn set_display(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    pos: [i32; 3],
    station: &str,
    text: &str,
    layout: &str,
    bg_color: i32,
    double_sided: bool,
    station_tag: &str,
    bg_sprite: &str,
    frame_material: &str,
) {
    let Some(level) = in_reach(&*host, player, pos) else {
        return;
    };
    let Some(entity) = displays::controller(&*host, level, pos) else {
        return;
    };
    let layout_name = DisplayLayout::from_name(layout).as_str();
    let valid_bg = if bg_color < 0 {
        displays::NO_BG_COLOR
    } else {
        bg_color & 0xFF_FFFF
    };
    let valid_sprite = displays::sanitize_resource_id(bg_sprite);
    // Only a block the game has can frame a board.
    let valid_material = Some(displays::sanitize_resource_id(frame_material))
        .filter(|id| host.block_key(id).is_some())
        .unwrap_or_default();
    let mut data = Compound::from([
        ("Station".into(), Tag::String(station.into())),
        ("StaticText".into(), Tag::String(text.into())),
        ("Layout".into(), Tag::String(layout_name.into())),
        ("BgColor".into(), Tag::Int(valid_bg)),
        ("BgSprite".into(), Tag::String(valid_sprite.as_str().into())),
        ("FrameMaterial".into(), Tag::String(valid_material.as_str().into())),
    ]);
    if !station.is_empty() || !text.is_empty() {
        // What display links wrote on it is over.
        data.insert(displays::LINKED.into(), Tag::List(Vec::new()));
    }
    if let Err(e) = entity.merge_data(host, data) {
        log::warn!("the display at {pos:?} was not set: {e:?}");
    }
    displays::set_board_double_sided(host, level, pos, double_sided);
    if !station.trim().is_empty() {
        railway::set_station_tag(station.trim().to_owned(), station_tag.to_owned());
    }
}

/// A wrench on a display opens its settings.
pub fn open_display(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) {
    let Some(entity) = displays::controller(&*host, level, pos) else {
        return;
    };
    let s = displays::settings(&*host, level, pos, entity);
    let station_tag = railway::station_tags()
        .get(&s.station)
        .cloned()
        .unwrap_or_default();
    let message = ToClientMessage::EditDisplay {
        pos,
        station: s.station,
        text: s.text,
        layout: s.layout.as_str().to_owned(),
        bg_color: s.bg_color,
        double_sided: s.double_sided,
        supports_double_sided: s.supports_double_sided,
        stations: railway::stations(),
        station_tag,
        bg_sprite: s.bg_sprite,
        frame_material: s.frame_material,
    };
    tell(host, player, &message);
}

fn received(host: &mut dyn ClientHost, message: ToClientMessage) {
    match message {
        ToClientMessage::State {
            stations,
            saved_routes,
            station_tags,
            tracking,
        } => {
            if let Some(s) = screen().as_mut() {
                s.stations = stations;
                s.saved_routes = saved_routes
                    .into_iter()
                    .map(|r| (r.from, r.to))
                    .collect();
                s.station_tags = station_tags.into_iter().collect();
                s.tracking = tracking;
            }
        }
        ToClientMessage::Routes(routes) => {
            if let Some(s) = screen().as_mut() {
                s.notice = routes
                    .is_empty()
                    .then_some("gui.createrailwaysnavigator.navigator.no_connections");
                s.scroll = 0;
                s.tracked_idx = None;
                s.routes = Some(routes);
            }
        }
        ToClientMessage::EditDisplay {
            pos,
            station,
            text,
            layout,
            bg_color,
            double_sided,
            supports_double_sided,
            stations,
            station_tag,
            bg_sprite,
            frame_material,
        } => {
            *screen() = Some(Screen {
                mode: Mode::Display(pos),
                fields: [station, text],
                station_tag,
                bg_sprite,
                frame_material,
                layout: DisplayLayout::from_name(&layout),
                bg_color,
                double_sided,
                supports_double_sided,
                stations,
                ..Screen::default()
            });
            host.mod_screen_open(ID);
        }
        ToClientMessage::EditAnchor { pos, penalty } => {
            *screen() = Some(Screen {
                mode: Mode::Anchor(pos),
                penalty,
                ..Screen::default()
            });
            host.mod_screen_open(ID);
        }
        ToClientMessage::Hud {
            active,
            current_leg,
            total_legs,
            train,
            from,
            to,
            dep_clock,
            arr_clock,
            delay,
            remaining_ticks,
            boarding,
        } => {
            if !active {
                *hud() = None;
                if let Some(s) = screen().as_mut() {
                    s.tracking = false;
                    s.tracked_idx = None;
                }
            } else {
                *hud() = Some(HudState {
                    current_leg,
                    total_legs,
                    train,
                    from,
                    to,
                    dep_clock,
                    arr_clock,
                    delay,
                    remaining_ticks,
                    boarding,
                });
                if let Some(s) = screen().as_mut() {
                    s.tracking = true;
                }
            }
        }
    }
}

fn open_navigator(host: &mut dyn ClientHost) {
    *screen() = Some(Screen {
        notice: Some("gui.createrailwaysnavigator.navigator.not_searched"),
        tracking: hud().is_some(),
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
                layout: s.layout.as_str().to_owned(),
                bg_color: s.bg_color,
                double_sided: s.double_sided,
                station_tag: s.station_tag.clone(),
                bg_sprite: s.bg_sprite.clone(),
                frame_material: s.frame_material.clone(),
            },
            Mode::Anchor(pos) => ToServerMessage::SetAnchor {
                pos,
                penalty: s.penalty,
            },
            Mode::Search => {
                s.routes = None;
                s.scroll = 0;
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
    if !matches!(message, ToServerMessage::Search { .. }) {
        host.close_screen();
    }
}

fn bg_palette_name(host: &dyn ClientHost, bg_color: i32) -> String {
    let name = displays::BG_PALETTE
        .iter()
        .find(|(_, c)| *c == bg_color)
        .map_or("custom", |(n, _)| *n);
    let key = format!("{ID}.sunrise.bg.{name}");
    host.translate(&key).unwrap_or_else(|| name.to_owned())
}

/// The buttons of a penalty anchor: more and less, and done.
fn anchor_init(event: &mut ScreenInitPostEvent<'_>) {
    let x = (event.screen.rect[2] / 2.0 - 130.0).floor();
    let steps = [-10, -1, 1, 10].map(|n| n * anchor::STEP);
    for (i, by) in steps.into_iter().enumerate() {
        event.widgets.add_button(Button::new(
            [x + 66.0 * i as f32, 58.0, 62.0, 18.0],
            Text::literal(format!("{by:+}")),
            move |_state, _host| {
                if let Some(s) = screen().as_mut() {
                    s.penalty = (s.penalty + by).clamp(0, anchor::MAX_PENALTY);
                }
            },
        ));
    }
    event.widgets.add_button(Button::new(
        [x + 160.0, 84.0, 100.0, 18.0],
        Text::translate("gui.done", vec![]),
        |_state, host| submit(host),
    ));
}

pub fn screen_init(host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if host.mod_screen() != Some(ID) {
        return;
    }
    if matches!(screen().as_ref().map(|s| s.mode), Some(Mode::Anchor(_))) {
        anchor_init(event);
        return;
    }
    let snapshot = match screen().as_ref() {
        Some(s) => (
            s.mode,
            s.fields.clone(),
            (
                s.station_tag.clone(),
                s.bg_sprite.clone(),
                s.frame_material.clone(),
            ),
            s.layout,
            s.bg_color,
            s.double_sided,
            s.supports_double_sided,
            s.tracking,
        ),
        None => return,
    };
    let (
        mode,
        fields,
        (station_tag, bg_sprite, frame_material),
        layout,
        bg_color,
        double_sided,
        supports_double_sided,
        tracking,
    ) = snapshot;
    let x = (event.screen.rect[2] / 2.0 - 130.0).floor();
    let hints = match mode {
        Mode::Search => ["hint.from", "hint.to"],
        Mode::Display(_) => ["hint.station", "hint.text"],
        Mode::Anchor(_) => return,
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
    match mode {
        Mode::Anchor(_) => {}
        Mode::Search => {
            event.widgets.add_button(Button::new(
                [x, 102.0, 76.0, 18.0],
                Text::translate(format!("{ID}.sunrise.action.save"), vec![]),
                |_state, host| {
                    let fields = screen().as_ref().map(|s| s.fields.clone());
                    if let Some([from, to]) = fields {
                        ask(host, &ToServerMessage::SaveRoute { from, to });
                    }
                },
            ));
            let track_label = if tracking {
                format!("{ID}.sunrise.action.untrack")
            } else {
                format!("{ID}.sunrise.action.track_hint")
            };
            event.widgets.add_button(Button::new(
                [x + 80.0, 102.0, 76.0, 18.0],
                Text::translate(track_label, vec![]),
                |_state, host| {
                    let is_tracking = screen().as_ref().is_some_and(|s| s.tracking);
                    if is_tracking {
                        ask(host, &ToServerMessage::StopTracking);
                    }
                },
            ));
            event.widgets.add_button(Button::new(
                [x + 160.0, 102.0, 100.0, 18.0],
                Text::translate("gui.createrailwaysnavigator.common.search", vec![]),
                |_state, host| submit(host),
            ));
        }
        Mode::Display(_) => {
            event.widgets.add_text_field(
                TextField::new([x, 102.0, 260.0, 18.0], MAX_TEXT)
                    .value(station_tag)
                    .hint(Text::translate(format!("{ID}.sunrise.hint.tag"), vec![]))
                    .on_change(|text, _host| {
                        if let Some(s) = screen().as_mut() {
                            s.station_tag = text.to_owned();
                        }
                    })
                    .on_submit(|_text, host| submit(host)),
            );
            event.widgets.add_button(Button::new(
                [x, 126.0, 96.0, 18.0],
                Text::translate(layout.translation_key(), vec![]),
                |_state, host| {
                    if let Some(s) = screen().as_mut() {
                        s.layout = s.layout.next();
                    }
                    host.mod_screen_open(ID);
                },
            ));
            let bg_name = bg_palette_name(host, bg_color);
            event.widgets.add_button(Button::new(
                [x + 100.0, 126.0, 86.0, 18.0],
                Text::translate(
                    format!("{ID}.sunrise.display.bg"),
                    vec![Text::literal(bg_name)],
                ),
                |_state, host| {
                    if let Some(s) = screen().as_mut() {
                        let idx = displays::BG_PALETTE
                            .iter()
                            .position(|(_, c)| *c == s.bg_color)
                            .unwrap_or(0);
                        let next = (idx + 1) % displays::BG_PALETTE.len();
                        s.bg_color = displays::BG_PALETTE[next].1;
                    }
                    host.mod_screen_open(ID);
                },
            ));
            if supports_double_sided {
                let side_key = if double_sided {
                    format!("{ID}.sunrise.display.side.both")
                } else {
                    format!("{ID}.sunrise.display.side.front")
                };
                event.widgets.add_button(Button::new(
                    [x + 190.0, 126.0, 70.0, 18.0],
                    Text::translate(side_key, vec![]),
                    |_state, host| {
                        if let Some(s) = screen().as_mut() {
                            s.double_sided = !s.double_sided;
                        }
                        host.mod_screen_open(ID);
                    },
                ));
            }
            event.widgets.add_text_field(
                TextField::new([x, 150.0, 260.0, 18.0], MAX_TEXT)
                    .value(bg_sprite)
                    .hint(Text::translate(format!("{ID}.sunrise.hint.sprite"), vec![]))
                    .on_change(|text, _host| {
                        if let Some(s) = screen().as_mut() {
                            s.bg_sprite = text.to_owned();
                        }
                    })
                    .on_submit(|_text, host| submit(host)),
            );
            event.widgets.add_text_field(
                TextField::new([x, 174.0, 260.0, 18.0], MAX_TEXT)
                    .value(frame_material)
                    .hint(Text::translate(format!("{ID}.sunrise.hint.frame"), vec![]))
                    .on_change(|text, _host| {
                        if let Some(s) = screen().as_mut() {
                            s.frame_material = text.to_owned();
                        }
                    })
                    .on_submit(|_text, host| submit(host)),
            );
            event.widgets.add_button(Button::new(
                [x + 160.0, 198.0, 100.0, 18.0],
                Text::translate("gui.done", vec![]),
                |_state, host| submit(host),
            ));
        }
    }
}

pub fn screen_render(host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some(ID) {
        return;
    }
    let mut guard = screen();
    let Some(s) = guard.as_mut() else {
        return;
    };
    let say = |key: &str| host.translate(key).unwrap_or_else(|| key.to_owned());
    let draw = &mut *event.draw;
    let [width, height] = draw.size();
    let x = (width / 2.0 - 130.0).floor();
    let title = say(match s.mode {
        Mode::Search => "gui.createrailwaysnavigator.navigator.title",
        Mode::Display(_) => "gui.createrailwaysnavigator.advanced_display_settings.title",
        Mode::Anchor(_) => "block.createrailwaysnavigator.penalty_anchor",
    });
    let centred = (width - draw.text_width(&title)) / 2.0;
    draw.text(&title, [centred, 16.0], 0xFFFF_FFFF, true);

    if let Mode::Anchor(_) = s.mode {
        let label = say("block.createrailwaysnavigator.penalty_anchor.penalty");
        let line = format!("{label}: {}", s.penalty);
        let centred = (width - draw.text_width(&line)) / 2.0;
        draw.text(&line, [centred, 38.0], 0xFFE0_E0E0, true);
        return;
    }

    s.suggestion_boxes.clear();
    for i in 0..2 {
        if i == 1 && s.mode != Mode::Search {
            continue;
        }
        let mut sx = x + 2.0;
        let sy = 55.0 + 34.0 * i as f32;
        for name in suggestions(&s.stations, &s.fields[i]) {
            let label = match s.station_tags.get(name) {
                Some(tag) => format!("{name} [{tag}]"),
                None => name.clone(),
            };
            let w = draw.text_width(&label) + 6.0;
            if sx + w > x + 260.0 {
                break;
            }
            draw.fill([sx - 2.0, sy - 1.0, w, 10.0], 0x7020_2030);
            draw.text(&label, [sx + 1.0, sy], 0xFFCC_CCFF, false);
            s.suggestion_boxes
                .push(([sx - 2.0, sy - 1.0, w, 10.0], i, name.clone()));
            sx += w + 4.0;
        }
    }

    s.route_boxes.clear();
    s.saved_boxes.clear();
    s.saved_del_boxes.clear();

    if s.mode != Mode::Search {
        return;
    }
    if let Some(key) = s.notice {
        draw.text(&say(key), [x, 128.0], 0xFFE0_E0E0, true);
        draw_saved_routes(draw, host, s, x, height);
        return;
    }
    draw_routes(draw, host, s, x, height);
}

fn draw_saved_routes(
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    s: &mut Screen,
    x: f32,
    height: f32,
) {
    if s.saved_routes.is_empty() {
        return;
    }
    let header_key = format!("{ID}.sunrise.saved.header");
    let header = host.translate(&header_key).unwrap_or(header_key);
    draw.text(&header, [x, 146.0], 0xFFAA_AAFF, true);
    let mut y = 160.0;
    for (idx, (from, to)) in s.saved_routes.iter().enumerate() {
        if y + 14.0 > height {
            break;
        }
        let card = [x, y, 260.0, 13.0];
        let del = [x + 245.0, y + 1.0, 13.0, 11.0];
        draw.fill(card, 0x9015_1525);
        draw.text(&format!("★  {from} → {to}"), [x + 4.0, y + 2.0], 0xFFE8_E8FF, false);
        draw.fill(del, 0xA060_2020);
        draw.text("×", [x + 249.0, y + 2.0], 0xFFFF_BBBB, false);
        s.saved_boxes.push((card, idx));
        s.saved_del_boxes.push((del, idx));
        y += 15.0;
    }
}

fn draw_routes(
    draw: &mut dyn DrawContext,
    host: &dyn ClientHost,
    s: &mut Screen,
    x: f32,
    height: f32,
) {
    let Some(routes) = s.routes.as_deref() else {
        return;
    };
    let start = s.scroll.min(routes.len().saturating_sub(1));
    let mut y = 126.0;
    let mut shown = 0;
    for (offset, route) in routes[start..].iter().enumerate() {
        let idx = start + offset;
        let tall = 6.0 + 11.0 * route.lines.len() as f32;
        if y + tall > height - 14.0 {
            break;
        }
        let bg = if s.tracked_idx == Some(idx) {
            0xC018_3858
        } else {
            0xA000_0000
        };
        let rect = [x, y, 260.0, tall - 2.0];
        draw.fill(rect, bg);
        for (i, line) in route.lines.iter().enumerate() {
            let colour = if i == 0 { 0xFFFF_FFFF } else { 0xFFC0_C0C0 };
            draw.text(line, [x + 4.0, y + 3.0 + 11.0 * i as f32], colour, false);
        }
        s.route_boxes.push((rect, idx));
        y += tall;
        shown += 1;
    }
    if start > 0 || start + shown < routes.len() {
        let scroll_key = format!("{ID}.sunrise.scroll.hint");
        let hint = host.translate(&scroll_key).unwrap_or(scroll_key);
        let msg = format!("{hint} ({}-{}/{})", start + 1, start + shown, routes.len());
        draw.text(&msg, [x, height - 12.0], 0xFFA0_C0FF, false);
    }
}

/// Handles clicks on suggestion chips, saved route items, and route cards.
pub fn screen_mouse_pressed(
    host: &mut dyn ClientHost,
    event: &ScreenMouseButtonPressedPreEvent<'_>,
) -> Flow {
    if event.screen.mod_screen != Some(ID) || event.button != 0 {
        return Flow::Continue;
    }
    let [mx, my] = event.screen.mouse;
    let hit = |r: [f32; 4]| mx >= r[0] && mx <= r[0] + r[2] && my >= r[1] && my <= r[1] + r[3];

    #[derive(Clone)]
    enum Action {
        Suggestion(usize, String),
        DeleteSaved(usize),
        LoadSaved(String, String),
        Track(usize, Vec<WireLeg>),
    }

    let action = {
        let guard = screen();
        let Some(s) = guard.as_ref() else {
            return Flow::Continue;
        };
        if let Some((_, field_idx, station)) =
            s.suggestion_boxes.iter().find(|(r, _, _)| hit(*r))
        {
            Some(Action::Suggestion(*field_idx, station.clone()))
        } else if let Some((_, idx)) = s.saved_del_boxes.iter().find(|(r, _)| hit(*r)) {
            Some(Action::DeleteSaved(*idx))
        } else if let Some((_, idx)) = s.saved_boxes.iter().find(|(r, _)| hit(*r)) {
            s.saved_routes
                .get(*idx)
                .map(|(f, t)| Action::LoadSaved(f.clone(), t.clone()))
        } else if let Some((_, idx)) = s.route_boxes.iter().find(|(r, _)| hit(*r)) {
            s.routes
                .as_ref()
                .and_then(|rs| rs.get(*idx))
                .map(|r| Action::Track(*idx, r.legs.clone()))
        } else {
            None
        }
    };

    let Some(action) = action else {
        return Flow::Continue;
    };
    match action {
        Action::Suggestion(field_idx, station) => {
            if let Some(s) = screen().as_mut() {
                s.fields[field_idx] = station;
            }
            host.mod_screen_open(ID);
        }
        Action::DeleteSaved(index) => {
            ask(host, &ToServerMessage::DeleteSavedRoute { index });
        }
        Action::LoadSaved(from, to) => {
            if let Some(s) = screen().as_mut() {
                s.fields = [from.clone(), to.clone()];
                s.routes = None;
                s.scroll = 0;
                s.notice = Some("gui.createrailwaysnavigator.navigator.searching");
            }
            ask(host, &ToServerMessage::Search { from, to });
            host.mod_screen_open(ID);
        }
        Action::Track(idx, legs) => {
            if let Some(s) = screen().as_mut() {
                s.tracked_idx = Some(idx);
                s.tracking = true;
            }
            ask(host, &ToServerMessage::TrackRoute { legs });
        }
    }
    Flow::Cancel
}

/// Scrolls the connection list in the Navigator screen.
pub fn screen_scrolled(event: &ScreenMouseScrolledPreEvent<'_>) -> Flow {
    if event.screen.mod_screen != Some(ID) || event.scroll[1] == 0.0 {
        return Flow::Continue;
    }
    let mut guard = screen();
    let Some(s) = guard.as_mut() else {
        return Flow::Continue;
    };
    let len = s.routes.as_ref().map_or(0, Vec::len);
    if len <= 1 {
        return Flow::Continue;
    }
    if event.scroll[1] < 0.0 {
        s.scroll = (s.scroll + 1).min(len - 1);
    } else {
        s.scroll = s.scroll.saturating_sub(1);
    }
    Flow::Cancel
}

/// Draws the live route HUD overlay in the top-left corner when a route is tracked.
pub fn render_hud(host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
    if host.level(host.dimension()).is_none() {
        return;
    }
    let Some(h) = hud().clone() else {
        return;
    };
    let delay_str = format_delay(h.delay)
        .map(|d| format!(" {d}"))
        .unwrap_or_default();
    let secs = (h.remaining_ticks.max(0) + 10) / 20;
    let status_key = if h.boarding {
        "createrailwaysnavigator.sunrise.hud.departing"
    } else {
        "createrailwaysnavigator.sunrise.hud.arriving"
    };
    let target_clock = if h.boarding {
        &h.dep_clock
    } else {
        &h.arr_clock
    };
    let status_label = host
        .translate(status_key)
        .unwrap_or_else(|| status_key.to_owned());
    let draw = &mut *event.draw;
    draw.fill([8.0, 8.0, 210.0, 40.0], 0xA810_1824);
    draw.fill([8.0, 8.0, 3.0, 40.0], 0xFF3A_A0FF);
    draw.text(
        &format!("{}{}  ({}/{})", h.train, delay_str, h.current_leg + 1, h.total_legs),
        [15.0, 12.0],
        0xFFFF_FFFF,
        true,
    );
    draw.text(
        &format!("{} → {}", h.from, h.to),
        [15.0, 23.0],
        0xFFC8_DCFF,
        false,
    );
    draw.text(
        &format!("{status_label}: {target_clock} ({secs}s)"),
        [15.0, 34.0],
        if h.delay >= 20 { 0xFFFF_BB55 } else { 0xFF99_FFAA },
        false,
    );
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
                    let _ = held::use_one(host, player, event.hand);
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
    /// The screen, or, sneaking, the navigator back (dropping overflow if full) and a plain lectern.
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
                        let stack = ItemStack::of(item);
                        match player.give_stack(host, stack) {
                            Ok(Some(leftover)) => {
                                let _ = level.pop_resource(host, click.pos, leftover);
                            }
                            Err(_) => {
                                let _ = level.pop_resource(host, click.pos, ItemStack::of(item));
                            }
                            Ok(None) => {}
                        }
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

    #[test]
    fn suggestions_put_names_that_start_alike_first() {
        let s = ["East North", "North", "Northgate", "South"].map(String::from);
        assert_eq!(suggestions(&s, "north"), ["Northgate", "East North"]);
        assert!(suggestions(&s, "zzz").is_empty());
    }

    #[test]
    fn a_connection_is_described_by_its_journey_and_trains() {
        let leg = Leg {
            key: 1,
            train: "IC 1".into(),
            from: "A".into(),
            to: "B".into(),
            departure: 1000,
            arrival: 2500,
            delay: 0,
        };
        assert_eq!(
            describe(0, &[leg]),
            ["07:00 → 08:30  (1:30)", "IC 1  07:00 A → 08:30 B"]
        );
        assert!(describe(0, &[]).is_empty());
    }

    #[test]
    fn delayed_connection_and_station_tags_render_in_description() {
        let leg = Leg {
            key: 2,
            train: "IC 2".into(),
            from: "A".into(),
            to: "B".into(),
            departure: 1000,
            arrival: 2500,
            delay: 100,
        };
        let mut tags = BTreeMap::new();
        tags.insert("A".into(), "Hub".into());
        tags.insert("B".into(), "Dock".into());
        assert_eq!(
            describe_with_tags(0, &[leg], &tags),
            [
                "07:00 → 08:30  (1:30) +6m",
                "IC 2 +6m  07:00 A [Hub] → 08:30 B [Dock]"
            ]
        );
    }
}
