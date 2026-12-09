//! Effect foods: the tooltip line upstream's `EffectFoodItem` adds.
//!
//! The effects themselves are data: each item's `minecraft:consumable`
//! `on_consume_effects` applies them. Only the tooltip is code.

use mod_api::{ClientHost, ItemPart, Text, TooltipEvent};

/// One ported effect food: its item path, the effect id, and its duration in
/// ticks and amplifier, as upstream's `FoodProperties` holds them.
pub const EFFECT_FOODS: [(&str, &str, i32, i32); 6] = [
    ("sweet_berries_jam_roll", "minecraft:regeneration", 30, 1),
    ("glow_berries_jam_roll", "minecraft:glowing", 200, 0),
    ("nectar_glazed_berries", "minecraft:speed", 600, 1),
    ("nectar_apple", "minecraft:speed", 600, 1),
    ("sweet_berries_jam_waffle", "minecraft:regeneration", 30, 1),
    ("glow_berries_jam_waffle", "minecraft:glowing", 300, 0),
];

/// A duration in ticks as vanilla writes it, `m:ss`.
pub fn duration_text(ticks: i32) -> String {
    let seconds = (ticks.max(0) as u32) / 20;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// The tooltip text of one effect: its translated name, amplifier and duration.
pub fn effect_text(effect: &str, duration: i32, amplifier: i32) -> Text {
    let key = format!("effect.{}", effect.replace(':', "."));
    let mut text = Text::translate(key, Vec::new());
    if amplifier > 0 {
        text = text.append(Text::literal(format!(" {}", roman(amplifier + 1))));
    }
    if duration > 20 {
        text = text.append(Text::literal(format!(" ({})", duration_text(duration))));
    }
    text
}

/// Roman numerals as vanilla names potion levels, I to X.
fn roman(level: i32) -> &'static str {
    match level {
        1 => "I",
        2 => "II",
        3 => "III",
        4 => "IV",
        5 => "V",
        6 => "VI",
        7 => "VII",
        8 => "VIII",
        9 => "IX",
        _ => "X",
    }
}

/// The tooltip part of one effect food.
pub struct EffectFoodPart {
    /// The effect's registry id.
    pub effect: &'static str,
    /// Duration in ticks.
    pub duration: i32,
    /// Effect amplifier, 0 for level I.
    pub amplifier: i32,
}

#[mod_api::sunrise_part]
impl ItemPart for EffectFoodPart {
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let line = effect_text(self.effect, self.duration, self.amplifier);
        let _ = event.lines.push((line, u32::MAX));
    }
}

/// Registers a tooltip part for each effect food.
pub fn register(r: &mut dyn mod_api::Registrar) {
    for (item, effect, duration, amplifier) in EFFECT_FOODS {
        let key = r.item_key(&format!("create_factory:{item}"));
        r.item_part(
            key,
            EffectFoodPart {
                effect,
                duration,
                amplifier,
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_written_as_minutes_and_seconds() {
        assert_eq!(duration_text(0), "0:00");
        assert_eq!(duration_text(20), "0:01");
        assert_eq!(duration_text(30), "0:01");
        assert_eq!(duration_text(600), "0:30");
        assert_eq!(duration_text(1300), "1:05");
    }

    #[test]
    fn levels_are_roman_and_effects_name_their_registry() {
        assert_eq!(roman(1), "I");
        assert_eq!(roman(2), "II");
        assert_eq!(roman(10), "X");
        let line = format!("{:?}", effect_text("minecraft:speed", 600, 1));
        assert!(line.contains("effect.minecraft.speed"), "{line}");
        assert!(line.contains("II"), "{line}");
        assert!(line.contains("(0:30)"), "{line}");
        let short = format!("{:?}", effect_text("minecraft:glowing", 10, 0));
        assert!(short.contains("effect.minecraft.glowing"), "{short}");
        assert!(!short.contains("(0:"), "{short}");
    }
}
