//! Create's railway as this mod sees it, read live through `create::api::trains` every
//! [`REFRESH_TICKS`], the navigator's own saved routes and station tags, and the two schedule
//! conditions ([`Dispatch`]).

use crate::dispatch::{self, DYNAMIC_DELAY, Dispatch};
use crate::engine::{Phase, Stop, Train};
use crate::saved;
use mod_api::{Compound, Registrar, ServerHost, Tag, Text};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// Ticks between two looks at the railway.
pub const REFRESH_TICKS: i64 = 20;

/// A saved origin-destination pair for a player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRoute {
    pub from: String,
    pub to: String,
}

#[derive(Default)]
struct Persisted {
    /// Player UUID (as u128) -> saved routes.
    routes: HashMap<u128, Vec<SavedRoute>>,
    /// Station filter/name -> human tag (e.g. "Central Hub", "Platform 2").
    station_tags: BTreeMap<String, String>,
}

#[derive(Default)]
struct Seen {
    trains: Vec<Train>,
    stations: Vec<String>,
    /// When each train, by its key, was first seen in the phase and entry it is in.
    since: HashMap<u128, Since>,
}

/// Where a train was first seen, and when: a new schedule (an auto-schedule picked up at a
/// station, a `go`) restarts the count even at the same phase and entry.
struct Since {
    phase: Phase,
    current: usize,
    stops: Vec<String>,
    start: i64,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::new(Seen::default());
    static PERSISTED: RefCell<Persisted> = RefCell::new(Persisted::default());
    static DISPATCH: RefCell<Dispatch> = RefCell::new(Dispatch::default());
}

/// Registers persistent navigator data.
pub fn register(r: &mut dyn Registrar) {
    saved::register(r, "createrailwaysnavigator:data");
    #[cfg(not(test))]
    register_conditions();
}

/// The wait conditions of upstream's schedules. Create asks them while it ticks its trains, so
/// they answer from [`DISPATCH`] alone.
#[cfg(not(test))]
fn register_conditions() {
    use crate::dispatch::{Asked, TRAIN_SEPARATION};
    use create::api::trains::schedule::{ConditionContext, ConditionFn, Wait, register_condition};

    fn ask(
        cx: &ConditionContext<'_>,
        data: &Compound,
        rule: fn(&mut Dispatch, &Asked<'_>, &Compound) -> bool,
    ) -> Wait {
        let asked = Asked {
            key: cx.key.as_u128(),
            entry: cx.entry,
            station: cx.station.map(|s| s.name.as_str()),
            elapsed: i64::from(cx.elapsed_ticks),
        };
        if DISPATCH.with_borrow_mut(|d| rule(d, &asked, data)) {
            Wait::Complete
        } else {
            Wait::Pending
        }
    }
    let conditions: [(&str, ConditionFn); 2] = [
        (DYNAMIC_DELAY, |cx, data| {
            ask(cx, data, Dispatch::dynamic_delay)
        }),
        (TRAIN_SEPARATION, |cx, data| {
            ask(cx, data, Dispatch::separation)
        }),
    ];
    for (id, condition) in conditions {
        if let Err(e) = register_condition(id, condition) {
            log::error!("the schedule condition {id} was refused: {e}");
        }
    }
}

/// Every tick of the overworld, with which Create ticks its trains.
pub fn tick(now: i64) {
    DISPATCH.with_borrow_mut(|d| d.tick(now));
}

pub fn forget() {
    SEEN.with_borrow_mut(|s| *s = Seen::default());
    PERSISTED.with_borrow_mut(|p| *p = Persisted::default());
    DISPATCH.with_borrow_mut(|d| *d = Dispatch::default());
    saved::forget();
}

pub fn open_saved(host: &mut dyn ServerHost, dimension: &str) {
    saved::open(host, dimension, |data| {
        let loaded = decode_persisted(data);
        PERSISTED.with_borrow_mut(|p| *p = loaded);
        DISPATCH.with_borrow_mut(|d| *d = Dispatch::decode(data));
    });
}

pub fn save_persisted(host: &dyn ServerHost) {
    saved::save(host, || {
        let mut data = PERSISTED.with_borrow(encode_persisted);
        data.extend(DISPATCH.with_borrow(Dispatch::encode));
        data
    });
}

pub fn saved_routes(player: u128) -> Vec<SavedRoute> {
    PERSISTED.with_borrow(|p| p.routes.get(&player).cloned().unwrap_or_default())
}

pub fn add_saved_route(player: u128, from: String, to: String) -> Vec<SavedRoute> {
    PERSISTED.with_borrow_mut(|p| {
        let list = p.routes.entry(player).or_default();
        let entry = SavedRoute { from, to };
        if !list.contains(&entry) {
            if list.len() >= 12 {
                list.remove(0);
            }
            list.push(entry);
        }
        list.clone()
    })
}

pub fn remove_saved_route(player: u128, index: usize) -> Vec<SavedRoute> {
    PERSISTED.with_borrow_mut(|p| {
        let list = p.routes.entry(player).or_default();
        if index < list.len() {
            list.remove(index);
        }
        list.clone()
    })
}

pub fn station_tags() -> BTreeMap<String, String> {
    PERSISTED.with_borrow(|p| p.station_tags.clone())
}

pub fn set_station_tag(station: String, tag: String) -> BTreeMap<String, String> {
    PERSISTED.with_borrow_mut(|p| {
        let trimmed = tag.trim().to_owned();
        if trimmed.is_empty() {
            p.station_tags.remove(&station);
        } else {
            p.station_tags.insert(station, trimmed);
        }
        p.station_tags.clone()
    })
}

fn encode_persisted(p: &Persisted) -> Compound {
    let mut out = Compound::new();
    let mut routes_map = Compound::new();
    for (uuid, list) in &p.routes {
        let items: Vec<Tag> = list
            .iter()
            .map(|r| {
                Tag::Compound(Compound::from([
                    ("from".into(), Tag::String(r.from.as_str().into())),
                    ("to".into(), Tag::String(r.to.as_str().into())),
                ]))
            })
            .collect();
        routes_map.insert(uuid.to_string().as_str().into(), Tag::List(items));
    }
    out.insert("Routes".into(), Tag::Compound(routes_map));
    let mut tags_map = Compound::new();
    for (station, label) in &p.station_tags {
        tags_map.insert(station.as_str().into(), Tag::String(label.as_str().into()));
    }
    out.insert("StationTags".into(), Tag::Compound(tags_map));
    out
}

fn decode_persisted(data: &Compound) -> Persisted {
    let mut p = Persisted::default();
    if let Some(Tag::Compound(routes_map)) = get(data, "Routes") {
        for (k, v) in routes_map {
            let Ok(uuid) = k.to_string_lossy().parse::<u128>() else {
                continue;
            };
            let Tag::List(items) = v else {
                continue;
            };
            let list = items
                .iter()
                .filter_map(|item| {
                    let Tag::Compound(c) = item else {
                        return None;
                    };
                    Some(SavedRoute {
                        from: text(c, "from")?,
                        to: text(c, "to")?,
                    })
                })
                .collect();
            p.routes.insert(uuid, list);
        }
    }
    if let Some(Tag::Compound(tags_map)) = get(data, "StationTags") {
        for (k, v) in tags_map {
            if let Tag::String(s) = v {
                p.station_tags
                    .insert(k.to_string_lossy(), s.to_string_lossy());
            }
        }
    }
    p
}

pub fn with_trains<R>(f: impl FnOnce(&[Train]) -> R) -> R {
    SEEN.with_borrow(|s| f(&s.trains))
}

pub fn stations() -> Vec<String> {
    SEEN.with_borrow(|s| s.stations.clone())
}

/// Reads the live railway, from a tick of the overworld.
pub fn refresh(host: &dyn ServerHost, now: i64) {
    // Unreadable for now: what was seen last stands, as an empty railway would drop it.
    let Some((mut read, stations)) = read() else {
        return;
    };
    // `Train.name` is never empty in Create: an unnamed train is `train.unnamed`, as
    // `Component.getString()` gives it on this side.
    if read.iter().any(|r| r.name.is_empty()) {
        let unnamed = host.text_string(&Text::translate("create.train.unnamed", Vec::new()));
        for r in read.iter_mut().filter(|r| r.name.is_empty()) {
            r.name.clone_from(&unnamed);
        }
    }
    observe(read, stations, now);
}

/// Keeps what was read, timing how long each train has been in its phase and entry. A train
/// waiting at a stop takes Create's own count of its delays (`waited`), which a reload keeps; on
/// its way, the time is counted here from when it was first seen moving, as Create counts
/// `ticksInTransit` (not saved either).
fn observe(read: Vec<Read>, stations: Vec<String>, now: i64) {
    let mut trains = Vec::with_capacity(read.len());
    let mut delays = Vec::new();
    SEEN.with_borrow_mut(|seen| {
        let mut since = HashMap::with_capacity(read.len());
        for mut r in read {
            let key = r.key;
            let waited = waited(&r);
            let delay = r
                .entries
                .get_mut(r.current)
                .and_then(|e| e.dynamic.take())
                .filter(|_| r.waiting);
            let Some(mut t) = train(r) else {
                continue;
            };
            let stops: Vec<String> = t.stops.iter().map(|s| s.filter.clone()).collect();
            let start = match seen.since.get(&key) {
                Some(s) if s.phase == t.phase && s.current == t.current && s.stops == stops => {
                    s.start
                }
                _ => now,
            };
            t.elapsed = waited.unwrap_or(now - start);
            since.insert(
                key,
                Since {
                    phase: t.phase,
                    current: t.current,
                    stops,
                    start,
                },
            );
            delays.push(delay);
            trains.push(t);
        }
        seen.since = since;
    });
    DISPATCH.with_borrow_mut(|dispatch| {
        let seen: Vec<dispatch::Seen<'_>> = trains
            .iter()
            .map(|t| dispatch::Seen {
                key: t.key,
                name: &t.name,
                stops: &t.stops,
                current: t.current,
                waiting: t.phase == Phase::Waiting,
                elapsed: t.elapsed,
                at: t.station.as_deref(),
                regular: t.cyclic && !t.paused && !t.derailed,
            })
            .collect();
        dispatch.observe(&seen, &stations, now);
        // A late train stays shorter at a dynamic delay, which its departure then shows.
        for (t, delay) in trains.iter_mut().zip(delays) {
            if let Some(delay) = delay
                && let Some(wait) = dispatch.wait_now(t.key, t.current, &delay)
            {
                t.stops[t.current].dwell = Some(wait);
            }
        }
    });
    SEEN.with_borrow_mut(|seen| {
        seen.trains = trains;
        seen.stations = stations;
    });
}

/// A train as `create::api::trains` reads it, with only what the navigator uses.
#[derive(Clone, Debug, Default, PartialEq)]
struct Read {
    key: u128,
    name: String,
    derailed: bool,
    cyclic: bool,
    paused: bool,
    /// Standing at its current entry's station (`POST_TRANSIT`).
    waiting: bool,
    /// While waiting, the ticks of the current entry's `dwell` already waited.
    waited: Option<i32>,
    current: usize,
    entries: Vec<ReadEntry>,
    /// The station it stands at.
    at: Option<String>,
    /// The station it drives to.
    to: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct ReadEntry {
    /// The station filter of a destination entry; `None` for any other instruction.
    filter: Option<String>,
    transit: Option<i32>,
    dwell: Option<i32>,
    /// The dynamic delay a waiting train stays for, when it is all there is to wait for.
    dynamic: Option<Compound>,
}

/// The columns of an entry's conditions, each with its id and data.
type Columns = [Vec<(String, Compound)>];

/// An entry Create can't tell the wait of may have this mod's conditions: the wait they plan, and
/// the dynamic delay if there is no other condition.
#[cfg_attr(test, allow(dead_code))]
fn plan(entry: &mut ReadEntry, columns: &Columns) {
    entry.dwell = dispatch::planned_wait(columns).and_then(|wait| i32::try_from(wait).ok());
    if let [column] = columns
        && let [(id, data)] = &column[..]
        && id == DYNAMIC_DELAY
    {
        entry.dynamic = Some(data.clone());
    }
}

/// The scheduled trains and the station names, sorted, from Create's live railway. None while it
/// can't be read.
#[cfg(not(test))]
fn read() -> Option<(Vec<Read>, Vec<String>)> {
    use create::api::trains::{self as api, Instruction, Phase as ApiPhase};
    use std::collections::BTreeSet;
    let trains: Vec<Read> = api::trains()?
        .into_iter()
        .filter_map(|t| {
            let s = t.schedule?;
            let mut read = Read {
                key: t.key.as_u128(),
                name: t.name,
                derailed: t.derailed,
                cyclic: s.cyclic,
                paused: s.paused,
                waiting: s.phase == ApiPhase::AfterTransit,
                waited: s.waited,
                current: s.current,
                entries: s
                    .entries
                    .into_iter()
                    .map(|e| ReadEntry {
                        filter: match e.instruction {
                            Instruction::Destination(f) => Some(f),
                            _ => None,
                        },
                        transit: e.transit,
                        dwell: e.dwell,
                        dynamic: None,
                    })
                    .collect(),
                at: t.station.map(|s| s.name),
                to: t.destination.map(|s| s.name),
            };
            // Create tells the wait of its own delays only.
            let unknown = |e: &ReadEntry| e.filter.is_some() && e.dwell.is_none();
            if read.entries.iter().any(unknown)
                && let Some(entries) = api::schedule::entries(t.id)
            {
                for (entry, view) in read.entries.iter_mut().zip(entries) {
                    if unknown(entry) {
                        let columns: Vec<Vec<(String, Compound)>> = view
                            .conditions
                            .into_iter()
                            .map(|c| c.into_iter().map(|p| (p.id, p.data)).collect())
                            .collect();
                        plan(entry, &columns);
                    }
                }
            }
            Some(read)
        })
        .collect();
    let names: BTreeSet<String> = api::stations()?.into_iter().map(|s| s.name).collect();
    Some((trains, names.into_iter().collect()))
}

/// Unit tests have no Create to read.
#[cfg(test)]
fn read() -> Option<(Vec<Read>, Vec<String>)> {
    None
}

/// How long a train waiting at a stop has waited there, by Create's count: only at a destination
/// entry, as another entry (a package entry) is passed through to the next stop.
fn waited(r: &Read) -> Option<i64> {
    let at_stop = r.entries.get(r.current).is_some_and(|e| e.filter.is_some());
    (r.waiting && at_stop)
        .then_some(r.waited)
        .flatten()
        .map(i64::from)
}

/// A train's stops: its schedule's destination entries. A title or throttle change, or a
/// package entry (whose station is chosen by address), is passed through. `None` when it has no
/// stop, or when it finished a schedule that doesn't repeat.
fn train(r: Read) -> Option<Train> {
    let mut stops = Vec::new();
    let mut at = None;
    for (i, e) in r.entries.into_iter().enumerate() {
        if i == r.current {
            at = Some(stops.len());
        }
        let Some(filter) = e.filter else {
            continue;
        };
        stops.push(Stop {
            entry: i,
            filter,
            transit: e.transit.map(i64::from),
            dwell: e.dwell.map(i64::from),
        });
    }
    if stops.is_empty() {
        return None;
    }
    // Past the last stop: the entries after it, or the one tick `current` equals the entry count.
    let mut at = at.unwrap_or(stops.len());
    if at == stops.len() {
        if !r.cyclic {
            return None;
        }
        at = 0;
    }
    Some(Train {
        key: r.key,
        name: r.name,
        stops,
        current: at,
        phase: if r.waiting {
            Phase::Waiting
        } else {
            Phase::Moving
        },
        cyclic: r.cyclic,
        paused: r.paused,
        derailed: r.derailed,
        elapsed: 0,
        station: if r.waiting { r.at } else { r.to },
    })
}

fn get<'a>(c: &'a Compound, key: &str) -> Option<&'a Tag> {
    c.get(&key.into())
}

pub fn text(c: &Compound, key: &str) -> Option<String> {
    match get(c, key) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(filter: &str, transit: Option<i32>, dwell: Option<i32>) -> ReadEntry {
        ReadEntry {
            filter: Some(filter.into()),
            transit,
            dwell,
            dynamic: None,
        }
    }

    fn other() -> ReadEntry {
        ReadEntry::default()
    }

    /// IC 1 drives to `South*` (entry 2), past a rename (entry 1).
    fn ic1() -> Read {
        Read {
            key: 7,
            name: "IC 1".into(),
            cyclic: true,
            current: 2,
            entries: vec![
                stop("North", Some(300), Some(100)),
                other(),
                stop("South*", Some(400), None),
            ],
            at: Some("North".into()),
            to: Some("South 2".into()),
            ..Read::default()
        }
    }

    #[test]
    fn a_train_reads_with_its_stops_and_station() {
        let t = train(ic1()).unwrap();
        assert_eq!(
            (t.name.as_str(), t.current, t.phase),
            ("IC 1", 1, Phase::Moving)
        );
        assert_eq!(t.station.as_deref(), Some("South 2"));
        assert_eq!(
            t.stops,
            [
                Stop {
                    entry: 0,
                    filter: "North".into(),
                    transit: Some(300),
                    dwell: Some(100)
                },
                Stop {
                    entry: 2,
                    filter: "South*".into(),
                    transit: Some(400),
                    dwell: None
                },
            ]
        );
        assert!(t.cyclic && !t.paused && !t.derailed);
    }

    #[test]
    fn a_waiting_train_names_the_station_it_stands_at() {
        let t = train(Read {
            waiting: true,
            current: 0,
            ..ic1()
        })
        .unwrap();
        assert_eq!((t.current, t.phase), (0, Phase::Waiting));
        assert_eq!(t.station.as_deref(), Some("North"));
    }

    #[test]
    fn a_rename_or_package_entry_is_passed_to_the_next_stop() {
        let t = train(Read {
            current: 1,
            ..ic1()
        })
        .unwrap();
        assert_eq!(t.current, 1);
        // Entries after the last stop wrap to the first on a cyclic schedule.
        let mut r = ic1();
        r.entries.push(other());
        r.current = 3;
        assert_eq!(train(r).unwrap().current, 0);
    }

    #[test]
    fn past_the_end_wraps_a_cyclic_schedule_and_ends_another() {
        // `current` equals the entry count for one tick before Create wraps or stops.
        let r = Read {
            current: 3,
            ..ic1()
        };
        assert_eq!(train(r.clone()).unwrap().current, 0);
        assert_eq!(train(Read { cyclic: false, ..r }), None);
    }

    #[test]
    fn a_schedule_without_a_destination_is_left_out() {
        let r = Read {
            entries: vec![other(), other()],
            current: 0,
            ..ic1()
        };
        assert_eq!(train(r), None);
        assert_eq!(
            train(Read {
                entries: Vec::new(),
                ..ic1()
            }),
            None
        );
    }

    #[test]
    fn time_in_a_phase_is_kept_per_train_key_and_restarts_on_a_change() {
        forget();
        let twin = Read { key: 8, ..ic1() };
        observe(vec![ic1(), twin.clone()], vec!["North".into()], 100);
        let moved = Read {
            waiting: true,
            ..twin
        };
        observe(vec![ic1(), moved], vec!["North".into()], 160);
        with_trains(|t| {
            // Two trains with one name keep their own times.
            assert_eq!((t[0].elapsed, t[1].elapsed), (60, 0));
            assert_eq!(t[1].phase, Phase::Waiting);
        });
        assert_eq!(stations(), ["North"]);
        // A train no longer read is forgotten.
        observe(Vec::new(), Vec::new(), 180);
        with_trains(|t| assert!(t.is_empty()));
        observe(vec![ic1()], Vec::new(), 200);
        with_trains(|t| assert_eq!(t[0].elapsed, 0));
        // A new schedule at the same phase and entry (seen in game: `go`, then an auto-schedule
        // picked up on the way) is a new leg.
        let swapped = Read {
            entries: vec![
                stop("Beta", None, Some(600)),
                other(),
                stop("Delta", None, None),
            ],
            ..ic1()
        };
        observe(vec![swapped.clone()], Vec::new(), 260);
        with_trains(|t| assert_eq!((t[0].current, t[0].elapsed), (1, 0)));
        observe(vec![swapped], Vec::new(), 300);
        with_trains(|t| assert_eq!(t[0].elapsed, 40));
        forget();
    }

    #[test]
    fn a_waiting_train_takes_creates_count_of_its_delay_which_a_reload_keeps() {
        forget();
        // Create's count after a reload: 220 of the 600 ticks already waited at Beta.
        let at_beta = Read {
            waiting: true,
            waited: Some(220),
            current: 0,
            entries: vec![
                stop("Beta", Some(69), Some(600)),
                stop("Delta", None, Some(40)),
            ],
            ..ic1()
        };
        observe(vec![at_beta.clone()], Vec::new(), 1000);
        with_trains(|t| {
            assert_eq!(t[0].elapsed, 220);
            // It leaves in 380 ticks, not 600.
            assert_eq!(t[0].calls()[0].departure, 380);
        });
        observe(
            vec![Read {
                waited: Some(240),
                ..at_beta.clone()
            }],
            Vec::new(),
            1020,
        );
        with_trains(|t| assert_eq!(t[0].elapsed, 240));
        // Waiting at a package entry, its count is that entry's, not the next stop's: counted here.
        let at_package = Read {
            entries: vec![other(), stop("Delta", None, Some(40))],
            ..at_beta
        };
        observe(vec![at_package.clone()], Vec::new(), 1040);
        observe(vec![at_package], Vec::new(), 1060);
        with_trains(|t| assert_eq!(t[0].elapsed, 20));
        forget();
    }

    #[test]
    fn a_late_train_at_a_dynamic_delay_shows_its_shorter_stop() {
        forget();
        let delay = Compound::from([
            ("Value".into(), Tag::Int(200)),
            ("Min".into(), Tag::Int(40)),
        ]);
        let mut entry = stop("North", Some(300), None);
        plan(&mut entry, &[vec![(DYNAMIC_DELAY.to_owned(), delay)]]);
        assert_eq!(entry.dwell, Some(200));
        let see = |now, current, waiting| {
            let r = Read {
                waiting,
                current,
                entries: vec![entry.clone(), stop("South", Some(400), Some(100))],
                at: waiting.then(|| ["North", "South"][current].into()),
                ..ic1()
            };
            observe(vec![r], vec!["North".into(), "South".into()], now);
        };
        see(0, 0, true);
        // Not known yet what is late: the whole wait.
        with_trains(|t| assert_eq!(t[0].calls()[0].departure, 200));
        see(200, 1, false);
        see(600, 1, true);
        see(700, 0, false);
        // On time.
        see(1000, 0, true);
        with_trains(|t| assert_eq!(t[0].calls()[0].departure, 200));
        see(1200, 1, false);
        see(1600, 1, true);
        see(1700, 0, false);
        // 120 ticks late.
        see(2120, 0, true);
        with_trains(|t| assert_eq!(t[0].calls()[0].departure, 80));
        forget();
    }

    #[test]
    fn persisted_saved_routes_and_station_tags_round_trip() {
        let mut p = Persisted::default();
        p.routes.insert(
            42,
            vec![SavedRoute {
                from: "North".into(),
                to: "South".into(),
            }],
        );
        p.station_tags.insert("North".into(), "Main Hub".into());
        let encoded = encode_persisted(&p);
        let decoded = decode_persisted(&encoded);
        assert_eq!(decoded.routes.get(&42), p.routes.get(&42));
        assert_eq!(decoded.station_tags, p.station_tags);
    }
}
