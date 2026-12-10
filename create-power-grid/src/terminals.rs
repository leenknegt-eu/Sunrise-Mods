//! Where a wire may attach on a block: a port of upstream
//! `TerminalBoundingBox` and the terminal collections of the blocks this port
//! implements (surface components, switches and the wire connector).
//!
//! A terminal is a box in block-local units (0 to 1) with an origin, placed by
//! rotating a template box for the block's state. A click attaches to the
//! terminal whose box contains the hit point, as upstream's `ITerminalPlacement`.

use mod_api::Direction;

/// A block axis, vanilla's `Direction.Axis`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

/// A quarter-turn rotation, vanilla's `Rotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rotation {
    None,
    Clockwise90,
    Clockwise180,
    CounterClockwise90,
}

impl Rotation {
    /// `TerminalBoundingBox.angleToRotation`.
    pub fn of(angle: i32) -> Option<Self> {
        match angle.rem_euclid(360) {
            0 => Some(Rotation::None),
            90 => Some(Rotation::Clockwise90),
            180 => Some(Rotation::Clockwise180),
            270 => Some(Rotation::CounterClockwise90),
            _ => None,
        }
    }
}

/// A terminal's box and origin, upstream `TerminalBoundingBox`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TerminalBox {
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub origin: [f64; 3],
}

impl TerminalBox {
    /// From block units (0 to 16) with upstream's default 0.1 unit expansion.
    pub fn new(x1: f64, y1: f64, z1: f64, x2: f64, y2: f64, z2: f64) -> Self {
        const EXPAND: f64 = 0.1;
        Self {
            min: [
                (x1 - EXPAND) / 16.0,
                (y1 - EXPAND) / 16.0,
                (z1 - EXPAND) / 16.0,
            ],
            max: [
                (x2 + EXPAND) / 16.0,
                (y2 + EXPAND) / 16.0,
                (z2 + EXPAND) / 16.0,
            ],
            origin: [(x1 + x2) * 0.03125, (y1 + y2) * 0.03125, (z1 + z2) * 0.03125],
        }
    }

    /// Whether a block-local point lies inside the terminal,
    /// `ITerminalPlacement.check`.
    pub fn contains(&self, point: [f64; 3]) -> bool {
        (0..3).all(|axis| {
            point[axis] >= self.min[axis] && point[axis] <= self.max[axis]
        })
    }

    pub fn rotate_around_x(&self, rotation: Rotation) -> Self {
        let (min, max, origin) = (self.min, self.max, self.origin);
        let (min, max, origin) = match rotation {
            Rotation::None => (min, max, origin),
            Rotation::Clockwise90 => (
                [min[0], min[2], 1.0 - max[1]],
                [max[0], max[2], 1.0 - min[1]],
                [origin[0], origin[2], 1.0 - origin[1]],
            ),
            Rotation::Clockwise180 => (
                [min[0], 1.0 - max[1], 1.0 - max[2]],
                [max[0], 1.0 - min[1], 1.0 - min[2]],
                [origin[0], 1.0 - origin[1], 1.0 - origin[2]],
            ),
            Rotation::CounterClockwise90 => (
                [min[0], 1.0 - max[2], min[1]],
                [max[0], 1.0 - min[2], max[1]],
                [origin[0], 1.0 - origin[2], origin[1]],
            ),
        };
        Self { min, max, origin }
    }

    pub fn rotate_around_y(&self, rotation: Rotation) -> Self {
        let (min, max, origin) = (self.min, self.max, self.origin);
        let (min, max, origin) = match rotation {
            Rotation::None => (min, max, origin),
            Rotation::Clockwise90 => (
                [1.0 - max[2], min[1], min[0]],
                [1.0 - min[2], max[1], max[0]],
                [1.0 - origin[2], origin[1], origin[0]],
            ),
            Rotation::Clockwise180 => (
                [1.0 - max[0], min[1], 1.0 - max[2]],
                [1.0 - min[0], max[1], 1.0 - min[2]],
                [1.0 - origin[0], origin[1], 1.0 - origin[2]],
            ),
            Rotation::CounterClockwise90 => (
                [min[2], min[1], 1.0 - max[0]],
                [max[2], max[1], 1.0 - min[0]],
                [origin[2], origin[1], 1.0 - origin[0]],
            ),
        };
        Self { min, max, origin }
    }

    pub fn rotate_around_z(&self, rotation: Rotation) -> Self {
        let (min, max, origin) = (self.min, self.max, self.origin);
        let (min, max, origin) = match rotation {
            Rotation::None => (min, max, origin),
            Rotation::Clockwise90 => (
                [min[1], 1.0 - max[0], min[2]],
                [max[1], 1.0 - min[0], max[2]],
                [origin[1], 1.0 - origin[0], origin[2]],
            ),
            Rotation::Clockwise180 => (
                [1.0 - max[0], 1.0 - max[1], min[2]],
                [1.0 - min[0], 1.0 - min[1], max[2]],
                [1.0 - origin[0], 1.0 - origin[1], origin[2]],
            ),
            Rotation::CounterClockwise90 => (
                [1.0 - max[1], min[0], min[2]],
                [1.0 - min[1], max[0], max[2]],
                [1.0 - origin[1], origin[0], origin[2]],
            ),
        };
        Self { min, max, origin }
    }

    /// `TerminalBoundingBox.rotate(Axis, int)`.
    pub fn rotate(&self, axis: Axis, angle: i32) -> Self {
        let Some(rotation) = Rotation::of(angle) else {
            return *self;
        };
        self.rotate_rotation(axis, rotation)
    }

    pub fn rotate_rotation(&self, axis: Axis, rotation: Rotation) -> Self {
        match axis {
            Axis::X => self.rotate_around_x(rotation),
            Axis::Y => self.rotate_around_y(rotation),
            Axis::Z => self.rotate_around_z(rotation),
        }
    }
}

/// The axis a direction runs along.
pub fn axis_of(direction: Direction) -> Axis {
    match direction {
        Direction::Down | Direction::Up => Axis::Y,
        Direction::North | Direction::South => Axis::Z,
        Direction::West | Direction::East => Axis::X,
    }
}

/// `HorizontalElectricBlock.horizontalNorthTerminals`: a template box
/// authored for the north face, turned around Y to the block's facing.
pub fn horizontal_terminals(facing: Direction, terminals: &[TerminalBox]) -> Vec<TerminalBox> {
    let rotation = match facing {
        Direction::South => Rotation::Clockwise180,
        Direction::East => Rotation::Clockwise90,
        Direction::West => Rotation::CounterClockwise90,
        _ => Rotation::None,
    };
    terminals
        .iter()
        .map(|terminal| terminal.rotate_around_y(rotation))
        .collect()
}

/// `SurfaceElectricBlock.surfaceTerminals`: a template sitting on the down
/// face, turned to the block's `facing`, then, unless `axis_along_first`, a
/// quarter turn around the facing axis.
pub fn surface_terminals(
    facing: Direction,
    axis_along_first: bool,
    terminals: &[TerminalBox],
) -> Vec<TerminalBox> {
    terminals
        .iter()
        .map(|terminal| {
            let terminal = match facing {
                Direction::Down => *terminal,
                Direction::Up => terminal.rotate_around_x(Rotation::Clockwise180),
                Direction::East => terminal
                    .rotate_around_z(Rotation::Clockwise90)
                    .rotate_around_y(Rotation::Clockwise180),
                Direction::West => terminal.rotate_around_z(Rotation::Clockwise90),
                Direction::North => terminal
                    .rotate_around_z(Rotation::Clockwise90)
                    .rotate_around_y(Rotation::Clockwise90),
                Direction::South => terminal
                    .rotate_around_z(Rotation::Clockwise90)
                    .rotate_around_y(Rotation::CounterClockwise90),
            };
            if axis_along_first {
                terminal
            } else {
                terminal.rotate(axis_of(facing), 90)
            }
        })
        .collect()
}

/// `SurfaceSwitchBlock.switchDownTerminals`: the down template turned to the
/// block's `facing`, then turned by its `rotation` around the facing axis.
pub fn switch_terminals(
    facing: Direction,
    rotation: i32,
    terminals: &[TerminalBox],
) -> Vec<TerminalBox> {
    terminals
        .iter()
        .map(|terminal| {
            let terminal = match facing {
                Direction::Down => *terminal,
                Direction::Up => terminal.rotate_around_x(Rotation::Clockwise180),
                Direction::East => terminal.rotate_around_z(Rotation::of(-90).unwrap()),
                Direction::West => terminal.rotate_around_z(Rotation::Clockwise90),
                Direction::North => terminal
                    .rotate_around_z(Rotation::Clockwise90)
                    .rotate_around_y(Rotation::Clockwise90),
                Direction::South => terminal
                    .rotate_around_z(Rotation::Clockwise90)
                    .rotate_around_y(Rotation::CounterClockwise90),
            };
            let axis = axis_of(facing);
            if facing == Direction::South {
                terminal.rotate(axis, -(90 * rotation - 90))
            } else if facing == Direction::East {
                terminal.rotate(axis, 180 - (90 * rotation - 90))
            } else {
                terminal.rotate(axis, 90 * rotation - 90)
            }
        })
        .collect()
}

/// `ConnectorBlock`'s single terminal, `TERMINAL_DOWN` turned to `facing`.
pub fn connector_terminal(facing: Direction, terminal_down: TerminalBox) -> TerminalBox {
    match facing {
        Direction::Up => terminal_down.rotate_around_x(Rotation::Clockwise180),
        Direction::Down => terminal_down,
        Direction::North => terminal_down.rotate_around_x(Rotation::of(-90).unwrap()),
        Direction::South => terminal_down.rotate_around_x(Rotation::Clockwise90),
        Direction::East => terminal_down
            .rotate_around_x(Rotation::Clockwise90)
            .rotate_around_y(Rotation::of(-90).unwrap()),
        Direction::West => terminal_down
            .rotate_around_x(Rotation::Clockwise90)
            .rotate_around_y(Rotation::Clockwise90),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resistor_terminals() -> [TerminalBox; 2] {
        [
            TerminalBox::new(7.0, 4.0, 0.5, 9.0, 6.0, 3.0),
            TerminalBox::new(7.0, 4.0, 13.0, 9.0, 6.0, 15.5),
        ]
    }

    fn center(box_: &TerminalBox) -> [f64; 3] {
        [
            (box_.min[0] + box_.max[0]) / 2.0,
            (box_.min[1] + box_.max[1]) / 2.0,
            (box_.min[2] + box_.max[2]) / 2.0,
        ]
    }

    #[test]
    fn the_down_template_sits_on_the_north_south_axis() {
        let [first, second] = resistor_terminals();
        assert!(first.origin[2] < 0.3);
        assert!(second.origin[2] > 0.7);
        assert!(first.origin[0] > 0.4 && first.origin[0] < 0.6);
    }

    #[test]
    fn facing_up_with_axis_along_first_keeps_the_axis() {
        let terminals = surface_terminals(Direction::Up, true, &resistor_terminals());
        let [first, second] = [center(&terminals[0]), center(&terminals[1])];
        // Still along Z (north-south), but on top of the block.
        assert!((first[2] - second[2]).abs() > 0.5);
        assert!((first[0] - second[0]).abs() < 1e-9);
        assert!(first[1] > 0.5 && second[1] > 0.5);
    }

    #[test]
    fn facing_up_without_axis_along_first_turns_a_quarter() {
        let terminals = surface_terminals(Direction::Up, false, &resistor_terminals());
        let [first, second] = [center(&terminals[0]), center(&terminals[1])];
        // Now along X (east-west): the default state of a resistor.
        assert!((first[0] - second[0]).abs() > 0.5);
        assert!((first[2] - second[2]).abs() < 1e-9);
        assert!(first[1] > 0.5 && second[1] > 0.5);
    }

    #[test]
    fn a_hit_inside_a_terminal_finds_it() {
        let terminals = surface_terminals(Direction::Up, false, &resistor_terminals());
        let first = center(&terminals[0]);
        let second = center(&terminals[1]);
        assert_eq!(terminals.iter().position(|t| t.contains(first)), Some(0));
        assert_eq!(terminals.iter().position(|t| t.contains(second)), Some(1));
        assert_eq!(terminals.iter().position(|t| t.contains([0.5, 0.5, 0.5])), None);
    }

    #[test]
    fn a_connector_terminal_follows_its_facing() {
        let down = TerminalBox::new(5.0, 0.0, 5.0, 11.0, 10.0, 11.0);
        let north = connector_terminal(Direction::North, down);
        // The template on the down face moves against the north face.
        assert!(north.min[2] < 0.1, "{:?}", north.min);
        let south = connector_terminal(Direction::South, down);
        assert!(south.max[2] > 0.9, "{:?}", south.max);
        let up = connector_terminal(Direction::Up, down);
        assert!(up.max[1] > 0.9, "{:?}", up.max);
    }

    #[test]
    fn a_switch_terminal_turns_with_its_rotation() {
        let down = [
            TerminalBox::new(6.5, 0.0, 2.5, 9.5, 2.0, 4.5),
            TerminalBox::new(6.5, 0.0, 11.5, 9.5, 2.0, 13.5),
        ];
        let straight = switch_terminals(Direction::Up, 0, &down);
        let turned = switch_terminals(Direction::Up, 1, &down);
        assert_ne!(straight[0], turned[0]);
    }
}
