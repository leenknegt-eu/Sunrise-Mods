//! The 3x3x3 drilling multiblock: a Drilling Machine or Fluid Extractor in the middle of a cube
//! of casing, switched to multiblock parts with a wrench.
//!
//! The layout is reconstructed (it is not upstream's), and is fixed by the
//! machine's `facing`:
//! - the machine sits at the centre and keeps doing everything it does alone;
//! - the `io_block` is the middle of the top face: pipes and hoppers on it reach the machine's
//!   items and fluids, and a click on it is a click on the machine;
//! - the `kinetic_input` is the middle of the face behind the machine (opposite its `facing`),
//!   on the machine's own shaft axis, so a shaft or cog outside it drives the machine;
//! - the other 24 cells are `multiblock` walls.
//!
//! The cube forms from 26 casings (`create:andesite_casing`), and each part drops one back. It
//! is held together by its blocks alone: there is nothing to save.

use crate::create_kinetics;
use mod_api::{
    BlockMetadata, BlockUpdateFlags, Direction, FLUIDS, FluidResource, Host, HostBlockStates, ITEMS,
    ItemResource, LevelHost, LevelRef,
    Overanswered, Registrar, ResourceHandler, ServerHost, StorageSlot, TransactionContext,
    TransactionError,
};
use std::cell::Cell;

pub const IO_BLOCK: &str = "createoreexcavation:io_block";
pub const MULTIBLOCK: &str = "createoreexcavation:multiblock";
pub const KINETIC_INPUT: &str = "createoreexcavation:kinetic_input";
pub const CASING: &str = "create:andesite_casing";

/// What one cell of the cube is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Wall,
    Io,
    Kinetic,
}

impl Role {
    pub fn block(self) -> &'static str {
        match self {
            Role::Wall => MULTIBLOCK,
            Role::Io => IO_BLOCK,
            Role::Kinetic => KINETIC_INPUT,
        }
    }
}

pub fn is_part(block_id: &str) -> bool {
    matches!(block_id, MULTIBLOCK | IO_BLOCK | KINETIC_INPUT)
}

pub fn offset(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The 26 cells around `centre` with their roles, for a machine facing `facing`.
pub fn layout(centre: [i32; 3], facing: Direction) -> Vec<([i32; 3], Role)> {
    let io = add(centre, offset(Direction::Up));
    let back = offset(create_kinetics::opposite(facing));
    let kinetic = add(centre, back);
    let mut cells = Vec::with_capacity(26);
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                if (dx, dy, dz) == (0, 0, 0) {
                    continue;
                }
                let pos = add(centre, [dx, dy, dz]);
                let role = if pos == io {
                    Role::Io
                } else if pos == kinetic {
                    Role::Kinetic
                } else {
                    Role::Wall
                };
                cells.push((pos, role));
            }
        }
    }
    cells
}

/// The machine under an `io_block` at `io`.
pub fn controller_below(io: [i32; 3]) -> [i32; 3] {
    add(io, offset(Direction::Down))
}

/// Whether two positions are within one block of each other on every axis: a part of a cube is
/// this near its centre.
pub fn within_one(a: [i32; 3], b: [i32; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1)
}

fn is_controller(id: &str) -> bool {
    id == crate::DRILLING_MACHINE || id == crate::EXTRACTOR
}

pub fn block_id_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    level
        .block_state(host, pos)
        .and_then(|s| s.block().id(host).map(str::to_owned))
}

fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Direction> {
    let state = level.block_state(host, pos)?;
    let facts = host.block_states();
    state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .and_then(create_kinetics::parse_direction)
}

fn set_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], id: &str) -> bool {
    let Some(key) = host.block_key(id) else {
        return false;
    };
    let Ok(state) = host.block_states().default_state(key) else {
        return false;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    level.set_block(host, pos, state, flags) == Ok(true)
}

/// Whether the cube around the machine at `centre` is formed. `broken` is a cell about to be
/// removed, which is taken as already gone.
pub fn is_formed(
    host: &dyn Host,
    level: LevelRef,
    centre: [i32; 3],
    broken: Option<[i32; 3]>,
) -> bool {
    let Some(facing) = facing_at(host, level, centre) else {
        return false;
    };
    layout(centre, facing).into_iter().all(|(pos, role)| {
        Some(pos) == broken || block_id_at(host, level, pos).as_deref() == Some(role.block())
    })
}

/// Forms the cube around the machine at `centre` out of its 26 casings. The reason, as a lang
/// key, if it cannot.
pub fn form(host: &mut dyn ServerHost, level: LevelRef, centre: [i32; 3]) -> Result<(), &'static str> {
    let facing = facing_at(&*host, level, centre).ok_or("createoreexcavation.sunrise.multiblock_no_facing")?;
    let cells = layout(centre, facing);
    for (pos, _) in &cells {
        if block_id_at(&*host, level, *pos).as_deref() != Some(CASING) {
            return Err("createoreexcavation.sunrise.multiblock_incomplete");
        }
    }
    for (pos, role) in cells {
        set_block(host, level, pos, role.block());
    }
    Ok(())
}

/// Takes the cube around the machine at `centre` back to casings, except `broken`, which is
/// being removed anyway.
pub fn unform(host: &mut dyn ServerHost, level: LevelRef, centre: [i32; 3], broken: Option<[i32; 3]>) {
    let Some(facing) = facing_at(&*host, level, centre) else {
        return;
    };
    for (pos, _) in layout(centre, facing) {
        if Some(pos) != broken
            && block_id_at(&*host, level, pos).as_deref().is_some_and(is_part)
        {
            set_block(host, level, pos, CASING);
        }
    }
}

/// A block of the cube, or the machine, is being broken: the rest of its cube comes apart.
pub fn broken(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block_id: &str) {
    if is_controller(block_id) {
        if is_formed(&*host, level, pos, None) {
            unform(host, level, pos, None);
        }
        return;
    }
    if !is_part(block_id) {
        return;
    }
    if let Some(centre) = centre_of(&*host, level, pos, Some(pos)) {
        unform(host, level, centre, Some(pos));
    }
}

/// The machine in the middle of the formed cube that the part at `pos` is in. `broken` as for
/// [`is_formed`].
pub fn centre_of(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    broken: Option<[i32; 3]>,
) -> Option<[i32; 3]> {
    (0..27)
        .map(|i| add(pos, [i / 9 - 1, i / 3 % 3 - 1, i % 3 - 1]))
        .filter(|centre| *centre != pos)
        .find(|centre| {
            block_id_at(host, level, *centre).as_deref().is_some_and(is_controller)
                && is_formed(host, level, *centre, broken)
        })
}

thread_local! {
    static DEPTH: Cell<u8> = const { Cell::new(0) };
}

/// Hands a capability on to the machine under an `io_block`.
macro_rules! forwarding {
    ($name:ident, $resource:ty, $key:expr) => {
        struct $name {
            level: LevelRef,
            target: [i32; 3],
        }

        impl $name {
            fn resolve<R>(
                &self,
                host: &mut dyn ServerHost,
                f: impl FnOnce(&mut dyn ServerHost, &mod_api::Capability<dyn ResourceHandler<$resource>>) -> R,
                default: R,
            ) -> R {
                let depth = DEPTH.get();
                if depth >= 4 {
                    return default;
                }
                DEPTH.set(depth + 1);
                let out = match self.level.capability(host, &$key, self.target, None) {
                    Some(cap) => f(host, &cap),
                    None => default,
                };
                DEPTH.set(depth);
                out
            }
        }

        impl ResourceHandler<$resource> for $name {
            fn size(&self, host: &mut dyn ServerHost) -> usize {
                self.resolve(host, |h, cap| cap.size(h), 0)
            }
            fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<$resource> {
                self.resolve(host, |h, cap| cap.resource(h, index), None)
            }
            fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
                self.resolve(host, |h, cap| cap.amount(h, index), 0)
            }
            fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&$resource>) -> u32 {
                self.resolve(host, |h, cap| cap.capacity(h, index, resource), 0)
            }
            fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &$resource) -> bool {
                self.resolve(host, |h, cap| cap.is_valid(h, index, resource), false)
            }
            fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
                self.resolve(host, |h, cap| cap.backing(h, index), None)
            }
            fn insert_at(
                &self,
                host: &mut dyn ServerHost,
                tx: &TransactionContext,
                index: usize,
                resource: &$resource,
                amount: u32,
            ) -> Result<u32, TransactionError<Overanswered>> {
                if !host.transaction_matches(Some(tx)) {
                    return Err(TransactionError::InvalidContext);
                }
                self.resolve(host, |h, cap| cap.insert_at(h, tx, index, resource, amount), Ok(0))
            }
            fn extract_at(
                &self,
                host: &mut dyn ServerHost,
                tx: &TransactionContext,
                index: usize,
                resource: &$resource,
                amount: u32,
            ) -> Result<u32, TransactionError<Overanswered>> {
                if !host.transaction_matches(Some(tx)) {
                    return Err(TransactionError::InvalidContext);
                }
                self.resolve(host, |h, cap| cap.extract_at(h, tx, index, resource, amount), Ok(0))
            }
        }
    };
}

forwarding!(ForwardItems, ItemResource, ITEMS);
forwarding!(ForwardFluids, FluidResource, FLUIDS);

/// The `io_block`'s items and fluids are the machine's under it.
pub fn register(r: &mut dyn Registrar) {
    let io = r.block_key(IO_BLOCK);
    r.block_capability(&ITEMS, &io, |level: &dyn LevelHost, side, _state, _be, offer| {
        let _ = level;
        let target = controller_below(side.pos);
        let at = side.level;
        offer.offer(|| Box::new(ForwardItems { level: at, target }));
    });
    r.block_capability(&FLUIDS, &io, |level: &dyn LevelHost, side, _state, _be, offer| {
        let _ = level;
        let target = controller_below(side.pos);
        let at = side.level;
        offer.offer(|| Box::new(ForwardFluids { level: at, target }));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cube_has_26_cells_with_one_io_and_one_shaft_input() {
        for facing in [Direction::North, Direction::East, Direction::South, Direction::West] {
            let cells = layout([10, 64, -3], facing);
            assert_eq!(cells.len(), 26);
            assert!(cells.iter().all(|(p, _)| within_one(*p, [10, 64, -3]) && *p != [10, 64, -3]));
            assert_eq!(cells.iter().filter(|(_, r)| *r == Role::Io).count(), 1);
            assert_eq!(cells.iter().filter(|(_, r)| *r == Role::Kinetic).count(), 1);
            let mut seen: Vec<_> = cells.iter().map(|(p, _)| *p).collect();
            seen.sort_unstable();
            seen.dedup();
            assert_eq!(seen.len(), 26);
        }
    }

    #[test]
    fn the_shaft_input_is_behind_the_machine_on_its_axis() {
        let cells = layout([0, 0, 0], Direction::North);
        let kinetic = cells.iter().find(|(_, r)| *r == Role::Kinetic).unwrap().0;
        assert_eq!(kinetic, [0, 0, 1]);
        let cells = layout([0, 0, 0], Direction::East);
        let kinetic = cells.iter().find(|(_, r)| *r == Role::Kinetic).unwrap().0;
        assert_eq!(kinetic, [-1, 0, 0]);
    }

    #[test]
    fn the_io_block_is_over_the_machine_and_finds_it() {
        let cells = layout([5, 70, 5], Direction::South);
        let io = cells.iter().find(|(_, r)| *r == Role::Io).unwrap().0;
        assert_eq!(io, [5, 71, 5]);
        assert_eq!(controller_below(io), [5, 70, 5]);
    }

    #[test]
    fn only_the_three_part_blocks_are_parts() {
        assert!(is_part(MULTIBLOCK) && is_part(IO_BLOCK) && is_part(KINETIC_INPUT));
        assert!(!is_part(CASING) && !is_part(crate::DRILLING_MACHINE));
        assert_eq!(Role::Wall.block(), MULTIBLOCK);
    }
}
