//! Thin `#[cfg(test)]`-safe wrapper around `create::api::kinetics` (PR1 reads + PR2 kinetic parts).
//!
//! Plain `cargo test --lib` builds a mod without linking the `create` native library (only
//! `cargo sunrise-mod` links it), so every call into `create::api::kinetics` lives behind
//! `#[cfg(not(test))]` here.
#![allow(dead_code)]

use mod_api::{ClientHost, Direction, LevelRef, ServerHost};

/// A kinetic network's load (`create::api::kinetics::Stress`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetworkStress {
    pub impact: f32,
    pub capacity: f32,
    pub overstressed: bool,
}

/// `create::api::kinetics::speed`: signed RPM at `pos` (0 while overstressed or frozen).
#[cfg(not(test))]
pub fn speed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::speed(host, level, pos)
}

#[cfg(test)]
pub fn speed(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// `create::api::kinetics::theoretical_speed`: signed RPM at `pos`, overstressed or not.
#[cfg(not(test))]
pub fn theoretical_speed(level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::theoretical_speed(level, pos)
}

#[cfg(test)]
pub fn theoretical_speed(_level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// `create::api::kinetics::face_speed`: signed RPM on `face` of the kinetic block at `pos`.
#[cfg(not(test))]
pub fn face_speed(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
) -> Option<f32> {
    create::api::kinetics::face_speed(host, level, pos, face)
}

#[cfg(test)]
pub fn face_speed(
    _host: &dyn ServerHost,
    _level: LevelRef,
    _pos: [i32; 3],
    _face: Direction,
) -> Option<f32> {
    None
}

/// `create::api::kinetics::stress`: the network's stress impact, capacity, and overstressed flag.
#[cfg(not(test))]
pub fn stress(level: LevelRef, pos: [i32; 3]) -> Option<NetworkStress> {
    create::api::kinetics::stress(level, pos).map(|s| NetworkStress {
        impact: s.applied,
        capacity: s.capacity,
        overstressed: s.overstressed,
    })
}

#[cfg(test)]
pub fn stress(_level: LevelRef, _pos: [i32; 3]) -> Option<NetworkStress> {
    None
}

/// `create::api::kinetics::refresh`: re-query a registered addon kinetic part at `pos`.
#[cfg(not(test))]
pub fn refresh(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    create::api::kinetics::refresh(host, level, pos)
}

#[cfg(test)]
pub fn refresh(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> bool {
    false
}

/// Client-side synced kinetic speed (`create::api::kinetics::client::speed`).
#[cfg(not(test))]
pub fn client_speed(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::client::speed(host, level, pos)
}

#[cfg(test)]
pub fn client_speed(_host: &dyn ClientHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// Client-side synced theoretical speed (`create::api::kinetics::client::theoretical_speed`).
#[cfg(not(test))]
pub fn client_theoretical_speed(
    host: &dyn ClientHost,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<f32> {
    create::api::kinetics::client::theoretical_speed(host, level, pos)
}

#[cfg(test)]
pub fn client_theoretical_speed(
    _host: &dyn ClientHost,
    _level: LevelRef,
    _pos: [i32; 3],
) -> Option<f32> {
    None
}

/// Client-side synced overstressed flag (`create::api::kinetics::client::overstressed`).
#[cfg(not(test))]
pub fn client_overstressed(host: &dyn ClientHost, level: LevelRef, pos: [i32; 3]) -> Option<bool> {
    create::api::kinetics::client::overstressed(host, level, pos)
}

#[cfg(test)]
pub fn client_overstressed(_host: &dyn ClientHost, _level: LevelRef, _pos: [i32; 3]) -> Option<bool> {
    None
}

/// The fastest turning shaft end among the six neighbours facing `pos`, in absolute RPM.
pub fn adjacent_face_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    let mut best = 0.0_f32;
    for (offset, facing_us) in [
        ([1, 0, 0], Direction::West),
        ([-1, 0, 0], Direction::East),
        ([0, 1, 0], Direction::Down),
        ([0, -1, 0], Direction::Up),
        ([0, 0, 1], Direction::North),
        ([0, 0, -1], Direction::South),
    ] {
        let nb = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
        if let Some(rpm) = face_speed(host, level, nb, facing_us) {
            best = best.max(rpm.abs());
        }
    }
    best
}

/// Absolute RPM at `pos` when `pos` itself is a kinetic part, falling back to `adjacent_face_rpm`
/// only if `pos` is not registered as a part. When `pos` IS a kinetic part (even overstressed at
/// 0 RPM), its own speed is authoritative!
pub fn own_or_adjacent_rpm(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    if let Some(rpm) = speed(host, level, pos) {
        rpm.abs()
    } else {
        adjacent_face_rpm(host, level, pos)
    }
}

/// Parse a `facing` blockstate property value into a `Direction`.
pub fn parse_direction(s: &str) -> Option<Direction> {
    match s {
        "down" => Some(Direction::Down),
        "up" => Some(Direction::Up),
        "north" => Some(Direction::North),
        "south" => Some(Direction::South),
        "west" => Some(Direction::West),
        "east" => Some(Direction::East),
        _ => None,
    }
}

/// Opposite of a `Direction`.
pub fn opposite(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

/// Parse an `axis` blockstate property value (`"x"`, `"y"`, `"z"`) into `create::api::kinetics::Axis`.
#[cfg(not(test))]
pub fn parse_axis(s: &str) -> Option<create::api::kinetics::Axis> {
    use create::api::kinetics::Axis;
    match s {
        "x" => Some(Axis::X),
        "y" => Some(Axis::Y),
        "z" => Some(Axis::Z),
        _ => None,
    }
}

/// Axis perpendicular to a horizontal facing (the horizontal axis of a mill/press shaft).
#[cfg(not(test))]
pub fn horizontal_perpendicular_axis(facing: &str) -> create::api::kinetics::Axis {
    use create::api::kinetics::Axis;
    match facing {
        "north" | "south" => Axis::X,
        _ => Axis::Z,
    }
}

/// Axis aligned with a facing direction.
#[cfg(not(test))]
pub fn axis_of_direction(d: Direction) -> create::api::kinetics::Axis {
    use create::api::kinetics::Axis;
    match d {
        Direction::East | Direction::West => Axis::X,
        Direction::Up | Direction::Down => Axis::Y,
        Direction::North | Direction::South => Axis::Z,
    }
}
