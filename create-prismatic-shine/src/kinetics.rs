//! The encased shafts and cogwheels: one block entity type whose blocks act as Create's own
//! encased forms (`create::api::blocks::acts_as`, `create::api` PR4), so Create gives them its
//! kinetic network, wrench rules and turning drawing.

use crate::content;
use mod_api::Registrar;

pub fn register(r: &mut dyn Registrar) {
    let kind = r
        .block_entity_type("encased_kinetic")
        .blocks(&content::ENCASED)
        .build();
    #[cfg(not(test))]
    for id in content::ENCASED {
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
