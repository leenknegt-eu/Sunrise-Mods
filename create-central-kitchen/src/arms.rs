//! Mechanical arm points for Farmer's Delight's blocks (upstream's `FDArmInteractionPointTypes`),
//! through `create::api::arms::register_point`. Each callback reads the Farmer's Delight port's
//! block entity as that port stores it, and writes only on `Transfer::Commit`.

#[cfg(not(test))]
use create::api::arms::{self, Input, InteractionPoint, Point, Transfer};
#[cfg(not(test))]
use mod_api::{
    BlockEntityRef, BlockShapeKind, BlockUpdateFlags, Compound, Direction, HostTransaction,
    Host, Identifier, ItemResource, RecipeInput, ServerHost, SoundSource, Tag,
};
#[cfg(not(test))]
use mod_api::ItemStack;

#[cfg(not(test))]
const POT_CONTAINER: u32 = 7;
#[cfg(not(test))]
const POT_OUTPUT: u32 = 8;

/// How many more items fit in a slot holding `existing` (whether it stacks with the offered
/// item, and its count), up to `limit` (`ItemStackHandler.insertItem`).
fn space(existing: Option<(bool, u32)>, limit: u32) -> u32 {
    match existing {
        Some((true, count)) => limit.saturating_sub(count),
        Some((false, _)) => 0,
        None => limit,
    }
}

#[cfg(not(test))]
pub fn register() {
    let point = |insert| InteractionPoint::new(|_, _| true, insert);
    for (id, point) in [
        (
            "farmersdelight:cooking_pot",
            point(pot_insert).with_input(Input::new(|_, _| 1, pot_extract)),
        ),
        ("farmersdelight:cutting_board", point(board_insert)),
        ("farmersdelight:skillet", point(skillet_insert)),
        ("farmersdelight:stove", point(stove_insert).with_top_face()),
    ] {
        arms::register_point(id, point).expect("valid Farmer's Delight arm point id");
    }
    for (id, _) in PORTIONABLE {
        arms::register_point(
            id,
            point(food_insert).with_input(Input::new(|_, _| 1, food_extract)),
        )
        .expect("valid Farmer's Delight portionable food id");
    }
}

#[cfg(not(test))]
fn commit(
    transfer: Transfer<'_>,
    entity: BlockEntityRef,
    slot: u32,
    stack: Option<ItemStack>,
    data: Compound,
) -> bool {
    let Transfer::Commit(host) = transfer else {
        return true;
    };
    let written = host.transaction(|host, tx| -> Result<(), ()> {
        if !entity
            .set_item_slot(host, tx, slot, stack)
            .map_err(|_| ())?
        {
            return Err(());
        }
        if !data.is_empty() && !entity.merge_data_quiet(host, data).map_err(|_| ())? {
            return Err(());
        }
        Ok(())
    });
    if written.is_ok() {
        let _ = entity.sync(host);
    }
    written.is_ok()
}

#[cfg(not(test))]
fn pot_insert(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
    let host = transfer.host();
    let Some(entity) = host.block_entity(point.level, point.pos) else {
        return Some(stack);
    };
    let Ok(existing) = entity.item_slot(host, POT_CONTAINER) else {
        return Some(stack);
    };
    let capacity = space(
        existing
            .as_ref()
            .map(|item| (item.is_stackable_with(&stack), item.count())),
        host.max_stack_size(stack.item()).unwrap_or(64),
    );
    let split = stack.clone().split(capacity);
    let Some(taken) = split.taken else {
        return Some(stack);
    };
    let next = match existing {
        Some(mut item) => {
            if item.set_count(item.count() + taken.count()).is_err() {
                return Some(stack);
            }
            item
        }
        None => taken,
    };
    if commit(transfer, entity, POT_CONTAINER, Some(next), Compound::new()) {
        split.remainder
    } else {
        Some(stack)
    }
}

#[cfg(not(test))]
fn pot_extract(transfer: Transfer<'_>, point: Point, slot: u16, count: u8) -> Option<ItemStack> {
    if slot != 0 {
        return None;
    }
    let host = transfer.host();
    let entity = host.block_entity(point.level, point.pos)?;
    let split = entity
        .item_slot(host, POT_OUTPUT)
        .ok()
        .flatten()?
        .split(count.into());
    let taken = split.taken?;
    commit(
        transfer,
        entity,
        POT_OUTPUT,
        split.remainder,
        Compound::new(),
    )
    .then_some(taken)
}

#[cfg(not(test))]
fn board_insert(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
    let host = transfer.host();
    let Some(entity) = host.block_entity(point.level, point.pos) else {
        return Some(stack);
    };
    if !matches!(entity.item_slot(host, 0), Ok(None))
        || entity.data(host).is_none_or(|data| matches!(data.get(&"IsItemCarved".into()), Some(Tag::Byte(value)) if *value != 0))
        || !has_cutting_recipe(host, &stack)
    {
        return Some(stack);
    }
    let capacity = host.max_stack_size(stack.item()).unwrap_or(64).min(64);
    let count = stack.count().min(capacity);
    let Transfer::Commit(host) = transfer else {
        return stack.shrink(count);
    };
    let inserted = host.transaction(|host, tx| -> Result<u32, ()> {
        let handler = point
            .level
            .capability(host, &mod_api::ITEMS, point.pos, Some(Direction::Up))
            .ok_or(())?;
        handler
            .insert_at(host, tx, 0, &ItemResource::of(&stack), count)
            .map_err(|_| ())
    });
    stack.shrink(inserted.unwrap_or(0))
}

#[cfg(not(test))]
fn has_cutting_recipe(host: &dyn Host, stack: &ItemStack) -> bool {
    host.recipes_of_type("farmersdelight:cutting")
        .iter()
        .any(|recipe| {
            let Some(ingredient) = recipe.json["ingredients"]
                .as_array()
                .and_then(|list| list.first())
            else {
                return false;
            };
            host.recipe_ingredient(&ingredient.to_string())
                .ok()
                .flatten()
                .is_some_and(|input| input.test(host, stack))
        })
}

#[cfg(not(test))]
fn campfire_time(host: &dyn ServerHost, point: Point, stack: &ItemStack) -> Option<i32> {
    let kind = Identifier::parse("minecraft:campfire_cooking").ok()?;
    let result = point
        .level
        .recipe_for(host, &kind, &RecipeInput::Single(stack.clone()))
        .ok()
        .flatten()?;
    i32::try_from(result.processing_time).ok()
}

fn skillet_time(original: i32, fire_aspect: i32) -> i32 {
    let time = if original > 0 { original } else { 600 };
    let reduction = 0.2 - fire_aspect.max(0) as f32 * 0.05;
    let reduced = ((time / 20) as f32 * reduction) as i32 * 20;
    if reduced < 60 {
        60
    } else {
        reduced.min(original)
    }
}

#[cfg(not(test))]
fn skillet_insert(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
    let host = transfer.host();
    let Some(entity) = host.block_entity(point.level, point.pos) else {
        return Some(stack);
    };
    if !matches!(entity.item_slot(host, 0), Ok(None))
        || point
            .level
            .block_property(host, point.pos, "waterlogged")
            .as_deref()
            != Some("false")
    {
        return Some(stack);
    }
    let Some(time) = campfire_time(host, point, &stack) else {
        return Some(stack);
    };
    let Some(saved) = entity.data(host) else {
        return Some(stack);
    };
    let fire_aspect = match saved.get(&"Skillet".into()) {
        Some(Tag::Compound(data)) => ItemStack::from_nbt(host, data)
            .and_then(|skillet| {
                let patch = skillet.components()?;
                let Tag::Compound(levels) = patch.as_nbt().get(&"minecraft:enchantments".into())?
                else {
                    return None;
                };
                let Tag::Int(level) = levels.get(&"minecraft:fire_aspect".into())? else {
                    return None;
                };
                Some(*level)
            })
            .unwrap_or(0),
        _ => 0,
    };
    let capacity = host.max_stack_size(stack.item()).unwrap_or(64).min(64);
    let split = stack.clone().split(capacity);
    let Some(taken) = split.taken else {
        return Some(stack);
    };
    let Some(item) = taken.to_nbt(host) else {
        return Some(stack);
    };
    let data = Compound::from([
        (
            "CookTimeTotal".into(),
            Tag::Int(skillet_time(time, fire_aspect)),
        ),
        ("CookTime".into(), Tag::Int(0)),
        ("Inventory".into(), Tag::List(vec![Tag::Compound(item)])),
    ]);
    if commit(transfer, entity, 0, Some(taken), data) {
        split.remainder
    } else {
        Some(stack)
    }
}

fn covers_grill(shape: [f64; 6]) -> bool {
    shape[0] < 13.0 / 16.0
        && shape[3] > 3.0 / 16.0
        && shape[1] < 1.0 / 16.0
        && shape[4] > 0.0
        && shape[2] < 13.0 / 16.0
        && shape[5] > 3.0 / 16.0
}

#[cfg(not(test))]
fn stove_insert(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
    let host = transfer.host();
    let Some(entity) = host.block_entity(point.level, point.pos) else {
        return Some(stack);
    };
    let above = [point.pos[0], point.pos[1] + 1, point.pos[2]];
    let Some(state) = point.level.block_state(host, above) else {
        return Some(stack);
    };
    let mut covered = false;
    let _ =
        point
            .level
            .visit_block_shape(host, state, above, BlockShapeKind::Outline, &mut |shape| {
                covered = covers_grill(shape);
                if covered {
                    std::ops::ControlFlow::Break(())
                } else {
                    std::ops::ControlFlow::Continue(())
                }
            });
    if covered {
        return Some(stack);
    }
    let Some(time) = campfire_time(host, point, &stack) else {
        return Some(stack);
    };
    let mut slots = Vec::with_capacity(6);
    for slot in 0..6 {
        let Ok(item) = entity.item_slot(host, slot) else {
            return Some(stack);
        };
        slots.push(item);
    }
    let Some(slot) = slots.iter().position(Option::is_none) else {
        return Some(stack);
    };
    let Some(saved) = entity.data(host) else {
        return Some(stack);
    };
    let timers = |key: &str, value| {
        let mut list = match saved.get(&key.into()) {
            Some(Tag::IntArray(values)) => values.clone(),
            _ => Vec::new(),
        };
        list.resize(6, 0);
        list[slot] = value;
        Tag::IntArray(list)
    };
    let split = stack.clone().split(1);
    slots[slot] = split.taken.clone();
    let inventory = slots
        .iter()
        .enumerate()
        .filter_map(|(index, stack)| {
            let mut tag = stack.as_ref()?.to_nbt(host)?;
            tag.insert("Slot".into(), Tag::Byte(index as i8));
            Some(Tag::Compound(tag))
        })
        .collect();
    let data = Compound::from([
        ("CookingTimes".into(), timers("CookingTimes", time)),
        ("CookingTotalTimes".into(), timers("CookingTotalTimes", 0)),
        ("Inventory".into(), Tag::List(inventory)),
    ]);
    if commit(transfer, entity, slot as u32, split.taken, data) {
        split.remainder
    } else {
        Some(stack)
    }
}

#[cfg(not(test))]
const PORTIONABLE: &[(&str, &str)] = &[
    (
        "farmersdelight:roast_chicken_block",
        "farmersdelight:roast_chicken",
    ),
    (
        "farmersdelight:stuffed_pumpkin_block",
        "farmersdelight:stuffed_pumpkin",
    ),
    (
        "farmersdelight:honey_glazed_ham_block",
        "farmersdelight:honey_glazed_ham",
    ),
    (
        "farmersdelight:shepherds_pie_block",
        "farmersdelight:shepherds_pie",
    ),
    (
        "farmersdelight:gleaming_salad_block",
        "farmersdelight:gleaming_salad",
    ),
    (
        "farmersdelight:rice_roll_medley_block",
        "farmersdelight:cod_roll",
    ),
    ("farmersdelight:apple_pie", "farmersdelight:apple_pie_slice"),
    (
        "farmersdelight:sweet_berry_cheesecake",
        "farmersdelight:sweet_berry_cheesecake_slice",
    ),
    (
        "farmersdelight:chocolate_pie",
        "farmersdelight:chocolate_pie_slice",
    ),
    (
        "farmersdelight:pumpkin_pie",
        "farmersdelight:pumpkin_pie_slice",
    ),
];

fn next_portion(pie: bool, value: u8, restock: bool, full: u8) -> Option<u8> {
    match (pie, restock) {
        (true, true) if value == 3 => Some(full),
        (false, true) if value == 1 => Some(full),
        (true, false) if value < 3 => Some(value + 1),
        (false, false) if value > 1 => Some(value - 1),
        _ => None,
    }
}

#[cfg(not(test))]
fn portion(transfer: Transfer<'_>, point: Point, restock: Option<&ItemStack>) -> Option<ItemStack> {
    let host = transfer.host();
    let state = point.level.block_state(host, point.pos)?;
    let block = state.block();
    let id = block.id(host)?;
    let (_, mut serving) = PORTIONABLE.iter().copied().find(|(food, _)| *food == id)?;
    let pie = !id.ends_with("_block");
    let prop = if pie { "bites" } else { "servings" };
    let value = point
        .level
        .block_property(host, point.pos, prop)?
        .parse()
        .ok()?;
    let medley = id == "farmersdelight:rice_roll_medley_block";
    if medley {
        serving = match value {
            1..=2 => "farmersdelight:cod_roll",
            3..=5 => "farmersdelight:salmon_roll",
            _ => "farmersdelight:kelp_roll_slice",
        };
    }
    if let Some(item) = restock {
        // `stack.getItem() instanceof BlockItem` of this block: vanilla's pumpkin pie item,
        // which places Farmer's Delight's pie through a mixin, is not one.
        let matching = host.item_block(item.item()) == Some(block);
        let below = [point.pos[0], point.pos[1] - 1, point.pos[2]];
        if item.count() != 1
            || !matching
            || point.level.block_face_sturdy(
                host,
                below,
                mod_api::BlockFace::Up,
                mod_api::SupportType::Rigid,
            ) != Some(true)
        {
            return None;
        }
    }
    let full = if pie {
        0
    } else if medley {
        8
    } else {
        4
    };
    let next = next_portion(pie, value, restock.is_some(), full)?;
    let item = ItemStack::new(host.item_key(&Identifier::parse(serving).ok()?)?, 1)?;
    if let Transfer::Commit(host) = transfer {
        if !matches!(
            point.level.set_block_property(
                host,
                point.pos,
                prop,
                &next.to_string(),
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
            ),
            Ok(true)
        ) {
            return None;
        }
        let sound = if pie {
            "minecraft:block.wool.break"
        } else {
            "minecraft:item.armor.equip_generic"
        };
        point.level.play_sound(
            host,
            sound,
            point.pos.map(|coord| f64::from(coord) + 0.5),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
    }
    Some(item)
}

#[cfg(not(test))]
fn food_insert(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
    portion(transfer, point, Some(&stack)).or(Some(stack))
}

#[cfg(not(test))]
fn food_extract(transfer: Transfer<'_>, point: Point, slot: u16, count: u8) -> Option<ItemStack> {
    if slot != 0 || count == 0 {
        return None;
    }
    portion(transfer, point, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servings_leave_the_last_portion_for_the_restock_swap() {
        assert_eq!(next_portion(false, 2, false, 4), Some(1));
        assert_eq!(next_portion(false, 1, false, 4), None);
        assert_eq!(next_portion(false, 1, true, 8), Some(8));
        assert_eq!(next_portion(true, 2, false, 0), Some(3));
        assert_eq!(next_portion(true, 3, false, 0), None);
        assert_eq!(next_portion(true, 3, true, 0), Some(0));
    }

    #[test]
    fn the_pot_container_slot_takes_up_to_the_stack_limit() {
        assert_eq!(space(None, 64), 64);
        assert_eq!(space(Some((true, 60)), 64), 4);
        assert_eq!(space(Some((true, 64)), 16), 0);
        assert_eq!(space(Some((false, 1)), 64), 0);
    }

    #[test]
    fn cookers_use_fd_cook_time_and_grill_overlap() {
        assert_eq!(skillet_time(600, 0), 120);
        assert_eq!(skillet_time(600, 2), 60);
        assert!(covers_grill([0.0, 0.0, 0.0, 1.0, 1.0, 1.0]));
        assert!(!covers_grill([0.0, 0.5, 0.0, 1.0, 1.0, 1.0]));
    }
}
