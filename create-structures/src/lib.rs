//! Create: Structures for Sunrise: the jar's data alone, with no code. The jar's village buildings
//! are in a form 26.3 does not read; see the README.

use mod_api::Hooks;

#[derive(Default)]
struct CreateStructures;

#[mod_api::sunrise_mod]
impl Hooks for CreateStructures {}
