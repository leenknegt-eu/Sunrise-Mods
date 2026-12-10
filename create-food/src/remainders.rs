//! Crafting remainders: what a vanilla item leaves when crafting (or burning)
//! consumes it.
//!
//! Upstream's `crafting_remainders` config defaults give an eggshell for an
//! egg and a bowl for the three stews, through NeoForge's
//! `IItemExtension.getCraftingRemainder`. The same hook is asked for crafting,
//! furnace fuel and brewing.

use mod_api::{CraftingRemainderEvent, Host, ItemPart, Registrar};

/// The remainders the default config adds, in upstream's order.
pub const REMAINDERS: &[(&str, &str)] = &[
    ("minecraft:egg", "createfood:eggshell"),
    ("minecraft:mushroom_stew", "minecraft:bowl"),
    ("minecraft:rabbit_stew", "minecraft:bowl"),
    ("minecraft:beetroot_soup", "minecraft:bowl"),
];

/// One item's remainder.
pub struct RemainderPart {
    pub remainder: &'static str,
}

/// Registers the remainders on the vanilla items that take them.
pub fn register(r: &mut dyn Registrar) {
    for (item, remainder) in REMAINDERS {
        let key = r.item_key(item);
        r.item_part(key, RemainderPart { remainder });
    }
}

#[mod_api::sunrise_part]
impl ItemPart for RemainderPart {
    fn crafting_remainder(&self, host: &dyn Host, event: &mut CraftingRemainderEvent<'_>) {
        if let Some(stack) = crate::util::stack_of(host, self.remainder, 1) {
            *event.remainder = Some(stack);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_item_is_configured_once_and_every_remainder_is_declared() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/data/createfood/sunrise");
        let mut seen = std::collections::HashSet::new();
        for (item, remainder) in REMAINDERS {
            assert!(seen.insert(*item), "{item} is listed twice");
            if let Some(path) = remainder.strip_prefix("createfood:") {
                assert!(
                    std::path::Path::new(&format!("{root}/item/{path}.json")).exists(),
                    "{remainder} is not declared"
                );
            }
        }
    }
}
