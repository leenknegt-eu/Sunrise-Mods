//! The connectivity graph of an electrical network, a port of upstream
//! `NetworkGraph`.
//!
//! The graph maps each node (ground is `None`) to the wires joining it to its
//! neighbours. Upstream keys its map by Java objects, `null` included; the port
//! keys by `Option<NodeId>` and wire handles.

use std::collections::{HashMap, HashSet};

use super::network::{NodeId, WireId};

/// One node in the graph.
#[derive(Clone, Debug, Default)]
struct GraphNode {
    connections: HashMap<Option<NodeId>, Vec<WireId>>,
    couplings: HashSet<NodeId>,
    is_kept: bool,
}

/// What the graph tells its owner as it changes, upstream `IGraphModifyHooks`.
pub trait GraphModifyHooks {
    fn add_node(&mut self, _node: Option<NodeId>) {}
    fn remove_node(&mut self, _node: Option<NodeId>) {}
    fn add_wire(&mut self, _wire: WireId) {}
    fn remove_wire(&mut self, _wire: WireId) {}
}

/// A connection graph, upstream `NetworkGraph`.
#[derive(Default)]
pub struct NetworkGraph {
    nodes: HashMap<Option<NodeId>, GraphNode>,
}

impl NetworkGraph {
    pub fn new() -> Self {
        let mut graph = Self::default();
        // Ground.
        graph.add_node(None);
        graph
    }

    pub fn add_node(&mut self, node: Option<NodeId>) {
        if self.nodes.contains_key(&node) {
            return;
        }
        self.nodes.insert(node, GraphNode::default());
    }

    pub fn remove_node(&mut self, node: Option<NodeId>) {
        let Some(object) = self.nodes.get_mut(&node) else {
            return;
        };
        if object.is_kept {
            object.is_kept = false;
            return;
        }
        self.nodes.remove(&node);
        for other in self.nodes.values_mut() {
            other.connections.remove(&node);
        }
    }

    /// Keeps the node in the graph once, upstream's `isKept` flag: a split
    /// removes it from one network but keeps the shared graph entry.
    pub fn mark_kept(&mut self, node: Option<NodeId>) {
        if let Some(object) = self.nodes.get_mut(&node) {
            object.is_kept = true;
        }
    }

    pub fn connect(&mut self, node1: Option<NodeId>, node2: Option<NodeId>, wire: WireId) {
        if !self.nodes.contains_key(&node1) || !self.nodes.contains_key(&node2) {
            return;
        }
        if let Some(object1) = self.nodes.get_mut(&node1) {
            let conns = object1.connections.entry(node2).or_default();
            if !conns.contains(&wire) {
                conns.push(wire);
            }
        }
        if let Some(object2) = self.nodes.get_mut(&node2) {
            let conns = object2.connections.entry(node1).or_default();
            if !conns.contains(&wire) {
                conns.push(wire);
            }
        }
    }

    pub fn disconnect(&mut self, node1: Option<NodeId>, node2: Option<NodeId>, wire: WireId) -> bool {
        if !self.nodes.contains_key(&node1) || !self.nodes.contains_key(&node2) {
            return false;
        }
        let mut removed = false;
        if let Some(object1) = self.nodes.get_mut(&node1)
            && let Some(conns) = object1.connections.get_mut(&node2)
        {
            removed |= remove_first(conns, wire);
            if conns.is_empty() {
                object1.connections.remove(&node2);
            }
        }
        if let Some(object2) = self.nodes.get_mut(&node2)
            && let Some(conns) = object2.connections.get_mut(&node1)
        {
            removed |= remove_first(conns, wire);
            if conns.is_empty() {
                object2.connections.remove(&node1);
            }
        }
        removed
    }

    pub fn couple(&mut self, coupling: NodeId, coupled: &[NodeId]) {
        for node in coupled {
            if let Some(object) = self.nodes.get_mut(&Some(*node)) {
                object.couplings.insert(coupling);
            }
        }
    }

    pub fn decouple(&mut self, coupling: NodeId, coupled: &[NodeId]) {
        for node in coupled {
            if let Some(object) = self.nodes.get_mut(&Some(*node)) {
                object.couplings.remove(&coupling);
            }
        }
    }

    pub fn couplings(&self, node: Option<NodeId>) -> Vec<NodeId> {
        self.nodes
            .get(&node)
            .map(|object| object.couplings.iter().copied().collect())
            .unwrap_or_default()
    }

    pub fn first_wire(&self, node1: Option<NodeId>, node2: Option<NodeId>) -> Option<WireId> {
        let object1 = self.nodes.get(&node1)?;
        object1.connections.get(&node2).and_then(|wires| wires.first().copied())
    }

    pub fn wires(&self, node: Option<NodeId>) -> Vec<WireId> {
        let Some(object) = self.nodes.get(&node) else {
            return Vec::new();
        };
        object.connections.values().flatten().copied().collect()
    }

    pub fn wires_between(&self, node1: Option<NodeId>, node2: Option<NodeId>) -> Vec<WireId> {
        self.nodes
            .get(&node1)
            .and_then(|object| object.connections.get(&node2))
            .cloned()
            .unwrap_or_default()
    }

    /// `getConnectedNodes`, with each coupling's own nodes supplied (they
    /// live in the network's node entries, not in the graph).
    pub fn connected_nodes_with(
        &self,
        node: Option<NodeId>,
        coupling_nodes: &dyn Fn(NodeId) -> Vec<NodeId>,
    ) -> Vec<Option<NodeId>> {
        let Some(object) = self.nodes.get(&node) else {
            return Vec::new();
        };
        let mut nodes: Vec<Option<NodeId>> = Vec::new();
        for other in object.connections.keys() {
            if !nodes.contains(other) {
                nodes.push(*other);
            }
        }
        for coupling in &object.couplings {
            for other in coupling_nodes(*coupling) {
                if Some(other) == node || nodes.contains(&Some(other)) {
                    continue;
                }
                nodes.push(Some(other));
            }
        }
        nodes
    }

    /// `matrixConnectedNodes`: the nodes in the same matrix, couplings included.
    pub fn matrix_connected_nodes(&self, node: Option<NodeId>) -> Vec<NodeId> {
        let Some(object) = self.nodes.get(&node) else {
            return Vec::new();
        };
        let mut nodes: Vec<NodeId> = Vec::new();
        for other in object.connections.keys() {
            if let Some(other) = other
                && !nodes.contains(other)
            {
                nodes.push(*other);
            }
        }
        for coupling in &object.couplings {
            if !nodes.contains(coupling) {
                nodes.push(*coupling);
            }
        }
        nodes
    }

    pub fn connection_count(&self, node: Option<NodeId>) -> usize {
        let Some(object) = self.nodes.get(&node) else {
            return 0;
        };
        let mut size = object.couplings.len();
        for wires in object.connections.values() {
            size += wires.len();
        }
        size
    }

    /// `hasComplexConnections`: whether any wire here is not a plain resistor.
    pub fn has_complex_connections(&self, node: Option<NodeId>, simple: &dyn Fn(WireId) -> bool) -> bool {
        let Some(object) = self.nodes.get(&node) else {
            return false;
        };
        if !object.couplings.is_empty() {
            return true;
        }
        for wires in object.connections.values() {
            for wire in wires {
                if !simple(*wire) {
                    return true;
                }
            }
        }
        false
    }

    pub fn has_couplings(&self, node: Option<NodeId>) -> bool {
        self.nodes
            .get(&node)
            .is_some_and(|object| !object.couplings.is_empty())
    }

    /// `isLeafEliminating`: whether a leaf may be eliminated beyond this node.
    pub fn is_leaf_eliminating(
        &self,
        node: Option<NodeId>,
        ends: &dyn Fn(WireId) -> (bool, bool),
        source: &dyn Fn(WireId) -> bool,
    ) -> bool {
        let Some(object) = self.nodes.get(&node) else {
            return false;
        };
        if !object.couplings.is_empty() {
            return true;
        }
        for wires in object.connections.values() {
            for wire in wires {
                let (n1, n2) = ends(*wire);
                if n1 || n2 || source(*wire) {
                    return true;
                }
            }
        }
        false
    }

    pub fn contains(&self, node: Option<NodeId>) -> bool {
        self.nodes.contains_key(&node)
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
}

fn remove_first(wires: &mut Vec<WireId>, wire: WireId) -> bool {
    if let Some(index) = wires.iter().position(|&w| w == wire) {
        wires.remove(index);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ground_is_a_node() {
        let graph = NetworkGraph::new();
        assert!(graph.contains(None));
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn a_wire_connects_both_ways() {
        let mut graph = NetworkGraph::new();
        graph.add_node(Some(1));
        graph.add_node(Some(2));
        graph.connect(Some(1), Some(2), 7);
        assert_eq!(graph.wires_between(Some(1), Some(2)), vec![7]);
        assert_eq!(graph.wires_between(Some(2), Some(1)), vec![7]);
        assert_eq!(graph.first_wire(Some(1), Some(2)), Some(7));
        assert_eq!(graph.connection_count(Some(1)), 1);
        assert_eq!(graph.connected_nodes_with(Some(1), &|_| Vec::new()), vec![Some(2)]);
    }

    #[test]
    fn disconnecting_removes_both_sides() {
        let mut graph = NetworkGraph::new();
        graph.add_node(Some(1));
        graph.add_node(Some(2));
        graph.connect(Some(1), Some(2), 7);
        assert!(graph.disconnect(Some(1), Some(2), 7));
        assert!(graph.wires_between(Some(1), Some(2)).is_empty());
        assert!(!graph.disconnect(Some(1), Some(2), 7));
    }

    #[test]
    fn a_kept_node_survives_one_removal() {
        let mut graph = NetworkGraph::new();
        graph.add_node(Some(1));
        graph.mark_kept(Some(1));
        graph.remove_node(Some(1));
        assert!(graph.contains(Some(1)));
        graph.remove_node(Some(1));
        assert!(!graph.contains(Some(1)));
    }

    #[test]
    fn connect_ignores_unknown_nodes() {
        let mut graph = NetworkGraph::new();
        graph.add_node(Some(1));
        graph.connect(Some(1), Some(2), 7);
        assert_eq!(graph.connection_count(Some(1)), 0);
    }

    #[test]
    fn couplings_join_connected_nodes() {
        let mut graph = NetworkGraph::new();
        graph.add_node(Some(1));
        graph.add_node(Some(2));
        graph.couple(9, &[1, 2]);
        assert_eq!(graph.couplings(Some(1)), vec![9]);
        let nodes = graph.connected_nodes_with(Some(1), &|_| vec![1, 2]);
        assert_eq!(nodes, vec![Some(2)]);
        assert!(graph.has_couplings(Some(2)));
        graph.decouple(9, &[1, 2]);
        assert!(!graph.has_couplings(Some(2)));
    }
}
