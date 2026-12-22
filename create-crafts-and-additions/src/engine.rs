//! Pure Rust rules for Create Crafts & Additions (no game types, unit-tested directly).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireKind {
    Copper,
    Gold,
    Electrum,
    Festive,
}

/// Connector transfer mode (`ConnectorMode`), for the block on its `facing`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectorMode {
    /// Joins its wires only.
    #[default]
    None,
    /// Gives the wire network's energy to the block it is on.
    Push,
    /// Takes energy from the block it is on into the wire network.
    Pull,
}

impl ConnectorMode {
    pub fn from_prop(s: &str) -> Self {
        match s {
            "push" => Self::Push,
            "pull" => Self::Pull,
            _ => Self::None,
        }
    }
}

/// Role of a block node in the Crafts & Additions electrical network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    CreativeEnergy,
    Alternator,
    ElectricMotor,
    ServoMotor,
    ElectricPump,
    ModularAccumulator,
    TeslaCoil,
    Connector,
    LargeConnector,
    LightConnector,
    RedstoneRelay,
}

impl WireKind {
    pub fn spool_item(self) -> &'static str {
        match self {
            Self::Copper => "createaddition:copper_spool",
            Self::Gold => "createaddition:gold_spool",
            Self::Electrum => "createaddition:electrum_spool",
            Self::Festive => "createaddition:festive_spool",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Copper => "copper",
            Self::Gold => "gold",
            Self::Electrum => "electrum",
            Self::Festive => "festive",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "copper" | "createaddition:copper_spool" => Some(Self::Copper),
            "gold" | "createaddition:gold_spool" => Some(Self::Gold),
            "electrum" | "createaddition:electrum_spool" => Some(Self::Electrum),
            "festive" | "createaddition:festive_spool" => Some(Self::Festive),
            _ => None,
        }
    }

    /// Representative `0xRRGGBB` color for this wire type.
    pub fn color(self) -> u32 {
        match self {
            Self::Copper => 0xC8_6B_3C,
            Self::Gold => 0xF2_C2_36,
            Self::Electrum => 0xEA_E2_90,
            Self::Festive => 0x2E_9E_4B,
        }
    }

    /// Per-segment `0xRRGGBB` color (cycles festive lights for `Festive` festoon wire).
    pub fn segment_color(self, segment_idx: usize) -> u32 {
        const FESTIVE_PALETTE: [u32; 4] = [0xD9_38_38, 0x2E_9E_4B, 0xF2_C2_36, 0x3B_82_F6];
        match self {
            Self::Festive => FESTIVE_PALETTE[segment_idx % FESTIVE_PALETTE.len()],
            _ => self.color(),
        }
    }
}

impl NodeKind {
    /// A block of this kind, which `from_block_id` reads back.
    pub fn block_id(self) -> &'static str {
        match self {
            Self::CreativeEnergy => "createaddition:creative_energy",
            Self::Alternator => "createaddition:alternator",
            Self::ElectricMotor => "createaddition:electric_motor",
            Self::ServoMotor => "createaddition:servo_motor",
            Self::ElectricPump => "createaddition:electric_pump",
            Self::ModularAccumulator => "createaddition:modular_accumulator",
            Self::TeslaCoil => "createaddition:tesla_coil",
            Self::Connector => "createaddition:connector",
            Self::LargeConnector => "createaddition:large_connector",
            Self::LightConnector => "createaddition:small_light_connector",
            Self::RedstoneRelay => "createaddition:redstone_relay",
        }
    }

    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "createaddition:creative_energy" => Some(Self::CreativeEnergy),
            "createaddition:alternator" => Some(Self::Alternator),
            "createaddition:electric_motor" => Some(Self::ElectricMotor),
            "createaddition:servo_motor" => Some(Self::ServoMotor),
            "createaddition:electric_pump" => Some(Self::ElectricPump),
            "createaddition:modular_accumulator" | "createaddition:accumulator" => {
                Some(Self::ModularAccumulator)
            }
            "createaddition:tesla_coil" => Some(Self::TeslaCoil),
            "createaddition:connector" | "createaddition:connector_old" => Some(Self::Connector),
            "createaddition:large_connector" => Some(Self::LargeConnector),
            "createaddition:small_light_connector" => Some(Self::LightConnector),
            "createaddition:redstone_relay" => Some(Self::RedstoneRelay),
            _ => None,
        }
    }

    pub fn is_wire_endpoint(self) -> bool {
        matches!(
            self,
            Self::Connector | Self::LargeConnector | Self::LightConnector | Self::RedstoneRelay
        )
    }

    pub fn is_connector(self) -> bool {
        matches!(
            self,
            Self::Connector | Self::LargeConnector | Self::LightConnector
        )
    }

    pub fn is_motor(self) -> bool {
        matches!(self, Self::ElectricMotor | Self::ServoMotor)
    }

    pub fn is_energy_buffer(self) -> bool {
        matches!(
            self,
            Self::ModularAccumulator
                | Self::Alternator
                | Self::TeslaCoil
                | Self::ElectricMotor
                | Self::ServoMotor
                | Self::ElectricPump
                | Self::CreativeEnergy
        )
    }

    /// The config defaults: `accumulator_capacity` a block, `generator_capacity`,
    /// `motor_capacity`, `pump_capacity` and `tesla_coil_capacity`.
    pub fn capacity_fe(self) -> u64 {
        match self {
            Self::CreativeEnergy => 100_000_000,
            Self::ModularAccumulator => 2_000_000,
            Self::Alternator | Self::ElectricMotor | Self::ServoMotor | Self::ElectricPump => 5_000,
            Self::TeslaCoil => 40_000,
            _ => 0,
        }
    }

    /// Whether other blocks may take its energy (`canExtract`).
    pub fn gives(self) -> bool {
        matches!(
            self,
            Self::CreativeEnergy | Self::Alternator | Self::ModularAccumulator
        )
    }

    /// How much it takes in a tick from one side (`*_max_input`).
    pub fn max_input_fe(self) -> u64 {
        match self {
            Self::ModularAccumulator
            | Self::ElectricMotor
            | Self::ServoMotor
            | Self::ElectricPump => 5_000,
            Self::TeslaCoil => 10_000,
            _ => 0,
        }
    }

    /// How much a connector moves each way in a tick (`small_connector_max_input`,
    /// `large_connector_max_input` and their outputs).
    pub fn connector_rate_fe(self) -> u64 {
        match self {
            Self::Connector | Self::LightConnector => 1_000,
            Self::LargeConnector => 5_000,
            _ => 0,
        }
    }

    /// The longest wire it takes (`small_connector_wire_length`, `large_connector_wire_length`);
    /// a wire is held to the shorter of its ends'.
    pub fn max_wire_length(self) -> i32 {
        match self {
            Self::LargeConnector => 32,
            _ => 16,
        }
    }

    /// How many wires it takes (`getNodeCount`).
    pub fn wire_slots(self) -> usize {
        match self {
            Self::LargeConnector => 6,
            Self::RedstoneRelay => 8,
            _ => 4,
        }
    }
}

#[derive(Debug, Clone)]
pub struct EnergyNode {
    pub kind: NodeKind,
    pub stored_fe: u64,
    pub last_synced_fe: u64,
    pub generation_fe_per_tick: u64,
    pub enabled: bool,
    pub connector_mode: ConnectorMode,
    /// The way a connector faces: towards the block it is on.
    pub facing: [i32; 3],
    /// The FE its wire network moved last tick, for goggles.
    pub flow_fe: u64,
    /// Target RPM for `ElectricMotor` / `ServoMotor` (-256..=256, default 32).
    pub motor_target_rpm: i32,
    /// `ElectricMotorBlockEntity.active` / `ServoMotorBlockEntity.active`: whether it generates
    /// its target RPM in Create's network.
    pub motor_running: bool,
    /// `ElectricMotorBlock.POWERED`: a redstone signal reaches an Electric Motor, which stops it.
    pub motor_powered: bool,
    /// True after reload/placement until BE NBT and Create kinetic part have been synced.
    pub motor_sync_pending: bool,
    /// A light whose block may not show its state yet.
    pub light_sync_pending: bool,
}

impl EnergyNode {
    pub fn new(kind: NodeKind) -> Self {
        let (stored_fe, generation_fe_per_tick) = match kind {
            NodeKind::CreativeEnergy => (1_000_000, 100_000),
            _ => (0, 0),
        };
        Self {
            kind,
            stored_fe,
            last_synced_fe: stored_fe,
            generation_fe_per_tick,
            // RedstoneRelay only conducts when powered by redstone.
            enabled: kind != NodeKind::RedstoneRelay,
            connector_mode: ConnectorMode::None,
            facing: [0, -1, 0],
            flow_fe: 0,
            motor_target_rpm: 32,
            motor_running: false,
            motor_powered: false,
            motor_sync_pending: kind.is_motor(),
            light_sync_pending: kind == NodeKind::LightConnector,
        }
    }
}

/// Apply an observed external change on the Sunrise `ENERGY` capability buffer without duplicating FE.
/// Internal ticks update the buffer's `"energy"` NBT directly and set `last_synced_fe` to match.
pub fn sync_external_delta(
    stored_fe: u64,
    cap_fe: u64,
    prev_synced_fe: u64,
    current_buffer_fe: u64,
) -> u64 {
    let delta = current_buffer_fe as i64 - prev_synced_fe as i64;
    if delta >= 0 {
        stored_fe.saturating_add(delta as u64).min(cap_fe)
    } else {
        stored_fe.saturating_sub((-delta) as u64)
    }
}

/// `ElectricMotorBlockEntity.getEnergyConsumptionRate`: the FE/t an Electric or Servo Motor takes
/// at `rpm`, `fe_at_max_rpm` (480) per 256 RPM and at least `motor_min_consumption` (8).
pub fn electric_motor_fe_per_tick(rpm: i32) -> u64 {
    if rpm == 0 {
        return 0;
    }
    let rate = f64::from(FE_AT_MAX_RPM) * (f64::from(rpm.unsigned_abs()) / 256.0);
    (rate.max(f64::from(MOTOR_MIN_CONSUMPTION))) as u64
}

/// `fe_at_max_rpm`'s default: the FE/t at 256 RPM.
pub const FE_AT_MAX_RPM: i32 = 480;
/// `motor_min_consumption`'s default.
pub const MOTOR_MIN_CONSUMPTION: i32 = 8;
/// `pump_fe_at_max_rpm`'s default: the FE/t of an Electric Pump at 256 RPM.
const PUMP_FE_AT_MAX_RPM: f64 = 120.0;

/// `ElectricPumpBlockEntity.getEnergyConsumptionRate`: by the RPM, which counts as at least 32.
pub fn pump_fe_per_tick(rpm: i32) -> u64 {
    if rpm == 0 {
        return 0;
    }
    let rpm = f64::from(rpm.unsigned_abs().max(32));
    (PUMP_FE_AT_MAX_RPM * rpm / 256.0).round().max(1.0) as u64
}

/// What a pump at `rpm` moves in a tick, in millibuckets: half its pressure, which is its speed
/// (`FluidNetwork.transferSpeed`), and at least one.
pub fn pump_mb_per_tick(rpm: i32) -> u32 {
    match rpm.unsigned_abs() {
        0 => 0,
        rpm => (rpm / 2).max(1),
    }
}

/// `generator_efficiency`'s default.
pub const ALTERNATOR_EFFICIENCY: f64 = 0.75;
/// `max_stress`'s default (SU at 256 RPM) over 256: the Alternator's impact and the motors'
/// capacity, per RPM (`BlockStressValues` for `createaddition:alternator` and the motors).
pub const ELECTRIC_STRESS_PER_RPM: f32 = 16384.0 / 256.0;
/// `rolling_mill_stress`'s default: the Rolling Mill's impact per RPM.
pub const ROLLING_MILL_STRESS_PER_RPM: f32 = 8.0;

/// `ElectricMotorBlockEntity.getGeneratedSpeed` for a motor facing `facing`: its target `rpm` while
/// it is `running`, signed along its axis (`GeneratingKineticBlockEntity.convertToDirection`).
pub fn motor_generated_rpm(facing: &str, running: bool, rpm: i32) -> f32 {
    if !running || rpm == 0 {
        return 0.0;
    }
    let rpm = rpm as f32;
    match facing {
        "up" | "south" | "east" => rpm,
        _ => -rpm,
    }
}

/// Liquid fuel specs fallback for Liquid Blaze Burner: `(burn_ticks_per_100mb, superheated)`.
pub fn liquid_burner_fuel(fluid_id: &str) -> Option<(u32, bool)> {
    match fluid_id {
        "createaddition:bioethanol"
        | "createdieselgenerators:ethanol"
        | "createdieselgenerators:gasoline"
        | "createdieselgenerators:biodiesel" => Some((480, true)),
        "createdieselgenerators:diesel" => Some((640, true)),
        "createaddition:seed_oil"
        | "createdieselgenerators:plant_oil"
        | "createdieselgenerators:crude_oil"
        | "minecraft:lava" => Some((320, false)),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireLink {
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub kind: WireKind,
}

/// Another mod's energy block a connector is on, as its `ENERGY` capability answered this tick.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Foreign {
    /// What it would give.
    pub supply_fe: u64,
    /// What it would take.
    pub room_fe: u64,
}

/// Per-dimension electrical grid storing nodes and wire links.
#[derive(Debug, Default)]
pub struct EnergyGrid {
    pub nodes: HashMap<[i32; 3], EnergyNode>,
    pub links: Vec<WireLink>,
    /// The foreign block each connector is on, by the connector's position. Set before each tick.
    pub foreign: BTreeMap<[i32; 3], Foreign>,
    /// What the last tick moved into (+) or out of (-) each connector's foreign block.
    pub foreign_moves: BTreeMap<[i32; 3], i64>,
    /// Which accumulator each accumulator block belongs to; rebuilt when a block comes or goes.
    accumulators: Option<Accumulators>,
}

#[derive(Debug, Default)]
struct Accumulators {
    of: HashMap<[i32; 3], usize>,
    blocks: Vec<Vec<[i32; 3]>>,
}

/// A place energy is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pool {
    Machine([i32; 3]),
    Accumulator(usize),
    Foreign([i32; 3]),
}

const SIDES: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

pub fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    SamePosition,
    TooFar { dist_sq: i64, max: i32 },
    AlreadyConnected,
    /// One end has no free place for a wire.
    Full,
    /// Two large connectors take only gold or electrum wire.
    WrongWire,
}

impl EnergyGrid {
    pub fn ensure_node(&mut self, pos: [i32; 3], kind: NodeKind) -> &mut EnergyNode {
        if kind == NodeKind::ModularAccumulator && !self.nodes.contains_key(&pos) {
            self.accumulators = None;
        }
        self.nodes
            .entry(pos)
            .or_insert_with(|| EnergyNode::new(kind))
    }

    /// Removes a node, and returns the wires it had.
    pub fn remove_node(&mut self, pos: [i32; 3]) -> Vec<WireLink> {
        self.accumulators = None;
        self.nodes.remove(&pos);
        let mut dropped = Vec::new();
        self.links.retain(|l| {
            if l.a == pos || l.b == pos {
                dropped.push(l.clone());
                false
            } else {
                true
            }
        });
        dropped
    }

    /// Connected component of adjacent `ModularAccumulator` blocks (multiblock energy pool).
    pub fn accumulator_multiblock(&self, start: [i32; 3]) -> Vec<[i32; 3]> {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        if self
            .nodes
            .get(&start)
            .is_some_and(|n| n.kind == NodeKind::ModularAccumulator)
        {
            visited.insert(start);
            queue.push_back(start);
        }
        while let Some(cur) = queue.pop_front() {
            for [dx, dy, dz] in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let nb = [cur[0] + dx, cur[1] + dy, cur[2] + dz];
                if self
                    .nodes
                    .get(&nb)
                    .is_some_and(|n| n.kind == NodeKind::ModularAccumulator)
                    && visited.insert(nb)
                {
                    queue.push_back(nb);
                }
            }
        }
        visited.into_iter().collect()
    }

    /// Total `(stored_fe, capacity_fe, block_count)` across the accumulator multiblock containing `pos`.
    pub fn accumulator_stats(&self, pos: [i32; 3]) -> (u64, u64, usize) {
        let blocks = self.accumulator_multiblock(pos);
        let stored: u64 = blocks
            .iter()
            .filter_map(|p| self.nodes.get(p))
            .map(|n| n.stored_fe)
            .sum();
        let cap = (blocks.len() as u64) * NodeKind::ModularAccumulator.capacity_fe();
        (stored, cap, blocks.len())
    }

    /// Takes `amount` from the Tesla Coil at `pos`, or what it holds: how much came
    /// (`internalConsumeEnergy`).
    pub fn consume(&mut self, pos: [i32; 3], amount: u64) -> u64 {
        self.nodes.get_mut(&pos).map_or(0, |n| {
            let took = n.stored_fe.min(amount);
            n.stored_fe -= took;
            took
        })
    }

    /// Connects two connectors with `kind`, by upstream's rules (`IWireNode.connect`,
    /// `isConnectionValid`).
    pub fn connect(
        &mut self,
        a: [i32; 3],
        b: [i32; 3],
        kind: WireKind,
    ) -> Result<(), ConnectError> {
        if a == b {
            return Err(ConnectError::SamePosition);
        }
        if self.linked(a, b) {
            return Err(ConnectError::AlreadyConnected);
        }
        let end = |pos| self.nodes.get(&pos).map_or(NodeKind::Connector, |n| n.kind);
        let max = end(a).max_wire_length().min(end(b).max_wire_length());
        let d = std::array::from_fn::<i64, 3, _>(|i| i64::from(a[i]) - i64::from(b[i]));
        let dist_sq = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        if dist_sq > i64::from(max) * i64::from(max) {
            return Err(ConnectError::TooFar { dist_sq, max });
        }
        if end(a) == NodeKind::LargeConnector
            && end(b) == NodeKind::LargeConnector
            && !matches!(kind, WireKind::Gold | WireKind::Electrum)
        {
            return Err(ConnectError::WrongWire);
        }
        if [a, b].into_iter().any(|p| self.wires_at(p) >= end(p).wire_slots()) {
            return Err(ConnectError::Full);
        }
        self.links.push(WireLink { a, b, kind });
        Ok(())
    }

    /// Puts back a wire that was there before, whatever today's limits. False when both ends are
    /// one place or are already linked.
    pub fn restore_link(&mut self, a: [i32; 3], b: [i32; 3], kind: WireKind) -> bool {
        if a == b || self.linked(a, b) {
            return false;
        }
        self.links.push(WireLink { a, b, kind });
        true
    }

    fn linked(&self, a: [i32; 3], b: [i32; 3]) -> bool {
        self.links
            .iter()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
    }

    fn wires_at(&self, pos: [i32; 3]) -> usize {
        self.links.iter().filter(|l| l.a == pos || l.b == pos).count()
    }

    fn group_accumulators(&mut self) {
        if self.accumulators.is_some() {
            return;
        }
        let mut groups = Accumulators::default();
        let mut positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind == NodeKind::ModularAccumulator)
            .map(|(&p, _)| p)
            .collect();
        positions.sort_unstable();
        for pos in positions {
            if groups.of.contains_key(&pos) {
                continue;
            }
            let mut blocks = self.accumulator_multiblock(pos);
            blocks.sort_unstable();
            for &b in &blocks {
                groups.of.insert(b, groups.blocks.len());
            }
            groups.blocks.push(blocks);
        }
        self.accumulators = Some(groups);
    }

    fn accumulator(&self, group: usize) -> &[[i32; 3]] {
        self.accumulators
            .as_ref()
            .and_then(|a| a.blocks.get(group))
            .map_or(&[], Vec::as_slice)
    }

    /// The accumulator the block at `pos` is part of, else the machine there.
    fn pool_at(&self, pos: [i32; 3]) -> Option<Pool> {
        if let Some(&group) = self.accumulators.as_ref().and_then(|a| a.of.get(&pos)) {
            return Some(Pool::Accumulator(group));
        }
        let kind = self.nodes.get(&pos)?.kind;
        kind.is_energy_buffer().then_some(Pool::Machine(pos))
    }

    /// What the connector at `pos` is on.
    fn attached_pool(&self, pos: [i32; 3]) -> Option<Pool> {
        let node = self.nodes.get(&pos)?;
        self.pool_at(add(pos, node.facing))
            .or_else(|| self.foreign.contains_key(&pos).then_some(Pool::Foreign(pos)))
    }

    /// What `pool` lets out: only sources and accumulators let anything (`getMaxOut`).
    fn supply(&self, pool: Pool) -> u64 {
        match pool {
            Pool::Machine(pos) => match self.nodes.get(&pos) {
                Some(n) if n.kind == NodeKind::CreativeEnergy => u64::from(u32::MAX),
                Some(n) if n.kind == NodeKind::Alternator => n.stored_fe,
                _ => 0,
            },
            Pool::Accumulator(group) => self
                .accumulator(group)
                .iter()
                .filter_map(|p| self.nodes.get(p))
                .map(|n| n.stored_fe)
                .sum(),
            Pool::Foreign(pos) => self.foreign.get(&pos).map_or(0, |f| f.supply_fe),
        }
    }

    /// What `pool` still takes, at most its input rate.
    fn room(&self, pool: Pool) -> u64 {
        let free = |n: &EnergyNode| n.kind.capacity_fe().saturating_sub(n.stored_fe);
        match pool {
            Pool::Machine(pos) => self
                .nodes
                .get(&pos)
                .map_or(0, |n| free(n).min(n.kind.max_input_fe())),
            Pool::Accumulator(group) => self
                .accumulator(group)
                .iter()
                .filter_map(|p| self.nodes.get(p))
                .map(free)
                .sum::<u64>()
                .min(NodeKind::ModularAccumulator.max_input_fe()),
            Pool::Foreign(pos) => self.foreign.get(&pos).map_or(0, |f| f.room_fe),
        }
    }

    /// Moves `amount` out of (`out`) or into `pool`, which `supply` or `room` said it could.
    fn change(&mut self, pool: Pool, amount: u64, out: bool) {
        match pool {
            Pool::Machine(pos) => {
                if let Some(n) = self.nodes.get_mut(&pos)
                    && n.kind != NodeKind::CreativeEnergy
                {
                    n.stored_fe = if out {
                        n.stored_fe.saturating_sub(amount)
                    } else {
                        n.stored_fe + amount
                    };
                }
            }
            Pool::Accumulator(group) => {
                let mut left = amount;
                for pos in self.accumulator(group).to_vec() {
                    let Some(n) = self.nodes.get_mut(&pos) else {
                        continue;
                    };
                    let part = if out {
                        n.stored_fe
                    } else {
                        n.kind.capacity_fe().saturating_sub(n.stored_fe)
                    }
                    .min(left);
                    n.stored_fe = if out { n.stored_fe - part } else { n.stored_fe + part };
                    left -= part;
                }
            }
            Pool::Foreign(pos) => {
                if let Some(f) = self.foreign.get_mut(&pos) {
                    let side = if out { &mut f.supply_fe } else { &mut f.room_fe };
                    *side = side.saturating_sub(amount);
                }
                let moved = self.foreign_moves.entry(pos).or_default();
                *moved += if out { -(amount as i64) } else { amount as i64 };
            }
        }
    }

    /// Moves up to `limit` from one pool to another: how much went.
    fn transfer(&mut self, from: Pool, to: Pool, limit: u64) -> u64 {
        if from == to {
            return 0;
        }
        let amount = limit.min(self.supply(from)).min(self.room(to));
        if amount > 0 {
            self.change(from, amount, true);
            self.change(to, amount, false);
        }
        amount
    }

    /// The wire networks: connectors and relays joined by wires. A relay without a signal joins
    /// none.
    fn wire_networks(&self) -> Vec<Vec<[i32; 3]>> {
        let conducts = |pos: &[i32; 3]| {
            self.nodes.get(pos).is_some_and(|n| {
                n.kind.is_connector() || (n.kind == NodeKind::RedstoneRelay && n.enabled)
            })
        };
        let mut wires: HashMap<[i32; 3], Vec<[i32; 3]>> = HashMap::new();
        for l in &self.links {
            if conducts(&l.a) && conducts(&l.b) {
                wires.entry(l.a).or_default().push(l.b);
                wires.entry(l.b).or_default().push(l.a);
            }
        }
        let mut starts: Vec<[i32; 3]> = self.nodes.keys().copied().filter(conducts).collect();
        starts.sort_unstable();
        let mut seen = HashSet::new();
        let mut networks = Vec::new();
        for start in starts {
            if !seen.insert(start) {
                continue;
            }
            let mut network = vec![start];
            let mut next = 0;
            while let Some(&pos) = network.get(next) {
                next += 1;
                for &other in wires.get(&pos).into_iter().flatten() {
                    if seen.insert(other) {
                        network.push(other);
                    }
                }
            }
            network.sort_unstable();
            networks.push(network);
        }
        networks
    }

    /// One tick: alternators make FE, sources give theirs to the machines beside them, connectors
    /// move theirs through the wires, then lights and motors take what they run on. Answers the
    /// lights and motors that changed.
    #[allow(clippy::type_complexity)]
    pub fn tick(&mut self) -> (Vec<([i32; 3], bool)>, Vec<([i32; 3], bool, i32)>) {
        self.group_accumulators();
        self.foreign_moves.clear();
        let mut light_updates = Vec::new();
        let mut motor_updates = Vec::new();
        let mut positions: Vec<[i32; 3]> = self.nodes.keys().copied().collect();
        positions.sort_unstable();

        for &pos in &positions {
            let Some(node) = self.nodes.get_mut(&pos) else {
                continue;
            };
            node.flow_fe = 0;
            if node.kind == NodeKind::Alternator {
                node.stored_fe = node
                    .stored_fe
                    .saturating_add(node.generation_fe_per_tick)
                    .min(node.kind.capacity_fe());
            }
        }

        // The machines beside a source: a creative source and an alternator give on every side, an
        // accumulator through its top and bottom (`tickOutput`).
        for &pos in &positions {
            let (sides, limit): (&[[i32; 3]], u64) = match self.nodes[&pos].kind {
                NodeKind::CreativeEnergy => (&SIDES, u64::MAX),
                NodeKind::Alternator => (&SIDES, 5_000),
                NodeKind::ModularAccumulator => (&SIDES[2..4], 5_000),
                _ => continue,
            };
            for &side in sides {
                if let (Some(from), Some(to)) = (self.pool_at(pos), self.pool_at(add(pos, side))) {
                    self.transfer(from, to, limit);
                }
            }
        }

        // The wire networks: from the blocks under connectors that pull to those under connectors
        // that push, each at most its connector's rate. A light takes 1 FE of its network.
        let mut lit = HashSet::new();
        for network in self.wire_networks() {
            let mut pulls: Vec<(Pool, u64)> = Vec::new();
            let mut pushes: Vec<(Pool, u64)> = Vec::new();
            let mut lights = Vec::new();
            for &pos in &network {
                let node = &self.nodes[&pos];
                let end = self
                    .attached_pool(pos)
                    .map(|pool| (pool, node.kind.connector_rate_fe()));
                match (node.connector_mode, end) {
                    (ConnectorMode::Pull, Some(end)) => pulls.push(end),
                    (ConnectorMode::Push, Some(end)) => pushes.push(end),
                    _ => {}
                }
                if node.kind == NodeKind::LightConnector {
                    lights.push(pos);
                }
            }
            let mut flow = 0;
            for light in lights {
                for (from, rate) in &mut pulls {
                    if *rate > 0 && self.supply(*from) > 0 {
                        self.change(*from, 1, true);
                        *rate -= 1;
                        flow += 1;
                        lit.insert(light);
                        break;
                    }
                }
            }
            for (to, mut rate_in) in pushes {
                for (from, rate_out) in &mut pulls {
                    let moved = self.transfer(*from, to, rate_in.min(*rate_out));
                    rate_in -= moved;
                    *rate_out -= moved;
                    flow += moved;
                }
            }
            for pos in network {
                if let Some(node) = self.nodes.get_mut(&pos) {
                    node.flow_fe = flow;
                }
            }
        }

        for &pos in &positions {
            let Some(node) = self.nodes.get_mut(&pos) else {
                continue;
            };
            if node.kind == NodeKind::LightConnector {
                let powered = lit.contains(&pos);
                if (node.stored_fe > 0) != powered || node.light_sync_pending {
                    node.stored_fe = u64::from(powered);
                    node.light_sync_pending = false;
                    light_updates.push((pos, powered));
                }
            } else if node.kind == NodeKind::ElectricPump {
                // `ElectricPumpBlockEntity.tick`.
                let cost = pump_fe_per_tick(node.motor_target_rpm);
                node.motor_running = !node.motor_powered && cost > 0 && node.stored_fe >= cost;
                if node.motor_running {
                    node.stored_fe -= cost;
                }
            } else if node.kind.is_motor() {
                let cost = electric_motor_fe_per_tick(node.motor_target_rpm);
                let now_running = if node.kind == NodeKind::ServoMotor {
                    // `ServoMotorBlockEntity.tick`: ready while it holds a tick's FE, and no FE is
                    // taken until a bearing contraption is assembled (never, here).
                    cost > 0 && node.stored_fe >= cost
                } else if node.motor_running {
                    // `ElectricMotorBlockEntity.tick`: takes what it can each tick it runs (an
                    // overstressed network doesn't stop that), and stops when it can't pay in full
                    // or a redstone signal reaches it.
                    let taken = cost.min(node.stored_fe);
                    node.stored_fe -= taken;
                    taken >= cost && !node.motor_powered
                } else {
                    // It starts with more than two ticks' FE buffered and no signal.
                    cost > 0 && node.stored_fe > cost * 2 && !node.motor_powered
                };
                if now_running != node.motor_running || node.motor_sync_pending {
                    node.motor_running = now_running;
                    node.motor_sync_pending = false;
                    motor_updates.push((pos, now_running, node.motor_target_rpm));
                }
            }
        }

        (light_updates, motor_updates)
    }

    /// Collect outgoing `(other_pos, wire_kind)` link lists for every wire endpoint node in
    /// the grid (including endpoints with zero links so stale client NBT is cleared on break).
    #[allow(clippy::type_complexity)]
    pub fn endpoint_wire_links(&self) -> Vec<([i32; 3], Vec<([i32; 3], WireKind)>)> {
        let mut by_node: BTreeMap<[i32; 3], Vec<([i32; 3], WireKind)>> = BTreeMap::new();
        for (&pos, node) in &self.nodes {
            if node.kind.is_wire_endpoint() {
                by_node.entry(pos).or_default();
            }
        }
        for link in &self.links {
            if let Some(list) = by_node.get_mut(&link.a) {
                list.push((link.b, link.kind));
            }
            if let Some(list) = by_node.get_mut(&link.b) {
                list.push((link.a, link.kind));
            }
        }
        by_node.into_iter().collect()
    }
}

/// `AlternatorBlockEntity.getEnergyProductionRate`: the FE/t an Alternator makes at `rpm`, which
/// it truncates to a whole RPM: `fe_at_max_rpm` (480) per 256 RPM, times the efficiency (0.75).
pub fn alternator_fe_from_rpm(rpm: f32) -> u64 {
    let whole = f64::from((rpm as i32).unsigned_abs());
    (f64::from(FE_AT_MAX_RPM) * (whole / 256.0) * ALTERNATOR_EFFICIENCY) as u64
}

/// `ConnectorMode.getNext`: what a wrench changes the mode to.
pub fn next_connector_mode(current: &str) -> &'static str {
    match current {
        "none" => "pull",
        "pull" => "push",
        _ => "none",
    }
}

/// Rotate horizontal facing clockwise.
pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

fn face_normal_axis(face_normal: [i32; 3]) -> Option<&'static str> {
    match face_normal {
        [1, 0, 0] | [-1, 0, 0] => Some("x"),
        [0, 1, 0] | [0, -1, 0] => Some("y"),
        [0, 0, 1] | [0, 0, -1] => Some("z"),
        _ => None,
    }
}

fn dir_axis(dir: &str) -> Option<&'static str> {
    match dir {
        "east" | "west" => Some("x"),
        "up" | "down" => Some("y"),
        "north" | "south" => Some("z"),
        _ => None,
    }
}

/// `Direction.getClockWise(axis)`: quarter turn clockwise around `axis`.
fn clockwise_dir(dir: &str, axis: &str) -> &'static str {
    if dir_axis(dir) == Some(axis) {
        return match dir {
            "down" => "down",
            "up" => "up",
            "north" => "north",
            "south" => "south",
            "west" => "west",
            _ => "east",
        };
    }
    match axis {
        "x" => match dir {
            "down" => "south",
            "south" => "up",
            "up" => "north",
            _ => "down",
        },
        "y" => match dir {
            "north" => "east",
            "east" => "south",
            "south" => "west",
            _ => "north",
        },
        "z" => match dir {
            "down" => "west",
            "west" => "up",
            "up" => "east",
            _ => "down",
        },
        _ => "north",
    }
}

/// Rotate a 6-way `facing` clockwise around the clicked face's axis (`IWrenchable.getRotatedBlockState`
/// for `DirectionalKineticBlock`), or `None` if `facing` already lies on that axis.
pub fn rotate_facing_around_face(facing: &str, face_normal: [i32; 3]) -> Option<&'static str> {
    let axis = face_normal_axis(face_normal)?;
    let next = clockwise_dir(facing, axis);
    (next != facing).then_some(next)
}

/// Rotate a `ServoMotorBlock`'s `(facing, roll)` as a rigid body around the clicked face's axis
/// (`ServoMotorBlock.getRotatedBlockState` + `withOrientation`).
pub fn rotate_servo_orientation(
    facing: &str,
    roll: &str,
    face_normal: [i32; 3],
) -> Option<(&'static str, &'static str)> {
    let clicked_axis = face_normal_axis(face_normal)?;
    let facing_axis = dir_axis(facing)?;
    let roll_idx: usize = roll.parse().unwrap_or(0) % 4;
    let ref_top = |f: &str| if matches!(f, "up" | "down") { "east" } else { "up" };

    let mut cur_top = ref_top(facing);
    for _ in 0..roll_idx {
        cur_top = clockwise_dir(cur_top, facing_axis);
    }

    let next_facing = clockwise_dir(facing, clicked_axis);
    let next_top = clockwise_dir(cur_top, clicked_axis);
    let next_axis = dir_axis(next_facing)?;
    let mut candidate = ref_top(next_facing);
    let mut next_roll = "0";
    for (idx, name) in ["0", "1", "2", "3"].into_iter().enumerate() {
        if candidate == next_top {
            next_roll = name;
            break;
        }
        if idx < 3 {
            candidate = clockwise_dir(candidate, next_axis);
        }
    }
    ((next_facing, next_roll) != (facing, roll)).then_some((next_facing, next_roll))
}

/// Returns `true` when the wire link between `from` and `to` should be rendered by `from`,
/// deduplicating bidirectional links so each wire is drawn once from the lexicographically
/// smaller `[x, y, z]` endpoint.
pub fn should_draw_wire_link(from: [i32; 3], to: [i32; 3]) -> bool {
    from < to
}

/// Compute sagged catenary line segments in block-local space between `[0.5, 0.5, 0.5]`
/// and `[0.5 + target_rel[0], 0.5 + target_rel[1], 0.5 + target_rel[2]]`.
pub fn catenary_segments(target_rel: [f32; 3], steps: usize) -> Vec<([f32; 3], [f32; 3])> {
    let steps = steps.max(2);
    let len = (target_rel[0] * target_rel[0]
        + target_rel[1] * target_rel[1]
        + target_rel[2] * target_rel[2])
        .sqrt();
    let horiz = target_rel[0].hypot(target_rel[2]);
    let sag = if horiz < 1e-4 {
        0.0
    } else {
        (len * 0.04).min(0.8)
    };
    let pts: Vec<[f32; 3]> = (0..=steps)
        .map(|i| {
            let t = i as f32 / steps as f32;
            let drop = 4.0 * sag * t * (1.0 - t);
            [
                0.5 + target_rel[0] * t,
                0.5 + target_rel[1] * t - drop,
                0.5 + target_rel[2] * t,
            ]
        })
        .collect();
    pts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Build two orthogonal ribbon quads forming a `+` cross-section between `p0` and `p1`.
pub fn beam_segment_quads(
    p0: [f32; 3],
    p1: [f32; 3],
    half: f32,
) -> ([[f32; 3]; 4], [[f32; 3]; 4]) {
    let vx = p1[0] - p0[0];
    let vz = p1[2] - p0[2];
    let hlen = vx.hypot(vz);
    if hlen < 1e-4 {
        let qx = [
            [p0[0] - half, p0[1], p0[2]],
            [p0[0] + half, p0[1], p0[2]],
            [p1[0] + half, p1[1], p1[2]],
            [p1[0] - half, p1[1], p1[2]],
        ];
        let qz = [
            [p0[0], p0[1], p0[2] - half],
            [p0[0], p0[1], p0[2] + half],
            [p1[0], p1[1], p1[2] + half],
            [p1[0], p1[1], p1[2] - half],
        ];
        return (qx, qz);
    }
    let px = -vz / hlen * half;
    let pz = vx / hlen * half;
    let q_horiz = [
        [p0[0] - px, p0[1], p0[2] - pz],
        [p0[0] + px, p0[1], p0[2] + pz],
        [p1[0] + px, p1[1], p1[2] + pz],
        [p1[0] - px, p1[1], p1[2] - pz],
    ];
    let q_vert = [
        [p0[0], p0[1] - half, p0[2]],
        [p0[0], p0[1] + half, p0[2]],
        [p1[0], p1[1] + half, p1[2]],
        [p1[0], p1[1] - half, p1[2]],
    ];
    (q_horiz, q_vert)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_is_held_to_its_ends_length_places_and_kind() {
        let mut grid = EnergyGrid::default();
        let copper = WireKind::Copper;
        let small = [0, 64, 0];
        let large = [0, 64, 5];
        grid.ensure_node(small, NodeKind::Connector);
        grid.ensure_node(large, NodeKind::LargeConnector);
        assert_eq!(grid.connect(small, small, copper), Err(ConnectError::SamePosition));
        // Every spool reaches as far; the shorter of the two ends' lengths is the limit.
        grid.ensure_node([17, 64, 0], NodeKind::LargeConnector);
        assert_eq!(
            grid.connect(small, [17, 64, 0], WireKind::Electrum),
            Err(ConnectError::TooFar { dist_sq: 289, max: 16 })
        );
        grid.ensure_node([16, 64, 0], NodeKind::Connector);
        assert_eq!(grid.connect(small, [16, 64, 0], copper), Ok(()));
        assert_eq!(
            grid.connect([16, 64, 0], small, copper),
            Err(ConnectError::AlreadyConnected)
        );
        // Two large connectors reach 32 blocks, with gold or electrum only.
        grid.ensure_node([0, 64, 37], NodeKind::LargeConnector);
        assert_eq!(grid.connect(large, [0, 64, 37], copper), Err(ConnectError::WrongWire));
        assert_eq!(grid.connect(large, [0, 64, 37], WireKind::Gold), Ok(()));
        // A small connector takes four wires.
        for z in 1..4 {
            grid.ensure_node([0, 64, -z], NodeKind::Connector);
            assert_eq!(grid.connect(small, [0, 64, -z], copper), Ok(()));
        }
        grid.ensure_node([0, 65, 0], NodeKind::Connector);
        assert_eq!(grid.connect(small, [0, 65, 0], copper), Err(ConnectError::Full));
        // A saved wire goes back whatever today's limits.
        assert!(grid.restore_link(small, [0, 65, 0], copper));
        assert!(!grid.restore_link([0, 65, 0], small, copper));
    }

    /// Two connectors in `modes` standing on `from` and `to`, joined by a copper wire.
    fn wired(from: NodeKind, to: NodeKind, modes: [ConnectorMode; 2]) -> EnergyGrid {
        let mut grid = EnergyGrid::default();
        grid.ensure_node([0, 64, 0], from);
        grid.ensure_node([0, 65, 0], NodeKind::Connector).connector_mode = modes[0];
        grid.ensure_node([6, 64, 0], to);
        grid.ensure_node([6, 65, 0], NodeKind::Connector).connector_mode = modes[1];
        grid.connect([0, 65, 0], [6, 65, 0], WireKind::Copper).unwrap();
        grid
    }

    const COIL: [i32; 3] = [6, 64, 0];

    #[test]
    fn pull_feeds_the_wires_from_its_block_and_push_feeds_its_block_from_them() {
        use ConnectorMode::{None, Pull, Push};
        let coil = |modes| {
            let mut grid = wired(NodeKind::CreativeEnergy, NodeKind::TeslaCoil, modes);
            grid.tick();
            (grid.nodes[&COIL].stored_fe, grid.nodes[&[0, 65, 0]].flow_fe)
        };
        // A small connector moves 1000 FE/t, whatever its wire.
        assert_eq!(coil([Pull, Push]), (1_000, 1_000));
        for modes in [[Push, Pull], [None, Push], [Pull, None], [None, None]] {
            assert_eq!(coil(modes), (0, 0), "{modes:?}");
        }
    }

    #[test]
    fn a_connector_serves_only_the_block_it_is_on() {
        use ConnectorMode::{Pull, Push};
        let mut grid = wired(NodeKind::CreativeEnergy, NodeKind::TeslaCoil, [Pull, Push]);
        // Turned away from the coil, the connector only passes beside it.
        grid.nodes.get_mut(&[6, 65, 0]).unwrap().facing = [1, 0, 0];
        grid.tick();
        assert_eq!(grid.nodes[&COIL].stored_fe, 0);
        // Nor does a connector conduct to one beside it without a wire.
        let mut grid = EnergyGrid::default();
        grid.ensure_node([0, 64, 0], NodeKind::CreativeEnergy);
        grid.ensure_node([0, 65, 0], NodeKind::Connector).connector_mode = Pull;
        grid.ensure_node([1, 65, 0], NodeKind::Connector).connector_mode = Push;
        grid.ensure_node([1, 64, 0], NodeKind::Connector);
        grid.ensure_node([2, 64, 0], NodeKind::TeslaCoil);
        grid.tick();
        assert_eq!(grid.nodes[&[2, 64, 0]].stored_fe, 0);
    }

    #[test]
    fn large_connectors_move_five_thousand_fe_a_tick() {
        let mut grid = EnergyGrid::default();
        for (x, kind, mode) in [
            (0, NodeKind::CreativeEnergy, ConnectorMode::Pull),
            (6, NodeKind::TeslaCoil, ConnectorMode::Push),
        ] {
            grid.ensure_node([x, 64, 0], kind);
            grid.ensure_node([x, 65, 0], NodeKind::LargeConnector).connector_mode = mode;
        }
        grid.connect([0, 65, 0], [6, 65, 0], WireKind::Gold).unwrap();
        grid.tick();
        assert_eq!(grid.nodes[&COIL].stored_fe, 5_000);
    }

    #[test]
    fn a_foreign_energy_block_gives_and_takes_through_its_connector() {
        use ConnectorMode::{Pull, Push};
        let mut grid = wired(NodeKind::CreativeEnergy, NodeKind::TeslaCoil, [Pull, Push]);
        grid.remove_node([0, 64, 0]);
        grid.foreign.insert([0, 65, 0], Foreign { supply_fe: 300, room_fe: 50 });
        grid.tick();
        assert_eq!(grid.nodes[&COIL].stored_fe, 300);
        assert_eq!(grid.foreign_moves[&[0, 65, 0]], -300);

        let mut grid = wired(NodeKind::CreativeEnergy, NodeKind::TeslaCoil, [Pull, Push]);
        grid.remove_node(COIL);
        grid.foreign.insert([6, 65, 0], Foreign { supply_fe: 0, room_fe: 70 });
        grid.tick();
        assert_eq!(grid.foreign_moves[&[6, 65, 0]], 70);
        // The block is gone: nothing moves.
        grid.foreign.clear();
        grid.tick();
        assert!(grid.foreign_moves.is_empty());
    }

    #[test]
    fn sources_give_to_the_machines_beside_them_and_machines_pass_nothing_on() {
        let mut grid = EnergyGrid::default();
        grid.ensure_node([0, 64, 0], NodeKind::CreativeEnergy);
        grid.ensure_node([1, 64, 0], NodeKind::TeslaCoil);
        grid.ensure_node([2, 64, 0], NodeKind::ElectricMotor);
        grid.tick();
        assert_eq!(grid.nodes[&[1, 64, 0]].stored_fe, 10_000, "tesla_coil_max_input");
        assert_eq!(grid.nodes[&[2, 64, 0]].stored_fe, 0);

        // An accumulator gives through its top and bottom only.
        let mut grid = EnergyGrid::default();
        grid.ensure_node([0, 64, 0], NodeKind::ModularAccumulator).stored_fe = 700;
        grid.ensure_node([0, 65, 0], NodeKind::ModularAccumulator);
        grid.ensure_node([1, 64, 0], NodeKind::TeslaCoil);
        grid.ensure_node([0, 66, 0], NodeKind::TeslaCoil);
        grid.tick();
        assert_eq!(grid.nodes[&[1, 64, 0]].stored_fe, 0);
        assert_eq!(grid.nodes[&[0, 66, 0]].stored_fe, 700, "one store for both blocks");
        assert_eq!(grid.accumulator_stats([0, 65, 0]), (0, 4_000_000, 2));
    }

    #[test]
    fn an_accumulator_is_one_store_for_the_connectors_on_it_and_never_feeds_itself() {
        use ConnectorMode::{Pull, Push};
        let mut grid = wired(NodeKind::ModularAccumulator, NodeKind::TeslaCoil, [Pull, Push]);
        grid.ensure_node([0, 63, 0], NodeKind::ModularAccumulator).stored_fe = 5_000;
        grid.tick();
        assert_eq!(grid.nodes[&COIL].stored_fe, 1_000);
        assert_eq!(grid.accumulator_stats([0, 64, 0]).0, 4_000);

        let mut grid = wired(
            NodeKind::ModularAccumulator,
            NodeKind::ModularAccumulator,
            [Pull, Push],
        );
        for x in 1..6 {
            grid.ensure_node([x, 64, 0], NodeKind::ModularAccumulator);
        }
        grid.nodes.get_mut(&[0, 64, 0]).unwrap().stored_fe = 5_000;
        grid.tick();
        assert_eq!(grid.accumulator_stats([0, 64, 0]).0, 5_000);
        assert_eq!(grid.nodes[&[0, 65, 0]].flow_fe, 0);
    }

    #[test]
    fn a_light_takes_one_fe_of_its_network_and_goes_out_without() {
        let mut grid = EnergyGrid::default();
        let light = [6, 65, 0];
        grid.ensure_node([0, 64, 0], NodeKind::Alternator).stored_fe = 1;
        grid.ensure_node([0, 65, 0], NodeKind::Connector).connector_mode = ConnectorMode::Pull;
        grid.ensure_node(light, NodeKind::LightConnector);
        grid.connect([0, 65, 0], light, WireKind::Festive).unwrap();
        assert_eq!(grid.tick().0, vec![(light, true)]);
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 0);
        assert_eq!(grid.tick().0, vec![(light, false)]);
        assert!(grid.tick().0.is_empty());
        let cut = grid.remove_node(light);
        assert_eq!(cut.iter().map(|w| w.kind).collect::<Vec<_>>(), [WireKind::Festive]);
        assert!(grid.links.is_empty());
    }

    #[test]
    fn redstone_relay_gates_energy_transfer_on_enabled_state() {
        let mut grid = wired(
            NodeKind::CreativeEnergy,
            NodeKind::TeslaCoil,
            [ConnectorMode::Pull, ConnectorMode::Push],
        );
        grid.links.clear();
        let relay = [3, 65, 0];
        grid.ensure_node(relay, NodeKind::RedstoneRelay);
        grid.connect([0, 65, 0], relay, WireKind::Copper).unwrap();
        grid.connect(relay, [6, 65, 0], WireKind::Copper).unwrap();

        // Relay defaults to disabled -> blocks transfer
        grid.tick();
        assert_eq!(grid.nodes[&COIL].stored_fe, 0);

        // Enable relay -> energy flows!
        grid.nodes.get_mut(&relay).unwrap().enabled = true;
        grid.tick();
        assert_eq!(grid.nodes[&COIL].stored_fe, 1_000);
        assert_eq!(grid.consume(COIL, 600), 600);
        assert_eq!(grid.consume(COIL, 600), 400, "no more than it holds");
    }

    #[test]
    fn electric_motor_starts_on_more_than_two_ticks_of_fe_and_burns_until_it_cannot_pay() {
        let mut grid = EnergyGrid::default();
        let motor = grid.ensure_node([0, 64, 0], NodeKind::ElectricMotor);
        motor.motor_target_rpm = 32;
        motor.motor_sync_pending = false;
        // 32 RPM takes 60 FE/t (480 per 256 RPM); it needs more than 120 FE to start.
        motor.stored_fe = 120;
        let (_, none) = grid.tick();
        assert!(none.is_empty());
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 120);

        grid.nodes.get_mut(&[0, 64, 0]).unwrap().stored_fe = 130;
        let (_, started) = grid.tick();
        assert_eq!(started, vec![([0, 64, 0], true, 32)]);
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 130, "starting takes nothing");

        // An overstressed network doesn't stop its burning: it never reads the network.
        grid.tick();
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 70);
        grid.tick();
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 10);

        // It takes what is left, can't pay in full, and stops.
        let (_, stopped) = grid.tick();
        assert_eq!(stopped, vec![([0, 64, 0], false, 32)]);
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 0);
    }

    #[test]
    fn a_redstone_signal_stops_an_electric_motor_and_keeps_it_from_starting() {
        let mut grid = EnergyGrid::default();
        let motor = grid.ensure_node([0, 64, 0], NodeKind::ElectricMotor);
        motor.motor_target_rpm = 32;
        motor.motor_sync_pending = false;
        motor.stored_fe = 1000;
        motor.motor_powered = true;
        let (_, none) = grid.tick();
        assert!(none.is_empty(), "it doesn't start with a signal");
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 1000);

        grid.nodes.get_mut(&[0, 64, 0]).unwrap().motor_powered = false;
        let (_, started) = grid.tick();
        assert_eq!(started, vec![([0, 64, 0], true, 32)]);

        grid.nodes.get_mut(&[0, 64, 0]).unwrap().motor_powered = true;
        let (_, stopped) = grid.tick();
        assert_eq!(stopped, vec![([0, 64, 0], false, 32)]);
        // The tick it stops still takes its FE, as upstream's does.
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 1000 - 60);
    }

    #[test]
    fn a_servo_motor_is_ready_on_a_ticks_fe_and_burns_none_without_a_contraption() {
        let mut grid = EnergyGrid::default();
        let servo = grid.ensure_node([0, 64, 0], NodeKind::ServoMotor);
        servo.motor_target_rpm = 32;
        servo.motor_sync_pending = false;
        servo.stored_fe = 59;
        let (_, none) = grid.tick();
        assert!(none.is_empty());
        grid.nodes.get_mut(&[0, 64, 0]).unwrap().stored_fe = 60;
        let (_, ready) = grid.tick();
        assert_eq!(ready, vec![([0, 64, 0], true, 32)]);
        grid.tick();
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 60);
        // A redstone signal is the servo's angle, not its power.
        grid.nodes.get_mut(&[0, 64, 0]).unwrap().motor_powered = true;
        let (_, still) = grid.tick();
        assert!(still.is_empty());
    }

    #[test]
    fn a_pump_takes_fe_by_its_speed_while_it_can_pay_and_has_no_signal() {
        assert_eq!([0, 1, 32, 128, 256].map(pump_fe_per_tick), [0, 15, 15, 60, 120]);
        assert_eq!([0, 1, 32, 256].map(pump_mb_per_tick), [0, 1, 16, 128]);
        let mut grid = EnergyGrid::default();
        let at = [0, 64, 0];
        grid.ensure_node(at, NodeKind::ElectricPump).stored_fe = 40;
        let mut runs = |signal| {
            grid.nodes.get_mut(&at).unwrap().motor_powered = signal;
            grid.tick();
            (grid.nodes[&at].motor_running, grid.nodes[&at].stored_fe)
        };
        assert_eq!(runs(false), (true, 25));
        assert_eq!(runs(true), (false, 25));
        assert_eq!(runs(false), (true, 10));
        assert_eq!(runs(false), (false, 10));
    }

    #[test]
    fn motor_consumption_follows_upstreams_rate_and_floor() {
        assert_eq!(electric_motor_fe_per_tick(0), 0);
        assert_eq!(electric_motor_fe_per_tick(1), 8, "the floor");
        assert_eq!(electric_motor_fe_per_tick(32), 60);
        assert_eq!(electric_motor_fe_per_tick(-256), 480);
        assert_eq!(electric_motor_fe_per_tick(-17), 31, "480 * 17 / 256, truncated");
    }

    #[test]
    fn a_motor_generates_its_rpm_signed_along_its_axis_only_while_running() {
        for facing in ["up", "south", "east"] {
            assert_eq!(motor_generated_rpm(facing, true, 32), 32.0, "{facing}");
            assert_eq!(motor_generated_rpm(facing, true, -32), -32.0, "{facing}");
        }
        for facing in ["down", "north", "west"] {
            assert_eq!(motor_generated_rpm(facing, true, 32), -32.0, "{facing}");
        }
        assert_eq!(motor_generated_rpm("up", false, 32), 0.0);
    }

    #[test]
    fn stress_figures_are_the_config_defaults_over_256() {
        // `max_stress` 16384 SU at 256 RPM: 64 per RPM, so a motor holds 16384 SU at 256 RPM.
        assert_eq!(ELECTRIC_STRESS_PER_RPM, 64.0);
        assert_eq!(ELECTRIC_STRESS_PER_RPM * 256.0, 16384.0);
        assert_eq!(ROLLING_MILL_STRESS_PER_RPM, 8.0);
    }

    #[test]
    fn direct_buffer_sync_does_not_duplicate_fe_for_zero_extract_consumers() {
        // Simulate an ElectricMotor (max_extract=0) burning 60 FE/t:
        // Tick 1: buffer starts at 72, grid burns 60 -> stored_fe = 12.
        // Direct BE write sets buffer = 12 and prev_synced = 12.
        // Tick 2: no external insertion -> buffer is still 12 == prev_synced -> delta = 0!
        let mut grid = EnergyGrid::default();
        let motor = grid.ensure_node([0, 64, 0], NodeKind::ElectricMotor);
        motor.stored_fe = 72;
        motor.last_synced_fe = 72;
        motor.motor_running = true;
        motor.motor_sync_pending = false;

        grid.tick();
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 12);

        // Direct sync writes 12 to BE `"energy"` and updates last_synced_fe = 12:
        let direct_buffer_fe = 12;
        grid.nodes.get_mut(&[0, 64, 0]).unwrap().last_synced_fe = direct_buffer_fe;

        // Next tick reads external delta with buffer == 12:
        let synced_in = sync_external_delta(
            grid.nodes[&[0, 64, 0]].stored_fe,
            NodeKind::ElectricMotor.capacity_fe(),
            grid.nodes[&[0, 64, 0]].last_synced_fe,
            direct_buffer_fe,
        );
        assert_eq!(synced_in, 12, "no FE duplicated from stale buffer");
    }

    #[test]
    fn alternator_and_saved_names() {
        assert_eq!(alternator_fe_from_rpm(0.0), 0);
        assert_eq!(alternator_fe_from_rpm(256.0), 360, "480 * 0.75");
        assert_eq!(alternator_fe_from_rpm(-256.0), 360);
        assert_eq!(alternator_fe_from_rpm(32.9), 45, "truncated to 32 RPM first");
        for kind in [
            NodeKind::Alternator,
            NodeKind::LightConnector,
            NodeKind::RedstoneRelay,
            NodeKind::ServoMotor,
            NodeKind::ElectricPump,
        ] {
            assert_eq!(NodeKind::from_block_id(kind.block_id()), Some(kind));
        }
        assert_eq!(next_connector_mode("none"), "pull");
        assert_eq!(next_connector_mode("pull"), "push");
        assert_eq!(next_connector_mode("push"), "none");
    }

    #[test]
    fn catenary_segments_endpoints_sag_and_symmetry() {
        let segs = catenary_segments([10.0, 2.0, 0.0], 8);
        assert_eq!(segs.len(), 8);
        assert_eq!(segs[0].0, [0.5, 0.5, 0.5]);
        assert_eq!(segs[7].1, [10.5, 2.5, 0.5]);
        for w in segs.windows(2) {
            assert_eq!(w[0].1, w[1].0);
        }
        // Midpoint at t = 0.5 must sag strictly below linear midpoint y = 1.5.
        let mid_y = segs[3].1[1];
        assert!(mid_y < 1.5, "expected sag below 1.5, got {mid_y}");

        // Long spans clamp sag at 0.8 blocks.
        let long_segs = catenary_segments([24.0, 0.0, 0.0], 4);
        let long_mid_y = long_segs[1].1[1];
        assert!((long_mid_y - (0.5 - 0.8)).abs() < 1e-5);

        // Pure vertical span has zero horizontal sag and stays monotonic in Y.
        let vert_segs = catenary_segments([0.0, 4.0, 0.0], 1);
        assert_eq!(vert_segs.len(), 2);
        assert_eq!(vert_segs[0].0, [0.5, 0.5, 0.5]);
        assert_eq!(vert_segs[0].1, [0.5, 2.5, 0.5]);
        assert_eq!(vert_segs[1].1, [0.5, 4.5, 0.5]);

        // Beam quads remain finite and non-degenerate for both horizontal and vertical segments.
        let (qh, qv) = beam_segment_quads(segs[0].0, segs[0].1, 0.035);
        assert!(qh.iter().flatten().all(|v| v.is_finite()));
        assert!(qv.iter().flatten().all(|v| v.is_finite()));
        assert_ne!(qh[0], qh[1]);
        assert_ne!(qv[0], qv[1]);

        let (vqx, vqz) = beam_segment_quads(vert_segs[0].0, vert_segs[0].1, 0.035);
        assert_ne!(vqx[0], vqx[1]);
        assert_ne!(vqz[0], vqz[1]);
    }

    #[test]
    fn wire_link_deduplication_picks_smaller_endpoint() {
        let pairs = [
            ([0, 64, 0], [1, 64, 0]),
            ([0, 64, 0], [0, 65, 0]),
            ([0, 64, 0], [0, 64, 1]),
            ([-5, 10, 3], [-5, 10, 4]),
        ];
        for (a, b) in pairs {
            assert!(should_draw_wire_link(a, b));
            assert!(!should_draw_wire_link(b, a));
        }
        assert!(!should_draw_wire_link([3, 64, 3], [3, 64, 3]));

        let mut grid = EnergyGrid::default();
        let (copper, gold) = (WireKind::Copper, WireKind::Gold);
        grid.ensure_node([0, 64, 0], NodeKind::ModularAccumulator);
        grid.ensure_node([0, 65, 0], NodeKind::Connector);
        grid.ensure_node([5, 65, 0], NodeKind::RedstoneRelay);
        grid.ensure_node([10, 65, 0], NodeKind::LargeConnector);
        grid.connect([0, 65, 0], [5, 65, 0], copper).unwrap();

        let by_ep = grid.endpoint_wire_links();
        assert_eq!(by_ep.len(), 3, "non-endpoint accumulator should be excluded");
        assert_eq!(by_ep[0], ([0, 65, 0], vec![([5, 65, 0], WireKind::Copper)]));
        assert_eq!(by_ep[1], ([5, 65, 0], vec![([0, 65, 0], WireKind::Copper)]));
        assert_eq!(by_ep[2], ([10, 65, 0], Vec::new()));

        grid.connect([5, 65, 0], [10, 65, 0], gold).unwrap();
        let removed = grid.remove_node([5, 65, 0]);
        assert_eq!(removed.len(), 2);
        let after_break = grid.endpoint_wire_links();
        assert_eq!(after_break, vec![([0, 65, 0], vec![]), ([10, 65, 0], vec![])]);
    }

    #[test]
    fn wire_kind_colors_and_names_round_trip() {
        let kinds = [
            WireKind::Copper,
            WireKind::Gold,
            WireKind::Electrum,
            WireKind::Festive,
        ];
        let mut colors = HashSet::new();
        for kind in kinds {
            assert_eq!(WireKind::parse(kind.as_str()), Some(kind));
            assert_eq!(WireKind::parse(kind.spool_item()), Some(kind));
            assert!(colors.insert(kind.color()));
            assert_eq!(kind.color() & !0xFF_FFFF, 0);
        }
        assert_eq!(WireKind::parse("unknown"), None);
        // Festive wire alternates multiple colors across segments.
        let festive_segs: HashSet<u32> = (0..4).map(|i| WireKind::Festive.segment_color(i)).collect();
        assert!(festive_segs.len() > 1);
    }

    #[test]
    fn wrench_rotates_six_way_directional_and_servo_motor_rigidly() {
        // Clicking the shaft axis face leaves DirectionalKineticBlock facing unchanged.
        assert_eq!(rotate_facing_around_face("up", [0, 1, 0]), None);
        assert_eq!(rotate_facing_around_face("north", [0, 0, -1]), None);
        // Clicking a side face rotates through vertical and horizontal facings.
        assert_eq!(rotate_facing_around_face("up", [1, 0, 0]), Some("north"));
        assert_eq!(rotate_facing_around_face("north", [1, 0, 0]), Some("down"));
        assert_eq!(rotate_facing_around_face("down", [1, 0, 0]), Some("south"));
        assert_eq!(rotate_facing_around_face("south", [1, 0, 0]), Some("up"));
        assert_eq!(rotate_facing_around_face("north", [0, 1, 0]), Some("east"));

        // ServoMotor rolls around its own axis when wrenched on its front/back face.
        assert_eq!(
            rotate_servo_orientation("north", "0", [0, 0, -1]),
            Some(("north", "1"))
        );
        assert_eq!(
            rotate_servo_orientation("north", "3", [0, 0, -1]),
            Some(("north", "0"))
        );
        // Wrenching a side face turns facing and keeps top rigid.
        assert_eq!(
            rotate_servo_orientation("north", "0", [1, 0, 0]),
            Some(("down", "3"))
        );

        // Zero target RPM produces exact 0.0 (never -0.0).
        assert_eq!(motor_generated_rpm("north", true, 0).to_bits(), 0.0_f32.to_bits());
    }
}
