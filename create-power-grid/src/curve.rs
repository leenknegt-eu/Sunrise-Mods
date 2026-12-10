//! The catenary of a hanging wire, a port of upstream
//! `org.patryk3211.powergrid.electricity.wire.CurveParameters`.
//!
//! The curve is parameterised by its horizontal span: for a wire of length
//! `L` between two points, `y(x) = a * cosh((x - b) / a) + c` over
//! `x` in `[-dx/2, dx/2]`, solved from the span, the height difference and the
//! length with a Newton iteration, after
//! <https://math.stackexchange.com/questions/3557767>.

/// A minimal 3D vector, matching the operations upstream uses from `Point3`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Point3 {
    pub fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn zero() -> Self {
        Self::new(0.0, 0.0, 0.0)
    }

    pub fn length(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn cross(self, other: Self) -> Self {
        Self::new(
            self.y * other.z - self.z * other.y,
            self.z * other.x - self.x * other.z,
            self.x * other.y - self.y * other.x,
        )
    }

    pub fn normalize(self) -> Self {
        let length = self.length();
        if length == 0.0 {
            return Self::zero();
        }
        self.scale(1.0 / length)
    }

    pub fn scale(self, factor: f64) -> Self {
        Self::new(self.x * factor, self.y * factor, self.z * factor)
    }

    pub fn subtract(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y, self.z - other.z)
    }
}

/// What `runForSegments` gives each segment.
pub trait MarkedSegmentConsumer {
    fn apply(
        &mut self,
        x1: f64,
        y1: f64,
        z1: f64,
        x2: f64,
        y2: f64,
        z2: f64,
        offset: f64,
        length: f64,
        first: bool,
        last: bool,
    );
}

/// What `runForPoints` gives each point.
pub trait PointConsumer {
    fn apply(&mut self, x: f64, y: f64, z: f64);
}

/// A wire's catenary curve.
#[derive(Clone, Debug)]
pub struct CurveParameters {
    a: f64,
    b: f64,
    c: f64,
    normal: Point3,
    dx: f64,
    dy: f64,
    /// The wire's length.
    pub l: f64,
    pub cross1: Point3,
    pub cross2: Point3,
    pub thickness: f32,
    pub valid: bool,
}

impl CurveParameters {
    pub fn new(t1: Point3, t2: Point3, length: f64, thickness: f64) -> Self {
        let direction = Point3::new(t2.x - t1.x, 0.0, t2.z - t1.z);
        let dy = t2.y - t1.y;
        let dx = direction.length();
        let normal = direction.normalize();
        let mut curve = Self {
            a: 0.0,
            b: 0.0,
            c: 0.0,
            normal,
            dx,
            dy,
            l: length,
            cross1: Point3::zero(),
            cross2: Point3::zero(),
            thickness: thickness as f32,
            valid: true,
        };
        curve.calculate_curve();
        let direction = t2.subtract(t1);
        let v1 = Point3::new(1.0 - direction.x, 1.0 - direction.y, 1.0 - direction.z);
        let scale = thickness * 0.5 * 2.0_f64.sqrt();
        curve.cross1 = v1.cross(direction).normalize().scale(scale);
        curve.cross2 = curve.cross1.cross(direction).normalize().scale(scale);
        curve
    }

    fn calculate_curve(&mut self) {
        self.valid = true;
        if self.dx > 0.0 {
            let r = (self.l * self.l - self.dy * self.dy).sqrt() / self.dx;
            let mut a = if r < 3.0 {
                (6.0 * (r - 1.0)).sqrt()
            } else {
                (2.0 * r).ln() + (2.0 * r).ln().ln()
            };
            if a.is_nan() {
                self.valid = false;
            }
            // Newton's iteration.
            for _ in 0..5 {
                let top = a.sinh() - r * a;
                let bot = a.cosh() - r;
                a -= top / bot;
            }
            self.a = self.dx / (2.0 * a);
            let z = self.dy / self.l;
            self.b = -self.a * 0.5 * ((1.0 + z) / (1.0 - z)).ln();
            self.c = 0.5 * (self.dy - self.l / a.tanh());
        } else {
            self.a = 0.0;
            self.b = 0.0;
            self.c = 0.0;
        }
    }

    /// Recomputes the curve after an endpoint moved.
    pub fn nudge(&mut self, x1: f64, y1: f64, z1: f64, x2: f64, y2: f64, z2: f64, length: f64) {
        let dx = x2 - x1;
        let dz = z2 - z1;
        self.l = length;
        self.dx = (dx * dx + dz * dz).sqrt();
        self.dy = y2 - y1;
        self.normal = Point3::new(dx / self.dx, 0.0, dz / self.dx);
        self.calculate_curve();
    }

    /// The curve's height at local `x`.
    pub fn apply(&self, x: f64) -> f64 {
        self.a * ((x - self.b) / self.a).cosh() + self.c
    }

    /// Walks the curve in segments of about `segment_size`.
    pub fn run_for_segments(&self, consumer: &mut dyn MarkedSegmentConsumer, segment_size: f64) {
        let segment_count = ((self.l / segment_size).round() as i64).max(5) as usize;
        if self.dx > 0.0 {
            let mut prev_x = -self.dx / 2.0;
            let mut prev_y = self.apply(prev_x);
            let mut offset = 0.0;
            for i in 1..=segment_count {
                let x = ((i as f64 / segment_count as f64) - 0.5) * self.dx;
                let y = self.apply(x);
                let dx = x - prev_x;
                let dy = y - prev_y;
                let length = (dx * dx + dy * dy).sqrt();
                consumer.apply(
                    self.normal.x * prev_x,
                    prev_y,
                    self.normal.z * prev_x,
                    self.normal.x * x,
                    y,
                    self.normal.z * x,
                    offset,
                    length,
                    i == 1,
                    i == segment_count,
                );
                offset += length;
                prev_x = x;
                prev_y = y;
            }
        } else {
            let mut prev_y = 0.0;
            let mut offset = 0.0;
            for i in 1..=segment_count {
                let y = (i as f64 / segment_count as f64) * self.dy;
                let dy = y - prev_y;
                consumer.apply(
                    0.0, prev_y, 0.0, 0.0, y, 0.0, offset, dy,
                    i == 1,
                    i == segment_count,
                );
                offset += dy;
                prev_y = y;
            }
        }
    }

    /// Samples the curve at `point_count` points.
    pub fn run_for_points(&self, point_count: usize, consumer: &mut dyn PointConsumer) {
        if self.dx > 0.0 {
            for i in 0..point_count {
                let local_x = ((i as f64 / point_count as f64) - 0.5) * self.dx;
                consumer.apply(local_x * self.normal.x, self.apply(local_x), local_x * self.normal.z);
            }
        } else {
            for i in 0..point_count {
                let y = (i as f64 / point_count as f64) * self.dy;
                consumer.apply(0.0, y, 0.0);
            }
        }
    }

    /// A random point on the curve, from a `[0, 1)` sample as
    /// `RandomSource.nextFloat` gives.
    pub fn random_point(&self, sample: f64) -> Point3 {
        if self.dx > 0.0 {
            let x = sample * self.dx - self.dx / 2.0;
            Point3::new(self.normal.x * x, self.apply(x), self.normal.z * x)
        } else {
            Point3::new(0.0, sample * self.dy, 0.0)
        }
    }

    /// The span in which the curve is defined.
    pub fn curve_span(&self) -> f64 {
        if self.dx > 0.0 { self.dx } else { self.dy }
    }

    pub fn normal(&self) -> Point3 {
        self.normal
    }

    pub fn is_vertical(&self) -> bool {
        self.dx == 0.0
    }

    /// The local `x` of the curve point closest to `(x1, y1)`, by Newton's
    /// iteration on the squared distance.
    pub fn find_closest_point(&self, x1: f64, y1: f64) -> f64 {
        let mut x = x1;
        for _ in 0..5 {
            let z = (x - self.b) / self.a;
            let x_cosh = z.cosh();
            let x_sinh = z.sinh();
            let fval = 2.0 * ((self.a * x_cosh + self.c - y1) * x_sinh + x - x1);
            let fdval = 4.0 * x_cosh * x_cosh + (2.0 / self.a) * x_cosh * (self.c - y1);
            x -= fval / fdval;
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arc_length(curve: &CurveParameters) -> f64 {
        let n = 20_000;
        let mut length = 0.0;
        let mut prev = curve.apply(-curve.dx / 2.0);
        for i in 1..=n {
            let x = ((i as f64 / n as f64) - 0.5) * curve.dx;
            let y = curve.apply(x);
            length += ((y - prev).powi(2) + (curve.dx / n as f64).powi(2)).sqrt();
            prev = y;
        }
        length
    }

    #[test]
    fn the_curve_has_the_wires_length_and_height() {
        let curve = CurveParameters::new(Point3::new(0.0, 1.0, 0.0), Point3::new(10.0, 4.0, 0.0), 12.0, 0.1);
        assert!(curve.valid);
        let start = curve.apply(-curve.dx / 2.0);
        let end = curve.apply(curve.dx / 2.0);
        assert!((end - start - 3.0).abs() < 1e-6, "{}", end - start);
        assert!((arc_length(&curve) - 12.0).abs() < 1e-2, "{}", arc_length(&curve));
    }

    #[test]
    fn a_hanging_wire_sags_below_the_chord() {
        let curve = CurveParameters::new(Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 0.0, 0.0), 12.0, 0.1);
        // The midpoint of a longer-than-straight wire hangs below the endpoints.
        assert!(curve.apply(0.0) < 0.0);
        assert!((curve.apply(0.0) - curve.apply(-curve.dx / 2.0)).abs() > 0.1);
    }

    #[test]
    fn a_vertical_wire_is_a_straight_line() {
        let curve = CurveParameters::new(Point3::new(0.0, 0.0, 0.0), Point3::new(0.0, 5.0, 0.0), 5.0, 0.1);
        assert!(curve.is_vertical());
        assert_eq!(curve.curve_span(), 5.0);
        struct Last(Option<(f64, f64, f64, f64)>);
        impl MarkedSegmentConsumer for Last {
            fn apply(&mut self, _: f64, y1: f64, _: f64, _: f64, y2: f64, _: f64, offset: f64, length: f64, _: bool, last: bool) {
                if last {
                    self.0 = Some((y1, y2, offset, length));
                }
            }
        }
        let mut last = Last(None);
        curve.run_for_segments(&mut last, 1.0);
        let (y1, y2, offset, length) = last.0.unwrap();
        assert!((y2 - 5.0).abs() < 1e-9);
        assert!((offset + length - 5.0).abs() < 1e-9);
        assert!(y1 < y2);
    }

    #[test]
    fn segments_reach_from_end_to_end() {
        let curve = CurveParameters::new(Point3::new(0.0, 0.0, 0.0), Point3::new(8.0, 2.0, 3.0), 11.0, 0.1);
        struct Collect(Vec<(f64, f64, f64, f64)>);
        impl MarkedSegmentConsumer for Collect {
            fn apply(&mut self, _: f64, _: f64, _: f64, _: f64, _: f64, _: f64, offset: f64, length: f64, first: bool, last: bool) {
                self.0.push((offset, length, first as u8 as f64, last as u8 as f64));
            }
        }
        let mut collect = Collect(Vec::new());
        curve.run_for_segments(&mut collect, 0.5);
        assert!(collect.0.len() >= 5);
        assert_eq!(collect.0.first().unwrap().2, 1.0);
        assert_eq!(collect.0.last().unwrap().3, 1.0);
        let total: f64 = collect.0.iter().map(|s| s.1).sum();
        assert!((total - 11.0).abs() < 0.2, "{total}");
    }

    #[test]
    fn the_closest_point_of_a_curve_point_is_its_x() {
        let curve = CurveParameters::new(Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 0.0, 0.0), 13.0, 0.1);
        let x = 2.0;
        let y = curve.apply(x);
        assert!((curve.find_closest_point(x, y) - x).abs() < 1e-6);
    }

    #[test]
    fn nudge_moves_the_endpoint() {
        let mut curve = CurveParameters::new(Point3::new(0.0, 0.0, 0.0), Point3::new(10.0, 0.0, 0.0), 12.0, 0.1);
        let before = curve.l;
        curve.nudge(0.0, 0.0, 0.0, 6.0, 3.0, 8.0, 15.0);
        assert_eq!(curve.l, 15.0);
        assert_ne!(before, curve.l);
        assert!((curve.dx - 10.0).abs() < 1e-9);
        assert!((curve.dy - 3.0).abs() < 1e-9);
        assert!((curve.normal().x - 0.6).abs() < 1e-9);
        assert!((curve.normal().z - 0.8).abs() < 1e-9);
    }
}
