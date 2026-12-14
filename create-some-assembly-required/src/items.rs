//! The sandwich and spread items (J/common/item/sandwich/SandwichItem.java, and the
//! client colour handler in SomeAssemblyRequiredClient.java).

use crate::blocks;
use crate::contents;
use crate::ids;
use crate::ingredients;
use crate::names;
use mod_api::*;
use std::sync::{LazyLock, Mutex};

pub fn register(registrar: &mut dyn Registrar) {
    let sandwich = registrar.item_key(ids::SANDWICH_ITEM);
    registrar.item_part(sandwich, SandwichItemPart);
    let spread = registrar.item_key(ids::SPREAD);
    registrar.item_part(spread, SpreadItemPart);
    let keys = KEYS.get_or_init(|| std::sync::Mutex::new(Vec::new()));
    if let Ok(mut keys) = keys.lock() {
        keys.push((ids::SANDWICH_ITEM.to_owned(), sandwich));
        keys.push((
            ids::SANDWICHING_STATION.to_owned(),
            registrar.item_key(ids::SANDWICHING_STATION),
        ));
        for id in OWN_ITEMS {
            keys.push(((*id).to_owned(), registrar.item_key(id)));
        }
    }
}

/// Every item the mod declares itself, in creative order (all but spread and sandwich).
pub const OWN_ITEMS: &[&str] = &[
    ids::BREAD_SLICE,
    ids::TOASTED_BREAD_SLICE,
    ids::RAW_BURGER_BUN,
    ids::BURGER_BUN,
    ids::BURGER_BUN_BOTTOM,
    ids::BURGER_BUN_TOP,
    ids::APPLE_SLICES,
    ids::GOLDEN_APPLE_SLICES,
    ids::ENCHANTED_GOLDEN_APPLE_SLICES,
    ids::CHOPPED_CARROT,
    ids::CHOPPED_GOLDEN_CARROT,
    ids::CHOPPED_BEETROOT,
    ids::TOMATO_SLICES,
    ids::SLICED_ONION,
];

static KEYS: std::sync::OnceLock<std::sync::Mutex<Vec<(String, ItemKey)>>> =
    std::sync::OnceLock::new();

/// The key of one of the mod's items, kept from registration.
pub fn key(id: &str) -> Option<ItemKey> {
    let keys = KEYS.get()?.lock().ok()?;
    keys.iter()
        .find(|(name, _)| name == id)
        .map(|(_, key)| *key)
}

/// The mod's own creative tab contents: its items and two example sandwiches, as
/// `ModItems.fillCreativeTab` fills them (minus the spread and the plain sandwich).
pub fn build_creative(tab: &str, output: &mut dyn CreativeTabOutput) {
    if tab == "minecraft:functional_blocks" {
        if let Some(key) = key(ids::SANDWICHING_STATION)
            && let Some(stack) = ItemStack::new(key, 1)
        {
            let _ = output.insert(
                CreativeTabPlacement::Last,
                stack,
                CreativeTabVisibility::Both,
            );
        }
        return;
    }
    for id in OWN_ITEMS {
        if let Some(key) = key(id)
            && let Some(stack) = ItemStack::new(key, 1)
        {
            let _ = output.insert(
                CreativeTabPlacement::Last,
                stack,
                CreativeTabVisibility::Both,
            );
        }
    }
    // Farmer's Delight's BLT and burger, the sandwiches upstream's tab shows.
    for layers in [
        vec![
            ids::BREAD_SLICE,
            ids::TOMATO_SLICES,
            "farmersdelight:cabbage_leaf",
            "farmersdelight:cooked_bacon",
            ids::BREAD_SLICE,
        ],
        vec![
            ids::BURGER_BUN_BOTTOM,
            "farmersdelight:beef_patty",
            "farmersdelight:cabbage_leaf",
            ids::TOMATO_SLICES,
            ids::SLICED_ONION,
            ids::BURGER_BUN_TOP,
        ],
    ] {
        let Some(key) = key(ids::SANDWICH_ITEM) else {
            continue;
        };
        let Some(mut stack) = ItemStack::new(key, 1) else {
            continue;
        };
        let _ = stack.set_components(Compound::from_iter([(
            ids::SANDWICH_CONTENTS.into(),
            Tag::List(layer_tags(&layers)),
        )]));
        let _ = output.insert(
            CreativeTabPlacement::Last,
            stack,
            CreativeTabVisibility::Both,
        );
    }
}

/// Layers as saved item NBT, for a stack built without a host.
pub fn layer_tags(layers: &[&str]) -> Vec<Tag> {
    layers
        .iter()
        .map(|id| {
            Tag::Compound(Compound::from_iter([
                ("id".into(), Tag::String((*id).into())),
                ("count".into(), Tag::Int(1)),
            ]))
        })
        .collect()
}

/// Uses whose final tick already ran the ingredient behaviours, by entity id;
/// `living_entity_use_item_finish` consumes the mark.
static BEHAVIOURS_APPLIED: LazyLock<Mutex<std::collections::HashSet<i32>>> =
    LazyLock::new(|| Mutex::new(std::collections::HashSet::new()));

fn mark_applied(entity: i32) {
    if let Ok(mut set) = BEHAVIOURS_APPLIED.lock() {
        set.insert(entity);
    }
}

/// Whether the behaviours ran on the final use tick, removing the mark.
pub fn take_applied(entity: i32) -> bool {
    BEHAVIOURS_APPLIED
        .lock()
        .map(|mut set| set.remove(&entity))
        .unwrap_or(false)
}

pub struct SandwichItemPart;

#[mod_api::sunrise_part]
impl ItemPart for SandwichItemPart {
    /// `SandwichItem.getName`: the name of the layers, unless the stack is custom-named (the
    /// game does not ask a part then).
    fn item_name(&self, _context: &dyn LoopContext, event: &mut ItemNameEvent<'_>) {
        let layers = event
            .stack
            .get(&contents::ContentsComponent)
            .unwrap_or_default();
        // Upstream falls back to the plain name when no item is in the bread tag.
        *event.name = Some(
            if layers.is_empty() || !crate::tags::tag_has_members(ids::SANDWICH_BREAD) {
                Text::translate(names::translation_key(&["base", "sandwich"]), vec![])
            } else {
                names::sandwich_display_name(&crate::tags::item_in_tag, &layers)
            },
        );
    }

    /// `SandwichItem.appendHoverText`: the ingredient list (client config), then the food
    /// effects, as FD's `addFoodEffectTooltip` lists them.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let layers = contents::layers(event.stack);
        if crate::config::values().list_items_in_tooltip {
            let mut groups: Vec<(Text, usize)> = Vec::new();
            for layer in &layers {
                let hover = names::hover_name(layer);
                let full = ingredients::full_name_of(&layer.id(), hover);
                match groups.iter_mut().find(|(name, _)| *name == full) {
                    Some((_, count)) => *count += 1,
                    None => groups.push((full, 1)),
                }
            }
            for (name, count) in groups {
                let line = if count > 1 {
                    Text::translate(
                        format!("{}.tooltip.ingredient_count", ids::NAMESPACE),
                        vec![name, Text::literal(count.to_string())],
                    )
                } else {
                    name
                };
                let _ = event.lines.push((line, GREY));
            }
        }
        let food = crate::foods::of_layers(host, &layers);
        if !food.effects.is_empty() {
            if crate::config::values().list_items_in_tooltip {
                let _ = event.lines.push((Text::literal(""), KEEP));
            }
            for effect in &food.effects {
                let _ = event.lines.push((effect_line(&effect.effect), KEEP));
            }
        }
    }

    /// `SandwichItem.placeBlock`: a sandwich item only places its block while sneaking or
    /// above a sandwiching station.
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let entity = host.entity(event.player_entity_id as u32)?;
        let player = host.living(entity)?.player(&*host)?;
        let level = player.level(&*host)?;
        let sneaking = entity.is_shift_key_down(&*host) == Some(true);
        if sneaking {
            return None;
        }
        // The position the block would go to: the clicked block if it is replaceable,
        // else the clicked face's neighbour.
        let clicked = level.block_state(&*host, event.pos);
        let replaceable = clicked
            .and_then(|state| host.block_states().replaceable(state))
            .unwrap_or(false);
        let destination = if replaceable {
            event.pos
        } else {
            match event.face {
                [0, 1, 0] => [event.pos[0], event.pos[1] + 1, event.pos[2]],
                [0, -1, 0] => [event.pos[0], event.pos[1] - 1, event.pos[2]],
                [1, 0, 0] => [event.pos[0] + 1, event.pos[1], event.pos[2]],
                [-1, 0, 0] => [event.pos[0] - 1, event.pos[1], event.pos[2]],
                [0, 0, 1] => [event.pos[0], event.pos[1], event.pos[2] + 1],
                _ => [event.pos[0], event.pos[1], event.pos[2] - 1],
            }
        };
        if !blocks::station_at(
            &*host,
            level,
            [destination[0], destination[1] - 1, destination[2]],
        ) {
            return Some(InteractionResult::Fail);
        }
        None
    }

    /// The last tick of a use: the ingredient behaviours run before the game applies the
    /// food, as upstream's `finishUsingItem` runs them before `super.finishUsingItem`.
    fn on_use_tick(&self, host: HostSide<'_>, event: &mut OnUseTickEvent<'_>) {
        if event.remaining != 1 {
            return;
        }
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(entity) = event.entity else {
            return;
        };
        let Some(entity_ref) = host.entity(entity as u32) else {
            return;
        };
        let Some(living) = host.living(entity_ref) else {
            return;
        };
        crate::behaviors::apply_eaten(host, event.stack, living);
        mark_applied(entity);
    }

    /// A use that ends without a finish leaves no mark behind.
    fn on_stop_using(&self, host: HostSide, event: &mut OnStopUsingEvent<'_>) {
        let _ = host;
        if let Some(entity) = event.entity
            && let Ok(mut set) = BEHAVIOURS_APPLIED.lock()
        {
            set.remove(&entity);
        }
    }
}

/// A tooltip line for one effect instance, as `TextUtils.addFoodEffectTooltip` builds it.
fn effect_line(effect: &Compound) -> Text {
    let id = match effect.get(&"id".into()) {
        Some(Tag::String(id)) => id.to_string_lossy(),
        _ => String::new(),
    };
    let (namespace, path) = id.split_once(':').unwrap_or(("minecraft", id.as_str()));
    let mut text = Text::translate(format!("effect.{namespace}.{path}"), vec![]);
    let amplifier = match effect.get(&"amplifier".into()) {
        Some(Tag::Int(amplifier)) => *amplifier,
        _ => 0,
    };
    if amplifier > 0 {
        text = Text::translate(
            "potion.withAmplifier",
            vec![
                text,
                Text::translate(format!("potion.potency.{amplifier}"), vec![]),
            ],
        );
    }
    let duration = match effect.get(&"duration".into()) {
        Some(Tag::Int(duration)) => *duration,
        _ => 0,
    };
    if duration > 20 {
        text = Text::translate(
            "potion.withDuration",
            vec![text, Text::literal(format_duration(duration))],
        );
    }
    text
}

/// `StringUtil.formatTickDuration` at 20 ticks per second: `mm:ss`, `hh:mm:ss` past an hour.
pub fn format_duration(ticks: i32) -> String {
    let seconds = ticks / 20;
    let (hours, minutes, secs) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours:02}:{minutes:02}:{secs:02}")
    } else {
        format!("{minutes:02}:{secs:02}")
    }
}

const KEEP: u32 = u32::MAX;
const GREY: u32 = 0xFFAA_AAAA;

pub struct SpreadItemPart;

#[mod_api::sunrise_part]
impl ItemPart for SpreadItemPart {
    /// The spread's tint: its `someassemblyrequired:spread_color` component.
    fn held_item_tint(
        &self,
        _host: &dyn ClientHost,
        event: &mut HeldItemTintEvent<'_>,
    ) -> Option<u32> {
        spread_color(
            event
                .stack
                .components()?
                .as_nbt()
                .get(&ids::SPREAD_COLOR.into())?,
        )
    }
}

/// The colour codec of `ModDataComponents.SPREAD_COLOR`: a `#RRGGBB` or `#AARRGGBB` string
/// (a zero alpha becomes opaque), or a plain int.
pub fn spread_color(tag: &Tag) -> Option<u32> {
    match tag {
        Tag::Int(color) => Some(*color as u32),
        Tag::Long(color) => Some(*color as u32),
        Tag::String(text) => {
            let text = text.to_string_lossy();
            let hex = text.strip_prefix('#')?;
            if hex.len() != 6 && hex.len() != 8 {
                return None;
            }
            let value = u32::from_str_radix(hex, 16).ok()?;
            let value = if hex.len() == 6 {
                value | 0xFF00_0000
            } else {
                value
            };
            Some(if value & 0xFF00_0000 == 0 {
                value | 0xFF00_0000
            } else {
                value
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_mm_ss_and_hours_past_an_hour() {
        assert_eq!(format_duration(0), "00:00");
        assert_eq!(format_duration(20), "00:01");
        assert_eq!(format_duration(1200), "01:00");
        assert_eq!(format_duration(72_000), "01:00:00");
        assert_eq!(format_duration(72_000 + 61 * 20), "01:01:01");
    }

    #[test]
    fn an_effect_line_names_the_effect_its_level_and_duration() {
        let effect = Compound::from_iter([
            ("id".into(), Tag::String("minecraft:speed".into())),
            ("duration".into(), Tag::Int(200)),
            ("amplifier".into(), Tag::Int(1)),
        ]);
        let line = effect_line(&effect);
        // potion.withDuration wraps potion.withAmplifier(effect, potency), mm:ss
        assert!(format!("{line:?}").contains("potion.withDuration"));
    }

    #[test]
    fn a_short_effect_shows_no_duration() {
        let effect = Compound::from_iter([
            ("id".into(), Tag::String("minecraft:speed".into())),
            ("duration".into(), Tag::Int(20)),
        ]);
        let line = effect_line(&effect);
        assert!(!format!("{line:?}").contains("potion.withDuration"));
    }

    #[test]
    fn spread_colours_read_strings_and_ints() {
        assert_eq!(spread_color(&Tag::Int(-1)), Some(0xFFFF_FFFF));
        assert_eq!(
            spread_color(&Tag::String("#EEFDFF".into())),
            Some(0xFFEE_FDFF)
        );
        assert_eq!(
            spread_color(&Tag::String("#80FF0000".into())),
            Some(0x80FF_0000)
        );
        // A zero alpha is made opaque.
        assert_eq!(
            spread_color(&Tag::String("#00FF0000".into())),
            Some(0xFFFF_0000)
        );
        assert_eq!(spread_color(&Tag::String("#12345".into())), None);
        assert_eq!(spread_color(&Tag::String("EEFDFF".into())), None);
        assert_eq!(spread_color(&Tag::String("#GGGGGG".into())), None);
        assert_eq!(spread_color(&Tag::Float(1.0f32.to_bits())), None);
    }

    #[test]
    fn behaviour_marks_are_taken_once() {
        mark_applied(7);
        assert!(take_applied(7));
        assert!(!take_applied(7));
    }
}
