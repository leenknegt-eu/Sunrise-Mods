//! Frozen Block (`FrozenBlock`, `FrozenBlockEntity`, `FreezingRecipe`).
//!
//! A block that slowly freezes dropped items above it: each tick an item in the quarter block
//! above counts its `ratatouille:collecting_chillness` up to 50, then turns into the freezing
//! recipe's result with its count kept. Its random tick turns nearby water into ice unless a
//! torch stands within four blocks, and it sheds end-rod motes on a client.

use mod_api::*;
use std::sync::Arc;

use crate::components::CollectingChillness;
use crate::recipes::{Kind, RecipeTables};

pub const ID: &str = "ratatouille:frozen_block";

/// `FrozenBlockEntity.MAX_CHILLNESS`: the chillness at which an item freezes.
pub const MAX_CHILLNESS: i32 = 50;

/// How far the random tick scans around the block: `betweenClosed(pos - 4, pos + 4)`.
pub const REACH: i32 = 4;

/// Whether a random tick is stopped by a torch in reach (`FrozenBlock#randomTick`'s first
/// loop: any `minecraft:torch` within four blocks). `torch_at` answers for one offset.
pub fn near_torch(mut torch_at: impl FnMut([i32; 3]) -> bool) -> bool {
    for dx in -REACH..=REACH {
        for dy in -REACH..=REACH {
            for dz in -REACH..=REACH {
                if torch_at([dx, dy, dz]) {
                    return true;
                }
            }
        }
    }
    false
}

/// What one frozen-block tick does to a stack's chillness.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chill {
    /// It keeps collecting, at this chillness.
    Collecting(i32),
    /// It reached 50: the item becomes this result.
    Frozen(String),
}

/// One item's chillness after a tick: `None` when it is not a freezing input,
/// `Some(Collecting)` while it keeps collecting, `Some(Frozen)` at the cap.
pub fn chill(chillness: i32, result: Option<&str>) -> Option<Chill> {
    let result = result?;
    if chillness >= MAX_CHILLNESS {
        Some(Chill::Frozen(result.to_owned()))
    } else {
        Some(Chill::Collecting(chillness + 1))
    }
}

pub struct Frozen {
    pub recipes: Arc<RecipeTables>,
    pub end_rod: ParticleKey,
}

fn pos_of(pos: BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn at(pos: [i32; 3], dx: i32, dy: i32, dz: i32) -> [i32; 3] {
    [pos[0] + dx, pos[1] + dy, pos[2] + dz]
}

impl Frozen {
    /// The item's stack after one tick: `None` leaves it alone, `Some` is the stack to write.
    pub fn ticked(&self, host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
        ticked(&self.recipes, host, stack)
    }
}

/// One frozen-block tick on `stack`: `None` leaves it alone, `Some` is the stack to write.
/// The freezing recipe is the first whose item ingredient accepts the stack; a fully chilled
/// stack becomes its first item result with the input's count kept.
pub fn ticked(recipes: &RecipeTables, host: &dyn Host, stack: &ItemStack) -> Option<ItemStack> {
    recipes
        .with_one(Kind::Freezing, host, stack, |recipe| {
            let result = recipe.results.first()?.id.as_str();
            let chillness = stack.get(&CollectingChillness).unwrap_or(0);
            match chill(chillness, Some(result))? {
                Chill::Collecting(next) => {
                    let mut stack = stack.clone();
                    stack.set(&CollectingChillness, next).ok()?;
                    Some(stack)
                }
                Chill::Frozen(result) => {
                    let key = host.item_key(&Identifier::parse(&result).ok()?)?;
                    ItemStack::new(key, stack.count())
                }
            }
        })
        .flatten()
}

#[crate::engine::part]
impl BlockPart for Frozen {
    /// `FrozenBlock#animateTick`: one tick in five, an end-rod mote at a random point inside
    /// the block with a tiny gaussian drift.
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        if event.random.next_int_bound(5) != 0 {
            return;
        }
        // VecHelper.offsetRandomly(Vec3.ZERO, rand, .75), then clampComponentWise(.55):
        // each component uniform in [-.75, .75], clamped, around the block's centre.
        let offset = |r: &mut dyn RandomSource| {
            ((r.next_float() - 0.5) * 2.0 * 0.75).clamp(-0.55, 0.55) as f64
        };
        let x = event.pos.x as f64 + 0.5 + offset(event.random);
        let y = event.pos.y as f64 + 0.5 + offset(event.random);
        let z = event.pos.z as f64 + 0.5 + offset(event.random);
        let vx = event.random.next_gaussian() * 0.005;
        let vy = event.random.next_gaussian() * 0.005;
        let vz = event.random.next_gaussian() * 0.005;
        let _ = host.add_particle(
            &ParticleOptions::simple(self.end_rod),
            [x, y, z],
            [vx, vy, vz],
        );
    }

    /// `FrozenBlock#randomTick`: a torch within four blocks stops it; otherwise the first
    /// water source found in the same volume becomes ice.
    fn random_tick(&self, level: &mut dyn LevelWriteHost, event: &mut RandomTickEvent) -> Flow {
        let pos = pos_of(event.pos);
        let is_torch = |level: &dyn LevelHost, offset: [i32; 3]| {
            level
                .block_state(at(pos, offset[0], offset[1], offset[2]))
                .and_then(|s| level.state_block(s))
                .is_some_and(|name| name == "minecraft:torch")
        };
        if near_torch(|offset| is_torch(level, offset)) {
            return Flow::Cancel;
        }
        for dx in -REACH..=REACH {
            for dy in -REACH..=REACH {
                for dz in -REACH..=REACH {
                    let target = at(pos, dx, dy, dz);
                    let Some(fluid) = level.fluid_state(target) else {
                        continue;
                    };
                    if fluid.is_empty() || !fluid.is_source() {
                        continue;
                    }
                    // `FluidState.is(Fluids.WATER)`: the fluid key of the water block state.
                    let water = level
                        .block_state_id("minecraft:water")
                        .and_then(|s| s.fluid_state(&level.block_states()))
                        .is_some_and(|w| w.fluid == fluid.fluid);
                    if !water {
                        continue;
                    }
                    if let Some(ice) = level.block_state_id("minecraft:ice") {
                        level.set_block(
                            target,
                            ice,
                            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                        );
                    }
                    return Flow::Cancel;
                }
            }
        }
        Flow::Cancel
    }
}

#[crate::engine::part]
impl BlockEntityPart for Frozen {
    /// `FrozenBlockEntity#tick`: every dropped item in the quarter block above is chilled,
    /// and a fully chilled one becomes the recipe's result, its count kept.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(pos) = event.subject.with_view(|view| view.position()) else {
            return;
        };
        let host = event.subject.host();
        let Some(level) = host.level(host.dimension()) else {
            return;
        };
        let min = [pos[0] as f64, pos[1] as f64 + 1.0, pos[2] as f64];
        let max = [
            pos[0] as f64 + 1.0,
            pos[1] as f64 + 1.25,
            pos[2] as f64 + 1.0,
        ];
        let mut found: Vec<(ItemEntityRef, ItemStack)> = Vec::new();
        {
            let read: &dyn Host = &*host;
            let mut visit = |entity: EntityRef| -> std::ops::ControlFlow<()> {
                let Some(item) = read.item_entity(entity) else {
                    return std::ops::ControlFlow::Continue(());
                };
                let Some(Some(stack)) = item.with_stack(read, |view| view.project()) else {
                    return std::ops::ControlFlow::Continue(());
                };
                if let Some(next) = self.ticked(read, &stack) {
                    found.push((item, next));
                }
                std::ops::ControlFlow::Continue(())
            };
            let _ = level.visit_entities_in(read, min, max, &mut visit);
        }
        for (item, stack) in found {
            let _ = item.set_stack(host, Some(stack));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipes::{Ingredient, ItemRef, ItemResult, Recipe};
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    /// The item table is process-wide and resolves once, so every test asks for the same set.
    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids: Vec<Identifier> = ["minecraft:packed_ice", "minecraft:blue_ice"]
            .iter()
            .map(|id| Identifier::parse(id).unwrap())
            .collect();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn tables() -> RecipeTables {
        let tables = RecipeTables::new();
        tables.publish(vec![Recipe {
            id: "create:jar/freezing/packed_ice".into(),
            kind: Kind::Freezing,
            ingredients: vec![Ingredient(vec![ItemRef::Item(
                "minecraft:packed_ice".into(),
            )])],
            fluid_ingredients: vec![],
            results: vec![ItemResult {
                id: "minecraft:blue_ice".into(),
                count: 1,
                chance: 1.0,
            }],
            fluid_results: vec![],
            processing_time: 0,
        }]);
        tables
    }

    fn packed_ice(host: &FakeHost, count: u32) -> ItemStack {
        let key = host
            .item_key(&Identifier::parse("minecraft:packed_ice").unwrap())
            .unwrap();
        ItemStack::new(key, count).unwrap()
    }

    #[test]
    fn a_stack_collects_chillness_then_freezes_keeping_its_count() {
        let host = host();
        let tables = tables();
        let mut stack = packed_ice(&host, 3);

        let next = ticked(&tables, &host, &stack).unwrap();
        assert_eq!(next.get(&CollectingChillness), Some(1));

        stack.set(&CollectingChillness, MAX_CHILLNESS - 1).unwrap();
        let next = ticked(&tables, &host, &stack).unwrap();
        assert_eq!(next.get(&CollectingChillness), Some(MAX_CHILLNESS));

        stack.set(&CollectingChillness, MAX_CHILLNESS).unwrap();
        let frozen = ticked(&tables, &host, &stack).unwrap();
        assert_eq!(frozen.count(), 3);
        assert_eq!(frozen.get(&CollectingChillness), None);
        let id = host
            .item_key(&Identifier::parse("minecraft:blue_ice").unwrap())
            .unwrap();
        assert_eq!(frozen.item(), id);
    }

    #[test]
    fn an_item_without_a_recipe_is_left_alone() {
        let host = host();
        let tables = tables();
        let key = host
            .item_key(&Identifier::parse("minecraft:blue_ice").unwrap())
            .unwrap();
        let stack = ItemStack::new(key, 1).unwrap();
        assert_eq!(ticked(&tables, &host, &stack), None);
    }

    #[test]
    fn torch_scan_covers_the_9_cube() {
        assert!(!near_torch(|_| false));
        assert!(near_torch(|p| p == [0, 0, 0]));
        assert!(near_torch(|p| p == [-4, 4, -4]));
        assert!(!near_torch(|p| p == [5, 0, 0]));
    }

    #[test]
    fn chillness_counts_to_fifty_then_freezes() {
        assert_eq!(chill(0, None::<&str>), None);
        assert_eq!(chill(0, Some("a:b")), Some(Chill::Collecting(1)));
        assert_eq!(chill(49, Some("a:b")), Some(Chill::Collecting(50)));
        assert_eq!(chill(50, Some("a:b")), Some(Chill::Frozen("a:b".into())));
        assert_eq!(chill(70, Some("a:b")), Some(Chill::Frozen("a:b".into())));
    }
}
