//! The load conditions the upstream jar's data uses.
//!
//! Create: Food registers `createfood:enabled` (its registry condition), and its
//! NeoForge data uses NeoForge's boolean `neoforge:false` on recipes it disables.
//! The game knows neither name, so recipes carrying them refuse to load; this
//! mod registers both: `enabled` answers from the declared content and the
//! default addon `hide_items`, and `false` never holds.

use mod_api::{ConditionError, LoadCondition, Registrar};

/// `createfood:enabled`: whether the named registry entry is registered and not hidden.
pub struct Enabled;

impl LoadCondition for Enabled {
    fn test(&self, args: &mod_api::serde_json::Value) -> Result<bool, ConditionError> {
        let id = args
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ConditionError::new("createfood:enabled needs an id"))?;
        // A namespaced id names another mod's entry. Without a game host the
        // registry cannot be asked, so assume it exists; the recipe then fails
        // on its own missing item if it does not.
        if id.contains(':') {
            return Ok(true);
        }
        if crate::registry_ids::HIDDEN.binary_search(&id).is_ok() {
            return Ok(false);
        }
        Ok(crate::registry_ids::ENABLED.binary_search(&id).is_ok())
    }
}

/// `neoforge:false`: the condition never holds, as NeoForge's boolean false.
pub struct Never;

impl LoadCondition for Never {
    fn test(&self, _args: &mod_api::serde_json::Value) -> Result<bool, ConditionError> {
        Ok(false)
    }
}

/// Registers both conditions.
pub fn register(r: &mut dyn Registrar) {
    r.register_load_condition("createfood:enabled", Enabled);
    r.register_load_condition("neoforge:false", Never);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(id: &str) -> mod_api::serde_json::Value {
        mod_api::serde_json::json!({"id": id})
    }

    #[test]
    fn enabled_answers_from_the_declared_content() {
        assert_eq!(Enabled.test(&args("apple_cream_cake")), Ok(true));
        assert_eq!(Enabled.test(&args("not_a_thing")), Ok(false));
        assert_eq!(Enabled.test(&args("create:sturdy_sheet")), Ok(true));
        assert_eq!(Enabled.test(&args("ube_cake_base")), Ok(false));
    }

    #[test]
    fn a_missing_id_is_an_error() {
        assert!(Enabled.test(&mod_api::serde_json::json!({})).is_err());
        assert!(Enabled.test(&mod_api::serde_json::json!({"id": 3})).is_err());
    }

    #[test]
    fn enabled_ids_are_sorted_and_hidden_ones_left_out() {
        let enabled = crate::registry_ids::ENABLED;
        assert!(enabled.windows(2).all(|w| w[0] < w[1]));
        for id in crate::registry_ids::HIDDEN {
            assert!(enabled.binary_search(id).is_err(), "{id} is hidden but enabled");
        }
    }

    #[test]
    fn neoforge_false_never_holds() {
        assert_eq!(Never.test(&mod_api::serde_json::json!({})), Ok(false));
    }
}
