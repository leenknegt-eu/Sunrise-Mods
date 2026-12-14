//! What the Mechanical Cutter cuts: a Farmer's Delight cutting-board recipe's chance results
//! (`CuttingBoardRecipe.rollResults`), rolled and merged as upstream does.

use mod_api::ItemStack;
use mod_api::serde_json::Value;

/// One result of a cutting-board recipe: the stack (its own count), its chance, and how many
/// of its item one stack holds.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultEntry {
    pub stack: ItemStack,
    pub chance: f32,
    pub max_stack: u32,
}

/// A cutting-board recipe the cutter can run: its results, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BoardRecipe {
    pub results: Vec<ResultEntry>,
}

/// `ChanceResult.rollOutput` at Fortune 0 and no entity: each unit of the result survives
/// while `next_float() <= chance`, and every unit draws.
pub fn roll_count(count: u32, chance: f32, next_float: &mut impl FnMut() -> f32) -> u32 {
    (0..count).filter(|_| next_float() <= chance).count() as u32
}

/// Merges `rolled` into `stacks` as upstream does: stacks of the same item and components
/// merge up to `max_stack` (`ItemStack.isSameItemSameComponents`, `getMaxStackSize`), and what
/// does not fit becomes another stack.
pub fn merge(stacks: &mut Vec<ItemStack>, rolled: ItemStack, max_stack: u32) {
    let mut stack = rolled;
    for previous in stacks.iter_mut() {
        if stack.count() == 0 {
            return;
        }
        if !stack.is_stackable_with(previous) {
            continue;
        }
        let room = max_stack.saturating_sub(previous.count());
        let moved = room.min(stack.count());
        if moved == 0 || previous.grow(moved).is_err() {
            continue;
        }
        stack = match stack.shrink(moved) {
            Some(rest) => rest,
            None => return,
        };
    }
    if stack.count() > 0 {
        stacks.push(stack);
    }
}

impl BoardRecipe {
    /// `CuttingBoardRecipe.rollResults(random, 0, null)`: every result rolled, the survivors
    /// merged as upstream merges them. `next_float` is the level's random stream.
    pub fn roll(&self, next_float: &mut impl FnMut() -> f32) -> Vec<ItemStack> {
        let mut out = Vec::new();
        for result in &self.results {
            let kept = roll_count(result.stack.count(), result.chance, next_float);
            if kept == 0 {
                continue;
            }
            let mut stack = result.stack.clone();
            if stack.set_count(kept).is_err() {
                continue;
            }
            merge(&mut out, stack, result.max_stack);
        }
        out
    }
}

/// The `chance` of a result JSON, read as Java reads it (1.0 when unset).
pub fn chance(json: &Value) -> f32 {
    json["chance"].as_f64().unwrap_or(1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;
    use mod_api::{Identifier, Tag};

    fn host(items: &[&str]) -> FakeHost {
        let mut host = FakeHost::new();
        let ids = items
            .iter()
            .map(|id| Identifier::parse(id).unwrap())
            .collect::<Vec<_>>();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    /// Draws `values` in order, then repeats the last.
    fn draws(values: &[f32]) -> impl FnMut() -> f32 + '_ {
        let mut i = 0;
        move || {
            let v = values.get(i).copied().unwrap_or(0.0);
            i += 1;
            v
        }
    }

    #[test]
    fn a_unit_survives_when_the_draw_is_at_most_its_chance() {
        let mut draw = draws(&[0.4, 0.6, 0.5, 0.51]);
        assert_eq!(roll_count(4, 0.5, &mut draw), 2);
        // Every unit draws, even past a failure.
        let mut count = 0;
        roll_count(3, 1.0, &mut || {
            count += 1;
            0.99
        });
        assert_eq!(count, 3);
        assert_eq!(roll_count(5, 0.0, &mut draws(&[1.0; 5])), 0);
        assert_eq!(roll_count(0, 1.0, &mut || panic!("no unit to draw")), 0);
    }

    #[test]
    fn rolled_results_merge_up_to_the_stack_limit() {
        let mut host = host(&["test:meal", "test:plate"]);
        host.registries
            .item_component("test:plate", "minecraft:max_stack_size", Tag::Int(1));
        let mut stacks = Vec::new();
        merge(&mut stacks, stack(&host, "test:meal", 1), 64);
        merge(&mut stacks, stack(&host, "test:meal", 1), 64);
        assert_eq!(stacks.len(), 1);
        assert_eq!(stacks[0].count(), 2);
        // A single-item stack limit never merges.
        merge(&mut stacks, stack(&host, "test:plate", 1), 1);
        merge(&mut stacks, stack(&host, "test:plate", 1), 1);
        assert_eq!(stacks.len(), 3);
        // Past the limit the rest becomes another stack, and a later roll fills it.
        merge(&mut stacks, stack(&host, "test:meal", 63), 64);
        assert_eq!(stacks.len(), 4);
        assert_eq!((stacks[0].count(), stacks[3].count()), (64, 1));
        merge(&mut stacks, stack(&host, "test:meal", 2), 64);
        assert_eq!(stacks.len(), 4);
        assert_eq!((stacks[0].count(), stacks[3].count()), (64, 3));
    }

    #[test]
    fn a_recipe_rolls_its_results_in_order() {
        let host = host(&["test:meal"]);
        let recipe = BoardRecipe {
            results: vec![
                ResultEntry {
                    stack: stack(&host, "test:meal", 2),
                    chance: 0.5,
                    max_stack: 64,
                },
                ResultEntry {
                    stack: stack(&host, "test:meal", 1),
                    chance: 1.0,
                    max_stack: 64,
                },
            ],
        };
        // First unit 0.2 kept, second 0.7 lost; then the certain one.
        let out = recipe.roll(&mut draws(&[0.2, 0.7, 0.9]));
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].count(), 2);
    }

    #[test]
    fn a_result_with_no_survivors_rolls_nothing() {
        let host = host(&["test:meal"]);
        let recipe = BoardRecipe {
            results: vec![ResultEntry {
                stack: stack(&host, "test:meal", 1),
                chance: 0.0,
                max_stack: 64,
            }],
        };
        assert!(recipe.roll(&mut draws(&[0.5])).is_empty());
    }

    #[test]
    fn the_chance_defaults_to_one() {
        assert_eq!(chance(&mod_api::serde_json::json!({})), 1.0);
        assert_eq!(chance(&mod_api::serde_json::json!({"chance": 0.25})), 0.25);
    }
}
