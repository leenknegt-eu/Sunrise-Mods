//! Tag lookups by name through the typed `Tags` service.
//!
//! The raw string helpers (`Host::block_in_tag`) are gone in this SDK generation: a tag is
//! resolved to a `TagKey` once (`Tags::key`) and bound to its registry (`TagKey::typed`).
//! These helpers do that per call, which is what the old host-side string lookup did too.
//! Hot paths can resolve their keys once in `Hooks::register` (`Registrar::tag_key`) and keep
//! them; a key stays valid across data reloads.
use mod_api::*;

/// Whether `block` is in the block tag named `tag` (`BlockState.is(TagKey)`).
pub fn block_in_tag(tags: &dyn Tags, block: BlockKey, tag: &str) -> Option<bool> {
    let id = Identifier::parse(tag).ok()?;
    let key: TagKey<BlockKey> = tags.key(&id)?.typed();
    tags.block_in_tag(block, key)
}
