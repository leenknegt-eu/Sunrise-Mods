//! Create: Trading Floor native mod for Sunrise, compatible with `create-sunrise`.
//!
//! One block, `trading_depot`: a depot holding a villager's payments and results that
//! trades for a villager working at the workstation behind it, and whose item slots
//! Create's logistics reach as the block's item handler.

mod depot;
mod engine;
mod placement;

use mod_api::{
    self, BuildCreativeModeTabContentsEvent, CreativeTabPlacement, CreativeTabVisibility, Flow,
    Hooks, Host, HostSide, Identifier, ItemStack,
};

/// Create's base tab, where the depot sits.
const CREATE_TAB: &str = "create:base";
const DEPOT: &str = "trading_floor:trading_depot";
const ANCHOR: &str = "create:depot";

#[derive(Default)]
struct TradingFloor;

#[mod_api::sunrise_mod]
impl Hooks for TradingFloor {
    fn register(&self, r: &mut dyn mod_api::Registrar, _cx: &mod_api::RegistrationContext) {
        depot::register(r);
    }

    /// `TradingDepotBlock.updateEntityAfterFallOn`: a dropped item on the depot goes into it.
    fn entity_tick_pre(&self, host: HostSide, event: &mut mod_api::EntityTickPreEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else {
            return Flow::Continue;
        };
        if event.kind != "minecraft:item" {
            return Flow::Continue;
        }
        if let Some(entity) = host.entity(event.entity) {
            depot::take_landed_item(host, event.dimension, entity);
        }
        Flow::Continue
    }

    /// `CreateCreativeModeTabMixin` / `TFTabInsertions`: the depot right after Create's.
    fn build_creative_mode_tab_contents(
        &self,
        host: HostSide,
        event: &mut BuildCreativeModeTabContentsEvent<'_>,
    ) {
        if event.tab != CREATE_TAB {
            return;
        }
        let host: &dyn Host = match &host {
            HostSide::Server(host) => &**host,
            HostSide::Client(host) => &**host,
        };
        let stack = |id: &str| -> Option<ItemStack> {
            let id = Identifier::parse(id).ok()?;
            ItemStack::new(host.item_key(&id)?, 1)
        };
        let (Some(stack), Some(anchor)) = (stack(DEPOT), stack(ANCHOR)) else {
            return;
        };
        let _ = event.output.insert(
            CreativeTabPlacement::After(anchor),
            stack,
            CreativeTabVisibility::Both,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("trading_floor", Box::new(TradingFloor))]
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
