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

use mod_api::{
    self, Flow, Hooks, HostSide, Identifier, PackPosition, PackRegistration, PackSource, PackType,
    Registrar, RegistrationContext, RightClickBlockEvent, Text,
};

#[derive(Default)]
struct PrismaticShine;

#[mod_api::sunrise_mod]
impl Hooks for PrismaticShine {
    /// A hidden, always-active data pack adding the casings to `create:casing` and the
    /// scaffolding to `create:wrench_pickup`: a mod may not ship files in Create's namespace
    /// itself.
    fn add_pack_finders(
        &self,
        _context: &mut dyn mod_api::PackDiscoveryContext,
        event: &mut mod_api::AddPackFindersEvent<'_>,
    ) {
        if event.packs.pack_type() != PackType::ServerData {
            return;
        }
        let Ok(location) = Identifier::parse(
            "createprism:data/createprism/datapacks/casing_and_scaffolding",
        ) else {
            return;
        };
        let mut pack = PackRegistration::new(
            location,
            PackType::ServerData,
            Text::literal("Casings and scaffolding as Create casings and wrench-pickup blocks"),
        );
        pack.source = PackSource::BuiltIn;
        pack.always_active = true;
        pack.position = PackPosition::Top;
        pack.hidden = true;
        let _ = event.packs.add_pack_finders(pack);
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
