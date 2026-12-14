//! The food a sandwich grants (J/common/item/sandwich/SandwichContents.java's
//! `createFoodProperties`), written into the stack's `minecraft:food` and
//! `minecraft:consumable` components.
//!
//! Upstream computes the food each time the item is eaten. Here it is written onto the
//! stack whenever the mod has a host (placing a sandwich block, picking it, creating it
//! from a sandwich item); a stack that never went through that (a loot-generated one)
//! has no baked effects, and [`finish`] applies its food when eaten instead.

use crate::contents::{self, Layer};
use crate::ids;
use crate::ingredients::{self, PossibleEffect, SandwichFood};
use mod_api::*;

pub const FOOD: &str = "minecraft:food";
pub const CONSUMABLE: &str = "minecraft:consumable";
pub const ON_CONSUME_EFFECTS: &str = "on_consume_effects";
pub const APPLY_EFFECTS: &str = "minecraft:apply_effects";

/// The merged food of `layers`, read with `host`.
pub fn of_layers(host: &dyn Host, layers: &[Layer]) -> SandwichFood {
    let items: Vec<ItemStack> = layers
        .iter()
        .filter_map(|layer| layer.to_stack(host))
        .collect();
    ingredients::sandwich_food(host, &items, &|item, tag| {
        crate::tags::item_key_in_tag(host, item, tag)
    })
}

/// The `minecraft:food` component value of `food`.
pub fn food_tag(food: &SandwichFood) -> Tag {
    let mut compound = Compound::new();
    compound.insert("nutrition".into(), Tag::Int(food.nutrition));
    compound.insert("saturation".into(), Tag::Float(food.saturation.to_bits()));
    Tag::Compound(compound)
}

/// The `minecraft:consumable` component value of `food`: one apply-effects entry per
/// merged effect, so each keeps its own probability, as vanilla rolls each one.
pub fn consumable_tag(food: &SandwichFood) -> Tag {
    let mut entries: Vec<Tag> = food.effects.iter().map(effect_entry).collect();
    entries.extend(food.custom_effects.iter().cloned());
    Tag::Compound(Compound::from_iter([(
        ON_CONSUME_EFFECTS.into(),
        Tag::List(entries),
    )]))
}

fn effect_entry(effect: &PossibleEffect) -> Tag {
    Tag::Compound(Compound::from_iter([
        ("type".into(), Tag::String(APPLY_EFFECTS.into())),
        (
            "probability".into(),
            Tag::Float(effect.probability.to_bits()),
        ),
        (
            "effects".into(),
            Tag::List(vec![Tag::Compound(effect.effect.clone())]),
        ),
    ]))
}

/// `stack` with its food and consumable components replaced by `food`'s.
pub fn apply(stack: &ItemStack, food: &SandwichFood) -> ItemStack {
    let mut patch = contents::patch_of(stack);
    patch.insert(FOOD.into(), food_tag(food));
    let mut consumable = match patch.get(&CONSUMABLE.into()) {
        Some(Tag::Compound(compound)) => compound.clone(),
        _ => Compound::new(),
    };
    if let Tag::Compound(effects) = consumable_tag(food) {
        for (key, value) in effects {
            consumable.insert(key, value);
        }
    }
    patch.insert(CONSUMABLE.into(), Tag::Compound(consumable));
    let mut out = stack.clone();
    let _ = out.set_components(patch);
    out
}

/// `stack` with the food of its layers baked in.
pub fn refresh(host: &dyn Host, stack: &ItemStack) -> ItemStack {
    let layers = contents::layers(stack);
    let food = of_layers(host, &layers);
    apply(stack, &food)
}

/// Whether `stack`'s own component patch carries baked consume effects (written by
/// [`refresh`]); a stack that never went through it (loot) has none.
pub fn has_baked_effects(stack: &ItemStack) -> bool {
    contents::patch_of(stack)
        .get(&CONSUMABLE.into())
        .is_some_and(|consumable| match consumable {
            Tag::Compound(compound) => compound.contains_key(&ON_CONSUME_EFFECTS.into()),
            _ => false,
        })
}

/// Eating a sandwich: its food when the stack carried none, its ingredient behaviours,
/// its statistics and its advancements (J's `SandwichItem.finishUsingItem`).
///
/// `player` is the eater when it is a player. The sandwich's baked food was applied by
/// the game before this; a sandwich without baked effects gets its food and effects now.
pub fn finish(
    host: &mut dyn ServerHost,
    stack: &ItemStack,
    player: Option<PlayerRef>,
    living: Option<LivingRef>,
) {
    let layers = contents::layers(stack);
    let is_burger = contents::is_burger_of(&|id, tag| crate::tags::item_in_tag(id, tag), &layers);

    if !has_baked_effects(stack) {
        let baked_stack = refresh(&*host, stack);
        let food = of_layers(&*host, &layers);
        if let Some(player) = player {
            let modifier = if food.nutrition > 0 {
                food.saturation / (2.0 * food.nutrition as f32)
            } else {
                0.0
            };
            player.feed(host, food.nutrition, modifier);
        }
        if let Some(living) = living {
            // One entry per merged effect, then the custom ones, in that order.
            let entries = food.effects.len() + food.custom_effects.len();
            for index in 0..entries {
                let _ = living.apply_consume_effect(host, &baked_stack, index);
            }
        }
    }

    let Some(player) = player else {
        return;
    };
    let (stat, trigger) = if is_burger {
        (ids::BURGERS_EATEN, ids::CONSUME_1000_BURGERS)
    } else {
        (ids::SANDWICHES_EATEN, ids::CONSUME_1000_SANDWICHES)
    };
    player.award_stat(host, StatType::Custom, stat, 1);
    if player.stat(host, StatType::Custom, stat).unwrap_or(0) >= 1000
        && let Ok(trigger) = Identifier::parse(trigger)
    {
        let _ = player.trigger_criterion(host, &trigger, &mut AlwaysPasses);
    }
    if contents::is_double_decker_of(&|id, tag| crate::tags::item_in_tag(id, tag), &layers) {
        fire(
            host,
            player,
            "someassemblyrequired:consume_double_decker_sandwich",
        );
    }
    if has_non_water_potion(&layers) {
        fire(host, player, "someassemblyrequired:consume_potion_sandwich");
    }
}

fn fire(host: &mut dyn ServerHost, player: PlayerRef, trigger: &str) {
    if let Ok(trigger) = Identifier::parse(trigger) {
        let _ = player.trigger_criterion(host, &trigger, &mut AlwaysPasses);
    }
}

/// A layer is a potion that is not water (`SandwichNameHelper`'s potion sandwich).
fn has_non_water_potion(layers: &[Layer]) -> bool {
    layers.iter().any(|layer| {
        layer.id() == "minecraft:potion"
            && match layer.component("minecraft:potion_contents") {
                Some(Tag::Compound(compound)) => compound
                    .get(&"potion".into())
                    .is_none_or(|potion| {
                        !matches!(potion, Tag::String(id) if id.to_string_lossy() == "minecraft:water")
                    }),
                _ => true,
            }
    })
}

struct AlwaysPasses;
impl CriterionTest for AlwaysPasses {
    fn test(&mut self, _: &dyn CriterionContext) -> Result<bool, CriterionTestError> {
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::Compound;

    fn layer(id: &str) -> Layer {
        Layer::new(Compound::from_iter([
            ("id".into(), Tag::String(id.into())),
            ("count".into(), Tag::Int(1)),
        ]))
    }

    #[test]
    fn one_effect_becomes_one_entry_keeping_its_probability() {
        let food = SandwichFood {
            nutrition: 4,
            saturation: 6.0,
            effects: vec![PossibleEffect {
                effect: Compound::from_iter([("id".into(), Tag::String("minecraft:speed".into()))]),
                probability: 0.25,
            }],
            custom_effects: Vec::new(),
            unique_ingredients: 1,
        };
        let Tag::Compound(consumable) = consumable_tag(&food) else {
            panic!("compound")
        };
        let Some(Tag::List(entries)) = consumable.get(&ON_CONSUME_EFFECTS.into()) else {
            panic!("list")
        };
        assert_eq!(entries.len(), 1);
        let Tag::Compound(entry) = &entries[0] else {
            panic!("entry")
        };
        assert_eq!(
            entry.get(&"probability".into()),
            Some(&Tag::Float(0.25f32.to_bits()))
        );
        assert_eq!(
            entry.get(&"type".into()),
            Some(&Tag::String(APPLY_EFFECTS.into()))
        );
    }

    #[test]
    fn the_food_tag_carries_what_eating_grants() {
        let food = SandwichFood {
            nutrition: 6,
            saturation: 7.5,
            effects: Vec::new(),
            custom_effects: Vec::new(),
            unique_ingredients: 0,
        };
        assert_eq!(
            food_tag(&food),
            Tag::Compound(Compound::from_iter([
                ("nutrition".into(), Tag::Int(6)),
                ("saturation".into(), Tag::Float(7.5f32.to_bits())),
            ]))
        );
    }

    #[test]
    fn a_baked_sandwich_is_recognized_by_its_consumable() {
        let mut fake = mod_api::testing::FakeHost::new();
        let id = Identifier::parse("minecraft:stick").unwrap();
        fake.registries.resolve_items(vec![id.clone()]).unwrap();
        let host: &dyn Host = &fake;
        let key = host.item_key(&id).unwrap();
        let plain = ItemStack::of(key);
        assert!(!has_baked_effects(&plain));
        let food = SandwichFood {
            nutrition: 1,
            saturation: 1.0,
            effects: Vec::new(),
            custom_effects: Vec::new(),
            unique_ingredients: 0,
        };
        let cooked = apply(&plain, &food);
        assert!(has_baked_effects(&cooked));
        assert_eq!(
            cooked
                .components()
                .and_then(|c| c.as_nbt().get(&FOOD.into())),
            Some(&food_tag(&food))
        );
    }

    #[test]
    fn a_layer_is_read_from_the_sandwich() {
        assert_eq!(layer("minecraft:bread").id(), "minecraft:bread");
    }

    fn potion_layer(potion: Option<&str>) -> Layer {
        let mut nbt = Compound::from_iter([
            ("id".into(), Tag::String("minecraft:potion".into())),
            ("count".into(), Tag::Int(1)),
        ]);
        let mut components = Compound::new();
        if let Some(potion) = potion {
            components.insert(
                "minecraft:potion_contents".into(),
                Tag::Compound(Compound::from_iter([(
                    "potion".into(),
                    Tag::String(potion.into()),
                )])),
            );
        }
        if !components.is_empty() {
            nbt.insert("components".into(), Tag::Compound(components));
        }
        Layer::new(nbt)
    }

    #[test]
    fn any_non_water_potion_layer_counts_for_the_potion_advancement() {
        assert!(!has_non_water_potion(&[]));
        assert!(!has_non_water_potion(&[layer("minecraft:bread")]));
        assert!(!has_non_water_potion(&[potion_layer(Some(
            "minecraft:water"
        ))]));
        assert!(has_non_water_potion(&[potion_layer(Some(
            "minecraft:night_vision"
        ))]));
        // The predicate is a "contains": one non-water potion among others counts.
        assert!(has_non_water_potion(&[
            potion_layer(Some("minecraft:water")),
            potion_layer(Some("minecraft:night_vision")),
        ]));
        assert!(has_non_water_potion(&[
            potion_layer(Some("minecraft:night_vision")),
            potion_layer(Some("minecraft:strength")),
        ]));
        // No potion data is not water.
        assert!(has_non_water_potion(&[potion_layer(None)]));
    }
}
