//! Create: Prismatic Shine native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Glass and illumination casings, their encased shafts and cogwheels, and glass metal
//! scaffolding. The casings are plain decorative blocks; the encased kinetic blocks act as
//! Create's own encased forms; a casing clicked on a Create shaft or cogwheel encases it.

mod content;
mod encasing;
mod kinetics;
mod placement;
mod scaffolding;

use mod_api::{self, Flow, Hooks, HostSide, Registrar, RegistrationContext, RightClickBlockEvent};

#[derive(Default)]
struct PrismaticShine;

#[mod_api::sunrise_mod]
impl Hooks for PrismaticShine {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        placement::register(r);
        kinetics::register(r);
        scaffolding::register(r);
    }

    /// `EncasableBlock.tryEncase` with this mod's casings: Create's own encasing knows only
    /// its andesite and brass casings, so the mod's variants are added here.
    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        encasing::right_click(host, event)
    }
}
