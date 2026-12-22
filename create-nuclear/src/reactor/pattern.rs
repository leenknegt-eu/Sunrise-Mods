//! The reactor multiblock pattern, ported from `CNMultiblock` and the
//! `lib.multiblock` helpers it builds on.
//!
//! A tier's pattern is a list of vertical layers ("aisles"): each aisle is a
//! list of horizontal rows, and each row a string of columns. Matching walks
//! the offsets relative to the controller's `*` cell, rotated to the tried
//! direction exactly as `lib.multiblock.misc.Util.parseBlockPattern` and
//! `SimpleMultiBlockPattern.matchesWithResult` do.

/// One cell of a reactor pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// `A`: any reactor IO block (casing, output, rod input, fluid input, alarm).
    AnyIo,
    /// `B`: reactor frame.
    Frame,
    /// `C`: reactor core.
    Core,
    /// `D`: reactor cooler.
    Cooler,
    /// `*`: the reactor controller.
    Controller,
    /// `O`: reactor casing.
    Casing,
}

/// A reactor tier: its size (5, 7 or 9) and its pattern layers, bottom-most
/// first as the Java builder lists them (they are reversed when matched).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tier {
    pub size: i32,
    pub aisles: Vec<Vec<&'static str>>,
}

/// Shorthand for a tier from rows and cells.
fn cells(row: &str) -> Vec<Cell> {
    row.chars()
        .map(|c| match c {
            'A' => Cell::AnyIo,
            'B' => Cell::Frame,
            'C' => Cell::Core,
            'D' => Cell::Cooler,
            '*' => Cell::Controller,
            'O' => Cell::Casing,
            _ => Cell::AnyIo,
        })
        .collect()
}

fn tier(size: i32, aisles: &[&[&'static str]]) -> Tier {
    Tier {
        size,
        aisles: aisles.iter().map(|a| a.to_vec()).collect(),
    }
}

/// `CNMultiblock.REGISTRATE_MULTIBLOCK`, in registration order: 5x5, 7x7, 9x9.
pub fn tiers() -> Vec<Tier> {
    vec![
        tier(
            5,
            &[
                &["OOOOO", "OAAAO", "OAAAO", "OAAAO", "OOOOO"],
                &["OABAO", "ADDDA", "BDCDB", "ADDDA", "OABAO"],
                &["OABAO", "ADDDA", "BDCDB", "ADDDA", "OABAO"],
                &["OABAO", "ADDDA", "BDCDB", "ADDDA", "OA*AO"],
                &["OABAO", "ADDDA", "BDCDB", "ADDDA", "OABAO"],
                &["OABAO", "ADDDA", "BDCDB", "ADDDA", "OABAO"],
                &["OOOOO", "OAAAO", "OAAAO", "OAAAO", "OOOOO"],
            ],
        ),
        tier(
            7,
            &[
                &[
                    "OOOOOOO", "OAAAAAO", "OAAAAAO", "OAAAAAO", "OAAAAAO", "OAAAAAO", "OOOOOOO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OABABAO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OABABAO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OABABAO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OAB*BAO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OABABAO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OABABAO",
                ],
                &[
                    "OABABAO", "ADDDDDA", "BDCDCDB", "ADDDDDA", "BDCDCDB", "ADDDDDA", "OABABAO",
                ],
                &[
                    "OOOOOOO", "OAAAAAO", "OAAAAAO", "OAAAAAO", "OAAAAAO", "OAAAAAO", "OOOOOOO",
                ],
            ],
        ),
        tier(
            9,
            &[
                &[
                    "OOOOOOOOO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OOOOOOOOO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAA*AABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OBAABAABO",
                    "BDDDDDDDB",
                    "ADCDCDCDA",
                    "ADDDDDDDA",
                    "BDCDCDCDB",
                    "ADDDDDDDA",
                    "ADCDCDCDA",
                    "BDDDDDDDB",
                    "OBAABAABO",
                ],
                &[
                    "OOOOOOOOO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OAAAAAAAO",
                    "OOOOOOOOO",
                ],
            ],
        ),
    ]
}

/// The six directions in `MultiBlockManagerBeta.findStructure`'s order.
pub const DIRECTIONS: [Direction; 4] = [
    Direction::North,
    Direction::West,
    Direction::East,
    Direction::South,
];

/// A horizontal direction, as the pattern rotations use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    North,
    South,
    West,
    East,
}

impl Direction {
    /// `Direction.getCounterClockWise()` around Y.
    pub fn counter_clockwise(self) -> Self {
        match self {
            Self::North => Self::West,
            Self::West => Self::South,
            Self::South => Self::East,
            Self::East => Self::North,
        }
    }

    /// `Util.DirectionToRotation`.
    fn rotation(self) -> Rotation {
        match self {
            Self::North => Rotation::Clockwise180,
            Self::West => Rotation::Clockwise90,
            Self::East => Rotation::CounterClockwise90,
            Self::South => Rotation::None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }

    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "north" => Some(Self::North),
            "south" => Some(Self::South),
            "west" => Some(Self::West),
            "east" => Some(Self::East),
            _ => None,
        }
    }
}

/// `net.minecraft.world.level.block.Rotation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rotation {
    None,
    Clockwise90,
    Clockwise180,
    CounterClockwise90,
}

/// `BlockPos.rotate(Rotation)` around Y.
fn rotate([x, y, z]: [i32; 3], rotation: Rotation) -> [i32; 3] {
    match rotation {
        Rotation::None => [x, y, z],
        Rotation::Clockwise90 => [-z, y, x],
        Rotation::Clockwise180 => [-x, y, -z],
        Rotation::CounterClockwise90 => [z, y, -x],
    }
}

/// One offset of a tier from the controller, with the cell expected there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offset {
    pub cell: Cell,
    /// Relative to the controller, before rotation.
    pub pos: [i32; 3],
}

/// `Util.parseBlockPattern`: every cell's offset from the single `*`.
pub fn offsets(tier: &Tier) -> Vec<Offset> {
    let aisles: Vec<&Vec<&'static str>> = tier.aisles.iter().rev().collect();
    let mut star = None;
    for (y, aisle) in aisles.iter().enumerate() {
        for (x, row) in aisle.iter().enumerate() {
            if let Some(z) = row.find('*') {
                star = Some((x as i32, y as i32, z as i32));
            }
        }
    }
    let Some((star_x, star_y, star_z)) = star else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (y, aisle) in aisles.iter().enumerate() {
        for (x, row) in aisle.iter().enumerate() {
            let row_cells = cells(row);
            for (z, cell) in row_cells.into_iter().enumerate() {
                out.push(Offset {
                    cell,
                    pos: [x as i32 - star_x, y as i32 - star_y, z as i32 - star_z],
                });
            }
        }
    }
    out
}

/// Which block ids satisfy each cell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReactorBlocks {
    pub casing: String,
    pub frame: String,
    pub core: String,
    pub cooler: String,
    pub controller: String,
    pub io: Vec<String>,
}

impl ReactorBlocks {
    /// The mod's own ids.
    pub fn of_mod(namespace: &str) -> Self {
        let id = |path: &str| format!("{namespace}:{path}");
        Self {
            casing: id("reactor_casing"),
            frame: id("reactor_frame"),
            core: id("reactor_core"),
            cooler: id("reactor_cooler"),
            controller: id("reactor_controller"),
            io: vec![
                id("reactor_casing"),
                id("reactor_output"),
                id("reactor_rod_input"),
                id("reactor_fluid_input"),
                id("reactor_alarm"),
            ],
        }
    }

    fn accepts(&self, cell: Cell, block: &str) -> bool {
        match cell {
            Cell::AnyIo => self.io.iter().any(|id| id == block),
            Cell::Frame => block == self.frame,
            Cell::Core => block == self.core,
            Cell::Cooler => block == self.cooler,
            Cell::Controller => block == self.controller,
            Cell::Casing => block == self.casing,
        }
    }
}

/// A matched reactor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Match {
    pub size: i32,
    /// Set on the controller: the matched direction's counter-clockwise.
    pub facing: Direction,
}

/// `SimpleMultiBlockPattern.matchesWithResult` for one tier and direction.
pub fn matches(
    tier: &Tier,
    blocks: &ReactorBlocks,
    at: &dyn Fn([i32; 3]) -> Option<String>,
    origin: [i32; 3],
    direction: Direction,
) -> bool {
    let rotation = direction.rotation();
    for offset in offsets(tier) {
        let rotated = rotate(offset.pos, rotation);
        let pos = [
            origin[0] + rotated[0],
            origin[1] + rotated[1],
            origin[2] + rotated[2],
        ];
        match at(pos) {
            Some(block) if blocks.accepts(offset.cell, &block) => {}
            _ => return false,
        }
    }
    true
}

/// `MultiBlockManagerBeta.findStructure`: try every direction and tier.
pub fn find_structure(
    blocks: &ReactorBlocks,
    at: &dyn Fn([i32; 3]) -> Option<String>,
    origin: [i32; 3],
) -> Option<Match> {
    for direction in DIRECTIONS {
        for tier in tiers() {
            if matches(&tier, blocks, at, origin, direction) {
                return Some(Match {
                    size: tier.size,
                    facing: direction.counter_clockwise(),
                });
            }
        }
    }
    None
}

/// `ReactorAssembler.getStructureBound`: the assembled reactor's box around
/// the controller, as `[min_x, max_x, min_y, max_y, min_z, max_z]`.
pub fn structure_bound(center: [i32; 3], size: i32, facing: Direction) -> [i32; 6] {
    let radius = (size - 1) / 2;
    let height = radius + 1;
    let depth = size - 1;
    // `into` is the facing opposite: west for east, etc.
    let into = match facing {
        Direction::East => Direction::West,
        Direction::West => Direction::East,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
    };
    let (step_x, step_z) = match into {
        Direction::East => (1, 0),
        Direction::West => (-1, 0),
        Direction::South => (0, 1),
        Direction::North => (0, -1),
    };
    let axis_x = step_x * depth;
    let axis_z = step_z * depth;
    let min_x = center[0] + axis_x.min(0) - if axis_x == 0 { radius } else { 0 };
    let max_x = center[0] + axis_x.max(0) + if axis_x == 0 { radius } else { 0 };
    let min_z = center[2] + axis_z.min(0) - if axis_z == 0 { radius } else { 0 };
    let max_z = center[2] + axis_z.max(0) + if axis_z == 0 { radius } else { 0 };
    [
        min_x,
        max_x,
        center[1] - height,
        center[1] + height,
        min_z,
        max_z,
    ]
}

/// `ReactorPattern.scanControllerCandidates`' search box around `pos`:
/// x and z within 9, y from -5 to +5.
pub fn controller_search_box(pos: [i32; 3]) -> ([i32; 3], [i32; 3]) {
    (
        [pos[0] - 9, pos[1] - 5, pos[2] - 9],
        [pos[0] + 9, pos[1] + 5, pos[2] + 9],
    )
}

/// Whether `pos` is inside a box `[min_x, max_x, min_y, max_y, min_z, max_z]`.
pub fn inside(bounds: [i32; 6], pos: [i32; 3]) -> bool {
    pos[0] >= bounds[0]
        && pos[0] <= bounds[1]
        && pos[1] >= bounds[2]
        && pos[1] <= bounds[3]
        && pos[2] >= bounds[4]
        && pos[2] <= bounds[5]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world_from(tier: &Tier) -> std::collections::HashMap<[i32; 3], String> {
        // Build a world from the tier's own aisles, placed at the origin with
        // the controller at its `*` position, and check every direction of a
        // rotation-consistent world.
        let blocks = ReactorBlocks::of_mod("createnuclear");
        let mut world = std::collections::HashMap::new();
        let aisles: Vec<&Vec<&str>> = tier.aisles.iter().rev().collect();
        let mut star = [0i32; 3];
        for (y, aisle) in aisles.iter().enumerate() {
            for (x, row) in aisle.iter().enumerate() {
                if let Some(z) = row.find('*') {
                    star = [x as i32, y as i32, z as i32];
                }
            }
        }
        let cells_of = |row: &str| cells(row);
        for (y, aisle) in aisles.iter().enumerate() {
            for (x, row) in aisle.iter().enumerate() {
                for (z, cell) in cells_of(row).into_iter().enumerate() {
                    let id = match cell {
                        Cell::AnyIo => blocks.casing.clone(),
                        Cell::Frame => blocks.frame.clone(),
                        Cell::Core => blocks.core.clone(),
                        Cell::Cooler => blocks.cooler.clone(),
                        Cell::Controller => blocks.controller.clone(),
                        Cell::Casing => blocks.casing.clone(),
                    };
                    world.insert(
                        [x as i32 - star[0], y as i32 - star[1], z as i32 - star[2]],
                        id,
                    );
                }
            }
        }
        world
    }

    #[test]
    fn each_tier_matches_its_own_world_in_every_direction() {
        let blocks = ReactorBlocks::of_mod("createnuclear");
        for tier in tiers() {
            let world = world_from(&tier);
            for direction in DIRECTIONS {
                // Rotate the world's coordinates by the inverse of the match
                // rotation, then match: the pattern is rotation invariant
                // because the reactor is built symmetric around its controller.
                let inverse = match direction.rotation() {
                    Rotation::None => Rotation::None,
                    Rotation::Clockwise90 => Rotation::CounterClockwise90,
                    Rotation::Clockwise180 => Rotation::Clockwise180,
                    Rotation::CounterClockwise90 => Rotation::Clockwise90,
                };
                let at =
                    |pos: [i32; 3]| -> Option<String> { world.get(&rotate(pos, inverse)).cloned() };
                assert!(
                    matches(&tier, &blocks, &at, [0, 0, 0], direction),
                    "tier {} direction {:?}",
                    tier.size,
                    direction
                );
            }
        }
    }

    #[test]
    fn a_missing_block_breaks_the_match() {
        let blocks = ReactorBlocks::of_mod("createnuclear");
        let tier = tiers()[0].clone();
        let mut world = world_from(&tier);
        // The first aisle's corner at the very bottom of the pattern.
        let key = *world.keys().min_by_key(|p| (p[1], p[0], p[2])).unwrap();
        world.remove(&key);
        let at = |pos: [i32; 3]| world.get(&pos).cloned();
        assert!(!matches(&tier, &blocks, &at, [0, 0, 0], Direction::South));
    }

    #[test]
    fn a_wrong_block_breaks_the_match() {
        let blocks = ReactorBlocks::of_mod("createnuclear");
        let tier = tiers()[0].clone();
        let mut world = world_from(&tier);
        let key = *world.keys().min_by_key(|p| (p[1], p[0], p[2])).unwrap();
        world.insert(key, "minecraft:stone".into());
        let at = |pos: [i32; 3]| world.get(&pos).cloned();
        assert!(!matches(&tier, &blocks, &at, [0, 0, 0], Direction::South));
    }

    #[test]
    fn the_first_matching_tier_is_the_smallest_and_facing_is_counter_clockwise() {
        let blocks = ReactorBlocks::of_mod("createnuclear");
        let tier = tiers()[0].clone();
        let world = world_from(&tier);
        // The pattern is tried SOUTH first here only by rotation: build with
        // SOUTH's inverse so the SOUTH attempt matches.
        let inverse = Rotation::None;
        let at = |pos: [i32; 3]| world.get(&rotate(pos, inverse)).cloned();
        let found = find_structure(&blocks, &at, [0, 0, 0]).unwrap();
        assert_eq!(found.size, 5);
        assert_eq!(found.facing, Direction::South.counter_clockwise());
        assert_eq!(found.facing, Direction::East);
    }

    #[test]
    fn the_bounding_box_extends_opposite_the_facing() {
        // Facing west: `into` is east, so the box is center..center+4 in x,
        // center-2..center+2 in z, center-3..center+3 in y.
        assert_eq!(
            structure_bound([0, 0, 0], 5, Direction::West),
            [0, 4, -3, 3, -2, 2]
        );
        // Facing east: the box extends west.
        assert_eq!(
            structure_bound([0, 0, 0], 5, Direction::East),
            [-4, 0, -3, 3, -2, 2]
        );
        // Facing south: extends north in z.
        assert_eq!(
            structure_bound([0, 0, 0], 5, Direction::South),
            [-2, 2, -3, 3, -4, 0]
        );
        // 9x9 is 9 wide, 11 tall, 9 deep.
        assert_eq!(
            structure_bound([0, 0, 0], 9, Direction::West),
            [0, 8, -5, 5, -4, 4]
        );
    }

    #[test]
    fn the_controller_search_box_is_nineteen_by_eleven() {
        let (min, max) = controller_search_box([10, 64, -5]);
        assert_eq!(min, [1, 59, -14]);
        assert_eq!(max, [19, 69, 4]);
        assert!(inside([0, 4, -3, 3, -2, 2], [4, 0, 2]));
        assert!(!inside([0, 4, -3, 3, -2, 2], [5, 0, 0]));
    }

    #[test]
    fn offsets_are_relative_to_the_controller_cell() {
        // The 5x5 controller is in the middle aisle, last row, third column:
        // the casing two columns left of it is at (0, 0, -2).
        let tier = &tiers()[0];
        let offsets = offsets(tier);
        assert!(offsets.contains(&Offset {
            cell: Cell::Casing,
            pos: [0, 0, -2],
        }));
        // The star itself sits at the origin.
        assert!(offsets.contains(&Offset {
            cell: Cell::Controller,
            pos: [0, 0, 0],
        }));
    }

    #[test]
    fn every_tier_has_exactly_one_controller_cell() {
        for tier in tiers() {
            let stars = tier
                .aisles
                .iter()
                .flatten()
                .flat_map(|row| row.chars())
                .filter(|c| *c == '*')
                .count();
            assert_eq!(stars, 1, "tier {}", tier.size);
            assert_eq!(tier.aisles.len(), (tier.size + 2) as usize);
            for aisle in &tier.aisles {
                assert_eq!(aisle.len(), tier.size as usize);
                for row in aisle {
                    assert_eq!(row.len(), tier.size as usize);
                }
            }
        }
    }
}
