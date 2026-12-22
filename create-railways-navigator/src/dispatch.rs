//! What the two schedule conditions decide from, with no game types but the saved data.
//!
//! - *Dynamic delay* shortens a train's stop by what it is late, down to a minimum. How late it is
//!   comes from its [`Timetable`]: once every leg of a repeating schedule was measured, the train is
//!   expected at each stop at a set time, one cycle after the last.
//! - *Train separation* holds a train until some time after the last departure from its stations
//!   ([`Departures`]). Of several trains held there, the one that came first goes first.
//!
//! Trains are named by their durable key, so all of it is kept over a reload. Times are game time.

use crate::engine::{Stop, matches};
use mod_api::{Compound, Tag};
use std::collections::{BTreeMap, HashMap};

pub const DYNAMIC_DELAY: &str = "createrailwaysnavigator:dynamic_delay";
pub const TRAIN_SEPARATION: &str = "createrailwaysnavigator:train_separation";
/// Create's own timed wait, which these are counted together with.
const DELAY: &str = "create:delay";

/// `total_duration_deviation_buffer_size`: how many trips off the usual time make a new one.
const TRIPS: usize = 3;
/// `total_duration_deviation_threshold`: how far a trip may be off its usual time, and a cycle off
/// the timetable's.
const TRIP_CHANGE: i64 = 50;
/// A departure seen this long after a held train was let go is that same departure.
const SAME_DEPARTURE: i64 = 40;

fn number(data: &Compound, key: &str) -> i64 {
    match data.get(&key.into()) {
        Some(Tag::Byte(v)) => i64::from(*v),
        Some(Tag::Short(v)) => i64::from(*v),
        Some(Tag::Int(v)) => i64::from(*v),
        Some(Tag::Long(v)) => *v,
        _ => 0,
    }
}

fn string(data: &Compound, key: &str) -> Option<String> {
    match data.get(&key.into()) {
        Some(Tag::String(v)) => Some(v.to_string_lossy()),
        _ => None,
    }
}

/// `TimedWaitCondition.TimeUnit`: ticks, seconds or minutes.
fn unit(data: &Compound) -> i64 {
    match number(data, "TimeUnit") {
        1 => 20,
        2 => 1200,
        _ => 1,
    }
}

/// The full wait of a timed condition.
fn total_wait(data: &Compound) -> i64 {
    number(data, "Value").max(0) * unit(data)
}

/// A dynamic delay's shortest wait.
fn least_wait(data: &Compound) -> i64 {
    number(data, "Min").max(0) * unit(data)
}

/// `TrainSeparationCondition.getSeparationTime`: `Ticks`, or a value and its unit as older
/// schedules hold it.
fn separation_time(data: &Compound) -> i64 {
    if data.get(&"Ticks".into()).is_some() {
        number(data, "Ticks")
    } else {
        number(data, "Value").saturating_mul(unit(data))
    }
}

/// How long a train stays at an entry with these condition columns (id and data): the waits of the
/// first column that holds nothing but waits. None when none does. A separation adds no time of
/// its own.
pub fn planned_wait(columns: &[Vec<(String, Compound)>]) -> Option<i64> {
    columns.iter().filter(|c| !c.is_empty()).find_map(|column| {
        column
            .iter()
            .map(|(id, data)| match id.as_str() {
                DELAY | DYNAMIC_DELAY => Some(total_wait(data)),
                TRAIN_SEPARATION => Some(0),
                _ => None,
            })
            .sum()
    })
}

/// The time a leg or a stop usually takes: the first one measured, until [`TRIPS`] in a row were
/// more than [`TRIP_CHANGE`] off it (`MedianDurationTracker`). One slow trip changes nothing.
#[derive(Clone, Debug, Default, PartialEq)]
struct Usual {
    ticks: Option<i64>,
    off: Vec<i64>,
}

impl Usual {
    fn add(&mut self, ticks: i64) {
        let ticks = ticks.max(0);
        let Some(usual) = self.ticks else {
            self.ticks = Some(ticks);
            return;
        };
        if (ticks - usual).abs() <= TRIP_CHANGE {
            self.off.clear();
            return;
        }
        self.off.push(ticks);
        if self.off.len() >= TRIPS {
            self.off.sort_unstable();
            self.ticks = Some(self.off[TRIPS / 2]);
            self.off.clear();
        }
    }

    fn encode(&self) -> Tag {
        Tag::LongArray(self.ticks.iter().chain(&self.off).copied().collect())
    }

    fn decode(data: &Tag) -> Self {
        let Tag::LongArray(times) = data else {
            return Self::default();
        };
        let mut times = times.iter().map(|t| (*t).max(0));
        Self {
            ticks: times.next(),
            off: times.take(TRIPS - 1).collect(),
        }
    }
}

/// When a train came to a stop, and when it went on.
#[derive(Clone, Debug, PartialEq)]
struct Visit {
    stop: usize,
    arrived: i64,
    left: Option<i64>,
}

/// The times a train is expected at the stop it reached last.
#[derive(Clone, Debug, PartialEq)]
struct Expected {
    cycle: i64,
    stop: usize,
    arrival: i64,
    departure: i64,
}

/// What a repeating schedule's legs and stops usually take, and when its train is due.
#[derive(Clone, Debug, Default, PartialEq)]
struct Timetable {
    filters: Vec<String>,
    legs: Vec<Usual>,
    waits: Vec<Usual>,
    visit: Option<Visit>,
    expected: Option<Expected>,
}

impl Timetable {
    fn new(stops: &[Stop]) -> Self {
        Self {
            filters: stops.iter().map(|s| s.filter.clone()).collect(),
            legs: vec![Usual::default(); stops.len()],
            waits: vec![Usual::default(); stops.len()],
            ..Self::default()
        }
    }

    fn is_for(&self, stops: &[Stop]) -> bool {
        self.filters.iter().eq(stops.iter().map(|s| &s.filter))
    }

    fn leg(&self, stops: &[Stop], i: usize) -> Option<i64> {
        self.legs[i].ticks.or(stops[i].transit)
    }

    /// A stop that waits for something else than time takes what it usually took.
    fn wait(&self, stops: &[Stop], i: usize) -> Option<i64> {
        stops[i].dwell.or_else(|| self.waits[i].ticks)
    }

    /// The train stands at stop `at` since `arrived`.
    fn waiting(&mut self, stops: &[Stop], at: usize, arrived: i64) {
        let last = self.visit.take();
        if let Some(v) = &last
            && v.stop == at
            && v.left.is_none()
        {
            self.visit = last;
            return;
        }
        self.visit = Some(Visit {
            stop: at,
            arrived,
            left: None,
        });
        // Seen for the first time: when it came is not known.
        let Some(last) = last else {
            return;
        };
        if let Some(left) = last.left
            && (last.stop + 1) % stops.len() == at
        {
            self.legs[at].add(arrived - left);
        }
        let times: Option<Vec<(i64, i64)>> = (0..stops.len())
            .map(|i| Some((self.leg(stops, i)?, self.wait(stops, i)?)))
            .collect();
        let Some(times) = times else {
            self.expected = None;
            return;
        };
        let cycle: i64 = times.iter().map(|(leg, wait)| leg + wait).sum();
        let due = self
            .expected
            .take()
            .filter(|e| (e.cycle - cycle).abs() <= TRIP_CHANGE && e.stop < stops.len())
            .map(|mut e| {
                loop {
                    e.stop = (e.stop + 1) % stops.len();
                    e.arrival = e.departure + times[e.stop].0;
                    e.departure = e.arrival + times[e.stop].1;
                    if e.stop == at {
                        break e;
                    }
                }
            })
            // More than a whole cycle off is another timetable.
            .filter(|e| (arrived - e.arrival).abs() <= cycle);
        self.expected = Some(due.unwrap_or(Expected {
            cycle,
            stop: at,
            arrival: arrived,
            departure: arrived + times[at].1,
        }));
    }

    fn moving(&mut self, now: i64) {
        if let Some(v) = &mut self.visit
            && v.left.is_none()
        {
            v.left = Some(now);
            self.waits[v.stop].add(now - v.arrived);
        }
    }

    /// How late the train came to the stop it stands at, and when it is due to leave.
    fn due(&self, stop: usize) -> Option<(i64, i64)> {
        let visit = self.visit.as_ref()?;
        let expected = self.expected.as_ref()?;
        (visit.left.is_none() && visit.stop == stop && expected.stop == stop)
            .then(|| (visit.arrived - expected.arrival, expected.departure))
    }
}

/// How long a dynamic delay waits for a train `late` ticks behind: `total` less that, but at
/// least `least`. A train that is early waits longer.
fn shortened(total: i64, least: i64, late: i64) -> i64 {
    (total - late).max(least)
}

/// The last departure from a station, of any train and by train name (`DepartureLog`).
#[derive(Clone, Debug, Default, PartialEq)]
struct Departures {
    last: i64,
    names: BTreeMap<String, i64>,
}

/// A train the separation condition was asked for.
#[derive(Clone, Debug)]
struct Held {
    station: String,
    name: String,
    arrived: i64,
    /// When the time since the last departure is over.
    ready: i64,
    asked: i64,
}

/// A train as the railway was last read.
#[derive(Clone, Debug, Default)]
struct Known {
    name: String,
    /// The stop of each schedule entry that is one, and its station filter.
    entries: HashMap<usize, (usize, String)>,
}

/// A train as it is seen now.
pub struct Seen<'a> {
    pub key: u128,
    pub name: &'a str,
    pub stops: &'a [Stop],
    pub current: usize,
    pub waiting: bool,
    /// How long it has waited, by Create's count or this mod's.
    pub elapsed: i64,
    /// The station it stands at.
    pub at: Option<&'a str>,
    /// Whether its schedule repeats and is running.
    pub regular: bool,
}

/// A condition being asked.
pub struct Asked<'a> {
    pub key: u128,
    pub entry: usize,
    pub station: Option<&'a str>,
    /// Ticks this condition has waited.
    pub elapsed: i64,
}

#[derive(Default)]
pub struct Dispatch {
    /// The game time of the last tick.
    now: i64,
    timetables: HashMap<u128, Timetable>,
    departures: BTreeMap<String, Departures>,
    known: HashMap<u128, Known>,
    /// Where each train stood when last seen, and since when.
    standing: HashMap<u128, (String, usize)>,
    /// When a condition was first asked at an entry: the train came no later.
    asked: HashMap<u128, (usize, i64)>,
    held: HashMap<u128, Held>,
    /// When a held train was let go.
    released: HashMap<u128, i64>,
}

impl Dispatch {
    pub fn tick(&mut self, now: i64) {
        self.now = now;
    }

    /// Takes in where every scheduled train is. `stations` are all there are.
    pub fn observe(&mut self, trains: &[Seen<'_>], stations: &[String], now: i64) {
        self.now = now;
        self.known.clear();
        let mut standing = HashMap::new();
        for t in trains {
            self.known.insert(
                t.key,
                Known {
                    name: t.name.to_owned(),
                    entries: t
                        .stops
                        .iter()
                        .enumerate()
                        .map(|(i, s)| (s.entry, (i, s.filter.clone())))
                        .collect(),
                },
            );
            let here = t
                .waiting
                .then_some(t.at)
                .flatten()
                .map(|at| (at.to_owned(), t.current));
            if let Some(was) = self.standing.remove(&t.key)
                && here.as_ref() != Some(&was)
                && self
                    .released
                    .remove(&t.key)
                    .is_none_or(|at| now - at > SAME_DEPARTURE)
            {
                self.departed(&was.0, t.name, now);
            }
            if let Some(here) = here {
                standing.insert(t.key, here);
            }
            self.follow(t, now);
        }
        self.standing = standing;
        let seen = &self.known;
        self.timetables.retain(|key, _| seen.contains_key(key));
        self.asked.retain(|key, _| seen.contains_key(key));
        self.held.retain(|_, h| now - h.asked <= SAME_DEPARTURE);
        self.released.retain(|_, at| now - *at <= SAME_DEPARTURE);
        self.departures
            .retain(|name, _| stations.binary_search(name).is_ok());
    }

    fn follow(&mut self, t: &Seen<'_>, now: i64) {
        if !t.regular || t.stops.is_empty() {
            self.timetables.remove(&t.key);
            return;
        }
        let table = self
            .timetables
            .entry(t.key)
            .or_insert_with(|| Timetable::new(t.stops));
        if !table.is_for(t.stops) {
            *table = Timetable::new(t.stops);
        }
        if t.waiting {
            let mut arrived = now - t.elapsed.max(0);
            if let Some((entry, at)) = self.asked.get(&t.key)
                && t.stops[t.current].entry == *entry
            {
                arrived = arrived.min(*at);
            }
            table.waiting(t.stops, t.current, arrived);
        } else {
            table.moving(now);
            self.asked.remove(&t.key);
        }
    }

    fn departed(&mut self, station: &str, name: &str, now: i64) {
        let d = self.departures.entry(station.to_owned()).or_default();
        d.last = now;
        d.names.insert(name.to_owned(), now);
    }

    /// How long the train `key`, standing at `stop`, will wait there in all with the dynamic
    /// delay `data`. None while its timetable is not known.
    pub fn wait_now(&self, key: u128, stop: usize, data: &Compound) -> Option<i64> {
        let (late, _) = self.timetables.get(&key)?.due(stop)?;
        Some(shortened(total_wait(data), least_wait(data), late))
    }

    fn first_asked(&mut self, asked: &Asked<'_>) -> i64 {
        let since = self.now - asked.elapsed;
        let first = self.asked.entry(asked.key).or_insert((asked.entry, since));
        if first.0 != asked.entry || first.1 > since {
            *first = (asked.entry, since);
        }
        first.1
    }

    /// `DynamicDelayCondition.tickCompletion`: whether the train may go on.
    pub fn dynamic_delay(&mut self, asked: &Asked<'_>, data: &Compound) -> bool {
        self.first_asked(asked);
        let (total, least) = (total_wait(data), least_wait(data));
        let stop = self
            .known
            .get(&asked.key)
            .and_then(|k| k.entries.get(&asked.entry))
            .map(|(stop, _)| *stop);
        let due = stop.and_then(|stop| self.timetables.get(&asked.key)?.due(stop));
        match due {
            Some((late, departure)) => {
                asked.elapsed >= shortened(total, least, late) && self.now >= departure
            }
            None => asked.elapsed >= total,
        }
    }

    /// `TrainSeparationCondition`: whether the train may leave now. Letting it go counts as a
    /// departure at once, so that no other train leaves in the same tick.
    pub fn separation(&mut self, asked: &Asked<'_>, data: &Compound) -> bool {
        let arrived = self.first_asked(asked);
        let time = separation_time(data);
        let same_name = match number(data, "TrainFilter") {
            // Lines and categories are given by a travel section, which no schedule here has:
            // without one, upstream finds no departure to keep away from.
            1 | 2 => return true,
            3 => true,
            _ => false,
        };
        let Some(station) = asked.station else {
            return true;
        };
        if time <= 0 {
            return true;
        }
        let known = self.known.get(&asked.key);
        let filter = string(data, "StationFilter")
            .filter(|f| !f.trim().is_empty())
            .or_else(|| Some(known?.entries.get(&asked.entry)?.1.clone()))
            .unwrap_or_else(|| station.to_owned());
        let name = known.map(|k| k.name.clone());
        if same_name && name.is_none() {
            // Not seen yet, just after the world opened.
            return false;
        }
        let name = name.unwrap_or_default();
        let last = self
            .departures
            .iter()
            .filter(|(at, _)| matches(&filter, at))
            .filter_map(|(_, d)| {
                if same_name {
                    d.names.get(&name).copied()
                } else {
                    Some(d.last)
                }
            })
            .max();
        let ready = last.map_or(self.now, |last| last.saturating_add(time));
        self.held.insert(
            asked.key,
            Held {
                station: station.to_owned(),
                name: name.clone(),
                arrived,
                ready,
                asked: self.now,
            },
        );
        if self.now < ready {
            return false;
        }
        let gives_way = self.held.iter().any(|(key, other)| {
            *key != asked.key
                && self.now - other.asked <= 1
                && other.ready <= self.now
                && matches(&filter, &other.station)
                && (!same_name || other.name == name)
                && (other.arrived, *key) < (arrived, asked.key)
        });
        if gives_way {
            return false;
        }
        self.held.remove(&asked.key);
        self.released.insert(asked.key, self.now);
        self.departed(station, &name, self.now);
        true
    }

    pub fn encode(&self) -> Compound {
        let mut out = Compound::new();
        let mut tables = Compound::new();
        for (key, t) in &self.timetables {
            tables.insert(
                format!("{key:032x}").as_str().into(),
                Tag::Compound(t.encode()),
            );
        }
        out.insert("Timetables".into(), Tag::Compound(tables));
        let mut departures = Compound::new();
        for (station, d) in &self.departures {
            let names = d
                .names
                .iter()
                .map(|(name, at)| (name.as_str().into(), Tag::Long(*at)))
                .collect();
            departures.insert(
                station.as_str().into(),
                Tag::Compound(Compound::from([
                    ("Last".into(), Tag::Long(d.last)),
                    ("Names".into(), Tag::Compound(names)),
                ])),
            );
        }
        out.insert("Departures".into(), Tag::Compound(departures));
        out
    }

    pub fn decode(data: &Compound) -> Self {
        let mut out = Self::default();
        if let Some(Tag::Compound(tables)) = data.get(&"Timetables".into()) {
            for (key, t) in tables {
                if let Ok(key) = u128::from_str_radix(&key.to_string_lossy(), 16)
                    && let Tag::Compound(t) = t
                    && let Some(t) = Timetable::decode(t)
                {
                    out.timetables.insert(key, t);
                }
            }
        }
        if let Some(Tag::Compound(departures)) = data.get(&"Departures".into()) {
            for (station, d) in departures {
                let Tag::Compound(d) = d else {
                    continue;
                };
                let names = match d.get(&"Names".into()) {
                    Some(Tag::Compound(names)) => names
                        .iter()
                        .filter_map(|(name, at)| match at {
                            Tag::Long(at) => Some((name.to_string_lossy(), *at)),
                            _ => None,
                        })
                        .collect(),
                    _ => BTreeMap::new(),
                };
                out.departures.insert(
                    station.to_string_lossy(),
                    Departures {
                        last: number(d, "Last"),
                        names,
                    },
                );
            }
        }
        out
    }
}

impl Timetable {
    fn encode(&self) -> Compound {
        let usual = |all: &[Usual]| Tag::List(all.iter().map(Usual::encode).collect());
        let mut out = Compound::from([
            (
                "Stops".into(),
                Tag::List(
                    self.filters
                        .iter()
                        .map(|f| Tag::String(f.as_str().into()))
                        .collect(),
                ),
            ),
            ("Legs".into(), usual(&self.legs)),
            ("Waits".into(), usual(&self.waits)),
        ]);
        if let Some(v) = &self.visit {
            let mut visit = vec![v.stop as i64, v.arrived];
            visit.extend(v.left);
            out.insert("Visit".into(), Tag::LongArray(visit));
        }
        if let Some(e) = &self.expected {
            let e = vec![e.cycle, e.stop as i64, e.arrival, e.departure];
            out.insert("Expected".into(), Tag::LongArray(e));
        }
        out
    }

    /// None for data that is not a whole timetable.
    fn decode(data: &Compound) -> Option<Self> {
        let Some(Tag::List(filters)) = data.get(&"Stops".into()) else {
            return None;
        };
        let filters: Vec<String> = filters
            .iter()
            .filter_map(|f| match f {
                Tag::String(f) => Some(f.to_string_lossy()),
                _ => None,
            })
            .collect();
        let count = filters.len();
        let usual = |key: &str| {
            let Some(Tag::List(all)) = data.get(&key.into()) else {
                return None;
            };
            let all: Vec<Usual> = all.iter().map(Usual::decode).collect();
            (all.len() == count).then_some(all)
        };
        let stop = |i: i64| usize::try_from(i).ok().filter(|i| *i < count);
        let numbers = |key: &str| match data.get(&key.into()) {
            Some(Tag::LongArray(v)) => v.clone(),
            _ => Vec::new(),
        };
        Some(Self {
            legs: usual("Legs")?,
            waits: usual("Waits")?,
            visit: match numbers("Visit")[..] {
                [at, arrived] => stop(at).map(|stop| Visit {
                    stop,
                    arrived,
                    left: None,
                }),
                [at, arrived, left] => stop(at).map(|stop| Visit {
                    stop,
                    arrived,
                    left: Some(left),
                }),
                _ => None,
            },
            expected: match numbers("Expected")[..] {
                [cycle, at, arrival, departure] => stop(at).map(|stop| Expected {
                    cycle,
                    stop,
                    arrival,
                    departure,
                }),
                _ => None,
            },
            filters,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(entries: &[(&str, i32)]) -> Compound {
        entries
            .iter()
            .map(|(k, v)| ((*k).into(), Tag::Int(*v)))
            .collect()
    }

    /// A to B in 400 ticks and back in 400; 200 at A, where the dynamic delay is, 100 at B.
    fn stops() -> Vec<Stop> {
        ["A", "B"]
            .into_iter()
            .zip([200, 100])
            .enumerate()
            .map(|(entry, (filter, dwell))| Stop {
                entry,
                filter: filter.into(),
                transit: Some(400),
                dwell: Some(dwell),
            })
            .collect()
    }

    fn stations() -> Vec<String> {
        vec!["A".into(), "B".into()]
    }

    struct Line {
        dispatch: Dispatch,
        stops: Vec<Stop>,
    }

    impl Line {
        fn new() -> Self {
            Self {
                dispatch: Dispatch::default(),
                stops: stops(),
            }
        }

        fn see(&mut self, key: u128, current: usize, waiting: bool, now: i64) {
            let seen = Seen {
                key,
                name: "IC 1",
                stops: &self.stops,
                current,
                waiting,
                elapsed: 0,
                at: waiting.then_some(["A", "B"][current]),
                regular: true,
            };
            self.dispatch.observe(&[seen], &stations(), now);
        }

        /// One round on time from A at `from`, back at A 1100 ticks later.
        fn round(&mut self, from: i64) {
            self.see(1, 0, true, from);
            self.see(1, 1, false, from + 200);
            self.see(1, 1, true, from + 600);
            self.see(1, 0, false, from + 700);
        }

        /// The first tick after `arrived` at which the delay lets the train go.
        fn leaves(&mut self, arrived: i64, delay: &Compound) -> i64 {
            (0..5000)
                .find(|elapsed| {
                    self.dispatch.tick(arrived + elapsed);
                    let asked = Asked {
                        key: 1,
                        entry: 0,
                        station: Some("A"),
                        elapsed: *elapsed,
                    };
                    self.dispatch.dynamic_delay(&asked, delay)
                })
                .unwrap()
        }
    }

    /// 10 seconds, at least 3.
    fn delay() -> Compound {
        data(&[("Value", 10), ("Min", 3), ("TimeUnit", 1)])
    }

    #[test]
    fn a_dynamic_delay_waits_in_full_until_a_timetable_is_known() {
        let mut line = Line::new();
        assert_eq!(line.leaves(0, &delay()), 200);
        line.see(1, 0, true, 0);
        assert_eq!(line.leaves(0, &delay()), 200);
    }

    #[test]
    fn a_late_train_makes_up_time_down_to_the_minimum() {
        for (late, waits) in [(0, 200), (50, 150), (140, 60), (300, 60), (-40, 240)] {
            let mut line = Line::new();
            line.round(0);
            line.round(1100);
            let arrived = 2200 + late;
            line.see(1, 0, true, arrived);
            assert_eq!(line.leaves(arrived, &delay()), waits, "{late} late");
            assert_eq!(line.dispatch.wait_now(1, 0, &delay()), Some(waits));
        }
    }

    #[test]
    fn a_timetable_is_kept_over_a_reload() {
        let mut line = Line::new();
        line.round(0);
        line.round(1100);
        line.see(1, 0, true, 2280);
        let mut read = Dispatch::decode(&line.dispatch.encode());
        assert_eq!(read.timetables, line.dispatch.timetables);
        assert_eq!(read.departures, line.dispatch.departures);
        // Seen again at the same stop, it did not come again.
        std::mem::swap(&mut line.dispatch, &mut read);
        line.see(1, 0, true, 2300);
        assert_eq!(line.dispatch.wait_now(1, 0, &delay()), Some(120));
    }

    #[test]
    fn one_slow_trip_is_late_and_a_lasting_change_is_a_new_timetable() {
        let mut line = Line::new();
        line.round(0);
        line.round(1100);
        let mut at = 2200;
        let mut lates = Vec::new();
        for _ in 0..4 {
            // From now on the way to A takes 100 longer.
            at += 100;
            line.see(1, 0, true, at);
            lates.push(line.dispatch.timetables[&1].due(0).unwrap().0);
            line.see(1, 1, false, at + 200);
            line.see(1, 1, true, at + 600);
            line.see(1, 0, false, at + 700);
            at += 1100;
        }
        // The third such trip is what the way takes now.
        assert_eq!(lates, [100, 200, 0, 0]);
    }

    #[test]
    fn a_stopped_or_changed_schedule_forgets_its_timetable() {
        let mut line = Line::new();
        line.round(0);
        line.see(1, 0, true, 1100);
        assert!(line.dispatch.timetables[&1].due(0).is_some());
        line.stops[1].filter = "C".into();
        line.see(1, 0, true, 1120);
        assert!(line.dispatch.timetables[&1].due(0).is_none());
        line.dispatch.observe(&[], &stations(), 1140);
        assert!(line.dispatch.timetables.is_empty());
    }

    #[test]
    fn broken_saved_data_is_left_out() {
        let mut line = Line::new();
        line.round(0);
        let Some(Tag::Compound(tables)) = line.dispatch.encode().get(&"Timetables".into()).cloned()
        else {
            panic!("no timetables");
        };
        let (_, Tag::Compound(good)) = tables.iter().next().unwrap() else {
            panic!("no timetable");
        };
        let mut far = good.clone();
        far.insert("Visit".into(), Tag::LongArray(vec![9, 0]));
        far.insert("Expected".into(), Tag::LongArray(vec![1100, -1, 0, 0]));
        let read = Timetable::decode(&far).unwrap();
        assert_eq!((read.visit, read.expected), (None, None));
        let mut short = good.clone();
        short.insert("Legs".into(), Tag::List(Vec::new()));
        assert_eq!(Timetable::decode(&short), None);
        assert_eq!(Timetable::decode(&Compound::new()), None);
    }

    fn separated(ticks: i32) -> Compound {
        data(&[("Ticks", ticks)])
    }

    fn ask(d: &mut Dispatch, key: u128, station: &str, elapsed: i64, data: &Compound) -> bool {
        let asked = Asked {
            key,
            entry: 0,
            station: Some(station),
            elapsed,
        };
        d.separation(&asked, data)
    }

    #[test]
    fn a_train_is_held_until_the_time_since_the_last_departure_is_over() {
        let mut d = Dispatch::default();
        d.tick(1000);
        assert!(ask(&mut d, 1, "A", 0, &separated(100)));
        // Let go in the same tick, the first counts for the second.
        assert!(!ask(&mut d, 2, "A", 0, &separated(100)));
        d.tick(1099);
        assert!(!ask(&mut d, 2, "A", 99, &separated(100)));
        // Another station has nothing to do with it.
        assert!(ask(&mut d, 3, "B", 0, &separated(100)));
        d.tick(1100);
        assert!(ask(&mut d, 2, "A", 100, &separated(100)));
        // No time asks for no separation.
        assert!(ask(&mut d, 4, "A", 0, &separated(0)));
        assert!(ask(&mut d, 4, "A", 0, &separated(-5)));
    }

    #[test]
    fn the_train_that_came_first_leaves_first() {
        let mut d = Dispatch::default();
        d.tick(1000);
        assert!(ask(&mut d, 9, "A", 0, &separated(100)));
        // Train 5 came at 1010, train 2 at 1050.
        for now in 1050..1100 {
            d.tick(now);
            assert!(!ask(&mut d, 2, "A", now - 1050, &separated(100)));
            assert!(!ask(&mut d, 5, "A", now - 1010, &separated(100)));
        }
        d.tick(1100);
        assert!(!ask(&mut d, 2, "A", 50, &separated(100)));
        assert!(ask(&mut d, 5, "A", 90, &separated(100)));
        d.tick(1199);
        assert!(!ask(&mut d, 2, "A", 149, &separated(100)));
        d.tick(1200);
        assert!(ask(&mut d, 2, "A", 150, &separated(100)));
    }

    #[test]
    fn separation_can_be_kept_for_one_train_name_or_other_stations() {
        let line_stops = stops();
        let seen = |key, name, waiting| Seen {
            key,
            name,
            stops: &line_stops,
            current: 0,
            waiting,
            elapsed: 0,
            at: waiting.then_some("A"),
            regular: true,
        };
        let mut d = Dispatch::default();
        d.observe(
            &[
                seen(1, "IC", true),
                seen(2, "IC", false),
                seen(3, "RE", false),
            ],
            &stations(),
            1000,
        );
        // IC leaves A.
        d.observe(
            &[
                seen(1, "IC", false),
                seen(2, "IC", true),
                seen(3, "RE", true),
            ],
            &stations(),
            1020,
        );
        let by_name = data(&[("Ticks", 100), ("TrainFilter", 3)]);
        assert!(!ask(&mut d, 2, "A", 0, &by_name));
        assert!(ask(&mut d, 3, "A", 0, &by_name));
        // By line or category there is nothing to keep away from.
        assert!(ask(
            &mut d,
            2,
            "A",
            0,
            &data(&[("Ticks", 100), ("TrainFilter", 1)])
        ));
        // Departures from A hold a train at B whose filter names A.
        let mut other = separated(100);
        other.insert("StationFilter".into(), Tag::String("A*".into()));
        assert!(!ask(&mut d, 7, "B", 0, &other));
        assert!(ask(&mut d, 7, "B", 0, &separated(100)));
    }

    #[test]
    fn a_released_train_is_not_counted_again_when_it_is_seen_leaving() {
        let mut line = Line::new();
        line.see(1, 0, true, 1000);
        line.dispatch.tick(1010);
        assert!(ask(&mut line.dispatch, 1, "A", 10, &separated(100)));
        line.see(1, 1, false, 1020);
        assert_eq!(line.dispatch.departures["A"].last, 1010);
        // One that no separation held is.
        line.see(1, 1, true, 1400);
        line.see(1, 0, false, 1500);
        assert_eq!(line.dispatch.departures["B"].last, 1500);
        // A station that is gone is forgotten.
        line.dispatch.observe(&[], &["B".to_owned()], 1600);
        assert!(!line.dispatch.departures.contains_key("A"));
    }

    #[test]
    fn a_stop_waits_its_first_column_of_waits() {
        let part = |id: &str, data: Compound| (id.to_owned(), data);
        let cargo = || part("create:item_threshold", Compound::new());
        let create = || part(DELAY, data(&[("Value", 1), ("TimeUnit", 2)]));
        assert_eq!(planned_wait(&[]), None);
        assert_eq!(planned_wait(&[vec![cargo()]]), None);
        assert_eq!(
            planned_wait(&[vec![part(DYNAMIC_DELAY, delay())]]),
            Some(200)
        );
        assert_eq!(
            planned_wait(&[
                vec![create(), cargo()],
                vec![create(), part(TRAIN_SEPARATION, separated(100))]
            ]),
            Some(1200)
        );
    }
}
