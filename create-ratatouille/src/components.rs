//! The mod's custom item data components (`CRDataComponents`).

use mod_api::{Component, Tag};

/// `CRDataComponents.COLLECTING_CHILLNESS`: an integer on a stack under a frozen block,
/// counted up to [`blocks::frozen::MAX_CHILLNESS`](crate::blocks::frozen::MAX_CHILLNESS).
pub const COLLECTING_CHILLNESS: &str = "ratatouille:collecting_chillness";

/// The typed read and write of [`COLLECTING_CHILLNESS`], persisted and synced as a plain int.
pub struct CollectingChillness;

impl Component for CollectingChillness {
    type Value = i32;

    fn id(&self) -> &str {
        COLLECTING_CHILLNESS
    }

    fn decode(&self, value: &Tag) -> Option<i32> {
        match value {
            Tag::Int(value) => Some(*value),
            _ => None,
        }
    }

    fn encode(&self, value: i32) -> Tag {
        Tag::Int(value)
    }
}
