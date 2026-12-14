//! Item behaviours the upstream items have in code (`CRItems`, `content/*`).

use mod_api::*;

/// `CompostTeaBottleItem`: using the bottle on a growable block grows it as bone meal does,
/// then spends the bottle and leaves a glass bottle. Upstream also puts the item on a
/// 20-tick cooldown; the mod API has no item cooldown, so it is spent at once.
pub struct CompostTeaBottle;

#[crate::engine::part]
impl ItemPart for CompostTeaBottle {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(host.dimension())?;
        // The host applies bone meal as a dispenser does and answers whether anything
        // grew. Upstream spends the bottle for any valid target, even when the success
        // roll fails; with no validity query, this spends it only on growth.
        if !level.bone_meal(host, event.pos) {
            return None;
        }
        if let Some(player) = host.player(event.player)
            && player.is_creative(&*host) != Some(true)
            && let Some(living) = host.living(player.entity())
            && let Some(Some(held)) =
                living.with_hand_item(&*host, event.hand, |stack| stack.project())
        {
            let _ = living.set_hand_item(host, event.hand, held.shrink(1));
            let glass = Identifier::parse("minecraft:glass_bottle")
                .ok()
                .and_then(|id| host.item_key(&id))
                .and_then(|key| ItemStack::new(key, 1));
            if let Some(glass) = glass {
                let _ = player.give_stack(host, glass);
            }
        }
        Some(InteractionResult::Success)
    }
}

/// `NoPlaceBucketItem`: the bio gas bucket never places its fluid, though an empty bucket
/// can still pick it up. Its upstream override is `emptyContents` returning false, which
/// both the on-block and the in-air use reach.
pub struct NoPlaceBucket;

impl NoPlaceBucket {
    /// What both uses answer: the interaction fails, and no fluid is placed.
    fn answer() -> Option<InteractionResult> {
        Some(InteractionResult::Fail)
    }
}

#[crate::engine::part]
impl ItemPart for NoPlaceBucket {
    fn use_item(
        &self,
        _host: HostSide<'_>,
        _event: &mut UseItemEvent<'_>,
    ) -> Option<InteractionResult> {
        Self::answer()
    }

    fn use_on(
        &self,
        _host: HostSide<'_>,
        _event: &mut UseOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Self::answer()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bio_gas_bucket_never_places_its_fluid() {
        assert_eq!(NoPlaceBucket::answer(), Some(InteractionResult::Fail));
    }
}
