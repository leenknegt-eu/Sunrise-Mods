//! The electric simulation engine, ported from upstream's
//! `org.patryk3211.powergrid.electricity.sim` package.
//!
//! The network holds nodes (terminals) and wires (components) and solves them
//! with modified nodal analysis plus a Newton loop, as upstream's `JavaMNA`
//! does. Wires that model time behaviour (capacitors, inductors) use the same
//! backward-Euler discretisation as upstream.

pub mod arena;
pub mod graph;
pub mod matrix;
pub mod mna;
pub mod network;
pub mod wire;

#[cfg(test)]
mod tests;

pub use matrix::DenseMatrix;
pub use mna::{Mna, Precision};
pub use network::{
    Element, G_MIN, GeneratorState, MAX_ITERATIONS, Network, NodeId, NodeKind, RotorState,
    Transformer, TransformerKind, VoltageSource, WireEntry, WireId,
};
pub use wire::{WireKind, SwitchedState};
