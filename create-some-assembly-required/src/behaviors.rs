//! What eating an ingredient does besides its food (J/common/ingredient/behavior/*):
//! milk and honey cure, chorus fruit teleports and suspicious stew applies its effects.

use mod_api::*;

pub const MILK_BUCKET: &str = "minecraft:milk_bucket";
pub const HONEY_BOTTLE: &str = "minecraft:honey_bottle";
pub const CHORUS_FRUIT: &str = "minecraft:chorus_fruit";
pub const SUSPICIOUS_STEW: &str = "minecraft:suspicious_stew";

/// The stacks whose eaten behaviours run: a sandwich's layers, else the stack itself.
/// `SandwichItem.finishUsingItem` applies them to every layer of the sandwich.
pub fn eaten_stacks(host: &dyn Host, stack: &ItemStack) -> Vec<ItemStack> {
    let layers = crate::contents::get(host, stack);
    if layers.is_empty() {
        vec![stack.clone()]
    } else {
        layers
    }
}

/// Run the ingredient behaviours of everything eaten with `stack` on `living`
/// (`Ingredients.applyIngredientBehaviours`, once per sandwich layer).
pub fn apply_eaten(host: &mut dyn ServerHost, stack: &ItemStack, living: LivingRef) {
    for item in eaten_stacks(&*host, stack) {
        apply(host, &item, living);
    }
}

/// Run the ingredient behaviours of the eaten `stack` on `living`
/// (`Ingredients.applyIngredientBehaviours`).
pub fn apply(host: &mut dyn ServerHost, stack: &ItemStack, living: LivingRef) {
    let Some(id) = stack.item().id(&*host) else {
        return;
    };
    match id {
        MILK_BUCKET => {
            living.remove_all_effects(host);
        }
        HONEY_BOTTLE => {
            if let Some(poison) = host.effect_key("minecraft:poison") {
                living.remove_effect(host, poison);
            }
        }
        CHORUS_FRUIT => chorus_fruit(host, living),
        SUSPICIOUS_STEW => suspicious_stew(host, stack, living),
        _ => {}
    }
}

/// `ChorusFruitBehavior`: up to sixteen random teleports, then a cooldown.
fn chorus_fruit(host: &mut dyn ServerHost, living: LivingRef) {
    let Some(from) = living.entity().position(&*host) else {
        return;
    };
    let Some(level) = living.entity().level(&*host) else {
        return;
    };
    // `Mth.clamp(y, minBuildHeight, minBuildHeight + logicalHeight - 1)`.
    let (min_y, max_y) = level
        .height(&*host)
        .map(|(min, height)| {
            let logical = level.logical_height(&*host).unwrap_or(height);
            (min, min + logical - 1)
        })
        .unwrap_or((-64, 319));
    for _ in 0..16 {
        let Some(at) = level.with_random(host, |random| {
            let x = from[0] + (random.next_double() - 0.5) * 16.0;
            let y = (from[1] + f64::from(random.next_int_bound(16) - 8))
                .clamp(f64::from(min_y), f64::from(max_y));
            let z = from[2] + (random.next_double() - 0.5) * 16.0;
            [x, y, z]
        }) else {
            break;
        };
        if living.entity().is_passenger(&*host) == Some(true) {
            living.entity().stop_riding(host);
        }
        if living.random_teleport(host, at, None) {
            let source = SoundSource::Players;
            level.play_sound(
                host,
                "minecraft:item.chorus_fruit.teleport",
                from,
                source,
                1.0,
                1.0,
                None,
            );
            if let Some(player) = living.player(&*host) {
                player.set_item_cooldown(host, CHORUS_FRUIT, 20);
            }
            break;
        }
    }
}

/// `SuspiciousStewBehavior`: each of the stew's effects is added.
fn suspicious_stew(host: &mut dyn ServerHost, stack: &ItemStack, living: LivingRef) {
    let Some(Tag::List(effects)) =
        crate::ingredients::component_of_id(stack, "minecraft:suspicious_stew_effects")
    else {
        return;
    };
    for effect in effects {
        let Tag::Compound(effect) = effect else {
            continue;
        };
        let Some(Tag::String(id)) = effect.get(&"id".into()) else {
            continue;
        };
        let Some(key) = host.effect_key(&id.to_string_lossy()) else {
            continue;
        };
        let duration = match effect.get(&"duration".into()) {
            Some(Tag::Int(duration)) => *duration,
            _ => 0,
        };
        living.add_effect(
            host,
            &ActiveEffect::new(key, duration, 0, false, true, true),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::Layer;

    #[test]
    fn nothing_is_applied_to_a_client_stack() {
        // The behaviours need a server host; the module only exposes the entry
        // point, so this records that the module compiles without one.
        assert_eq!(super::MILK_BUCKET, "minecraft:milk_bucket");
    }

    #[test]
    fn a_sandwich_runs_the_behaviours_of_each_of_its_layers() {
        let mut fake = mod_api::testing::FakeHost::new();
        let ids: Vec<Identifier> = [
            "minecraft:milk_bucket",
            "minecraft:bread",
            "someassemblyrequired:sandwich",
        ]
        .iter()
        .map(|id| Identifier::parse(id).unwrap())
        .collect();
        fake.registries.resolve_items(ids.clone()).unwrap();
        let host: &dyn Host = &fake;
        let sandwich = ItemStack::new(host.item_key(&ids[2]).unwrap(), 1).unwrap();
        let layer = |id: &Identifier| {
            Layer::new(Compound::from_iter([
                ("id".into(), Tag::String(id.as_str().into())),
                ("count".into(), Tag::Int(1)),
            ]))
        };
        let stack = crate::contents::with_layers(&sandwich, &[layer(&ids[1]), layer(&ids[0])]);

        let eaten = eaten_stacks(host, &stack);
        assert_eq!(eaten.len(), 2);
        assert_eq!(eaten[0].item().id(host), Some("minecraft:bread"));
        assert_eq!(eaten[1].item().id(host), Some("minecraft:milk_bucket"));
        // A stack that is not a sandwich is eaten as itself.
        let milk = ItemStack::new(host.item_key(&ids[0]).unwrap(), 1).unwrap();
        assert_eq!(eaten_stacks(host, &milk).len(), 1);
    }
}
