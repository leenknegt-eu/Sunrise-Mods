//! Pure Rust rules for Create Crafts & Additions (no game types, unit-tested directly).

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// Wire specifications for Create Crafts & Additions spools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WireSpec {
    pub kind: WireKind,
    pub max_length: i32,
    pub max_transfer_fe: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireKind {
    Copper,
    Gold,
    Electrum,
    Festive,
}

impl WireSpec {
    pub fn from_spool_item(item_id: &str) -> Option<Self> {
        match item_id {
            "createaddition:copper_spool" => Some(Self {
                kind: WireKind::Copper,
                max_length: 12,
                max_transfer_fe: 256,
            }),
            "createaddition:gold_spool" => Some(Self {
                kind: WireKind::Gold,
                max_length: 16,
                max_transfer_fe: 1024,
            }),
            "createaddition:electrum_spool" => Some(Self {
                kind: WireKind::Electrum,
                max_length: 24,
                max_transfer_fe: 4096,
            }),
            "createaddition:festive_spool" => Some(Self {
                kind: WireKind::Festive,
                max_length: 16,
                max_transfer_fe: 256,
            }),
            _ => None,
        }
    }
}

/// Connector transfer mode (`mode` blockstate property).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConnectorMode {
    /// Passive relay (bidirectional with adjacent machines).
    #[default]
    None,
    /// Pushes energy out of the attached machine onto the wire network only.
    Push,
    /// Pulls energy from the wire network into the attached machine only.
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

    pub fn capacity_fe(self) -> u64 {
        match self {
            Self::CreativeEnergy => 100_000_000,
            Self::ModularAccumulator => 4_000_000,
            Self::Alternator => 20_000,
            Self::ElectricMotor | Self::ServoMotor | Self::ElectricPump => 20_000,
            Self::TeslaCoil => 40_000,
            Self::LightConnector => 1_000,
            _ => 0,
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
    /// Target RPM for `ElectricMotor` / `ServoMotor` (-256..=256, default 32).
    pub motor_target_rpm: i32,
    /// `ElectricMotorBlockEntity.active` / `ServoMotorBlockEntity.active`: whether it generates
    /// its target RPM in Create's network.
    pub motor_running: bool,
    /// `ElectricMotorBlock.POWERED`: a redstone signal reaches an Electric Motor, which stops it.
    pub motor_powered: bool,
    /// True after reload/placement until BE NBT and Create kinetic part have been synced.
    pub motor_sync_pending: bool,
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
            motor_target_rpm: 32,
            motor_running: false,
            motor_powered: false,
            motor_sync_pending: kind.is_motor(),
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
    pub spec: WireSpec,
}

/// Per-dimension electrical grid storing nodes and wire links.
#[derive(Debug, Default)]
pub struct EnergyGrid {
    pub nodes: HashMap<[i32; 3], EnergyNode>,
    pub links: Vec<WireLink>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    SamePosition,
    TooFar { dist_sq: i64, max: i32 },
    AlreadyConnected,
}

#[derive(Clone, Copy)]
struct EdgeRef {
    to: [i32; 3],
    link_idx: Option<usize>,
}

impl EnergyGrid {
    pub fn ensure_node(&mut self, pos: [i32; 3], kind: NodeKind) -> &mut EnergyNode {
        self.nodes
            .entry(pos)
            .or_insert_with(|| EnergyNode::new(kind))
    }

    /// Remove a node and return the `WireKind` of every wire link detached from it (so spools drop).
    pub fn remove_node(&mut self, pos: [i32; 3]) -> Vec<WireKind> {
        self.nodes.remove(&pos);
        let mut dropped = Vec::new();
        self.links.retain(|l| {
            if l.a == pos || l.b == pos {
                dropped.push(l.spec.kind);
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

    /// Drain `amount` FE from `pos` first, then from any connected accumulators/creative sources in
    /// the same electrical component (so Tesla Coils can pay recipes larger than their 40k buffer).
    pub fn drain_component(&mut self, pos: [i32; 3], amount: u64) -> bool {
        let comp = self.component(pos);
        let has_creative = comp.iter().any(|p| {
            self.nodes
                .get(p)
                .is_some_and(|n| n.kind == NodeKind::CreativeEnergy)
        });
        if has_creative {
            return true;
        }
        let mut total = self.nodes.get(&pos).map_or(0, |n| n.stored_fe);
        for &p in &comp {
            if p != pos
                && let Some(n) = self.nodes.get(&p)
                && matches!(n.kind, NodeKind::ModularAccumulator | NodeKind::Alternator)
            {
                total = total.saturating_add(n.stored_fe);
            }
        }
        if total < amount {
            return false;
        }
        let mut left = amount;
        if let Some(n) = self.nodes.get_mut(&pos) {
            let take = n.stored_fe.min(left);
            n.stored_fe -= take;
            left -= take;
        }
        for p in comp {
            if left == 0 {
                break;
            }
            if p != pos
                && let Some(n) = self.nodes.get_mut(&p)
                && matches!(n.kind, NodeKind::ModularAccumulator | NodeKind::Alternator)
            {
                let take = n.stored_fe.min(left);
                n.stored_fe -= take;
                left -= take;
            }
        }
        true
    }

    /// Connect two connector positions with a wire spool, validating distance & duplicates.
    pub fn connect(
        &mut self,
        a: [i32; 3],
        b: [i32; 3],
        spec: WireSpec,
    ) -> Result<(), ConnectError> {
        if a == b {
            return Err(ConnectError::SamePosition);
        }
        let dx = i64::from(a[0] - b[0]);
        let dy = i64::from(a[1] - b[1]);
        let dz = i64::from(a[2] - b[2]);
        let dist_sq = dx * dx + dy * dy + dz * dz;
        let max_sq = i64::from(spec.max_length) * i64::from(spec.max_length);
        if dist_sq > max_sq {
            return Err(ConnectError::TooFar {
                dist_sq,
                max: spec.max_length,
            });
        }
        let exists = self
            .links
            .iter()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a));
        if exists {
            return Err(ConnectError::AlreadyConnected);
        }
        self.links.push(WireLink { a, b, spec });
        Ok(())
    }

    /// Collect all positions reachable from `start` via wire links and direct 6-neighbor adjacency.
    pub fn component(&self, start: [i32; 3]) -> Vec<[i32; 3]> {
        let mut visited = HashSet::new();
        let mut queue = VecDeque::new();
        if self.nodes.contains_key(&start) {
            visited.insert(start);
            queue.push_back(start);
        }
        while let Some(cur) = queue.pop_front() {
            if let Some(node) = self.nodes.get(&cur)
                && node.kind == NodeKind::RedstoneRelay
                && !node.enabled
            {
                continue;
            }
            for link in &self.links {
                let next = if link.a == cur {
                    Some(link.b)
                } else if link.b == cur {
                    Some(link.a)
                } else {
                    None
                };
                if let Some(n) = next
                    && self.nodes.contains_key(&n)
                    && visited.insert(n)
                {
                    queue.push_back(n);
                }
            }
            for [dx, dy, dz] in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let nb = [cur[0] + dx, cur[1] + dy, cur[2] + dz];
                if self.nodes.contains_key(&nb) && visited.insert(nb) {
                    queue.push_back(nb);
                }
            }
        }
        visited.into_iter().collect()
    }

    fn can_step_direct(from: &EnergyNode, to: &EnergyNode) -> bool {
        if (from.kind == NodeKind::RedstoneRelay && !from.enabled)
            || (to.kind == NodeKind::RedstoneRelay && !to.enabled)
        {
            return false;
        }
        // Attached machine -> connector: connector in `Pull` mode refuses extraction from the machine.
        if !from.kind.is_wire_endpoint() && to.kind.is_connector() {
            return to.connector_mode != ConnectorMode::Pull;
        }
        // Connector -> attached machine: connector in `Push` mode refuses insertion into the machine.
        if from.kind.is_connector() && !to.kind.is_wire_endpoint() {
            return from.connector_mode != ConnectorMode::Push;
        }
        true
    }

    fn find_supply_path(
        &self,
        adj: &BTreeMap<[i32; 3], Vec<EdgeRef>>,
        link_rem: &[u64],
        supply: &BTreeMap<[i32; 3], u64>,
        target: [i32; 3],
    ) -> Option<([i32; 3], u64, Vec<usize>)> {
        // BFS backwards along directed supply edges: we start at `target` and follow reverse edges
        // `u -> cur` (i.e. check `adj[u]` has edge to `cur`). Since graph is small, forward BFS
        // from all active suppliers in deterministic order is simple and exact!
        let mut parent: HashMap<[i32; 3], ([i32; 3], Option<usize>)> = HashMap::new();
        let mut queue = VecDeque::new();
        let mut source_of: HashMap<[i32; 3], [i32; 3]> = HashMap::new();

        for (&src, &avail) in supply {
            if avail > 0 && src != target {
                parent.insert(src, (src, None));
                source_of.insert(src, src);
                queue.push_back(src);
            }
        }

        while let Some(cur) = queue.pop_front() {
            if cur == target {
                let src = source_of[&target];
                let mut links_used = Vec::new();
                let mut bottleneck = supply[&src];
                let mut node = target;
                while node != src {
                    let (prev, link_idx) = parent[&node];
                    if let Some(idx) = link_idx {
                        bottleneck = bottleneck.min(link_rem[idx]);
                        links_used.push(idx);
                    }
                    node = prev;
                }
                if bottleneck > 0 {
                    return Some((src, bottleneck, links_used));
                }
            }
            if let Some(edges) = adj.get(&cur) {
                for edge in edges {
                    if let Some(idx) = edge.link_idx
                        && link_rem[idx] == 0
                    {
                        continue;
                    }
                    if !parent.contains_key(&edge.to) {
                        parent.insert(edge.to, (cur, edge.link_idx));
                        source_of.insert(edge.to, source_of[&cur]);
                        queue.push_back(edge.to);
                    }
                }
            }
        }
        None
    }

    /// Advance one tick: generators produce FE, then energy is distributed along adjacency and
    /// wire links (respecting `WireSpec::max_transfer_fe`, `ConnectorMode`, and `RedstoneRelay` power).
    pub fn tick(&mut self) -> (Vec<([i32; 3], bool)>, Vec<([i32; 3], bool, i32)>) {
        let mut light_updates = Vec::new();
        let mut motor_updates = Vec::new();

        // 1. Track previous light states and generate alternator FE.
        let mut prev_lights: BTreeMap<[i32; 3], bool> = BTreeMap::new();
        let mut positions: Vec<[i32; 3]> = self.nodes.keys().copied().collect();
        positions.sort_unstable();

        for &pos in &positions {
            if let Some(node) = self.nodes.get_mut(&pos) {
                match node.kind {
                    NodeKind::Alternator => {
                        node.stored_fe = node
                            .stored_fe
                            .saturating_add(node.generation_fe_per_tick)
                            .min(node.kind.capacity_fe());
                    }
                    NodeKind::LightConnector => {
                        prev_lights.insert(pos, node.stored_fe > 0);
                        node.stored_fe = 0;
                    }
                    _ => {}
                }
            }
        }

        // 2. Build directed adjacency graph respecting ConnectorMode & RedstoneRelay state.
        let mut adj: BTreeMap<[i32; 3], Vec<EdgeRef>> = BTreeMap::new();
        for &pos in &positions {
            let Some(from_node) = self.nodes.get(&pos) else {
                continue;
            };
            let mut edges = Vec::new();
            for [dx, dy, dz] in [
                [1, 0, 0],
                [-1, 0, 0],
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, 1],
                [0, 0, -1],
            ] {
                let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if let Some(to_node) = self.nodes.get(&nb)
                    && Self::can_step_direct(from_node, to_node)
                {
                    edges.push(EdgeRef {
                        to: nb,
                        link_idx: None,
                    });
                }
            }
            adj.insert(pos, edges);
        }
        let mut link_rem: Vec<u64> = self
            .links
            .iter()
            .map(|l| l.spec.max_transfer_fe)
            .collect();
        for (idx, link) in self.links.iter().enumerate() {
            let a_ok = self
                .nodes
                .get(&link.a)
                .is_some_and(|n| !(n.kind == NodeKind::RedstoneRelay && !n.enabled));
            let b_ok = self
                .nodes
                .get(&link.b)
                .is_some_and(|n| !(n.kind == NodeKind::RedstoneRelay && !n.enabled));
            if a_ok && b_ok {
                if let Some(e) = adj.get_mut(&link.a) {
                    e.push(EdgeRef {
                        to: link.b,
                        link_idx: Some(idx),
                    });
                }
                if let Some(e) = adj.get_mut(&link.b) {
                    e.push(EdgeRef {
                        to: link.a,
                        link_idx: Some(idx),
                    });
                }
            }
        }

        // 3. Build supply budgets (generators first, then accumulators for consumers).
        let mut gen_supply: BTreeMap<[i32; 3], u64> = BTreeMap::new();
        let mut acc_supply: BTreeMap<[i32; 3], u64> = BTreeMap::new();
        for &pos in &positions {
            if let Some(node) = self.nodes.get(&pos) {
                match node.kind {
                    NodeKind::CreativeEnergy => {
                        gen_supply.insert(pos, 100_000);
                    }
                    NodeKind::Alternator if node.stored_fe > 0 => {
                        gen_supply.insert(pos, node.stored_fe);
                    }
                    NodeKind::ModularAccumulator if node.stored_fe > 0 => {
                        acc_supply.insert(pos, node.stored_fe);
                    }
                    _ => {}
                }
            }
        }

        // 4. Feed consumers (LightConnector, TeslaCoil, ElectricMotor, ServoMotor, ElectricPump).
        let mut consumer_needs: Vec<([i32; 3], u64)> = Vec::new();
        for &pos in &positions {
            if let Some(node) = self.nodes.get(&pos) {
                let want = match node.kind {
                    NodeKind::LightConnector => 4,
                    NodeKind::TeslaCoil
                    | NodeKind::ElectricMotor
                    | NodeKind::ServoMotor
                    | NodeKind::ElectricPump => {
                        node.kind.capacity_fe().saturating_sub(node.stored_fe).min(2048)
                    }
                    _ => 0,
                };
                if want > 0 {
                    consumer_needs.push((pos, want));
                }
            }
        }

        for (target, mut need) in consumer_needs {
            for is_gen in [true, false] {
                while need > 0 {
                    let supply_map = if is_gen { &mut gen_supply } else { &mut acc_supply };
                    let Some((src, bottleneck, links_used)) =
                        self.find_supply_path(&adj, &link_rem, supply_map, target)
                    else {
                        break;
                    };
                    let take = need.min(bottleneck);
                    if take == 0 {
                        break;
                    }
                    *supply_map.get_mut(&src).unwrap() -= take;
                    if !is_gen
                        && let Some(src_node) = self.nodes.get_mut(&src)
                    {
                        src_node.stored_fe -= take;
                    } else if is_gen
                        && let Some(src_node) = self.nodes.get_mut(&src)
                        && src_node.kind == NodeKind::Alternator
                    {
                        src_node.stored_fe -= take;
                    }
                    for idx in links_used {
                        link_rem[idx] -= take;
                    }
                    if let Some(dst_node) = self.nodes.get_mut(&target) {
                        dst_node.stored_fe = dst_node
                            .stored_fe
                            .saturating_add(take)
                            .min(dst_node.kind.capacity_fe());
                    }
                    need -= take;
                }
            }
        }

        // 5. Push excess generator FE into ModularAccumulators.
        for &target in &positions {
            let cap_room = self
                .nodes
                .get(&target)
                .filter(|n| n.kind == NodeKind::ModularAccumulator)
                .map(|n| n.kind.capacity_fe().saturating_sub(n.stored_fe))
                .unwrap_or(0);
            let mut need = cap_room;
            while need > 0 {
                let Some((src, bottleneck, links_used)) =
                    self.find_supply_path(&adj, &link_rem, &gen_supply, target)
                else {
                    break;
                };
                let take = need.min(bottleneck);
                if take == 0 {
                    break;
                }
                *gen_supply.get_mut(&src).unwrap() -= take;
                if let Some(src_node) = self.nodes.get_mut(&src)
                    && src_node.kind == NodeKind::Alternator
                {
                    src_node.stored_fe -= take;
                }
                for idx in links_used {
                    link_rem[idx] -= take;
                }
                if let Some(dst_node) = self.nodes.get_mut(&target) {
                    dst_node.stored_fe = dst_node
                        .stored_fe
                        .saturating_add(take)
                        .min(dst_node.kind.capacity_fe());
                }
                need -= take;
            }
        }

        // 6. Run LightConnector updates & Electric/Servo Motor FE consumption.
        for &pos in &positions {
            if let Some(node) = self.nodes.get_mut(&pos) {
                if node.kind == NodeKind::LightConnector {
                    let now_powered = node.stored_fe > 0;
                    if prev_lights.get(&pos).copied() != Some(now_powered) {
                        light_updates.push((pos, now_powered));
                    }
                } else if node.kind.is_motor() {
                    let cost = electric_motor_fe_per_tick(node.motor_target_rpm);
                    let now_running = if node.kind == NodeKind::ServoMotor {
                        // `ServoMotorBlockEntity.tick`: ready while it holds a tick's FE, and no FE
                        // is taken until a bearing contraption is assembled (never, here).
                        cost > 0 && node.stored_fe >= cost
                    } else if node.motor_running {
                        // `ElectricMotorBlockEntity.tick`: takes what it can each tick it runs (an
                        // overstressed network doesn't stop that), and stops when it can't pay in
                        // full or a redstone signal reaches it.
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
                list.push((link.b, link.spec.kind));
            }
            if let Some(list) = by_node.get_mut(&link.b) {
                list.push((link.a, link.spec.kind));
            }
        }
        by_node.into_iter().collect()
    }

    /// Consume `amount` FE from a Tesla Coil at `pos` if available.
    #[allow(dead_code)]
    pub fn drain(&mut self, pos: [i32; 3], amount: u64) -> bool {
        if let Some(node) = self.nodes.get_mut(&pos)
            && node.stored_fe >= amount
        {
            node.stored_fe -= amount;
            return true;
        }
        false
    }
}

/// `AlternatorBlockEntity.getEnergyProductionRate`: the FE/t an Alternator makes at `rpm`, which
/// it truncates to a whole RPM: `fe_at_max_rpm` (480) per 256 RPM, times the efficiency (0.75).
pub fn alternator_fe_from_rpm(rpm: f32) -> u64 {
    let whole = f64::from((rpm as i32).unsigned_abs());
    (f64::from(FE_AT_MAX_RPM) * (whole / 256.0) * ALTERNATOR_EFFICIENCY) as u64
}

/// Cycle connector mode (`none -> push -> pull -> none`).
pub fn next_connector_mode(current: &str) -> &'static str {
    match current {
        "none" => "push",
        "push" => "pull",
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
    fn wire_connect_validates_distance_and_duplicates() {
        let mut grid = EnergyGrid::default();
        let copper = WireSpec::from_spool_item("createaddition:copper_spool").unwrap();
        assert_eq!(
            grid.connect([0, 64, 0], [0, 64, 0], copper),
            Err(ConnectError::SamePosition)
        );
        assert!(matches!(
            grid.connect([0, 64, 0], [20, 64, 0], copper),
            Err(ConnectError::TooFar { .. })
        ));
        assert!(grid.connect([0, 64, 0], [8, 64, 0], copper).is_ok());
        assert_eq!(
            grid.connect([8, 64, 0], [0, 64, 0], copper),
            Err(ConnectError::AlreadyConnected)
        );
    }

    #[test]
    fn energy_flows_from_creative_source_through_wires_to_tesla_coil_and_light() {
        let mut grid = EnergyGrid::default();
        let electrum = WireSpec::from_spool_item("createaddition:electrum_spool").unwrap();

        grid.ensure_node([0, 64, 0], NodeKind::CreativeEnergy);
        grid.ensure_node([0, 65, 0], NodeKind::Connector);
        grid.ensure_node([10, 65, 0], NodeKind::LightConnector);
        grid.ensure_node([10, 64, 0], NodeKind::TeslaCoil);
        grid.ensure_node([11, 64, 0], NodeKind::ModularAccumulator);
        grid.connect([0, 65, 0], [10, 65, 0], electrum).unwrap();

        let (light_updates, _) = grid.tick();
        assert_eq!(light_updates, vec![([10, 65, 0], true)]);
        assert!(grid.nodes[&[10, 64, 0]].stored_fe > 0);
        assert!(grid.nodes[&[11, 64, 0]].stored_fe > 0);
        assert!(grid.drain([10, 64, 0], 100));
        assert!(grid.drain_component([10, 64, 0], 100_000));
        let (_, cap, count) = grid.accumulator_stats([11, 64, 0]);
        assert_eq!(count, 1);
        assert_eq!(cap, 4_000_000);
        let dropped = grid.remove_node([0, 65, 0]);
        assert_eq!(dropped, vec![WireKind::Electrum]);
    }

    #[test]
    fn wire_tier_caps_and_connector_modes_are_enforced() {
        let mut grid = EnergyGrid::default();
        let copper = WireSpec::from_spool_item("createaddition:copper_spool").unwrap();

        grid.ensure_node([0, 64, 0], NodeKind::CreativeEnergy);
        grid.ensure_node([0, 65, 0], NodeKind::Connector).connector_mode = ConnectorMode::Push;
        grid.ensure_node([6, 65, 0], NodeKind::Connector).connector_mode = ConnectorMode::Pull;
        grid.ensure_node([6, 64, 0], NodeKind::TeslaCoil);
        grid.connect([0, 65, 0], [6, 65, 0], copper).unwrap();

        grid.tick();
        // Copper wire caps transfer at 256 FE/t!
        assert_eq!(grid.nodes[&[6, 64, 0]].stored_fe, 256);

        // If consumer connector is switched to `Push`, it refuses to insert into TeslaCoil.
        grid.nodes.get_mut(&[6, 65, 0]).unwrap().connector_mode = ConnectorMode::Push;
        grid.tick();
        assert_eq!(grid.nodes[&[6, 64, 0]].stored_fe, 256);

        // If source connector is switched to `Pull` (with consumer back to `Pull`), it refuses to extract from CreativeEnergy.
        grid.nodes.get_mut(&[6, 65, 0]).unwrap().connector_mode = ConnectorMode::Pull;
        grid.nodes.get_mut(&[0, 65, 0]).unwrap().connector_mode = ConnectorMode::Pull;
        grid.tick();
        assert_eq!(grid.nodes[&[6, 64, 0]].stored_fe, 256);
    }

    #[test]
    fn redstone_relay_gates_energy_transfer_on_enabled_state() {
        let mut grid = EnergyGrid::default();
        let copper = WireSpec::from_spool_item("createaddition:copper_spool").unwrap();

        grid.ensure_node([0, 64, 0], NodeKind::CreativeEnergy);
        grid.ensure_node([0, 65, 0], NodeKind::Connector);
        grid.ensure_node([5, 65, 0], NodeKind::RedstoneRelay);
        grid.ensure_node([10, 65, 0], NodeKind::Connector);
        grid.ensure_node([10, 64, 0], NodeKind::TeslaCoil);
        grid.connect([0, 65, 0], [5, 65, 0], copper).unwrap();
        grid.connect([5, 65, 0], [10, 65, 0], copper).unwrap();

        // Relay defaults to disabled -> blocks transfer
        grid.tick();
        assert_eq!(grid.nodes[&[10, 64, 0]].stored_fe, 0);

        // Enable relay -> energy flows!
        grid.nodes.get_mut(&[5, 65, 0]).unwrap().enabled = true;
        grid.tick();
        assert_eq!(grid.nodes[&[10, 64, 0]].stored_fe, 256);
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
        let gold = WireSpec::from_spool_item(WireKind::Gold.spool_item()).unwrap();
        assert_eq!(gold.kind, WireKind::Gold);
        assert_eq!(next_connector_mode("none"), "push");
        assert_eq!(next_connector_mode("push"), "pull");
        assert_eq!(next_connector_mode("pull"), "none");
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
        let copper = WireSpec::from_spool_item("createaddition:copper_spool").unwrap();
        let gold = WireSpec::from_spool_item("createaddition:gold_spool").unwrap();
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
