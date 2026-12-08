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
    /// Whether an `ElectricMotor` / `ServoMotor` had enough FE on the last tick to drive Create shafts.
    pub motor_running: bool,
    /// Whether the kinetic network attached to this motor is currently overstressed.
    pub motor_overstressed: bool,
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
            motor_overstressed: false,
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

/// FE/t consumed by an Electric/Servo Motor at `rpm` (12 FE/t at 32 RPM, 96 FE/t at 256 RPM).
pub fn electric_motor_fe_per_tick(rpm: i32) -> u64 {
    let abs = rpm.unsigned_abs() as f64;
    if abs < 0.5 {
        return 0;
    }
    ((abs * 0.375).ceil() as u64).max(1)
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

        // 6. Run LightConnector updates & Electric/Servo Motor FE consumption (skip FE burn while overstressed).
        for &pos in &positions {
            if let Some(node) = self.nodes.get_mut(&pos) {
                if node.kind == NodeKind::LightConnector {
                    let now_powered = node.stored_fe > 0;
                    if prev_lights.get(&pos).copied() != Some(now_powered) {
                        light_updates.push((pos, now_powered));
                    }
                } else if node.kind.is_motor() {
                    let cost = electric_motor_fe_per_tick(node.motor_target_rpm);
                    let now_running = if cost == 0 {
                        false
                    } else if node.motor_overstressed {
                        // Do not burn FE while stalled by overstress; stay ready if enough FE is buffered.
                        node.stored_fe >= cost
                    } else if node.stored_fe >= cost {
                        node.stored_fe -= cost;
                        true
                    } else {
                        false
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

/// Convert Create rotational RPM into FE/t produced by an Alternator.
pub fn alternator_fe_from_rpm(rpm: f32) -> u64 {
    let abs_rpm = rpm.abs();
    if abs_rpm < 1.0 {
        return 0;
    }
    ((abs_rpm / 256.0) * 180.0).round().max(1.0) as u64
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
    fn electric_motor_consumes_fe_and_stops_burning_while_overstressed() {
        let mut grid = EnergyGrid::default();
        let motor = grid.ensure_node([0, 64, 0], NodeKind::ElectricMotor);
        motor.motor_target_rpm = 32;
        motor.stored_fe = 24;
        motor.motor_sync_pending = false;
        let (_, m1) = grid.tick();
        assert_eq!(m1, vec![([0, 64, 0], true, 32)]);
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 12);

        // Mark overstressed -> does not burn remaining 12 FE!
        grid.nodes.get_mut(&[0, 64, 0]).unwrap().motor_overstressed = true;
        let (_, m_over) = grid.tick();
        assert!(m_over.is_empty());
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 12);

        // Clear overstress -> resumes burning FE down to 0 and stops
        grid.nodes.get_mut(&[0, 64, 0]).unwrap().motor_overstressed = false;
        let (_, m2) = grid.tick();
        assert!(m2.is_empty());
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 0);
        let (_, m3) = grid.tick();
        assert_eq!(m3, vec![([0, 64, 0], false, 32)]);
    }

    #[test]
    fn direct_buffer_sync_does_not_duplicate_fe_for_zero_extract_consumers() {
        // Simulate an ElectricMotor (max_extract=0) burning 12 FE/t:
        // Tick 1: buffer starts at 24, grid burns 12 -> stored_fe = 12.
        // Direct BE write sets buffer = 12 and prev_synced = 12.
        // Tick 2: no external insertion -> buffer is still 12 == prev_synced -> delta = 0!
        let mut grid = EnergyGrid::default();
        let motor = grid.ensure_node([0, 64, 0], NodeKind::ElectricMotor);
        motor.stored_fe = 24;
        motor.last_synced_fe = 24;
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
        assert_eq!(alternator_fe_from_rpm(256.0), 180);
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
}
