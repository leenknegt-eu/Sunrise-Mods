//! Dense linear algebra for the electric solver.
//!
//! Upstream's `DynamicallyTypedMatrix` switches between EJML's dense and sparse
//! backends; this port keeps the dense row-major matrix of small networks (the
//! sparse backend is a performance choice with the same solution) and solves it
//! with an LU decomposition with partial pivoting, as EJML's
//! `LUDecompositionAlt_DDRM` does.

/// A dense row-major matrix.
#[derive(Clone, Debug, PartialEq)]
pub struct DenseMatrix {
    rows: usize,
    cols: usize,
    data: Vec<f64>,
}

impl DenseMatrix {
    pub fn new(rows: usize, cols: usize) -> Self {
        Self {
            rows,
            cols,
            data: vec![0.0; rows * cols],
        }
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn get(&self, row: usize, col: usize) -> f64 {
        self.data[row * self.cols + col]
    }

    pub fn set(&mut self, row: usize, col: usize, value: f64) {
        self.data[row * self.cols + col] = value;
    }

    pub fn add(&mut self, row: usize, col: usize, value: f64) {
        self.data[row * self.cols + col] += value;
    }

    pub fn zero(&mut self) {
        self.data.fill(0.0);
    }

    pub fn set_to(&mut self, other: &DenseMatrix) {
        assert_eq!((self.rows, self.cols), (other.rows, other.cols));
        self.data.copy_from_slice(&other.data);
    }

    pub fn data(&self) -> &[f64] {
        &self.data
    }

    /// `A * x`, into a vector of the matrix's row count.
    pub fn mult_vec(&self, x: &[f64]) -> Vec<f64> {
        assert_eq!(x.len(), self.cols);
        let mut out = vec![0.0; self.rows];
        for row in 0..self.rows {
            let mut sum = 0.0;
            for col in 0..self.cols {
                sum += self.get(row, col) * x[col];
            }
            out[row] = sum;
        }
        out
    }

    /// Scales every column by `values[col]`, as EJML's `multCols`.
    pub fn mult_columns(&mut self, values: &[f64]) {
        assert_eq!(values.len(), self.cols);
        for row in 0..self.rows {
            for col in 0..self.cols {
                let v = self.get(row, col) * values[col];
                self.set(row, col, v);
            }
        }
    }

    /// Scales every row by `values[row]`, as EJML's `multRows`.
    pub fn mult_rows(&mut self, values: &[f64]) {
        assert_eq!(values.len(), self.rows);
        for row in 0..self.rows {
            let scale = values[row];
            for col in 0..self.cols {
                let v = self.get(row, col) * scale;
                self.set(row, col, v);
            }
        }
    }
}

/// The largest absolute component of a slice, as `CommonOps_DDRM.elementMaxAbs`.
pub fn max_abs(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |max, v| max.max(v.abs()))
}

/// Whether any component is NaN or infinite, as `MatrixFeatures_DDRM.hasUncountable`.
pub fn has_uncountable(values: &[f64]) -> bool {
    values.iter().any(|v| !v.is_finite())
}

/// An LU decomposition with partial pivoting, `P * A = L * U`.
#[derive(Clone, Debug)]
pub struct Lu {
    n: usize,
    lu: Vec<f64>,
    pivot: Vec<usize>,
}

impl Lu {
    /// Factors `a`, or `None` when it is singular.
    pub fn factor(a: &DenseMatrix) -> Option<Lu> {
        assert_eq!(a.rows, a.cols, "an LU decomposition needs a square matrix");
        let n = a.rows;
        let mut lu = a.data.clone();
        let mut pivot: Vec<usize> = (0..n).collect();
        for col in 0..n {
            // Choose the row with the largest pivot in this column.
            let mut best = col;
            let mut best_value = lu[col * n + col].abs();
            for row in col + 1..n {
                let value = lu[row * n + col].abs();
                if value > best_value {
                    best = row;
                    best_value = value;
                }
            }
            if best_value == 0.0 || !best_value.is_finite() {
                return None;
            }
            if best != col {
                for k in 0..n {
                    lu.swap(col * n + k, best * n + k);
                }
                pivot.swap(col, best);
            }
            let diagonal = lu[col * n + col];
            for row in col + 1..n {
                let factor = lu[row * n + col] / diagonal;
                lu[row * n + col] = factor;
                if factor == 0.0 {
                    continue;
                }
                for k in col + 1..n {
                    lu[row * n + k] -= factor * lu[col * n + k];
                }
            }
        }
        Some(Lu { n, lu, pivot })
    }

    pub fn n(&self) -> usize {
        self.n
    }

    /// Solves `A * x = b`.
    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        assert_eq!(b.len(), self.n);
        let n = self.n;
        let mut x = vec![0.0; n];
        // P * b
        for row in 0..n {
            x[row] = b[self.pivot[row]];
        }
        // L * y = P * b, with a unit diagonal.
        for row in 0..n {
            let mut sum = x[row];
            for col in 0..row {
                sum -= self.lu[row * n + col] * x[col];
            }
            x[row] = sum;
        }
        // U * x = y
        for row in (0..n).rev() {
            let mut sum = x[row];
            for col in row + 1..n {
                sum -= self.lu[row * n + col] * x[col];
            }
            x[row] = sum / self.lu[row * n + row];
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_a_two_by_two_system() {
        // 2x + y = 5, x + 3y = 10 -> x = 1, y = 3
        let mut a = DenseMatrix::new(2, 2);
        a.set(0, 0, 2.0);
        a.set(0, 1, 1.0);
        a.set(1, 0, 1.0);
        a.set(1, 1, 3.0);
        let lu = Lu::factor(&a).unwrap();
        let x = lu.solve(&[5.0, 10.0]);
        assert!((x[0] - 1.0).abs() < 1e-12);
        assert!((x[1] - 3.0).abs() < 1e-12);
    }

    #[test]
    fn solves_with_a_row_swap() {
        // [[0, 1], [1, 0]] * x = [2, 3] -> x = [3, 2]
        let mut a = DenseMatrix::new(2, 2);
        a.set(0, 1, 1.0);
        a.set(1, 0, 1.0);
        let lu = Lu::factor(&a).unwrap();
        let x = lu.solve(&[2.0, 3.0]);
        assert_eq!(x, vec![3.0, 2.0]);
    }

    #[test]
    fn a_singular_matrix_has_no_decomposition() {
        let mut a = DenseMatrix::new(2, 2);
        a.set(0, 0, 1.0);
        a.set(0, 1, 2.0);
        a.set(1, 0, 2.0);
        a.set(1, 1, 4.0);
        assert!(Lu::factor(&a).is_none());
    }

    #[test]
    fn scales_rows_and_columns() {
        let mut a = DenseMatrix::new(2, 2);
        a.set(0, 0, 1.0);
        a.set(0, 1, 2.0);
        a.set(1, 0, 3.0);
        a.set(1, 1, 4.0);
        a.mult_columns(&[10.0, 100.0]);
        assert_eq!(a.data(), &[10.0, 200.0, 30.0, 400.0]);
        a.mult_rows(&[2.0, 0.5]);
        assert_eq!(a.data(), &[20.0, 400.0, 15.0, 200.0]);
    }
}
