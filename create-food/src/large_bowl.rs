//! The fluid standing in a lone large bowl: kept in sync and drawn
//! (`LargeBowlBlockEntity`, `LargeBowlRenderer`).
//!
//! The engine holds the tank under `fluids` and does not tell a block when a pipe or a player
//! changes it, so the block entity compares it each tick.

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent,
    BlockPart, ClientHost, Compound, FluidBoxOptions, FluidStack, JavaString, Tag,
};
use std::cell::RefCell;
use std::collections::HashMap;

/// The bowl's capacity in millibuckets.
pub const CAPACITY: u32 = 4000;
const TANKS: &str = "fluids";

/// A fluid id and its amount, `None` when empty.
type Held = Option<(String, u32)>;

thread_local! {
    /// What each ticking bowl held at its last tick.
    static LAST: RefCell<HashMap<(String, [i32; 3]), Held>> = RefCell::new(HashMap::new());
}

/// The fluid in a bowl's data.
fn held(nbt: &Compound) -> Held {
    let Some(Tag::List(list)) = nbt.get(&JavaString::from(TANKS)) else {
        return None;
    };
    let Some(Tag::Compound(tank)) = list.first() else {
        return None;
    };
    let amount = match tank.get(&JavaString::from("Amount")) {
        Some(Tag::Int(amount)) => u32::try_from(*amount).ok()?.min(CAPACITY),
        _ => return None,
    };
    match tank.get(&JavaString::from("Fluid")) {
        Some(Tag::String(fluid)) if amount > 0 => {
            let fluid = fluid.to_string_lossy();
            (fluid != "minecraft:empty").then_some((fluid, amount))
        }
        _ => None,
    }
}

/// What clients get: the tank list, empty when the bowl has none, so a drained bowl clears.
fn update_tag(nbt: &Compound) -> Compound {
    let key = JavaString::from(TANKS);
    let fluids = nbt.get(&key).cloned().unwrap_or(Tag::List(Vec::new()));
    Compound::from([(key, fluids)])
}

/// The fluid's box in the bowl, its surface rising with `amount`.
fn bounds(amount: u32) -> [f32; 6] {
    let full = amount.min(CAPACITY) as f32 / CAPACITY as f32;
    let floor = 0.0625;
    let surface = 0.065_625 + 0.028_125 * full;
    [0.28125, floor, 0.28125, 0.71875, surface, 0.71875]
}

/// The large bowl's block entity.
pub struct LargeBowlEntity;

#[mod_api::sunrise_part]
impl BlockPart for LargeBowlEntity {}

#[mod_api::sunrise_part]
impl BlockEntityPart for LargeBowlEntity {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos, now)) = event
            .subject
            .with_view(|view| (view.level(), view.position(), held(view.nbt())))
        else {
            return;
        };
        let key = (level.dimension_id().to_owned(), pos);
        let changed = LAST.with_borrow_mut(|last| {
            if last.get(&key).unwrap_or(&None) == &now {
                return false;
            }
            // An empty bowl is what an unknown one counts as.
            if now.is_none() {
                last.remove(&key);
            } else {
                last.insert(key, now);
            }
            true
        });
        if changed && let Some(entity) = event.subject.host().block_entity(level, pos) {
            let _ = entity.set_changed(event.subject.host());
            let _ = entity.sync(event.subject.host());
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(update_tag(event.entity.nbt()))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some((fluid, amount)) = held(event.entity.nbt()) else {
            return;
        };
        let Some(fluid) = host.fluid_key(&fluid) else {
            return;
        };
        event.draw.level_light();
        event.draw.fluid_box(
            &FluidStack::new(fluid, amount),
            bounds(amount),
            FluidBoxOptions::new(true, 0.1),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bowl(fluid: &str, amount: i32) -> Compound {
        let tank = Compound::from([
            (JavaString::from("Fluid"), Tag::String(JavaString::from(fluid))),
            (JavaString::from("Amount"), Tag::Int(amount)),
        ]);
        Compound::from([(JavaString::from(TANKS), Tag::List(vec![Tag::Compound(tank)]))])
    }

    #[test]
    fn a_client_reads_the_tank_the_server_sends() {
        let full = update_tag(&bowl("minecraft:water", 750));
        assert_eq!(held(&full), Some(("minecraft:water".to_owned(), 750)));
        assert_eq!(held(&update_tag(&Compound::new())), None);
        assert!(!update_tag(&Compound::new()).is_empty());
    }

    #[test]
    fn a_bad_amount_is_held_to_the_bowl() {
        assert_eq!(held(&bowl("minecraft:water", 9000)).unwrap().1, CAPACITY);
        assert_eq!(held(&bowl("minecraft:water", -5)), None);
        assert_eq!(held(&bowl("minecraft:empty", 5)), None);
    }

    #[test]
    fn the_surface_rises_with_the_fluid() {
        assert!(bounds(1)[4] > bounds(1)[1]);
        assert!(bounds(4000)[4] > bounds(2000)[4]);
        assert_eq!(bounds(8000), bounds(4000));
    }
}
