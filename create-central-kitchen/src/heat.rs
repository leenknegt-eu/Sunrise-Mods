//! Create's heat levels for Farmer's Delight's cooking pot and skillet.
//!
//! Upstream's `HeatableBlockEntityMixin` makes a Farmer's Delight heat source with a Create
//! `BoilerHeater` heated while its heat is at least 0 (so a blaze burner with no blaze level
//! gives no heat), and `CookingPotBlockEntityMixin`/`SkilletBlockEntityMixin` add the heater's
//! positive heat to the cook time each tick (a kindled blaze burner 1, a seething one 2), from
//! the block below or, through a heat conductor, two below. The Farmer's Delight port applies
//! those rules in its own ticks (`ported_farmersdelight::api::heat`); this mod registers the
//! heat reader it asks, which reads Create's heat with `create::api::boiler::find_heat`
//! (create-sunrise #1077).

/// Create's passive heater tag. Create's `BoilerHeater` registry gives every block in it a
/// heater, and this mod adds `#farmersdelight:heat_sources` to it.
pub const PASSIVE_BOILER_HEATERS: &str = "create:passive_boiler_heaters";

/// Create's blaze burner, whose heater Create registers by block.
pub const BLAZE_BURNER: &str = "create:blaze_burner";

/// The reader's answer from Create's heat for a block and whether the block has a Create
/// heater at all. `find_heat` answers `NO_HEAT` both for a heater that gives none and for a
/// block without one, where upstream's `BoilerHeater.REGISTRY.get` tells them apart (`null`):
/// a block with no heater must answer `None`, so the Farmer's Delight rules look through a
/// conductor below it and keep the `lit` rule.
pub fn reader_answer(heat: f32, has_heater: bool) -> Option<f32> {
    (has_heat(heat) || has_heater).then_some(heat)
}

/// Whether a block state string (`create:blaze_burner[blaze=kindled]`) is of block `id`.
pub fn names_block(state: &str, id: &str) -> bool {
    state.split('[').next() == Some(id)
}

/// A heat of 0 or more (`BoilerHeater.PASSIVE_HEAT` and up) comes only from a heater.
fn has_heat(heat: f32) -> bool {
    heat >= 0.0
}

/// Registers the heat reader with the Farmer's Delight port. Called from
/// [`crate::CentralKitchen::register`].
///
/// Not compiled for `cargo test`: `create` and `ported_farmersdelight` are supplied by
/// `cargo sunrise-mod check/build --with`. [`reader_answer`] is tested on its own.
#[cfg(not(test))]
pub fn register() {
    use mod_api::{BlockKey, Identifier};
    use ported_farmersdelight::api::heat::{self, HeatQuery};

    fn in_block_tag(query: &HeatQuery<'_>, tag: &str) -> bool {
        let host = query.host();
        let Ok(id) = Identifier::parse(tag) else {
            return false;
        };
        host.tags()
            .key(&id)
            .map(|key| key.typed::<BlockKey>())
            .and_then(|key| query.state.is_in_tag(host.tags(), key))
            == Some(true)
    }

    fn create_heat(query: &HeatQuery<'_>) -> Option<f32> {
        let heat = create::api::boiler::find_heat(query.host(), query.level, query.pos);
        if has_heat(heat) {
            return Some(heat);
        }
        let state = query.host().block_state_string(query.state);
        let has_heater = state.as_deref().is_some_and(|s| names_block(s, BLAZE_BURNER))
            || in_block_tag(query, PASSIVE_BOILER_HEATERS);
        reader_answer(heat, has_heater)
    }

    heat::register_reader(create_heat);
}

#[cfg(test)]
mod tests {
    use super::*;

    const NO_HEAT: f32 = -1.0;
    const PASSIVE_HEAT: f32 = 0.0;

    #[test]
    fn heaters_answer_with_their_heat() {
        assert_eq!(reader_answer(2.0, true), Some(2.0), "seething burner");
        assert_eq!(reader_answer(1.0, true), Some(1.0), "kindled burner");
        assert_eq!(reader_answer(PASSIVE_HEAT, true), Some(0.0), "lit campfire");
        assert_eq!(
            reader_answer(NO_HEAT, true),
            Some(NO_HEAT),
            "a burner with no blaze level or an unlit stove gives no heat"
        );
    }

    #[test]
    fn a_block_without_a_heater_answers_nothing() {
        assert_eq!(reader_answer(NO_HEAT, false), None, "a hopper or a chute");
    }

    #[test]
    fn state_strings_name_their_block() {
        assert!(names_block("create:blaze_burner[blaze=seething]", BLAZE_BURNER));
        assert!(names_block("create:blaze_burner", BLAZE_BURNER));
        assert!(!names_block("create:lit_blaze_burner[flame_type=regular]", BLAZE_BURNER));
        assert!(!names_block("create:blaze_burner_x", BLAZE_BURNER));
    }

    #[test]
    fn ids_are_namespaced_block_and_tag_ids() {
        for id in [PASSIVE_BOILER_HEATERS, BLAZE_BURNER] {
            let (namespace, path) = id.split_once(':').expect("namespace:path");
            assert_eq!(namespace, "create", "{id}");
            assert!(!path.is_empty(), "{id}");
        }
    }
}
