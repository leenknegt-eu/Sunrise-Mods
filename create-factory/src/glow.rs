//! Glow berries jam: WAX_ON sparkles and Glowing to what stands in it.
//!
//! Upstream's `GlowJam` is a `LiquidBlock` subclass that emits light 7, draws
//! `minecraft:wax_on` particles and gives Glowing I for 40 ticks to living
//! entities inside. Sunrise's world fluid block is generated from the fluid
//! declaration, so the behaviour is attached to it as Block Parts.

use mod_api::{
    AnimateTickEvent, BlockPart, ClientHost, EffectKey, EntityInsideEvent, InsideEffect,
    LevelRandomHost, ParticleKey, ParticleOptions,
};

/// The block the parts attach to: the world block of `create_factory:glow_berries_jam`.
pub const GLOW_JAM_BLOCK: &str = "create_factory:glow_berries_jam";

/// Glow berries jam's block behaviour.
pub struct GlowJamPart {
    /// `minecraft:glowing`, given for 40 ticks at amplifier 1.
    pub glowing: EffectKey,
    /// `minecraft:wax_on`, drawn by upstream's `animateTick`.
    pub wax_on: ParticleKey,
}

/// Upstream's `animateTick` position: the block corner plus a triangle draw.
/// `triangle(mean, spread)` is `mean + spread * (nextDouble - nextDouble)`.
pub fn jitter(at: i32, first: f64, second: f64) -> f64 {
    at as f64 + 0.5 + (first - second)
}

#[mod_api::sunrise_part]
impl BlockPart for GlowJamPart {
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        if event.random.next_float() >= 0.3 {
            return;
        }
        let at = [
            jitter(
                event.pos.x,
                event.random.next_double(),
                event.random.next_double(),
            ),
            jitter(
                event.pos.y,
                event.random.next_double(),
                event.random.next_double(),
            ),
            jitter(
                event.pos.z,
                event.random.next_double(),
                event.random.next_double(),
            ),
        ];
        let options = ParticleOptions::simple(self.wax_on);
        host.add_particle(&options, at, [0.01, 0.02, 0.01]);
    }

    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        let glowing = self.glowing;
        event.run_after(InsideEffect::Extinguish, move |view| {
            // Upstream gives living entities Glowing I for 40 ticks; other
            // entities answer false to the effect and are left alone.
            view.add_effect(glowing, 40, 1);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_particle_lands_near_the_block_centre() {
        // Equal draws sit at the centre; the two draws spread by at most one block.
        assert_eq!(jitter(4, 0.5, 0.5), 4.5);
        assert!(jitter(4, 1.0, 0.0) > 4.5);
        assert!(jitter(4, 0.0, 1.0) < 4.5);
        assert!((jitter(4, 1.0, 0.0) - 5.5).abs() < f64::EPSILON);
    }
}
