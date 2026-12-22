//! Heat (`HeatBlockEntity` and the blocks that hold it) and the reactor's rods, by upstream's
//! rules: once a second a block shares its heat evenly with those it touches, each at its own
//! moment.

use crate::engine::{DIRECTIONS, MachineKind, NewAgeWorld, offset};
use mod_api::Direction;
use std::collections::BTreeMap;

type Pos = [i32; 3];

/// What a block may hold before it overheats (`maxHeat`), and a rod.
pub const MAX_HEAT: f32 = 10_000.0;
pub const MAX_ROD_HEAT: f32 = 26_000.0;
/// Where a rod starts to cool itself.
const ROD_SELF_COOLING: f32 = 16_000.0;
/// `ReactorRodHeat` and `ReactorRodHeatLoss`, a tick.
const ROD_HEAT: f32 = 30.0;
const ROD_HEAT_LOSS: f32 = 25.0;
/// What a rod holds in fuel (`MAX_FUEL`), and what one nuclear fuel gives
/// (`#create_new_age:nuclear/energy_28800`).
pub const MAX_ROD_FUEL: i32 = 172_800;
pub const FUEL_ENERGY: i32 = 28_800;
/// `maxRodsInDirection`.
const MAX_RODS: usize = 32;
/// The heats a heater needs for each blaze it shows, a second.
pub const HEATER_TIERS: [(f32, &str); 4] =
    [(50.0, "smouldering"), (100.0, "fading"), (400.0, "kindled"), (500.0, "seething")];
/// The heats a Stirling engine needs, and the speed it turns at.
pub const ENGINE_TIERS: [(f32, i32); 2] = [(50.0, 16), (100.0, 32)];

/// What came of a tick, for the level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum HeatEvent {
    /// Overheated: it melts.
    Lava(Pos),
    /// An overheated rod.
    Explode(Pos),
    /// The blaze a heater shows.
    Heater(Pos, &'static str),
    /// Whether a rod works.
    Rod(Pos, bool),
    /// A Stirling engine's speed changed.
    Engine(Pos, i32),
    /// Fuel an acceptor took from its slot.
    Fuel(Pos, u32),
}

/// What the level told about the blocks whose moment it is.
#[derive(Debug, Default)]
pub struct Surroundings {
    /// A boiler's heat from the block under a pipe (`BoilerHeater.findHeat`), negative for none.
    pub below: BTreeMap<Pos, f32>,
    /// The sky light a solar plate gets, less twice how dark it is.
    pub light: BTreeMap<Pos, f32>,
    /// How much nuclear fuel lies in an acceptor.
    pub fuel: BTreeMap<Pos, u32>,
}

/// Whether a pipe, or another block, looking along `from` into a block of `kind` that faces
/// `facing` finds heat there (`canConnect`).
pub fn connects(kind: MachineKind, facing: Option<Direction>, from: Direction) -> bool {
    match kind {
        MachineKind::Heater | MachineKind::BasicSolarPlate | MachineKind::AdvancedSolarPlate => {
            from != Direction::Down
        }
        MachineKind::StirlingEngine => from == Direction::Up,
        MachineKind::ReactorHeatVent => facing != Some(from),
        kind => kind.is_heat_node(),
    }
}

/// Whether heat may be shared that way (`canAdd`): a pump takes none back at its front.
fn shares(kind: MachineKind, facing: Option<Direction>, from: Direction) -> bool {
    connects(kind, facing, from)
        && (kind != MachineKind::HeatPump
            || facing.is_some_and(|f| crate::create_kinetics::opposite(f) != from))
}

fn most(kind: MachineKind) -> f32 {
    if kind == MachineKind::ReactorRod { MAX_ROD_HEAT } else { MAX_HEAT }
}

/// Each block works at its own moment of a second, so that they don't all at once.
fn moment(pos: Pos, every: i64) -> i64 {
    pos.iter().fold(7_i64, |h, v| h * 31 + i64::from(*v)).rem_euclid(every)
}

impl NewAgeWorld {
    /// The blocks that share or make heat this tick.
    pub fn heat_due(&self, time: i64) -> Vec<(Pos, MachineKind)> {
        let mut due: Vec<(Pos, MachineKind)> = self
            .nodes
            .iter()
            .filter(|(pos, node)| {
                node.loaded
                    && match node.kind {
                        MachineKind::Heater | MachineKind::StirlingEngine => time % 20 == 0,
                        MachineKind::ReactorRod => true,
                        kind if kind.is_heat_node() || kind == MachineKind::ReactorFuelAcceptor => {
                            (time + moment(**pos, 20)) % 20 == 0
                        }
                        _ => false,
                    }
            })
            .map(|(pos, node)| (*pos, node.kind))
            .collect();
        due.sort_unstable_by_key(|(pos, _)| *pos);
        due
    }

    /// Runs the blocks of [`Self::heat_due`].
    pub fn heat_tick(
        &mut self,
        time: i64,
        due: &[(Pos, MachineKind)],
        around: &Surroundings,
    ) -> Vec<HeatEvent> {
        let mut events = Vec::new();
        for &(pos, kind) in due {
            match kind {
                MachineKind::HeatPipe => {
                    let below = around.below.get(&pos).copied().unwrap_or(-1.0);
                    let node = self.at(pos);
                    node.heat = (node.heat - 1.0).max(0.0);
                    node.figure = 0.0;
                    if below >= 0.0 {
                        let most = (2.0 + below.exp2()) * 300.0 - node.heat;
                        node.figure = ((1.0 + below * 3.0) * 6.0).min(most).max(0.0);
                        node.heat += node.figure;
                    }
                    node.figure -= 1.0;
                    self.share(pos, |_| true);
                    self.melt(pos, &mut events);
                }
                MachineKind::HeatPump => self.pump(pos, &mut events),
                MachineKind::BasicSolarPlate | MachineKind::AdvancedSolarPlate => {
                    self.share(pos, |_| true);
                    self.melt(pos, &mut events);
                    let makes = if kind == MachineKind::BasicSolarPlate { 20.0 } else { 60.0 };
                    let light = around.light.get(&pos).copied().unwrap_or(0.0);
                    let node = self.at(pos);
                    let lost = (node.heat - 20.0 * makes).max(0.0);
                    node.figure = (light / 15.0 * makes - lost).max(0.0);
                    node.heat += node.figure;
                }
                MachineKind::Heater => {
                    self.share(pos, |_| true);
                    let node = self.at(pos);
                    let tier = HEATER_TIERS.iter().rev().find(|(needs, _)| node.heat > *needs);
                    if node.heat > MAX_HEAT {
                        // It melts and is put back at once, with nothing in it.
                        node.heat = 0.0;
                    } else if let Some((needs, _)) = tier {
                        node.heat -= needs;
                    }
                    events.push(HeatEvent::Heater(pos, tier.map_or("none", |t| t.1)));
                }
                MachineKind::StirlingEngine => {
                    self.share(pos, |_| true);
                    let node = self.at(pos);
                    let tier = ENGINE_TIERS.iter().rev().find(|(needs, _)| node.heat > *needs);
                    node.heat -= tier.map_or(0.0, |t| t.0);
                    let turns = tier.map_or(0, |t| t.1);
                    if node.turns != turns {
                        node.turns = turns;
                        events.push(HeatEvent::Engine(pos, turns));
                    }
                    self.melt(pos, &mut events);
                }
                MachineKind::ReactorHeatVent => self.vent(pos, &mut events),
                MachineKind::ReactorRod => self.rod(pos, time, &mut events),
                MachineKind::ReactorFuelAcceptor => {
                    let here = around.fuel.get(&pos).copied().unwrap_or(0);
                    let taken = self.load_fuel(pos, here);
                    if taken > 0 {
                        events.push(HeatEvent::Fuel(pos, taken));
                    }
                }
                _ => {}
            }
        }
        events
    }

    fn at(&mut self, pos: Pos) -> &mut crate::engine::MachineNode {
        self.nodes.get_mut(&pos).expect("a block whose moment it is")
    }

    /// Evens out the heat of a block and those around it (`transferAround`), of the kinds asked.
    fn share(&mut self, pos: Pos, with: fn(MachineKind) -> bool) {
        let me = &self.nodes[&pos];
        let (kind, facing) = (me.kind, me.facing);
        let mut group = vec![pos];
        for dir in DIRECTIONS {
            let next = offset(pos, dir);
            let back = crate::create_kinetics::opposite(dir);
            if let Some(other) = self.nodes.get(&next)
                && other.loaded
                && with(other.kind)
                && shares(other.kind, other.facing, dir)
                && (kind == MachineKind::ReactorHeatVent || shares(kind, facing, back))
            {
                group.push(next);
            }
        }
        let total: f32 = group.iter().map(|p| self.nodes[p].heat).sum();
        let each = total / group.len() as f32;
        for p in group {
            self.at(p).heat = each;
        }
    }

    fn melt(&mut self, pos: Pos, events: &mut Vec<HeatEvent>) {
        if self.nodes[&pos].heat > MAX_HEAT {
            events.push(HeatEvent::Lava(pos));
        }
    }

    /// A pump gives all it holds to the block in front of it, and loses a little of what is left.
    fn pump(&mut self, pos: Pos, events: &mut Vec<HeatEvent>) {
        self.at(pos).figure = 0.0;
        let (heat, facing) = (self.nodes[&pos].heat, self.nodes[&pos].facing);
        if let Some(facing) = facing
            && let Some(front) = self.nodes.get_mut(&offset(pos, facing))
            && front.loaded
            && shares(front.kind, front.facing, facing)
        {
            let given = heat.min(most(front.kind) - front.heat);
            front.heat += given;
            let node = self.at(pos);
            node.figure = given;
            node.heat = (heat - given - 4.0).max(0.0);
        }
        self.melt(pos, events);
    }

    /// The rods in a line from `pos`, each way.
    fn rods(&self, pos: Pos) -> Vec<Pos> {
        let mut rods = Vec::new();
        for dir in DIRECTIONS {
            let mut next = offset(pos, dir);
            for _ in 0..MAX_RODS {
                if !self
                    .nodes
                    .get(&next)
                    .is_some_and(|n| n.loaded && n.kind == MachineKind::ReactorRod)
                {
                    break;
                }
                rods.push(next);
                next = offset(next, dir);
            }
        }
        rods
    }

    /// A vent draws the heat of the rods in line with it.
    fn vent(&mut self, pos: Pos, events: &mut Vec<HeatEvent>) {
        self.melt(pos, events);
        self.at(pos).figure = 0.0;
        self.share(pos, |kind| kind != MachineKind::ReactorRod);
        for rod in self.rods(pos) {
            let drawn = self.nodes[&rod].heat.min(MAX_HEAT - self.nodes[&pos].heat);
            if drawn <= 0.0 {
                break;
            }
            self.at(rod).heat -= drawn;
            let node = self.at(pos);
            node.heat += drawn;
            node.figure += drawn;
        }
    }

    fn rod(&mut self, pos: Pos, time: i64, events: &mut Vec<HeatEvent>) {
        let node = self.at(pos);
        let mut makes = if node.fuel > 0 { ROD_HEAT } else { 0.0 };
        if node.heat > ROD_SELF_COOLING {
            makes -= ROD_HEAT_LOSS;
            if node.heat > MAX_ROD_HEAT && node.working {
                events.push(HeatEvent::Explode(pos));
            }
        }
        node.figure = makes * 20.0;
        let works = node.fuel > 0;
        if works {
            node.fuel -= 1;
            node.heat += makes;
        }
        if node.working != works {
            node.working = works;
            events.push(HeatEvent::Rod(pos, works));
        }
        if (time + moment(pos, 41)) % 41 == 0 {
            self.share(pos, |kind| kind == MachineKind::ReactorRod);
        }
    }

    /// Spreads the fuel of the rods in line with an acceptor evenly, with what fits of `here`
    /// nuclear fuel. Returns how many it took.
    fn load_fuel(&mut self, pos: Pos, here: u32) -> u32 {
        let rods = self.rods(pos);
        if rods.is_empty() {
            return 0;
        }
        let count = rods.len() as i32;
        let had: i32 = rods.iter().map(|p| self.nodes[p].fuel).sum();
        let taken = ((MAX_ROD_FUEL * count - had).max(0) / FUEL_ENERGY).min(here as i32);
        for p in rods {
            self.at(p).fuel = (had + taken * FUEL_ENERGY) / count;
        }
        taken as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world(blocks: &[(Pos, MachineKind, Option<Direction>)]) -> NewAgeWorld {
        let mut world = NewAgeWorld::default();
        for &(pos, kind, facing) in blocks {
            let node = world.ensure(pos, kind);
            node.facing = facing;
            node.loaded = true;
        }
        world
    }

    /// Runs `ticks`, with the same surroundings, and gives what happened.
    fn run(world: &mut NewAgeWorld, ticks: i64, around: &Surroundings) -> Vec<HeatEvent> {
        (0..ticks)
            .flat_map(|time| {
                let due = world.heat_due(time);
                world.heat_tick(time, &due, around)
            })
            .collect()
    }

    fn heat(world: &NewAgeWorld, pos: Pos) -> f32 {
        world.nodes[&pos].heat
    }

    #[test]
    fn a_pipe_over_a_boilers_heat_warms_up_to_what_that_heat_allows() {
        // Passive heat gives 6 a second up to 900, a burner's 24 up to 1200.
        for (below, first, most) in [(0.0, 6.0, 900.0), (1.0, 24.0, 1_200.0), (2.0, 42.0, 1_800.0)] {
            let mut w = world(&[([0, 0, 0], MachineKind::HeatPipe, None)]);
            let around = Surroundings { below: [([0, 0, 0], below)].into(), ..Default::default() };
            run(&mut w, 20, &around);
            assert_eq!(heat(&w, [0, 0, 0]), first, "heat {below}");
            assert_eq!(w.nodes[&[0, 0, 0]].figure, first - 1.0, "less what it loses");
            run(&mut w, 20 * 400, &around);
            assert_eq!(heat(&w, [0, 0, 0]), most, "heat {below}");
        }
        // With no heat under it, it cools by one a second.
        let mut w = world(&[([0, 0, 0], MachineKind::HeatPipe, None)]);
        w.at([0, 0, 0]).heat = 3.0;
        run(&mut w, 40, &Surroundings::default());
        assert_eq!(heat(&w, [0, 0, 0]), 1.0);
    }

    #[test]
    fn a_plate_makes_heat_by_its_light_and_none_past_what_it_can_hold() {
        let at = [0, 0, 0];
        for (kind, makes) in
            [(MachineKind::BasicSolarPlate, 20.0), (MachineKind::AdvancedSolarPlate, 60.0)]
        {
            let mut w = world(&[(at, kind, None)]);
            let sun = Surroundings { light: [(at, 15.0)].into(), ..Default::default() };
            run(&mut w, 20, &sun);
            assert_eq!(heat(&w, at), makes);
            run(&mut w, 20 * 100, &sun);
            assert_eq!(heat(&w, at), 21.0 * makes);
            // At night and under a roof there is none.
            let dark = Surroundings { light: [(at, -7.0)].into(), ..Default::default() };
            run(&mut w, 20, &dark);
            assert_eq!(w.nodes[&at].figure, 0.0);
        }
    }

    #[test]
    fn a_heater_burns_its_tiers_heat_each_second_and_shows_it() {
        let at = [0, 0, 0];
        for (held, blaze, left) in [
            (50.0, "none", 50.0),
            (51.0, "smouldering", 1.0),
            (150.0, "fading", 50.0),
            (450.0, "kindled", 50.0),
            (900.0, "seething", 400.0),
        ] {
            let mut w = world(&[(at, MachineKind::Heater, None)]);
            w.at(at).heat = held;
            let shown = run(&mut w, 1, &Surroundings::default());
            assert_eq!(shown, [HeatEvent::Heater(at, blaze)]);
            assert_eq!(heat(&w, at), left);
        }
    }

    #[test]
    fn a_stirling_engine_takes_heat_from_below_only() {
        let at = [0, 1, 0];
        let mut w = world(&[
            (at, MachineKind::StirlingEngine, None),
            ([0, 0, 0], MachineKind::HeatPipe, None),
            ([1, 1, 0], MachineKind::HeatPipe, None),
        ]);
        w.at([0, 0, 0]).heat = 240.0;
        w.at([1, 1, 0]).heat = 5_000.0;
        let due = w.heat_due(0);
        let engine: Vec<_> = due.into_iter().filter(|(p, _)| *p == at).collect();
        let events = w.heat_tick(0, &engine, &Surroundings::default());
        assert_eq!(events, [HeatEvent::Engine(at, 32)]);
        assert_eq!((heat(&w, at), heat(&w, [0, 0, 0])), (20.0, 120.0));
        assert_eq!(heat(&w, [1, 1, 0]), 5_000.0);
        // Not enough left: it stops.
        w.at([0, 0, 0]).heat = 0.0;
        let events = w.heat_tick(20, &engine, &Surroundings::default());
        assert_eq!(events, [HeatEvent::Engine(at, 0)]);
    }

    #[test]
    fn a_pump_moves_heat_forward_and_never_back() {
        let (behind, pump, front) = ([0, 0, 0], [1, 0, 0], [2, 0, 0]);
        let mut w = world(&[
            (behind, MachineKind::HeatPipe, None),
            (pump, MachineKind::HeatPump, Some(Direction::East)),
            (front, MachineKind::HeatPipe, None),
        ]);
        w.at(behind).heat = 1_000.0;
        run(&mut w, 20 * 60, &Surroundings::default());
        assert!(heat(&w, front) > 700.0, "{}", heat(&w, front));
        assert!(heat(&w, behind) < 1.0);

        // Upstream's pipes don't draw from the pump's front either.
        w.at(front).heat = 5_000.0;
        run(&mut w, 20 * 10, &Surroundings::default());
        assert!(heat(&w, behind) < 1.0 && heat(&w, pump) < 1.0);
    }

    #[test]
    fn what_overheats_melts() {
        let at = [0, 0, 0];
        for kind in [MachineKind::HeatPipe, MachineKind::HeatPump, MachineKind::ReactorHeatVent] {
            let mut w = world(&[(at, kind, Some(Direction::Up))]);
            w.at(at).heat = 10_002.0;
            assert_eq!(run(&mut w, 20, &Surroundings::default()), [HeatEvent::Lava(at)], "{kind:?}");
        }
        // Upstream sets lava and then the heater again: it stands there cold.
        let mut w = world(&[(at, MachineKind::Heater, None)]);
        w.at(at).heat = 10_002.0;
        let shown = run(&mut w, 1, &Surroundings::default());
        assert_eq!(shown, [HeatEvent::Heater(at, "seething")]);
        assert_eq!(heat(&w, at), 0.0);
    }

    #[test]
    fn fuel_spreads_over_the_rods_in_line_and_a_vent_draws_their_heat() {
        let acceptor = [0, 5, 0];
        let rods = [[0, 4, 0], [0, 3, 0], [0, 2, 0]];
        let vent = [0, 1, 0];
        let mut w = world(&[
            (acceptor, MachineKind::ReactorFuelAcceptor, Some(Direction::Up)),
            (rods[0], MachineKind::ReactorRod, None),
            (rods[1], MachineKind::ReactorRod, None),
            (rods[2], MachineKind::ReactorRod, None),
            (vent, MachineKind::ReactorHeatVent, Some(Direction::Down)),
            // Out of line: it gets nothing.
            ([1, 4, 0], MachineKind::ReactorRod, None),
        ]);
        assert_eq!(w.load_fuel(acceptor, 2), 2);
        assert_eq!(rods.map(|p| w.nodes[&p].fuel), [19_200; 3]);
        assert_eq!(w.nodes[&[1, 4, 0]].fuel, 0);
        // Full rods take no more: 3 rods hold 18 fuel.
        assert_eq!(w.load_fuel(acceptor, 64), 16);
        assert_eq!(w.load_fuel(acceptor, 64), 0);
        assert_eq!(w.nodes[&rods[0]].fuel, MAX_ROD_FUEL);

        let events = run(&mut w, 100, &Surroundings::default());
        for p in rods {
            assert!(events.contains(&HeatEvent::Rod(p, true)));
        }
        let made: f32 = 100.0 * 3.0 * ROD_HEAT;
        let held: f32 = w.nodes.values().map(|n| n.heat).sum();
        assert!((held - made).abs() < 1.0, "{held}");
        assert!(heat(&w, vent) > made / 2.0);
    }

    #[test]
    fn a_rod_cools_itself_when_hot_and_blows_up_past_its_most() {
        let at = [0, 0, 0];
        let mut w = world(&[(at, MachineKind::ReactorRod, None)]);
        w.at(at).fuel = MAX_ROD_FUEL;
        w.at(at).heat = 16_001.0;
        run(&mut w, 1, &Surroundings::default());
        assert_eq!(heat(&w, at), 16_006.0);
        assert_eq!(w.nodes[&at].figure, 100.0);
        w.at(at).heat = 26_001.0;
        assert!(run(&mut w, 1, &Surroundings::default()).contains(&HeatEvent::Explode(at)));
        // Out of fuel it goes out, and holds its heat.
        let mut w = world(&[(at, MachineKind::ReactorRod, None)]);
        w.at(at).fuel = 2;
        let events = run(&mut w, 5, &Surroundings::default());
        assert_eq!(events, [HeatEvent::Rod(at, true), HeatEvent::Rod(at, false)]);
        assert_eq!(heat(&w, at), 60.0);
    }

    #[test]
    fn pipes_join_the_sides_that_take_heat() {
        use Direction::{Down, East, Up};
        let joins = |kind, facing, from| connects(kind, facing, from);
        assert!(!joins(MachineKind::Heater, None, Down), "a boiler goes on top");
        assert!(joins(MachineKind::Heater, None, Up));
        assert!(joins(MachineKind::StirlingEngine, None, Up));
        assert!(!joins(MachineKind::StirlingEngine, None, East));
        assert!(!joins(MachineKind::ReactorHeatVent, Some(East), East));
        assert!(joins(MachineKind::HeatPump, Some(East), East));
        assert!(joins(MachineKind::ReactorRod, None, East));
        assert!(!joins(MachineKind::StreetLight, None, East));
    }

    #[test]
    fn blocks_in_chunks_that_arent_loaded_stand_still() {
        let mut w = world(&[([0, 0, 0], MachineKind::ReactorRod, None)]);
        w.at([0, 0, 0]).fuel = 100;
        w.at([0, 0, 0]).loaded = false;
        assert!(run(&mut w, 50, &Surroundings::default()).is_empty());
        assert_eq!(w.nodes[&[0, 0, 0]].fuel, 100);
    }
}
