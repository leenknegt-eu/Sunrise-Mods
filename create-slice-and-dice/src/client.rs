//! Standalone (partial) models: registered in `standalone_models`, resolved in
//! `model_baking_completed`, drawn by the block entity submits.

use mod_api::{ClientHost, Identifier, ModelRef, StandaloneModelsEvent};
use std::sync::Mutex;

/// The Sprinkler's floor head.
pub const SPRINKLER_HEAD: &str = "sliceanddice:block/sprinkler/floor/head";
/// The Slicer's cutting head.
pub const SLICER_HEAD: &str = "sliceanddice:block/slicer/head";

/// Every standalone model the mod draws.
pub const MODELS: &[&str] = &[SPRINKLER_HEAD, SLICER_HEAD];

static RESOLVED: Mutex<Vec<(&'static str, ModelRef)>> = Mutex::new(Vec::new());

/// Asks the game to bake each model no blockstate names.
pub fn register_models(event: &mut StandaloneModelsEvent<'_>) {
    for id in MODELS {
        event.register_model(*id);
    }
}

/// Looks the models up again after a resource load.
pub fn resolve_models(host: &dyn ClientHost) {
    let assets = host.render_assets();
    let resolved: Vec<_> = MODELS
        .iter()
        .filter_map(|id| {
            let ident = Identifier::parse(id).ok()?;
            Some((*id, assets.model(&ident).ok()?))
        })
        .collect();
    *RESOLVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = resolved;
}

/// The resolved model `id`.
pub fn model(id: &str) -> Option<ModelRef> {
    RESOLVED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, model)| *model)
}
