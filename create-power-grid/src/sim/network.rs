//! The electrical network: nodes, wires, couplings and the solve cycle, a port
//! of upstream `org.patryk3211.powergrid.electricity.sim.ElectricalNetwork`.
//!
//! Nodes and wires live in slot arenas, so a handle stays valid until it is
//! removed, as Java references do. The matrix order (`order`) is upstream's
//! `nodes` list: a node's matrix index is its position there, and removing a
//! node shifts the indices of the nodes after it, as upstream does.

use std::collections::HashMap;

use super::arena::Arena;
use super::mna::{Mna, Precision};
use super::wire::{self, WireKind};

/// Node handle.
pub type NodeId = usize;
/// Wire handle.
pub type WireId = usize;

/// Java's `Math.signum`: zero for zero, unlike Rust's `f64::signum`.
fn java_signum(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// The minimum conductance the solver adds to keep a matrix solvable, upstream
/// `ElectricalNetwork.G_MIN`.
pub const G_MIN: f64 = 1e-8;

/// The default Newton iteration limit, upstream `maxIterations = b -> 200`.
pub const MAX_ITERATIONS: u32 = 200;

/// A rotor a generator coupling drives (`IRotor`).
///
/// Upstream's rotor is the rotor assembly's shared `RotorBehaviour`; here the state
/// lives with the coupling that drives it, so it moves with its node when a network
/// splits or merges.
#[derive(Clone, Debug, Default)]
pub struct RotorState {
    /// The assembly's summed inertia (`RotorBehaviour.getInertia`).
    pub inertia: f32,
    /// Angular velocity in RPM (`RotorBehaviour.getAngularVelocity`).
    pub angular_velocity: f32,
    /// The force the coupling added since the owner last integrated it
    /// (`RotorBehaviour.applyTickForce`'s `totalForce`).
    pub tick_force: f32,
}

impl RotorState {
    /// `IRotor.getAngularVelocityRadians`: RPM to radians per second.
    pub fn angular_velocity_radians(&self) -> f32 {
        self.angular_velocity * std::f32::consts::PI / 30.0
    }

    /// `RotorBehaviour.applyTickForce`: forces below a thousandth are noise,
    /// and a rotor with no inertia takes none.
    pub fn apply_tick_force(&mut self, force: f32) {
        if self.inertia <= 0.0 {
            return;
        }
        if force.abs() > 0.001 {
            self.tick_force += force;
        }
    }
}

/// The extra state of a generator coupling (`GeneratorCoupling`), a voltage
/// source coupling that also drives a rotor.
///
/// `back_emf` is the field's braking term folded into the source resistance,
/// `emf_value` the current-dependent correction to the source voltage.
#[derive(Clone, Debug)]
pub struct GeneratorState {
    /// The configured winding resistance, before the back-EMF term.
    pub base_resistance: f64,
    /// `field^2 * deltaTime / inertia`, added to the resistance.
    pub back_emf: f64,
    /// `-back_emf * current` while converged, saved across ticks.
    pub emf_value: f64,
    /// The magnetic field the winding sees.
    pub field: f64,
    /// What the field is recalculated from (`Precalculated<Float>`), set by
    /// the device from its windings before the solve.
    pub field_strength: f32,
    pub rotor: RotorState,
}

/// A voltage source coupling (`VoltageSourceCoupling`).
#[derive(Clone, Debug)]
pub struct VoltageSource {
    pub positive: NodeId,
    pub negative: Option<NodeId>,
    pub voltage: f64,
    /// Upstream stores resistance, not conductance, for this coupling.
    pub resistance: f64,
    /// Present for a generator coupling (`GeneratorCoupling`), which is a
    /// voltage source that also drives a rotor.
    pub generator: Option<GeneratorState>,
}

/// Which nodes a transformer coupling joins (`TransformerCoupling.Tr*`).
#[derive(Clone, Debug, PartialEq)]
pub enum TransformerKind {
    Tr1P1S {
        primary: NodeId,
        secondary: NodeId,
    },
    Tr1P2S {
        primary: NodeId,
        secondary1: NodeId,
        secondary2: NodeId,
    },
    Tr2P2S {
        primary1: NodeId,
        primary2: NodeId,
        secondary1: NodeId,
        secondary2: NodeId,
    },
}

/// A transformer coupling (`TransformerCoupling`).
#[derive(Clone, Debug)]
pub struct Transformer {
    pub ratio: f64,
    pub resistance: f64,
    pub kind: TransformerKind,
}

impl Transformer {
    pub fn coupled_nodes(&self) -> Vec<NodeId> {
        match self.kind {
            TransformerKind::Tr1P1S { primary, secondary } => vec![primary, secondary],
            TransformerKind::Tr1P2S {
                primary,
                secondary1,
                secondary2,
            } => vec![primary, secondary1, secondary2],
            TransformerKind::Tr2P2S {
                primary1,
                primary2,
                secondary1,
                secondary2,
            } => vec![primary1, primary2, secondary1, secondary2],
        }
    }
}

/// A node's kind (`ElectricNode` subclasses and `CouplingNode` subclasses).
#[derive(Clone, Debug)]
pub enum NodeKind {
    Floating,
    CurrentSource { current: f64 },
    VoltageSource(VoltageSource),
    Transformer(Transformer),
}

impl NodeKind {
    pub fn is_source(&self) -> bool {
        matches!(self, NodeKind::CurrentSource { .. } | NodeKind::VoltageSource(_))
    }
}

/// One node in a network.
#[derive(Clone, Debug)]
pub struct NodeEntry {
    /// Matrix index, or -1 when the node is a leaf.
    pub index: i32,
    pub kind: NodeKind,
    pub saved_value: f64,
}

/// One wire in a network.
#[derive(Clone, Debug)]
pub struct WireEntry {
    pub node1: Option<NodeId>,
    pub node2: Option<NodeId>,
    pub kind: WireKind,
    pub aggregate_power: f64,
    pub tick_count: u32,
}

/// Something that participates in the solve cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Element {
    Node(NodeId),
    Wire(WireId),
}

/// The electrical network, upstream `ElectricalNetwork`.
pub struct Network {
    pub add_g_min: bool,
    pub nodes: Arena<NodeEntry>,
    pub order: Vec<NodeId>,
    pub wires: Arena<WireEntry>,
    pub wire_order: Vec<WireId>,
    pub couplings: Vec<NodeId>,
    pub outer_hooks: Vec<Element>,
    pub multi_hooks: Vec<WireId>,
    pub inner_hooks: Vec<Element>,
    pub leaf_inner_hooks: Vec<Element>,
    pub residuals: Vec<Element>,
    pub leaf_nodes: HashMap<NodeId, Option<NodeId>>,
    pub mna: Option<Mna>,
    pub source_count: usize,
    pub ground_reference_count: usize,
    pub dirty: bool,
    pub conductance_delta: f64,
    pub conductance_updates: u32,
    pub count_updates: bool,
    pub stamp: u64,
    pub current_multi_tick: u32,
    pub max_iterations: u32,
    pub converged: bool,
    precision: Precision,
}

impl Network {
    pub fn new(add_g_min: bool) -> Self {
        let mut mna = Mna::new();
        mna.set_precision(Precision::default());
        Self {
            add_g_min,
            nodes: Arena::new(),
            order: Vec::new(),
            wires: Arena::new(),
            wire_order: Vec::new(),
            couplings: Vec::new(),
            outer_hooks: Vec::new(),
            multi_hooks: Vec::new(),
            inner_hooks: Vec::new(),
            leaf_inner_hooks: Vec::new(),
            residuals: Vec::new(),
            leaf_nodes: HashMap::new(),
            mna: Some(mna),
            source_count: 0,
            ground_reference_count: 0,
            dirty: true,
            conductance_delta: 0.0,
            conductance_updates: 0,
            count_updates: true,
            stamp: 0,
            current_multi_tick: 1,
            max_iterations: MAX_ITERATIONS,
            converged: false,
            precision: Precision::default(),
        }
    }

    pub fn set_precision(&mut self, absolute: f64, relative: f64, minimum: f64, search_alpha: f64) {
        self.precision = Precision {
            absolute,
            relative,
            minimum,
            search_alpha,
        };
        if let Some(mna) = &mut self.mna {
            mna.set_precision(self.precision);
        }
    }

    pub fn precision(&self) -> Precision {
        self.precision
    }

    pub fn cleanup(&mut self) {
        self.mna = None;
    }

    pub fn set_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn warm_up(&mut self, ticks: i32) {
        if let Some(mna) = &mut self.mna {
            mna.warm_up(ticks);
            self.converged = mna.is_converged();
        }
    }

    /// `ElectricalNetwork.getDeltaTime`: one 50 ms tick split over micro ticks.
    pub fn delta_time(&self) -> f64 {
        0.05 / self.current_multi_tick as f64
    }

    pub fn multi_tick(&self) -> u32 {
        self.current_multi_tick
    }

    pub fn size(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty() && self.leaf_nodes.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// `ElectricalNetwork.isConverged`: the solver's last verdict. During a
    /// solve the solver is out of the network, so the mirror holds the verdict
    /// hooks read.
    pub fn is_converged(&self) -> bool {
        self.converged
    }

    /// Whether this network owns `node` at the index the node records.
    pub fn has_node(&self, node: NodeId) -> bool {
        let Some(entry) = self.nodes.get(node) else {
            return false;
        };
        let index = entry.index;
        if index < 0 || index as usize >= self.order.len() {
            return false;
        }
        self.order[index as usize] == node
    }

    // ---- nodes ----

    pub fn add_node(&mut self, kind: NodeKind) -> NodeId {
        let id = self.nodes.insert(NodeEntry {
            index: -1,
            kind,
            saved_value: 0.0,
        });
        self.attach_node(id);
        id
    }

    fn attach_node(&mut self, id: NodeId) {
        if self.has_node(id) || self.leaf_nodes.contains_key(&id) {
            return;
        }
        let index = self.order.len();
        if let Some(entry) = self.nodes.get_mut(id) {
            entry.index = index as i32;
        }
        self.order.push(id);
        self.dirty = true;

        let kind = self.nodes.get(id).expect("just added").kind.clone();
        match &kind {
            NodeKind::CurrentSource { .. } => self.residuals.push(Element::Node(id)),
            NodeKind::VoltageSource(source) => {
                self.residuals.push(Element::Node(id));
                self.couplings.push(id);
                // `GeneratorCoupling` is an `IOuterHook`.
                if source.generator.is_some() {
                    self.outer_hooks.push(Element::Node(id));
                }
            }
            NodeKind::Transformer(_) => self.couplings.push(id),
            NodeKind::Floating => {}
        }
        if kind.is_source() {
            self.source_count += 1;
        }
        self.warm_up(5);
    }

    /// Removes a node for good. A node made a leaf stays in the arena (its
    /// handle is the leaf map's key), as upstream's Java object does.
    pub fn remove_node(&mut self, node: NodeId) {
        self.internal_remove_node(node);
        if !self.leaf_nodes.contains_key(&node) {
            self.nodes.remove(node);
        }
    }

    pub fn internal_remove_node(&mut self, node: NodeId) {
        if let Some(tracked) = self.leaf_nodes.remove(&node) {
            let _ = tracked;
            return;
        }
        let Some(entry) = self.nodes.get(node) else {
            return;
        };
        let index = entry.index;
        if index == -1 {
            return;
        }
        if index as usize >= self.order.len() || self.order[index as usize] != node {
            return;
        }
        let index = index as usize;
        // Shift the nodes after it back by one, the state vector included.
        if let Some(mut mna) = self.mna.take() {
            for i in index + 1..self.order.len() {
                let later = self.order[i];
                if let Some(entry) = self.nodes.get_mut(later) {
                    entry.index = (i - 1) as i32;
                }
                mna.shift_state(i, i - 1);
            }
            self.mna = Some(mna);
        } else {
            for i in index + 1..self.order.len() {
                let later = self.order[i];
                if let Some(entry) = self.nodes.get_mut(later) {
                    entry.index = (i - 1) as i32;
                }
            }
        }
        self.order.remove(index);

        let kind = self.nodes.get(node).expect("checked above").kind.clone();
        if let Some(entry) = self.nodes.get_mut(node) {
            entry.index = -1;
        }
        self.couplings.retain(|&n| n != node);
        self.residuals.retain(|e| *e != Element::Node(node));
        self.outer_hooks.retain(|e| *e != Element::Node(node));
        if kind.is_source() {
            self.source_count -= 1;
        }
        self.warm_up(3);
        self.set_dirty();
    }

    pub fn add_floating_node(&mut self) -> NodeId {
        self.add_node(NodeKind::Floating)
    }

    pub fn add_current_source_node(&mut self, current: f64) -> NodeId {
        self.add_node(NodeKind::CurrentSource { current })
    }

    pub fn add_voltage_source(
        &mut self,
        positive: NodeId,
        negative: Option<NodeId>,
        resistance: f64,
        voltage: f64,
    ) -> NodeId {
        self.add_node(NodeKind::VoltageSource(VoltageSource {
            positive,
            negative,
            voltage,
            resistance,
            generator: None,
        }))
    }

    /// Adds a generator coupling (`GeneratorCoupling`): a voltage source of
    /// `resistance` driving a rotor of `inertia`.
    pub fn add_generator(
        &mut self,
        positive: NodeId,
        negative: Option<NodeId>,
        resistance: f64,
        inertia: f32,
    ) -> NodeId {
        let base = if resistance > 0.0 { resistance } else { 1e8 };
        self.add_node(NodeKind::VoltageSource(VoltageSource {
            positive,
            negative,
            voltage: 0.0,
            resistance: base,
            generator: Some(GeneratorState {
                base_resistance: base,
                back_emf: 0.0,
                emf_value: 0.0,
                field: 0.0,
                field_strength: 0.0,
                rotor: RotorState {
                    inertia,
                    ..Default::default()
                },
            }),
        }))
    }

    pub fn add_transformer(&mut self, ratio: f64, resistance: f64, kind: TransformerKind) -> NodeId {
        self.add_node(NodeKind::Transformer(Transformer {
            ratio,
            resistance,
            kind,
        }))
    }

    pub fn set_current_source(&mut self, node: NodeId, current: f64) {
        if let Some(entry) = self.nodes.get_mut(node)
            && let NodeKind::CurrentSource { current: c } = &mut entry.kind
        {
            *c = current;
        }
    }

    pub fn set_voltage(&mut self, node: NodeId, voltage: f64) {
        if let Some(entry) = self.nodes.get_mut(node)
            && let NodeKind::VoltageSource(source) = &mut entry.kind
        {
            source.voltage = voltage;
        }
    }

    pub fn set_voltage_resistance(&mut self, node: NodeId, resistance: f64) {
        let Some(entry) = self.nodes.get(node) else {
            return;
        };
        let index = entry.index.max(0) as usize;
        let NodeKind::VoltageSource(source) = &entry.kind else {
            return;
        };
        let old = source.resistance;
        // `GeneratorCoupling.setResistance` overrides the plain setter: the
        // value is the base winding resistance, and the back-EMF term stays on
        // top of it.
        let (base, effective) = match &source.generator {
            Some(generator) => {
                let base = if resistance > 0.0 { resistance } else { 1e8 };
                (Some(base), base + generator.back_emf)
            }
            None => (None, resistance),
        };
        if let Some(entry) = self.nodes.get_mut(node)
            && let NodeKind::VoltageSource(source) = &mut entry.kind
        {
            source.resistance = effective;
            if let (Some(base), Some(generator)) = (base, &mut source.generator) {
                generator.base_resistance = base;
            }
        }
        self.alter_conductance_matrix(index, index, -f64::from(effective as f32 - old as f32));
    }

    // ---- generator couplings ----

    /// The generator state of a coupling node, if it is one.
    pub fn generator(&self, node: NodeId) -> Option<&GeneratorState> {
        match &self.nodes.get(node)?.kind {
            NodeKind::VoltageSource(source) => source.generator.as_ref(),
            _ => None,
        }
    }

    pub fn generator_mut(&mut self, node: NodeId) -> Option<&mut GeneratorState> {
        match &mut self.nodes.get_mut(node)?.kind {
            NodeKind::VoltageSource(source) => source.generator.as_mut(),
            _ => None,
        }
    }

    /// Sets what the winding's field is calculated from, upstream
    /// `GeneratorCoupling.setFieldStrengthProvider`'s provider value.
    pub fn set_generator_field_strength(&mut self, node: NodeId, strength: f32) {
        if let Some(generator) = self.generator_mut(node) {
            generator.field_strength = strength;
        }
    }

    /// The rotor this coupling drives.
    pub fn rotor(&self, node: NodeId) -> Option<&RotorState> {
        Some(&self.generator(node)?.rotor)
    }

    pub fn rotor_mut(&mut self, node: NodeId) -> Option<&mut RotorState> {
        Some(&mut self.generator_mut(node)?.rotor)
    }

    /// Takes the force the coupling added, for the rotor owner to integrate.
    pub fn take_rotor_force(&mut self, node: NodeId) -> f32 {
        match self.rotor_mut(node) {
            Some(rotor) => std::mem::take(&mut rotor.tick_force),
            None => 0.0,
        }
    }

    /// Sets the rotor's angular velocity in RPM, as a force source does.
    pub fn set_rotor_speed(&mut self, node: NodeId, rpm: f32) {
        if let Some(rotor) = self.rotor_mut(node) {
            rotor.angular_velocity = if rpm.is_finite() { rpm } else { 0.0 };
        }
    }

    /// The saved EMF state of a coupling, `GeneratorCoupling.getEmfValue`.
    pub fn generator_emf_value(&self, node: NodeId) -> Option<f64> {
        Some(self.generator(node)?.emf_value)
    }

    /// Restores the saved EMF state, `GeneratorCoupling.setEmfValue`.
    pub fn set_generator_emf_value(&mut self, node: NodeId, emf: f64) {
        if let Some(generator) = self.generator_mut(node) {
            generator.emf_value = emf;
        }
    }


    pub fn set_transformer_ratio(&mut self, node: NodeId, ratio: f64) {
        let Some(entry) = self.nodes.get(node).cloned() else {
            return;
        };
        let NodeKind::Transformer(transformer) = entry.kind else {
            return;
        };
        let index = entry.index.max(0) as usize;
        let change = ratio - transformer.ratio;
        if let Some(target) = self.transformer_mut(node) {
            target.ratio = ratio;
        }
        let adds: Vec<(usize, usize, f64)> = match transformer.kind {
            TransformerKind::Tr1P1S { primary, .. } => vec![
                (index, self.index_of(primary), change),
                (self.index_of(primary), index, -change),
            ],
            TransformerKind::Tr1P2S { primary, .. } => vec![
                (index, self.index_of(primary), change),
                (self.index_of(primary), index, -change),
            ],
            TransformerKind::Tr2P2S {
                primary1,
                primary2,
                ..
            } => vec![
                (index, self.index_of(primary1), change),
                (index, self.index_of(primary2), -change),
                (self.index_of(primary1), index, change),
                (self.index_of(primary2), index, -change),
            ],
        };
        for (row, column, value) in adds {
            self.alter_conductance_matrix(row, column, value);
        }
    }

    fn transformer_mut(&mut self, node: NodeId) -> Option<&mut Transformer> {
        match &mut self.nodes.get_mut(node)?.kind {
            NodeKind::Transformer(t) => Some(t),
            _ => None,
        }
    }

    /// The matrix index of `node`, or 0 when it has none.
    pub fn index_of(&self, node: NodeId) -> usize {
        self.nodes
            .get(node)
            .map(|entry| entry.index.max(0) as usize)
            .unwrap_or(0)
    }

    // ---- wires ----

    pub fn add_wire(
        &mut self,
        kind: WireKind,
        node1: Option<NodeId>,
        node2: Option<NodeId>,
    ) -> WireId {
        let id = self.wires.insert(WireEntry {
            node1,
            node2,
            kind,
            aggregate_power: 0.0,
            tick_count: 0,
        });
        self.attach_wire(id);
        id
    }

    fn attach_wire(&mut self, id: WireId) {
        let Some(entry) = self.wires.get(id) else {
            return;
        };
        let kind = entry.kind.clone();
        self.wire_order.push(id);
        self.multi_hooks.push(id);
        if kind.is_source() {
            self.source_count += 1;
        }
        if entry.node1.is_none() || entry.node2.is_none() {
            self.ground_reference_count += 1;
        }
        if kind.is_outer_hook() {
            self.outer_hooks.push(Element::Wire(id));
        }
        if kind.is_solver_hook() {
            let coupled = self.wire_coupled_nodes(id);
            if coupled.iter().all(|&node| !self.is_leaf(node)) {
                self.inner_hooks.push(Element::Wire(id));
            } else {
                self.leaf_inner_hooks.push(Element::Wire(id));
            }
        }
        if kind.is_static_residual() {
            self.residuals.push(Element::Wire(id));
        }
        let conductance = self.wire_conductance(id);
        if let Some(mut mna) = self.mna.take() {
            self.update_conductance_with(&mut mna, id, conductance);
            self.mna = Some(mna);
        }
        self.warm_up(1);
    }

    pub fn remove_wire(&mut self, id: WireId) {
        if !self.wires.contains(id) {
            return;
        }
        // `ElectricalNetwork.removeWire`: take the wire's admittance back out
        // of the Jacobian and give back its source and ground-reference counts.
        if let Some(entry) = self.wires.get(id) {
            if entry.kind.is_source() {
                self.source_count = self.source_count.saturating_sub(1);
            }
            if entry.node1.is_none() || entry.node2.is_none() {
                self.ground_reference_count = self.ground_reference_count.saturating_sub(1);
            }
        }
        if let Some(mut mna) = self.mna.take() {
            let conductance = self.wire_conductance(id);
            self.update_conductance_with(&mut mna, id, -conductance);
            self.mna = Some(mna);
        }
        self.wires.remove(id);
        self.wire_order.retain(|&w| w != id);
        self.multi_hooks.retain(|&w| w != id);
        self.outer_hooks.retain(|e| *e != Element::Wire(id));
        self.inner_hooks.retain(|e| *e != Element::Wire(id));
        self.leaf_inner_hooks.retain(|e| *e != Element::Wire(id));
        self.residuals.retain(|e| *e != Element::Wire(id));
        self.warm_up(1);
    }

    /// The wire's conductance at the current time step.
    pub fn wire_conductance(&self, id: WireId) -> f64 {
        match self.wires.get(id) {
            Some(entry) => wire::conductance(entry, self.delta_time()),
            None => 0.0,
        }
    }

    /// `AbstractElectricWire.current`.
    pub fn wire_current(&self, id: WireId) -> f64 {
        let Some(entry) = self.wires.get(id) else {
            return 0.0;
        };
        let voltage = self.wire_potential_difference(id);
        wire::current(entry, self.is_leaf_of(entry), voltage, self.delta_time())
    }

    /// `AbstractElectricWire.current` while the solver is out of the network.
    pub fn wire_current_with(&self, mna: &Mna, id: WireId) -> f64 {
        let Some(entry) = self.wires.get(id) else {
            return 0.0;
        };
        let voltage = self.wire_potential_difference_with(mna, entry);
        wire::current(entry, self.is_leaf_of(entry), voltage, self.delta_time())
    }

    /// `AbstractElectricWire.potentialDifference`.
    pub fn wire_potential_difference(&self, id: WireId) -> f64 {
        let Some(entry) = self.wires.get(id) else {
            return 0.0;
        };
        self.wire_potential_difference_of(entry)
    }

    /// `AbstractElectricWire.potentialDifference`, from the entry alone.
    pub fn wire_potential_difference_of(&self, entry: &WireEntry) -> f64 {
        let v1 = entry.node1.map(|n| self.get_value(n)).unwrap_or(0.0);
        let v2 = entry.node2.map(|n| self.get_value(n)).unwrap_or(0.0);
        match (entry.node1, entry.node2) {
            (None, Some(_)) => -v2,
            (Some(_), None) => v1,
            _ => v1 - v2,
        }
    }

    /// `AbstractElectricWire.potentialDifference`, reading the given solver.
    pub fn wire_potential_difference_with(&self, mna: &Mna, entry: &WireEntry) -> f64 {
        let value = |node: Option<NodeId>| node.and_then(|n| self.try_get_value_with(mna, n)).unwrap_or(0.0);
        let v1 = value(entry.node1);
        let v2 = value(entry.node2);
        match (entry.node1, entry.node2) {
            (None, Some(_)) => -v2,
            (Some(_), None) => v1,
            _ => v1 - v2,
        }
    }

    /// Whether either end of this wire is an eliminated leaf.
    pub fn is_leaf_of(&self, entry: &WireEntry) -> bool {
        entry.node1.is_some_and(|n| self.is_leaf(n)) || entry.node2.is_some_and(|n| self.is_leaf(n))
    }

    /// `AbstractElectricWire.internalPower`.
    pub fn wire_internal_power(&self, id: WireId) -> f64 {
        self.wire_current(id) * self.wire_potential_difference(id)
    }

    pub fn wire_coupled_nodes(&self, id: WireId) -> Vec<NodeId> {
        match self.wires.get(id) {
            Some(entry) => [entry.node1, entry.node2].into_iter().flatten().collect(),
            None => Vec::new(),
        }
    }

    pub fn set_wire_nodes(&mut self, id: WireId, node1: Option<NodeId>, node2: Option<NodeId>) {
        let Some(entry) = self.wires.get_mut(id) else {
            return;
        };
        entry.node1 = node1;
        entry.node2 = node2;
        self.warm_up(1);
    }

    pub fn update_conductance(&mut self, id: WireId, change: f64) {
        if let Some(mut mna) = self.mna.take() {
            self.update_conductance_with(&mut mna, id, change);
            self.mna = Some(mna);
        }
    }

    pub(crate) fn update_conductance_with(&mut self, mna: &mut Mna, id: WireId, change: f64) {
        if self.dirty || change.abs() < G_MIN * 0.1 {
            return;
        }
        let Some(entry) = self.wires.get(id) else {
            return;
        };
        if entry.node1.is_some_and(|n| self.leaf_nodes.contains_key(&n))
            || entry.node2.is_some_and(|n| self.leaf_nodes.contains_key(&n))
        {
            return;
        }
        if entry.node1.is_some_and(|n| !self.has_node(n))
            || entry.node2.is_some_and(|n| !self.has_node(n))
        {
            return;
        }
        if entry.node1.is_some_and(|n| self.index_of(n) == 0 && !self.has_node(n))
            || entry.node2.is_some_and(|n| self.index_of(n) == 0 && !self.has_node(n))
        {
            return;
        }
        self.conductance_delta += change.abs();
        if self.count_updates {
            self.conductance_updates += 1;
        }
        self.stamp_wire(mna, id, change);
    }

    /// `ElectricalNetwork.alterConductanceMatrix`.
    pub fn alter_conductance_matrix(&mut self, row: usize, column: usize, change: f64) {
        if let Some(mut mna) = self.mna.take() {
            self.alter_conductance_matrix_with(&mut mna, row, column, change);
            self.mna = Some(mna);
        }
    }

    fn alter_conductance_matrix_with(
        &mut self,
        mna: &mut Mna,
        row: usize,
        column: usize,
        change: f64,
    ) {
        if self.dirty || change.abs() < G_MIN * 0.1 {
            return;
        }
        mna.jacobian_add(row, column, change);
    }

    pub fn update_resistance(&mut self, id: WireId, old_resistance: f64) {
        let mut change = self.wire_conductance(id);
        if old_resistance != 0.0 {
            change -= 1.0 / old_resistance;
        }
        self.update_conductance(id, change);
    }

    /// Stamps a wire's admittance into the Jacobian.
    pub fn stamp_wire(&mut self, mna: &mut Mna, id: WireId, change: f64) {
        let Some(entry) = self.wires.get(id) else {
            return;
        };
        let (n1, n2) = (entry.node1, entry.node2);
        match (n1, n2) {
            (Some(a), Some(b)) => {
                let (i1, i2) = (self.index_of(a), self.index_of(b));
                mna.jacobian_add(i1, i1, change);
                mna.jacobian_add(i2, i2, change);
                mna.jacobian_add(i1, i2, -change);
                mna.jacobian_add(i2, i1, -change);
            }
            (Some(a), None) | (None, Some(a)) => {
                let i = self.index_of(a);
                mna.jacobian_add(i, i, change);
            }
            (None, None) => {}
        }
    }

    // ---- values ----

    pub fn try_get_value(&self, node: NodeId) -> Option<f64> {
        self.try_get_value_with(self.mna.as_ref()?, node)
    }

    /// `tryGetValue` reading the given solver, for a solve in progress.
    pub fn try_get_value_with(&self, mna: &Mna, node: NodeId) -> Option<f64> {
        if self.leaf_nodes.contains_key(&node) {
            return match self.leaf_nodes[&node] {
                Some(tracked) => self.try_get_value_with(mna, tracked),
                None => Some(0.0),
            };
        }
        let entry = self.nodes.get(node)?;
        let index = entry.index;
        if index == -1 {
            return None;
        }
        if index < 0 || index as usize >= self.order.len() {
            return Some(0.0);
        }
        let value = mna.state_value(index as usize);
        Some(if value.is_finite() { value } else { 0.0 })
    }

    pub fn get_value(&self, node: NodeId) -> f64 {
        self.try_get_value(node).unwrap_or(0.0)
    }

    /// `getValue` reading the given solver, for a solve in progress.
    pub fn get_value_with(&self, mna: &Mna, node: NodeId) -> f64 {
        self.try_get_value_with(mna, node).unwrap_or(0.0)
    }

    pub fn set_value(&mut self, node: NodeId, value: f64) {
        if self.dirty || self.leaf_nodes.contains_key(&node) {
            return;
        }
        let Some(entry) = self.nodes.get(node) else {
            return;
        };
        let index = entry.index;
        if index < 0 || index as usize >= self.order.len() {
            return;
        }
        if let Some(mna) = &mut self.mna {
            mna.set_state_value(index as usize, value);
        }
    }

    pub fn swap_nodes(&mut self, a: NodeId, b: NodeId) {
        let (Some(entry_a), Some(entry_b)) = (self.nodes.get(a), self.nodes.get(b)) else {
            return;
        };
        if entry_a.index < 0 || entry_b.index < 0 {
            return;
        }
        let (index_a, index_b) = (entry_a.index as usize, entry_b.index as usize);
        self.order.swap(index_a, index_b);
        if let Some(entry) = self.nodes.get_mut(a) {
            entry.index = index_b as i32;
        }
        if let Some(entry) = self.nodes.get_mut(b) {
            entry.index = index_a as i32;
        }
        if let Some(mna) = &mut self.mna {
            mna.swap_state(index_a, index_b);
        }
        self.dirty = true;
    }

    // ---- leaves ----

    pub fn is_leaf(&self, node: NodeId) -> bool {
        self.leaf_nodes.contains_key(&node)
    }

    pub fn make_leaf(&mut self, node: NodeId, tracked: Option<NodeId>) {
        assert_ne!(Some(node), tracked, "a node cannot track itself");
        if self.has_node(node) {
            self.internal_remove_node(node);
            self.leaf_nodes.insert(node, tracked);
            if let Some(entry) = self.nodes.get_mut(node) {
                entry.index = -1;
            }
            let touching: Vec<Element> = self
                .inner_hooks
                .iter()
                .copied()
                .filter(|element| self.element_coupled_nodes(*element).contains(&node))
                .collect();
            self.inner_hooks.retain(|element| !touching.contains(element));
            let moved = touching;
            for element in moved {
                self.leaf_inner_hooks.push(element);
            }
        } else if let std::collections::hash_map::Entry::Occupied(mut entry) =
            self.leaf_nodes.entry(node)
        {
            entry.insert(tracked);
        }
    }

    pub fn remove_leaf(&mut self, node: NodeId) {
        if self.has_node(node) || self.leaf_nodes.remove(&node).is_none() {
            return;
        }
        self.attach_node(node);
        let enabled: Vec<Element> = self
            .leaf_inner_hooks
            .iter()
            .copied()
            .filter(|element| {
                self.element_coupled_nodes(*element)
                    .iter()
                    .all(|&n| !self.is_leaf(n))
            })
            .collect();
        self.leaf_inner_hooks.retain(|element| !enabled.contains(element));
        for element in enabled {
            self.inner_hooks.push(element);
        }
    }

    fn element_coupled_nodes(&self, element: Element) -> Vec<NodeId> {
        match element {
            Element::Wire(id) => self.wire_coupled_nodes(id),
            Element::Node(id) => self.node_coupled_nodes(id),
        }
    }

    fn node_coupled_nodes(&self, node: NodeId) -> Vec<NodeId> {
        match self.nodes.get(node).map(|e| &e.kind) {
            Some(NodeKind::VoltageSource(source)) => {
                [Some(source.positive), source.negative]
                    .into_iter()
                    .flatten()
                    .collect()
            }
            Some(NodeKind::Transformer(transformer)) => transformer.coupled_nodes(),
            _ => Vec::new(),
        }
    }

    // ---- couplings ----

    fn couple_node(&mut self, mna: &mut Mna, node: NodeId) {
        let Some(entry) = self.nodes.get(node) else {
            return;
        };
        let index = entry.index.max(0) as usize;
        match entry.kind.clone() {
            NodeKind::VoltageSource(source) => {
                let positive = self.index_of(source.positive);
                mna.jacobian_add(index, positive, 1.0);
                mna.jacobian_add(positive, index, 1.0);
                mna.jacobian_add(index, index, -source.resistance);
                if let Some(negative) = source.negative {
                    let negative = self.index_of(negative);
                    mna.jacobian_add(index, negative, -1.0);
                    mna.jacobian_add(negative, index, -1.0);
                }
            }
            NodeKind::Transformer(transformer) => match transformer.kind {
                TransformerKind::Tr1P1S { primary, secondary } => {
                    let (p, s) = (self.index_of(primary), self.index_of(secondary));
                    mna.jacobian_add(index, index, transformer.resistance);
                    mna.jacobian_add(index, p, transformer.ratio);
                    mna.jacobian_add(index, s, -1.0);
                    mna.jacobian_add(s, index, 1.0);
                    mna.jacobian_add(p, index, -transformer.ratio);
                }
                TransformerKind::Tr1P2S {
                    primary,
                    secondary1,
                    secondary2,
                } => {
                    let (p, s1, s2) = (
                        self.index_of(primary),
                        self.index_of(secondary1),
                        self.index_of(secondary2),
                    );
                    mna.jacobian_add(index, index, transformer.resistance);
                    mna.jacobian_add(index, p, transformer.ratio);
                    mna.jacobian_add(index, s1, -1.0);
                    mna.jacobian_add(index, s2, 1.0);
                    mna.jacobian_add(s1, index, 1.0);
                    mna.jacobian_add(s2, index, -1.0);
                    mna.jacobian_add(p, index, -transformer.ratio);
                    mna.jacobian_add(p, p, G_MIN / 2.0);
                    mna.jacobian_add(s1, s1, G_MIN / 2.0);
                    mna.jacobian_add(p, s1, -G_MIN / 2.0);
                    mna.jacobian_add(s1, p, -G_MIN / 2.0);
                }
                TransformerKind::Tr2P2S {
                    primary1,
                    primary2,
                    secondary1,
                    secondary2,
                } => {
                    let (p1, p2, s1, s2) = (
                        self.index_of(primary1),
                        self.index_of(primary2),
                        self.index_of(secondary1),
                        self.index_of(secondary2),
                    );
                    mna.jacobian_add(index, index, -transformer.resistance);
                    mna.jacobian_add(index, p1, transformer.ratio);
                    mna.jacobian_add(index, p2, -transformer.ratio);
                    mna.jacobian_add(index, s2, 1.0);
                    mna.jacobian_add(index, s1, -1.0);
                    mna.jacobian_add(s2, index, 1.0);
                    mna.jacobian_add(s1, index, -1.0);
                    mna.jacobian_add(p1, index, transformer.ratio);
                    mna.jacobian_add(p2, index, -transformer.ratio);
                    mna.jacobian_add(p2, p2, G_MIN / 2.0);
                    mna.jacobian_add(s2, s2, G_MIN / 2.0);
                    mna.jacobian_add(p2, s2, -G_MIN / 2.0);
                    mna.jacobian_add(s2, p2, -G_MIN / 2.0);
                    mna.jacobian_add(p1, p1, G_MIN / 2.0);
                    mna.jacobian_add(s1, s1, G_MIN / 2.0);
                    mna.jacobian_add(p1, s1, -G_MIN / 2.0);
                    mna.jacobian_add(s1, p1, -G_MIN / 2.0);
                }
            },
            _ => {}
        }
    }

    // ---- solving ----

    fn populate_conductance_matrix(&mut self) {
        let Some(mut mna) = self.mna.take() else {
            return;
        };
        mna.jacobian_prepare_for_write();
        self.conductance_delta = 0.0;
        self.conductance_updates = 0;

        let mut stale = Vec::new();
        let ids: Vec<WireId> = self.wire_order.clone();
        for id in ids {
            let Some(entry) = self.wires.get(id) else {
                continue;
            };
            let g = wire::conductance(entry, self.delta_time());
            if !g.is_finite() {
                continue;
            }
            let mut skip = false;
            for node in [entry.node1, entry.node2].into_iter().flatten() {
                if self.leaf_nodes.contains_key(&node) {
                    skip = true;
                    break;
                }
                if !self.has_node(node) {
                    stale.push(id);
                    skip = true;
                    break;
                }
            }
            if skip {
                continue;
            }
            self.stamp_wire(&mut mna, id, g);
        }
        stale.sort_unstable();
        stale.dedup();
        for id in stale {
            self.remove_wire(id);
        }
        let couplings: Vec<NodeId> = self.couplings.clone();
        for node in couplings {
            if self.nodes.contains(node) {
                self.couple_node(&mut mna, node);
            }
        }

        if self.add_g_min {
            let mut should_anchor = true;
            let mut anchor: Option<NodeId> = None;
            let mut any_node: Option<NodeId> = None;
            for &node in &self.order {
                let Some(entry) = self.nodes.get(node) else {
                    continue;
                };
                match &entry.kind {
                    NodeKind::CurrentSource { .. } => should_anchor = false,
                    NodeKind::VoltageSource(source) => {
                        if anchor.is_none()
                            && let Some(negative) = source.negative
                            && matches!(
                                self.nodes.get(negative).map(|e| &e.kind),
                                Some(NodeKind::Floating)
                            )
                        {
                            anchor = Some(negative);
                        }
                    }
                    NodeKind::Floating => {
                        if any_node.is_none() {
                            any_node = Some(node);
                        }
                    }
                    NodeKind::Transformer(_) => {}
                }
            }
            if self.ground_reference_count == 0 && should_anchor {
                if let Some(node) = anchor.or(any_node) {
                    let index = self.index_of(node);
                    mna.jacobian_add(index, index, 1000.0);
                }
            }
        }
        mna.finish_jacobian_write();
        self.mna = Some(mna);
    }

    /// The connected pieces of this network: for each, the nodes and wires
    /// reachable from one another through wires and couplings. Ground is not
    /// a member; a wire to ground joins nothing to anything else.
    ///
    /// Leaf nodes are followed like any other node (a wire reaches them), and
    /// [`extract`](Self::extract) moves a leaf as a leaf, keeping its tracked
    /// node relation and its wires together.
    pub fn components(&self) -> Vec<(std::collections::BTreeSet<NodeId>, std::collections::BTreeSet<WireId>)> {
        use std::collections::{BTreeSet, VecDeque};
        // node -> (other node, wire)
        let mut adjacency: HashMap<NodeId, Vec<(Option<NodeId>, WireId)>> = HashMap::new();
        for id in &self.wire_order {
            let Some(wire) = self.wires.get(*id) else {
                continue;
            };
            if let Some(node) = wire.node1 {
                adjacency.entry(node).or_default().push((wire.node2, *id));
            }
            if let Some(node) = wire.node2 {
                adjacency.entry(node).or_default().push((wire.node1, *id));
            }
        }
        // A coupling node ties the nodes it names together, and belongs with them.
        for &coupling in &self.couplings {
            let coupled = self.node_coupled_nodes(coupling);
            for &node in &coupled {
                adjacency.entry(coupling).or_default().push((Some(node), usize::MAX));
                adjacency.entry(node).or_default().push((Some(coupling), usize::MAX));
            }
        }
        let mut visited: BTreeSet<NodeId> = BTreeSet::new();
        let mut out = Vec::new();
        for &start in &self.order {
            if !visited.insert(start) {
                continue;
            }
            let mut nodes = BTreeSet::new();
            let mut wires = BTreeSet::new();
            let mut queue = VecDeque::new();
            queue.push_back(start);
            while let Some(node) = queue.pop_front() {
                nodes.insert(node);
                for (other, wire) in adjacency.get(&node).cloned().unwrap_or_default() {
                    if wire != usize::MAX {
                        wires.insert(wire);
                    }
                    if let Some(other) = other
                        && visited.insert(other)
                    {
                        queue.push_back(other);
                    }
                }
            }
            out.push((nodes, wires));
        }
        out
    }

    /// Moves the given nodes and wires into a fresh network, keeping their
    /// handles and their state. The caller joins device bookkeeping again.
    pub fn extract(
        &mut self,
        nodes: &std::collections::BTreeSet<NodeId>,
        wires: &std::collections::BTreeSet<WireId>,
    ) -> Network {
        let mut target = Network::new(self.add_g_min);
        target.current_multi_tick = self.current_multi_tick;
        // Values the source matrix holds, to prime the new one with.
        let values: Vec<(NodeId, f64)> = nodes
            .iter()
            .filter_map(|&node| self.try_get_value(node).map(|v| (node, v)))
            .collect();
        // Nodes, in matrix order.
        for node in self.order.clone() {
            if !nodes.contains(&node) {
                continue;
            }
            let Some(entry) = self.nodes.get(node).cloned() else {
                continue;
            };
            target.nodes.insert_with_id(node, entry);
            target.attach_node(node);
        }
        // A leaf in the moved set stays a leaf in the target, before its
        // wires are attached: it is not a matrix node, but its wires are its
        // own and must not be left pointing at a node of another network.
        for node in nodes {
            let Some(tracked) = self.leaf_nodes.get(node).copied() else {
                continue;
            };
            if let Some(entry) = self.nodes.get(*node).cloned() {
                target.nodes.insert_with_id(*node, entry);
            }
            target.leaf_nodes.insert(*node, tracked);
        }
        // Wires, in insertion order.
        for wire in self.wire_order.clone() {
            if !wires.contains(&wire) {
                continue;
            }
            let Some(entry) = self.wires.get(wire).cloned() else {
                continue;
            };
            target.wires.insert_with_id(wire, entry);
            target.attach_wire(wire);
        }
        // Remove them from the source.
        for wire in wires {
            self.remove_wire(*wire);
        }
        for node in nodes {
            self.internal_remove_node(*node);
        }
        // Prime the new matrix with the voltages the old one had.
        if !values.is_empty() {
            target.prepare(1);
            for (node, value) in values {
                target.set_value(node, value);
            }
        }
        target
    }

    /// Merges another network into this one, as `ElectricalNetwork.merge`:
    /// the other's nodes and wires keep their identity and join this network,
    /// which empties the other.
    pub fn merge(&mut self, other: &mut Network) {
        if std::ptr::eq(self, other) {
            return;
        }
        let leaves: Vec<(NodeId, Option<NodeId>)> = other.leaf_nodes.drain().collect();
        for (id, tracked) in leaves {
            if let Some(entry) = other.nodes.get(id).cloned() {
                self.nodes.insert_with_id(id, entry);
            }
            self.leaf_nodes.insert(id, tracked);
        }
        for id in other.order.clone() {
            if let Some(entry) = other.nodes.get(id).cloned() {
                self.nodes.insert_with_id(id, entry);
            }
            self.attach_node(id);
        }
        for id in other.wire_order.clone() {
            if let Some(entry) = other.wires.get(id).cloned() {
                self.wires.insert_with_id(id, entry);
                self.attach_wire(id);
            }
        }
        other.clear();
    }

    pub fn clear(&mut self) {
        self.order.clear();
        self.wires.clear();
        self.wire_order.clear();
        self.couplings.clear();
        self.outer_hooks.clear();
        self.multi_hooks.clear();
        self.inner_hooks.clear();
        self.leaf_inner_hooks.clear();
        self.residuals.clear();
        self.leaf_nodes.clear();
        self.nodes.clear();
        self.source_count = 0;
        self.ground_reference_count = 0;
        self.dirty = true;
    }

    pub fn get_nodes(&self) -> &[NodeId] {
        &self.order
    }

    pub fn leafs(&self) -> impl Iterator<Item = NodeId> + '_ {
        self.leaf_nodes.keys().copied()
    }

    fn prepare_matrices(&mut self, multi_ticks: u32) {
        if self.mna.is_none() {
            return;
        }
        let node_count = self.order.len();
        if self.dirty {
            let mut mna = self.mna.take().expect("checked above");
            mna.allocate(node_count);
            self.dirty = false;
            self.current_multi_tick = multi_ticks;
            self.mna = Some(mna);
            self.populate_conductance_matrix();
            return;
        }
        if self.conductance_updates as usize >= node_count * 40 || self.conductance_delta > 1000.0 {
            self.current_multi_tick = multi_ticks;
            self.populate_conductance_matrix();
            return;
        }
        if self.current_multi_tick != multi_ticks {
            let old = self.current_multi_tick;
            let ids: Vec<WireId> = self.wire_order.clone();
            for id in ids {
                if !self.wires.get(id).is_some_and(|e| e.kind.is_time_aware()) {
                    continue;
                }
                let g_old = self.wire_conductance(id);
                self.current_multi_tick = multi_ticks;
                let g_new = self.wire_conductance(id);
                self.current_multi_tick = old;
                if let Some(mut mna) = self.mna.take() {
                    self.update_conductance_with(&mut mna, id, g_new - g_old);
                    self.mna = Some(mna);
                }
            }
            self.current_multi_tick = multi_ticks;
        }
    }

    fn compute_rhs(&mut self) {
        let Some(mut mna) = self.mna.take() else {
            return;
        };
        mna.zero_rhs();
        for k in 0..self.residuals.len() {
            let element = self.residuals[k];
            let affected = self.element_affected_nodes(element);
            if affected.iter().any(|&n| self.is_leaf(n)) {
                continue;
            }
            match element {
                Element::Wire(id) => {
                    if let Some(mut entry) = self.wires.get(id).cloned() {
                        let dt = self.delta_time();
                        let voltage = self.wire_potential_difference_with(&mna, &entry);
                        let i1 = entry.node1.map(|n| self.index_of(n));
                        let i2 = entry.node2.map(|n| self.index_of(n));
                        wire::add_static_residual(
                            &mut entry,
                            dt,
                            voltage,
                            i1,
                            i2,
                            &mut |row, value| mna.rhs_add(row, value),
                        );
                        if let Some(stored) = self.wires.get_mut(id) {
                            *stored = entry;
                        }
                    }
                }
                Element::Node(id) => {
                    let Some(entry) = self.nodes.get(id) else {
                        continue;
                    };
                    let index = entry.index.max(0) as usize;
                    let (value, emf) = match &entry.kind {
                        NodeKind::CurrentSource { current } => (*current, None),
                        NodeKind::VoltageSource(source) => {
                            let mut value = source.voltage;
                            let mut emf = None;
                            if let Some(generator) = &source.generator {
                                // `GeneratorCoupling.addStaticResidual`: while
                                // converged the EMF state is the braking
                                // resistance times the current, and it joins
                                // the source voltage only when the two have
                                // the same sign.
                                let mut next = generator.emf_value;
                                if self.converged {
                                    next = -generator.back_emf * mna.state_value(index);
                                }
                                if java_signum(next) == java_signum(source.voltage) {
                                    value += next;
                                }
                                emf = Some(next);
                            }
                            (value, emf)
                        }
                        _ => continue,
                    };
                    mna.rhs_add(index, value);
                    if let Some(emf) = emf
                        && let Some(generator) = self.generator_mut(id)
                    {
                        generator.emf_value = emf;
                    }
                }
            }
        }
        self.mna = Some(mna);
    }

    pub(crate) fn element_affected_nodes(&self, element: Element) -> Vec<NodeId> {
        match element {
            Element::Wire(id) => self.wire_coupled_nodes(id),
            Element::Node(id) => match self.nodes.get(id).map(|e| &e.kind) {
                Some(NodeKind::CurrentSource { .. }) => vec![id],
                Some(NodeKind::VoltageSource(source)) => [Some(source.positive), source.negative]
                    .into_iter()
                    .flatten()
                    .collect(),
                _ => Vec::new(),
            },
        }
    }

    pub fn find_problematic_nodes(&self, residual: &[f64], threshold: f64) -> Vec<NodeId> {
        self.order
            .iter()
            .copied()
            .filter(|&node| residual[self.index_of(node)].abs() > threshold)
            .collect()
    }

    pub fn convergence_problems(&mut self, _residual: f64, _residual_vector: &[f64]) {}

    pub fn get_stamp(&self) -> u64 {
        self.stamp
    }

    pub fn prepare(&mut self, multi_ticks: u32) {
        if self.mna.is_none() {
            return;
        }
        if multi_ticks > 1 || self.current_multi_tick > 1 {
            let ids: Vec<WireId> = self.multi_hooks.clone();
            for id in ids {
                if let Some(entry) = self.wires.get_mut(id) {
                    entry.tick_count = multi_ticks;
                    entry.aggregate_power = 0.0;
                }
            }
        }
        if self.source_count == 0 {
            self.run_pre_solve();
            if let Some(mut mna) = self.mna.take() {
                self.run_start_iteration(&mut mna, 0);
                mna.zero_state();
                self.mna = Some(mna);
            }
            self.converged = true;
            self.run_post_upper_solve();
            return;
        }
        self.prepare_matrices(multi_ticks);
    }

    fn run_pre_solve(&mut self) {
        let mut mna = self.mna.take();
        let count = self.outer_hooks.len();
        for k in 0..count {
            let element = self.outer_hooks[k];
            match (element, mna.as_mut()) {
                (Element::Wire(id), Some(mna)) => wire::pre_solve(self, mna, id),
                (Element::Node(id), Some(mna)) => self.generator_pre_solve(mna, id),
                _ => {}
            }
        }
        self.mna = mna;
    }

    /// `GeneratorCoupling.preSolve`: recalculate the field, fold its braking term
    /// into the source resistance and set the generated voltage.
    fn generator_pre_solve(&mut self, mna: &mut Mna, node: NodeId) {
        let Some(entry) = self.nodes.get(node) else {
            return;
        };
        let index = entry.index;
        if index < 0 {
            return;
        }
        let NodeKind::VoltageSource(source) = &entry.kind else {
            return;
        };
        let Some(generator) = &source.generator else {
            return;
        };
        let field = generator.field_strength;
        let delta_time = self.delta_time();
        let inertia = generator.rotor.inertia;
        // Upstream computes field * field in float, then the rest in double.
        let back_emf = if inertia != 0.0 {
            f64::from(field * field) * delta_time / f64::from(inertia)
        } else {
            0.0
        };
        let old_resistance = source.resistance;
        let new_resistance =
            f64::from(((f64::from(generator.base_resistance) + back_emf) as f32) as f64);
        let voltage = f64::from(field * generator.rotor.angular_velocity_radians());
        let index = index as usize;
        if let Some(entry) = self.nodes.get_mut(node)
            && let NodeKind::VoltageSource(source) = &mut entry.kind
            && let Some(generator) = &mut source.generator
        {
            generator.back_emf = back_emf;
            generator.field = f64::from(field);
            source.resistance = new_resistance;
            source.voltage = voltage;
        }
        self.alter_conductance_matrix_with(
            mna,
            index,
            index,
            -f64::from(new_resistance as f32 - old_resistance as f32),
        );
    }

    pub(crate) fn run_start_iteration(&mut self, mna: &mut Mna, iteration: u32) {
        self.count_updates = false;
        let count = self.inner_hooks.len();
        for k in 0..count {
            let element = self.inner_hooks[k];
            if let Element::Wire(id) = element {
                wire::start_iteration(self, mna, id, iteration);
            }
        }
        self.count_updates = true;
    }

    fn run_post_upper_solve(&mut self) {
        let mut mna = self.mna.take();
        let count = self.outer_hooks.len();
        for k in 0..count {
            let element = self.outer_hooks[k];
            match (element, mna.as_mut()) {
                (Element::Wire(id), Some(mna)) => wire::post_upper_solve(self, mna, id),
                (Element::Node(id), Some(mna)) => self.generator_post_upper_solve(mna, id),
                _ => {}
            }
        }
        self.mna = mna;
    }

    /// `GeneratorCoupling.postUpperSolve`: push the electromagnetic force on the
    /// rotor once the solution has converged.
    fn generator_post_upper_solve(&mut self, mna: &Mna, node: NodeId) {
        if !self.is_converged() {
            return;
        }
        let Some(entry) = self.nodes.get(node) else {
            return;
        };
        if entry.index < 0 {
            return;
        }
        let NodeKind::VoltageSource(source) = &entry.kind else {
            return;
        };
        let Some(generator) = &source.generator else {
            return;
        };
        let field = generator.field;
        let multi_tick = f64::from(self.current_multi_tick);
        let current = mna.state_value(entry.index as usize);
        let force = (field * current / multi_tick) as f32;
        if let Some(generator) = self.generator_mut(node) {
            generator.rotor.apply_tick_force(force);
        }
    }

    fn run_post_micro_tick(&mut self) {
        let ids: Vec<WireId> = self.multi_hooks.clone();
        for id in ids {
            let power = self.wire_internal_power(id);
            if let Some(entry) = self.wires.get_mut(id) {
                let ticks = entry.tick_count.max(1) as f64;
                entry.aggregate_power += power / ticks;
            }
        }
    }

    pub fn single_tick(&mut self) {
        if self.mna.is_none() {
            return;
        }
        self.stamp += 1;
        if self.source_count == 0 {
            return;
        }
        self.run_pre_solve();
        self.compute_rhs();
        if let Some(mut mna) = self.mna.take() {
            mna.single_tick(self);
            self.mna = Some(mna);
        }
        self.run_post_upper_solve();
        if self.current_multi_tick > 1 {
            self.run_post_micro_tick();
        }
    }

    pub fn calculate(&mut self, multi_ticks: u32) {
        self.prepare(multi_ticks);
        for _ in 0..multi_ticks {
            self.single_tick();
        }
    }
}

impl Default for Network {
    fn default() -> Self {
        Self::new(true)
    }
}
