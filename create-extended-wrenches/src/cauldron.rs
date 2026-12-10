//! Cleaning a dyed wrench in a water cauldron.
//!
//! `ExtendedWrenches.initExtra` maps the wrench to vanilla's
//! `CauldronInteraction.DYED_ITEM`, whose 26.3 body is
//! `CauldronInteractions.dyedItemIteration`: with no dyed colour, pass; else remove the
//! colour from the held stack, award `minecraft:clean_armor`, lower the cauldron's fill level
//! and report success.

use mod_api::{
    BlockUpdateFlags, CauldronDecision, CauldronUse, Component, HostBlockStates, Interaction,
    ServerHost, Tag,
};

/// The `minecraft:dyed_color` component, as a typed descriptor.
struct DyedColor;

impl Component for DyedColor {
    type Value = u32;

    fn id(&self) -> &str {
        "minecraft:dyed_color"
    }

    fn decode(&self, value: &Tag) -> Option<u32> {
        match value {
            Tag::Int(rgb) => Some(*rgb as u32),
            _ => None,
        }
    }

    fn encode(&self, value: u32) -> Tag {
        Tag::Int(value as i32)
    }
}

/// Vanilla's `dyedItemIteration` for the extended wrench.
pub struct WrenchDye;

impl Interaction for WrenchDye {
    fn interact(&self, host: &mut dyn ServerHost, input: &CauldronUse) -> CauldronDecision {
        // `if (!itemInHand.has(DataComponents.DYED_COLOR)) return TRY_WITH_EMPTY_HAND;`
        if input.held.get(&DyedColor).is_none() {
            return CauldronDecision::Pass;
        }
        let mut cleaned = input.held.clone();
        cleaned.remove(&DyedColor);
        // `itemInHand.remove(...)` changes the live stack; write the cleaned one back.
        let Some(living) = host.living(input.player.entity()) else {
            return CauldronDecision::Pass;
        };
        if !matches!(
            living.set_hand_item(host, input.hand, Some(cleaned)),
            Ok(true)
        ) {
            return CauldronDecision::Pass;
        }
        crate::award_clean_armor(host, input.player);
        lower_fill_level(host, input);
        CauldronDecision::Success
    }
}

/// `LayeredCauldronBlock.lowerFillLevel`: one level less, the empty cauldron at zero.
fn lower_fill_level(host: &mut dyn ServerHost, input: &CauldronUse) {
    let Some(metadata) = host.block_states().metadata() else {
        return;
    };
    let level = input
        .state
        .property(&*metadata, "level")
        .ok()
        .flatten()
        .and_then(|level| level.parse::<u8>().ok())
        .unwrap_or(1);
    let next = if level <= 1 {
        metadata
            .key("minecraft:cauldron")
            .and_then(|key| metadata.default_state(key).ok())
    } else {
        input
            .state
            .with(&*metadata, "level", &(level - 1).to_string())
            .ok()
    };
    if let Some(state) = next {
        let _ = input.level.set_block(
            host,
            input.pos,
            state,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
    }
}
