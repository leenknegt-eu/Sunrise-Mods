//! Pure Rust rules for Create Crafts & Additions (no game types, unit-tested directly).

use std::collections::{HashMap, HashSet, VecDeque};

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

/// Role of a block node in the Crafts & Additions electrical network.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeKind {
    CreativeEnergy,
    Alternator,
    ElectricMotor,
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

    pub fn capacity_fe(self) -> u64 {
        match self {
            Self::CreativeEnergy => u64::MAX / 4,
            Self::ModularAccumulator => 4_000_000,
            Self::Alternator => 20_000,
            Self::ElectricMotor => 20_000,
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
    /// Target RPM for `NodeKind::ElectricMotor` (-256..=256, default 32).
    pub motor_target_rpm: i32,
    /// Whether an `ElectricMotor` had enough FE on the last tick to drive Create shafts.
    pub motor_running: bool,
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
            enabled: true,
            motor_target_rpm: 32,
            motor_running: false,
        }
    }
}

/// FE/t consumed by an Electric Motor at `rpm` (upstream default: 12 FE/t at 32 RPM, 96 FE/t at 256 RPM).
pub fn electric_motor_fe_per_tick(rpm: i32) -> u64 {
    let abs = rpm.unsigned_abs() as f64;
    if abs < 0.5 {
        return 0;
    }
    ((abs * 0.375).ceil() as u64).max(1)
}

/// Liquid fuel specs for Liquid Blaze Burner: `(burn_ticks_per_100mb, superheated)`.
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
            if let Some(node) = self.nodes.get(&cur) {
                if node.kind == NodeKind::RedstoneRelay && !node.enabled {
                    continue;
                }
            }
            for link in &self.links {
                let next = if link.a == cur {
                    Some(link.b)
                } else if link.b == cur {
                    Some(link.a)
                } else {
                    None
                };
                if let Some(n) = next {
                    if self.nodes.contains_key(&n) && visited.insert(n) {
                        queue.push_back(n);
                    }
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

    /// Advance one tick: generators produce FE, then energy is distributed to consumers and accumulators.
    /// Returns `(light_updates, motor_updates)` where `motor_updates` lists `(pos, running, target_rpm)`
    /// for every Electric Motor whose running state changed.
    pub fn tick(&mut self) -> (Vec<([i32; 3], bool)>, Vec<([i32; 3], bool, i32)>) {
        let all_positions: Vec<[i32; 3]> = self.nodes.keys().copied().collect();
        let mut seen = HashSet::new();
        let mut light_updates = Vec::new();
        let mut motor_updates = Vec::new();

        for pos in all_positions {
            if !seen.insert(pos) {
                continue;
            }
            let comp = self.component(pos);
            for &p in &comp {
                seen.insert(p);
            }

            // 1. Sum available energy produced this tick + stored energy in generators/accumulators.
            let mut pool: u64 = 0;
            for &p in &comp {
                if let Some(node) = self.nodes.get_mut(&p) {
                    if node.kind == NodeKind::CreativeEnergy {
                        pool = pool.saturating_add(100_000);
                    } else if node.kind == NodeKind::Alternator {
                        node.stored_fe = node
                            .stored_fe
                            .saturating_add(node.generation_fe_per_tick)
                            .min(node.kind.capacity_fe());
                        pool = pool.saturating_add(node.stored_fe);
                        node.stored_fe = 0;
                    } else if node.kind == NodeKind::ModularAccumulator {
                        pool = pool.saturating_add(node.stored_fe);
                        node.stored_fe = 0;
                    }
                }
            }

            // 2. Feed consumers (Tesla Coils, Electric Motors, Light Connectors).
            for &p in &comp {
                if let Some(node) = self.nodes.get_mut(&p) {
                    match node.kind {
                        NodeKind::TeslaCoil => {
                            let need = node.kind.capacity_fe().saturating_sub(node.stored_fe);
                            let take = need.min(pool).min(2048);
                            node.stored_fe += take;
                            pool -= take;
                        }
                        NodeKind::ElectricMotor => {
                            let need = node.kind.capacity_fe().saturating_sub(node.stored_fe);
                            let take = need.min(pool).min(2048);
                            node.stored_fe += take;
                            pool -= take;

                            let cost = electric_motor_fe_per_tick(node.motor_target_rpm);
                            let now_running = if cost > 0 && node.stored_fe >= cost {
                                node.stored_fe -= cost;
                                true
                            } else {
                                false
                            };
                            if now_running != node.motor_running {
                                node.motor_running = now_running;
                                motor_updates.push((p, now_running, node.motor_target_rpm));
                            }
                        }
                        NodeKind::LightConnector => {
                            let was_powered = node.stored_fe > 0;
                            let take = pool.min(4);
                            if take > 0 {
                                node.stored_fe = 4;
                                pool -= take;
                            } else {
                                node.stored_fe = 0;
                            }
                            let now_powered = node.stored_fe > 0;
                            if was_powered != now_powered {
                                light_updates.push((p, now_powered));
                            }
                        }
                        _ => {}
                    }
                }
            }

            // 3. Store leftover energy back into Modular Accumulators.
            let accs: Vec<[i32; 3]> = comp
                .iter()
                .copied()
                .filter(|p| {
                    self.nodes
                        .get(p)
                        .is_some_and(|n| n.kind == NodeKind::ModularAccumulator)
                })
                .collect();
            if !accs.is_empty() && pool > 0 {
                let share = pool / (accs.len() as u64);
                let mut rem = pool % (accs.len() as u64);
                for p in accs {
                    if let Some(node) = self.nodes.get_mut(&p) {
                        let extra = if rem > 0 {
                            rem -= 1;
                            1
                        } else {
                            0
                        };
                        let cap = node.kind.capacity_fe();
                        node.stored_fe = node.stored_fe.saturating_add(share + extra).min(cap);
                    }
                }
            }
        }

        (light_updates, motor_updates)
    }

    /// Consume `amount` FE from a Tesla Coil at `pos` if available.
    #[allow(dead_code)]
    pub fn drain(&mut self, pos: [i32; 3], amount: u64) -> bool {
        if let Some(node) = self.nodes.get_mut(&pos) {
            if node.stored_fe >= amount {
                node.stored_fe -= amount;
                return true;
            }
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
    // Create Crafts & Additions default: ~75% efficiency of 256 SU at 256 RPM -> ~180 FE/t at 256 RPM.
    ((abs_rpm / 256.0) * 180.0).round().max(1.0) as u64
}

/// A parsed `createaddition:charging` recipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChargingRecipe {
    pub input_item: String,
    pub output_item: String,
    pub energy_fe: u64,
}

/// A parsed `createaddition:liquid_burning` fuel entry.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiquidFuelRecipe {
    pub fluid_or_tag: String,
    pub burn_time: u32,
    pub superheated: bool,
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
    fn electric_motor_consumes_fe_and_signals_kinetic_refresh() {
        let mut grid = EnergyGrid::default();
        let motor = grid.ensure_node([0, 64, 0], NodeKind::ElectricMotor);
        motor.motor_target_rpm = 32;
        motor.stored_fe = 24;
        let (_, m1) = grid.tick();
        assert_eq!(m1, vec![([0, 64, 0], true, 32)]);
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 12);
        let (_, m2) = grid.tick();
        assert!(m2.is_empty());
        assert_eq!(grid.nodes[&[0, 64, 0]].stored_fe, 0);
        let (_, m3) = grid.tick();
        assert_eq!(m3, vec![([0, 64, 0], false, 32)]);
    }

    #[test]
    fn alternator_and_saved_names() {
        assert_eq!(alternator_fe_from_rpm(0.0), 0);
        assert_eq!(alternator_fe_from_rpm(256.0), 180);
        for kind in [
            NodeKind::Alternator,
            NodeKind::LightConnector,
            NodeKind::RedstoneRelay,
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
