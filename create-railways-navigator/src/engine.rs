//! The navigator's rules with no game types: what a railway's trains will do next, the departures
//! of a station and the connections between two stations.
//!
//! Times are game ticks from now. A train's stops are predicted from its schedule as
//! `ScheduleRuntime.submitPredictions` does: each entry's last measured transit time, plus the
//! delay it waits at each station. A leg never measured ends the prediction, since nothing after
//! it can be timed.

use std::collections::BTreeMap;

/// Ticks a traveller needs to change trains (`UserSettings.navigationTransferTime`'s default).
pub const TRANSFER_TICKS: i64 = 1000;
/// How far ahead connections are searched: two in-game days.
pub const HORIZON_TICKS: i64 = 48_000;
/// The most changes a connection may have.
const MAX_LEGS: usize = 5;

/// One schedule entry that goes to a station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stop {
    /// The station name filter (`*` any text).
    pub filter: String,
    /// The last measured ticks to get there; `None` until known.
    pub transit: Option<i64>,
    /// How long the train waits there when that is a plain delay; `None` for other conditions.
    pub dwell: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Standing at `current`'s station.
    Waiting,
    /// On its way to `current`.
    Moving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Train {
    pub name: String,
    pub stops: Vec<Stop>,
    pub current: usize,
    pub phase: Phase,
    pub cyclic: bool,
    pub paused: bool,
    pub derailed: bool,
    /// Ticks since the train entered this phase, as observed.
    pub elapsed: i64,
    /// The station it stands at or is bound for, resolved by Create.
    pub station: Option<String>,
}

/// A train calling at a station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub station: String,
    pub arrival: i64,
    pub departure: i64,
}

/// `*` in a filter matches any text (`Glob.toRegexPattern`).
pub fn matches(filter: &str, name: &str) -> bool {
    let mut parts = filter.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let tail: Vec<&str> = parts.collect();
    let Some((last, middle)) = tail.split_last() else {
        return rest.is_empty();
    };
    for part in middle {
        match rest.find(part) {
            Some(i) => rest = &rest[i + part.len()..],
            None => return false,
        }
    }
    rest.len() >= last.len() && rest.ends_with(last)
}

impl Train {
    /// The calls the train makes within [`HORIZON_TICKS`], soonest first.
    pub fn calls(&self) -> Vec<Call> {
        let mut calls = Vec::new();
        if self.paused || self.derailed || self.current >= self.stops.len() {
            return calls;
        }
        let mut at = 0;
        let mut index = self.current;
        let mut first = true;
        loop {
            let stop = &self.stops[index];
            let (arrival, waited) = match (first, self.phase) {
                (true, Phase::Waiting) => (0, self.elapsed),
                (true, Phase::Moving) => match stop.transit {
                    Some(t) => ((t - self.elapsed).max(0), 0),
                    None => break,
                },
                (false, _) => match stop.transit {
                    Some(t) => (at + t, 0),
                    None => break,
                },
            };
            if arrival > HORIZON_TICKS {
                break;
            }
            let station = match (first, &self.station) {
                (true, Some(s)) => s.clone(),
                _ => stop.filter.clone(),
            };
            let departure = arrival + (stop.dwell.unwrap_or(0) - waited).max(0);
            calls.push(Call {
                station,
                arrival,
                departure,
            });
            // Where it waits for something else than a delay, its departure can't be told.
            if stop.dwell.is_none() {
                break;
            }
            at = departure;
            first = false;
            index += 1;
            if index == self.stops.len() {
                if !self.cyclic {
                    break;
                }
                index = 0;
            }
            // A schedule with no time in it would never pass the horizon.
            if calls.len() > 512 {
                break;
            }
        }
        calls
    }
}

/// A line on a display: a train leaving a station.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Departure {
    pub train: String,
    pub destination: String,
    pub arrival: i64,
    pub departure: i64,
}

/// The trains calling at the stations `filter` names, soonest first.
pub fn departures(trains: &[Train], filter: &str, limit: usize) -> Vec<Departure> {
    let mut out = Vec::new();
    for train in trains {
        let calls = train.calls();
        for (i, call) in calls.iter().enumerate() {
            if !same_station(filter, &call.station) {
                continue;
            }
            // The last stop before the train is back here, or where its timetable ends.
            let destination = calls[i + 1..]
                .iter()
                .take_while(|c| c.station != call.station)
                .last()
                .map_or_else(|| call.station.clone(), |c| c.station.clone());
            out.push(Departure {
                train: train.name.clone(),
                destination,
                arrival: call.arrival,
                departure: call.departure,
            });
        }
    }
    out.sort_by(|a, b| (a.departure, &a.train).cmp(&(b.departure, &b.train)));
    out.truncate(limit);
    out
}

/// A call's station may itself be a filter (an entry not reached yet), so either may match.
fn same_station(asked: &str, call: &str) -> bool {
    matches(asked, call) || matches(call, asked)
}

/// One train of a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leg {
    pub train: String,
    pub from: String,
    pub to: String,
    pub departure: i64,
    pub arrival: i64,
}

/// The connections from one station to another, earliest arrival first, with at most `limit`.
///
/// Each result leaves later than the one before: an earliest-arrival search (boardings in order
/// of departure) is repeated from just after the last one left.
pub fn connections(trains: &[Train], from: &str, to: &str, limit: usize) -> Vec<Vec<Leg>> {
    let mut out: Vec<Vec<Leg>> = Vec::new();
    if same_station(from, to) {
        return out;
    }
    let calls: Vec<Vec<Call>> = trains.iter().map(Train::calls).collect();
    let mut earliest = 0;
    while out.len() < limit {
        let Some(route) = earliest_arrival(trains, &calls, from, to, earliest) else {
            break;
        };
        earliest = route[0].departure + 1;
        // The same arrival by an earlier start is the worse journey: keep the later start.
        if let Some(last) = out.last()
            && last.last().map(|l| l.arrival) == route.last().map(|l| l.arrival)
            && last.len() >= route.len()
        {
            out.pop();
        }
        out.push(route);
    }
    out
}

fn earliest_arrival(
    trains: &[Train],
    calls: &[Vec<Call>],
    from: &str,
    to: &str,
    not_before: i64,
) -> Option<Vec<Leg>> {
    // Round by round, as RAPTOR: the best arrival at each station with that many trains.
    let mut best: BTreeMap<String, (i64, Vec<Leg>)> = BTreeMap::new();
    let mut frontier: Vec<(String, i64, Vec<Leg>)> =
        vec![(from.to_owned(), not_before, Vec::new())];
    for _ in 0..MAX_LEGS {
        let mut next: BTreeMap<String, (i64, Vec<Leg>)> = BTreeMap::new();
        for (station, ready, legs) in &frontier {
            for (train, calls) in trains.iter().zip(calls) {
                // The same train again is no change.
                if legs.last().is_some_and(|l| l.train == train.name) {
                    continue;
                }
                let Some(board) = calls
                    .iter()
                    .position(|c| same_station(station, &c.station) && c.departure >= *ready)
                else {
                    continue;
                };
                for call in &calls[board + 1..] {
                    if same_station(station, &call.station) {
                        break;
                    }
                    let known = [best.get(&call.station), next.get(&call.station)]
                        .into_iter()
                        .flatten()
                        .any(|(t, _)| *t <= call.arrival);
                    if known {
                        continue;
                    }
                    let mut legs = legs.clone();
                    legs.push(Leg {
                        train: train.name.clone(),
                        from: calls[board].station.clone(),
                        to: call.station.clone(),
                        departure: calls[board].departure,
                        arrival: call.arrival,
                    });
                    next.insert(call.station.clone(), (call.arrival, legs));
                }
            }
        }
        frontier = next
            .iter()
            .map(|(s, (t, l))| (s.clone(), t + TRANSFER_TICKS, l.clone()))
            .collect();
        if frontier.is_empty() {
            break;
        }
        best.extend(next);
    }
    best.into_iter()
        .filter(|(s, _)| same_station(to, s))
        .map(|(_, v)| v)
        .min_by_key(|(t, legs)| (*t, legs.len()))
        .map(|(_, legs)| legs)
}

/// The clock time `ticks` from a day time, as vanilla's days run (0 is 06:00).
pub fn clock(day_time: i64, ticks: i64) -> String {
    let minutes = ((day_time + ticks + 6000).rem_euclid(24_000)) * 60 / 1000;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(filter: &str, transit: i64, dwell: i64) -> Stop {
        Stop {
            filter: filter.into(),
            transit: Some(transit),
            dwell: Some(dwell),
        }
    }

    fn train(name: &str, stops: Vec<Stop>) -> Train {
        Train {
            name: name.into(),
            station: Some(stops[0].filter.clone()),
            stops,
            current: 0,
            phase: Phase::Waiting,
            cyclic: true,
            paused: false,
            derailed: false,
            elapsed: 0,
        }
    }

    #[test]
    fn filters_match_like_creates() {
        assert!(matches("North", "North"));
        assert!(!matches("North", "North 2"));
        assert!(matches("North*", "North 2"));
        assert!(matches("*Platform*1", "Main Platform 11"));
        assert!(!matches("a*a", "a"));
        assert!(matches("*", ""));
    }

    #[test]
    fn calls_add_transit_and_dwell() {
        let mut t = train("IC", vec![stop("A", 300, 100), stop("B", 200, 50)]);
        t.elapsed = 40;
        let calls = t.calls();
        assert_eq!((calls[0].arrival, calls[0].departure), (0, 60));
        assert_eq!((calls[1].arrival, calls[1].departure), (260, 310));
        assert_eq!((calls[2].station.as_str(), calls[2].arrival), ("A", 610));
        assert!(calls.last().unwrap().arrival <= HORIZON_TICKS);

        t.phase = Phase::Moving;
        assert_eq!(t.calls()[0].arrival, 260);
    }

    #[test]
    fn unknown_times_end_a_prediction() {
        let mut t = train("IC", vec![stop("A", 300, 100), stop("B", 200, 50)]);
        t.stops[1].transit = None;
        assert_eq!(t.calls().len(), 1);
        t.stops[1].transit = Some(200);
        t.stops[1].dwell = None;
        assert_eq!(t.calls().len(), 2);
        t.paused = true;
        assert!(t.calls().is_empty());
    }

    #[test]
    fn a_schedule_without_time_ends() {
        let t = train("Stuck", vec![stop("A", 0, 0), stop("B", 0, 0)]);
        assert!(t.calls().len() <= 513);
    }

    #[test]
    fn departures_name_the_far_end() {
        let t = train(
            "RE 1",
            vec![stop("A", 100, 20), stop("B", 100, 20), stop("C", 100, 20)],
        );
        let d = departures(&[t], "B", 2);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].arrival, d[0].destination.as_str()), (120, "A"));
    }

    #[test]
    fn a_direct_train_is_found_and_later_ones_follow() {
        let t = train("S1", vec![stop("A", 100, 20), stop("B", 100, 20)]);
        let r = connections(&[t], "A", "B", 3);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0][0].departure, r[0][0].arrival), (20, 120));
        assert!(r[1][0].departure > r[0][0].departure);
    }

    #[test]
    fn a_change_leaves_time_to_transfer() {
        let a = train("S1", vec![stop("A", 100, 20), stop("B", 100, 20)]);
        let b = train("S2", vec![stop("B", 400, 10), stop("C", 400, 10)]);
        let r = connections(&[a, b], "A", "C", 1);
        assert_eq!(r[0].len(), 2);
        assert_eq!(r[0][1].to, "C");
        assert!(r[0][1].departure >= r[0][0].arrival + TRANSFER_TICKS);
    }

    #[test]
    fn no_way_there_is_no_connection() {
        let a = train("S1", vec![stop("A", 100, 20), stop("B", 100, 20)]);
        assert!(connections(std::slice::from_ref(&a), "A", "Z", 3).is_empty());
        assert!(connections(&[a], "A", "A", 3).is_empty());
    }

    #[test]
    fn clocks_start_at_six() {
        assert_eq!(clock(0, 0), "06:00");
        assert_eq!(clock(18_000, 0), "00:00");
        assert_eq!(clock(23_000, 1500), "06:30");
    }
}
