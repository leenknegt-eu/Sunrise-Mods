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
//! - [`convert`]: working on placed food, dipping in bowls and basins, cutting on plates, by the
//!   recipes in [`recipes`].
//! - [`filter`]: squeezing cloth filters.
//! - [`large_bowl`]: the fluid in a large bowl.
//!
//! Content that needs a game feature the SDK lacks is listed in the README.

mod bite;
mod candle;
mod conditions;
mod content;
mod content_data;
mod convert;
mod display;
mod empty;
mod filter;
mod generic;
mod handcraft;
mod large_bowl;
mod placement;
mod recipes;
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

    /// The recipes the interactions work by. The integrated client's own notice is skipped: it
    /// sees fewer recipes than the server it shares this table with.
    fn tags_updated(
        &self,
        context: &dyn mod_api::ReloadContext,
        event: &mut mod_api::TagsUpdatedEvent,
    ) {
        if event.cause.should_update_static_data() {
            recipes::reload(context);
        }
    }

    /// Working on placed food and plates, and dipping in Create's basin.
    fn use_item_on_block(
        &self,
        host: mod_api::HostSide,
        event: &mut mod_api::UseItemOnBlockEvent<'_>,
    ) -> mod_api::Flow {
        convert::use_item_on_block(host, event)
    }

    /// A thrown egg leaves its shell where it breaks.
    fn projectile_impact(
        &self,
        host: &mut dyn mod_api::ServerHost,
        event: &mut mod_api::ProjectileImpactEvent<'_>,
    ) -> mod_api::Flow {
        if event.kind == "minecraft:egg"
            && let Some(level) = host.level(event.dimension)
            && let Some(shell) = util::stack_of(host, "createfood:eggshell", 1)
        {
            let [x, y, z] = event.at;
            let _ = level.spawn_item(host, x, y, z, shell, 10);
        }
        mod_api::Flow::Continue
    }

    /// `ClothFilterInteraction`, then `HandcraftInteraction`: two items in the hands craft as the
    /// crafting grid would.
    fn right_click_item(
        &self,
        host: mod_api::HostSide,
        event: &mut mod_api::RightClickItemEvent<'_>,
    ) -> mod_api::Flow {
        let mod_api::HostSide::Server(host) = host else {
            return mod_api::Flow::Continue;
        };
        match filter::on_right_click(host, event) {
            mod_api::Flow::Continue => handcraft::on_right_click(host, event),
            done => done,
        }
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

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createfood", Box::new(super::CreateFood))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
