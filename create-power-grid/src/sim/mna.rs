//! The Newton MNA solver, a port of upstream `JavaMNA`.
//!
//! Upstream's row-exchange optimization is off (`ROW_EXCHANGE = false`) and the
//! matrix stays dense here, so `ExchangeRow` and the sparse backend have no
//! counterpart. Everything else follows `JavaMNA.singleTick`: column/row
//! scaling, the solution-fitting line search, and the stopping criteria.

use super::matrix::{DenseMatrix, Lu, has_uncountable, max_abs};
use super::network::{Network, NodeKind};

/// The solver's stopping criteria, upstream `JavaMNA`'s fields and
/// `setPrecision`.
#[derive(Clone, Copy, Debug)]
pub struct Precision {
    pub absolute: f64,
    pub relative: f64,
    pub minimum: f64,
    pub search_alpha: f64,
}

impl Default for Precision {
    fn default() -> Self {
        Self {
            absolute: 1e-7,
            relative: 1e-14,
            minimum: 1e-6,
            search_alpha: 0.99,
        }
    }
}

/// After how many scale computations the scaling is recomputed.
const MAX_SCALE_REUSE_COUNT: usize = 50;

/// The Newton solver state, upstream `JavaMNA`.
pub struct Mna {
    size: usize,
    jacobian: DenseMatrix,
    scaled: DenseMatrix,
    rhs: Vec<f64>,
    state: Vec<f64>,
    residual: Vec<f64>,
    error: Vec<f64>,
    delta: Vec<f64>,
    column_scales: Vec<f64>,
    row_scales: Vec<f64>,
    scaled_lu: Option<Lu>,
    scales_age: usize,
    recalculate_scales: bool,
    converged: bool,
    warm_up_ticks: i32,
    precision: Precision,
}

impl Default for Mna {
    fn default() -> Self {
        Self::new()
    }
}

impl Mna {
    pub fn new() -> Self {
        Self {
            size: 0,
            jacobian: DenseMatrix::new(0, 0),
            scaled: DenseMatrix::new(0, 0),
            rhs: Vec::new(),
            state: Vec::new(),
            residual: Vec::new(),
            error: Vec::new(),
            delta: Vec::new(),
            column_scales: Vec::new(),
            row_scales: Vec::new(),
            scaled_lu: None,
            scales_age: 0,
            recalculate_scales: true,
            converged: false,
            warm_up_ticks: 0,
            precision: Precision::default(),
        }
    }

    pub fn set_precision(&mut self, precision: Precision) {
        self.precision = precision;
    }

    pub fn warm_up(&mut self, ticks: i32) {
        if ticks == -1 || self.warm_up_ticks == -1 {
            self.warm_up_ticks = -1;
            return;
        }
        self.converged = false;
        if self.warm_up_ticks < ticks {
            self.warm_up_ticks = ticks;
        }
    }

    /// `IMNA.allocate`: rebuild every matrix for `size` nodes, keeping the state
    /// values the nodes already read.
    pub fn allocate(&mut self, size: usize) {
        // Upstream copies `network.getValue(nodes.get(i))` into the new state
        // vector: since a node's matrix index is its position, that is this
        // solver's old state at the same index.
        let mut new_state = vec![0.0; size];
        for i in 0..size.min(self.state.len()) {
            new_state[i] = self.state[i];
        }
        self.size = size;
        self.jacobian = DenseMatrix::new(size, size);
        self.scaled = DenseMatrix::new(size, size);
        self.rhs = vec![0.0; size];
        self.state = new_state;
        self.residual = vec![0.0; size];
        self.error = vec![0.0; size];
        self.delta = vec![0.0; size];
        self.column_scales = vec![0.0; size];
        self.row_scales = vec![0.0; size];
        self.scaled_lu = None;
        self.scales_age = MAX_SCALE_REUSE_COUNT + 1;
    }

    pub fn size(&self) -> usize {
        self.size
    }

    pub fn is_converged(&self) -> bool {
        self.converged
    }

    /// `IMNA.jacobianAdd`.
    pub fn jacobian_add(&mut self, row: usize, column: usize, value: f64) {
        if value == 0.0 {
            return;
        }
        debug_assert!(
            row < self.size && column < self.size,
            "a Jacobian entry ({row}, {column}) outside the {0}x{0} matrix",
            self.size
        );
        if row >= self.size || column >= self.size {
            return;
        }
        let scaled_value = value * self.column_scales[column] * self.row_scales[row];
        self.scaled.add(row, column, scaled_value);
        self.scaled_lu = None;
        self.jacobian.add(row, column, value);
    }

    /// `IMNA.rhsAdd`.
    pub fn rhs_add(&mut self, row: usize, value: f64) {
        debug_assert!(row < self.size, "an RHS row {row} outside the matrix");
        if value == 0.0 || row >= self.size {
            return;
        }
        self.rhs[row] += value;
    }

    pub fn zero_rhs(&mut self) {
        self.rhs.fill(0.0);
    }

    pub fn zero_state(&mut self) {
        self.converged = true;
        self.state.fill(0.0);
    }

    pub fn jacobian_prepare_for_write(&mut self) {
        self.jacobian.zero();
    }

    pub fn finish_jacobian_write(&mut self) {
        self.recalculate_scales = true;
        self.scaled_lu = None;
    }

    /// The value the solver holds for the node at matrix index `index`.
    pub fn state_value(&self, index: usize) -> f64 {
        self.state.get(index).copied().unwrap_or(0.0)
    }

    pub fn set_state_value(&mut self, index: usize, value: f64) {
        if let Some(slot) = self.state.get_mut(index) {
            *slot = value;
        }
    }

    /// Moves the state value at `from` into `to`, as
    /// `StateVector.safe_set(i - 1, StateVector.safe_get(i))` does when a node
    /// is removed.
    pub fn shift_state(&mut self, from: usize, to: usize) {
        if from < self.state.len() && to < self.state.len() {
            self.state[to] = self.state[from];
        }
    }

    pub fn swap_state(&mut self, a: usize, b: usize) {
        if a < self.state.len() && b < self.state.len() {
            self.state.swap(a, b);
        }
    }

    fn compute_scales(&mut self, network: &Network) {
        for i in 0..self.size {
            if matches!(
                network.nodes.get(network.order[i]).map(|e| &e.kind),
                Some(NodeKind::VoltageSource(_)) | Some(NodeKind::Transformer(_))
            ) {
                self.column_scales[i] = 1.0;
                self.row_scales[i] = 1.0;
                continue;
            }
            let mut max = 0.0;
            for j in 0..self.size {
                let v = self.jacobian.get(i, j).abs();
                max += v * v;
            }
            if max == 0.0 {
                self.column_scales[i] = 1.0;
                self.row_scales[i] = 1.0;
                continue;
            }
            let scale = (1.0 / max.sqrt()).min(2000.0).sqrt();
            self.column_scales[i] = scale;
            self.row_scales[i] = scale;
        }
        self.scales_age = 0;
    }

    fn prepare_scaled(&mut self, network: &Network) {
        if self.scales_age >= MAX_SCALE_REUSE_COUNT {
            self.compute_scales(network);
            self.recalculate_scales = true;
        }
        if self.recalculate_scales {
            self.scaled.set_to(&self.jacobian);
            self.scaled.mult_columns(&self.column_scales);
            self.scaled.mult_rows(&self.row_scales);
            self.scaled_lu = None;
            self.recalculate_scales = false;
        }
    }

    fn compute_residual(&mut self, network: &mut Network) {
        for row in 0..self.size {
            self.residual[row] = -self.rhs[row];
        }
        for k in 0..network.inner_hooks.len() {
            let element = network.inner_hooks[k];
            match element {
                super::network::Element::Wire(id) => {
                    if let Some(entry) = network.wires.get(id) {
                        let i1 = entry.node1.map(|n| network.index_of(n));
                        let i2 = entry.node2.map(|n| network.index_of(n));
                        super::wire::add_residual(&*network, entry, i1, i2, &mut |row, value| {
                            if row < self.size {
                                self.residual[row] += value;
                            }
                        });
                    }
                }
                super::network::Element::Node(_) => {}
            }
        }
        for value in &mut self.residual {
            *value = -*value;
        }
    }

    fn verify_convergence(&mut self, norm: f64, iterations: u32, _max_iterations: u32) {
        if norm > self.precision.minimum {
            self.converged = false;
        } else {
            self.converged = true;
            if self.warm_up_ticks > 0 {
                self.warm_up_ticks -= 1;
                self.converged = false;
            }
        }
        let _ = iterations;
    }

    /// `IMNA.singleTick`: one Newton solve of the network.
    pub fn single_tick(&mut self, network: &mut Network) {
        let max_iterations = network.max_iterations;
        let mut norm = 0.0;
        let mut iteration = 0;
        while iteration < max_iterations {
            if iteration == 0 {
                network.run_start_iteration(self, iteration);
            }
            self.compute_residual(network);
            let product = self.jacobian.mult_vec(&self.state);
            for row in 0..self.size {
                self.error[row] = product[row] - self.residual[row];
            }
            let next_norm = max_abs(&self.error);
            let d_norm = (next_norm - norm).abs();
            norm = next_norm;
            if norm < self.precision.absolute || d_norm < self.precision.relative {
                break;
            }

            self.prepare_scaled(network);
            for row in 0..self.size {
                self.residual[row] *= self.row_scales[row];
            }
            if self.scaled_lu.is_none() {
                self.scaled_lu = Lu::factor(&self.scaled);
            }
            let solution = match &self.scaled_lu {
                Some(lu) => lu.solve(&self.residual),
                None => vec![0.0; self.size],
            };
            self.delta.copy_from_slice(&self.state);
            self.state.copy_from_slice(&solution);

            if !has_uncountable(&self.state) {
                for row in 0..self.size {
                    self.state[row] *= self.column_scales[row];
                }
                for row in 0..self.size {
                    self.delta[row] = self.state[row] - self.delta[row];
                }
                let mut alpha = 0.0;
                while alpha < self.precision.search_alpha {
                    network.run_start_iteration(self, iteration);
                    self.compute_residual(network);
                    let product = self.jacobian.mult_vec(&self.state);
                    for row in 0..self.size {
                        self.error[row] = product[row] - self.residual[row];
                    }
                    let test_norm = max_abs(&self.error);
                    if test_norm < norm {
                        break;
                    }
                    let delta_alpha = (1.0 - alpha) * 0.5;
                    alpha += delta_alpha;
                    for row in 0..self.size {
                        self.state[row] -= delta_alpha * self.delta[row];
                    }
                }
            } else {
                self.state.fill(0.0);
                self.delta.fill(0.0);
            }
            iteration += 1;
        }
        self.verify_convergence(norm, iteration, max_iterations);
        network.converged = self.converged;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_state_moves_each_value_down_one_slot() {
        let mut mna = Mna::new();
        mna.allocate(4);
        for (i, value) in [10.0, 20.0, 30.0, 40.0].into_iter().enumerate() {
            mna.set_state_value(i, value);
        }
        // Node 1 was removed: nodes 2 and 3 move down to 1 and 2.
        mna.shift_state(2, 1);
        mna.shift_state(3, 2);
        assert_eq!(mna.state_value(0), 10.0);
        assert_eq!(mna.state_value(1), 30.0);
        assert_eq!(mna.state_value(2), 40.0);
        // Out-of-range indices are ignored.
        mna.shift_state(9, 0);
        assert_eq!(mna.state_value(0), 10.0);
    }
}
