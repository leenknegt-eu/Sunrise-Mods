//! Thin `#[cfg(test)]`-safe wrappers around `create::api`, which plain `cargo test --lib`
//! does not link (only `cargo sunrise-mod` links the Create library).
#![allow(dead_code)]

use mod_api::{Compound, LevelRef, ServerHost};

/// `create::api::kinetics::speed`: signed RPM at `pos` (0 while overstressed or frozen).
#[cfg(not(test))]
pub fn speed(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::speed(host, level, pos)
}

#[cfg(test)]
pub fn speed(_host: &dyn ServerHost, _level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// `create::api::kinetics::theoretical_speed`: the speed the network drives `pos` at.
#[cfg(not(test))]
pub fn theoretical_speed(level: LevelRef, pos: [i32; 3]) -> Option<f32> {
    create::api::kinetics::theoretical_speed(level, pos)
}

#[cfg(test)]
pub fn theoretical_speed(_level: LevelRef, _pos: [i32; 3]) -> Option<f32> {
    None
}

/// `create::api::kinetics::synced_keys`: the block entity keys Create's clients read.
#[cfg(not(test))]
pub fn synced_keys(data: &Compound) -> Compound {
    create::api::kinetics::synced_keys(data)
}

#[cfg(test)]
pub fn synced_keys(_data: &Compound) -> Compound {
    Compound::new()
}

/// `create::api::wrench::is_wrench_stack`: Create's wrench or a wrench registered through
/// `create::api::wrench`.
#[cfg(not(test))]
pub fn is_wrench_stack(host: &dyn mod_api::Host, stack: &mod_api::ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
pub fn is_wrench_stack(host: &dyn mod_api::Host, stack: &mod_api::ItemStack) -> bool {
    stack.item().id(host) == Some("create:wrench")
}
