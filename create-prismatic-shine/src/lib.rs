//! Create: Prismatic Shine native mod for Sunrise, compatible with `create-sunrise`.
//!
//! Glass and illumination casings, their encased shafts and cogwheels, and glass metal
//! scaffolding. The casings are plain decorative blocks; the encased kinetic blocks act as
//! Create's own encased forms; a casing clicked on a Create shaft or cogwheel encases it.

mod create_tags;
mod content;
mod encasing;
mod kinetics;
mod placement;
mod scaffolding;

use mod_api::{
    self, Flow, Hooks, HostSide,     Registrar, RegistrationContext, RightClickBlockEvent, };

#[derive(Default)]
struct PrismaticShine;

#[mod_api::sunrise_mod]
impl Hooks for PrismaticShine {
    /// The blocks and items the port adds to Create's tags.
    fn data_pack_files(
        &self,
        _host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::DataPackFilesEvent<'_>,
    ) {
        create_tags::contribute(event.files);
    }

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

#[cfg(test)]
mod registration_tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createprism", Box::new(PrismaticShine))]
    }

    /// The game refuses to start over a part attached to one block twice, which
    /// `cargo sunrise-mod check` does not see: a block entity part is its blocks' part too.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
