//! Mechanical arms at the cased depots (`DepotPoint`, which upstream adds its depots to): Create
//! gives a block acting as its depot no arm point, so each registers one.
//!
//! A cased deployer and saw have none. A simulated visit may only read
//! (`arms::Transfer::Simulate`), and `create::api` reads neither a deployer's hand and filter
//! nor what a saw is cutting and whether it turns.

const MACHINES: &str = include_str!("machines.txt");

/// `DepotItemHandler`: the stack lying on it, then the eight a machine left.
#[cfg(not(test))]
const SLOTS: u16 = 9;

pub fn depots() -> impl Iterator<Item = &'static str> {
    MACHINES
        .lines()
        .filter_map(|line| line.strip_prefix("create:depot "))
        .filter_map(|rest| rest.split_once(' '))
        .map(|(_, id)| id)
}

pub fn register() {
    #[cfg(not(test))]
    for id in depots() {
        use create::api::arms::{Input, InteractionPoint, register_point};
        let point = InteractionPoint::new(|_, _| true, insert)
            .with_input(Input::new(|_, _| SLOTS, extract))
            .with_top_face();
        // Refused only for an id outside the port's namespace, which the list has none of.
        let _ = register_point(id, point);
    }
}

/// Takes a stack only onto an empty depot, as a depot that doesn't merge items does.
#[cfg(not(test))]
fn insert(
    transfer: create::api::arms::Transfer<'_>,
    point: create::api::arms::Point,
    stack: mod_api::ItemStack,
) -> Option<mod_api::ItemStack> {
    use create::api::arms::Transfer;
    use mod_api::HostTransaction as _;
    let host = transfer.host();
    let empty = host.block_entity(point.level, point.pos).is_some_and(|entity| {
        (0..u32::from(SLOTS)).all(|slot| matches!(entity.item_slot(host, slot), Ok(None)))
    });
    if !empty {
        return Some(stack);
    }
    let count = stack.count();
    let Transfer::Commit(host) = transfer else {
        return None;
    };
    let inserted = host.transaction(|host, tx| -> Result<u32, ()> {
        let items = point
            .level
            .capability(host, &mod_api::ITEMS, point.pos, Some(mod_api::Direction::Up))
            .ok_or(())?;
        items
            .insert_at(host, tx, 0, &mod_api::ItemResource::of(&stack), count)
            .map_err(|_| ())
    });
    stack.shrink(inserted.unwrap_or(0))
}

#[cfg(not(test))]
fn extract(
    transfer: create::api::arms::Transfer<'_>,
    point: create::api::arms::Point,
    slot: u16,
    amount: u8,
) -> Option<mod_api::ItemStack> {
    use create::api::arms::Transfer;
    use mod_api::HostTransaction as _;
    let host = transfer.host();
    let entity = host.block_entity(point.level, point.pos)?;
    let held = entity.item_slot(host, slot.into()).ok().flatten()?;
    let taken = held.clone().split(amount.into()).taken?;
    let Transfer::Commit(host) = transfer else {
        return Some(taken);
    };
    let count = host
        .transaction(|host, tx| -> Result<u32, ()> {
            let items = point
                .level
                .capability(host, &mod_api::ITEMS, point.pos, Some(mod_api::Direction::Up))
                .ok_or(())?;
            items
                .extract_at(host, tx, slot.into(), &mod_api::ItemResource::of(&held), taken.count())
                .map_err(|_| ())
        })
        .ok()?;
    taken.split(count).taken
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_cased_depot_is_an_arm_point() {
        let depots: Vec<_> = depots().collect();
        assert_eq!(depots.len(), 9);
        for id in depots {
            let name = id.strip_prefix("createcasing:").expect("one of the port's");
            assert!(name.ends_with("_depot"), "{id}");
            let file = format!("data/createcasing/sunrise/block/{name}.json");
            assert!(std::path::Path::new(&file).is_file(), "{id}");
        }
    }
}
