//! FD's special crafting recipes (`CustomRecipe` subclasses).
//!
//! `DoughRecipe` is ported as a [`CraftingRecipeKind`]: one wheat and one water bucket
//! make a wheat dough and the water bucket stays. `FoodServingRecipe` is not: its
//! `assemble` rebuilds the meal `ItemStack` from the pot item's NBT, and a crafting
//! callback's [`LoopContext`] cannot resolve an item id to a key (no `Host`), so it
//! stays an inert raw recipe for now (E-47).
use mod_api::*;

/// `DoughRecipe`: exactly one wheat and one water bucket.
pub struct Dough {
    pub wheat: ItemKey,
    pub water_buckets: TagKey<ItemKey>,
    pub result: ItemKey,
}

impl CraftingRecipeKind for Dough {
    type Value = ();

    fn decode(&self, _json: &str) -> Result<(), String> {
        Ok(())
    }

    fn write(&self, _: &()) -> Result<String, String> {
        Ok("{}".into())
    }

    fn matches(&self, context: &dyn LoopContext, _: &(), grid: CraftingGrid) -> bool {
        let mut wheat = false;
        let mut water = false;
        for stack in grid.cells.iter().flatten() {
            if stack.item() == self.wheat {
                if wheat {
                    return false;
                }
                wheat = true;
            } else if context.is_in_tag(stack.item(), self.water_buckets) == Some(true)
            {
                water = true;
            } else {
                return false;
            }
        }
        wheat && water
    }

    fn assemble(&self, _: &dyn LoopContext, _: &(), _: CraftingGrid) -> Option<ItemStack> {
        ItemStack::new(self.result, 1)
    }

    /// `getRemainingItems`: the water bucket stays; every other cell is empty.
    fn remaining_items(
        &self,
        context: &dyn CraftingRemainders,
        _: &(),
        grid: CraftingGrid,
    ) -> Option<Vec<Option<ItemStack>>> {
        Some(
            grid.cells
                .iter()
                .map(|cell| match cell {
                    Some(stack)
                        if context.is_in_tag(stack.item(), self.water_buckets)
                            == Some(true) =>
                    {
                        Some(stack.clone())
                    }
                    _ => None,
                })
                .collect(),
        )
    }
}
