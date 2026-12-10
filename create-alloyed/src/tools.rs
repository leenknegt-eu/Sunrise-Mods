//! Steel Shears: a ShearsItem in everything but name.
//!
//! Upstream mixins replace the game's `instanceof ShearsItem` checks with
//! "or the stack is steel shears", so steel shears shear a mob, a beehive, a
//! pumpkin, cobwebs and leaves, a tripwire, a mob's armour and a plant's tip.
//! Sunrise asks a stack's abilities for those instead, which an item part can
//! answer.

use mod_api::{CanPerformActionEvent, ItemPart, Registrar};

pub const SHEARS: &str = "alloyed:steel_shears";

/// The shears abilities the game asks (`ItemAbilities.ability`).
const SHEARS_ABILITIES: [&str; 6] = [
    "shears_harvest",
    "shears_carve",
    "shears_dig",
    "shears_disarm",
    "shears_remove_armor",
    "shears_trim",
];

pub fn register(r: &mut dyn Registrar) {
    let key = r.item_key(SHEARS);
    r.item_part(key, SteelShears);
}

/// Whether `ability` is one shears perform.
pub fn shears_ability(ability: &str) -> bool {
    SHEARS_ABILITIES.contains(&ability)
}

struct SteelShears;

#[mod_api::sunrise_part]
impl ItemPart for SteelShears {
    fn can_perform_action(
        &self,
        _context: &mod_api::ItemAbilityContext<'_>,
        event: &mut CanPerformActionEvent<'_>,
    ) {
        if shears_ability(event.ability) {
            event.can_perform = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_shears_abilities_are_answered() {
        assert!(shears_ability("shears_harvest"));
        assert!(shears_ability("shears_trim"));
        assert!(!shears_ability("shield_block"));
        assert!(!shears_ability("fishing_rod_cast"));
        assert!(!shears_ability(""));
    }
}
