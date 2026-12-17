//! Dreams & Desires' fan processing types (`DesiresFanProcessingTypes`: `FreezingType`,
//! `SandingType`, `SeethingType`, `DragonBreathingType`) through `create::api::fan`.
//!
//! The rules (ids, priorities, catalyst tags, colours, particles, entity effects) are plain
//! functions tested here; the `FanProcessingType` handler that calls Create is built only
//! outside tests, as the port's other `create::api` glue is.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fan {
    Freezing,
    Sanding,
    Seething,
    DragonBreathing,
}

/// In upstream's registration order.
pub const FANS: [Fan; 4] = [Fan::DragonBreathing, Fan::Sanding, Fan::Freezing, Fan::Seething];

/// The upstream `create:fan_transparent` entries: every sail, and the four catalyst tags.
pub const FAN_TRANSPARENT: [&str; 12] = [
    "dndesires:splashing_sail",
    "dndesires:haunting_sail",
    "dndesires:smoking_sail",
    "dndesires:blasting_sail",
    "dndesires:seething_sail",
    "dndesires:freezing_sail",
    "dndesires:sanding_sail",
    "dndesires:dragon_breathing_sail",
    "#dndesires:fan_processing_catalysts/dragon_breathing",
    "#dndesires:fan_processing_catalysts/sanding",
    "#dndesires:fan_processing_catalysts/freezing",
    "#dndesires:fan_processing_catalysts/seething",
];

/// `DesiresTags.BlockTags.FAN_CATALYSTS_DRAGON_SUPPORT`.
pub const DRAGON_SUPPORT: &str = "dndesires:fan_catalysts_dragon_support";

/// `Entity.getTicksRequiredToFreeze`.
const TICKS_REQUIRED_TO_FREEZE: i32 = 140;

/// One particle `spawnProcessingParticles` adds: its type, dust colour, and whether it sits at the
/// item (`pos.y + .45`, still) rather than scattered half a block up and drifting up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Particle {
    pub id: &'static str,
    pub dust: Option<u32>,
    pub centred: bool,
}

const fn scattered(id: &'static str, dust: Option<u32>) -> Particle {
    Particle { id, dust, centred: false }
}

impl Fan {
    /// The type id, which is also its recipe type.
    pub fn id(self) -> &'static str {
        match self {
            Self::Freezing => "dndesires:freezing",
            Self::Sanding => "dndesires:sanding",
            Self::Seething => "dndesires:seething",
            Self::DragonBreathing => "dndesires:dragon_breathing",
        }
    }

    /// `getPriority`: all four are above every Create type.
    pub fn priority(self) -> i32 {
        match self {
            Self::Freezing => 1100,
            Self::Sanding => 1000,
            Self::Seething => 1200,
            Self::DragonBreathing => 1500,
        }
    }

    /// The block and fluid tag of its catalysts (`fan_processing_catalysts/<name>`).
    pub fn catalyst_tag(self) -> &'static str {
        match self {
            Self::Freezing => "dndesires:fan_processing_catalysts/freezing",
            Self::Sanding => "dndesires:fan_processing_catalysts/sanding",
            Self::Seething => "dndesires:fan_processing_catalysts/seething",
            Self::DragonBreathing => "dndesires:fan_processing_catalysts/dragon_breathing",
        }
    }

    /// `morphAirFlow`: `Color.mixColors(start, end, random)` at full alpha.
    pub fn air_flow(self, random: f32) -> [f32; 4] {
        let (start, end) = match self {
            Self::Freezing => (0xEE_EEFF, 0xDD_E8FF),
            Self::Sanding => (0xE7_E4BB, 0xED_EBCB),
            Self::Seething => (0x64_C9FD, 0x3F_74E8),
            Self::DragonBreathing => (0xD3_6FD9, 0xC2_1BF5),
        };
        let start = rgb(start);
        let end = rgb(end);
        let [r, g, b] = std::array::from_fn(|index| start[index] + (end[index] - start[index]) * random);
        [r, g, b, 1.0]
    }

    /// `spawnProcessingParticles`, in upstream's order (one call in eight spawns them).
    pub fn particles(self) -> &'static [Particle] {
        const DUST: &str = "minecraft:dust";
        const FREEZING: [Particle; 2] = [scattered(DUST, Some(0xDD_E8FF)), scattered("minecraft:snowflake", None)];
        const SANDING: [Particle; 4] = [
            scattered(DUST, Some(0xED_EBCB)),
            scattered(DUST, Some(0xE7_E4BB)),
            scattered(DUST, Some(0xED_EBCB)),
            scattered("minecraft:crit", None),
        ];
        const SEETHING: [Particle; 3] = [
            scattered(DUST, Some(0x1E_0F3D)),
            Particle { id: "minecraft:soul_fire_flame", dust: None, centred: true },
            scattered("minecraft:soul_fire_flame", None),
        ];
        const DRAGON_BREATHING: [Particle; 1] = [scattered("minecraft:dragon_breath", None)];
        match self {
            Self::Freezing => &FREEZING,
            Self::Sanding => &SANDING,
            Self::Seething => &SEETHING,
            Self::DragonBreathing => &DRAGON_BREATHING,
        }
    }
}

/// 0xRRGGBB as 0..=1 channels (`Color.asVectorF`).
pub fn rgb(color: u32) -> [f32; 3] {
    std::array::from_fn(|index| ((color >> (16 - 8 * index)) & 0xFF) as f32 / 255.0)
}

/// Seething's catalyst check on a tagged block: a blaze burner must be at least seething
/// (`HeatLevel.isAtLeast(SEETHING)`); a block without the heat property always counts.
fn seething_heat_ok(blaze: Option<&str>) -> bool {
    blaze.is_none_or(|heat| heat == "seething")
}

/// The block a dragon wall head facing `facing` hangs on (`pos.relative(facing.getOpposite())`).
fn wall_head_support(pos: [i32; 3], facing: &str) -> Option<[i32; 3]> {
    let [dx, dz] = match facing {
        "north" => [0, 1],
        "south" => [0, -1],
        "west" => [1, 0],
        "east" => [-1, 0],
        _ => return None,
    };
    Some([pos[0] + dx, pos[1], pos[2] + dz])
}

/// Freezing's `affectEntity`: `min(getTicksRequiredToFreeze() + 3, ticksFrozen + 3)`.
fn frozen_ticks(ticks_frozen: i32) -> i32 {
    (TICKS_REQUIRED_TO_FREEZE + 3).min(ticks_frozen.saturating_add(3))
}

/// `igniteForSeconds(15)` in `lavaHurt`: at least 300 fire ticks.
fn lava_fire_ticks(current: i32) -> i32 {
    current.max(300)
}

/// Dragon breathing's teleport target: up to 16 blocks out on x and z, -16..16 on y.
fn teleport_target(pos: [f64; 3], x: f64, y: i32, z: f64) -> [f64; 3] {
    [pos[0] + (x - 0.5) * 32.0, pos[1] + f64::from(y - 16), pos[2] + (z - 0.5) * 32.0]
}

#[cfg(not(test))]
mod glue {
    use super::{
        DRAGON_SUPPORT, FANS, Fan, frozen_ticks, lava_fire_ticks, rgb, seething_heat_ok, teleport_target,
        wall_head_support,
    };
    use crate::fan_recipes;
    use create::api::fan::{Catalyst, FanItem, FanProcessingType, register_fan_type};
    use mod_api::{
        EntityRef, HostBlockStates, Identifier, ItemStack, LevelRef, ParticleKey, ParticleOptions, Registrar,
        ServerHost, SoundSource,
    };
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static PARTICLES: OnceLock<HashMap<&'static str, ParticleKey>> = OnceLock::new();

    pub fn register(r: &mut dyn Registrar) {
        let mut keys = HashMap::new();
        for particle in FANS.iter().flat_map(|fan| fan.particles()) {
            keys.entry(particle.id).or_insert_with(|| r.particle_key(particle.id));
        }
        let _ = PARTICLES.set(keys);
        for fan in &FANS {
            register_fan_type(fan.id(), fan.priority(), fan).expect("valid Dreams & Desires fan type");
        }
    }

    fn in_block_tag(host: &dyn ServerHost, state: mod_api::BlockState, tag: &str) -> bool {
        let tags = host.tags();
        Identifier::parse(tag)
            .ok()
            .and_then(|id| tags.key(&id))
            .and_then(|key| tags.block_in_tag(state.block(), key.typed()))
            == Some(true)
    }

    impl FanProcessingType for Fan {
        fn is_valid_at(&self, at: &Catalyst<'_>) -> bool {
            let tag = self.catalyst_tag();
            if at.fluid_tagged(tag) {
                return true;
            }
            if !at.block_tagged(tag) {
                return false;
            }
            let states = at.host.block_states();
            match self {
                Self::Seething => seething_heat_ok(at.state.property(&states, "blaze").ok().flatten()),
                Self::DragonBreathing if at.block == "minecraft:dragon_wall_head" => {
                    let Some(facing) = at.state.property(&states, "facing").ok().flatten() else {
                        return false;
                    };
                    let Some(support) = wall_head_support(at.pos, facing) else {
                        return false;
                    };
                    let powered = at.level.has_neighbor_signal(at.host, at.pos);
                    powered
                        && at.level.block_state(at.host, support).is_some_and(|fan| {
                            in_block_tag(at.host, fan, DRAGON_SUPPORT)
                                && fan.property(&states, "facing").ok().flatten() == Some(facing)
                        })
                }
                _ => true,
            }
        }

        fn can_process(&self, input: &FanItem<'_>) -> bool {
            fan_recipes::can_process(self.id(), input.host, input.stack)
        }

        fn process(&self, input: &FanItem<'_>) -> Option<Vec<ItemStack>> {
            // Upstream passes `returnProcessingRemainder = true`: a water bucket frozen into a
            // powder snow bucket also gives back its bucket.
            fan_recipes::process(self.id(), input.host, input.stack, true)
        }

        fn morph_air_flow(&self, random: f32) -> [f32; 4] {
            self.air_flow(random)
        }

        fn spawn_processing_particles(&self, host: &mut dyn ServerHost, level: LevelRef, at: [f64; 3]) {
            if level.with_random(host, |random| random.next_int_bound(8)) != Some(0) {
                return;
            }
            let Some(keys) = PARTICLES.get() else { return };
            for particle in self.particles() {
                let Some(&key) = keys.get(particle.id) else { continue };
                let options = match particle.dust {
                    Some(color) => ParticleOptions::dust(key, rgb(color), 1.0),
                    None => ParticleOptions::simple(key),
                };
                if particle.centred {
                    level.send_particles(host, &options, None, [at[0], at[1] + 0.45, at[2]], [0.0; 3], 0.0, 0);
                    continue;
                }
                let Some(pos) = level.with_random(host, |random| {
                    let x = f64::from((random.next_float() - 0.5) * 0.5);
                    let z = f64::from((random.next_float() - 0.5) * 0.5);
                    [at[0] + x, at[1] + 0.5, at[2] + z]
                }) else {
                    continue;
                };
                // Count 0 sends `(0, 1/8, 0)` as the particle's velocity, as `addParticle` does.
                level.send_particles(host, &options, None, pos, [0.0, 0.125, 0.0], 1.0, 0);
            }
        }

        fn affect_entity(&self, host: &mut dyn ServerHost, level: LevelRef, entity: EntityRef) {
            let kind = entity.kind(host).and_then(|key| key.id(host));
            let kind = kind.as_ref().map(|name| name.as_str());
            match self {
                Self::Freezing => {
                    if host.living(entity).is_some_and(|living| living.can_freeze(host) == Some(true))
                        && let Some(ticks) = entity.ticks_frozen(host)
                    {
                        entity.set_ticks_frozen(host, frozen_ticks(ticks));
                    }
                    if matches!(kind, Some("minecraft:enderman" | "minecraft:blaze")) {
                        entity.hurt(host, "minecraft:freeze", 8.0, None, None);
                    }
                    if entity.is_on_fire(host) == Some(true) {
                        entity.extinguish_fire(host);
                        let pitch = level.with_random(host, |random| 1.6 + (random.next_float() - random.next_float()) * 0.4);
                        if let Some(pos) = entity.position(host) {
                            // `entity.blockPosition()`: the sound plays at the block's corner, as upstream.
                            let at = pos.map(f64::floor);
                            level.play_sound(host, "minecraft:block.fire.extinguish", at, SoundSource::Neutral, 0.7, pitch.unwrap_or(1.6), None);
                        }
                    }
                }
                Self::Sanding => {}
                Self::Seething => {
                    if kind == Some("minecraft:blaze")
                        && let Some(living) = host.living(entity)
                    {
                        living.heal(host, 2.0);
                    }
                    if entity.fire_immune(host) == Some(false) {
                        // `Entity.lavaHurt`.
                        let ticks = lava_fire_ticks(entity.fire_ticks(host).unwrap_or_default());
                        entity.set_remaining_fire_ticks(host, ticks);
                        if entity.hurt(host, "minecraft:lava", 4.0, None, None) == Some(true) {
                            let pitch = level.with_random(host, |random| 2.0 + random.next_float() * 0.4);
                            entity.play_sound(host, "minecraft:entity.generic.burn", 0.4, pitch.unwrap_or(2.0));
                        }
                    }
                }
                Self::DragonBreathing => {
                    let Some(living) = host.living(entity) else { return };
                    entity.hurt(host, "minecraft:dragon_breath", 1.0, None, None);
                    let Some(from) = entity.position(host) else { return };
                    let Some(target) = level.with_random(host, |random| {
                        teleport_target(from, random.next_double(), random.next_int_bound(32), random.next_double())
                    }) else {
                        return;
                    };
                    if living.random_teleport(host, target, None) {
                        entity.game_event(host, "minecraft:teleport");
                        if entity.is_silent(host) != Some(true) {
                            let source = entity.sound_source(host).unwrap_or(SoundSource::Neutral);
                            level.play_sound(host, "minecraft:entity.enderman.teleport", from, source, 1.0, 1.0, None);
                            entity.play_sound(host, "minecraft:entity.enderman.teleport", 1.0, 1.0);
                        }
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
    use mod_api::serde_json::{self, Value};

    fn tag_values(json: &str) -> Vec<String> {
        let tag: Value = serde_json::from_str(json).unwrap();
        tag["values"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_owned()).collect()
    }

    #[test]
    fn ids_and_priorities_match_upstream() {
        assert_eq!(FANS.map(Fan::id), ["dndesires:dragon_breathing", "dndesires:sanding", "dndesires:freezing", "dndesires:seething"]);
        assert_eq!(FANS.map(Fan::priority), [1500, 1000, 1100, 1200]);
        for fan in FANS {
            assert!(fan.priority() > 400, "{fan:?} beats splashing");
            assert!(crate::engine::DNDESIRES_RECIPE_TYPES.contains(&fan.id()), "{fan:?} has a recipe type");
        }
    }

    #[test]
    fn catalyst_tags_ship_with_upstream_values() {
        let tags = [
            (Fan::Freezing, include_str!("../data/dndesires/tags/block/fan_processing_catalysts/freezing.json"), &["dndesires:freezing_sail", "minecraft:powder_snow"][..]),
            (Fan::Sanding, include_str!("../data/dndesires/tags/block/fan_processing_catalysts/sanding.json"), &["dndesires:sanding_sail", "#minecraft:sand"]),
            (Fan::Seething, include_str!("../data/dndesires/tags/block/fan_processing_catalysts/seething.json"), &["dndesires:seething_sail", "create:blaze_burner"]),
            (
                Fan::DragonBreathing,
                include_str!("../data/dndesires/tags/block/fan_processing_catalysts/dragon_breathing.json"),
                &["dndesires:dragon_breathing_sail", "minecraft:dragon_wall_head", "minecraft:dragon_egg"],
            ),
        ];
        for (fan, json, values) in tags {
            assert_eq!(tag_values(json), values, "{fan:?}");
            assert!(FAN_TRANSPARENT.contains(&format!("#{}", fan.catalyst_tag()).as_str()), "{fan:?}");
        }
        assert_eq!(DRAGON_SUPPORT, "dndesires:fan_catalysts_dragon_support");
        assert_eq!(tag_values(include_str!("../data/dndesires/tags/block/fan_catalysts_dragon_support.json")), ["dndesires:industrial_fan"]);
        assert_eq!(FAN_TRANSPARENT.iter().filter(|id| id.ends_with("_sail")).count(), 8);
    }

    #[test]
    fn catalyst_rules_follow_upstream() {
        assert!(seething_heat_ok(None));
        assert!(seething_heat_ok(Some("seething")));
        for heat in ["none", "smouldering", "fading", "kindled"] {
            assert!(!seething_heat_ok(Some(heat)), "{heat}");
        }
        assert_eq!(wall_head_support([0, 64, 0], "north"), Some([0, 64, 1]));
        assert_eq!(wall_head_support([0, 64, 0], "east"), Some([-1, 64, 0]));
        assert_eq!(wall_head_support([0, 64, 0], "up"), None);
    }

    #[test]
    fn air_flow_and_particles_match_upstream() {
        let close = |a: [f32; 4], b: [f32; 4]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6);
        let [r, g, b] = rgb(0x64_C9FD);
        assert!(close(Fan::Seething.air_flow(0.0), [r, g, b, 1.0]));
        let [r, g, b] = rgb(0xC2_1BF5);
        assert!(close(Fan::DragonBreathing.air_flow(1.0), [r, g, b, 1.0]));
        assert_eq!(Fan::Sanding.particles().len(), 4);
        assert_eq!(Fan::Freezing.particles()[0].dust, Some(0xDD_E8FF));
        let centred: Vec<_> = FANS.iter().flat_map(|fan| fan.particles()).filter(|p| p.centred).collect();
        assert_eq!(centred.len(), 1);
        assert_eq!(centred[0].id, "minecraft:soul_fire_flame");
    }

    #[test]
    fn entity_effects_follow_upstream() {
        assert_eq!(frozen_ticks(0), 3);
        assert_eq!(frozen_ticks(141), 143);
        assert_eq!(frozen_ticks(i32::MAX), 143);
        assert_eq!(lava_fire_ticks(20), 300);
        assert_eq!(lava_fire_ticks(400), 400);
        assert_eq!(teleport_target([0.0, 64.0, 0.0], 0.0, 0, 1.0), [-16.0, 48.0, 16.0]);
        assert_eq!(teleport_target([0.0, 64.0, 0.0], 0.5, 31, 0.5), [0.0, 79.0, 0.0]);
    }
}
