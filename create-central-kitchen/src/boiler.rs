//! Farmer's Delight's stove as a Create boiler heater.
//!
//! Upstream's `BlockHelperMixin` patches Create's `BlockHelper.isNotUnheated`: a block in
//! Farmer's Delight's `heat_sources` tag that has a `lit` property is a heater only while it
//! is lit. Sunrise's boiler reads the `create:passive_boiler_heaters` tag (this mod adds
//! Farmer's Delight's heat sources to it) but its `BlockHelper` equivalent knows only
//! campfires and blaze burners, so the stove gets a heater registration of its own through
//! `create::api::boiler` (create-sunrise #837). A block's own registration is asked before
//! the passive tag, so an unlit stove gives no heat.

/// The block the heater is registered for: Farmer's Delight's stove, the only Farmer's
/// Delight heat source with a `lit` property.
pub const STOVE: &str = "farmersdelight:stove";

/// The heat source tag upstream checks before patching `isNotUnheated`.
pub const HEAT_SOURCES: &str = "farmersdelight:heat_sources";

/// One stove's answer as a boiler heater, from what the rule needs: whether the block is in
/// `#farmersdelight:heat_sources` and, if the state has one, its `lit` property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heat {
    /// `BoilerHeater.NO_HEAT`.
    None,
    /// `BoilerHeater.PASSIVE_HEAT`.
    Passive,
}

/// `BlockHelper.isNotUnheated` for a Farmer's Delight heat source: passive heat when the
/// block is in the tag and no `lit` property is false. A state without the property is
/// heated, as the tag says.
pub fn stove_heat(in_heat_sources: bool, lit: Option<bool>) -> Heat {
    if in_heat_sources && lit.unwrap_or(true) {
        Heat::Passive
    } else {
        Heat::None
    }
}

/// Registers the stove's heater. Called from [`crate::CentralKitchen::register`].
///
/// Not compiled for `cargo test`: the `create` crate is supplied by
/// `cargo sunrise-mod check/build --with` and is not a dependency a plain `cargo test`
/// can link. [`stove_heat`] is tested on its own.
#[cfg(not(test))]
pub fn register() {
    use create::api::boiler::{self, HeaterQuery, NO_HEAT, PASSIVE_HEAT};
    use mod_api::{BlockKey, Identifier, Tags};

    fn in_heat_sources(query: &HeaterQuery<'_>) -> Option<bool> {
        let id = Identifier::parse(HEAT_SOURCES).ok()?;
        let tag = query.host().tags().key(&id)?.typed::<BlockKey>();
        query.state.is_in_tag(query.host().tags(), tag)
    }

    fn heat(query: &HeaterQuery<'_>) -> f32 {
        let in_tag = in_heat_sources(query).unwrap_or(false);
        let lit = query.property("lit").map(|value| value != "false");
        match stove_heat(in_tag, lit) {
            Heat::None => NO_HEAT,
            Heat::Passive => PASSIVE_HEAT,
        }
    }

    // A valid id outside `create:` and `minecraft:`, so the registration cannot fail.
    let _ = boiler::register_heater(STOVE, heat);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stove_is_heated_unless_unlit() {
        assert_eq!(stove_heat(true, Some(true)), Heat::Passive);
        assert_eq!(stove_heat(true, Some(false)), Heat::None);
        assert_eq!(
            stove_heat(true, None),
            Heat::Passive,
            "a heat source without lit stays heated"
        );
    }

    #[test]
    fn stove_outside_the_heat_source_tag_gives_nothing() {
        assert_eq!(stove_heat(false, Some(true)), Heat::None);
        assert_eq!(stove_heat(false, None), Heat::None);
    }

    #[test]
    fn ids_are_namespaced_block_and_tag_ids() {
        assert_eq!(STOVE, "farmersdelight:stove");
        assert_eq!(HEAT_SOURCES, "farmersdelight:heat_sources");
        for id in [STOVE, HEAT_SOURCES] {
            let (namespace, path) = id.split_once(':').expect("namespace:path");
            assert!(!namespace.is_empty() && !path.is_empty(), "{id}");
        }
    }
}
