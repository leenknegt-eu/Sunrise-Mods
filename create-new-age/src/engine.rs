//! Pure Rust rules for Create: New Age (1:1 energy grid, wires, magnets, heat network, solar, nuclear).

use std::collections::{HashMap, HashSet, VecDeque};

/// Custom recipe type declared by Create: New Age.
pub const CNA_RECIPE_TYPE: &str = "create_new_age:energising";

/// Wire tiers (`WireType` in Create: New Age).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WireTier {
    Copper,
    OverchargedIron,
    OverchargedGolden,
    OverchargedDiamond,
}

impl WireTier {
    pub fn from_item(item_id: &str) -> Option<Self> {
        match item_id {
            "create_new_age:copper_wire" => Some(Self::Copper),
            "create_new_age:overcharged_iron_wire" => Some(Self::OverchargedIron),
            "create_new_age:overcharged_golden_wire" => Some(Self::OverchargedGolden),
            "create_new_age:overcharged_diamond_wire" => Some(Self::OverchargedDiamond),
            _ => None,
        }
    }

    pub fn item_id(self) -> &'static str {
        match self {
            Self::Copper => "create_new_age:copper_wire",
            Self::OverchargedIron => "create_new_age:overcharged_iron_wire",
            Self::OverchargedGolden => "create_new_age:overcharged_golden_wire",
            Self::OverchargedDiamond => "create_new_age:overcharged_diamond_wire",
        }
    }

    pub fn max_transfer_fe(self) -> u64 {
        match self {
            Self::Copper => 1_024,
            Self::OverchargedIron => 2_048,
            Self::OverchargedGolden => 4_096,
            Self::OverchargedDiamond => 8_192,
        }
    }

    pub fn max_length(self) -> i32 {
        16
    }
}

/// Role of a tracked block in Create: New Age's energy, heat, or nuclear networks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineKind {
    GeneratorCoil,
    CarbonBrushes,
    ElectricalConnector,
    BasicEnergiser,
    AdvancedEnergiser,
    ReinforcedEnergiser,
    BasicMotor,
    AdvancedMotor,
    ReinforcedMotor,
    StirlingEngine,
    BasicSolarPlate,
    AdvancedSolarPlate,
    HeatPipe,
    HeatPump,
    Heater,
    ReactorFuelAcceptor,
    ReactorHeatVent,
    ReactorRod,
}

impl MachineKind {
    pub fn from_block_id(id: &str) -> Option<Self> {
        match id {
            "create_new_age:generator_coil" => Some(Self::GeneratorCoil),
            "create_new_age:carbon_brushes" => Some(Self::CarbonBrushes),
            "create_new_age:electrical_connector" => Some(Self::ElectricalConnector),
            "create_new_age:basic_energiser" => Some(Self::BasicEnergiser),
            "create_new_age:advanced_energiser" => Some(Self::AdvancedEnergiser),
            "create_new_age:reinforced_energiser" => Some(Self::ReinforcedEnergiser),
            "create_new_age:basic_motor" => Some(Self::BasicMotor),
            "create_new_age:advanced_motor" => Some(Self::AdvancedMotor),
            "create_new_age:reinforced_motor" => Some(Self::ReinforcedMotor),
            "create_new_age:stirling_engine" => Some(Self::StirlingEngine),
            "create_new_age:basic_solar_heating_plate" => Some(Self::BasicSolarPlate),
            "create_new_age:advanced_solar_heating_plate" => Some(Self::AdvancedSolarPlate),
            "create_new_age:heat_pipe" => Some(Self::HeatPipe),
            "create_new_age:heat_pump" => Some(Self::HeatPump),
            "create_new_age:heater" => Some(Self::Heater),
            "create_new_age:reactor_fuel_acceptor" => Some(Self::ReactorFuelAcceptor),
            "create_new_age:reactor_heat_vent" => Some(Self::ReactorHeatVent),
            "create_new_age:reactor_rod" => Some(Self::ReactorRod),
            _ => None,
        }
    }

    pub fn block_id(self) -> &'static str {
        match self {
            Self::GeneratorCoil => "create_new_age:generator_coil",
            Self::CarbonBrushes => "create_new_age:carbon_brushes",
            Self::ElectricalConnector => "create_new_age:electrical_connector",
            Self::BasicEnergiser => "create_new_age:basic_energiser",
            Self::AdvancedEnergiser => "create_new_age:advanced_energiser",
            Self::ReinforcedEnergiser => "create_new_age:reinforced_energiser",
            Self::BasicMotor => "create_new_age:basic_motor",
            Self::AdvancedMotor => "create_new_age:advanced_motor",
            Self::ReinforcedMotor => "create_new_age:reinforced_motor",
            Self::StirlingEngine => "create_new_age:stirling_engine",
            Self::BasicSolarPlate => "create_new_age:basic_solar_heating_plate",
            Self::AdvancedSolarPlate => "create_new_age:advanced_solar_heating_plate",
            Self::HeatPipe => "create_new_age:heat_pipe",
            Self::HeatPump => "create_new_age:heat_pump",
            Self::Heater => "create_new_age:heater",
            Self::ReactorFuelAcceptor => "create_new_age:reactor_fuel_acceptor",
            Self::ReactorHeatVent => "create_new_age:reactor_heat_vent",
            Self::ReactorRod => "create_new_age:reactor_rod",
        }
    }

    pub fn is_motor(self) -> bool {
        matches!(
            self,
            Self::BasicMotor | Self::AdvancedMotor | Self::ReinforcedMotor
        )
    }

    /// `(max_rpm, stress_capacity_per_rpm, fe_per_rpm_tick)` for New Age electric motors.
    pub fn motor_spec(self) -> Option<(i32, f32, f64)> {
        match self {
            Self::BasicMotor => Some((128, 4.0, 0.25)),
            Self::AdvancedMotor => Some((256, 8.0, 0.5)),
            Self::ReinforcedMotor => Some((256, 32.0, 1.0)),
            _ => None,
        }
    }

    pub fn is_energy_node(self) -> bool {
        matches!(
            self,
            Self::CarbonBrushes
                | Self::ElectricalConnector
                | Self::BasicEnergiser
                | Self::AdvancedEnergiser
                | Self::ReinforcedEnergiser
                | Self::BasicMotor
                | Self::AdvancedMotor
                | Self::ReinforcedMotor
        )
    }

    pub fn is_heat_node(self) -> bool {
        matches!(
            self,
            Self::BasicSolarPlate
                | Self::AdvancedSolarPlate
                | Self::HeatPipe
                | Self::HeatPump
                | Self::Heater
                | Self::ReactorHeatVent
                | Self::StirlingEngine
        )
    }

    pub fn energy_capacity(self) -> u64 {
        match self {
            Self::CarbonBrushes => 16_000,
            Self::ElectricalConnector => 4_096,
            Self::BasicEnergiser => 20_000,
            Self::AdvancedEnergiser => 80_000,
            Self::ReinforcedEnergiser => 320_000,
            Self::BasicMotor => 16_000,
            Self::AdvancedMotor => 64_000,
            Self::ReinforcedMotor => 256_000,
            _ => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct MachineNode {
    pub kind: MachineKind,
    pub stored_fe: u64,
    pub last_synced_fe: u64,
    pub gen_fe_per_tick: u64,
    pub heat: u32,
    pub fuel_ticks: u32,
    pub target_rpm: i32,
    pub running: bool,
    pub mag_impact: f32,
}

impl MachineNode {
    pub fn new(kind: MachineKind) -> Self {
        let target_rpm = if kind.is_motor() {
            32
        } else if kind == MachineKind::StirlingEngine {
            16
        } else {
            0
        };
        Self {
            kind,
            stored_fe: 0,
            last_synced_fe: 0,
            gen_fe_per_tick: 0,
            heat: 0,
            fuel_ticks: 0,
            target_rpm,
            running: false,
            mag_impact: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireLink {
    pub a: [i32; 3],
    pub b: [i32; 3],
    pub tier: WireTier,
}

/// Per-dimension state for Create: New Age energy, heat, and nuclear networks.
#[derive(Debug, Default)]
pub struct NewAgeWorld {
    pub nodes: HashMap<[i32; 3], MachineNode>,
    pub links: Vec<WireLink>,
}

const NEIGHBORS: [[i32; 3]; 6] = [
    [1, 0, 0],
    [-1, 0, 0],
    [0, 1, 0],
    [0, -1, 0],
    [0, 0, 1],
    [0, 0, -1],
];

/// Max heat stored per heat block (0..=1000).
pub const MAX_HEAT: u32 = 1000;
/// Fuel burn duration for one `nuclear_fuel` item (24,000 ticks = 20 minutes, upstream default).
pub const NUCLEAR_FUEL_TICKS: u32 = 24_000;

impl NewAgeWorld {
    pub fn ensure(&mut self, pos: [i32; 3], kind: MachineKind) -> &mut MachineNode {
        self.nodes
            .entry(pos)
            .or_insert_with(|| MachineNode::new(kind))
    }

    pub fn remove(&mut self, pos: [i32; 3]) -> Vec<WireTier> {
        self.nodes.remove(&pos);
        let mut dropped = Vec::new();
        self.links.retain(|l| {
            if l.a == pos || l.b == pos {
                dropped.push(l.tier);
                false
            } else {
                true
            }
        });
        dropped
    }

    pub fn connect(&mut self, a: [i32; 3], b: [i32; 3], tier: WireTier) -> Result<(), &'static str> {
        if a == b {
            return Err("Cannot connect a connector to itself");
        }
        let d2 = i64::from(a[0] - b[0]).pow(2)
            + i64::from(a[1] - b[1]).pow(2)
            + i64::from(a[2] - b[2]).pow(2);
        let max = i64::from(tier.max_length());
        if d2 > max * max {
            return Err("Connectors are too far apart (max 16 blocks)");
        }
        if self
            .links
            .iter()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
        {
            return Err("Connectors are already linked");
        }
        self.links.push(WireLink { a, b, tier });
        Ok(())
    }

    fn energy_component(&self, start: [i32; 3]) -> Vec<[i32; 3]> {
        let mut seen = HashSet::new();
        let mut q = VecDeque::new();
        if self.nodes.get(&start).is_some_and(|n| n.kind.is_energy_node()) {
            seen.insert(start);
            q.push_back(start);
        }
        while let Some(cur) = q.pop_front() {
            for link in &self.links {
                let next = if link.a == cur {
                    Some(link.b)
                } else if link.b == cur {
                    Some(link.a)
                } else {
                    None
                };
                if let Some(nb) = next
                    && self.nodes.get(&nb).is_some_and(|n| n.kind.is_energy_node())
                    && seen.insert(nb)
                {
                    q.push_back(nb);
                }
            }
            for [dx, dy, dz] in NEIGHBORS {
                let nb = [cur[0] + dx, cur[1] + dy, cur[2] + dz];
                if self.nodes.get(&nb).is_some_and(|n| n.kind.is_energy_node()) && seen.insert(nb) {
                    q.push_back(nb);
                }
            }
        }
        seen.into_iter().collect()
    }

    /// Advance one tick:
    /// 1. Generator Coils push FE into adjacent Carbon Brushes; FE flows across wire links into Energisers and Motors.
    /// 2. Motors consume FE to spin; Stirling Engines consume heat to spin.
    /// 3. Solar Plates (when `is_day`) and fueled Nuclear Reactors produce heat; heat pipes conduct heat to Heaters.
    /// Returns `(heater_updates, rod_updates, kinetic_updates)` where `kinetic_updates` lists
    /// `(pos, running, target_rpm)` for Motors/Stirling Engines whose running state changed.
    pub fn tick(
        &mut self,
        is_day: bool,
    ) -> (
        Vec<([i32; 3], &'static str)>,
        Vec<([i32; 3], bool)>,
        Vec<([i32; 3], bool, i32)>,
    ) {
        let mut kinetic_updates = Vec::new();
        // 1. Generator Coils push their FE/t into adjacent Carbon Brushes.
        let coil_outputs: Vec<([i32; 3], u64)> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind == MachineKind::GeneratorCoil && n.gen_fe_per_tick > 0)
            .map(|(&p, n)| (p, n.gen_fe_per_tick))
            .collect();
        for (pos, fe) in coil_outputs {
            for [dx, dy, dz] in NEIGHBORS {
                let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if let Some(brush) = self.nodes.get_mut(&nb)
                    && brush.kind == MachineKind::CarbonBrushes
                {
                    let cap = brush.kind.energy_capacity();
                    brush.stored_fe = brush.stored_fe.saturating_add(fe).min(cap);
                    break;
                }
            }
        }

        // 2. Distribute FE across connected energy components (brushes -> energisers).
        let energy_positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind.is_energy_node())
            .map(|(&p, _)| p)
            .collect();
        let mut seen = HashSet::new();
        for pos in energy_positions {
            if !seen.insert(pos) {
                continue;
            }
            let comp = self.energy_component(pos);
            for &p in &comp {
                seen.insert(p);
            }
            let mut pool = 0u64;
            for &p in &comp {
                if let Some(n) = self.nodes.get_mut(&p)
                    && matches!(
                        n.kind,
                        MachineKind::CarbonBrushes | MachineKind::ElectricalConnector
                    )
                {
                    pool = pool.saturating_add(n.stored_fe);
                    n.stored_fe = 0;
                }
            }
            if pool == 0 {
                continue;
            }
            // Feed energisers and motors first.
            for &p in &comp {
                if let Some(n) = self.nodes.get_mut(&p)
                    && matches!(
                        n.kind,
                        MachineKind::BasicEnergiser
                            | MachineKind::AdvancedEnergiser
                            | MachineKind::ReinforcedEnergiser
                            | MachineKind::BasicMotor
                            | MachineKind::AdvancedMotor
                            | MachineKind::ReinforcedMotor
                    )
                {
                    let room = n.kind.energy_capacity().saturating_sub(n.stored_fe);
                    let take = room.min(pool).min(16_384);
                    n.stored_fe += take;
                    pool -= take;
                }
            }
            // Return leftover to carbon brushes.
            for &p in &comp {
                if pool == 0 {
                    break;
                }
                if let Some(n) = self.nodes.get_mut(&p)
                    && n.kind == MachineKind::CarbonBrushes
                {
                    let room = n.kind.energy_capacity().saturating_sub(n.stored_fe);
                    let put = room.min(pool);
                    n.stored_fe += put;
                    pool -= put;
                }
            }
        }

        // 3. Nuclear reactor fuel burn & rod lighting -> heat into nearby Reactor Heat Vents.
        let mut rod_updates = Vec::new();
        let acceptors: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind == MachineKind::ReactorFuelAcceptor)
            .map(|(&p, _)| p)
            .collect();
        let mut active_rod_positions = HashSet::new();
        for pos in acceptors {
            let burning = if let Some(n) = self.nodes.get_mut(&pos) {
                if n.fuel_ticks > 0 {
                    n.fuel_ticks -= 1;
                    true
                } else {
                    false
                }
            } else {
                false
            };
            if burning {
                for dx in -2..=2 {
                    for dy in -2..=2 {
                        for dz in -2..=2 {
                            let p = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                            if self
                                .nodes
                                .get(&p)
                                .is_some_and(|n| n.kind == MachineKind::ReactorRod)
                            {
                                active_rod_positions.insert(p);
                            }
                        }
                    }
                }
            }
        }
        // Active rods generate heat into adjacent Reactor Heat Vents (with neighbor rod bonus).
        let rod_list: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind == MachineKind::ReactorRod)
            .map(|(&p, _)| p)
            .collect();
        for rpos in rod_list {
            let active = active_rod_positions.contains(&rpos);
            let was_active = self.nodes.get(&rpos).is_some_and(|n| n.heat > 0);
            if let Some(n) = self.nodes.get_mut(&rpos) {
                n.heat = if active { 1 } else { 0 };
            }
            if active != was_active {
                rod_updates.push((rpos, active));
            }
            if active {
                let adj_rods = NEIGHBORS
                    .iter()
                    .filter(|[dx, dy, dz]| {
                        active_rod_positions.contains(&[rpos[0] + dx, rpos[1] + dy, rpos[2] + dz])
                    })
                    .count() as u32;
                let heat_out = 10 + adj_rods * 5;
                for [dx, dy, dz] in NEIGHBORS {
                    let nb = [rpos[0] + dx, rpos[1] + dy, rpos[2] + dz];
                    if let Some(vent) = self.nodes.get_mut(&nb)
                        && vent.kind == MachineKind::ReactorHeatVent
                    {
                        vent.heat = vent.heat.saturating_add(heat_out).min(MAX_HEAT);
                    }
                }
            }
        }

        // 4. Solar Heating Plates generate heat during daytime.
        if is_day {
            for node in self.nodes.values_mut() {
                match node.kind {
                    MachineKind::BasicSolarPlate => {
                        node.heat = node.heat.saturating_add(2).min(MAX_HEAT);
                    }
                    MachineKind::AdvancedSolarPlate => {
                        node.heat = node.heat.saturating_add(8).min(MAX_HEAT);
                    }
                    _ => {}
                }
            }
        }

        // 5. Heat conduction across adjacent heat nodes (pipes, pumps, vents, solar plates, heaters).
        let heat_positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind.is_heat_node())
            .map(|(&p, _)| p)
            .collect();
        let mut deltas: HashMap<[i32; 3], i32> = HashMap::new();
        for &pos in &heat_positions {
            let h = self.nodes[&pos].heat;
            if h == 0 {
                continue;
            }
            for [dx, dy, dz] in NEIGHBORS {
                let nb = [pos[0] + dx, pos[1] + dy, pos[2] + dz];
                if let Some(other) = self.nodes.get(&nb)
                    && other.kind.is_heat_node()
                    && h > other.heat + 1
                {
                    let transfer = ((h - other.heat) / 4).max(1) as i32;
                    *deltas.entry(pos).or_default() -= transfer;
                    *deltas.entry(nb).or_default() += transfer;
                }
            }
        }
        let mut heater_updates = Vec::new();
        for pos in heat_positions {
            let delta = deltas.get(&pos).copied().unwrap_or(0);
            if let Some(node) = self.nodes.get_mut(&pos) {
                let old_tier = heater_blaze_state(node.heat);
                let mut next = (node.heat as i32 + delta).clamp(0, MAX_HEAT as i32) as u32;
                // Heaters consume 1 heat/tick to sustain blaze heat.
                if node.kind == MachineKind::Heater && next > 0 {
                    next = next.saturating_sub(1);
                }
                node.heat = next;
                if node.kind == MachineKind::Heater {
                    let new_tier = heater_blaze_state(node.heat);
                    if new_tier != old_tier {
                        heater_updates.push((pos, new_tier));
                    }
                } else if node.kind == MachineKind::StirlingEngine {
                    let now_running = if node.heat >= 20 {
                        node.heat = node.heat.saturating_sub(2);
                        true
                    } else {
                        false
                    };
                    if now_running != node.running {
                        node.running = now_running;
                        kinetic_updates.push((pos, now_running, 16));
                    }
                }
            }
        }

        // 6. Electric Motors consume FE/t proportional to target_rpm.
        let motor_positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind.is_motor())
            .map(|(&p, _)| p)
            .collect();
        for pos in motor_positions {
            if let Some(node) = self.nodes.get_mut(&pos)
                && let Some((_, _, fe_per_rpm)) = node.kind.motor_spec()
            {
                let rpm = node.target_rpm;
                let cost = if rpm == 0 {
                    0
                } else {
                    ((f64::from(rpm.unsigned_abs()) * fe_per_rpm).ceil() as u64).max(1)
                };
                let now_running = if cost > 0 && node.stored_fe >= cost {
                    node.stored_fe -= cost;
                    true
                } else {
                    false
                };
                if now_running != node.running {
                    node.running = now_running;
                    kinetic_updates.push((pos, now_running, rpm));
                }
            }
        }

        (heater_updates, rod_updates, kinetic_updates)
    }

    /// Consume `cost_fe` from an Energiser (and any connected Carbon Brushes in its component).
    pub fn drain_energiser(&mut self, pos: [i32; 3], cost_fe: u64) -> bool {
        let comp = self.energy_component(pos);
        let mut avail = self.nodes.get(&pos).map_or(0, |n| n.stored_fe);
        for &p in &comp {
            if p != pos
                && let Some(n) = self.nodes.get(&p)
                && n.kind == MachineKind::CarbonBrushes
            {
                avail = avail.saturating_add(n.stored_fe);
            }
        }
        if avail < cost_fe {
            return false;
        }
        let mut left = cost_fe;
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
                && n.kind == MachineKind::CarbonBrushes
            {
                let take = n.stored_fe.min(left);
                n.stored_fe -= take;
                left -= take;
            }
        }
        true
    }
}

/// Magnetic strength of each New Age magnet block surrounding a Generator Coil.
pub fn magnet_strength(block_id: &str) -> u32 {
    match block_id {
        "create_new_age:magnetite_block" => 1,
        "create_new_age:redstone_magnet" => 2,
        "create_new_age:layered_magnet" => 4,
        "create_new_age:fluxuated_magnetite" => 8,
        "create_new_age:netherite_magnet" => 16,
        _ => 0,
    }
}

/// Compute FE/t output of a Generator Coil from surrounding magnet strength and rotational RPM.
pub fn generator_fe_per_tick(total_magnet_strength: u32, rpm: f32) -> u64 {
    if total_magnet_strength == 0 || rpm.abs() < 1.0 {
        return 0;
    }
    ((f64::from(total_magnet_strength) * f64::from(rpm.abs())) * 0.25).round() as u64
}

/// Map heat level (0..=1000) on a New Age Heater to its Create Blaze Burner heat tier string.
pub fn heater_blaze_state(heat: u32) -> &'static str {
    match heat {
        0 => "none",
        1..=100 => "smouldering",
        101..=300 => "fading",
        301..=700 => "kindled",
        _ => "seething",
    }
}

/// Built-in energising recipe mapping (`input_item -> (output_item, energy_fe)`).
pub fn builtin_energising(item_id: &str) -> Option<(&'static str, u64)> {
    match item_id {
        "minecraft:iron_ingot" => Some(("create_new_age:overcharged_iron", 1000)),
        "minecraft:gold_ingot" => Some(("create_new_age:overcharged_gold", 2000)),
        "minecraft:diamond" => Some(("create_new_age:overcharged_diamond", 10_000)),
        "create:iron_sheet" => Some(("create_new_age:overcharged_iron_sheet", 1000)),
        "create:golden_sheet" => Some(("create_new_age:overcharged_golden_sheet", 2000)),
        _ => None,
    }
}

/// Energy capacity / rate multiplier for each Energiser tier.
pub fn energiser_tier_name(block_id: &str) -> Option<&'static str> {
    match block_id {
        "create_new_age:basic_energiser" => Some("Basic"),
        "create_new_age:advanced_energiser" => Some("Advanced"),
        "create_new_age:reinforced_energiser" => Some("Reinforced"),
        _ => None,
    }
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generator_feeds_brushes_and_wire_linked_energiser() {
        let mut world = NewAgeWorld::default();
        world.ensure([0, 64, 0], MachineKind::GeneratorCoil).gen_fe_per_tick = 500;
        world.ensure([1, 64, 0], MachineKind::CarbonBrushes);
        world.ensure([1, 65, 0], MachineKind::ElectricalConnector);
        world.ensure([8, 65, 0], MachineKind::ElectricalConnector);
        world.ensure([8, 64, 0], MachineKind::BasicEnergiser);
        world
            .connect([1, 65, 0], [8, 65, 0], WireTier::Copper)
            .unwrap();

        for _ in 0..5 {
            world.tick(true);
        }
        assert_eq!(world.nodes[&[8, 64, 0]].stored_fe, 2500);
        assert!(world.drain_energiser([8, 64, 0], 1000));
        assert_eq!(world.nodes[&[8, 64, 0]].stored_fe, 1500);
        assert!(!world.drain_energiser([8, 64, 0], 5000));
    }

    #[test]
    fn solar_and_reactor_heat_conducts_to_heater() {
        let mut world = NewAgeWorld::default();
        world.ensure([0, 64, 0], MachineKind::AdvancedSolarPlate);
        world.ensure([1, 64, 0], MachineKind::HeatPipe);
        world.ensure([2, 64, 0], MachineKind::Heater);
        for _ in 0..40 {
            world.tick(true);
        }
        assert!(world.nodes[&[2, 64, 0]].heat > 0);
        assert_ne!(heater_blaze_state(world.nodes[&[2, 64, 0]].heat), "none");

        // Nuclear fuel lights rods and heats vent
        world.ensure([10, 64, 0], MachineKind::ReactorFuelAcceptor).fuel_ticks = 100;
        world.ensure([11, 64, 0], MachineKind::ReactorRod);
        world.ensure([12, 64, 0], MachineKind::ReactorHeatVent);
        let (_, rods, _) = world.tick(false);
        assert_eq!(rods, vec![([11, 64, 0], true)]);
        assert!(world.nodes[&[12, 64, 0]].heat >= 10);
    }

    #[test]
    fn motors_and_stirling_engine_report_kinetic_transitions() {
        let mut world = NewAgeWorld::default();
        let motor = world.ensure([0, 64, 0], MachineKind::BasicMotor);
        motor.stored_fe = 16; // 32 RPM * 0.25 = 8 FE/t -> 2 ticks
        let (_, _, k1) = world.tick(false);
        assert_eq!(k1, vec![([0, 64, 0], true, 32)]);
        let (_, _, k2) = world.tick(false);
        assert!(k2.is_empty());
        let (_, _, k3) = world.tick(false);
        assert_eq!(k3, vec![([0, 64, 0], false, 32)]);

        let stirling = world.ensure([2, 64, 0], MachineKind::StirlingEngine);
        stirling.heat = 21;
        let (_, _, s1) = world.tick(false);
        assert_eq!(s1, vec![([2, 64, 0], true, 16)]);
        let (_, _, s2) = world.tick(false);
        assert_eq!(s2, vec![([2, 64, 0], false, 16)]);
    }

    #[test]
    fn computes_magnetic_generator_output_and_heater_tiers() {
        let strength = magnet_strength("create_new_age:netherite_magnet") * 4;
        assert_eq!(strength, 64);
        assert_eq!(generator_fe_per_tick(strength, 64.0), 1024);
        assert_eq!(generator_fe_per_tick(0, 256.0), 0);
        assert_eq!(heater_blaze_state(0), "none");
        assert_eq!(heater_blaze_state(500), "kindled");
        assert_eq!(heater_blaze_state(900), "seething");
    }
}
