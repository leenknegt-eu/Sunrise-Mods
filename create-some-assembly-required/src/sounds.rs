//! The mod's sound events (J/registry/ModSoundEvents.java and its `sounds.json`).
//!
//! Upstream registers five sound events that only alias vanilla sound files with a
//! fixed pitch and volume. The port ships no audio, so each maps to the vanilla event
//! whose files upstream's `sounds.json` names, with the same pitch and volume.

/// The vanilla event and the volume and pitch for one of the mod's sound ids.
pub fn resolve(id: &str, pitch: f32) -> (&'static str, f32, f32) {
    match id {
        "someassemblyrequired:block.sandwich.add_item.generic" => {
            ("minecraft:block.wool.break", 1.0, pitch * 1.5)
        }
        "someassemblyrequired:block.sandwich.add_item.wet" => {
            ("minecraft:entity.fish.flop", 0.6, pitch * 0.9)
        }
        "someassemblyrequired:block.sandwich.add_item.moist" => {
            ("minecraft:block.honey_block.break", 1.0, pitch * 1.5)
        }
        "someassemblyrequired:block.sandwich.add_item.slimy" => {
            ("minecraft:entity.ink_sac.use", 1.0, pitch * 1.3)
        }
        "someassemblyrequired:block.sandwich.add_item.leafy" => {
            ("minecraft:block.azalea_leaves.break", 0.85, pitch)
        }
        // A sound the game does not know plays nothing, as an unknown event does.
        _ => ("minecraft:intentionally_empty", 1.0, pitch),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_upstream_sound_maps_to_a_vanilla_event() {
        for id in [
            "someassemblyrequired:block.sandwich.add_item.generic",
            "someassemblyrequired:block.sandwich.add_item.wet",
            "someassemblyrequired:block.sandwich.add_item.moist",
            "someassemblyrequired:block.sandwich.add_item.slimy",
            "someassemblyrequired:block.sandwich.add_item.leafy",
        ] {
            let (sound, volume, pitch) = resolve(id, 1.0);
            assert_ne!(sound, "minecraft:intentionally_empty", "{id}");
            assert!(volume > 0.0 && pitch > 0.0);
        }
    }

    #[test]
    fn the_apply_pitch_scales_the_fixed_pitch() {
        let (_, _, quiet) = resolve("someassemblyrequired:block.sandwich.add_item.generic", 1.0);
        let (_, _, loud) = resolve("someassemblyrequired:block.sandwich.add_item.generic", 1.2);
        assert!(loud > quiet);
        assert!((loud - 1.8).abs() < 1e-6);
    }

    #[test]
    fn an_unknown_sound_is_silent() {
        assert_eq!(
            resolve("someassemblyrequired:unknown", 1.0).0,
            "minecraft:intentionally_empty"
        );
    }
}
