//! Bulk ending, freezing, sanding and coloring (`EndingFanProcessingType` and its like) through
//! `create::api::fan`. What coloring does is in [`crate::coloring`].
//!
//! The rules (ids, priorities, catalyst tags, colours, particles, entity effects) are plain
//! functions tested here; the `FanProcessingType` handler that calls Create is built only
//! outside tests, as the port's other `create::api` glue is.

/// `CDPFanProcessingTypes`: the types this port registers, beside one for each dye.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fan {
    Ending,
    Freezing,
    Sanding,
}

pub const FANS: [Fan; 3] = [Fan::Ending, Fan::Freezing, Fan::Sanding];

/// The priority of the coloring types, between splashing (400) and freezing.
pub const COLORING_PRIORITY: i32 = 500;
/// `SandingFanProcessingType`'s colour when its block has none of its own.
const SAND: u32 = 0xDB_D3A0;

/// `FreezeCondition.PASSIVE` and `FreezeCondition.FROZEN` colours.
const PASSIVE: u32 = 0xFF_FFFF;
const FROZEN: u32 = 0x8A_DCE8;

/// `Entity.getTicksRequiredToFreeze`.
const TICKS_REQUIRED_TO_FREEZE: i32 = 140;

impl Fan {
    /// The type id, which is also its recipe type.
    pub fn id(self) -> &'static str {
        match self {
            Self::Ending => "create_dragons_plus:ending",
            Self::Freezing => "create_dragons_plus:freezing",
            Self::Sanding => "create_dragons_plus:sanding",
        }
    }

    /// `getPriority`: ending sits between haunting (300) and splashing (400); freezing is above
    /// every Create type.
    pub fn priority(self) -> i32 {
        match self {
            Self::Ending => 350,
            Self::Freezing => 600,
            Self::Sanding => 700,
        }
    }

    /// The tag whose blocks are catalysts. Ending reads `fan_processing_catalysts/ending`;
    /// freezing reads the passive block freezers (`CDPBlockFreezers`: `BlockFreezer.findFreeze`
    /// is `PASSIVE_FREEZE` for the tag and `NO_FREEZE` for anything else).
    pub fn block_tag(self) -> &'static str {
        match self {
            Self::Ending => "create_dragons_plus:fan_processing_catalysts/ending",
            Self::Freezing => "create_dragons_plus:passive_block_freezers",
            Self::Sanding => "create_dragons_plus:fan_processing_catalysts/sanding",
        }
    }

    /// The fluid tag whose fluids are catalysts (ending only: dragon breath).
    pub fn fluid_tag(self) -> Option<&'static str> {
        match self {
            Self::Ending => Some("create_dragons_plus:fan_processing_catalysts/ending"),
            Self::Freezing | Self::Sanding => None,
        }
    }

    /// The particle `spawnProcessingParticles` adds.
    pub fn particle(self) -> &'static str {
        match self {
            Self::Ending => "minecraft:dragon_breath",
            Self::Freezing => "minecraft:snowflake",
            Self::Sanding => "minecraft:falling_dust",
        }
    }

    /// `morphAirFlow`: `Color.mixColors(start, end, random)` at full alpha.
    pub fn air_flow(self, random: f32) -> [f32; 4] {
        let (start, end) = match self {
            Self::Ending => (0xB7_00D2, 0xDF_00F9),
            Self::Freezing => (PASSIVE, FROZEN),
            Self::Sanding => (SAND, SAND),
        };
        let [r, g, b] = mix_colors(start, end, random);
        [r, g, b, 1.0]
    }
}

/// `Color.mixColors` on 0xRRGGBB colours, as 0..=1 channels.
fn mix_colors(start: u32, end: u32, weight: f32) -> [f32; 3] {
    std::array::from_fn(|index| {
        let shift = 16 - 8 * index;
        let a = ((start >> shift) & 0xFF) as f32;
        let b = ((end >> shift) & 0xFF) as f32;
        (a + (b - a) * weight) / 255.0
    })
}

/// `spawnProcessingParticles`: one particle in eight calls, `(rand - .5) * .5` off centre on x
/// and z, half a block up.
fn particle_offset(roll: i32, x: f32, z: f32) -> Option<[f64; 3]> {
    (roll == 0).then(|| [f64::from((x - 0.5) * 0.5), 0.5, f64::from((z - 0.5) * 0.5)])
}

/// Ending's `affectEntity`: instant damage II for a tick, every fifth tick of the entity's life.
fn ending_harms(tick_count: i32) -> bool {
    tick_count % 5 == 0
}

/// Freezing's `affectEntity`: `min(getTicksRequiredToFreeze(), getTicksFrozen()) + 3`.
fn frozen_ticks(ticks_frozen: i32) -> i32 {
    ticks_frozen.min(TICKS_REQUIRED_TO_FREEZE) + 3
}

#[cfg(not(test))]
mod glue {
    use super::{COLORING_PRIORITY, FANS, Fan, SAND, ending_harms, frozen_ticks, particle_offset};
    use crate::coloring::{self, Colour};
    use crate::fan_recipes;
    use create::api::fan::{Catalyst, FanItem, FanProcessingType, register_fan_type};
    use mod_api::{
        ActiveEffect, EffectKey, EntityRef, ItemStack, LevelRef, ParticleKey, ParticleOptions,
        Registrar, ServerHost, SoundSource,
    };
    use std::sync::OnceLock;

    static DUST: OnceLock<ParticleKey> = OnceLock::new();
    static PARTICLES: OnceLock<[ParticleKey; 3]> = OnceLock::new();
    static HARM: OnceLock<EffectKey> = OnceLock::new();

    pub fn register(r: &mut dyn Registrar) {
        let _ = PARTICLES.set(FANS.map(|fan| r.particle_key(fan.particle())));
        let _ = HARM.set(r.effect_key("minecraft:instant_damage"));
        for fan in &FANS {
            register_fan_type(fan.id(), fan.priority(), fan).expect("valid Dragons Plus fan type");
        }
        let _ = DUST.set(r.particle_key("minecraft:dust"));
        // The mod registers once, for the life of the game.
        for colour in Colour::all() {
            let id = format!("create_dragons_plus:coloring_{}", colour.name());
            register_fan_type(id.leak(), COLORING_PRIORITY, Box::leak(Box::new(colour)))
                .expect("valid Dragons Plus fan type");
        }
    }

    impl FanProcessingType for Colour {
        fn is_valid_at(&self, at: &Catalyst<'_>) -> bool {
            let fluid = at.fluid.and_then(|id| at.host.fluid_key(id));
            coloring::is_catalyst(at.host, *self, fluid, at.state.block())
        }

        fn can_process(&self, input: &FanItem<'_>) -> bool {
            coloring::can_colour(input.host, input.level, *self, input.stack)
        }

        fn process(&self, input: &FanItem<'_>) -> Option<Vec<ItemStack>> {
            coloring::process(input.host, input.level, *self, input.stack)
        }

        fn morph_air_flow(&self, _random: f32) -> [f32; 4] {
            let [r, g, b] = self.rgb();
            [r, g, b, 1.0]
        }

        fn spawn_processing_particles(&self, host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
            let Some(&key) = DUST.get() else { return };
            send(host, level, at, &ParticleOptions::dust(key, self.rgb(), 2.0), 1.0);
        }

        fn affect_entity(&self, host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
            coloring::blow_on(host, level, entity, *self);
        }
    }

    /// Sends one particle in eight calls, rising at `speed` eighths of a block a tick: count 0
    /// sends the spread as its velocity, as `addParticle` does.
    fn send(host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3], particle: &ParticleOptions, speed: f32) {
        let Some(Some(offset)) = level.with_random(host, |random| {
            particle_offset(random.next_int_bound(8), random.next_float(), random.next_float())
        }) else {
            return;
        };
        let pos = std::array::from_fn(|index| at[index] + offset[index]);
        level.send_particles(host, particle, None, pos, [0.0, 0.125, 0.0], speed.into(), 0);
    }

    /// Instant damage II for a tick, every fifth tick of a living thing's life.
    pub fn harm(host: &mut dyn ServerHost, entity: EntityRef) {
        if let (Some(living), Some(&harm)) = (host.living(entity), HARM.get())
            && entity.tick_count(host).is_some_and(ending_harms)
            && living.potion_affected(host, harm)
        {
            living.add_effect(host, &ActiveEffect::new(harm, 1, 1, false, true, true));
        }
    }

    impl FanProcessingType for Fan {
        fn is_valid_at(&self, at: &Catalyst<'_>) -> bool {
            self.fluid_tag().is_some_and(|tag| at.fluid_tagged(tag)) || at.block_tagged(self.block_tag())
        }

        fn can_process(&self, input: &FanItem<'_>) -> bool {
            match self {
                Fan::Sanding => fan_recipes::can_sand(input.host, input.stack),
                _ => fan_recipes::can_process(self.id(), input.host, input.stack),
            }
        }

        fn process(&self, input: &FanItem<'_>) -> Option<Vec<ItemStack>> {
            match self {
                Fan::Sanding => fan_recipes::sand(input.host, input.stack),
                _ => fan_recipes::process(self.id(), input.host, input.stack, false),
            }
        }

        fn morph_air_flow(&self, random: f32) -> [f32; 4] {
            self.air_flow(random)
        }

        fn spawn_processing_particles(&self, host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
            let Some(particles) = PARTICLES.get() else { return };
            let key = particles[FANS.iter().position(|fan| fan == self).unwrap_or(0)];
            if *self != Fan::Sanding {
                send(host, level, at, &ParticleOptions::simple(key), 1.0);
                return;
            }
            // The API doesn't tell which block the air came through: the dust is sand's.
            let sand = ParticleOptions::block(key, "minecraft:block/sand".to_owned(), SAND);
            send(host, level, at, &sand, 0.0);
            if level.game_time(host).is_some_and(|now| now % 7 == 0) {
                let draws = level.with_random(host, |random| [random.next_float(), random.next_float()]);
                let [volume, pitch] = draws.unwrap_or_default();
                let (volume, pitch) = (0.3 + 0.1 * volume, 0.9 + 0.2 * pitch);
                level.play_sound(host, "create:sanding_short", at, SoundSource::Neutral, volume, pitch, None);
            }
        }

        fn affect_entity(&self, host: &mut dyn ServerHost, _level: LevelRef, entity: EntityRef) {
            match self {
                Fan::Ending => harm(host, entity),
                Fan::Freezing => {
                    if host.living(entity).is_some_and(|living| living.can_freeze(host) == Some(true))
                        && let Some(ticks) = entity.ticks_frozen(host)
                    {
                        entity.set_ticks_frozen(host, frozen_ticks(ticks));
                    }
                    entity.extinguish_fire(host);
                }
                Fan::Sanding => {
                    entity.extinguish_fire(host);
                }
            }
        }
    }
}

#[cfg(not(test))]
pub use glue::{harm, register};

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::{self, Value};

    fn tag_values(json: &str) -> Vec<String> {
        let tag: Value = serde_json::from_str(json).unwrap();
        tag["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn ids_priorities_and_recipe_types_match_upstream() {
        assert_eq!(FANS.map(Fan::id), crate::engine::CDP_RECIPE_TYPES[..3]);
        assert_eq!(Fan::Ending.priority(), 350);
        assert!((300..400).contains(&Fan::Ending.priority()), "between haunting and splashing");
        assert_eq!(Fan::Freezing.priority(), 600);
        assert_eq!(Fan::Sanding.priority(), 700);
        assert!((400..600).contains(&COLORING_PRIORITY), "between splashing and freezing");
    }

    #[test]
    fn catalyst_tags_ship_with_upstream_values() {
        assert_eq!(
            tag_values(include_str!("../data/create_dragons_plus/tags/fluid/fan_processing_catalysts/ending.json")),
            ["create_dragons_plus:flowing_dragon_breath", "create_dragons_plus:dragon_breath"]
        );
        assert!(tag_values(include_str!("../data/create_dragons_plus/tags/block/fan_processing_catalysts/ending.json")).is_empty());
        assert_eq!(
            tag_values(include_str!("../data/create_dragons_plus/tags/block/passive_block_freezers.json")),
            ["minecraft:snow_block", "minecraft:powder_snow", "minecraft:frosted_ice", "minecraft:ice", "minecraft:packed_ice", "minecraft:blue_ice"]
        );
        assert_eq!(Fan::Freezing.fluid_tag(), None);
        assert!(Fan::Ending.block_tag().ends_with("fan_processing_catalysts/ending"));
    }

    #[test]
    fn air_flow_mixes_the_upstream_colours() {
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        assert!(close(Fan::Ending.air_flow(0.0), [0xB7 as f32 / 255.0, 0.0, 0xD2 as f32 / 255.0, 1.0]));
        assert!(close(Fan::Ending.air_flow(1.0), [0xDF as f32 / 255.0, 0.0, 0xF9 as f32 / 255.0, 1.0]));
        assert!(close(Fan::Freezing.air_flow(0.0), [1.0, 1.0, 1.0, 1.0]));
        assert!(close(Fan::Freezing.air_flow(1.0), [0x8A as f32 / 255.0, 0xDC as f32 / 255.0, 0xE8 as f32 / 255.0, 1.0]));
    }

    #[test]
    fn particles_and_entity_effects_follow_upstream() {
        assert_eq!(Fan::Ending.particle(), "minecraft:dragon_breath");
        assert_eq!(Fan::Freezing.particle(), "minecraft:snowflake");
        assert_eq!(particle_offset(3, 0.0, 1.0), None);
        assert_eq!(particle_offset(0, 0.0, 1.0), Some([-0.25, 0.5, 0.25]));
        assert!(ending_harms(0) && ending_harms(10) && !ending_harms(7));
        assert_eq!(frozen_ticks(0), 3);
        assert_eq!(frozen_ticks(500), 143);
    }
}
