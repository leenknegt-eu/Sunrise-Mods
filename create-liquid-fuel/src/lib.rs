//! Create: Liquid Fuel native mod for Sunrise, compatible with `create-sunrise`.
//!
//! The upstream lets Create's blaze burner drink liquid fuel: it mixes a 1000 mB fluid tank
//! into `BlazeBurnerBlockEntity`, fills it from pipes or fluid-container items, and turns what
//! it holds into burn time and heat (seething for a superheating fuel, fading otherwise) from
//! the `createliquidfuel:liquid_fuel` data map.
//!
//! This port does what `create::api` and the mod API allow natively: the burner's tank, the
//! fluid capability other pipes and buckets reach, and the data map read from the player's own
//! jar. The jar is All Rights Reserved, so nothing of it is shipped here.

mod fuel;
mod tank;

use fuel::LiquidFuelMap;
use mod_api::{
    self, BlockEntityRef, BlockPart, Direction, FLUIDS, FluidIdentity, FluidResource, FluidStack,
    Hooks, Host, HostSide, InteractionResult, Overanswered, Registrar, RegistrationContext,
    ResourceHandler, ServerHost, TransactionContext, TransactionError, UseItemOnEvent, fluid_util,
};
use tank::Tank;

#[derive(Default)]
struct LiquidFuel;

#[mod_api::sunrise_mod]
impl Hooks for LiquidFuel {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        // The upstream's own map id for fluids, so the player's jar supplies its values:
        // nothing of them is committed here.
        r.register_data_map(LiquidFuelMap);
        // The blaze burner's block entity is Create's, but a block may answer a capability of
        // its own: its stomach is a tank 1000 mB large, reached like any other fluid store.
        let burner = r.block_key("create:blaze_burner");
        r.block_part(burner, BurnerUse);
        r.block_capability(&FLUIDS, &burner, |_level, _side, _state, entity, offer| {
            let Some(entity) = entity else {
                return;
            };
            offer.offer(|| Box::new(BurnerTank { entity }));
        });
    }
}

/// Right-clicking the burner with a fluid container fills or empties the stomach, as the
/// upstream's `tryUpdateFuel` mixin does through the item's fluid handler.
struct BurnerUse;

#[mod_api::sunrise_part]
impl BlockPart for BurnerUse {
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let player = host.player(click.player)?;
        let level = player.level(&*host)?;
        let side = Direction::ALL
            .into_iter()
            .find(|d| d.normal() == click.hit.face);
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side)
            .then_some(InteractionResult::Success)
    }
}

/// The burner's stomach, seen through the `FLUIDS` capability.
struct BurnerTank {
    entity: BlockEntityRef,
}

impl BurnerTank {
    fn read(&self, host: &dyn Host) -> Tank {
        self.entity
            .data(host)
            .map(|data| Tank::read(&data))
            .unwrap_or_default()
    }

    /// The resource's fluid id, resolved or saved unresolved.
    fn fluid_id(host: &dyn Host, resource: &FluidResource) -> Option<String> {
        match resource.fluid() {
            FluidIdentity::Resolved(key) => key.id(host).map(str::to_owned),
            FluidIdentity::Unresolved(unresolved) => Some(unresolved.id().as_str().to_owned()),
            _ => None,
        }
    }

    /// Whether the fuel map gives the resource's fluid a value.
    fn is_fuel(host: &dyn Host, resource: &FluidResource) -> bool {
        let key = match resource.fluid() {
            FluidIdentity::Resolved(key) => *key,
            FluidIdentity::Unresolved(unresolved) => {
                match host.fluid_key(unresolved.id().as_str()) {
                    Some(key) => key,
                    None => return false,
                }
            }
            _ => return false,
        };
        key.data(host, &LiquidFuelMap).ok().flatten().is_some()
    }

    /// Saves `tank` back to the block entity, answering whether it took.
    fn write(
        &self,
        host: &mut dyn ServerHost,
        tank: &Tank,
    ) -> Result<bool, mod_api::BlockEntityError> {
        self.entity.merge_data_quiet(host, tank.write())
    }
}

impl ResourceHandler<FluidResource> for BurnerTank {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index != 0 {
            return None;
        }
        let tank = self.read(&*host);
        let (id, _) = tank.fluid()?;
        let key = host.fluid_key(id)?;
        Some(FluidResource::of(&FluidStack::new(key, 1)))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index != 0 {
            return 0;
        }
        self.read(&*host).fluid().map_or(0, |(_, amount)| amount)
    }

    fn capacity(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: Option<&FluidResource>,
    ) -> u32 {
        if index != 0 {
            return 0;
        }
        let tank = self.read(&*host);
        match resource {
            Some(resource) => match Self::fluid_id(&*host, resource) {
                Some(id) => tank.capacity_for(Some(&id)),
                None => 0,
            },
            None => tank.capacity_for(None),
        }
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        index == 0 && Self::is_fuel(&*host, resource)
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        if index != 0 || amount == 0 || !Self::is_fuel(&*host, resource) {
            return Ok(0);
        }
        let Some(id) = Self::fluid_id(&*host, resource) else {
            return Ok(0);
        };
        let mut tank = self.read(&*host);
        let accepted = tank.insert(&id, amount);
        if accepted == 0 {
            return Ok(0);
        }
        match self.write(host, &tank) {
            Ok(true) => Ok(accepted),
            Ok(false) => Ok(0),
            Err(e) => {
                log::warn!("createliquidfuel: the burner's stomach was not saved: {e:?}");
                Ok(0)
            }
        }
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        if index != 0 || amount == 0 {
            return Ok(0);
        }
        let Some(id) = Self::fluid_id(&*host, resource) else {
            return Ok(0);
        };
        let mut tank = self.read(&*host);
        let taken = tank.extract(&id, amount);
        if taken == 0 {
            return Ok(0);
        }
        match self.write(host, &tank) {
            Ok(true) => Ok(taken),
            Ok(false) => Ok(0),
            Err(e) => {
                log::warn!("createliquidfuel: the burner's stomach was not saved: {e:?}");
                Ok(0)
            }
        }
    }
}

#[cfg(test)]
mod registration_tests {
    use mod_api::ModEntry;

    fn mods() -> Vec<ModEntry> {
        vec![ModEntry::new("createliquidfuel", Box::new(super::LiquidFuel))]
    }

    /// The game refuses to start over a part attached to one block twice, and a block entity
    /// part is already its blocks' part.
    #[test]
    fn the_registration_is_not_refused() {
        mod_api::testing::with_mods(mods().into(), || {
            mod_api::__private::part_tests::install_parts_fixture(&mods()).unwrap();
        });
    }
}
