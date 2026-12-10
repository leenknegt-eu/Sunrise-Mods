//! Handcrafting: right-click in the air with two compatible items and craft
//! any vanilla two-slot crafting recipe.
//!
//! Upstream's `HandcraftInteraction`: main hand and offhand are offered as a
//! 2x1 `CraftingInput` to the crafting recipe manager (a 1x1 input only when
//! `allow_single_item` is on, which is off by default), the result must pass the
//! `filter`/`exclude` lists, and the ingredients are consumed with the recipe's
//! remainders handled. This port keeps the defaults: no single-item crafting,
//! an empty filter and upstream's default exclude list.

use mod_api::{
    Flow, Hand, HostTransaction, Identifier, InteractionResult, ItemClick, ItemStack,
    ParticleOptions, RecipeInput, RightClickItemEvent, ServerHost, SoundSource,
};
use std::sync::OnceLock;

/// The poof particle, resolved at registration.
static POOF: OnceLock<mod_api::ParticleKey> = OnceLock::new();

/// Resolves the particle once, from the content registration.
pub fn request_particles(r: &mut dyn mod_api::Registrar) {
    let _ = POOF.set(r.particle_key("minecraft:poof"));
}

/// The default `exclude` list: outputs that are never handcrafted.
pub const EXCLUDE: &[&str] = &[
    "item:createfood:egg_yolk",
    "tag:minecraft:enchantable/durability",
    "tag:minecraft:enchantable/vanishing",
    "tag:c:tools",
];

/// The main hand's selected slot and the offhand slot, by vanilla numbers.
pub const OFFHAND_SLOT: u32 = 40;

/// One entry of a filter list: `mod:<id>`, `item:<id>` or `tag:<id>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterEntry<'a> {
    Mod(&'a str),
    Item(&'a str),
    Tag(&'a str),
}

/// Parses one `mod:`/`item:`/`tag:` entry; anything else matches nothing.
pub fn parse_entry(entry: &str) -> Option<FilterEntry<'_>> {
    let (kind, id) = entry.split_once(':')?;
    match kind {
        "mod" => Some(FilterEntry::Mod(id)),
        "item" => Some(FilterEntry::Item(id)),
        "tag" => Some(FilterEntry::Tag(id)),
        _ => None,
    }
}

/// Whether an entry matches an item: its id, its namespace, or a tag it is in.
pub fn entry_matches(
    entry: &FilterEntry<'_>,
    item_id: &str,
    in_tag: impl Fn(&str) -> bool,
) -> bool {
    match entry {
        FilterEntry::Mod(namespace) => {
            item_id.split_once(':').is_some_and(|(ns, _)| ns == *namespace)
        }
        FilterEntry::Item(id) => item_id == *id,
        FilterEntry::Tag(tag) => in_tag(tag),
    }
}

/// `ConfigValues.isHandcraftingAllowed`: an empty filter allows all, and an
/// exclude entry always takes it back.
pub fn allowed(
    item_id: &str,
    in_tag: impl Fn(&str) -> bool,
    filter: &[&str],
    exclude: &[&str],
) -> bool {
    let matches = |entries: &[&str]| {
        entries.iter().any(|entry| {
            parse_entry(entry).is_some_and(|entry| entry_matches(&entry, item_id, &in_tag))
        })
    };
    if matches(exclude) {
        return false;
    }
    filter.is_empty() || matches(filter)
}

/// What the main-hand slot holds after a craft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainSlot {
    /// The ingredient, with this many left.
    Ingredient(u32),
    /// The recipe's remainder.
    Remainder,
    /// The craft's result.
    Result,
}

/// What the offhand slot holds after a craft.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OffSlot {
    /// The ingredient, with this many left.
    Ingredient(u32),
    /// The recipe's remainder.
    Remainder,
    /// Nothing.
    Empty,
}

/// The slot decisions of one craft, from counts alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decision {
    pub main: MainSlot,
    pub off: OffSlot,
    /// The result goes to the inventory instead of the main slot.
    pub give_result: bool,
    /// The main remainder goes to the inventory.
    pub give_main_remainder: bool,
    /// The off remainder goes to the inventory.
    pub give_off_remainder: bool,
}

/// Upstream's ordering: shrink both ingredients unless creative, keep a
/// remainder in a hand it emptied, put the result in the selected slot when
/// the main hand emptied, and give the rest.
pub fn decide(
    main: u32,
    off: u32,
    main_remainder: bool,
    off_remainder: bool,
    creative: bool,
) -> Decision {
    let (mut main, mut off) = (main, off);
    if !creative {
        main = main.saturating_sub(1);
        off = off.saturating_sub(1);
    }
    let mut main_slot = MainSlot::Ingredient(main);
    let mut give_main_remainder = false;
    let mut give_off_remainder = false;
    if !creative && main_remainder {
        if main == 0 {
            main_slot = MainSlot::Remainder;
        } else {
            give_main_remainder = true;
        }
    }
    let off_slot = if !creative && off_remainder && off == 0 {
        OffSlot::Remainder
    } else if off == 0 {
        OffSlot::Empty
    } else {
        if !creative && off_remainder {
            give_off_remainder = true;
        }
        OffSlot::Ingredient(off)
    };
    let give_result = !matches!(main_slot, MainSlot::Ingredient(0));
    if !give_result {
        main_slot = MainSlot::Result;
    }
    Decision {
        main: main_slot,
        off: off_slot,
        give_result,
        give_main_remainder,
        give_off_remainder,
    }
}

/// What a handcraft does to the two hands and what it hands over.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    /// The new main-hand stack in the selected slot.
    pub main: Option<ItemStack>,
    /// The new offhand stack.
    pub off: Option<ItemStack>,
    /// Stacks given to the inventory (the result first, then remainders).
    pub give: Vec<ItemStack>,
}

/// The stacks left after one craft, from [`decide`].
pub fn plan(
    main: &ItemStack,
    off: &ItemStack,
    result: ItemStack,
    remainders: [Option<ItemStack>; 2],
    creative: bool,
) -> Outcome {
    let decision = decide(
        main.count(),
        off.count(),
        remainders[0].is_some(),
        remainders[1].is_some(),
        creative,
    );
    let counted = |stack: &ItemStack, count: u32| -> Option<ItemStack> {
        if count == stack.count() {
            return Some(stack.clone());
        }
        let mut stack = stack.clone();
        stack.set_count(count).ok()?;
        Some(stack)
    };
    let main_out = match decision.main {
        MainSlot::Ingredient(count) => counted(main, count),
        MainSlot::Remainder => remainders[0].clone(),
        MainSlot::Result => Some(result.clone()),
    };
    let off_out = match decision.off {
        OffSlot::Ingredient(count) => counted(off, count),
        OffSlot::Remainder => remainders[1].clone(),
        OffSlot::Empty => None,
    };
    let mut give = Vec::new();
    if decision.give_result {
        give.push(result);
    }
    if decision.give_main_remainder {
        give.extend(remainders[0].clone());
    }
    if decision.give_off_remainder {
        give.extend(remainders[1].clone());
    }
    Outcome {
        main: main_out,
        off: off_out,
        give,
    }
}

/// Runs a handcraft for an air right-click. True when a recipe was crafted.
pub fn right_click(host: &mut dyn ServerHost, click: &ItemClick<'_>) -> bool {
    if click.hand != Hand::Main {
        return false;
    }
    let main = click.stack.clone();
    let Some(player) = host.player(click.player) else {
        return false;
    };
    let off = player
        .with_inventory(&*host, |view| view.get(OFFHAND_SLOT).and_then(|s| s.project()))
        .flatten();
    let Some(off) = off else {
        return false;
    };
    let Some(level) = host.level(click.dimension.key().id()) else {
        return false;
    };
    let Ok(kind) = Identifier::parse("minecraft:crafting") else {
        return false;
    };
    let input = RecipeInput::Crafting {
        width: 2,
        height: 1,
        slots: vec![Some(main.clone()), Some(off.clone())],
    };
    let Ok(Some(matched)) = level.recipe_for(&*host, &kind, &input) else {
        return false;
    };
    let in_tag = |tag: &str| crate::util::in_tag(host, &matched.output, tag);
    let Some(result_id) = matched.output.item().id(&*host) else {
        return false;
    };
    if !allowed(result_id, in_tag, &[], EXCLUDE) {
        return false;
    }
    let Some(creative) = player
        .game_mode(&*host)
        .map(|mode| mode == mod_api::GameMode::Creative)
    else {
        return false;
    };
    let remainders: [Option<ItemStack>; 2] = std::array::from_fn(|i| {
        matched
            .remainders
            .get(i)
            .cloned()
            .flatten()
    });
    let outcome = plan(&main, &off, matched.output, remainders, creative);
    let mut applied = true;
    let _ = host
        .transaction(|host, _tx| -> Result<(), ()> {
            let selected = player.selected_slot(host).ok_or(())? as u32;
            player
                .set_inventory_slot(host, selected, outcome.main)
                .map_err(|_| ())?;
            player
                .set_inventory_slot(host, OFFHAND_SLOT, outcome.off)
                .map_err(|_| ())?;
            Ok(())
        })
        .inspect_err(|_| applied = false);
    if !applied {
        return false;
    }
    for stack in outcome.give {
        let _ = player.give_stack(host, stack);
    }
    let at = player
        .entity()
        .position(host)
        .map(|[x, y, z]| [x, y + 1.0, z])
        .unwrap_or([0.0; 3]);
    level.play_sound(
        host,
        "minecraft:block.crafter.craft",
        at,
        SoundSource::Players,
        1.0,
        1.0,
        None,
    );
    if let Some(key) = POOF.get() {
        let poof = ParticleOptions::simple(*key);
        let _ = level.send_particles(host, &poof, None, at, [0.15; 3], 0.0, 5);
    }
    true
}

/// The hook answer: cancel the click when a craft happened.
pub fn on_right_click(host: &mut dyn ServerHost, event: &mut RightClickItemEvent<'_>) -> Flow {
    if right_click(host, event.click) {
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    } else {
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_entries_parse_by_kind() {
        assert_eq!(parse_entry("mod:createfood"), Some(FilterEntry::Mod("createfood")));
        assert_eq!(parse_entry("item:minecraft:egg"), Some(FilterEntry::Item("minecraft:egg")));
        assert_eq!(parse_entry("tag:c:tools"), Some(FilterEntry::Tag("c:tools")));
        assert_eq!(parse_entry("nonsense"), None);
        assert_eq!(parse_entry("other:x"), None);
    }

    #[test]
    fn entries_match_mods_items_and_tags() {
        let tagged = |tag: &str| tag == "c:tools";
        assert!(entry_matches(&FilterEntry::Mod("createfood"), "createfood:egg_yolk", tagged));
        assert!(!entry_matches(&FilterEntry::Mod("createfood"), "minecraft:egg", tagged));
        assert!(entry_matches(&FilterEntry::Item("minecraft:egg"), "minecraft:egg", tagged));
        assert!(entry_matches(&FilterEntry::Tag("c:tools"), "create:wrench", tagged));
        assert!(!entry_matches(&FilterEntry::Tag("c:foods"), "create:wrench", tagged));
    }

    #[test]
    fn an_empty_filter_allows_and_exclude_wins() {
        let no_tags = |_: &str| false;
        assert!(allowed("createfood:toast", no_tags, &[], &[]));
        assert!(allowed("createfood:toast", no_tags, &["mod:createfood"], &[]));
        assert!(!allowed("createfood:toast", no_tags, &["mod:create"], &[]));
        assert!(!allowed("createfood:egg_yolk", no_tags, &[], &EXCLUDE));
    }

    #[test]
    fn a_craft_consumes_both_ingredients() {
        let d = decide(2, 4, false, false, false);
        assert_eq!(d.main, MainSlot::Ingredient(1));
        assert_eq!(d.off, OffSlot::Ingredient(3));
        assert!(d.give_result);
    }

    #[test]
    fn the_last_ingredient_slot_takes_the_result() {
        let d = decide(1, 1, false, false, false);
        assert_eq!(d.main, MainSlot::Result);
        assert_eq!(d.off, OffSlot::Empty);
        assert!(!d.give_result);
    }

    #[test]
    fn remainders_keep_an_emptied_hand_and_go_to_give_otherwise() {
        // Main hand did not empty (2 -> 1): the bowl is handed over.
        let d = decide(2, 1, true, false, false);
        assert_eq!(d.main, MainSlot::Ingredient(1));
        assert!(d.give_main_remainder);
        // Main hand emptied: the bowl takes its place, and the result is given.
        let d = decide(1, 1, true, false, false);
        assert_eq!(d.main, MainSlot::Remainder);
        assert!(d.give_result);
        // Offhand emptied with a remainder: it keeps the remainder.
        let d = decide(2, 1, false, true, false);
        assert_eq!(d.off, OffSlot::Remainder);
        assert!(!d.give_off_remainder);
        // Offhand kept its ingredient: the remainder is handed over.
        let d = decide(2, 2, false, true, false);
        assert_eq!(d.off, OffSlot::Ingredient(1));
        assert!(d.give_off_remainder);
    }

    #[test]
    fn creative_keeps_both_ingredients_and_still_takes_the_result() {
        let d = decide(1, 1, false, false, true);
        assert_eq!(d.main, MainSlot::Ingredient(1));
        assert_eq!(d.off, OffSlot::Ingredient(1));
        assert!(d.give_result);
    }
}
