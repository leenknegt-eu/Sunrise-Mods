//! Squeezing a cloth filter: right-click in the air with a full filter in the main hand and what
//! catches its liquid in the offhand.
//!
//! Upstream's `ClothFilterInteraction` with its default `filter_interactions`.

use crate::{convert, util};
use mod_api::{
    Flow, Hand, InteractionResult, ItemClick, LivingRef, RightClickItemEvent, ServerHost,
    SoundSource,
};

/// One `filter_item|offhand_item|filter_result|container_result` entry.
pub struct Squeeze {
    pub filter: &'static str,
    /// The item needed in the offhand; `None` needs it empty.
    pub offhand: Option<&'static str>,
    /// What the filter becomes, in the main hand.
    pub filter_result: &'static str,
    /// What the offhand gets.
    pub made: &'static str,
}

pub const SQUEEZES: &[Squeeze] = &[
    Squeeze {
        filter: "createfood:cloth_filter_egg",
        offhand: Some("minecraft:glass_bottle"),
        filter_result: "createfood:cloth_filter_egg_yolk",
        made: "createfood:egg_whites_bottle",
    },
    Squeeze {
        filter: "createfood:cloth_filter_egg_yolk",
        offhand: None,
        filter_result: "createfood:cloth_filter",
        made: "createfood:egg_yolk",
    },
    Squeeze {
        filter: "createfood:cloth_filter_cacao_mass",
        offhand: Some("minecraft:bucket"),
        filter_result: "createfood:cloth_filter_pressed_cocoa",
        made: "createfood:cacao_butter_bucket",
    },
    Squeeze {
        filter: "createfood:cloth_filter_pressed_cocoa",
        offhand: None,
        filter_result: "createfood:cloth_filter",
        made: "createfood:pressed_cocoa",
    },
];

/// The squeeze for these hands.
pub fn squeeze(main: &str, offhand: Option<&str>) -> Option<&'static Squeeze> {
    SQUEEZES
        .iter()
        .find(|entry| entry.filter == main && entry.offhand == offhand)
}

fn squeezed(host: &mut dyn ServerHost, click: &ItemClick<'_>) -> bool {
    if click.hand != Hand::Main {
        return false;
    }
    let Some(player) = host.player(click.player) else {
        return false;
    };
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    let off = convert::in_offhand(&*host, player);
    let Some(main) = util::item_id(host, click.stack) else {
        return false;
    };
    let off_id = off.as_ref().and_then(|off| util::item_id(host, off));
    if off.is_some() != off_id.is_some() {
        return false;
    }
    let Some(entry) = squeeze(&main, off_id.as_deref()) else {
        return false;
    };
    let (Some(filter), Some(made)) = (
        util::stack_of(host, entry.filter_result, 1),
        util::stack_of(host, entry.made, 1),
    ) else {
        return false;
    };
    let consumes = util::consumes_item(player.game_mode(&*host));
    let living = LivingRef::new(player.entity());
    for (hand, held, result) in [
        (Hand::Main, Some(click.stack), filter),
        (Hand::Off, off.as_ref(), made),
    ] {
        if consumes && let Some(held) = held {
            util::shrink_hand(host, player, hand, held, 1);
        }
        let empty = held.is_none_or(|held| consumes && held.count() <= 1);
        if !(empty && living.set_hand_item(host, hand, Some(result.clone())) == Ok(true)) {
            util::give(host, player, result);
        }
    }
    let at = player.entity().position(host).unwrap_or([0.0; 3]);
    let sound = "minecraft:block.honey_block.place";
    level.play_sound(host, sound, at, SoundSource::Players, 1.0, 1.0, None);
    true
}

/// The hook answer: cancel the click when a filter was squeezed.
pub fn on_right_click(host: &mut dyn ServerHost, event: &mut RightClickItemEvent<'_>) -> Flow {
    if !squeezed(host, event.click) {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_filter_is_squeezed_with_its_own_container_only() {
        let made = |main, off| squeeze(main, off).map(|entry| (entry.filter_result, entry.made));
        assert_eq!(
            made("createfood:cloth_filter_egg", Some("minecraft:glass_bottle")),
            Some(("createfood:cloth_filter_egg_yolk", "createfood:egg_whites_bottle"))
        );
        assert_eq!(made("createfood:cloth_filter_egg", None), None);
        assert_eq!(made("createfood:cloth_filter_egg", Some("minecraft:bucket")), None);
        // The solids need the offhand free.
        assert_eq!(
            made("createfood:cloth_filter_pressed_cocoa", None),
            Some(("createfood:cloth_filter", "createfood:pressed_cocoa"))
        );
        assert_eq!(
            made("createfood:cloth_filter_pressed_cocoa", Some("minecraft:bucket")),
            None
        );
    }

    #[test]
    fn every_filter_item_is_declared() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/data/createfood/sunrise");
        let declared = |id: &str| {
            id.strip_prefix("createfood:").is_none_or(|path| {
                // A bucket comes with its fluid.
                let file = match path.strip_suffix("_bucket") {
                    Some(fluid) => format!("{root}/fluid/{fluid}.json"),
                    None => format!("{root}/item/{path}.json"),
                };
                std::path::Path::new(&file).exists()
            })
        };
        for entry in SQUEEZES {
            for id in [entry.filter, entry.filter_result, entry.made] {
                assert!(declared(id), "{id}");
            }
        }
    }
}
