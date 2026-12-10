//! The string light cord patterning recipe, a port of upstream
//! `StringLightCordRecipe`: one string light cord plus any dyes makes a cord
//! whose `LIGHT_PATTERN` is the dyes' colours, in grid order.
//!
//! Upstream stores the pattern in its own `LIGHT_PATTERN` data component. This
//! port has no custom component registry, so the pattern rides in vanilla's
//! `minecraft:custom_data` component under the same `LightPattern` key.

use mod_api::{
    CraftingGrid, CraftingRecipeKind, CraftingRemainders, ItemKey, ItemStack, LoopContext, Tag,
};

/// The sixteen vanilla dye item ids, in `DyeColor` order.
pub const DYE_ITEMS: [&str; 16] = [
    "minecraft:white_dye",
    "minecraft:orange_dye",
    "minecraft:magenta_dye",
    "minecraft:light_blue_dye",
    "minecraft:yellow_dye",
    "minecraft:lime_dye",
    "minecraft:pink_dye",
    "minecraft:gray_dye",
    "minecraft:light_gray_dye",
    "minecraft:cyan_dye",
    "minecraft:purple_dye",
    "minecraft:blue_dye",
    "minecraft:brown_dye",
    "minecraft:green_dye",
    "minecraft:red_dye",
    "minecraft:black_dye",
];

/// `DyeColor`'s name for a dye item id, `red_dye` giving `red`.
pub fn dye_color(item_id: &str) -> Option<&'static str> {
    let index = DYE_ITEMS.iter().position(|id| *id == item_id)?;
    Some(DYE_COLORS[index])
}

const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// The recipe's decoded JSON: upstream keeps only the crafting category.
#[derive(Clone, Debug, Default)]
pub struct StringLightCordValue;

/// The recipe kind, holding the item keys resolved at registration.
pub struct StringLightCordRecipe {
    pub cord: ItemKey,
    pub dyes: Vec<ItemKey>,
}

impl StringLightCordRecipe {
    fn is_cord(&self, stack: &ItemStack) -> bool {
        stack.item() == self.cord
    }

    fn dye_index(&self, stack: &ItemStack) -> Option<usize> {
        self.dyes.iter().position(|key| *key == stack.item())
    }
}

impl CraftingRecipeKind for StringLightCordRecipe {
    type Value = StringLightCordValue;

    fn decode(&self, _json: &str) -> Result<Self::Value, String> {
        Ok(StringLightCordValue)
    }

    fn write(&self, _value: &Self::Value) -> Result<String, String> {
        Ok("{\"category\":\"misc\"}".to_string())
    }

    /// `StringLightCordRecipe.matches`: exactly one cord, everything else a
    /// dye or empty.
    fn matches(
        &self,
        _context: &dyn LoopContext,
        _value: &Self::Value,
        grid: CraftingGrid,
    ) -> bool {
        let mut has_cord = false;
        for stack in grid.cells.into_iter().flatten() {
            if self.is_cord(&stack) {
                if has_cord {
                    return false;
                }
                has_cord = true;
            } else if self.dye_index(&stack).is_none() {
                return false;
            }
        }
        has_cord
    }

    /// `StringLightCordRecipe.assemble`: the cord with the dyes' pattern.
    fn assemble(
        &self,
        _context: &dyn LoopContext,
        _value: &Self::Value,
        grid: CraftingGrid,
    ) -> Option<ItemStack> {
        let mut result = None;
        let mut colors = Vec::new();
        for stack in grid.cells.into_iter().flatten() {
            if self.is_cord(&stack) {
                result = Some(stack);
            } else if let Some(index) = self.dye_index(&stack) {
                colors.push(Tag::String(DYE_COLORS[index].into()));
            }
        }
        let mut result = result?;
        result.set_count(1).ok()?;
        if !colors.is_empty() {
            let pattern = Tag::compound([("LightPattern", Tag::List(colors))]);
            let patch = mod_api::Compound::from([(
                "minecraft:custom_data".into(),
                pattern,
            )]);
            result.apply_components(&patch).ok()?;
        }
        Some(result)
    }

    fn remaining_items(
        &self,
        _context: &dyn CraftingRemainders,
        _value: &Self::Value,
        _grid: CraftingGrid,
    ) -> Option<Vec<Option<ItemStack>>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dye_colors_are_named_by_their_item() {
        assert_eq!(dye_color("minecraft:red_dye"), Some("red"));
        assert_eq!(dye_color("minecraft:light_blue_dye"), Some("light_blue"));
        assert_eq!(dye_color("minecraft:iron_ingot"), None);
    }

    #[test]
    fn every_dye_has_a_distinct_color() {
        let mut colors: Vec<&str> = DYE_ITEMS.iter().filter_map(|id| dye_color(id)).collect();
        colors.sort_unstable();
        colors.dedup();
        assert_eq!(colors.len(), 16);
    }
}
