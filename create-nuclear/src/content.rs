//! The mod's own registrations: fluids, the radiation attribute, damage
//! types and the radiation attachment.
//!
//! Blocks and items are declared in `data/createnuclear/sunrise/`; this file
//! holds what only code can declare.

use mod_api::{AttachmentDescriptor, Registrar, RegistrationContext, WorldFluid};

/// The irradiated-resistance attribute (`CNAttributes.IRRADIATED_RESISTANCE`),
/// a 0..1 fraction.
pub const IRRADIATED_RESISTANCE: &str = "createnuclear:generic.irradiated_resistance";

/// Register fluids and attributes.
pub fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    // `CNFluids`: uranium and thorium tick every 15 with a drop-off of 2,
    // liquid nitrogen every 10 with a drop-off of 5; all spread 6.
    let mut uranium = WorldFluid::default();
    uranium.tick_delay = 15;
    uranium.drop_off = 2;
    uranium.slope_find_distance = 6;
    let _ = r.declare_world_fluid("uranium", uranium.clone());

    let mut thorium = WorldFluid::default();
    thorium.tick_delay = 15;
    thorium.drop_off = 2;
    thorium.slope_find_distance = 6;
    let _ = r.declare_world_fluid("thorium", thorium);

    let mut nitrogen = WorldFluid::default();
    nitrogen.tick_delay = 10;
    nitrogen.drop_off = 5;
    nitrogen.slope_find_distance = 6;
    let _ = r.declare_world_fluid("nitrogen", nitrogen);

    // `CNDamageTypes`: both keys are resolved in the level where the hurt
    // runs; the jar's data defines them.
    let _ = r.damage_type_key("radiation");
    let _ = r.damage_type_key("fan_radiation");

    // `CNAttributes`: ranged 0..1, synced.
    let _ = r.declare_attribute(
        "generic.irradiated_resistance",
        0.0,
        0.0,
        1.0,
        true,
        mod_api::Sentiment::Positive,
        mod_api::AttributeTooltip {
            display: mod_api::AttributeDisplay::Percentage,
            base_modifier: None,
        },
    );

    // `CommonEvents.onEntityAttribute` adds it to every living entity; the API
    // modifies attributes per entity type, so the player (the entity the armour
    // and effects are for) gets it.
    let _ = r.modify_entity_attributes(
        "minecraft:player",
        vec![(IRRADIATED_RESISTANCE.to_owned(), Some(0.0))],
    );
}

/// Register the radiation attachment. Called from [`register`]'s sibling in
/// the hooks because attachments are submitted on the registrar too.
pub fn register_attachment(r: &mut dyn Registrar) {
    let descriptor = AttachmentDescriptor::new(
        "createnuclear:radiation",
        crate::radiation::RadiationData::default,
    )
    .serialize(crate::radiation::RADIATION_CODEC)
    .sync(crate::radiation::RADIATION_SYNC_CODEC);
    match r.register_attachment_type(descriptor) {
        Ok(key) => {
            // Each registration pass issues its own key; the latest replaces
            // the earlier one in the module's static.
            crate::radiation::install_key(key);
        }
        Err(e) => log::error!("createnuclear: the radiation attachment was refused: {e}"),
    }
}
