//! Upstream's `SprinkleContextImpl` and `SprinklerType`: the area a Sprinkler acts on and
//! how it walks it.

/// `SprinklerType`: the Sprinkler hanging from a ceiling or standing on a floor, named by
/// the block's `type` property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SprinklerType {
    /// Mounted on a ceiling, its tank's pipe face up.
    Ceiling,
    /// Standing on a floor, its tank's pipe face down.
    Floor,
}

impl SprinklerType {
    /// `input`: the face the fluid tank is reached through.
    pub fn input(self) -> mod_api::Direction {
        match self {
            Self::Ceiling => mod_api::Direction::Up,
            Self::Floor => mod_api::Direction::Down,
        }
    }

    /// The `type` property value, as `StringRepresentable` names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ceiling => "ceiling",
            Self::Floor => "floor",
        }
    }

    /// Reads the `type` property; an unknown or absent value is `CEILING`, as
    /// `getOptionalValue(TYPE).getOrElse { CEILING }` in the block entity.
    pub fn parse(value: Option<&str>) -> Self {
        match value {
            Some("floor") => Self::Floor,
            _ => Self::Ceiling,
        }
    }
}

/// One Sprinkler's acting area: upstream's `SprinkleContextImpl`'s `pos` (the block's
/// centre), `size` (`Vec3i(radius + bonus, 7, radius + bonus)`) and `type`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    /// The block's centre (`BlockPos.getCenter`).
    pub pos: [f64; 3],
    /// The area's extent in blocks, x y z.
    pub size: [i32; 3],
    /// The Sprinkler's mounting.
    pub kind: SprinklerType,
}

impl Area {
    /// `BlockPos.containing(pos)`: the block the Sprinkler is in.
    pub fn block_pos(&self) -> [i32; 3] {
        containing(self.pos)
    }

    /// `SprinkleContextImpl.area`: the box the Sprinkler acts in, `[min_x, min_y, min_z,
    /// max_x, max_y, max_z]`. The box's bottom is raised by 3 for a floor Sprinkler.
    pub fn aabb(&self) -> [f64; 6] {
        let y_offset = match self.kind {
            SprinklerType::Floor => 3.0,
            SprinklerType::Ceiling => 0.0,
        };
        [
            self.pos[0] - f64::from(self.size[0]) / 2.0,
            self.pos[1] - f64::from(self.size[1]) + y_offset,
            self.pos[2] - f64::from(self.size[2]) / 2.0,
            self.pos[0] + f64::from(self.size[0]) / 2.0,
            self.pos[1] + y_offset,
            self.pos[2] + f64::from(self.size[2]) / 2.0,
        ]
    }
}

/// `BlockPos.containing(Position)`: the block holding a point is the floor of each
/// coordinate (`Mth.floor`).
pub fn containing(pos: [f64; 3]) -> [i32; 3] {
    [
        pos[0].floor() as i32,
        pos[1].floor() as i32,
        pos[2].floor() as i32,
    ]
}

/// What the ground scan finds at one position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Air: the scan goes on down.
    Air,
    /// A block with no collision shape: the scan goes on down.
    Empty,
    /// A full cube: the first ground block of this column.
    Full,
    /// A partial shape: the scan goes on down.
    Partial,
}

/// A ground scan's per-position read and action, as `forEachGroundBlock` does both in one
/// pass: it asks [`read`](Self::read) for each position from the top down and calls
/// [`consume`](Self::consume) on the first full block (or the lowest position) of each column.
pub trait GroundVisitor {
    /// The kind of block at `pos`.
    fn read(&mut self, pos: [i32; 3]) -> Ground;
    /// The ground block of a column: the Sprinkler acts on it.
    fn consume(&mut self, pos: [i32; 3]);
}

/// `forEachGroundBlock`: for every x/z column of `area`, from the top down, the first
/// position whose block is a full cube (or the column's lowest one) is consumed.
pub fn for_each_ground_block(area: [f64; 6], visitor: &mut impl GroundVisitor) {
    let min_x = area[0].ceil() as i32;
    let max_x = area[3].floor() as i32;
    let min_z = area[2].ceil() as i32;
    let max_z = area[5].floor() as i32;
    let min_y = area[1].ceil() as i32;
    let max_y = area[4].floor() as i32;
    for x in min_x..=max_x {
        for z in min_z..=max_z {
            let mut y = max_y + 1;
            while y > min_y {
                y -= 1;
                let pos = [x, y, z];
                if y == min_y {
                    visitor.consume(pos);
                    break;
                }
                match visitor.read(pos) {
                    Ground::Air | Ground::Empty => continue,
                    Ground::Full => {
                        visitor.consume(pos);
                        break;
                    }
                    Ground::Partial => {}
                }
            }
        }
    }
}

/// `forEachBlock`: every block position of `area`, its bounds ceiled and floored as
/// `BlockPos.betweenClosed` does.
pub fn for_each_block(area: [f64; 6], mut consume: impl FnMut([i32; 3])) {
    let min = [
        area[0].ceil() as i32,
        area[1].ceil() as i32,
        area[2].ceil() as i32,
    ];
    let max = [
        area[3].floor() as i32,
        area[4].floor() as i32,
        area[5].floor() as i32,
    ];
    for x in min[0]..=max[0] {
        for y in min[1]..=max[1] {
            for z in min[2]..=max[2] {
                consume([x, y, z]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn a_ceiling_area_hangs_below_the_block() {
        let area = Area {
            pos: [0.5, 10.0, 0.5],
            size: [12, 7, 12],
            kind: SprinklerType::Ceiling,
        };
        assert_eq!(area.block_pos(), [0, 10, 0]);
        assert_eq!(area.aabb(), [-5.5, 3.0, -5.5, 6.5, 10.0, 6.5]);
    }

    #[test]
    fn a_floor_area_is_raised_by_three() {
        let area = Area {
            pos: [0.5, 10.0, 0.5],
            size: [12, 7, 12],
            kind: SprinklerType::Floor,
        };
        assert_eq!(area.aabb(), [-5.5, 6.0, -5.5, 6.5, 13.0, 6.5]);
    }

    #[test]
    fn containing_floors_each_coordinate() {
        assert_eq!(containing([1.9, -0.1, -1.0]), [1, -1, -1]);
        assert_eq!(containing([0.5, 3.0, 2.999]), [0, 3, 2]);
    }

    #[test]
    fn type_parses_its_property_and_defaults_to_ceiling() {
        assert_eq!(SprinklerType::parse(Some("floor")), SprinklerType::Floor);
        assert_eq!(
            SprinklerType::parse(Some("ceiling")),
            SprinklerType::Ceiling
        );
        assert_eq!(SprinklerType::parse(Some("junk")), SprinklerType::Ceiling);
        assert_eq!(SprinklerType::parse(None), SprinklerType::Ceiling);
        assert_eq!(SprinklerType::Floor.name(), "floor");
        assert_eq!(SprinklerType::Ceiling.input(), mod_api::Direction::Up);
        assert_eq!(SprinklerType::Floor.input(), mod_api::Direction::Down);
    }

    /// A tiny in-memory world: a column's block kinds by y, top down.
    struct Grid {
        /// The kind at each (x, y, z), absent being air.
        blocks: std::collections::BTreeMap<[i32; 3], Ground>,
        consumed: Vec<[i32; 3]>,
    }

    impl GroundVisitor for Grid {
        fn read(&mut self, pos: [i32; 3]) -> Ground {
            self.blocks.get(&pos).copied().unwrap_or(Ground::Air)
        }
        fn consume(&mut self, pos: [i32; 3]) {
            self.consumed.push(pos);
        }
    }

    #[test]
    fn the_ground_scan_takes_the_first_full_block_from_the_top() {
        let mut grid = Grid {
            blocks: std::collections::BTreeMap::from([
                ([0, 2, 0], Ground::Partial),
                ([0, 1, 0], Ground::Full),
                ([0, 0, 0], Ground::Full),
            ]),
            consumed: Vec::new(),
        };
        // A 1 x 4 x 1 column: y from 0 to 3.
        for_each_ground_block([-0.5, 0.0, -0.5, 0.5, 3.0, 0.5], &mut grid);
        assert_eq!(grid.consumed, vec![[0, 1, 0]]);
    }

    #[test]
    fn a_column_without_a_full_block_consumes_its_lowest_position() {
        let mut grid = Grid {
            blocks: std::collections::BTreeMap::from([
                ([0, 3, 0], Ground::Partial),
                ([0, 2, 0], Ground::Empty),
            ]),
            consumed: Vec::new(),
        };
        for_each_ground_block([-0.5, 0.0, -0.5, 0.5, 3.0, 0.5], &mut grid);
        assert_eq!(grid.consumed, vec![[0, 0, 0]]);
    }

    #[test]
    fn every_column_of_the_area_is_scanned_once() {
        let mut grid = Grid {
            blocks: std::collections::BTreeMap::from([([0, 0, 0], Ground::Full)]),
            consumed: Vec::new(),
        };
        // x and z from -1 to 1: nine columns, each ending at its lowest y (0).
        for_each_ground_block([-1.0, 0.0, -1.0, 1.0, 1.0, 1.0], &mut grid);
        let seen: BTreeSet<_> = grid.consumed.iter().copied().collect();
        assert_eq!(seen.len(), 9);
        assert_eq!(grid.consumed.len(), 9);
        for x in -1..=1 {
            for z in -1..=1 {
                assert!(seen.contains(&[x, 0, z]));
            }
        }
    }

    #[test]
    fn for_each_block_covers_the_inclusive_integer_bounds() {
        let mut seen = Vec::new();
        for_each_block([0.2, 0.0, 0.2, 1.8, 2.0, 1.8], |pos| seen.push(pos));
        // ceil(0.2)=1 ..= floor(1.8)=1 on x and z, 0 ..= 2 on y.
        assert_eq!(seen, vec![[1, 0, 1], [1, 1, 1], [1, 2, 1]]);
    }
}
