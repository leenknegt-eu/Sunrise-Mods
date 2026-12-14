//! Small shared helpers for reading block states and block-entity payloads.

use crate::contents::Layer;
use mod_api::*;

/// The key of the sandwich's stored contents.
pub const SANDWICH_KEY: &str = "Sandwich";

/// The layers saved in a block entity's payload.
pub fn be_layers(data: &Compound) -> Vec<Layer> {
    match data.get(&SANDWICH_KEY.into()) {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|entry| match entry {
                Tag::Compound(nbt) => Some(Layer::new(nbt.clone())),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// The saved tag for a layer list.
pub fn layers_to_tag(layers: &[Layer]) -> Tag {
    crate::contents::layers_tag(layers)
}

/// Write `layers` into the block entity's payload and sync it to clients.
/// An empty list removes the key (the block is removed by the caller).
pub fn be_set_layers(
    host: &mut dyn ServerHost,
    entity: BlockEntityRef,
    layers: &[Layer],
) -> Result<(), BlockEntityError> {
    let mut data = Compound::new();
    if !layers.is_empty() {
        data.insert(SANDWICH_KEY.into(), layers_to_tag(layers));
    }
    entity.merge_data(host, data)?;
    entity.set_changed(host)?;
    let _ = entity.sync(host);
    Ok(())
}
