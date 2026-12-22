//! Create Nuclear's fan processing types (`CNFanProcessingTypes`: `EnrichedType`,
//! `SnowPowderType`) through `create::api::fan`.
//!
//! The catalyst tags and the recipes are the player's jar's own data (the licence keeps them
//! out of this repository): the handler only names the tags, as upstream does. The rules are
//! plain functions tested here; the `FanProcessingType` handler that calls Create is built only
//! outside tests, as the port's other `create::api` glue is.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fan {
    Enriched,
    SnowPowder,
}

/// In upstream's registration order, which settles their equal priorities.
pub const FANS: [Fan; 2] = [Fan::Enriched, Fan::SnowPowder];

/// The enriching campfire, the one catalyst whose `lit` state counts.
const ENRICHING_CAMPFIRE: &str = "createnuclear:enriching_campfire";

/// `EnrichedType.FAN_ENRICHING_DOSE` and the contagion's ticks.
pub const ENRICHING_DOSE: f64 = 5.0;
pub const ENRICHING_TICKS: i32 = 10;

impl Fan {
    /// The type id, which is also its recipe type.
    pub fn id(self) -> &'static str {
        match self {
            Self::Enriched => "createnuclear:enriched",
            Self::SnowPowder => "createnuclear:snow_powder",
        }
    }

    /// `getPriority`: both 301, just above haunting (300).
    pub fn priority(self) -> i32 {
        301
    }

    /// `CNBlockTags.FAN_PROCESSING_CATALYSTS_*`, from the jar: enriched holds the enriching fire
    /// and the enriching campfire, snow powder holds powder snow.
    pub fn catalyst_tag(self) -> &'static str {
        match self {
            Self::Enriched => "createnuclear:fan_processing_catalysts/enriched",
            Self::SnowPowder => "createnuclear:fan_processing_catalysts/snow_powder",
        }
    }

    /// `spawnProcessingParticles`: the particle at `+.45`, and the one at `+.25` that half the
    /// calls add.
    pub fn particles(self) -> [&'static str; 2] {
        match self {
            Self::Enriched => ["minecraft:angry_villager", "minecraft:firework"],
            Self::SnowPowder => ["minecraft:snowflake", "minecraft:sneeze"],
        }
    }

    /// `morphAirFlow`: `Color.mixColors(0x000000, colour, random)` at full alpha.
    pub fn air_flow(self, random: f32) -> [f32; 4] {
        let color = match self {
            Self::Enriched => 0x12_6568,
            Self::SnowPowder => 0x49_FFFB,
        };
        let [r, g, b] = std::array::from_fn(|index| {
            ((color >> (16 - 8 * index)) & 0xFF) as f32 / 255.0 * random
        });
        [r, g, b, 1.0]
    }
}

/// Enriched's catalyst rule on a block in its tag: an enriching campfire only while lit
/// (`!is(ENRICHING_CAMPFIRE) || !hasProperty(LIT) || LIT`).
fn enriched_catalyst_lit(block: &str, lit: Option<&str>) -> bool {
    block != ENRICHING_CAMPFIRE || lit != Some("false")
}

/// `VecHelper.offsetRandomly(ZERO, random, 1).multiply(1, .5, 1).normalize().scale(.15)` from the
/// three samples in 0..1.
fn particle_offset(sample: [f32; 3]) -> [f64; 3] {
    let v = [
        f64::from((sample[0] - 0.5) * 2.0),
        f64::from((sample[1] - 0.5) * 2.0) * 0.5,
        f64::from((sample[2] - 0.5) * 2.0),
    ];
    let length = v.iter().map(|axis| axis * axis).sum::<f64>().sqrt();
    // `Vec3.normalize` gives zero for a length below 1e-5.
    if length < 1.0e-5 {
        return [0.0; 3];
    }
    v.map(|axis| axis / length * 0.15)
}

#[cfg(not(test))]
mod glue {
    use super::{
        ENRICHING_DOSE, ENRICHING_TICKS, FANS, Fan, enriched_catalyst_lit, particle_offset,
    };
    use crate::{fan_recipes, radiation};
    use create::api::fan::{Catalyst, FanItem, FanProcessingType, register_fan_type};
    use mod_api::{
        ActiveEffect, EffectKey, EntityRef, Holder, HostBlockStates, ItemStack, LevelRef,
        ParticleKey, ParticleOptions, Registrar, ServerHost,
    };
    use std::sync::OnceLock;

    static PARTICLES: OnceLock<[[ParticleKey; 2]; 2]> = OnceLock::new();
    static SLOWNESS: OnceLock<EffectKey> = OnceLock::new();

    pub fn register(r: &mut dyn Registrar) {
        let _ = PARTICLES.set(FANS.map(|fan| fan.particles().map(|id| r.particle_key(id))));
        let _ = SLOWNESS.set(r.effect_key("minecraft:slowness"));
        for fan in &FANS {
            register_fan_type(fan.id(), fan.priority(), fan)
                .expect("valid Create Nuclear fan type");
        }
    }

    impl FanProcessingType for Fan {
        fn is_valid_at(&self, at: &Catalyst<'_>) -> bool {
            if !at.block_tagged(self.catalyst_tag()) {
                return false;
            }
            match self {
                Self::Enriched => {
                    let states = at.host.block_states();
                    enriched_catalyst_lit(
                        &at.block,
                        at.state.property(&states, "lit").ok().flatten(),
                    )
                }
                Self::SnowPowder => true,
            }
        }

        fn can_process(&self, input: &FanItem<'_>) -> bool {
            fan_recipes::can_process(self.id(), input.host, input.stack)
        }

        fn process(&self, input: &FanItem<'_>) -> Option<Vec<ItemStack>> {
            // Upstream passes `returnProcessingRemainder = true`.
            fan_recipes::process(self.id(), input.host, input.stack, true)
        }

        fn morph_air_flow(&self, random: f32) -> [f32; 4] {
            self.air_flow(random)
        }

        fn spawn_processing_particles(
            &self,
            host: &mut dyn ServerHost,
            level: LevelRef,
            at: [f64; 3],
        ) {
            let Some(Some((offset, second))) = level.with_random(host, |random| {
                if random.next_int_bound(8) != 0 {
                    return None;
                }
                let offset = particle_offset([
                    random.next_float(),
                    random.next_float(),
                    random.next_float(),
                ]);
                Some((offset, random.next_int_bound(2) != 0))
            }) else {
                return;
            };
            let Some(particles) = PARTICLES.get() else {
                return;
            };
            let keys = particles[FANS.iter().position(|fan| fan == self).unwrap_or(0)];
            for (index, key) in keys
                .into_iter()
                .enumerate()
                .take(if second { 2 } else { 1 })
            {
                let rise = if index == 0 { 0.45 } else { 0.25 };
                let pos = [
                    at[0] + offset[0],
                    at[1] + offset[1] + rise,
                    at[2] + offset[2],
                ];
                level.send_particles(
                    host,
                    &ParticleOptions::simple(key),
                    None,
                    pos,
                    [0.0; 3],
                    0.0,
                    0,
                );
            }
        }

        fn affect_entity(&self, host: &mut dyn ServerHost, _level: LevelRef, entity: EntityRef) {
            let Some(living) = host.living(entity) else {
                return;
            };
            match self {
                Self::Enriched => {
                    // `RadiationCapability.applyContagion`, then 1 `fan_radiation` damage.
                    let holder = living.player(host).map_or_else(
                        || Holder::Entity(entity.id()),
                        |player| Holder::Player(player.uuid()),
                    );
                    if let Some(key) = radiation::key()
                        && let Ok(mut data) = key.get(host, holder, Clone::clone)
                    {
                        data.apply_contagion(ENRICHING_DOSE, ENRICHING_TICKS);
                        let _ = key.set(host, holder, data);
                    }
                    entity.hurt(host, "createnuclear:fan_radiation", 1.0, None, None);
                }
                Self::SnowPowder => {
                    if let Some(&slow) = SLOWNESS.get() {
                        living.add_effect(host, &ActiveEffect::new(slow, 10, 0, true, true, true));
                    }
                }
            }
        }
    }
}

#[cfg(not(test))]
pub use glue::register;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_priorities_and_tags_match_upstream() {
        assert_eq!(
            FANS.map(Fan::id),
            ["createnuclear:enriched", "createnuclear:snow_powder"]
        );
        assert_eq!(FANS.map(Fan::priority), [301, 301]);
        assert_eq!(
            Fan::Enriched.catalyst_tag(),
            "createnuclear:fan_processing_catalysts/enriched"
        );
        assert_eq!(
            Fan::SnowPowder.catalyst_tag(),
            "createnuclear:fan_processing_catalysts/snow_powder"
        );
        assert_eq!(crate::FAN_TYPES, FANS.map(Fan::id));
    }

    #[test]
    fn an_unlit_enriching_campfire_is_no_catalyst() {
        assert!(enriched_catalyst_lit(
            "createnuclear:enriching_campfire",
            Some("true")
        ));
        assert!(!enriched_catalyst_lit(
            "createnuclear:enriching_campfire",
            Some("false")
        ));
        assert!(enriched_catalyst_lit(
            "createnuclear:enriching_campfire",
            None
        ));
        assert!(enriched_catalyst_lit(
            "createnuclear:enriching_fire",
            Some("false")
        ));
    }

    #[test]
    fn particles_and_air_flow_match_upstream() {
        assert_eq!(
            Fan::Enriched.particles(),
            ["minecraft:angry_villager", "minecraft:firework"]
        );
        assert_eq!(
            Fan::SnowPowder.particles(),
            ["minecraft:snowflake", "minecraft:sneeze"]
        );
        assert_eq!(Fan::Enriched.air_flow(0.0), [0.0, 0.0, 0.0, 1.0]);
        let [r, g, b, a] = Fan::SnowPowder.air_flow(1.0);
        assert!(
            (r - 0x49 as f32 / 255.0).abs() < 1e-6
                && g == 1.0
                && (b - 0xFB as f32 / 255.0).abs() < 1e-6
                && a == 1.0
        );
        let offset = particle_offset([1.0, 0.5, 0.5]);
        assert!((offset[0] - 0.15).abs() < 1e-9 && offset[1] == 0.0 && offset[2] == 0.0);
        let length = particle_offset([0.1, 0.9, 0.3])
            .iter()
            .map(|v| v * v)
            .sum::<f64>()
            .sqrt();
        assert!((length - 0.15).abs() < 1e-9);
        assert_eq!(particle_offset([0.5; 3]), [0.0; 3]);
    }

    #[test]
    fn enriching_dose_matches_upstream() {
        assert_eq!((ENRICHING_DOSE, ENRICHING_TICKS), (5.0, 10));
    }
}
