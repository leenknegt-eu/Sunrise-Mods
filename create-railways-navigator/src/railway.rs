//! Create's railway as this mod sees it: the `create:railway` attachment on the overworld, which
//! Create writes when a train arrives or leaves and every 100 ticks while trains only move. It is
//! only read here.

use crate::engine::{Phase, Stop, Train};
use crate::saved;
use mod_api::{AttachmentKey, Compound, Holder, Registrar, ServerHost, Tag};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::OnceLock;

/// Ticks between two looks at the railway.
pub const REFRESH_TICKS: i64 = 20;

static RAILWAY: OnceLock<AttachmentKey<Compound>> = OnceLock::new();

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
    /// When each train was first seen in the phase and entry it is in. Create saves neither.
    since: HashMap<String, (Phase, usize, i64)>,
}

thread_local! {
    static SEEN: RefCell<Seen> = RefCell::new(Seen::default());
    static PERSISTED: RefCell<Persisted> = RefCell::new(Persisted::default());
}

/// Looks up Create's key and registers persistent navigator data.
pub fn register(r: &mut dyn Registrar) {
    match r.attachment_key::<Compound>("create:railway") {
        Ok(key) => {
            let _ = RAILWAY.set(key);
        }
        Err(e) => log::error!("create:railway is not readable, no train is known: {e:?}"),
    }
    saved::register(r, "createrailwaysnavigator:data");
}

pub fn forget() {
    SEEN.with_borrow_mut(|s| *s = Seen::default());
    PERSISTED.with_borrow_mut(|p| *p = Persisted::default());
    saved::forget();
}

pub fn open_saved(host: &mut dyn ServerHost, dimension: &str) {
    saved::open(host, dimension, |data| {
        let loaded = decode_persisted(data);
        PERSISTED.with_borrow_mut(|p| *p = loaded);
    });
}

pub fn save_persisted(host: &dyn ServerHost) {
    saved::save(host, || PERSISTED.with_borrow(encode_persisted));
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
                p.station_tags.insert(k.to_string_lossy(), s.to_string_lossy());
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

/// Reads the railway, from a tick of the overworld.
pub fn refresh(host: &mut dyn ServerHost, now: i64) {
    let Some(key) = RAILWAY.get() else {
        return;
    };
    let read = key.get_existing(host, Holder::Level, |data| {
        data.map(|data| (trains(data), station_names(data)))
    });
    let Ok(read) = read else {
        return;
    };
    let (mut trains, stations) = read.unwrap_or_default();
    SEEN.with_borrow_mut(|seen| {
        let mut since = HashMap::with_capacity(trains.len());
        for t in &mut trains {
            let start = match seen.since.get(&t.name) {
                Some(&(phase, entry, start)) if phase == t.phase && entry == t.current => start,
                _ => now,
            };
            t.elapsed = now - start;
            since.insert(t.name.clone(), (t.phase, t.current, start));
        }
        *seen = Seen {
            trains,
            stations,
            since,
        };
    });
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

fn int(c: &Compound, key: &str) -> Option<i32> {
    match get(c, key) {
        Some(Tag::Int(v)) => Some(*v),
        Some(Tag::Byte(v)) => Some(i32::from(*v)),
        _ => None,
    }
}

fn ints<'a>(c: &'a Compound, key: &str) -> &'a [i32] {
    match get(c, key) {
        Some(Tag::IntArray(v)) => v,
        _ => &[],
    }
}

fn compounds<'a>(c: &'a Compound, key: &str) -> impl Iterator<Item = &'a Compound> {
    let list = match get(c, key) {
        Some(Tag::List(l)) => l.as_slice(),
        _ => &[],
    };
    list.iter().filter_map(|t| match t {
        Tag::Compound(c) => Some(c),
        _ => None,
    })
}

fn names(c: &Compound) -> Vec<String> {
    match get(c, "Dimensions").or_else(|| get(c, "dimensions")) {
        Some(Tag::List(l)) => l
            .iter()
            .map(|t| match t {
                Tag::String(s) => s.to_string_lossy(),
                _ => String::new(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// Every station's name by its level and position.
fn station_places(data: &Compound) -> HashMap<(String, [i32; 3]), String> {
    let levels = names(data);
    let mut out = HashMap::new();
    for of_level in compounds(data, "Stations") {
        let level = int(of_level, "Dim")
            .and_then(|i| levels.get(usize::try_from(i).ok()?))
            .cloned()
            .unwrap_or_default();
        for s in compounds(of_level, "Stations") {
            if let (&[x, y, z], Some(name)) = (ints(s, "pos"), text(s, "name")) {
                out.insert((level.clone(), [x, y, z]), name);
            }
        }
    }
    out
}

fn station_names(data: &Compound) -> Vec<String> {
    let names: BTreeSet<String> = station_places(data).into_values().collect();
    names.into_iter().collect()
}

fn trains(data: &Compound) -> Vec<Train> {
    let stations = station_places(data);
    compounds(data, "trains")
        .filter_map(|t| train(t, &stations))
        .collect()
}

/// `TimeUnit.ticksPer`: ticks, seconds, minutes.
fn unit(ordinal: i32) -> i64 {
    [1, 20, 1200].get(ordinal as usize).copied().unwrap_or(1)
}

/// How long an entry waits: its first group of nothing but delays, as Create's
/// `estimateStayDuration`. Nothing else can be timed.
fn dwell(entry: &Compound) -> Option<i64> {
    let Some(Tag::List(groups)) = get(entry, "Conditions") else {
        return None;
    };
    groups.iter().find_map(|group| {
        let Tag::List(conditions) = group else {
            return None;
        };
        conditions.iter().try_fold(0, |total, c| {
            let Tag::Compound(c) = c else {
                return None;
            };
            let Some(Tag::Compound(d)) = get(c, "Data") else {
                return None;
            };
            (text(c, "Id").as_deref() == Some("create:delay")).then(|| {
                total
                    + i64::from(int(d, "Value").unwrap_or(0))
                        * unit(int(d, "TimeUnit").unwrap_or(0))
            })
        })
    })
}

fn train(t: &Compound, stations: &HashMap<(String, [i32; 3]), String>) -> Option<Train> {
    let Some(Tag::Compound(schedule)) = get(t, "schedule2") else {
        return None;
    };
    let transit = ints(t, "transit");
    // `[auto, current, state, paused]`; the state is PRE_TRANSIT, IN_TRANSIT or POST_TRANSIT.
    let &[_, current, state, paused] = ints(t, "runtime") else {
        return None;
    };
    let mut stops = Vec::new();
    let mut at = 0;
    for (i, entry) in compounds(schedule, "Entries").enumerate() {
        // Only destinations are stops: a title or throttle change is passed through.
        if i == usize::try_from(current).ok()? {
            at = stops.len();
        }
        let Some(Tag::Compound(instruction)) = get(entry, "Instruction") else {
            continue;
        };
        if text(instruction, "Id").as_deref() != Some("create:destination") {
            continue;
        }
        let Some(Tag::Compound(d)) = get(instruction, "Data") else {
            continue;
        };
        stops.push(Stop {
            filter: text(d, "Text").unwrap_or_default(),
            transit: transit.get(i).filter(|t| **t >= 0).map(|t| i64::from(*t)),
            dwell: dwell(entry),
        });
    }
    if stops.is_empty() {
        return None;
    }
    let cyclic = int(schedule, "Cyclic") == Some(1);
    if at == stops.len() {
        if !cyclic {
            return None;
        }
        at = 0;
    }
    // `dims` ends with the levels of the station it stands at and the one it is bound for;
    // `motion` holds them as a flag and a position, from 4 and from 8.
    let (dims, motion, levels) = (ints(t, "dims"), ints(t, "motion"), names(t));
    let place = |from_end: usize, flag: usize| {
        if *motion.get(flag)? == 0 {
            return None;
        }
        let level = usize::try_from(*dims.get(dims.len().checked_sub(from_end)?)?).ok()?;
        let &[x, y, z] = motion.get(flag + 1..flag + 4)? else {
            return None;
        };
        stations
            .get(&(levels.get(level)?.clone(), [x, y, z]))
            .cloned()
    };
    let waiting = state == 2;
    Some(Train {
        name: text(t, "name").unwrap_or_default(),
        stops,
        current: at,
        phase: if waiting {
            Phase::Waiting
        } else {
            Phase::Moving
        },
        cyclic,
        paused: paused != 0,
        derailed: int(t, "derailed") == Some(1),
        elapsed: 0,
        station: if waiting { place(2, 4) } else { place(1, 8) },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> Tag {
        Tag::String(v.into())
    }

    fn c<const N: usize>(entries: [(&str, Tag); N]) -> Compound {
        entries.into_iter().map(|(k, v)| (k.into(), v)).collect()
    }

    fn entry(id: &str, station: &str, condition: &str) -> Tag {
        let wait = c([
            ("Id", s(condition)),
            (
                "Data",
                Tag::Compound(c([("Value", Tag::Int(5)), ("TimeUnit", Tag::Int(1))])),
            ),
        ]);
        Tag::Compound(c([
            (
                "Instruction",
                Tag::Compound(c([
                    ("Id", s(id)),
                    ("Data", Tag::Compound(c([("Text", s(station))]))),
                ])),
            ),
            (
                "Conditions",
                Tag::List(vec![Tag::List(vec![Tag::Compound(wait)])]),
            ),
        ]))
    }

    /// The railway as `create-sunrise` writes it (`saved::structure_to_nbt`, `trains_to_nbt`).
    fn railway() -> Compound {
        let station = |x, name| {
            Tag::Compound(c([
                ("pos", Tag::IntArray(vec![x, 64, 0])),
                ("name", s(name)),
            ]))
        };
        let mut motion = vec![0; 14];
        motion[8..12].copy_from_slice(&[1, 9, 64, 0]);
        let train = c([
            ("name", s("IC 1")),
            ("motion", Tag::IntArray(motion)),
            ("dimensions", Tag::List(vec![s("minecraft:overworld")])),
            ("dims", Tag::IntArray(vec![0, 0, -1, 0])),
            ("runtime", Tag::IntArray(vec![0, 2, 1, 0])),
            ("transit", Tag::IntArray(vec![300, -1, 400])),
            (
                "schedule2",
                Tag::Compound(c([
                    ("Cyclic", Tag::Byte(1)),
                    (
                        "Entries",
                        Tag::List(vec![
                            entry("create:destination", "North", "create:delay"),
                            entry("create:rename", "Title", "create:delay"),
                            entry("create:destination", "South*", "create:powered"),
                        ]),
                    ),
                ])),
            ),
        ]);
        c([
            ("Dimensions", Tag::List(vec![s("minecraft:overworld")])),
            (
                "Stations",
                Tag::List(vec![Tag::Compound(c([
                    ("Dim", Tag::Int(0)),
                    (
                        "Stations",
                        Tag::List(vec![station(1, "North"), station(9, "South 2")]),
                    ),
                ]))]),
            ),
            ("trains", Tag::List(vec![Tag::Compound(train)])),
        ])
    }

    #[test]
    fn a_saved_train_reads_with_its_stops_and_station() {
        let data = railway();
        assert_eq!(station_names(&data), ["North", "South 2"]);
        let trains = trains(&data);
        let t = &trains[0];
        assert_eq!(
            (t.name.as_str(), t.current, t.phase),
            ("IC 1", 1, Phase::Moving)
        );
        assert_eq!(t.station.as_deref(), Some("South 2"));
        assert_eq!(t.stops[0].dwell, Some(100));
        assert_eq!((t.stops[1].transit, t.stops[1].dwell), (Some(400), None));
        assert!(t.cyclic && !t.paused && !t.derailed);
    }

    #[test]
    fn a_train_without_a_schedule_is_left_out() {
        let mut data = railway();
        if let Some(Tag::List(l)) = data.get_mut(&"trains".into())
            && let Tag::Compound(t) = &mut l[0]
        {
            t.remove(&"schedule2".into());
        }
        assert!(trains(&data).is_empty());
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
