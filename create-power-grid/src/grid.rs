//! The in-world electric grid: devices with terminals, wires joining them,
//! and the subnetworks that solve them. A port of the server half of upstream
//! `org.patryk3211.powergrid.electricity.WorldNetworks`, without transmission
//! lines and sub-levels.
//!
//! Every device (a connector, a battery, a gauge...) owns a small circuit of
//! external terminal nodes and internal wires, as upstream's `ElectricBehaviour`
//! and `IElectricEntity.CircuitBuilder` build it. A wire joins two terminal nodes
//! and merges their networks; removing one splits the network into its
//! connected pieces again.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::sim::{Network, NodeId, WireEntry, WireId, WireKind};
use crate::thermal::{self, Heat};
use crate::wire_model::WireItemEntry;

/// A terminal of a device: the block and which of its nodes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Endpoint {
    pub pos: [i32; 3],
    pub terminal: u32,
}

impl Endpoint {
    pub fn new(pos: [i32; 3], terminal: u32) -> Self {
        Self { pos, terminal }
    }
}

/// What a device is, upstream's block entity class.
#[derive(Clone, Debug, PartialEq)]
pub enum DeviceKind {
    /// A wire post: one terminal, no internal circuit.
    Connector,
    /// One terminal wired to the solver's ground with a fixed resistance.
    Ground { resistance: f64 },
    /// A grounding rod: one terminal wired to the solver's ground through a
    /// switched wire whose resistance follows the ground it is planted in.
    GroundRod,
    /// A resistor between two terminals.
    Resistor { resistance: f64 },
    /// A voltage source between a positive and a negative terminal.
    VoltageSource { voltage: f64, resistance: f64 },
    /// A switch between two terminals.
    Switch { resistance: f64, on: bool },
    /// A fuse between two terminals: it blows above its maximum current.
    Fuse { resistance: f64, max_current: f64 },
    /// The power gauge: a series ammeter and a shunt voltmeter, upstream
    /// `PowerGaugeBlockEntity.buildCircuit`.
    PowerMeter { series: f64, shunt: f64 },
    /// The energy meter: a series ammeter and a shunt voltmeter, integrating
    /// their product, upstream `EnergyMeterBlockEntity`.
    EnergyMeter {
        series: f64,
        shunt: f64,
        /// The Wh display flag, which is also the counter's unit.
        wh: bool,
    },
    /// The acid battery: a voltage source whose voltage and resistance follow
    /// its charge (see [`crate::battery`]).
    Battery,
    /// The basin heater: a heating coil whose temperature Create's boilers
    /// read (see [`crate::basin_heater`]).
    BasinHeater,
    /// The heating coil: it heats the air of a fan (see [`crate::heating_coil`]).
    HeatingCoil,
    /// The commutator: two terminals joined through a generator coupling, whose
    /// rotor is the rotor assembly's (`GeneratorCoupling`).
    Commutator { resistance: f64, inertia: f32 },
    /// The electric motor: a coil resistor its speed is computed from.
    ElectricMotor { resistance: f64 },
    /// The constant speed motor: a coil resistor and the speed setting.
    ConstantSpeedMotor { resistance: f64, speed: i32 },
    /// A winding: an LR series coil whose field the generator rotors read.
    Winding {
        resistance: f64,
        inductance: f64,
        /// The winding's magnetic axis: 0 x, 1 y, 2 z
        /// (`WindingBlock.getMagneticAxis`).
        magnetic_axis: usize,
    },
}

impl DeviceKind {
    /// How it warms, for a device that does.
    pub fn thermal(&self) -> Option<&'static thermal::Spec> {
        match self {
            DeviceKind::BasinHeater => Some(&thermal::BASIN_HEATER),
            DeviceKind::HeatingCoil => Some(&thermal::HEATING_COIL),
            _ => None,
        }
    }
}

/// Per-device state that survives rebuilds.
#[derive(Clone, Debug, Default)]
pub enum DeviceState {
    #[default]
    None,
    Battery {
        energy: f64,
    },
    EnergyMeter {
        energy: f64,
        last: f64,
    },
    /// A motor's speed average and the speed it last generated.
    Motor {
        avg_speed: f32,
        generated_speed: f32,
    },
    /// The constant speed motor's speed average and generated stress.
    ConstantSpeedMotor {
        avg_speed: f32,
        generated_su: f32,
    },
    /// A basin heater's or heating coil's temperature.
    Heater(Heat),
}

/// One block of a generator rotor assembly, upstream `IRotorAssemblyPart`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RotorPart {
    /// The inertia this block adds (`IRotorAssemblyPart.getInertia`).
    pub inertia: f32,
    /// The winding resistance this block adds (an induction rotor's 0.5, a
    /// large one's 2.0, a commutator's or clutch's none).
    pub resistance: f64,
    /// The field the block's windings multiply (`fieldMultiplier`).
    pub field_multiplier: f32,
    /// Whether the block samples windings on the four sides around its axis
    /// (a large induction rotor samples twelve).
    pub large: bool,
    /// The axis it turns on: 0 x, 1 y, 2 z.
    pub axis: usize,
}

impl RotorPart {
    /// A plain rotor or clutch segment: inertia only.
    pub fn plain(inertia: f32, axis: usize) -> Self {
        Self {
            inertia,
            resistance: 0.0,
            field_multiplier: 0.0,
            large: false,
            axis,
        }
    }

    /// An induction rotor segment.
    pub fn induction(
        inertia: f32,
        resistance: f64,
        multiplier: f32,
        large: bool,
        axis: usize,
    ) -> Self {
        Self {
            inertia,
            resistance,
            field_multiplier: multiplier,
            large,
            axis,
        }
    }
}

/// A device's circuit: its external terminal nodes and everything it built.
#[derive(Clone, Debug, Default)]
pub struct Circuit {
    /// The external nodes, in terminal order.
    pub terminals: Vec<NodeId>,
    /// Every node of the circuit, terminals included.
    pub nodes: Vec<NodeId>,
    /// Every internal wire.
    pub wires: Vec<WireId>,
}

/// A device's circuit in the grid.
#[derive(Clone, Debug)]
pub struct Device {
    pub kind: DeviceKind,
    pub circuit: Circuit,
    pub state: DeviceState,
}

/// A wire between two endpoints.
#[derive(Clone, Debug)]
pub struct WireLink {
    pub a: Endpoint,
    pub b: Endpoint,
    pub entry: WireItemEntry,
    /// Wire items used, `ceil(length * itemsPerMeter)`.
    pub count: i32,
    /// Length in meters.
    pub length: f64,
    /// The wire in its subnetwork, when both endpoints are resolved.
    pub sim_wire: Option<WireId>,
    /// Wire temperature in degrees Celsius, `BaseWireEntity.TEMPERATURE`.
    pub temperature: f64,
    /// Ticks spent above the overheat temperature, `BaseWireEntity.OVERHEAT_TICKS`.
    pub overheat_ticks: i32,
}

impl WireLink {
    pub fn key(&self) -> (Endpoint, Endpoint) {
        ordered(self.a, self.b)
    }

    pub fn thermal_mass(&self) -> f64 {
        self.entry.thermal_mass * self.count.max(1) as f64
    }

    pub fn dissipation_factor(&self) -> f64 {
        self.entry.dissipation_factor() * self.count.max(1) as f64
    }

    pub fn resistance(&self) -> f64 {
        self.entry.resistance(self.count)
    }
}

/// The wire overheat temperature, `BaseWireEntity.overheatTemperature`.
pub const OVERHEAT_TEMPERATURE: f64 = 175.0;
/// Ticks above it before a wire is considered overheated,
/// `ThermalBehaviour.OVERHEAT_TICKS`.
pub const OVERHEAT_TICKS: i32 = 2;
/// The absolute zero in Celsius, `ThermalBehaviour.ABSOLUTE_ZERO`.
pub const ABSOLUTE_ZERO: f64 = -273.15;
/// `CGenerator.rotorAssemblyMaxSize`: the longest rotor assembly.
pub const ROTOR_ASSEMBLY_MAX_SIZE: usize = 8;

/// The ambient temperature from a biome's base temperature,
/// `ThermalBehaviour.getAmbientTemperature`.
pub fn ambient_temperature(biome_base_temperature: f64) -> f64 {
    13.65 * biome_base_temperature + 7.1
}

fn ordered(a: Endpoint, b: Endpoint) -> (Endpoint, Endpoint) {
    if a <= b { (a, b) } else { (b, a) }
}

/// `WindingBlockEntity.fieldCalc`: a field whose sign flipped from the
/// previous one is emitted as a thousandth with the new sign, so it does not
/// pass through zero.
pub fn smoothed_field(previous: f64, field: f64) -> f64 {
    if previous * field < 0.0 {
        0.001 * field.signum()
    } else {
        field
    }
}

/// What a wire's thermal update decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermalOutcome {
    /// The wire is fine.
    Ok,
    /// The wire has been above its overheat temperature long enough.
    Overheated,
}

/// One wire's thermal step, `BaseWireEntity.temperatureUpdate`:
/// `energy = I^2 * R / 20` of Joule heat, minus dissipation to ambient, then
/// `temperature += energy / thermalMass`.
pub fn thermal_step(
    link: &mut WireLink,
    current: f64,
    ambient: f64,
    overheating_enabled: bool,
) -> ThermalOutcome {
    if !overheating_enabled {
        return ThermalOutcome::Ok;
    }
    let overheated = link.overheat_ticks >= OVERHEAT_TICKS;
    if overheated {
        return ThermalOutcome::Overheated;
    }
    let temperature = link.temperature;
    let mut energy = current * current * link.resistance() / 20.0;
    energy -= link.dissipation_factor() * (temperature - ambient) / 20.0;
    link.temperature = temperature + energy / link.thermal_mass();
    if link.temperature > OVERHEAT_TEMPERATURE && energy > 0.0 {
        link.overheat_ticks += 1;
    } else if energy <= 0.0 {
        link.overheat_ticks = 0;
        if link.temperature > OVERHEAT_TEMPERATURE + 10.0 {
            link.temperature = OVERHEAT_TEMPERATURE + 10.0;
        }
    }
    if link.overheat_ticks >= OVERHEAT_TICKS {
        ThermalOutcome::Overheated
    } else {
        ThermalOutcome::Ok
    }
}

/// A dimension's electric grid, upstream `WorldNetworks` without transmission
/// lines, sub-levels or client synchronization.
#[derive(Default)]
pub struct WorldGrid {
    networks: Vec<Option<Network>>,
    /// Which subnetwork holds each node.
    node_network: HashMap<NodeId, usize>,
    /// Which subnetwork holds each wire, the wire half of `node_network`.
    wire_network: HashMap<WireId, usize>,
    /// Devices by position.
    devices: BTreeMap<[i32; 3], Device>,
    /// Wires by their ordered endpoint pair.
    wires: BTreeMap<(Endpoint, Endpoint), WireLink>,
    /// Nodes standing in for endpoints whose device is not loaded,
    /// upstream's `globalExternalNodes`.
    pending: HashMap<Endpoint, NodeId>,
    /// Generator rotor assembly parts by position, `IRotorAssemblyPart`.
    rotor_parts: BTreeMap<[i32; 3], RotorPart>,
    /// Every winding block position and the main multipart that owns its coil,
    /// `WindingBlock.getMainBlockPos` (parts 1 and 2 of a line share part 0's
    /// coil).
    winding_parts: BTreeMap<[i32; 3], [i32; 3]>,
    /// Wires that were cut, burnt or lost an end: one saved before can't bring them back.
    gone: std::collections::HashSet<(Endpoint, Endpoint)>,
    /// Devices that blew up, until the level is told.
    overheated: Vec<[i32; 3]>,
}

impl WorldGrid {
    pub fn new() -> Self {
        Self::default()
    }

    // ---- networks ----

    fn new_network(&mut self) -> usize {
        let index = self.networks.iter().position(Option::is_none).unwrap_or(self.networks.len());
        let mut network = Network::new(true);
        // One world tick is one micro tick unless a caller splits it.
        network.current_multi_tick = 1;
        if index == self.networks.len() {
            self.networks.push(Some(network));
        } else {
            self.networks[index] = Some(network);
        }
        index
    }

    pub fn network(&self, index: usize) -> Option<&Network> {
        self.networks.get(index).and_then(Option::as_ref)
    }

    pub fn network_mut(&mut self, index: usize) -> Option<&mut Network> {
        self.networks.get_mut(index).and_then(Option::as_mut)
    }

    pub fn network_of_node(&self, node: NodeId) -> Option<usize> {
        self.node_network.get(&node).copied()
    }

    pub fn live_networks(&self) -> usize {
        self.networks.iter().filter(|n| n.is_some()).count()
    }

    /// Merges `other` into `target`, keeping every node's handle, and returns
    /// the surviving network index.
    fn merge_networks(&mut self, a: usize, b: usize) -> usize {
        if a == b {
            return a;
        }
        let size_a = self.networks[a].as_ref().map(Network::size).unwrap_or(0);
        let size_b = self.networks[b].as_ref().map(Network::size).unwrap_or(0);
        let (target, source) = if size_a >= size_b { (a, b) } else { (b, a) };
        let Some(mut source_network) = self.networks[source].take() else {
            return target;
        };
        if let Some(target_network) = self.networks[target].as_mut() {
            target_network.merge(&mut source_network);
            for (node, _) in target_network.nodes.iter() {
                self.node_network.insert(node, target);
            }
            for wire in &target_network.wire_order {
                self.wire_network.insert(*wire, target);
            }
        }
        target
    }

    /// Splits a subnetwork into its connected pieces after a wire was lost.
    fn split_network(&mut self, index: usize) {
        let Some(network) = self.networks[index].as_ref() else {
            return;
        };
        let components = network.components();
        if components.len() <= 1 {
            return;
        }
        let mut network = self.networks[index].take().expect("checked");
        let mut extracted = Vec::new();
        for (i, (nodes, wires)) in components.into_iter().enumerate() {
            if i == 0 {
                continue;
            }
            let piece = network.extract(&nodes, &wires);
            extracted.push((nodes, piece));
        }
        self.networks[index] = Some(network);
        // Reindex the piece that stayed.
        if let Some(net) = self.networks[index].as_ref() {
            for (node, _) in net.nodes.iter() {
                self.node_network.insert(node, index);
            }
            for wire in &net.wire_order {
                self.wire_network.insert(*wire, index);
            }
        }
        for (nodes, piece) in extracted {
            let new = self.new_network();
            self.networks[new] = Some(piece);
            for node in nodes {
                self.node_network.insert(node, new);
            }
            if let Some(net) = self.networks[new].as_ref() {
                for wire in &net.wire_order {
                    self.wire_network.insert(*wire, new);
                }
            }
        }
    }

    // ---- devices ----

    pub fn device(&self, pos: [i32; 3]) -> Option<&Device> {
        self.devices.get(&pos)
    }

    pub fn device_mut(&mut self, pos: [i32; 3]) -> Option<&mut Device> {
        self.devices.get_mut(&pos)
    }

    pub fn device_network(&self, pos: [i32; 3]) -> Option<usize> {
        let device = self.devices.get(&pos)?;
        let node = *device.circuit.terminals.first()?;
        self.node_network.get(&node).copied()
    }

    /// Registers a device's circuit, building it in a network of its own. An
    /// already-registered device keeps its circuit.
    pub fn register_device(&mut self, pos: [i32; 3], kind: DeviceKind) -> usize {
        if let Some(existing) = self.device_network(pos) {
            return existing;
        }
        let network_index = self.new_network();
        let network = self.networks[network_index].as_mut().expect("fresh");
        let circuit = build_circuit(network, &kind);
        for node in &circuit.nodes {
            self.node_network.insert(*node, network_index);
        }
        self.devices.insert(pos, Device { kind, circuit, state: DeviceState::None });
        // A terminal that a wire already reached while its device was
        // unloaded had a placeholder node: migrate the wires onto the real
        // one, upstream's `addAndMigrateNode`.
        let pending: Vec<(Endpoint, NodeId)> = self
            .pending
            .iter()
            .filter(|(endpoint, _)| endpoint.pos == pos)
            .map(|(endpoint, node)| (*endpoint, *node))
            .collect();
        for (endpoint, placeholder) in pending {
            let Some(new_node) = self
                .devices
                .get(&pos)
                .and_then(|device| device.circuit.terminals.get(endpoint.terminal as usize))
                .copied()
            else {
                self.pending.remove(&endpoint);
                continue;
            };
            let Some(placeholder_network) = self.node_network.get(&placeholder).copied() else {
                self.pending.remove(&endpoint);
                continue;
            };
            let device_network = self
                .node_network
                .get(&new_node)
                .copied()
                .unwrap_or(network_index);
            let merged = self.merge_networks(device_network, placeholder_network);
            let keys: Vec<(Endpoint, Endpoint)> = self
                .wires
                .iter()
                .filter(|(_, link)| {
                    (link.a.pos == pos && link.a.terminal == endpoint.terminal)
                        || (link.b.pos == pos && link.b.terminal == endpoint.terminal)
                })
                .map(|(key, _)| *key)
                .collect();
            for key in keys {
                let Some(link) = self.wires.get(&key) else {
                    continue;
                };
                let Some(wire) = link.sim_wire else {
                    continue;
                };
                if let Some(network) = self.networks[merged].as_mut()
                    && let Some(entry) = network.wires.get(wire)
                {
                    let n1 = if entry.node1 == Some(placeholder) {
                        Some(new_node)
                    } else {
                        entry.node1
                    };
                    let n2 = if entry.node2 == Some(placeholder) {
                        Some(new_node)
                    } else {
                        entry.node2
                    };
                    network.set_wire_nodes(wire, n1, n2);
                }
            }
            if let Some(network) = self.networks[merged].as_mut() {
                network.remove_node(placeholder);
            }
            self.node_network.remove(&placeholder);
            self.pending.remove(&endpoint);
            self.split_network(merged);
        }
        let final_network = self.device_network(pos).unwrap_or(network_index);
        if let Some(device) = self.devices.get(&pos) {
            for wire in &device.circuit.wires {
                self.wire_network.insert(*wire, final_network);
            }
        }
        final_network
    }

    /// Removes a device: its wires, its circuit and finally a split of what
    /// is left.
    pub fn remove_device(&mut self, pos: [i32; 3]) {
        let Some(device) = self.devices.remove(&pos) else {
            return;
        };
        for wire in &device.circuit.wires {
            self.wire_network.remove(wire);
        }
        // Drop every wire touching the device.
        let touching: Vec<(Endpoint, Endpoint)> = self
            .wires
            .iter()
            .filter(|((a, b), _)| a.pos == pos || b.pos == pos)
            .map(|(key, _)| *key)
            .collect();
        for (a, b) in touching {
            self.disconnect(a, b);
        }
        // Remove the internal wires and nodes from their network.
        let network_index = device
            .circuit
            .terminals
            .first()
            .and_then(|node| self.node_network.get(node).copied());
        if let Some(index) = network_index
            && let Some(network) = self.networks[index].as_mut()
        {
            for wire in &device.circuit.wires {
                network.remove_wire(*wire);
            }
            for node in &device.circuit.nodes {
                network.remove_node(*node);
                self.node_network.remove(node);
            }
        }
        if let Some(index) = network_index {
            self.split_network(index);
        }
    }

    /// Sets a switch device's state.
    pub fn set_switch(&mut self, pos: [i32; 3], on: bool) {
        let Some(device) = self.devices.get(&pos) else {
            return;
        };
        let DeviceKind::Switch { .. } = device.kind else {
            return;
        };
        // The device's own wire, not the first wire touching its terminal: a
        // wire to an unloaded endpoint can sit earlier in the network's order.
        let Some(wire) = device.circuit.wires.first().copied() else {
            return;
        };
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut() {
            crate::sim::wire::SwitchedState::set_state(network, wire, on);
        }
        if let Some(device) = self.devices.get_mut(&pos)
            && let DeviceKind::Switch { on: state, .. } = &mut device.kind
        {
            *state = on;
        }
    }

    /// Sets a resistor device's resistance (the power resistor's setting),
    /// `ElectricWire.setResistance` on its own wire.
    pub fn set_device_resistance(&mut self, pos: [i32; 3], resistance: f64) {
        let Some(wire) = self.device_wire(pos, 0) else {
            return;
        };
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut() {
            crate::sim::wire::set_wire_resistance(network, wire, resistance);
        }
        if let Some(device) = self.devices.get_mut(&pos)
            && let DeviceKind::Resistor { resistance: current } = &mut device.kind
        {
            *current = resistance;
        }
    }

    /// Sets a voltage source's voltage, `ProvidedVoltageSourceCoupling.setVoltage`.
    pub fn set_device_voltage(&mut self, pos: [i32; 3], voltage: f64) {
        let Some(coupling) = self.device_node(pos, 2) else {
            return;
        };
        self.set_voltage(coupling, voltage);
        if let Some(device) = self.devices.get_mut(&pos)
            && let DeviceKind::VoltageSource { voltage: current, .. } = &mut device.kind
        {
            *current = voltage;
        }
    }

    /// Sets the shunt resistance of a power or energy meter (wire 1).
    pub fn set_device_shunt(&mut self, pos: [i32; 3], resistance: f64) {
        let Some(wire) = self.device_wire(pos, 1) else {
            return;
        };
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut() {
            crate::sim::wire::set_wire_resistance(network, wire, resistance);
        }
        if let Some(device) = self.devices.get_mut(&pos) {
            match &mut device.kind {
                DeviceKind::PowerMeter { shunt, .. } | DeviceKind::EnergyMeter { shunt, .. } => {
                    *shunt = resistance;
                }
                _ => {}
            }
        }
    }

    /// Sets a fuse's maximum current (`ScrollValueBehaviour`).
    pub fn set_fuse_rating(&mut self, pos: [i32; 3], max_current: f64) {
        let Some(wire) = self.device_wire(pos, 0) else {
            return;
        };
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut()
            && let Some(entry) = network.wires.get_mut(wire)
            && let WireKind::FuseSwitch(fuse) = &mut entry.kind
        {
            fuse.max_current = max_current;
        }
        if let Some(device) = self.devices.get_mut(&pos)
            && let DeviceKind::Fuse { max_current: current, .. } = &mut device.kind
        {
            *current = max_current;
        }
    }

    /// A fuse's state: upstream's `FuseState` ordinal (open, closed, blown).
    pub fn fuse_state(&self, pos: [i32; 3]) -> Option<i32> {
        let wire = self.device_wire(pos, 0)?;
        let entry = self.wire_entry(wire)?;
        let WireKind::FuseSwitch(fuse) = &entry.kind else {
            return None;
        };
        Some(if fuse.blown {
            crate::settings::FUSE_BLOWN
        } else if fuse.switched.on {
            crate::settings::FUSE_CLOSED
        } else {
            crate::settings::FUSE_OPEN
        })
    }

    /// Sets a fuse's state, `FuseHolderBlockEntity.setState`: the wire closes
    /// only while the state is closed.
    pub fn set_fuse_state(&mut self, pos: [i32; 3], state: i32) {
        let Some(wire) = self.device_wire(pos, 0) else {
            return;
        };
        let closed = state == crate::settings::FUSE_CLOSED;
        let blown = state == crate::settings::FUSE_BLOWN;
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut() {
            crate::sim::wire::SwitchedState::set_state(network, wire, closed);
            if let Some(entry) = network.wires.get_mut(wire)
                && let WireKind::FuseSwitch(fuse) = &mut entry.kind
            {
                fuse.blown = blown;
                fuse.was_disconnected = !closed;
            }
        }
    }

    /// The energy meter's counter and its previous value.
    pub fn energy_meter(&self, pos: [i32; 3]) -> Option<(f64, f64)> {
        match self.devices.get(&pos)?.state {
            DeviceState::EnergyMeter { energy, last } => Some((energy, last)),
            _ => None,
        }
    }

    /// Writes the energy meter's counter, as its menu or a load does.
    pub fn set_energy_meter(&mut self, pos: [i32; 3], energy: f64, last: f64) {
        let Some(device) = self.devices.get_mut(&pos) else {
            return;
        };
        if matches!(device.kind, DeviceKind::EnergyMeter { .. }) {
            device.state = DeviceState::EnergyMeter { energy, last };
        }
    }

    /// The energy meter's Wh flag.
    pub fn energy_meter_precision(&self, pos: [i32; 3]) -> Option<bool> {
        match self.devices.get(&pos)?.kind {
            DeviceKind::EnergyMeter { wh, .. } => Some(wh),
            _ => None,
        }
    }

    pub fn set_energy_meter_precision(&mut self, pos: [i32; 3], wh: bool) {
        if let Some(device) = self.devices.get_mut(&pos)
            && let DeviceKind::EnergyMeter { wh: current, .. } = &mut device.kind
        {
            *current = wh;
        }
    }

    /// One current and potential difference of a wire after a solve.
    pub fn wire_current_voltage(&self, wire: WireId) -> Option<(f64, f64)> {
        let index = self.network_holding_wire(wire)?;
        let network = self.networks.get(index)?.as_ref()?;
        Some((network.wire_current(wire), network.wire_potential_difference(wire)))
    }

    /// Integrates every energy meter after a solve,
    /// `EnergyMeterBlockEntity.tick`: the series current times the shunt
    /// voltage.
    fn tick_energy_meters(&mut self) {
        let positions: Vec<[i32; 3]> = self
            .devices
            .iter()
            .filter(|(_, device)| matches!(device.kind, DeviceKind::EnergyMeter { .. }))
            .map(|(pos, _)| *pos)
            .collect();
        for pos in positions {
            let (Some(series), Some(shunt)) = (self.device_wire(pos, 0), self.device_wire(pos, 1)) else {
                continue;
            };
            let Some((current, _)) = self.wire_current_voltage(series) else {
                continue;
            };
            let Some((_, voltage)) = self.wire_current_voltage(shunt) else {
                continue;
            };
            let wh = match self.devices.get(&pos).map(|device| &device.kind) {
                Some(DeviceKind::EnergyMeter { wh, .. }) => *wh,
                _ => false,
            };
            let DeviceState::EnergyMeter { energy, .. } = self
                .devices
                .get(&pos)
                .map(|device| device.state.clone())
                .unwrap_or_default()
            else {
                continue;
            };
            // `lastEnergy = energy` before the new power is added.
            let mut last = energy;
            let mut energy = crate::settings::energy_meter_step(energy, current, voltage, wh);
            crate::settings::energy_meter_wrap(&mut energy, &mut last);
            if let Some(device) = self.devices.get_mut(&pos) {
                device.state = DeviceState::EnergyMeter { energy, last };
            }
        }
    }

    // ---- wires ----

    pub fn wire(&self, a: Endpoint, b: Endpoint) -> Option<&WireLink> {
        self.wires.get(&ordered(a, b))
    }

    pub fn wire_mut(&mut self, a: Endpoint, b: Endpoint) -> Option<&mut WireLink> {
        self.wires.get_mut(&ordered(a, b))
    }

    pub fn wires(&self) -> impl Iterator<Item = &WireLink> {
        self.wires.values()
    }

    pub fn wire_count(&self) -> usize {
        self.wires.len()
    }

    fn terminal_node(&mut self, endpoint: Endpoint, network_hint: Option<usize>) -> Option<NodeId> {
        if let Some(device) = self.devices.get(&endpoint.pos) {
            return device.circuit.terminals.get(endpoint.terminal as usize).copied();
        }
        if let Some(node) = self.pending.get(&endpoint) {
            return Some(*node);
        }
        let network = match network_hint {
            Some(index) => index,
            None => self.new_network(),
        };
        let node = self.networks[network].as_mut()?.add_floating_node();
        self.node_network.insert(node, network);
        self.pending.insert(endpoint, node);
        Some(node)
    }

    /// Joins two terminals with a wire. The endpoints must be distinct
    /// terminals; a wire already between them is replaced.
    pub fn connect(&mut self, a: Endpoint, b: Endpoint, entry: WireItemEntry, length: f64) -> bool {
        if a == b || a.pos == b.pos && a.terminal == b.terminal {
            return false;
        }
        if self.wires.contains_key(&ordered(a, b)) {
            return false;
        }
        let hint_a = self.device_network(a.pos);
        let hint_b = self.device_network(b.pos);
        let hint = hint_a.or(hint_b);
        let Some(node_a) = self.terminal_node(a, hint) else {
            return false;
        };
        let hint = self.node_network.get(&node_a).copied().or(hint);
        let Some(node_b) = self.terminal_node(b, hint) else {
            return false;
        };
        let (Some(net_a), Some(net_b)) = (
            self.node_network.get(&node_a).copied(),
            self.node_network.get(&node_b).copied(),
        ) else {
            return false;
        };
        let merged = self.merge_networks(net_a, net_b);
        let count = entry.item_count(length);
        let link = WireLink {
            a,
            b,
            entry,
            count,
            length,
            sim_wire: None,
            temperature: ambient_temperature(0.8),
            overheat_ticks: 0,
        };
        let resistance = link.resistance();
        let sim_wire = self.networks[merged]
            .as_mut()
            .map(|network| network.add_wire(WireKind::resistor(resistance), Some(node_a), Some(node_b)));
        let Some(sim_wire) = sim_wire else {
            return false;
        };
        let mut link = link;
        link.sim_wire = Some(sim_wire);
        self.wires.insert(ordered(a, b), link);
        self.gone.remove(&ordered(a, b));
        self.wire_network.insert(sim_wire, merged);
        true
    }

    /// Brings back a wire one of its ends saved, unless it is gone since.
    pub fn restore(&mut self, a: Endpoint, b: Endpoint, entry: WireItemEntry, length: f64) -> bool {
        !self.gone.contains(&ordered(a, b)) && self.connect(a, b, entry, length)
    }

    /// Whether a device is here that has this terminal.
    pub fn has_terminal(&self, at: Endpoint) -> bool {
        self.devices
            .get(&at.pos)
            .is_some_and(|device| (at.terminal as usize) < device.circuit.terminals.len())
    }

    /// Removes the wire between two terminals and splits what it held together.
    pub fn disconnect(&mut self, a: Endpoint, b: Endpoint) -> bool {
        let key = ordered(a, b);
        let Some(link) = self.wires.remove(&key) else {
            return false;
        };
        self.gone.insert(key);
        let network_index = link.sim_wire.and_then(|wire| self.network_holding_wire(wire));
        if let Some(wire) = link.sim_wire {
            self.wire_network.remove(&wire);
        }
        if let (Some(index), Some(wire)) = (network_index, link.sim_wire)
            && let Some(network) = self.networks[index].as_mut()
        {
            network.remove_wire(wire);
        }
        if let Some(index) = network_index {
            self.split_network(index);
        }
        // Pending placeholder nodes with no wires left are dropped.
        for endpoint in [a, b] {
            if self.devices.contains_key(&endpoint.pos) {
                continue;
            }
            let still_used = self.wires.values().any(|link| {
                (link.a.pos == endpoint.pos && link.a.terminal == endpoint.terminal)
                    || (link.b.pos == endpoint.pos && link.b.terminal == endpoint.terminal)
            });
            if !still_used
                && let Some(node) = self.pending.remove(&endpoint)
            {
                if let Some(index) = self.node_network.remove(&node)
                    && let Some(network) = self.networks[index].as_mut()
                {
                    network.remove_node(node);
                    self.split_network(index);
                }
            }
        }
        true
    }

    // ---- solving ----

    /// Prepares and solves every subnetwork once, then updates wire heat.
    /// `ambient` gives the ambient temperature at a position.
    pub fn tick(
        &mut self,
        overheating_enabled: bool,
        ambient: impl Fn([i32; 3]) -> f64,
    ) -> Vec<ThermalOutcome> {
        for network in self.networks.iter_mut().flatten() {
            if network.is_empty() {
                continue;
            }
            network.calculate(1);
        }
        self.tick_batteries();
        self.tick_energy_meters();
        self.tick_heaters(&ambient);
        let mut outcomes = Vec::new();
        let keys: Vec<(Endpoint, Endpoint)> = self.wires.keys().copied().collect();
        for key in keys {
            let current = self
                .wires
                .get(&key)
                .and_then(|link| link.sim_wire)
                .and_then(|wire| {
                    let index = self.network_holding_wire(wire)?;
                    Some(self.networks.get(index)?.as_ref()?.wire_current(wire))
                })
                .unwrap_or(0.0);
            if let Some(link) = self.wires.get_mut(&key) {
                let where_ = link.a.pos;
                let outcome = thermal_step(link, current, ambient(where_), overheating_enabled);
                outcomes.push(outcome);
            }
        }
        outcomes
    }

    /// Drops every overheated wire, as upstream's wire entities burn away.
    pub fn drop_overheated(&mut self) -> Vec<(Endpoint, Endpoint)> {
        let burnt: Vec<(Endpoint, Endpoint)> = self
            .wires
            .iter()
            .filter(|(_, link)| link.overheat_ticks >= OVERHEAT_TICKS)
            .map(|(key, _)| *key)
            .collect();
        for (a, b) in &burnt {
            self.disconnect(*a, *b);
        }
        burnt
    }

    /// The terminal node a solved network holds, for reading a device's state.
    pub fn terminal_value(&self, pos: [i32; 3], terminal: u32) -> Option<f64> {
        let device = self.devices.get(&pos)?;
        let node = *device.circuit.terminals.get(terminal as usize)?;
        let index = self.node_network.get(&node)?;
        self.networks.get(*index)?.as_ref()?.try_get_value(node)
    }

    /// The solved value of a device's own node by its index in the circuit: a voltage for a
    /// plain node, the current through a voltage source coupling (`getCurrent`).
    pub fn device_node_value(&self, pos: [i32; 3], index: usize) -> Option<f64> {
        let node = self.device_node(pos, index)?;
        let network = *self.node_network.get(&node)?;
        self.networks.get(network)?.as_ref()?.try_get_value(node)
    }

    /// A wire of a device's own circuit, by its index in the circuit.
    pub fn device_wire(&self, pos: [i32; 3], index: usize) -> Option<WireId> {
        self.devices.get(&pos)?.circuit.wires.get(index).copied()
    }

    fn network_holding_wire(&self, wire: WireId) -> Option<usize> {
        let index = *self.wire_network.get(&wire)?;
        self.networks
            .get(index)?
            .as_ref()?
            .wires
            .contains(wire)
            .then_some(index)
    }

    /// Sets a switched wire's on state, `SwitchedWire.setState`.
    pub fn set_switched(&mut self, wire: WireId, on: bool) {
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut() {
            crate::sim::wire::SwitchedState::set_state(network, wire, on);
        }
    }

    /// A switched wire's resistance.
    pub fn switched_resistance(&self, wire: WireId) -> Option<f64> {
        match &self.wire_entry(wire)?.kind {
            WireKind::Switched(state) => Some(state.resistance),
            WireKind::FuseSwitch(fuse) => Some(fuse.switched.resistance),
            WireKind::RelaySwitch(relay) => Some(relay.switched.resistance),
            _ => None,
        }
    }

    /// Whether a switched wire is on.
    pub fn switched(&self, wire: WireId) -> bool {
        self.wire_entry(wire)
            .map(|entry| match &entry.kind {
                WireKind::Switched(state) => state.on,
                WireKind::FuseSwitch(fuse) => fuse.switched.on,
                WireKind::RelaySwitch(relay) => relay.switched.on,
                _ => false,
            })
            .unwrap_or(false)
    }

    /// Sets a switched wire's resistance, `SwitchedWire.setResistance`.
    pub fn set_switched_resistance(&mut self, wire: WireId, resistance: f64) {
        let Some(index) = self.network_holding_wire(wire) else {
            return;
        };
        if let Some(network) = self.networks[index].as_mut() {
            crate::sim::wire::set_switched_resistance(network, wire, resistance);
        }
    }

    fn wire_entry(&self, wire: WireId) -> Option<&WireEntry> {
        let index = self.network_holding_wire(wire)?;
        self.networks.get(index)?.as_ref()?.wires.get(wire)
    }

    /// A node of a device's circuit, by index into its node list.
    pub fn device_node(&self, pos: [i32; 3], index: usize) -> Option<NodeId> {
        self.devices.get(&pos)?.circuit.nodes.get(index).copied()
    }

    /// The stored energy of a battery device.
    pub fn battery_energy(&self, pos: [i32; 3]) -> Option<f64> {
        match self.devices.get(&pos)?.state {
            DeviceState::Battery { energy } => Some(energy),
            DeviceState::None
            | DeviceState::EnergyMeter { .. }
            | DeviceState::Motor { .. }
            | DeviceState::ConstantSpeedMotor { .. }
            | DeviceState::Heater(_) => None,
        }
    }

    /// Sets a battery's energy and its source's voltage and resistance to
    /// match, `BatteryBlockEntity.updateParameters`. A battery with no charge
    /// leaves its source at zero volts (`electricalTick` zeroes it), as
    /// upstream does.
    pub fn set_battery_energy(&mut self, pos: [i32; 3], energy: f64) {
        let Some(device) = self.devices.get_mut(&pos) else {
            return;
        };
        if !matches!(device.kind, DeviceKind::Battery) {
            return;
        }
        device.state = DeviceState::Battery { energy };
        let coupling = device.circuit.nodes.get(2).copied();
        let Some(coupling) = coupling else {
            return;
        };
        if energy <= 0.0 {
            // `updateParameters` returns at no charge; the source stays at
            // the zero voltage `electricalTick` set.
            self.set_voltage(coupling, 0.0);
            return;
        }
        let level = crate::battery::charge_level(energy, crate::battery::ACID_CAPACITY);
        self.set_voltage(coupling, crate::battery::acid_voltage(level));
        self.set_voltage_resistance(coupling, crate::battery::acid_resistance(level));
    }

    /// A heater's or heating coil's temperature.
    pub fn heater_temperature(&self, pos: [i32; 3]) -> Option<f64> {
        match self.devices.get(&pos)?.state {
            DeviceState::Heater(heat) => Some(heat.temperature),
            _ => None,
        }
    }

    /// Gives a heater or heating coil the temperature it was saved with.
    pub fn set_heater_temperature(&mut self, pos: [i32; 3], temperature: f64, ambient: f64) {
        if let Some(device) = self.devices.get_mut(&pos)
            && let Some(spec) = device.kind.thermal()
        {
            device.state = DeviceState::Heater(Heat::loaded(temperature, spec, ambient));
        }
    }

    /// Warms each heater by the power its coil dissipates, without allocating: the
    /// devices and the networks are borrowed apart.
    pub fn tick_heaters(&mut self, ambient: impl Fn([i32; 3]) -> f64) {
        let Self {
            devices, networks, overheated, ..
        } = self;
        for (pos, device) in devices.iter_mut() {
            let Some(spec) = device.kind.thermal() else {
                continue;
            };
            let Some(wire) = device.circuit.wires.first().copied() else {
                continue;
            };
            let power = networks
                .iter()
                .flatten()
                .find(|network| network.wires.contains(wire))
                .map(|network| network.wire_internal_power(wire))
                .unwrap_or(0.0);
            let at = ambient(*pos);
            let mut heat = match device.state {
                DeviceState::Heater(heat) => heat,
                _ => Heat::at(at),
            };
            if heat.tick(spec, power, at) {
                overheated.push(*pos);
            }
            device.state = DeviceState::Heater(heat);
        }
    }

    /// The devices that blew up since this was last asked.
    pub fn take_overheated(&mut self) -> Vec<[i32; 3]> {
        std::mem::take(&mut self.overheated)
    }

    /// One charge update per battery after a solve,
    /// `BatteryBlockEntity.electricalTick`.
    pub fn tick_batteries(&mut self) {
        let positions: Vec<[i32; 3]> = self
            .devices
            .iter()
            .filter(|(_, device)| matches!(device.kind, DeviceKind::Battery))
            .map(|(pos, _)| *pos)
            .collect();
        for pos in positions {
            let Some(coupling) = self.device_node(pos, 2) else {
                continue;
            };
            let Some(index) = self.node_network.get(&coupling).copied() else {
                continue;
            };
            let Some(network) = self.networks[index].as_ref() else {
                continue;
            };
            let current = network.get_value(coupling);
            let voltage = match network.nodes.get(coupling).map(|e| &e.kind) {
                Some(crate::sim::NodeKind::VoltageSource(source)) => source.voltage,
                _ => continue,
            };
            let energy = self.battery_energy(pos).unwrap_or(0.0);
            let next = crate::battery::tick_energy(
                energy,
                crate::battery::ACID_CAPACITY,
                current,
                voltage,
            );
            self.set_battery_energy(pos, next);
        }
    }

    /// Sets a voltage source node's voltage.
    pub fn set_voltage(&mut self, node: NodeId, voltage: f64) {
        let Some(index) = self.node_network.get(&node).copied() else {
            return;
        };
        if let Some(network) = self.networks.get_mut(index).and_then(Option::as_mut) {
            network.set_voltage(node, voltage);
        }
    }

    /// Sets a voltage source node's internal resistance.
    pub fn set_voltage_resistance(&mut self, node: NodeId, resistance: f64) {
        let Some(index) = self.node_network.get(&node).copied() else {
            return;
        };
        if let Some(network) = self.networks.get_mut(index).and_then(Option::as_mut) {
            network.set_voltage_resistance(node, resistance);
        }
    }

    /// The current through the wire between two terminals, after a solve.
    pub fn wire_current(&self, a: Endpoint, b: Endpoint) -> Option<f64> {
        let wire = self.wires.get(&ordered(a, b))?.sim_wire?;
        let index = self.network_holding_wire(wire)?;
        Some(self.networks.get(index)?.as_ref()?.wire_current(wire))
    }

    /// All device positions, for a caller that ticks device behaviour.
    pub fn device_positions(&self) -> Vec<[i32; 3]> {
        self.devices.keys().copied().collect()
    }

    /// Nodes of the network holding a position's device (for graph queries).
    pub fn network_nodes(&self, pos: [i32; 3]) -> BTreeSet<NodeId> {
        let Some(index) = self.device_network(pos) else {
            return BTreeSet::new();
        };
        self.networks
            .get(index)
            .and_then(Option::as_ref)
            .map(|network| network.nodes.iter().map(|(id, _)| id).collect())
            .unwrap_or_default()
    }

    // ---- generator rotor assembly ----

    /// Registers a rotor assembly part at `pos` (`IRotorAssemblyPart`).
    pub fn register_rotor_part(&mut self, pos: [i32; 3], part: RotorPart) {
        self.rotor_parts.insert(pos, part);
    }

    pub fn remove_rotor_part(&mut self, pos: [i32; 3]) {
        self.rotor_parts.remove(&pos);
    }

    pub fn rotor_part(&self, pos: [i32; 3]) -> Option<RotorPart> {
        self.rotor_parts.get(&pos).copied()
    }

    /// The rotor parts in the contiguous line through `pos` along `axis`
    /// (`0` x, `1` y, `2` z), both ways. Upstream's assembly walks connected
    /// parts; here they connect while they touch and sit on the same axis,
    /// up to `rotorAssemblyMaxSize` (8) segments.
    pub fn rotor_assembly(&self, pos: [i32; 3], axis: usize) -> Vec<([i32; 3], RotorPart)> {
        let Some(first) = self.rotor_parts.get(&pos).copied() else {
            return Vec::new();
        };
        let mut out = vec![(pos, first)];
        for sign in [-1, 1] {
            let mut next = pos;
            loop {
                next[axis] += sign;
                let Some(part) = self.rotor_parts.get(&next).copied() else {
                    break;
                };
                if part.axis != axis {
                    break;
                }
                out.push((next, part));
                if out.len() >= ROTOR_ASSEMBLY_MAX_SIZE {
                    break;
                }
            }
            if out.len() >= ROTOR_ASSEMBLY_MAX_SIZE {
                break;
            }
        }
        out
    }

    /// The speed of the rotor a part belongs to, RPM: its commutator's. None without one.
    pub fn assembly_speed(&self, pos: [i32; 3]) -> Option<f32> {
        let axis = self.rotor_part(pos)?.axis;
        self.rotor_assembly(pos, axis).into_iter().find_map(|(part, _)| {
            let device = self.device(part)?;
            matches!(device.kind, DeviceKind::Commutator { .. })
                .then(|| self.rotor_speed(*device.circuit.nodes.get(2)?))?
        })
    }

    /// Registers a winding block position as part of `main`'s coil
    /// (`WindingBlockEntity.getMainBlockEntity`).
    pub fn register_winding_part(&mut self, pos: [i32; 3], main: [i32; 3]) {
        self.winding_parts.insert(pos, main);
    }

    /// Forgets a winding part. Removing the main forgets its whole line.
    pub fn remove_winding_part(&mut self, pos: [i32; 3]) {
        let main = self.winding_parts.get(&pos).copied().unwrap_or(pos);
        self.winding_parts.remove(&pos);
        if main == pos {
            self.winding_parts.retain(|_, candidate| *candidate != pos);
        }
    }

    /// The main multipart owning the coil a winding part belongs to.
    pub fn winding_main(&self, pos: [i32; 3]) -> Option<[i32; 3]> {
        self.winding_parts.get(&pos).copied()
    }

    /// The magnetic axis of the winding at `pos`: 0 x, 1 y, 2 z, from the
    /// main multipart's device.
    pub fn winding_axis(&self, pos: [i32; 3]) -> Option<usize> {
        let main = self.winding_parts.get(&pos).copied().unwrap_or(pos);
        match &self.devices.get(&main)?.kind {
            DeviceKind::Winding { magnetic_axis, .. } => Some(*magnetic_axis),
            _ => None,
        }
    }

    /// A winding's field from its coil current, `WindingBlockEntity.fieldStrength`.
    pub fn winding_field(&self, pos: [i32; 3]) -> Option<f32> {
        let main = self.winding_parts.get(&pos).copied().unwrap_or(pos);
        let device = self.devices.get(&main)?;
        if !matches!(device.kind, DeviceKind::Winding { .. }) {
            return None;
        }
        let wire = device.circuit.wires.first().copied()?;
        let index = self.network_holding_wire(wire)?;
        let network = self.networks.get(index)?.as_ref()?;
        let current = network.wire_current(wire);
        let field = crate::generator::winding_field(current);
        // `fieldCalc` keeps the coil's saved current of the previous solve:
        // a field that changed sign is emitted as a tiny value of its sign,
        // not through zero.
        let previous = match network.wires.get(wire).map(|entry| &entry.kind) {
            Some(WireKind::LrSeries(lr)) => lr.i,
            _ => current,
        };
        Some(smoothed_field(previous, field) as f32)
    }

    /// The field of one induction rotor segment: the average of the winding
    /// fields beside it times its `fieldMultiplier`. A normal rotor samples
    /// the four sides around its axis; a large one samples twelve (two blocks
    /// out, three offsets along the third axis), as upstream does. A winding
    /// counts only when its magnetic axis points at the rotor
    /// (`WindingBlock.getMagneticAxis`).
    pub fn induction_rotor_field(&self, pos: [i32; 3], axis: usize, part: &RotorPart) -> f32 {
        if part.field_multiplier == 0.0 {
            return 0.0;
        }
        let mut sum = 0.0_f32;
        let mut count = 0_u32;
        for perpendicular in 0..3 {
            if perpendicular == axis {
                continue;
            }
            let other = (0..3)
                .find(|&a| a != axis && a != perpendicular)
                .unwrap_or(perpendicular);
            for sign in [-1, 1] {
                let mut side = pos;
                // A large rotor samples two blocks out, a normal one the
                // adjacent block (`LargeInductionRotorBlockEntity` walks
                // `relative(direction, 2)`, `InductionRotorBlockEntity` one).
                side[perpendicular] += if part.large { sign * 2 } else { sign };
                if part.large {
                    for offset in [-1, 0, 1] {
                        let mut sample = side;
                        sample[other] += offset;
                        sum += self.sampled_winding_field(sample, perpendicular);
                        count += 1;
                    }
                } else {
                    sum += self.sampled_winding_field(side, perpendicular);
                    count += 1;
                }
            }
        }
        if count == 0 {
            0.0
        } else {
            sum / count as f32 * part.field_multiplier
        }
    }

    /// The field a rotor samples at `pos` in direction `axis`: the winding's
    /// field only when its magnetic axis is that direction, as upstream's
    /// `neighborsChanged` checks.
    fn sampled_winding_field(&self, pos: [i32; 3], axis: usize) -> f32 {
        if self.winding_axis(pos) != Some(axis) {
            return 0.0;
        }
        self.winding_field(pos).unwrap_or(0.0)
    }

    /// The summed winding field of the assembly through `pos`: upstream
    /// `CommutatorBlockEntity`'s `totalFieldStrength`.
    pub fn assembly_field(&self, pos: [i32; 3], axis: usize) -> f32 {
        self.rotor_assembly(pos, axis)
            .iter()
            .map(|(p, part)| self.induction_rotor_field(*p, axis, part))
            .sum()
    }

    /// The assembly's figures in one allocation-free scan: field, resistance,
    /// inertia and segments. What the commutator tick reads each tick.
    pub fn assembly_values(&self, pos: [i32; 3], axis: usize) -> (f32, f64, f32, i32) {
        let mut parts: [Option<([i32; 3], RotorPart)>; ROTOR_ASSEMBLY_MAX_SIZE] =
            [None; ROTOR_ASSEMBLY_MAX_SIZE];
        let mut count = 0;
        if let Some(first) = self.rotor_parts.get(&pos).copied() {
            parts[0] = Some((pos, first));
            count = 1;
            'walk: for sign in [-1, 1] {
                let mut next = pos;
                loop {
                    next[axis] += sign;
                    let Some(part) = self.rotor_parts.get(&next).copied() else {
                        break;
                    };
                    if part.axis != axis {
                        break;
                    }
                    parts[count] = Some((next, part));
                    count += 1;
                    if count >= ROTOR_ASSEMBLY_MAX_SIZE {
                        break 'walk;
                    }
                }
            }
        }
        let mut field = 0.0;
        let mut resistance = 0.0;
        let mut inertia = 0.0;
        for (part_pos, part) in parts.into_iter().flatten() {
            field += self.induction_rotor_field(part_pos, axis, &part);
            resistance += part.resistance;
            inertia += part.inertia;
        }
        (field, resistance, inertia, count.max(1) as i32)
    }

    /// The summed winding resistance of the assembly.
    pub fn assembly_resistance(&self, pos: [i32; 3], axis: usize) -> f64 {
        self.rotor_assembly(pos, axis)
            .iter()
            .map(|(_, part)| part.resistance)
            .sum()
    }

    /// The summed inertia of the assembly.
    pub fn assembly_inertia(&self, pos: [i32; 3], axis: usize) -> f32 {
        self.rotor_assembly(pos, axis)
            .iter()
            .map(|(_, part)| part.inertia)
            .sum()
    }

    /// The number of segments in the assembly.
    pub fn assembly_segments(&self, pos: [i32; 3], axis: usize) -> i32 {
        self.rotor_assembly(pos, axis).len() as i32
    }

    fn network_holding_node(&self, node: NodeId) -> Option<&Network> {
        let index = self.node_network.get(&node)?;
        self.networks.get(*index)?.as_ref()
    }

    fn network_holding_node_mut(&mut self, node: NodeId) -> Option<&mut Network> {
        let index = self.node_network.get(&node)?;
        self.networks.get_mut(*index)?.as_mut()
    }

    /// A generator coupling's rotor speed in RPM.
    pub fn rotor_speed(&self, node: NodeId) -> Option<f32> {
        Some(self.network_holding_node(node)?.rotor(node)?.angular_velocity)
    }

    /// Sets a generator coupling's rotor speed.
    pub fn set_rotor_speed(&mut self, node: NodeId, rpm: f32) {
        if let Some(network) = self.network_holding_node_mut(node) {
            network.set_rotor_speed(node, rpm);
        }
    }

    /// Takes the force the coupling added since the last take.
    pub fn take_rotor_force(&mut self, node: NodeId) -> f32 {
        match self.network_holding_node_mut(node) {
            Some(network) => network.take_rotor_force(node),
            None => 0.0,
        }
    }

    /// Sets the field a generator coupling's winding sees.
    pub fn set_generator_field(&mut self, node: NodeId, field: f32) {
        if let Some(network) = self.network_holding_node_mut(node) {
            network.set_generator_field_strength(node, field);
        }
    }

    /// The generator coupling's resistance as configured (not counting the
    /// back-EMF term), `GeneratorCoupling`'s base.
    pub fn generator_base_resistance(&self, node: NodeId) -> Option<f64> {
        Some(self.network_holding_node(node)?.generator(node)?.base_resistance)
    }

    /// Sets a generator coupling's winding resistance, `GeneratorCoupling.setResistance`.
    pub fn set_generator_resistance(&mut self, node: NodeId, resistance: f64) {
        if let Some(network) = self.network_holding_node_mut(node) {
            network.set_voltage_resistance(node, resistance);
        }
    }

    /// Restores a generator coupling's saved EMF state, `GeneratorCoupling.setEmfValue`.
    pub fn set_generator_emf(&mut self, node: NodeId, emf: f64) {
        if let Some(network) = self.network_holding_node_mut(node) {
            network.set_generator_emf_value(node, emf);
        }
    }

    /// The saved EMF state of a generator coupling.
    pub fn generator_emf(&self, node: NodeId) -> Option<f64> {
        self.network_holding_node(node)?.generator_emf_value(node)
    }

    /// The rotor of a generator coupling, to read or set its inertia.
    pub fn rotor_mut(&mut self, node: NodeId) -> Option<&mut crate::sim::RotorState> {
        self.network_holding_node_mut(node)?.rotor_mut(node)
    }

    /// Sets a motor's coil resistance, `ElectricWire.setResistance` on its coil.
    pub fn set_motor_resistance(&mut self, pos: [i32; 3], resistance: f64) {
        let Some(wire) = self.device_wire(pos, 0) else {
            return;
        };
        if let Some(index) = self.network_holding_wire(wire)
            && let Some(network) = self.networks[index].as_mut()
        {
            crate::sim::wire::set_wire_resistance(network, wire, resistance);
        }
    }

    /// Sets the constant speed motor's speed setting (`SpeedScrollValueBehaviour`).
    pub fn set_device_speed(&mut self, pos: [i32; 3], speed: i32) {
        if let Some(device) = self.devices.get_mut(&pos)
            && let DeviceKind::ConstantSpeedMotor { speed: current, .. } = &mut device.kind
        {
            *current = speed;
        }
    }

    /// A device's state.
    pub fn device_state(&self, pos: [i32; 3]) -> Option<&DeviceState> {
        Some(&self.devices.get(&pos)?.state)
    }

    pub fn device_state_mut(&mut self, pos: [i32; 3]) -> Option<&mut DeviceState> {
        Some(&mut self.devices.get_mut(&pos)?.state)
    }
}

/// Builds a device's circuit in `network`, upstream's `CircuitBuilder`.
pub fn build_circuit(network: &mut Network, kind: &DeviceKind) -> Circuit {
    match kind {
        DeviceKind::Connector => {
            let terminal = network.add_floating_node();
            Circuit {
                terminals: vec![terminal],
                nodes: vec![terminal],
                wires: Vec::new(),
            }
        }
        DeviceKind::Ground { resistance } => {
            let terminal = network.add_floating_node();
            let wire = network.add_wire(WireKind::resistor(*resistance), Some(terminal), None);
            Circuit {
                terminals: vec![terminal],
                nodes: vec![terminal],
                wires: vec![wire],
            }
        }
        DeviceKind::GroundRod => {
            let terminal = network.add_floating_node();
            // `GroundingRodBlockEntity.buildCircuit`: a switched wire to ground,
            // initially off with 1 ohm.
            let wire = network.add_wire(WireKind::switched(1.0, false), Some(terminal), None);
            Circuit {
                terminals: vec![terminal],
                nodes: vec![terminal],
                wires: vec![wire],
            }
        }
        DeviceKind::Resistor { resistance } => {
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let wire = network.add_wire(WireKind::resistor(*resistance), Some(a), Some(b));
            Circuit {
                terminals: vec![a, b],
                nodes: vec![a, b],
                wires: vec![wire],
            }
        }
        DeviceKind::VoltageSource { voltage, resistance } => {
            let positive = network.add_floating_node();
            let negative = network.add_floating_node();
            let coupling = network.add_voltage_source(positive, Some(negative), *resistance, *voltage);
            Circuit {
                terminals: vec![positive, negative],
                nodes: vec![positive, negative, coupling],
                wires: Vec::new(),
            }
        }
        DeviceKind::Switch { resistance, on } => {
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let wire = network.add_wire(WireKind::switched(*resistance, *on), Some(a), Some(b));
            Circuit {
                terminals: vec![a, b],
                nodes: vec![a, b],
                wires: vec![wire],
            }
        }
        DeviceKind::Fuse { resistance, max_current } => {
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let wire = network.add_wire(WireKind::fuse(*resistance, *max_current), Some(a), Some(b));
            Circuit {
                terminals: vec![a, b],
                nodes: vec![a, b],
                wires: vec![wire],
            }
        }
        DeviceKind::PowerMeter { series, shunt } => {
            // `PowerGaugeBlockEntity.buildCircuit`: the series wire between
            // terminals 0 and 1, the shunt between 0 and 2.
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let c = network.add_floating_node();
            let series = network.add_wire(WireKind::resistor(*series), Some(a), Some(b));
            let shunt = network.add_wire(WireKind::resistor(*shunt), Some(a), Some(c));
            Circuit {
                terminals: vec![a, b, c],
                nodes: vec![a, b, c],
                wires: vec![series, shunt],
            }
        }
        DeviceKind::EnergyMeter { series, shunt, .. } => {
            // `EnergyMeterBlockEntity.buildCircuit`: as the power gauge.
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let c = network.add_floating_node();
            let series = network.add_wire(WireKind::resistor(*series), Some(a), Some(b));
            let shunt = network.add_wire(WireKind::resistor(*shunt), Some(a), Some(c));
            Circuit {
                terminals: vec![a, b, c],
                nodes: vec![a, b, c],
                wires: vec![series, shunt],
            }
        }
        DeviceKind::BasinHeater | DeviceKind::HeatingCoil => {
            // A coil between the terminals.
            let resistance = kind.thermal().map_or(1.0, |spec| spec.resistance);
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let wire = network.add_wire(WireKind::resistor(resistance), Some(a), Some(b));
            Circuit {
                terminals: vec![a, b],
                nodes: vec![a, b],
                wires: vec![wire],
            }
        }
        DeviceKind::Battery => {
            // `BatteryBlockEntity.buildCircuit`: a voltage source coupling
            // between the two terminals, starting at 0.5 ohm.
            let positive = network.add_floating_node();
            let negative = network.add_floating_node();
            let level = crate::battery::charge_level(
                crate::battery::ACID_CAPACITY * crate::battery::ACID_INITIAL_CHARGE,
                crate::battery::ACID_CAPACITY,
            );
            let coupling = network.add_voltage_source(
                positive,
                Some(negative),
                0.5,
                crate::battery::acid_voltage(level),
            );
            Circuit {
                terminals: vec![positive, negative],
                nodes: vec![positive, negative, coupling],
                wires: Vec::new(),
            }
        }
        DeviceKind::Commutator { resistance, inertia } => {
            // `CommutatorBlockEntity.buildCircuit`: a generator coupling
            // between the two terminals, driving the assembly's rotor.
            let positive = network.add_floating_node();
            let negative = network.add_floating_node();
            let coupling = network.add_generator(positive, Some(negative), *resistance, *inertia);
            Circuit {
                terminals: vec![positive, negative],
                nodes: vec![positive, negative, coupling],
                wires: Vec::new(),
            }
        }
        DeviceKind::ElectricMotor { resistance } | DeviceKind::ConstantSpeedMotor { resistance, .. } => {
            // `ElectricMotorBlockEntity.buildCircuit`: one coil between the
            // two terminals.
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let wire = network.add_wire(WireKind::resistor(*resistance), Some(a), Some(b));
            Circuit {
                terminals: vec![a, b],
                nodes: vec![a, b],
                wires: vec![wire],
            }
        }
        DeviceKind::Winding { resistance, inductance, .. } => {
            // `WindingBlockEntity.buildCircuit`: an LR series coil.
            let a = network.add_floating_node();
            let b = network.add_floating_node();
            let wire = network.add_wire(WireKind::lr_series(*inductance, *resistance), Some(a), Some(b));
            Circuit {
                terminals: vec![a, b],
                nodes: vec![a, b],
                wires: vec![wire],
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> WireItemEntry {
        WireItemEntry {
            resistance_per_item: 0.001,
            items_per_meter: 1.0,
            maximum_length: 16.0,
            thermal_mass: 2.0,
            maximum_current: 60.0,
            horizontal_coefficient: 1.0,
            vertical_coefficient: 1.0,
            wire_thickness: 0.1,
            colorable: false,
            cord: false,
            insulated: false,
        }
    }

    #[test]
    fn a_closed_loop_carries_current() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 100.0 });
        let battery_plus = Endpoint::new([0, 0, 0], 0);
        let battery_minus = Endpoint::new([0, 0, 0], 1);
        let r0 = Endpoint::new([2, 0, 0], 0);
        let r1 = Endpoint::new([2, 0, 0], 1);
        assert!(grid.connect(battery_plus, r0, entry(), 2.0));
        assert!(grid.connect(r1, battery_minus, entry(), 2.0));
        assert_eq!(grid.device_network([0, 0, 0]), grid.device_network([2, 0, 0]));
        grid.tick(false, |_| 20.0);
        let current = grid.wire_current(r0, battery_plus).unwrap().abs();
        assert!((current - 0.1).abs() < 1e-3, "{current}");
    }

    #[test]
    fn a_ground_anchors_its_circuit() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([1, 0, 0], DeviceKind::Ground { resistance: 0.001 });
        assert!(grid.connect(Endpoint::new([0, 0, 0], 1), Endpoint::new([1, 0, 0], 0), entry(), 1.0));
        grid.tick(false, |_| 20.0);
        let plus = grid.terminal_value([0, 0, 0], 0).unwrap();
        let minus = grid.terminal_value([0, 0, 0], 1).unwrap();
        assert!((plus - 10.0).abs() < 1e-2, "{plus}");
        assert!(minus.abs() < 1e-2, "{minus}");
    }

    #[test]
    fn the_wire_network_map_follows_splits_and_merges() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 100.0 });
        let a = Endpoint::new([0, 0, 0], 0);
        let b = Endpoint::new([2, 0, 0], 0);
        assert!(grid.connect(a, b, entry(), 2.0));
        let wire = grid.wire(a, b).unwrap().sim_wire.unwrap();
        let merged = grid.wire_network[&wire];
        // The source's coupling and the resistor's own wire are in the merged
        // network.
        let coupling = grid.device_node([0, 0, 0], 2).unwrap();
        let resistor_wire = grid.device_wire([2, 0, 0], 0).unwrap();
        assert_eq!(grid.node_network[&coupling], merged);
        assert_eq!(grid.wire_network[&resistor_wire], merged);
        // Cutting the link splits them; each wire follows its device.
        assert!(grid.disconnect(a, b));
        assert_eq!(grid.live_networks(), 2);
        let terminal = grid.device([2, 0, 0]).unwrap().circuit.terminals[0];
        assert_eq!(
            grid.wire_network[&resistor_wire],
            grid.node_network[&terminal]
        );
        assert!(!grid.wire_network.contains_key(&wire));
    }

    #[test]
    fn removing_a_wire_splits_the_network() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 100.0 });
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), Endpoint::new([2, 0, 0], 0), entry(), 2.0));
        assert_eq!(grid.live_networks(), 1);
        assert!(grid.disconnect(Endpoint::new([0, 0, 0], 0), Endpoint::new([2, 0, 0], 0)));
        assert_eq!(grid.live_networks(), 2);
        grid.tick(false, |_| 20.0);
        // Each side still solves on its own.
        assert!(grid.terminal_value([2, 0, 0], 0).is_some());
    }

    #[test]
    fn a_switch_opens_and_closes() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([1, 0, 0], DeviceKind::Switch { resistance: 1.0, on: true });
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 100.0 });
        let s0 = Endpoint::new([1, 0, 0], 0);
        let s1 = Endpoint::new([1, 0, 0], 1);
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), s0, entry(), 1.0));
        assert!(grid.connect(s1, Endpoint::new([2, 0, 0], 0), entry(), 1.0));
        assert!(grid.connect(Endpoint::new([2, 0, 0], 1), Endpoint::new([0, 0, 0], 1), entry(), 1.0));
        grid.tick(false, |_| 20.0);
        let closed = grid.wire_current(s0, Endpoint::new([0, 0, 0], 0)).unwrap().abs();
        assert!(closed > 0.01, "{closed}");
        grid.set_switch([1, 0, 0], false);
        grid.tick(false, |_| 20.0);
        let open = grid.wire_current(s0, Endpoint::new([0, 0, 0], 0)).unwrap().abs();
        assert!(open < closed * 0.01, "{open} vs {closed}");
    }

    #[test]
    fn a_switch_toggles_its_own_wire_not_an_earlier_one() {
        let mut grid = WorldGrid::new();
        // A three-connector chain: its network is larger than a fresh switch's,
        // so when the switch loads, its circuit merges into the chain's.
        for z in 0..3 {
            grid.register_device([0, 0, z], DeviceKind::Connector);
        }
        assert!(grid.connect(
            Endpoint::new([0, 0, 0], 0),
            Endpoint::new([0, 0, 1], 0),
            entry(),
            1.0
        ));
        assert!(grid.connect(
            Endpoint::new([0, 0, 1], 0),
            Endpoint::new([0, 0, 2], 0),
            entry(),
            1.0
        ));
        // A wire reaches the switch's terminal before the switch block loads.
        assert!(grid.connect(
            Endpoint::new([0, 0, 0], 0),
            Endpoint::new([5, 0, 0], 0),
            entry(),
            5.0
        ));
        grid.register_device(
            [5, 0, 0],
            DeviceKind::Switch {
                resistance: 1.0,
                on: false,
            },
        );
        let switch_wire = grid.device([5, 0, 0]).unwrap().circuit.wires[0];
        grid.set_switch([5, 0, 0], true);
        assert!(grid.switched(switch_wire), "the switch's own wire turned on");
    }

    #[test]
    fn a_pending_endpoint_is_migrated_when_its_device_loads() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        // The peer block is not loaded yet.
        let far = Endpoint::new([9, 0, 0], 0);
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), far, entry(), 9.0));
        assert!(grid.network_of_node(grid.pending[&far]).is_some());
        // Now it loads.
        grid.register_device([9, 0, 0], DeviceKind::Resistor { resistance: 50.0 });
        assert!(!grid.pending.contains_key(&far));
        assert_eq!(grid.device_network([0, 0, 0]), grid.device_network([9, 0, 0]));
    }

    #[test]
    fn a_battery_discharges_into_a_load() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::Battery);
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 10.0 });
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), Endpoint::new([2, 0, 0], 0), entry(), 2.0));
        assert!(grid.connect(Endpoint::new([2, 0, 0], 1), Endpoint::new([0, 0, 0], 1), entry(), 2.0));
        grid.set_battery_energy([0, 0, 0], crate::battery::ACID_CAPACITY * 0.9);
        let before = grid.battery_energy([0, 0, 0]).unwrap();
        for _ in 0..5 {
            grid.tick(false, |_| 20.0);
        }
        let after = grid.battery_energy([0, 0, 0]).unwrap();
        assert!(after < before, "{after} vs {before}");
        let voltage = grid.terminal_value([0, 0, 0], 0).unwrap();
        assert!(voltage > 12.0, "{voltage}");
    }

    #[test]
    fn a_heater_warms_with_its_coils_power() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([2, 0, 0], DeviceKind::BasinHeater);
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), Endpoint::new([2, 0, 0], 0), entry(), 2.0));
        assert!(grid.connect(Endpoint::new([2, 0, 0], 1), Endpoint::new([0, 0, 0], 1), entry(), 2.0));
        grid.set_heater_temperature([2, 0, 0], 20.0, 20.0);
        grid.tick(false, |_| 20.0);
        let warm = grid.heater_temperature([2, 0, 0]).unwrap();
        assert!(warm > 20.0, "{warm}");
        grid.tick(false, |_| 20.0);
        let warmer = grid.heater_temperature([2, 0, 0]).unwrap();
        assert!(warmer > warm, "{warmer} vs {warm}");
        // Without power it cools down again.
        grid.remove_device([0, 0, 0]);
        for _ in 0..5 {
            grid.tick(false, |_| 20.0);
        }
        assert!(grid.heater_temperature([2, 0, 0]).unwrap() < warmer);
    }

    fn heated(kind: DeviceKind, voltage: f64, ticks: usize) -> WorldGrid {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage, resistance: 0.0 });
        grid.register_device([2, 0, 0], kind);
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), Endpoint::new([2, 0, 0], 0), entry(), 2.0));
        assert!(grid.connect(Endpoint::new([2, 0, 0], 1), Endpoint::new([0, 0, 0], 1), entry(), 2.0));
        for _ in 0..ticks {
            grid.tick(false, |_| 18.0);
        }
        grid
    }

    #[test]
    fn a_heating_coil_smokes_on_24_volts_and_blows_up_on_64() {
        let mut grid = heated(DeviceKind::HeatingCoil, 24.0, 2_000);
        let temperature = grid.heater_temperature([2, 0, 0]).unwrap();
        assert!((245.0..250.0).contains(&temperature), "{temperature}");
        assert!(grid.take_overheated().is_empty());
        let mut grid = heated(DeviceKind::HeatingCoil, 64.0, 200);
        assert_eq!(grid.take_overheated().first(), Some(&[2, 0, 0]));
        assert!(grid.take_overheated().is_empty());
    }

    #[test]
    fn a_basin_heater_seethes_at_upstreams_power() {
        // 10 ohms against 4.51 W a degree.
        let grid = heated(DeviceKind::BasinHeater, 240.0, 1_000);
        let temperature = grid.heater_temperature([2, 0, 0]).unwrap();
        assert!((1_200.0..1_300.0).contains(&temperature), "{temperature}");
    }

    #[test]
    fn a_heater_temperature_is_only_set_on_a_heater() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::Resistor { resistance: 1.0 });
        grid.set_heater_temperature([0, 0, 0], 500.0, 20.0);
        assert_eq!(grid.heater_temperature([0, 0, 0]), None);
    }

    #[test]
    fn an_empty_battery_holds_its_source_at_zero_volts() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::Battery);
        grid.set_battery_energy([0, 0, 0], 0.0);
        grid.tick(false, |_| 20.0);
        grid.tick(false, |_| 20.0);
        // Upstream zeroes the coupling at no charge instead of keeping
        // acid_voltage(0) = 11.5 V.
        let voltage = grid.terminal_value([0, 0, 0], 0).unwrap();
        assert!(voltage.abs() < 1e-3, "{voltage}");
        // A charged one has its top voltage.
        grid.set_battery_energy([0, 0, 0], crate::battery::ACID_CAPACITY);
        grid.tick(false, |_| 20.0);
        let voltage = grid.terminal_value([0, 0, 0], 0).unwrap();
        assert!(voltage > 12.0, "{voltage}");
    }

    #[test]
    fn removing_a_device_takes_its_whole_circuit() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 100.0 });
        assert!(grid.connect(Endpoint::new([0, 0, 0], 0), Endpoint::new([2, 0, 0], 0), entry(), 2.0));
        assert!(grid.connect(Endpoint::new([2, 0, 0], 1), Endpoint::new([0, 0, 0], 1), entry(), 2.0));
        grid.tick(false, |_| 20.0);
        assert!((grid.terminal_value([2, 0, 0], 0).unwrap()).abs() > 1.0);
        // The source's coupling node goes with it: no floating source remains.
        grid.remove_device([0, 0, 0]);
        assert!(grid.device([0, 0, 0]).is_none());
        grid.tick(false, |_| 20.0);
        let left = grid.terminal_value([2, 0, 0], 0).unwrap();
        assert!(left.abs() < 1e-6, "{left}");
    }

    #[test]
    fn a_wire_heats_up_and_overheats() {
        let mut link = WireLink {
            a: Endpoint::new([0, 0, 0], 0),
            b: Endpoint::new([1, 0, 0], 0),
            entry: entry(),
            count: 1,
            length: 1.0,
            sim_wire: None,
            temperature: 20.0,
            overheat_ticks: 0,
        };
        // 1000 A through 1 mOhm: I^2 R / 20 = 50 per tick against a thermal
        // mass of 2.
        let mut outcome = ThermalOutcome::Ok;
        for _ in 0..200 {
            outcome = thermal_step(&mut link, 1000.0, 20.0, true);
            if outcome == ThermalOutcome::Overheated {
                break;
            }
        }
        assert_eq!(outcome, ThermalOutcome::Overheated);
        assert!(link.temperature >= OVERHEAT_TEMPERATURE);
    }

    #[test]
    fn a_cool_wire_stays_cool() {
        let mut link = WireLink {
            a: Endpoint::new([0, 0, 0], 0),
            b: Endpoint::new([1, 0, 0], 0),
            entry: entry(),
            count: 1,
            length: 1.0,
            sim_wire: None,
            temperature: 20.0,
            overheat_ticks: 0,
        };
        for _ in 0..100 {
            assert_eq!(thermal_step(&mut link, 0.01, 20.0, true), ThermalOutcome::Ok);
        }
        // Only the tiny Joule heat of 0.1 A remains.
        assert!(link.temperature <= 20.0 + 1e-6, "{}", link.temperature);
    }

    #[test]
    fn thermal_uses_upstreams_ambient_formula() {
        assert!((ambient_temperature(0.8) - 18.02).abs() < 1e-9);
        assert!((ambient_temperature(2.0) - 34.4).abs() < 1e-9);
    }

    #[test]
    fn a_device_setting_changes_its_wire() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 100.0 });
        let source = Endpoint::new([0, 0, 0], 0);
        let other = Endpoint::new([0, 0, 0], 1);
        let r0 = Endpoint::new([2, 0, 0], 0);
        let r1 = Endpoint::new([2, 0, 0], 1);
        assert!(grid.connect(source, r0, entry(), 2.0));
        assert!(grid.connect(r1, other, entry(), 2.0));
        grid.set_device_resistance([2, 0, 0], 50.0);
        grid.tick(false, |_| 20.0);
        let current = grid.wire_current(r0, source).unwrap().abs();
        assert!((current - 0.2).abs() < 1e-3, "{current}");
        // The creative source's voltage setting moves its coupling.
        grid.set_device_voltage([0, 0, 0], 5.0);
        grid.tick(false, |_| 20.0);
        let current = grid.wire_current(r0, source).unwrap().abs();
        assert!((current - 0.1).abs() < 1e-3, "{current}");
    }

    #[test]
    fn an_energy_meter_integrates_power() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 12.0, resistance: 0.0 });
        grid.register_device(
            [1, 0, 0],
            DeviceKind::EnergyMeter { series: 0.025, shunt: 2_000_000.0, wh: false },
        );
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 10.0 });
        let source = Endpoint::new([0, 0, 0], 0);
        let back = Endpoint::new([0, 0, 0], 1);
        let m0 = Endpoint::new([1, 0, 0], 0);
        let m1 = Endpoint::new([1, 0, 0], 1);
        let m2 = Endpoint::new([1, 0, 0], 2);
        let l0 = Endpoint::new([2, 0, 0], 0);
        let l1 = Endpoint::new([2, 0, 0], 1);
        assert!(grid.connect(source, m0, entry(), 1.0));
        assert!(grid.connect(m1, l0, entry(), 1.0));
        assert!(grid.connect(l1, back, entry(), 1.0));
        assert!(grid.connect(m2, back, entry(), 1.0));
        grid.set_energy_meter([1, 0, 0], 0.0, 0.0);
        grid.tick(false, |_| 20.0);
        let (energy, _last) = grid.energy_meter([1, 0, 0]).unwrap();
        // About 1.2 A at 12 V for a tick, in kWh.
        assert!(energy > 0.0, "{energy}");
        assert!(energy < 0.001, "{energy}");
        // A precision switch keeps the same circuit but counts in Wh.
        grid.set_energy_meter_precision([1, 0, 0], true);
        assert_eq!(grid.energy_meter_precision([1, 0, 0]), Some(true));
        let before = energy;
        grid.tick(false, |_| 20.0);
        let (energy, _) = grid.energy_meter([1, 0, 0]).unwrap();
        assert!(energy - before > 0.0);
    }

    #[test]
    fn a_fuse_blows_above_its_rating_and_resets() {
        let mut grid = WorldGrid::new();
        grid.register_device([0, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        grid.register_device(
            [1, 0, 0],
            DeviceKind::Fuse { resistance: 0.2, max_current: 0.5 },
        );
        grid.register_device([2, 0, 0], DeviceKind::Resistor { resistance: 1.0 });
        let source = Endpoint::new([0, 0, 0], 0);
        let back = Endpoint::new([0, 0, 0], 1);
        let f0 = Endpoint::new([1, 0, 0], 0);
        let f1 = Endpoint::new([1, 0, 0], 1);
        let l0 = Endpoint::new([2, 0, 0], 0);
        let l1 = Endpoint::new([2, 0, 0], 1);
        assert!(grid.connect(source, f0, entry(), 1.0));
        assert!(grid.connect(f1, l0, entry(), 1.0));
        assert!(grid.connect(l1, back, entry(), 1.0));
        for _ in 0..10 {
            grid.tick(false, |_| 20.0);
        }
        assert_eq!(grid.fuse_state([1, 0, 0]), Some(crate::settings::FUSE_BLOWN));
        // A higher rating no longer blows at the same current.
        grid.set_fuse_state([1, 0, 0], crate::settings::FUSE_CLOSED);
        grid.set_fuse_rating([1, 0, 0], 100.0);
        for _ in 0..10 {
            grid.tick(false, |_| 20.0);
        }
        assert_eq!(grid.fuse_state([1, 0, 0]), Some(crate::settings::FUSE_CLOSED));
    }

    #[test]
    fn a_clutch_reads_its_rotors_speed_only_with_a_commutator() {
        let mut grid = WorldGrid::new();
        grid.register_rotor_part([0, 0, 0], RotorPart::plain(1.0, 0));
        assert_eq!(grid.assembly_speed([0, 0, 0]), None);
        grid.register_rotor_part([1, 0, 0], RotorPart::plain(1.0, 0));
        grid.register_device([1, 0, 0], DeviceKind::Commutator { resistance: 1.0, inertia: 1.0 });
        let node = grid.device_node([1, 0, 0], 2).unwrap();
        grid.set_rotor_speed(node, -48.0);
        assert_eq!(grid.assembly_speed([0, 0, 0]), Some(-48.0));
        assert_eq!(grid.assembly_speed([5, 0, 0]), None);
    }

    #[test]
    fn a_rotor_assembly_sums_along_its_axis() {
        let mut grid = WorldGrid::new();
        grid.register_rotor_part([0, 0, 0], RotorPart::plain(0.1, 0));
        grid.register_rotor_part([1, 0, 0], RotorPart::induction(0.5, 0.5, 1.0, false, 0));
        grid.register_rotor_part([2, 0, 0], RotorPart::induction(2.0, 1.0, 4.0, true, 0));
        grid.register_rotor_part([0, 1, 0], RotorPart::plain(0.1, 1));
        let assembly = grid.rotor_assembly([0, 0, 0], 0);
        assert_eq!(assembly.len(), 3);
        let (_, resistance, inertia, segments) = grid.assembly_values([0, 0, 0], 0);
        assert!((resistance - 1.5).abs() < 1e-9);
        assert!((inertia - 2.6).abs() < 1e-6);
        assert_eq!(segments, 3);
        // Along another axis the line stops at one part.
        assert_eq!(grid.rotor_assembly([0, 0, 0], 1).len(), 2);
        // The assembly is capped at eight segments.
        let mut grid = WorldGrid::new();
        for x in 0..12 {
            grid.register_rotor_part([x, 0, 0], RotorPart::plain(0.1, 0));
        }
        assert_eq!(grid.rotor_assembly([0, 0, 0], 0).len(), ROTOR_ASSEMBLY_MAX_SIZE);
    }

    /// Registers a powered winding at `winding`, its source at `source`, its
    /// magnetic axis `magnetic_axis` (0 x, 1 y, 2 z).
    fn power_winding(
        grid: &mut WorldGrid,
        winding: [i32; 3],
        source: [i32; 3],
        magnetic_axis: usize,
    ) {
        grid.register_device(
            winding,
            DeviceKind::Winding {
                resistance: 0.1,
                inductance: 0.001,
                magnetic_axis,
            },
        );
        grid.register_device(
            source,
            DeviceKind::VoltageSource {
                voltage: 10.0,
                resistance: 0.0,
            },
        );
        assert!(grid.connect(
            Endpoint::new(source, 0),
            Endpoint::new(winding, 0),
            entry(),
            1.0
        ));
        assert!(grid.connect(
            Endpoint::new(winding, 1),
            Endpoint::new(source, 1),
            entry(),
            1.0
        ));
    }

    #[test]
    fn a_large_induction_rotor_samples_windings_two_blocks_out() {
        // One block out is not sampled by a large rotor.
        let mut grid = WorldGrid::new();
        grid.register_rotor_part([0, 0, 0], RotorPart::induction(2.0, 1.0, 4.0, true, 0));
        power_winding(&mut grid, [0, 1, 0], [1, 1, 0], 1);
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        assert!(grid.winding_field([0, 1, 0]).unwrap().abs() > 0.0);
        assert_eq!(grid.assembly_values([0, 0, 0], 0).0, 0.0);

        // Two blocks out is: twelve samples (four sides times three offsets),
        // one of them this winding, times the ×4 multiplier.
        let mut grid = WorldGrid::new();
        grid.register_rotor_part([0, 0, 0], RotorPart::induction(2.0, 1.0, 4.0, true, 0));
        power_winding(&mut grid, [0, 2, 0], [1, 2, 0], 1);
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        let winding = grid.winding_field([0, 2, 0]).expect("a winding");
        assert!(winding.abs() > 0.0);
        let (field, _, _, _) = grid.assembly_values([0, 0, 0], 0);
        assert!((field - winding / 3.0).abs() < 1e-6, "{field} vs {winding}");
    }

    #[test]
    fn a_rotor_only_samples_a_winding_whose_magnetic_axis_faces_it() {
        // Beside the rotor on +Y, a Y-axis winding counts (a quarter of four).
        let mut grid = WorldGrid::new();
        grid.register_rotor_part([0, 0, 0], RotorPart::induction(0.5, 0.5, 1.0, false, 0));
        power_winding(&mut grid, [0, 1, 0], [1, 1, 0], 1);
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        let winding = grid.winding_field([0, 1, 0]).unwrap();
        assert!(winding.abs() > 0.0);
        assert!((grid.assembly_values([0, 0, 0], 0).0 - winding / 4.0).abs() < 1e-6);
        // A Z-axis winding in the same place does not.
        let mut grid = WorldGrid::new();
        grid.register_rotor_part([0, 0, 0], RotorPart::induction(0.5, 0.5, 1.0, false, 0));
        power_winding(&mut grid, [0, 1, 0], [1, 1, 0], 2);
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        assert!(grid.winding_field([0, 1, 0]).unwrap().abs() > 0.0);
        assert_eq!(grid.assembly_values([0, 0, 0], 0).0, 0.0);
    }

    #[test]
    fn a_winding_field_flip_does_not_cross_zero() {
        // `fieldCalc`: a sign change emits a thousandth of the new sign.
        assert_eq!(smoothed_field(3.0, -2.0), -0.001);
        assert_eq!(smoothed_field(-3.0, 2.0), 0.001);
        // Same sign keeps the field.
        assert_eq!(smoothed_field(3.0, 2.0), 2.0);
        assert_eq!(smoothed_field(-3.0, -2.0), -2.0);
        // A zero previous value is no flip.
        assert_eq!(smoothed_field(0.0, -2.0), -2.0);
    }

    #[test]
    fn a_winding_part_reads_its_mains_coil() {
        let mut grid = WorldGrid::new();
        power_winding(&mut grid, [0, 0, 0], [1, 0, 0], 1);
        // The other parts of the line share the main's coil.
        grid.register_winding_part([0, 1, 0], [0, 0, 0]);
        grid.register_winding_part([0, 2, 0], [0, 0, 0]);
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        let main = grid.winding_field([0, 0, 0]).unwrap();
        assert_eq!(grid.winding_main([0, 2, 0]), Some([0, 0, 0]));
        assert_eq!(grid.winding_axis([0, 2, 0]), Some(1));
        assert_eq!(grid.winding_field([0, 2, 0]), Some(main));
        // Removing the main forgets its line.
        grid.remove_winding_part([0, 0, 0]);
        assert_eq!(grid.winding_main([0, 2, 0]), None);
        assert_eq!(grid.winding_field([0, 2, 0]), None);
    }

    #[test]
    fn a_windings_field_reaches_a_commutators_coupling() {
        let mut grid = WorldGrid::new();
        grid.register_device(
            [0, 0, 0],
            DeviceKind::Commutator { resistance: 1e-6, inertia: 0.1 },
        );
        grid.register_rotor_part([0, 0, 0], RotorPart::plain(0.1, 0));
        grid.register_device(
            [1, 1, 0],
            DeviceKind::Winding { resistance: 0.1, inductance: 0.001, magnetic_axis: 1 },
        );
        grid.register_rotor_part([1, 0, 0], RotorPart::induction(0.5, 0.5, 1.0, false, 0));
        // The induction rotor at [1,0,0] samples the winding beside it at
        // [1,1,0]: its coil is powered by a source between its terminals.
        grid.register_device([2, 0, 0], DeviceKind::VoltageSource { voltage: 10.0, resistance: 0.0 });
        assert!(grid.connect(
            Endpoint::new([2, 0, 0], 0),
            Endpoint::new([1, 1, 0], 0),
            entry(),
            1.0
        ));
        assert!(grid.connect(
            Endpoint::new([1, 1, 0], 1),
            Endpoint::new([2, 0, 0], 1),
            entry(),
            1.0
        ));
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        let winding = grid.winding_field([1, 1, 0]).expect("a winding");
        assert!(winding.abs() > 0.0, "{winding}");
        // A normal rotor averages over its four sides, so one winding of four
        // gives a quarter of its field.
        let (field, _, _, _) = grid.assembly_values([0, 0, 0], 0);
        assert!((field - winding / 4.0).abs() < 1e-6, "{field} vs {winding}");
        // Driving the rotor makes the coupling generate.
        let node = grid.device_node([0, 0, 0], 2).unwrap();
        grid.set_generator_field(node, field);
        grid.set_rotor_speed(node, 60.0);
        grid.register_device([0, 0, 2], DeviceKind::Resistor { resistance: 10.0 });
        assert!(grid.connect(
            Endpoint::new([0, 0, 0], 0),
            Endpoint::new([0, 0, 2], 0),
            entry(),
            1.0
        ));
        assert!(grid.connect(
            Endpoint::new([0, 0, 2], 1),
            Endpoint::new([0, 0, 0], 1),
            entry(),
            1.0
        ));
        for _ in 0..8 {
            grid.tick(false, |_| 20.0);
        }
        let voltage = grid.terminal_value([0, 0, 0], 0).unwrap();
        assert!(voltage.abs() > 1.0, "{voltage}");
        assert!(grid.generator_emf(node).is_some());
        // The coupling pushed back on the rotor once converged.
        assert!(grid.take_rotor_force(node).abs() > 0.0);
    }

    #[test]
    fn a_motor_coil_draws_current_and_a_generator_loads_its_rotor() {
        let mut grid = WorldGrid::new();
        grid.register_device(
            [0, 0, 0],
            DeviceKind::ElectricMotor { resistance: crate::generator::MOTOR_RESISTANCE },
        );
        grid.register_device([2, 0, 0], DeviceKind::VoltageSource { voltage: 100.0, resistance: 0.0 });
        assert!(grid.connect(
            Endpoint::new([2, 0, 0], 0),
            Endpoint::new([0, 0, 0], 0),
            entry(),
            1.0
        ));
        assert!(grid.connect(
            Endpoint::new([0, 0, 0], 1),
            Endpoint::new([2, 0, 0], 1),
            entry(),
            1.0
        ));
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        let wire = grid.device_wire([0, 0, 0], 0).unwrap();
        let (current, voltage) = grid.wire_current_voltage(wire).unwrap();
        assert!(current.abs() > 1.0, "{current}");
        assert!(voltage.abs() > 50.0, "{voltage}");
        // The dynamic resistance lowers the coil's resistance under load.
        grid.set_motor_resistance([0, 0, 0], 12.8);
        for _ in 0..4 {
            grid.tick(false, |_| 20.0);
        }
        let wire = grid.device_wire([0, 0, 0], 0).unwrap();
        let (heavier, _) = grid.wire_current_voltage(wire).unwrap();
        assert!(heavier.abs() > current.abs());
    }
}
