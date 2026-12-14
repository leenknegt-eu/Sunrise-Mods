//! The mod's content ids, the same as upstream's (assets come from the player's jar).
//!
//! Some are only named by the shipped data files and the docs.
#![allow(dead_code)]

/// The Slicer block and its block entity.
pub const SLICER: &str = "sliceanddice:slicer";
/// The Sprinkler block and its block entity.
pub const SPRINKLER: &str = "sliceanddice:sprinkler";
/// The Sprinkler's floor-only item.
pub const FLOOR_SPRINKLER: &str = "sliceanddice:floor_sprinkler";
/// Liquid Fertilizer.
pub const FERTILIZER: &str = "sliceanddice:fertilizer";
/// The Fertilizer bucket.
pub const FERTILIZER_BUCKET: &str = "sliceanddice:fertilizer_bucket";
/// The Slicer's cutting recipe type and serializer.
pub const CUTTING: &str = "sliceanddice:cutting";
/// The `sliceanddice:sprinkler` datapack registry the definitions live in.
pub const SPRINKLER_REGISTRY: &str = "sliceanddice:sprinkler";

/// Items the Slicer accepts in its tool slot (upstream's `allowed_tools` tag).
pub const ALLOWED_TOOLS: &str = "sliceanddice:allowed_tools";
/// Blocks the Fertilizer sprinkler leaves alone (upstream's `fertilizer_blacklist` tag).
pub const FERTILIZER_BLACKLIST: &str = "sliceanddice:fertilizer_blacklist";
/// Fluids the Sprinkler treats as water (upstream's `moisturizing` tag).
pub const MOISTURIZING: &str = "sliceanddice:moisturizing";
/// Fluids the Sprinkler treats as hot (upstream's `burning` tag).
pub const BURNING: &str = "sliceanddice:burning";
/// Fluids the fertilizing Sprinkler accepts (upstream's `fertilizer` tag).
pub const FERTILIZER_FLUIDS: &str = "sliceanddice:fertilizer";
