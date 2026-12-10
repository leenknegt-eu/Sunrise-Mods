//! The mod's own data load conditions (`BnbFeatureEnabledCondition`,
//! `BnbFeatureItemEnabledCondition`).
//!
//! The port has no config, so every feature is on (as upstream is in a dev environment) and
//! both conditions hold. Registering them also lets the player's jar data that names them
//! load, which the 26.3 data loader requires even for files a recipe filter later removes.

use mod_api::{ConditionError, LoadCondition, Registrar};

/// `bits_n_bobs:feature_enabled`: holds for every feature.
pub struct FeatureEnabled;

impl LoadCondition for FeatureEnabled {
    fn test(&self, _: &mod_api::serde_json::Value) -> Result<bool, ConditionError> {
        Ok(true)
    }
}

/// `bits_n_bobs:feature_item_enabled`: holds for every item.
pub struct FeatureItemEnabled;

impl LoadCondition for FeatureItemEnabled {
    fn test(&self, _: &mod_api::serde_json::Value) -> Result<bool, ConditionError> {
        Ok(true)
    }
}

pub fn register(r: &mut dyn Registrar) {
    r.register_load_condition("bits_n_bobs:feature_enabled", FeatureEnabled);
    r.register_load_condition("bits_n_bobs:feature_item_enabled", FeatureItemEnabled);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_feature_condition_holds() {
        let value = mod_api::serde_json::json!({"type": "bits_n_bobs:feature_enabled", "feature": "chairs"});
        assert_eq!(FeatureEnabled.test(&value), Ok(true));
        let value = mod_api::serde_json::json!({"type": "bits_n_bobs:feature_item_enabled", "item": "bits_n_bobs:chain_pulley"});
        assert_eq!(FeatureItemEnabled.test(&value), Ok(true));
    }
}
