//! The encased shafts and cogwheels: three block entity types (shaft, small cog, large cog)
//! whose blocks act as Create's own encased forms (`create::api::blocks::acts_as`,
//! `create::api` PR4), so Create gives them its kinetic network, wrench rules and turning
//! drawing.

use crate::content;
use mod_api::Registrar;

pub fn register(r: &mut dyn Registrar) {
    for (name, blocks) in [
        ("glass_encased_shaft", &content::SHAFTS[..]),
        ("glass_encased_cog", &content::COGWHEELS[..]),
        ("glass_encased_large_cog", &content::LARGE_COGWHEELS[..]),
    ] {
        let kind = r.block_entity_type(name).blocks(blocks).build();
        #[cfg(not(test))]
        for id in blocks {
            let Some(create_block) = content::create_block_for(id) else {
                continue;
            };
            if let Err(error) = create::api::blocks::acts_as(r, id, &kind, create_block) {
                log::error!("{id} does not act as {create_block}: {error}");
            }
        }
        #[cfg(test)]
        let _ = &kind;
    }
}
