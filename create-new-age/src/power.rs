//! Energy, by upstream's rules: carbon brushes collect from the generator coils in line with them
//! and give it to the blocks they touch; connectors hold none, but carry it over their wires from
//! blocks they pull from, or are given it by, to the blocks other connectors sit on.

use crate::engine::{DIRECTIONS, MachineKind, NewAgeWorld, SU_TO_ENERGY, offset};
use crate::create_kinetics::opposite;
use mod_api::Direction;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

type Pos = [i32; 3];

/// `maxCoils`: how many coils one block of brushes collects from.
const MAX_COILS: u32 = 8;
/// `maxPathfindingDepth`: how many wires energy goes over.
const MAX_WIRES: u32 = 24;

/// Another mod's block a connector sits on or brushes touch: what it would give and take now,
/// and what it is to be given (+) or drawn (-).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Foreign {
    pub side: Direction,
    pub supply: u64,
    pub room: u64,
    pub moved: i64,
}

/// What came of a tick, for the level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PowerEvent {
    /// A motor turns at another speed, or with another stress capacity (SU).
    Motor(Pos, i32, f32),
    /// The light a street light gives.
    Light(Pos, u8),
}

/// The wires as one tick sees them: what each may still carry.
struct Wires {
    joined: HashMap<Pos, Vec<(Pos, usize)>>,
    left: Vec<u64>,
    /// The shortest way between two ends, which alone is used (`findConductiblePath`).
    ways: HashMap<(Pos, Pos), Option<Vec<usize>>>,
}

impl Wires {
    fn new(world: &NewAgeWorld) -> Self {
        let mut joined: HashMap<Pos, Vec<(Pos, usize)>> = HashMap::new();
        for (i, link) in world.links.iter().enumerate() {
            let live = |p: &Pos| world.nodes.get(p).is_some_and(|n| n.loaded && n.kind.is_wired());
            if live(&link.a) && live(&link.b) {
                joined.entry(link.a).or_default().push((link.b, i));
                joined.entry(link.b).or_default().push((link.a, i));
            }
        }
        let left = world.links.iter().map(|l| l.tier.max_transfer_fe()).collect();
        Self { joined, left, ways: HashMap::new() }
    }

    /// Everything `from` is joined to, itself included, in order.
    fn network(&self, from: Pos) -> BTreeSet<Pos> {
        let mut seen = BTreeSet::from([from]);
        let mut open = vec![from];
        while let Some(at) = open.pop() {
            for (next, _) in self.joined.get(&at).into_iter().flatten() {
                if seen.insert(*next) {
                    open.push(*next);
                }
            }
        }
        seen
    }

    fn way(&mut self, a: Pos, b: Pos) -> Option<Vec<usize>> {
        let key = (a.min(b), a.max(b));
        if let Some(known) = self.ways.get(&key) {
            return known.clone();
        }
        let mut came: HashMap<Pos, (Pos, usize, u32)> = HashMap::new();
        let mut open = VecDeque::from([(a, 0)]);
        while let Some((at, depth)) = open.pop_front() {
            if at == b || depth == MAX_WIRES {
                continue;
            }
            for &(next, wire) in self.joined.get(&at).into_iter().flatten() {
                if next != a && !came.contains_key(&next) {
                    came.insert(next, (at, wire, depth + 1));
                    open.push_back((next, depth + 1));
                }
            }
        }
        let way = came.contains_key(&b).then(|| {
            let mut wires = Vec::new();
            let mut at = b;
            while at != a {
                let (before, wire, _) = came[&at];
                wires.push(wire);
                at = before;
            }
            wires
        });
        self.ways.insert(key, way.clone());
        way
    }

    /// What the way between two ends can still carry this tick.
    fn carries(&mut self, a: Pos, b: Pos) -> u64 {
        let way = self.way(a, b);
        way.and_then(|way| way.iter().map(|i| self.left[*i]).min()).unwrap_or(0)
    }

    fn carry(&mut self, a: Pos, b: Pos, fe: u64) {
        for i in self.way(a, b).unwrap_or_default() {
            self.left[i] -= fe;
        }
    }
}

impl NewAgeWorld {
    /// The other mods' blocks energy may go to or come from, with the side it goes through:
    /// those connectors sit on and brushes touch.
    pub fn foreign_sites(&self) -> BTreeMap<Pos, Direction> {
        let mut sites = BTreeMap::new();
        for (&pos, node) in self.nodes.iter().filter(|(_, n)| n.loaded) {
            let mut look = |dir: Direction| {
                let on = offset(pos, dir);
                if !self.nodes.contains_key(&on) {
                    sites.insert(on, opposite(dir));
                }
            };
            match (node.kind, node.facing) {
                (MachineKind::ElectricalConnector, Some(facing)) => look(opposite(facing)),
                (MachineKind::CarbonBrushes, _) => DIRECTIONS.into_iter().for_each(look),
                _ => {}
            }
        }
        sites
    }

    /// One tick of energy.
    pub fn power_tick(&mut self) -> Vec<PowerEvent> {
        let mut wires = Wires::new(self);
        let mut places: Vec<Pos> = self.nodes.keys().copied().collect();
        places.sort_unstable();
        places.retain(|p| self.nodes[p].loaded);

        for pos in &places {
            if self.nodes[pos].kind == MachineKind::CarbonBrushes {
                self.brush(*pos, &mut wires);
            }
        }
        for &pos in &places {
            let node = &self.nodes[&pos];
            if node.kind != MachineKind::ElectricalConnector {
                continue;
            }
            // What another mod's block pushed into the connector goes on over its wires.
            let given = node.stored_fe;
            if given > 0 {
                let sent = self.send(pos, given, &mut wires);
                self.nodes.get_mut(&pos).expect("it is there").stored_fe -= sent;
            }
            let node = &self.nodes[&pos];
            if node.pulls
                && let Some(facing) = node.facing
            {
                let from = offset(pos, opposite(facing));
                let sent = self.send(pos, self.supply(from), &mut wires);
                self.draw(from, sent);
            }
        }

        let mut events = Vec::new();
        for pos in places {
            let node = self.nodes.get_mut(&pos).expect("it is there");
            if let Some((most_rpm, total)) = node.kind.motor_spec() {
                let needs = motor_needs(total * node.ext_mult);
                node.used = if node.signal == node.wants_signal { node.stored_fe.min(needs) } else { 0 };
                node.stored_fe -= node.used;
                let (turns, stress) = if node.used > 0 {
                    let share = node.used as f32 / needs as f32;
                    let rpm = node.target_rpm.clamp(-most_rpm, most_rpm);
                    (rpm, (total * node.ext_mult * share).ceil())
                } else {
                    (0, 0.0)
                };
                if (turns, stress) != (node.turns, node.stress) {
                    (node.turns, node.stress) = (turns, stress);
                    events.push(PowerEvent::Motor(pos, turns, stress));
                }
            } else if node.kind == MachineKind::StreetLight {
                let used = node.stored_fe.min(u64::from(node.desired_light));
                node.stored_fe -= used;
                let light = if used > 0 { node.desired_light } else { 0 };
                events.push(PowerEvent::Light(pos, light));
            }
        }
        events
    }

    /// Collects from the coils in line with the brushes, each way, and gives it to the blocks
    /// around them.
    fn brush(&mut self, pos: Pos, wires: &mut Wires) {
        let Some(facing) = self.nodes[&pos].facing else {
            return;
        };
        let mut left = MAX_COILS;
        let mut made = 0;
        for dir in [facing, opposite(facing)] {
            let mut next = offset(pos, dir);
            while left > 0
                && let Some(coil) = self.nodes.get_mut(&next)
                && coil.loaded
                && coil.kind == MachineKind::GeneratorCoil
                && coil.axis == Some(crate::engine::axis_of(dir))
            {
                made += std::mem::take(&mut coil.makes);
                left -= 1;
                next = offset(next, dir);
            }
        }
        let node = self.nodes.get_mut(&pos).expect("it is there");
        // They hold twenty times what they gave last.
        let room = (node.makes * 20).saturating_sub(node.stored_fe);
        node.stored_fe += made.min(room);
        node.makes = made;
        for dir in DIRECTIONS {
            let on = offset(pos, dir);
            let held = self.nodes[&pos].stored_fe;
            if held == 0 {
                break;
            }
            let given = if self
                .nodes
                .get(&on)
                .is_some_and(|n| n.loaded && n.kind == MachineKind::ElectricalConnector)
            {
                self.send(on, held, wires)
            } else {
                self.give(on, held)
            };
            self.nodes.get_mut(&pos).expect("it is there").stored_fe -= given;
        }
    }

    /// What the block at `on` can give.
    fn supply(&self, on: Pos) -> u64 {
        match self.nodes.get(&on) {
            Some(node) if node.loaded && node.kind.gives() => node.stored_fe,
            Some(_) => 0,
            None => self.foreign.get(&on).map_or(0, |f| f.supply),
        }
    }

    fn draw(&mut self, on: Pos, fe: u64) {
        if let Some(node) = self.nodes.get_mut(&on) {
            node.stored_fe = node.stored_fe.saturating_sub(fe);
        } else if let Some(other) = self.foreign.get_mut(&on) {
            other.supply = other.supply.saturating_sub(fe);
            other.moved -= fe as i64;
        }
    }

    /// Gives the block at `on` up to `fe`; returns what it took.
    fn give(&mut self, on: Pos, fe: u64) -> u64 {
        if let Some(node) = self.nodes.get_mut(&on) {
            if !node.loaded || !node.kind.takes() {
                return 0;
            }
            let taken = node.capacity().saturating_sub(node.stored_fe).min(fe);
            node.stored_fe += taken;
            taken
        } else if let Some(other) = self.foreign.get_mut(&on) {
            let taken = other.room.min(fe);
            other.room -= taken;
            other.moved += taken as i64;
            taken
        } else {
            0
        }
    }

    /// Where a wired block of the network puts energy: a street light has its own, a connector
    /// gives it to the block it sits on, unless that is a connector or street light itself.
    fn outlet(&self, pos: Pos) -> Option<Pos> {
        let node = self.nodes.get(&pos)?;
        if node.kind == MachineKind::StreetLight {
            return Some(pos);
        }
        let on = offset(pos, opposite(node.facing?));
        match self.nodes.get(&on) {
            Some(n) => (n.loaded && n.kind.takes() && !n.kind.is_wired()).then_some(on),
            None => self.foreign.contains_key(&on).then_some(on),
        }
    }

    /// Sends up to `fe` from a connector to the others of its network, in even shares while they
    /// take any (`ElectricalNetwork.insert`). Returns what arrived.
    fn send(&mut self, from: Pos, fe: u64, wires: &mut Wires) -> u64 {
        if fe == 0 {
            return 0;
        }
        let ends: Vec<(Pos, Pos)> = wires
            .network(from)
            .into_iter()
            .filter_map(|p| Some((p, self.outlet(p)?)))
            .collect();
        if ends.is_empty() {
            return 0;
        }
        let share = fe.div_ceil(ends.len() as u64);
        let mut sent = 0;
        loop {
            let before = sent;
            for &(end, on) in ends.iter().filter(|(end, _)| *end != from) {
                let most = share.min(fe - sent).min(wires.carries(from, end));
                let taken = self.give(on, most);
                wires.carry(from, end, taken);
                sent += taken;
            }
            if sent == before || sent == fe {
                return sent;
            }
        }
    }
}

/// What a motor of `stress` SU uses, a tick.
pub fn motor_needs(stress: f32) -> u64 {
    (f64::from(stress) * SU_TO_ENERGY).ceil().max(1.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{WireTier, axis_of};

    fn put(w: &mut NewAgeWorld, pos: Pos, kind: MachineKind, facing: Direction) {
        let node = w.ensure(pos, kind);
        node.facing = Some(facing);
        node.axis = Some(axis_of(facing));
        node.loaded = true;
    }

    fn stored(w: &NewAgeWorld, pos: Pos) -> u64 {
        w.nodes[&pos].stored_fe
    }

    /// A basic energiser holding `fe`, with a pulling connector on it, wired to another connector
    /// `far` on `to`.
    fn line(fe: u64, tier: WireTier, to: MachineKind) -> NewAgeWorld {
        let mut w = NewAgeWorld::default();
        put(&mut w, [0, 0, 0], MachineKind::ReinforcedEnergiser, Direction::North);
        put(&mut w, [0, 1, 0], MachineKind::ElectricalConnector, Direction::Up);
        put(&mut w, [9, 0, 0], to, Direction::North);
        put(&mut w, [9, 1, 0], MachineKind::ElectricalConnector, Direction::Up);
        w.nodes.get_mut(&[0, 0, 0]).unwrap().stored_fe = fe;
        w.nodes.get_mut(&[0, 1, 0]).unwrap().pulls = true;
        w.connect([0, 1, 0], [9, 1, 0], tier).unwrap();
        w
    }

    #[test]
    fn a_pulling_connector_moves_energy_as_fast_as_its_wire_carries() {
        for (tier, rate) in [(WireTier::Copper, 1_024), (WireTier::OverchargedDiamond, 8_192)] {
            let mut w = line(50_000, tier, MachineKind::AdvancedEnergiser);
            w.power_tick();
            assert_eq!(stored(&w, [9, 0, 0]), rate, "{tier:?}");
            assert_eq!(stored(&w, [0, 0, 0]), 50_000 - rate);
            assert_eq!(stored(&w, [9, 1, 0]), 0, "connectors hold none");
        }
    }

    #[test]
    fn an_inert_connector_only_gives() {
        let mut w = line(50_000, WireTier::Copper, MachineKind::AdvancedEnergiser);
        w.nodes.get_mut(&[0, 1, 0]).unwrap().pulls = false;
        w.power_tick();
        assert_eq!(stored(&w, [0, 0, 0]), 50_000);
        // Pulling at the other end brings it back.
        w.nodes.get_mut(&[9, 0, 0]).unwrap().stored_fe = 500;
        w.nodes.get_mut(&[9, 1, 0]).unwrap().pulls = true;
        w.power_tick();
        assert_eq!((stored(&w, [0, 0, 0]), stored(&w, [9, 0, 0])), (50_500, 0));
    }

    #[test]
    fn nothing_is_lost_when_the_other_end_is_full() {
        let mut w = line(50_000, WireTier::Copper, MachineKind::BasicEnergiser);
        w.nodes.get_mut(&[9, 0, 0]).unwrap().stored_fe = 9_900;
        w.power_tick();
        assert_eq!((stored(&w, [0, 0, 0]), stored(&w, [9, 0, 0])), (49_900, 10_000));
    }

    #[test]
    fn machines_that_touch_dont_pass_energy_on() {
        let mut w = NewAgeWorld::default();
        put(&mut w, [0, 0, 0], MachineKind::BasicEnergiser, Direction::North);
        put(&mut w, [1, 0, 0], MachineKind::BasicMotor, Direction::North);
        w.nodes.get_mut(&[0, 0, 0]).unwrap().stored_fe = 1_000;
        w.power_tick();
        assert_eq!(stored(&w, [1, 0, 0]), 0);
    }

    #[test]
    fn a_wire_shared_by_two_ends_carries_no_more_than_it_can() {
        let mut w = line(50_000, WireTier::Copper, MachineKind::AdvancedEnergiser);
        put(&mut w, [9, 0, 5], MachineKind::AdvancedEnergiser, Direction::North);
        put(&mut w, [9, 1, 5], MachineKind::ElectricalConnector, Direction::Up);
        w.connect([9, 1, 0], [9, 1, 5], WireTier::OverchargedDiamond).unwrap();
        w.power_tick();
        assert_eq!(stored(&w, [9, 0, 0]) + stored(&w, [9, 0, 5]), 1_024);
        assert_eq!(stored(&w, [0, 0, 0]), 50_000 - 1_024);
    }

    #[test]
    fn a_street_light_hangs_on_a_wire_and_uses_its_level() {
        let mut w = line(50_000, WireTier::Copper, MachineKind::AdvancedEnergiser);
        put(&mut w, [0, 1, 6], MachineKind::StreetLight, Direction::North);
        w.connect([0, 1, 0], [0, 1, 6], WireTier::Copper).unwrap();
        let light = |w: &mut NewAgeWorld| w.power_tick();
        assert_eq!(light(&mut w), [PowerEvent::Light([0, 1, 6], 15)]);
        assert_eq!(stored(&w, [0, 1, 6]), 1_024 - 15);
        w.nodes.get_mut(&[0, 1, 0]).unwrap().pulls = false;
        w.nodes.get_mut(&[0, 1, 6]).unwrap().stored_fe = 4;
        w.nodes.get_mut(&[0, 1, 6]).unwrap().desired_light = 7;
        assert_eq!(light(&mut w), [PowerEvent::Light([0, 1, 6], 7)]);
        assert_eq!(light(&mut w), [PowerEvent::Light([0, 1, 6], 0)]);
    }

    #[test]
    fn brushes_collect_from_eight_coils_in_line_and_give_to_what_they_touch() {
        let mut w = NewAgeWorld::default();
        put(&mut w, [0, 0, 0], MachineKind::CarbonBrushes, Direction::East);
        for x in 1..=10 {
            put(&mut w, [x, 0, 0], MachineKind::GeneratorCoil, Direction::East);
        }
        // Beside it, and turned: neither is in line.
        put(&mut w, [0, 0, 1], MachineKind::GeneratorCoil, Direction::East);
        put(&mut w, [-1, 0, 0], MachineKind::GeneratorCoil, Direction::Up);
        put(&mut w, [0, 1, 0], MachineKind::ReinforcedMotor, Direction::North);
        w.nodes.get_mut(&[0, 1, 0]).unwrap().signal = true;
        for _ in 0..2 {
            for node in w.nodes.values_mut().filter(|n| n.kind == MachineKind::GeneratorCoil) {
                node.makes = 100;
            }
            w.power_tick();
        }
        assert_eq!(w.nodes[&[0, 0, 0]].makes, 800);
        // The first tick's went nowhere: they had room for none yet, as upstream's.
        assert_eq!(stored(&w, [0, 1, 0]), 800);
    }

    #[test]
    fn another_mods_block_is_given_and_drawn_only_what_it_said() {
        let mut w = NewAgeWorld::default();
        put(&mut w, [0, 1, 0], MachineKind::ElectricalConnector, Direction::Up);
        put(&mut w, [5, 1, 0], MachineKind::ElectricalConnector, Direction::Up);
        w.nodes.get_mut(&[0, 1, 0]).unwrap().pulls = true;
        w.connect([0, 1, 0], [5, 1, 0], WireTier::Copper).unwrap();
        let sites = w.foreign_sites();
        assert_eq!(sites, [([0, 0, 0], Direction::Up), ([5, 0, 0], Direction::Up)].into());
        let other = |supply, room| Foreign { side: Direction::Up, supply, room, moved: 0 };
        w.foreign = [([0, 0, 0], other(700, 0)), ([5, 0, 0], other(0, 300))].into();
        w.power_tick();
        assert_eq!((w.foreign[&[0, 0, 0]].moved, w.foreign[&[5, 0, 0]].moved), (-300, 300));
    }

    #[test]
    fn a_motor_runs_weaker_on_too_little_and_stops_by_redstone() {
        let mut w = NewAgeWorld::default();
        let at = [0, 0, 0];
        put(&mut w, at, MachineKind::BasicMotor, Direction::North);
        let set = |w: &mut NewAgeWorld, fe, signal| {
            let node = w.nodes.get_mut(&at).unwrap();
            (node.stored_fe, node.signal) = (fe, signal);
        };
        set(&mut w, 100, false);
        assert_eq!(w.power_tick(), [PowerEvent::Motor(at, 16, 512.0)]);
        assert_eq!(stored(&w, at), 85);
        assert_eq!(w.power_tick(), [], "nothing changed");
        set(&mut w, 5, false);
        assert_eq!(w.power_tick(), [PowerEvent::Motor(at, 16, 171.0)]);
        set(&mut w, 100, true);
        assert_eq!(w.power_tick(), [PowerEvent::Motor(at, 0, 0.0)]);
        // The wrench turns that round.
        w.nodes.get_mut(&at).unwrap().wants_signal = true;
        assert_eq!(w.power_tick(), [PowerEvent::Motor(at, 16, 512.0)]);
        // An extension at twice the stress costs twice as much and holds more.
        let node = w.nodes.get_mut(&at).unwrap();
        (node.ext_mult, node.extra_energy_cap, node.stored_fe) = (2.0, 64_000, 1_000);
        assert_eq!(w.power_tick(), [PowerEvent::Motor(at, 16, 1_024.0)]);
        assert_eq!((stored(&w, at), w.nodes[&at].capacity()), (970, 80_000));
    }
}
