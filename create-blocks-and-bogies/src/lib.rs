//! Create: Blocks & Bogies native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The mod's 31 train bogie blocks, their shared block entity and its `BogeyData`,
//! and the rotation of the rotatable variants. What makes a bogie a bogie - style
//! selection, assembly onto a track, rendering - needs Create's bogey API
//! (`create::api` PR10) and is not ported; see the README.

pub mod bogie;
pub mod data;

use mod_api::{Hooks, Registrar, RegistrationContext};

#[derive(Default)]
struct BlocksAndBogies;

#[mod_api::sunrise_mod]
impl Hooks for BlocksAndBogies {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        bogie::register(r);
    }
}
