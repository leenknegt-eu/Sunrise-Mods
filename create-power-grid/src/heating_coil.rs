//! The heating coil's two fan processing types through `create::api::fan`: air that passes a coil
//! hot enough smokes or blasts, as over Create's own fire and lava.
//!
//! Upstream also makes both a quarter faster than Create's; the API has no processing time.

pub const BLOCK: &str = "powergrid:heating_coil";

/// What a coil does to the air of a fan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fan {
    Smoking,
    Blasting,
}

pub const FANS: [Fan; 2] = [Fan::Smoking, Fan::Blasting];

/// What a coil of a temperature does (`HeatingCoilBlockEntity`'s states).
pub fn heats(temperature: f64) -> Option<Fan> {
    if temperature < 200.0 {
        None
    } else if temperature < 400.0 {
        Some(Fan::Smoking)
    } else {
        Some(Fan::Blasting)
    }
}

impl Fan {
    pub fn id(self) -> &'static str {
        match self {
            Self::Smoking => "powergrid:heater_smoking",
            Self::Blasting => "powergrid:heater_blasting",
        }
    }

    pub fn priority(self) -> i32 {
        match self {
            Self::Smoking => 250,
            Self::Blasting => 150,
        }
    }

    pub fn particle(self) -> &'static str {
        match self {
            Self::Smoking => "minecraft:poof",
            Self::Blasting => "minecraft:large_smoke",
        }
    }

    /// The damage type, the damage and the least fire ticks an entity in the air gets.
    pub fn burns(self) -> (&'static str, f32, i32) {
        match self {
            Self::Smoking => ("create:fan_fire", 2.0, 40),
            Self::Blasting => ("create:fan_lava", 4.0, 200),
        }
    }

    pub fn air_flow(self, random: f32) -> [f32; 4] {
        let (from, to, alpha) = match self {
            Self::Smoking => ([0.0; 3], [0x55 as f32 / 255.0; 3], 1.0),
            Self::Blasting => {
                ([1.0, 0x44 as f32 / 255.0, 0.0], [1.0, 0x88 as f32 / 255.0, 0x55 as f32 / 255.0], 0.5)
            }
        };
        let [r, g, b] = std::array::from_fn(|i| from[i] + (to[i] - from[i]) * random);
        [r, g, b, alpha]
    }
}

/// How many stacks, and of what size, `count` results of a stack size `limit` make.
fn stack_sizes(mut left: u32, limit: u32) -> impl Iterator<Item = u32> {
    std::iter::from_fn(move || {
        let count = left.min(limit.max(1));
        left -= count;
        (count > 0).then_some(count)
    })
}

/// Recipes Create leaves to players (`AllRecipeTypes.CAN_BE_AUTOMATED`).
fn automated(recipe: &str) -> bool {
    !recipe.ends_with("_manual_only")
}

#[cfg(not(test))]
mod glue {
    use super::{BLOCK, FANS, Fan, automated, heats, stack_sizes};
    use create::api::fan::{Catalyst, FanItem, FanProcessingType, register_fan_type};
    use mod_api::{
        EntityRef, Identifier, ItemStack, LevelRef, ParticleKey, ParticleOptions, RecipeInput, Registrar,
        ServerHost,
    };
    use std::sync::OnceLock;

    static PARTICLES: OnceLock<[ParticleKey; 2]> = OnceLock::new();

    pub fn register(r: &mut dyn Registrar) {
        let _ = PARTICLES.set(FANS.map(|fan| r.particle_key(fan.particle())));
        for fan in &FANS {
            if let Err(e) = register_fan_type(fan.id(), fan.priority(), fan) {
                eprintln!("powergrid: {} was refused: {e}", fan.id());
            }
        }
    }

    /// The result of cooking one of the stack.
    fn cooked(input: &FanItem<'_>, kind: &str) -> Option<ItemStack> {
        let kind = Identifier::parse(kind).ok()?;
        let mut one = input.stack.clone();
        one.set_count(1).ok()?;
        let found = input.level.recipe_for(input.host, &kind, &RecipeInput::Single(one)).ok()??;
        automated(&found.recipe.to_string()).then_some(found.output)
    }

    fn smelted(input: &FanItem<'_>) -> Option<ItemStack> {
        cooked(input, "minecraft:smelting").or_else(|| cooked(input, "minecraft:blasting"))
    }

    fn fire_resistant(input: &FanItem<'_>) -> bool {
        input.host.item_default_component(input.stack.item(), "minecraft:damage_resistant").is_some()
    }

    /// `result` for each item of the input.
    fn for_all(input: &FanItem<'_>, result: ItemStack) -> Option<Vec<ItemStack>> {
        let limit = input.host.max_stack_size(result.item()).unwrap_or(64).clamp(1, 64);
        let total = input.stack.count().checked_mul(result.count())?;
        stack_sizes(total, limit)
            .map(|count| {
                let mut part = result.clone();
                part.set_count(count).ok()?;
                Some(part)
            })
            .collect()
    }

    impl FanProcessingType for Fan {
        fn is_valid_at(&self, at: &Catalyst<'_>) -> bool {
            at.block == BLOCK
                && crate::device::grid(at.level.dimension(), |grid| grid.heater_temperature(at.pos))
                    .and_then(heats)
                    == Some(*self)
        }

        fn can_process(&self, input: &FanItem<'_>) -> bool {
            match self {
                Self::Smoking => cooked(input, "minecraft:smoking").is_some(),
                Self::Blasting => smelted(input).is_some() || !fire_resistant(input),
            }
        }

        fn process(&self, input: &FanItem<'_>) -> Option<Vec<ItemStack>> {
            let smoked = cooked(input, "minecraft:smoking");
            match self {
                Self::Smoking => for_all(input, smoked?),
                Self::Blasting => match smelted(input) {
                    // Food burns, and so does what nothing smelts.
                    Some(result) if smoked.is_none_or(|s| s.item() != result.item()) => {
                        for_all(input, result)
                    }
                    Some(_) => Some(Vec::new()),
                    None if fire_resistant(input) => None,
                    None => Some(Vec::new()),
                },
            }
        }

        fn morph_air_flow(&self, random: f32) -> [f32; 4] {
            self.air_flow(random)
        }

        fn affect_entity(&self, host: &mut dyn ServerHost, _level: LevelRef, entity: EntityRef) {
            if entity.fire_immune(host) != Some(false) {
                return;
            }
            let (damage, amount, ticks) = self.burns();
            if entity.fire_ticks(host).unwrap_or(0) < ticks {
                entity.set_remaining_fire_ticks(host, ticks);
            }
            entity.hurt(host, damage, amount, None, None);
        }

        fn spawn_processing_particles(&self, host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
            if level.with_random(host, |random| random.next_int_bound(8)) != Some(0) {
                return;
            }
            let Some(keys) = PARTICLES.get() else { return };
            let key = keys[usize::from(*self == Self::Blasting)];
            let pos = [at[0], at[1] + 0.25, at[2]];
            // No count: the velocity is the particle's own.
            level.send_particles(host, &ParticleOptions::simple(key), None, pos, [0.0, 1.0 / 16.0, 0.0], 1.0, 0);
        }
    }
}

#[cfg(not(test))]
pub use glue::register;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_coil_smokes_from_200_degrees_and_blasts_from_400() {
        assert_eq!(heats(18.0), None);
        assert_eq!(heats(199.9), None);
        assert_eq!(heats(200.0), Some(Fan::Smoking));
        assert_eq!(heats(399.9), Some(Fan::Smoking));
        assert_eq!(heats(400.0), Some(Fan::Blasting));
    }

    #[test]
    fn it_colours_and_burns_as_creates_own_do() {
        assert_eq!(Fan::Smoking.air_flow(0.0), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(Fan::Blasting.air_flow(1.0), [1.0, 0x88 as f32 / 255.0, 0x55 as f32 / 255.0, 0.5]);
        assert_eq!(Fan::Smoking.burns(), ("create:fan_fire", 2.0, 40));
        assert_eq!(FANS.map(Fan::priority), [250, 150]);
        assert!(FANS.iter().all(|fan| fan.id().starts_with("powergrid:")));
        assert_eq!(FANS.map(Fan::particle), ["minecraft:poof", "minecraft:large_smoke"]);
    }

    #[test]
    fn results_are_split_into_stacks_and_manual_recipes_left() {
        assert_eq!(stack_sizes(130, 64).collect::<Vec<_>>(), [64, 64, 2]);
        assert_eq!(stack_sizes(3, 0).count(), 3);
        assert!(automated("minecraft:charcoal"));
        assert!(!automated("a:thing_manual_only"));
    }
}
