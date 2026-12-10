//! Create: Food native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream registers over a thousand food items, their placed forms (plates,
//! bowls, bottles, cakes, pies, pizzas), storage blocks and fluids. This port
//! declares that content in `data/createfood/sunrise/` and implements the block
//! behaviour Java did in `src/`:
//!
//! - [`display`]: food on plates, bowls and bottles, and the empty containers.
//! - [`bite`]: cakes, pies, pizzas, cheese and gyro meat.
//! - [`candle`]: candle cakes on plain cakes.
//!
//! Content that needs a game feature the SDK lacks is listed in the README.

mod bite;
mod candle;
mod conditions;
mod content;
mod content_data;
mod display;
mod empty;
mod generic;
mod handcraft;
mod placement;
mod registry_ids;
mod remainders;
mod storage;
mod storage_items;
mod tooltip;
mod tooltips_data;
mod util;

use mod_api::{
    self, ClientHost, Hooks, Identifier, ItemTooltipEvent, PackPosition, PackRegistration,
    PackSource, PackType, Text,
};

#[derive(Default)]
struct CreateFood;

#[mod_api::sunrise_mod]
impl Hooks for CreateFood {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        content::register(r);
    }

    /// `ItemTooltips`: the compat and ingredient lines.
    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        tooltip::append(host, event);
    }

    /// `HandcraftInteraction`: two items in the hands craft as the crafting grid would.
    fn right_click_item(
        &self,
        host: mod_api::HostSide,
        event: &mut mod_api::RightClickItemEvent<'_>,
    ) -> mod_api::Flow {
        let mod_api::HostSide::Server(host) = host else {
            return mod_api::Flow::Continue;
        };
        handcraft::on_right_click(host, event)
    }

    /// A broken storage block keeps its contents on the dropped item.
    fn block_drops(
        &self,
        level: &dyn mod_api::LevelHost,
        event: &mut mod_api::BlockDropsEvent<'_>,
    ) -> mod_api::Flow {
        storage_items::keep_contents_on_drop(level, event);
        mod_api::Flow::Continue
    }

    /// A hidden, always-active data pack disabling the upstream jar's recipes
    /// outside its namespace: the jar reads them in an older loader's form,
    /// and a mod may not ship files in another mod's namespace itself. The
    /// applicable ones are re-declared converted under this mod's namespace.
    fn add_pack_finders(
        &self,
        _context: &mut dyn mod_api::PackDiscoveryContext,
        event: &mut mod_api::AddPackFindersEvent<'_>,
    ) {
        if event.packs.pack_type() != PackType::ServerData {
            return;
        }
        let Ok(location) = Identifier::parse("createfood:data/createfood/datapacks/jar_overrides")
        else {
            return;
        };
        let mut pack = PackRegistration::new(
            location,
            PackType::ServerData,
            Text::literal("Create: Food jar recipe overrides"),
        );
        pack.source = PackSource::BuiltIn;
        pack.always_active = true;
        pack.position = PackPosition::Top;
        pack.hidden = true;
        let _ = event.packs.add_pack_finders(pack);
    }
}
