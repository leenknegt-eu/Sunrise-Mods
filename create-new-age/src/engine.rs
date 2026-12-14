//! Pure Rust rules for Create: New Age (1:1 energy grid, wires, magnets, heat network, solar, nuclear).

use mod_api::Direction;
use std::collections::{HashMap, HashSet, VecDeque};

/// Custom recipe type declared by Create: New Age.
pub const CNA_RECIPE_TYPE: &str = "create_new_age:energising";

/// Default `suToEnergy` ratio in `CNAConfig` (`15 / 512`).
pub const SU_TO_ENERGY: f64 = 0.029296875;

/// Default plain stress impact per RPM of a Generator Coil (`CNABlocks.GENERATOR_COIL`).
pub const GENERATOR_PLAIN_IMPACT: f32 = 24.0;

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

    pub fn wire_block_id(self) -> &'static str {
        match self {
            Self::Copper => "create_new_age:copper_wire_block",
            Self::OverchargedIron => "create_new_age:overcharged_iron_wire_block",
            Self::OverchargedGolden => "create_new_age:overcharged_golden_wire_block",
            Self::OverchargedDiamond => "create_new_age:overcharged_diamond_wire_block",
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
    StreetLight,
    LampPost,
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
            "create_new_age:street_light" => Some(Self::StreetLight),
            "create_new_age:lamp_post" => Some(Self::LampPost),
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
            Self::StreetLight => "create_new_age:street_light",
            Self::LampPost => "create_new_age:lamp_post",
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

    pub fn is_energiser(self) -> bool {
        matches!(
            self,
            Self::BasicEnergiser | Self::AdvancedEnergiser | Self::ReinforcedEnergiser
        )
    }

    /// `(max_rpm, total_stress_su)` for New Age electric motors (`CNAConfig` defaults).
    pub fn motor_spec(self) -> Option<(i32, f32)> {
        match self {
            Self::BasicMotor => Some((128, 512.0)),
            Self::AdvancedMotor => Some((256, 2_048.0)),
            Self::ReinforcedMotor => Some((256, 8_192.0)),
            _ => None,
        }
    }

    /// FE/t charged by an Energiser at `rpm` (`4^tier * floor(|rpm| * 0.1)`).
    pub fn energiser_rate_at(self, rpm: f32) -> u64 {
        if rpm.abs() < 1.0 {
            return 0;
        }
        let strength = match self {
            Self::BasicEnergiser => 4_u64,
            Self::AdvancedEnergiser => 16_u64,
            Self::ReinforcedEnergiser => 64_u64,
            _ => return 0,
        };
        let steps = (f64::from(rpm.abs()) * 0.1).floor() as u64;
        strength * steps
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
                | Self::StreetLight
                | Self::LampPost
        )
    }

    pub fn has_energy_buffer(self) -> bool {
        self.energy_capacity() > 0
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
            Self::ReinforcedMotor => 128_000,
            Self::StreetLight => 256,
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
    pub redstone_disabled: bool,
    pub mag_impact: f32,
    pub sky_exposed: bool,
    pub pump_dir: Option<Direction>,
    pub contained: bool,
    pub overheat_ticks: u32,
    pub desired_light: u8,
    pub ext_mult: f32,
    pub extra_energy_cap: u64,
    pub stirling_tick: u8,
    /// An Energiser's charge towards the item on the belt or depot below it
    /// (`EnergiserBehaviour.charged`).
    pub belt_charged: u64,
    /// What that item needs (`needed`): an energising recipe's cost times the item's count,
    /// or an FE item's capacity.
    pub belt_needed: u64,
    /// Ticks since the belt last asked (`sinceUpdate`); the charge goes back after
    /// [`BELT_TIMEOUT_TICKS`] without one.
    pub belt_since_update: u32,
    /// Whether it is filling an FE item (`capacitorMode`) rather than running a recipe.
    pub belt_capacitor: bool,
}

impl MachineNode {
    pub fn new(kind: MachineKind) -> Self {
        let target_rpm = if kind.is_motor() {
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
            redstone_disabled: false,
            mag_impact: GENERATOR_PLAIN_IMPACT,
            sky_exposed: false,
            pump_dir: None,
            contained: true,
            overheat_ticks: 0,
            desired_light: 15,
            ext_mult: 1.0,
            extra_energy_cap: 0,
            stirling_tick: 0,
            belt_charged: 0,
            belt_needed: 0,
            belt_since_update: 0,
            belt_capacitor: false,
        }
    }

    /// Marks the belt as having just asked (`sinceUpdate = 10`).
    pub fn belt_touch(&mut self) {
        self.belt_since_update = BELT_TIMEOUT_TICKS;
    }

    /// Forgets the item being charged, keeping none of its charge.
    pub fn belt_reset(&mut self) {
        self.belt_charged = 0;
        self.belt_needed = 0;
        self.belt_since_update = 0;
        self.belt_capacitor = false;
    }

    /// Takes up to `rate` FE from the buffer into the belt charge, as `EnergiserBehaviour.tick`
    /// extracts `min(eSpeed, needed - charged)`. Returns how much moved.
    pub fn belt_extract(&mut self, rate: u64) -> u64 {
        let want = rate.min(self.belt_needed.saturating_sub(self.belt_charged));
        let moved = self.stored_fe.min(want);
        self.stored_fe -= moved;
        self.belt_charged = self.belt_charged.saturating_add(moved);
        moved
    }

    /// A tick without the belt asking: `Some(charge)` once it has been away
    /// [`BELT_TIMEOUT_TICKS`], to go back to the buffer (`internalInsert`). An FE item being
    /// filled keeps its energy, so none goes back for it.
    pub fn belt_idle_tick(&mut self) -> Option<u64> {
        if self.belt_needed == 0 {
            return None;
        }
        self.belt_since_update = self.belt_since_update.saturating_sub(1);
        if self.belt_since_update > 0 {
            return None;
        }
        let refund = if self.belt_capacitor {
            0
        } else {
            self.belt_charged
        };
        self.belt_reset();
        Some(refund)
    }
}

/// Ticks an Energiser keeps its belt charge after the belt stops asking
/// (`EnergiserBehaviour.sinceUpdate = 10`).
pub const BELT_TIMEOUT_TICKS: u32 = 10;

/// What an Energiser shows after moving `moved` FE into the FE item it fills
/// (`EnergiserBehaviour.itemHeld`, capacitor mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapacitorAfter {
    /// The item still has room: its new charge of its capacity.
    Charging { charged: u64, needed: u64 },
    /// The item is full: the machine is reset and its particles shown.
    Full,
}

/// Whether an FE item became full from a charge. Either way the charged item is the one the
/// belt must get back: a full item is not dropped, or the energy just moved into it is lost.
pub fn capacitor_after(stored: u64, moved: u64, capacity: u64) -> CapacitorAfter {
    let charged = stored.saturating_add(moved);
    if charged >= capacity {
        CapacitorAfter::Full
    } else {
        CapacitorAfter::Charging {
            charged,
            needed: capacity,
        }
    }
}

/// What an Energiser does with an item arriving on a belt or depot
/// (`EnergiserBehaviour.itemEnter`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnergiserEnter {
    /// Let it go by.
    Pass,
    /// Hold it and fill it as an FE item (`capacitorMode`), from `stored` of `capacity`.
    Charge { stored: u64, capacity: u64 },
    /// Hold it while the energising recipe costing `cost` FE runs.
    Energise { cost: u64 },
}

/// `itemEnter`: at a standstill nothing happens; an FE item with room is filled first, else
/// an item with an energising recipe is held, and anything else passes.
pub fn energiser_enter(
    speed: f32,
    item_energy: Option<(u64, u64)>,
    recipe_cost: Option<u64>,
) -> EnergiserEnter {
    if speed == 0.0 {
        return EnergiserEnter::Pass;
    }
    if let Some((stored, capacity)) = item_energy
        && stored < capacity
    {
        return EnergiserEnter::Charge { stored, capacity };
    }
    match recipe_cost {
        Some(cost) => EnergiserEnter::Energise { cost },
        None => EnergiserEnter::Pass,
    }
}

/// What one item of an energising recipe needs: its count times the recipe's cost
/// (`needed = count * recipe.getEnergyNeeded()`).
pub fn energiser_needed(count: u32, cost: u64) -> u64 {
    u64::from(count).saturating_mul(cost)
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
            return Err("create_new_age.sunrise.wire.self");
        }
        let d2 = i64::from(a[0] - b[0]).pow(2)
            + i64::from(a[1] - b[1]).pow(2)
            + i64::from(a[2] - b[2]).pow(2);
        let max = i64::from(tier.max_length());
        if d2 > max * max {
            return Err("create_new_age.sunrise.wire.too_far");
        }
        if self
            .links
            .iter()
            .any(|l| (l.a == a && l.b == b) || (l.a == b && l.b == a))
        {
            return Err("create_new_age.sunrise.wire.already_linked");
        }
        self.links.push(WireLink { a, b, tier });
        Ok(())
    }

    /// Compute connected energy component and the maximum per-node transfer rate reaching each node
    /// from any source (`CarbonBrushes` or `ElectricalConnector` with `stored_fe > 0`), enforcing
    /// `WireTier::max_transfer_fe()` across wire links.
    fn energy_component(&self, start: [i32; 3]) -> (Vec<[i32; 3]>, HashMap<[i32; 3], u64>) {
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
        let comp: Vec<[i32; 3]> = seen.into_iter().collect();

        // Compute bottleneck path capacity from every source in `comp` to every node in `comp`.
        let mut best_rate: HashMap<[i32; 3], u64> = HashMap::new();
        let mut bfs = VecDeque::new();
        for &p in &comp {
            if let Some(n) = self.nodes.get(&p)
                && matches!(
                    n.kind,
                    MachineKind::CarbonBrushes | MachineKind::ElectricalConnector
                )
                && n.stored_fe > 0
            {
                best_rate.insert(p, u64::MAX);
                bfs.push_back(p);
            }
        }
        while let Some(cur) = bfs.pop_front() {
            let cur_cap = best_rate[&cur];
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
                {
                    let cand = cur_cap.min(link.tier.max_transfer_fe());
                    if cand > best_rate.get(&nb).copied().unwrap_or(0) {
                        best_rate.insert(nb, cand);
                        bfs.push_back(nb);
                    }
                }
            }
            for [dx, dy, dz] in NEIGHBORS {
                let nb = [cur[0] + dx, cur[1] + dy, cur[2] + dz];
                if self.nodes.get(&nb).is_some_and(|n| n.kind.is_energy_node()) {
                    let cand = cur_cap;
                    if cand > best_rate.get(&nb).copied().unwrap_or(0) {
                        best_rate.insert(nb, cand);
                        bfs.push_back(nb);
                    }
                }
            }
        }

        (comp, best_rate)
    }

    /// Advance one tick.
    /// Returns `(heater_updates, rod_updates, kinetic_updates, street_light_updates, meltdown_positions)`.
    #[allow(clippy::type_complexity)]
    pub fn tick(
        &mut self,
        is_day: bool,
    ) -> (
        Vec<([i32; 3], &'static str)>,
        Vec<([i32; 3], bool)>,
        Vec<([i32; 3], bool, i32)>,
        Vec<([i32; 3], u8)>,
        Vec<[i32; 3]>,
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

        // 2. Distribute FE across connected energy components without ever voiding leftover FE.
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
            let (comp, rate_limit) = self.energy_component(pos);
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
            // Feed energisers, motors, and street lights first, respecting WireTier::max_transfer_fe().
            for &p in &comp {
                if pool == 0 {
                    break;
                }
                let max_rate = rate_limit.get(&p).copied().unwrap_or(0).min(16_384);
                if let Some(n) = self.nodes.get_mut(&p)
                    && matches!(
                        n.kind,
                        MachineKind::BasicEnergiser
                            | MachineKind::AdvancedEnergiser
                            | MachineKind::ReinforcedEnergiser
                            | MachineKind::BasicMotor
                            | MachineKind::AdvancedMotor
                            | MachineKind::ReinforcedMotor
                            | MachineKind::StreetLight
                    )
                {
                    let room = (n.kind.energy_capacity() + n.extra_energy_cap).saturating_sub(n.stored_fe);
                    let take = room.min(pool).min(max_rate);
                    n.stored_fe += take;
                    pool -= take;
                }
            }
            // Return leftover to carbon brushes first, then electrical connectors so nothing is voided.
            for &p in &comp {
                if pool == 0 {
                    break;
                }
                if let Some(n) = self.nodes.get_mut(&p)
                    && n.kind == MachineKind::CarbonBrushes
                {
                    let room = (n.kind.energy_capacity() + n.extra_energy_cap).saturating_sub(n.stored_fe);
                    let put = room.min(pool);
                    n.stored_fe += put;
                    pool -= put;
                }
            }
            for &p in &comp {
                if pool == 0 {
                    break;
                }
                if let Some(n) = self.nodes.get_mut(&p)
                    && n.kind == MachineKind::ElectricalConnector
                {
                    let room = (n.kind.energy_capacity() + n.extra_energy_cap).saturating_sub(n.stored_fe);
                    let put = room.min(pool);
                    n.stored_fe += put;
                    pool -= put;
                }
            }
        }

        // 3. Nuclear reactor fuel burn, rod lighting, and containment/overheat meltdown checks.
        let mut rod_updates = Vec::new();
        let mut meltdowns = Vec::new();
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
        let rod_list: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind == MachineKind::ReactorRod)
            .map(|(&p, _)| p)
            .collect();
        for rpos in rod_list {
            let active = active_rod_positions.contains(&rpos);
            let was_active = self.nodes.get(&rpos).is_some_and(|n| n.heat > 0);
            let contained = self.nodes.get(&rpos).is_none_or(|n| n.contained);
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
                let mut vent_overheated = false;
                for [dx, dy, dz] in NEIGHBORS {
                    let nb = [rpos[0] + dx, rpos[1] + dy, rpos[2] + dz];
                    if let Some(vent) = self.nodes.get_mut(&nb)
                        && vent.kind == MachineKind::ReactorHeatVent
                    {
                        vent.heat = vent.heat.saturating_add(heat_out).min(MAX_HEAT);
                        if vent.heat >= MAX_HEAT {
                            vent_overheated = true;
                        }
                    }
                }
                if (!contained || vent_overheated)
                    && let Some(rod) = self.nodes.get_mut(&rpos)
                {
                    rod.overheat_ticks += 1;
                    if rod.overheat_ticks >= 40 {
                        rod.overheat_ticks = 0;
                        meltdowns.push(rpos);
                    }
                } else if let Some(rod) = self.nodes.get_mut(&rpos) {
                    rod.overheat_ticks = rod.overheat_ticks.saturating_sub(1);
                }
            }
        }

        // 4. Solar Heating Plates generate heat ONLY during daytime AND when exposed to clear sky.
        if is_day {
            for node in self.nodes.values_mut() {
                if !node.sky_exposed {
                    continue;
                }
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

        // 5. Heat conduction across adjacent heat nodes + directional Heat Pump.
        let heat_positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind.is_heat_node())
            .map(|(&p, _)| p)
            .collect();
        let mut deltas: HashMap<[i32; 3], i32> = HashMap::new();
        for &pos in &heat_positions {
            let node = &self.nodes[&pos];
            if node.kind == MachineKind::HeatPump {
                if let Some(out_dir) = node.pump_dir {
                    let out_off = dir_offset(out_dir);
                    let in_off = [-out_off[0], -out_off[1], -out_off[2]];
                    let in_pos = [pos[0] + in_off[0], pos[1] + in_off[1], pos[2] + in_off[2]];
                    let out_pos = [pos[0] + out_off[0], pos[1] + out_off[1], pos[2] + out_off[2]];
                    if let Some(src) = self.nodes.get(&in_pos)
                        && src.kind.is_heat_node()
                        && src.heat > 0
                    {
                        let pull = src.heat.min(16) as i32;
                        *deltas.entry(in_pos).or_default() -= pull;
                        *deltas.entry(pos).or_default() += pull;
                    }
                    if node.heat > 0
                        && let Some(dst) = self.nodes.get(&out_pos)
                        && dst.kind.is_heat_node()
                    {
                        let room = MAX_HEAT.saturating_sub(dst.heat);
                        let push = node.heat.min(room).min(16) as i32;
                        if push > 0 {
                            *deltas.entry(pos).or_default() -= push;
                            *deltas.entry(out_pos).or_default() += push;
                        }
                    }
                }
                continue;
            }
            let h = node.heat;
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
                    node.stirling_tick = (node.stirling_tick + 1) % 20;
                    if node.stirling_tick == 0 {
                        let (now_running, want_rpm) = if node.heat > 100 {
                            node.heat -= 100;
                            (true, 32)
                        } else if node.heat > 50 {
                            node.heat -= 50;
                            (true, 16)
                        } else {
                            (false, 0)
                        };
                        if now_running != node.running || want_rpm != node.target_rpm {
                            node.running = now_running;
                            node.target_rpm = want_rpm;
                            kinetic_updates.push((pos, now_running, want_rpm));
                        }
                    }
                }
            }
        }

        // 6. Electric Motors consume FE/t proportional to total SU * ext_mult, respecting redstone disable.
        let motor_positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind.is_motor())
            .map(|(&p, _)| p)
            .collect();
        for pos in motor_positions {
            if let Some(node) = self.nodes.get_mut(&pos)
                && let Some((_, total_su)) = node.kind.motor_spec()
            {
                let rpm = node.target_rpm;
                let cost = if rpm == 0 {
                    0
                } else {
                    motor_fe_per_tick(total_su, node.ext_mult)
                };
                let now_running = if !node.redstone_disabled && cost > 0 && node.stored_fe >= cost {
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

        // 7. Street Lights draw 1 FE/t when desired_light > 0; drop to 0 when unpowered.
        let mut street_light_updates = Vec::new();
        let light_positions: Vec<[i32; 3]> = self
            .nodes
            .iter()
            .filter(|(_, n)| n.kind == MachineKind::StreetLight)
            .map(|(&p, _)| p)
            .collect();
        for pos in light_positions {
            if let Some(node) = self.nodes.get_mut(&pos) {
                let want = if node.desired_light > 0 && node.stored_fe >= 1 {
                    node.stored_fe -= 1;
                    node.desired_light
                } else {
                    0
                };
                let lit_now = want > 0;
                if lit_now != node.running {
                    node.running = lit_now;
                    street_light_updates.push((pos, want));
                }
            }
        }

        (
            heater_updates,
            rod_updates,
            kinetic_updates,
            street_light_updates,
            meltdowns,
        )
    }

    /// Consume `cost_fe` from an Energiser (and any connected Carbon Brushes in its component).
    pub fn drain_energiser(&mut self, pos: [i32; 3], cost_fe: u64) -> bool {
        let (comp, _) = self.energy_component(pos);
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

pub fn dir_offset(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

/// 24 offsets in the 5x5 ring perpendicular to `axis` (for Generator Coil magnet scanning).
pub fn coil_magnet_ring_offsets(axis: &str) -> Vec<[i32; 3]> {
    let mut out = Vec::with_capacity(24);
    for a in -2..=2 {
        for b in -2..=2 {
            if a == 0 && b == 0 {
                continue;
            }
            let off = match axis {
                "x" => [0, a, b],
                "z" => [a, b, 0],
                _ => [a, 0, b],
            };
            out.push(off);
        }
    }
    out
}

/// Whether `block_id` can act as a reactor containment wall around a `reactor_rod`.
pub fn is_reactor_containment(block_id: &str) -> bool {
    matches!(
        block_id,
        "create_new_age:reactor_casing"
            | "create_new_age:reactor_glass"
            | "create_new_age:reactor_heat_vent"
            | "create_new_age:reactor_fuel_acceptor"
            | "create_new_age:reactor_rod"
    )
}

/// Compute catenary wire ribbon quads between `[0.5, 0.5, 0.5]` and `target_rel + 0.5`.
pub fn catenary_segments(target_rel: [f32; 3], steps: usize) -> Vec<([f32; 3], [f32; 3])> {
    let steps = steps.max(2);
    let len = (target_rel[0] * target_rel[0]
        + target_rel[1] * target_rel[1]
        + target_rel[2] * target_rel[2])
        .sqrt();
    let sag = (len * 0.04).min(0.8);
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

/// Magnetic strength of each New Age magnet block surrounding a Generator Coil.
pub fn magnet_strength(block_id: &str) -> u32 {
    match block_id {
        "create_new_age:magnetite_block" => 1,
        "create_new_age:redstone_magnet" => 2,
        "create_new_age:layered_magnet" => 4,
        "create_new_age:fluxuated_magnetite" => 8,
        "create_new_age:netherite_magnet" => 24,
        _ => 0,
    }
}

/// Total stress impact per RPM of a Generator Coil (`24.0 + sum(magnet_strength)`).
pub fn generator_total_impact(total_magnet_strength: u32) -> f32 {
    GENERATOR_PLAIN_IMPACT + total_magnet_strength as f32
}

/// Compute FE/t output of a Generator Coil from surrounding magnet strength and rotational RPM
/// (`(int)(magnet_strength * |rpm| * suToEnergy)`).
pub fn generator_fe_per_tick(total_magnet_strength: u32, rpm: f32) -> u64 {
    if total_magnet_strength == 0 || rpm.abs() < 1.0 {
        return 0;
    }
    ((f64::from(total_magnet_strength) * f64::from(rpm.abs())) * SU_TO_ENERGY) as u64
}

/// FE/t drawn by an Electric Motor (`ceil(total_su * ext_mult * suToEnergy)`).
pub fn motor_fe_per_tick(total_su: f32, ext_mult: f32) -> u64 {
    ((f64::from(total_su) * f64::from(ext_mult)) * SU_TO_ENERGY)
        .ceil()
        .max(1.0) as u64
}

/// Stress capacity per RPM provided by an Electric Motor (`(total_su * ext_mult) / |rpm|`).
pub fn motor_capacity_per_rpm(total_su: f32, ext_mult: f32, rpm: i32) -> f32 {
    if rpm == 0 {
        0.0
    } else {
        (total_su * ext_mult) / (rpm.unsigned_abs() as f32)
    }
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
    fn generator_feeds_brushes_and_wire_linked_energiser_within_wire_tier() {
        let mut world = NewAgeWorld::default();
        world.ensure([0, 64, 0], MachineKind::GeneratorCoil).gen_fe_per_tick = 2000;
        world.ensure([1, 64, 0], MachineKind::CarbonBrushes);
        world.ensure([1, 65, 0], MachineKind::ElectricalConnector);
        world.ensure([8, 65, 0], MachineKind::ElectricalConnector);
        world.ensure([8, 64, 0], MachineKind::BasicEnergiser);
        world
            .connect([1, 65, 0], [8, 65, 0], WireTier::Copper)
            .unwrap();

        world.tick(true);
        // Copper wire caps transfer at 1,024 FE/t rather than 16,384.
        assert_eq!(world.nodes[&[8, 64, 0]].stored_fe, 1_024);
        assert!(world.drain_energiser([8, 64, 0], 1000));
        assert_eq!(world.nodes[&[8, 64, 0]].stored_fe, 24);
        assert!(!world.drain_energiser([8, 64, 0], 5000));
    }

    #[test]
    fn connector_without_carbon_brushes_does_not_void_leftover_fe() {
        let mut world = NewAgeWorld::default();
        world.ensure([0, 64, 0], MachineKind::ElectricalConnector).stored_fe = 3000;
        world.ensure([5, 64, 0], MachineKind::ElectricalConnector);
        world.ensure([5, 63, 0], MachineKind::BasicEnergiser);
        world
            .connect([0, 64, 0], [5, 64, 0], WireTier::Copper)
            .unwrap();

        world.tick(true);
        // 1,024 FE transferred to energiser; remaining 1,976 FE MUST stay in connector (not voided).
        assert_eq!(world.nodes[&[5, 63, 0]].stored_fe, 1_024);
        let total_connectors: u64 =
            world.nodes[&[0, 64, 0]].stored_fe + world.nodes[&[5, 64, 0]].stored_fe;
        assert_eq!(total_connectors, 1_976);
    }

    #[test]
    fn solar_plates_require_sky_exposure_and_heat_pump_pumps_directionally() {
        let mut world = NewAgeWorld::default();
        world.ensure([0, 64, 0], MachineKind::BasicSolarPlate).sky_exposed = false;
        world.tick(true);
        assert_eq!(world.nodes[&[0, 64, 0]].heat, 0);

        world.nodes.get_mut(&[0, 64, 0]).unwrap().sky_exposed = true;
        world.ensure([1, 64, 0], MachineKind::HeatPump).pump_dir = Some(Direction::East);
        world.ensure([2, 64, 0], MachineKind::HeatPipe);
        for _ in 0..20 {
            world.tick(true);
        }
        assert!(world.nodes[&[2, 64, 0]].heat > 0);
    }

    #[test]
    fn coil_ring_scans_5x5_perpendicular_ring_and_reactor_meltdown_triggers() {
        let ring = coil_magnet_ring_offsets("y");
        assert_eq!(ring.len(), 24);
        assert!(ring.contains(&[2, 0, 2]));
        assert!(!ring.contains(&[0, 0, 0]));
        assert!(ring.iter().all(|[_, y, _]| *y == 0));

        let mut world = NewAgeWorld::default();
        world.ensure([10, 64, 0], MachineKind::ReactorFuelAcceptor).fuel_ticks = 100;
        let rod = world.ensure([11, 64, 0], MachineKind::ReactorRod);
        rod.contained = false;
        let mut meltdowns = Vec::new();
        for _ in 0..45 {
            let (_, _, _, _, m) = world.tick(false);
            meltdowns.extend(m);
        }
        assert!(meltdowns.contains(&[11, 64, 0]));
    }

    #[test]
    fn motors_respect_redstone_and_street_light_draws_fe() {
        let mut world = NewAgeWorld::default();
        let motor = world.ensure([0, 64, 0], MachineKind::BasicMotor);
        motor.stored_fe = 100;
        motor.redstone_disabled = true;
        let (_, _, k1, _, _) = world.tick(false);
        assert!(k1.is_empty());
        assert_eq!(world.nodes[&[0, 64, 0]].stored_fe, 100);

        world.nodes.get_mut(&[0, 64, 0]).unwrap().redstone_disabled = false;
        let (_, _, k2, _, _) = world.tick(false);
        assert_eq!(k2, vec![([0, 64, 0], true, 16)]);
        assert_eq!(world.nodes[&[0, 64, 0]].stored_fe, 85);

        let lamp = world.ensure([3, 64, 0], MachineKind::StreetLight);
        lamp.stored_fe = 1;
        lamp.desired_light = 15;
        let (_, _, _, l1, _) = world.tick(false);
        assert_eq!(l1, vec![([3, 64, 0], 15)]);
        let (_, _, _, l2, _) = world.tick(false);
        assert_eq!(l2, vec![([3, 64, 0], 0)]);
    }

    #[test]
    fn computes_magnetic_generator_output_motor_su_and_heater_tiers() {
        let strength = magnet_strength("create_new_age:netherite_magnet") * 4;
        assert_eq!(strength, 96);
        assert_eq!(generator_total_impact(strength), 120.0);
        assert_eq!(generator_total_impact(0), 24.0);
        // 96 * 64 * 0.029296875 = 180 FE/t
        assert_eq!(generator_fe_per_tick(strength, 64.0), 180);
        assert_eq!(generator_fe_per_tick(0, 256.0), 0);
        assert_eq!(motor_fe_per_tick(512.0, 1.0), 15);
        assert_eq!(motor_fe_per_tick(2048.0, 1.0), 60);
        assert_eq!(motor_fe_per_tick(8192.0, 1.0), 240);
        assert_eq!(motor_capacity_per_rpm(512.0, 1.0, 32), 16.0);
        assert_eq!(motor_capacity_per_rpm(512.0, 2.0, 128), 8.0);
        assert_eq!(MachineKind::BasicEnergiser.energiser_rate_at(256.0), 100);
        assert_eq!(MachineKind::BasicEnergiser.energiser_rate_at(0.0), 0);
        assert_eq!(heater_blaze_state(0), "none");
        assert_eq!(heater_blaze_state(500), "kindled");
        assert_eq!(heater_blaze_state(900), "seething");
        assert_eq!(catenary_segments([8.0, 0.0, 0.0], 8).len(), 8);
    }

    #[test]
    fn stirling_engine_runs_at_16_or_32_rpm_based_on_heat() {
        let mut world = NewAgeWorld::default();
        world.ensure([0, 64, 0], MachineKind::StirlingEngine).heat = 80;
        let mut updates = Vec::new();
        for _ in 0..20 {
            let (_, _, k, _, _) = world.tick(false);
            updates.extend(k);
        }
        assert_eq!(updates, vec![([0, 64, 0], true, 16)]);
        assert_eq!(world.nodes[&[0, 64, 0]].heat, 30);

        world.nodes.get_mut(&[0, 64, 0]).unwrap().heat = 150;
        updates.clear();
        for _ in 0..20 {
            let (_, _, k, _, _) = world.tick(false);
            updates.extend(k);
        }
        assert_eq!(updates, vec![([0, 64, 0], true, 32)]);
        assert_eq!(world.nodes[&[0, 64, 0]].heat, 50);
    }

    #[test]
    fn energiser_enter_fills_fe_items_first_then_runs_recipes() {
        assert_eq!(
            energiser_enter(0.0, Some((1, 2)), Some(5)),
            EnergiserEnter::Pass,
            "a stopped energiser does nothing"
        );
        assert_eq!(
            energiser_enter(16.0, Some((1, 2)), Some(5)),
            EnergiserEnter::Charge {
                stored: 1,
                capacity: 2
            },
            "an FE item with room is filled even when it has a recipe"
        );
        assert_eq!(
            energiser_enter(16.0, Some((2, 2)), Some(5)),
            EnergiserEnter::Energise { cost: 5 },
            "a full FE item falls through to its recipe"
        );
        assert_eq!(
            energiser_enter(16.0, Some((2, 2)), None),
            EnergiserEnter::Pass
        );
        assert_eq!(
            energiser_enter(16.0, None, Some(5)),
            EnergiserEnter::Energise { cost: 5 }
        );
        assert_eq!(energiser_enter(16.0, None, None), EnergiserEnter::Pass);
        assert_eq!(energiser_needed(3, 1_000), 3_000);
    }

    #[test]
    fn a_capacitor_charge_is_kept_whether_or_not_the_item_fills() {
        assert_eq!(
            capacitor_after(10, 5, 100),
            CapacitorAfter::Charging {
                charged: 15,
                needed: 100
            }
        );
        // The ask that fills the item is Full: the machine resets, and the item is returned
        // with its charge (dropping it would lose the moved FE).
        assert_eq!(capacitor_after(90, 10, 100), CapacitorAfter::Full);
        assert_eq!(capacitor_after(100, 0, 100), CapacitorAfter::Full);
    }

    #[test]
    fn energiser_belt_charge_takes_rate_and_times_out_back_into_the_buffer() {
        let mut node = MachineNode::new(MachineKind::BasicEnergiser);
        node.stored_fe = 500;
        node.belt_needed = 300;
        // At most the rate, and at most what is still needed.
        assert_eq!(node.belt_extract(100), 100);
        assert_eq!(node.belt_extract(1_000), 200);
        assert_eq!(node.belt_charged, 300);
        assert_eq!(node.stored_fe, 200);
        assert_eq!(node.belt_extract(100), 0, "nothing more is needed");

        // What the buffer holds is all that can be charged.
        node.belt_needed = 400;
        node.stored_fe = 50;
        assert_eq!(node.belt_extract(1_000), 50);
        assert_eq!(node.belt_charged, 350);
        assert_eq!(node.stored_fe, 0);
        node.belt_charged = 300;
        node.belt_needed = 300;

        node.belt_touch();
        for _ in 1..BELT_TIMEOUT_TICKS {
            assert_eq!(node.belt_idle_tick(), None);
        }
        assert_eq!(node.belt_idle_tick(), Some(300), "the charge goes back");
        assert_eq!(node.belt_charged, 0);
        assert_eq!(node.belt_needed, 0);

        // An FE item being filled keeps its energy: nothing is given back for it.
        node.belt_capacitor = true;
        node.belt_charged = 50;
        node.belt_needed = 100;
        node.belt_touch();
        for _ in 1..BELT_TIMEOUT_TICKS {
            assert_eq!(node.belt_idle_tick(), None);
        }
        assert_eq!(node.belt_idle_tick(), Some(0));
        assert!(!node.belt_capacitor);
    }
}
