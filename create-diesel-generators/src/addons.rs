//! What the port's blocks are to Create's own machines: a heater under a boiler, a canister under
//! a spout, a Display Link's source, a girder family and what a schematicannon pays for them.

use crate::fuel::Upgrade;
use crate::machines::{DIESEL_ENGINE, DISTILLATION_TANK, GIRDER_SHAFT};
use mod_api::{Compound, Tag};

/// The Burner's data key for what its flame gives (`BurnerBlockEntity.heat`).
pub const HEAT: &str = "Heat";

/// The heat a boiler gets of a Burner (`BoilerHeater`): its flame's while lit, else none (-1).
pub fn boiler_heat(lit: bool, data: Option<&Compound>) -> f32 {
    match data.and_then(|d| d.get(&HEAT.into())) {
        Some(Tag::Float(bits)) if lit => {
            let heat = f32::from_bits(*bits);
            if heat.is_finite() && heat >= 0.0 { heat } else { -1.0 }
        }
        _ => -1.0,
    }
}

/// The items a schematicannon puts these blocks up with (`ISpecialBlockItemRequirement`); `None`
/// leaves the block to Create's own price.
pub fn required_items(block: &str, data: Option<&Compound>) -> Option<Vec<(String, u32)>> {
    let one = |id: &str| (id.to_owned(), 1);
    match block {
        // Upstream asks for Create's metal girder here, not its own.
        GIRDER_SHAFT => Some(vec![one("create:shaft"), one("create:metal_girder")]),
        DISTILLATION_TANK => Some(vec![
            one("create:fluid_tank"),
            one("createdieselgenerators:distillation_controller"),
        ]),
        DIESEL_ENGINE => {
            let mut items = vec![one(DIESEL_ENGINE)];
            if let Some(Tag::String(upgrade)) = data.and_then(|d| d.get(&"Upgrade".into())) {
                items.extend(Upgrade::from_id(&upgrade.to_string_lossy()).item().map(one));
            }
            Some(items)
        }
        _ => None,
    }
}

#[cfg(not(test))]
pub use glue::register;

#[cfg(not(test))]
mod glue {
    use super::*;
    use crate::machines::{ANDESITE_GIRDER, BURNER, CANISTER, PUMPJACK_HOLE};
    use crate::pumpjack;
    use create::api::blocks::register_girder;
    use create::api::boiler::{HeaterQuery, register_heater};
    use create::api::display::{DisplaySource, SourceQuery, register_source};
    use create::api::schematics::{ItemRequirement, RequirementQuery, register_item_requirement};
    use create::api::spouting::{Behaviour, Fill, register_block};
    use mod_api::{
        FLUIDS, FluidResource, FluidStack, HostTransaction, Registrar, ResourceHandler, ServerHost,
        TransactionContext,
    };

    fn burner_heat(q: &HeaterQuery<'_>) -> f32 {
        let data = q
            .host()
            .block_entity(q.level(), q.pos())
            .and_then(|be| be.data(q.host()));
        boiler_heat(q.property("lit") == Some("true"), data.as_ref())
    }

    /// `SpoutCanisterFilling`: all the spout has, as far as the canister takes it.
    fn fill_canister(host: &mut dyn ServerHost, fill: &Fill, simulate: bool) -> u32 {
        let Some(fluid) = host.fluid_key(fill.fluid) else {
            return 0;
        };
        let mut taken = 0;
        let _ = host.transaction(|host, tx: &TransactionContext| {
            let Some(tank) = fill.level.capability(host, &FLUIDS, fill.target, None) else {
                return Err(());
            };
            let resource = FluidResource::of(&FluidStack::new(fluid, 1));
            taken = tank.insert(host, tx, &resource, fill.available).unwrap_or(0);
            if simulate || taken == 0 { Err(()) } else { Ok(()) }
        });
        taken
    }

    fn oil_amount(q: &SourceQuery<'_>) -> Vec<String> {
        q.level
            .block_state(q.host, q.pos)
            .filter(|s| s.block().id(q.host) == Some(PUMPJACK_HOLE))
            .and_then(|_| q.host.block_entity(q.level, q.pos)?.data(q.host))
            .map(|data| pumpjack::display_line(&data))
            .into_iter()
            .collect()
    }

    fn requirement(q: &RequirementQuery<'_>) -> Option<ItemRequirement> {
        required_items(q.block, q.data).map(ItemRequirement::Items)
    }

    pub fn register(r: &mut dyn Registrar, girder_shaft: &mod_api::BlockEntityTypeKey) {
        register_heater(BURNER, burner_heat).expect("valid heater");
        register_block(CANISTER, Behaviour::new(fill_canister)).expect("valid spout target");
        register_source(
            PUMPJACK_HOLE,
            DisplaySource::new(
                "createdieselgenerators:pumpjack_oil_amount",
                "Oil Amount",
                oil_amount,
            ),
        )
        .expect("valid display source");
        for block in [GIRDER_SHAFT, DISTILLATION_TANK, DIESEL_ENGINE] {
            register_item_requirement(block, requirement).expect("valid block");
        }
        register_girder(r, ANDESITE_GIRDER, GIRDER_SHAFT, girder_shaft)
            .expect("valid girder family");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machines::{ANDESITE_GIRDER, CANISTER};

    #[test]
    fn a_boiler_gets_a_lit_burners_heat_and_nothing_of_an_unlit_one() {
        let burner = |heat: f32| Compound::from([(HEAT.into(), Tag::Float(heat.to_bits()))]);
        assert_eq!(boiler_heat(true, Some(&burner(1.5))), 1.5);
        assert_eq!(boiler_heat(false, Some(&burner(1.5))), -1.0);
        assert_eq!(boiler_heat(true, Some(&burner(-1.0))), -1.0);
        assert_eq!(boiler_heat(true, Some(&burner(f32::NAN))), -1.0);
        assert_eq!(boiler_heat(true, None), -1.0);
    }

    #[test]
    fn a_schematic_pays_for_what_a_block_was_made_from() {
        let ids = |block, data: Option<&Compound>| {
            required_items(block, data)
                .map(|items| items.into_iter().map(|(id, _)| id).collect::<Vec<_>>())
        };
        assert_eq!(
            ids(GIRDER_SHAFT, None).unwrap(),
            ["create:shaft", "create:metal_girder"]
        );
        assert_eq!(
            ids(DISTILLATION_TANK, None).unwrap(),
            ["create:fluid_tank", "createdieselgenerators:distillation_controller"]
        );
        assert_eq!(ids(DIESEL_ENGINE, None).unwrap(), [DIESEL_ENGINE]);
        let with = |upgrade: Upgrade| {
            Compound::from([("Upgrade".into(), Tag::String(upgrade.id().into()))])
        };
        assert_eq!(
            ids(DIESEL_ENGINE, Some(&with(Upgrade::Turbocharger))).unwrap(),
            [DIESEL_ENGINE, "createdieselgenerators:engine_turbocharger"]
        );
        assert_eq!(ids(DIESEL_ENGINE, Some(&with(Upgrade::None))).unwrap(), [DIESEL_ENGINE]);
        assert_eq!(ids(CANISTER, None), None);
    }

    /// The girder family has to have all of Create's girder properties, or Create leaves it off.
    #[test]
    fn the_girders_have_creates_properties() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let block = |id: &str| -> mod_api::serde_json::Value {
            let path = id.replacen(':', "/sunrise/block/", 1);
            let text = std::fs::read_to_string(root.join("data").join(path + ".json")).unwrap();
            mod_api::serde_json::from_str(&text).unwrap()
        };
        for (id, wanted) in [
            (ANDESITE_GIRDER, &["axis", "bottom", "top", "waterlogged", "x", "z"][..]),
            (GIRDER_SHAFT, &["axis", "bottom", "top", "waterlogged"][..]),
        ] {
            let json = block(id);
            // The iron chain brings `axis` and `waterlogged`; declaring them again is refused.
            let brought: &[&str] = if json["template"] == "minecraft:iron_chain" {
                &["axis", "waterlogged"]
            } else {
                &[]
            };
            for name in wanted {
                let declared = json["state_properties"].get(name).is_some();
                assert_ne!(declared, brought.contains(name), "{id}: {name}");
            }
        }
    }
}
