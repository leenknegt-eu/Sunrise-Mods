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
    /// Its place among all the schedule's entries.
    pub entry: usize,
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
    /// Its durable key, the same after a reload and a rename.
    pub key: u128,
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
    pub delay: i64,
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
    /// How many ticks this train is currently behind its expected transit or dwell time.
    pub fn current_delay(&self) -> i64 {
        if self.paused || self.derailed || self.current >= self.stops.len() {
            return 0;
        }
        let stop = &self.stops[self.current];
        match self.phase {
            Phase::Moving => stop.transit.map_or(0, |t| (self.elapsed - t).max(0)),
            Phase::Waiting => stop.dwell.map_or(0, |d| (self.elapsed - d).max(0)),
        }
    }

    /// The calls the train makes within [`HORIZON_TICKS`], soonest first.
    pub fn calls(&self) -> Vec<Call> {
        let mut calls = Vec::new();
        if self.paused || self.derailed || self.current >= self.stops.len() {
            return calls;
        }
        let delay = self.current_delay();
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
                delay,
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
    pub delay: i64,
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
                delay: call.delay,
            });
        }
    }
    out.sort_by(|a, b| (a.departure, &a.train).cmp(&(b.departure, &b.train)));
    out.truncate(limit);
    out
}

/// A call's station may itself be a filter (an entry not reached yet), so either may match.
pub fn same_station(asked: &str, call: &str) -> bool {
    matches(asked, call) || matches(call, asked)
}

/// One train of a connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leg {
    /// The train's durable key.
    pub key: u128,
    pub train: String,
    pub from: String,
    pub to: String,
    pub departure: i64,
    pub arrival: i64,
    pub delay: i64,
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
                if legs.last().is_some_and(|l| l.key == train.key) {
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
                        key: train.key,
                        train: train.name.clone(),
                        from: calls[board].station.clone(),
                        to: call.station.clone(),
                        departure: calls[board].departure,
                        arrival: call.arrival,
                        delay: calls[board].delay,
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

/// Formats a delay in ticks into `"+Xm"` when at least one second late.
pub fn format_delay(ticks: i64) -> Option<String> {
    if ticks < 20 {
        return None;
    }
    let minutes = ((ticks * 60 + 500) / 1000).max(1);
    Some(format!("+{minutes}m"))
}

/// Layouts supported by CRN advanced displays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayLayout {
    #[default]
    Departures,
    Platform,
    Compact,
    Detailed,
}

impl DisplayLayout {
    pub fn from_name(name: &str) -> Self {
        match name {
            "platform" => Self::Platform,
            "compact" => Self::Compact,
            "detailed" => Self::Detailed,
            _ => Self::Departures,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Departures => "departures",
            Self::Platform => "platform",
            Self::Compact => "compact",
            Self::Detailed => "detailed",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Departures => Self::Platform,
            Self::Platform => Self::Compact,
            Self::Compact => Self::Detailed,
            Self::Detailed => Self::Departures,
        }
    }

    pub fn translation_key(self) -> &'static str {
        match self {
            Self::Departures => "createrailwaysnavigator.sunrise.layout.departures",
            Self::Platform => "createrailwaysnavigator.sunrise.layout.platform",
            Self::Compact => "createrailwaysnavigator.sunrise.layout.compact",
            Self::Detailed => "createrailwaysnavigator.sunrise.layout.detailed",
        }
    }

    /// Maximum departures to query for a board with `max_rows` lines.
    pub fn departure_limit(self, max_rows: usize) -> usize {
        match self {
            Self::Platform => max_rows.saturating_sub(1).max(1),
            Self::Detailed if max_rows >= 2 => (max_rows / 2).max(1),
            _ => max_rows.max(1),
        }
    }

    /// Formats `departures` into display rows according to the active layout.
    pub fn format_departures(
        self,
        day_time: i64,
        station: &str,
        deps: &[Departure],
        max_rows: usize,
    ) -> Vec<String> {
        let mut lines = Vec::new();
        let delay_tag = |d: &Departure| {
            format_delay(d.delay)
                .map(|m| format!(" {m}"))
                .unwrap_or_default()
        };
        match self {
            Self::Departures => {
                for d in deps.iter().take(max_rows) {
                    lines.push(format!(
                        "{}\t{}{}\t{}",
                        clock(day_time, d.departure),
                        d.train,
                        delay_tag(d),
                        d.destination
                    ));
                }
            }
            Self::Platform => {
                if max_rows >= 2 {
                    lines.push(station.to_owned());
                }
                for d in deps.iter().take(self.departure_limit(max_rows)) {
                    lines.push(format!(
                        "{}\t{}{}\t{}",
                        clock(day_time, d.departure),
                        d.train,
                        delay_tag(d),
                        d.destination
                    ));
                }
            }
            Self::Compact => {
                for d in deps.iter().take(max_rows) {
                    lines.push(format!(
                        "{} {}{} → {}",
                        clock(day_time, d.departure),
                        d.train,
                        delay_tag(d),
                        d.destination
                    ));
                }
            }
            Self::Detailed => {
                if max_rows < 2 {
                    for d in deps.iter().take(max_rows) {
                        lines.push(format!(
                            "{} {}{} → {}",
                            clock(day_time, d.departure),
                            d.train,
                            delay_tag(d),
                            d.destination
                        ));
                    }
                } else {
                    for d in deps.iter().take(self.departure_limit(max_rows)) {
                        lines.push(format!(
                            "{}\t{}{}\t{}",
                            clock(day_time, d.departure),
                            d.train,
                            delay_tag(d),
                            ""
                        ));
                        lines.push(format!("  → {}", d.destination));
                    }
                    lines.truncate(max_rows);
                }
            }
        }
        lines
    }
}

/// Notification milestone raised for a tracked journey.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RouteAlert {
    DepartingSoon {
        train: String,
        station: String,
        eta_clock: String,
    },
    ApproachingStop {
        train: String,
        station: String,
        eta_clock: String,
    },
    TransferReady {
        station: String,
        next_train: String,
        next_clock: String,
    },
    JourneyComplete {
        station: String,
    },
}

/// Snapshot of a tracked route for client HUD rendering & alert deduplication.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackedProgress {
    pub current_leg: usize,
    pub total_legs: usize,
    pub train: String,
    pub from: String,
    pub to: String,
    pub departure_clock: String,
    pub arrival_clock: String,
    pub delay: i64,
    pub remaining_ticks: i64,
    pub boarding: bool,
    pub completed: bool,
    pub alert: Option<RouteAlert>,
    pub notified_mask: u8,
}

const FLAG_DEPARTING: u8 = 1 << 0;
const FLAG_APPROACHING: u8 = 1 << 1;

/// Evaluates live progress of a tracked route against current railway predictions.
///
/// `legs` stores absolute `game_time` deadlines for `departure` and `arrival`? No — `evaluate_tracked`
/// uses `(day_time, now, legs, start_game_time, current_leg, trains, notified_mask)` so remaining ticks
/// stay synchronized with real game ticks while also incorporating live train delay when matched.
pub fn evaluate_tracked(
    now: i64,
    day_time: i64,
    start_time: i64,
    legs: &[Leg],
    mut current_leg: usize,
    trains: &[Train],
    mut notified_mask: u8,
) -> Option<TrackedProgress> {
    if legs.is_empty() {
        return None;
    }
    while current_leg < legs.len() {
        let leg = &legs[current_leg];
        let live_delay = trains
            .iter()
            .find(|t| t.key == leg.key)
            .map_or(leg.delay, Train::current_delay);
        let eff_dep = start_time + leg.departure + live_delay;
        let eff_arr = start_time + leg.arrival + live_delay;
        if now >= eff_arr {
            if current_leg + 1 < legs.len() {
                current_leg += 1;
                notified_mask = 0;
                let next = &legs[current_leg];
                let next_dep = start_time + next.departure;
                return Some(TrackedProgress {
                    current_leg,
                    total_legs: legs.len(),
                    train: next.train.clone(),
                    from: next.from.clone(),
                    to: next.to.clone(),
                    departure_clock: clock(day_time, (next_dep - now).max(0)),
                    arrival_clock: clock(day_time, (start_time + next.arrival - now).max(0)),
                    delay: 0,
                    remaining_ticks: (next_dep - now).max(0),
                    boarding: true,
                    completed: false,
                    alert: Some(RouteAlert::TransferReady {
                        station: leg.to.clone(),
                        next_train: next.train.clone(),
                        next_clock: clock(day_time, (next_dep - now).max(0)),
                    }),
                    notified_mask,
                });
            }
            return Some(TrackedProgress {
                current_leg,
                total_legs: legs.len(),
                train: leg.train.clone(),
                from: leg.from.clone(),
                to: leg.to.clone(),
                departure_clock: clock(day_time, 0),
                arrival_clock: clock(day_time, 0),
                delay: live_delay,
                remaining_ticks: 0,
                boarding: false,
                completed: true,
                alert: Some(RouteAlert::JourneyComplete {
                    station: leg.to.clone(),
                }),
                notified_mask,
            });
        }

        let boarding = now < eff_dep;
        let remaining_ticks = if boarding {
            (eff_dep - now).max(0)
        } else {
            (eff_arr - now).max(0)
        };
        let dep_clk = clock(day_time, eff_dep - now);
        let arr_clk = clock(day_time, eff_arr - now);
        let mut alert = None;
        if boarding && remaining_ticks <= 240 && (notified_mask & FLAG_DEPARTING) == 0 {
            notified_mask |= FLAG_DEPARTING;
            alert = Some(RouteAlert::DepartingSoon {
                train: leg.train.clone(),
                station: leg.from.clone(),
                eta_clock: dep_clk.clone(),
            });
        } else if !boarding && remaining_ticks <= 200 && (notified_mask & FLAG_APPROACHING) == 0 {
            notified_mask |= FLAG_APPROACHING;
            alert = Some(RouteAlert::ApproachingStop {
                train: leg.train.clone(),
                station: leg.to.clone(),
                eta_clock: arr_clk.clone(),
            });
        }
        return Some(TrackedProgress {
            current_leg,
            total_legs: legs.len(),
            train: leg.train.clone(),
            from: leg.from.clone(),
            to: leg.to.clone(),
            departure_clock: dep_clk,
            arrival_clock: arr_clk,
            delay: live_delay,
            remaining_ticks,
            boarding,
            completed: false,
            alert,
            notified_mask,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stop(filter: &str, transit: i64, dwell: i64) -> Stop {
        Stop {
            entry: 0,
            filter: filter.into(),
            transit: Some(transit),
            dwell: Some(dwell),
        }
    }

    fn train(name: &str, stops: Vec<Stop>) -> Train {
        Train {
            // Each test train has a key of its own.
            key: name.bytes().fold(0, |key, b| key << 8 | u128::from(b)),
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
    fn two_trains_of_one_name_are_two_trains() {
        let a = train("S1", vec![stop("A", 100, 20), stop("B", 100, 20)]);
        let mut b = train("S1", vec![stop("B", 400, 10), stop("C", 400, 10)]);
        b.key = 7;
        // A change from one to the other is a change.
        let r = connections(&[a.clone(), b.clone()], "A", "C", 1);
        assert_eq!(r[0].iter().map(|l| l.key).collect::<Vec<_>>(), [a.key, 7]);
        // The delay of a tracked leg is its own train's, whatever it is called by now.
        b.elapsed = 60;
        b.name = "S9".into();
        let p = evaluate_tracked(0, 0, 0, &r[0], 1, &[a, b], 0).unwrap();
        assert_eq!(p.delay, 50);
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

    #[test]
    fn delay_tracks_overrun_on_transit_and_dwell() {
        let mut t = train("IC 2", vec![stop("A", 300, 100), stop("B", 200, 50)]);
        assert_eq!(t.current_delay(), 0);
        t.elapsed = 160;
        assert_eq!(t.current_delay(), 60);
        assert_eq!(format_delay(60).as_deref(), Some("+4m"));

        t.phase = Phase::Moving;
        t.current = 1;
        t.elapsed = 190;
        assert_eq!(t.current_delay(), 0);
        t.elapsed = 240;
        assert_eq!(t.current_delay(), 40);
        let deps = departures(&[t], "B", 2);
        assert_eq!(deps[0].delay, 40);
    }

    #[test]
    fn layouts_format_station_departures_and_compact_views() {
        let deps = vec![Departure {
            train: "RE 1".into(),
            destination: "Central".into(),
            arrival: 0,
            departure: 100,
            delay: 40,
        }];
        let platform = DisplayLayout::Platform.format_departures(0, "North", &deps, 3);
        assert_eq!(platform, ["North", "06:06\tRE 1 +2m\tCentral"]);

        let compact = DisplayLayout::Compact.format_departures(0, "North", &deps, 1);
        assert_eq!(compact, ["06:06 RE 1 +2m → Central"]);

        let detailed = DisplayLayout::Detailed.format_departures(0, "North", &deps, 3);
        assert_eq!(detailed, ["06:06\tRE 1 +2m\t", "  → Central"]);
    }

    #[test]
    fn tracked_route_triggers_departing_approaching_transfer_and_completion() {
        let legs = vec![
            Leg {
                key: 1,
                train: "S1".into(),
                from: "A".into(),
                to: "B".into(),
                departure: 500,
                arrival: 1000,
                delay: 0,
            },
            Leg {
                key: 2,
                train: "S2".into(),
                from: "B".into(),
                to: "C".into(),
                departure: 2000,
                arrival: 3000,
                delay: 0,
            },
        ];
        // Departing soon at tick 300 (remaining 200 <= 240).
        let p = evaluate_tracked(300, 0, 0, &legs, 0, &[], 0).unwrap();
        assert!(matches!(p.alert, Some(RouteAlert::DepartingSoon { .. })));
        assert!(p.boarding);

        // Second poll keeps same mask and suppresses duplicate departing alert.
        let p2 = evaluate_tracked(350, 0, 0, &legs, 0, &[], p.notified_mask).unwrap();
        assert!(p2.alert.is_none());

        // Approaching arrival on leg 0 at tick 850 (remaining 150 <= 200).
        let p3 = evaluate_tracked(850, 0, 0, &legs, 0, &[], p2.notified_mask).unwrap();
        assert!(matches!(p3.alert, Some(RouteAlert::ApproachingStop { .. })));
        assert!(!p3.boarding);

        // Arrival at B advances to leg 1 with TransferReady alert.
        let p4 = evaluate_tracked(1000, 0, 0, &legs, 0, &[], p3.notified_mask).unwrap();
        assert_eq!(p4.current_leg, 1);
        assert!(matches!(p4.alert, Some(RouteAlert::TransferReady { .. })));

        // Final arrival at C marks completed.
        let p5 = evaluate_tracked(3000, 0, 0, &legs, 1, &[], p4.notified_mask).unwrap();
        assert!(p5.completed);
        assert!(matches!(p5.alert, Some(RouteAlert::JourneyComplete { .. })));
    }
}
