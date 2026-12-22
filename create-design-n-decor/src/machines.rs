//! Functional block registrations for Create: Design n' Decor:
//! - PR2 Create kinetic blocks (colored & uncolored cogwheels, industrial cogwheels, flywheels,
//!   large fans, stone millstones, stone crushing wheels @ 8.0 SU/RPM, 32 colored display boards,
//!   and `dndecor:belt`).
//! - 65 Storage Containers (`ModContainer`, 20 slots, compatible with hoppers and Create
//!   funnels, chutes, and arms).
//! - 22 Stone Millstones (10-slot `ModContainer`, ticking Create milling recipes at kinetic RPM).

use crate::create_kinetics;
use crate::engine::{
    MillingOutputSpec, MillingRecipeSpec, roll_milling_outputs, step_millstone_timer,
};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, Flow, HostSide, HostTransaction,
    Identifier, InteractionResult, ItemAfterVerticalCollisionEvent, ItemStack, ModContainer,
    Registrar, ServerHost, UseWithoutItemEvent,
};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

const MANIFEST: &str = include_str!("functional_blocks.txt");

#[derive(Default)]
struct MillstoneCache {
    recipes: Vec<MillingRecipeSpec>,
    recipes_loaded: bool,
    states: HashMap<(String, [i32; 3]), (i32, Option<usize>)>,
}

static MILLSTONES: Mutex<Option<MillstoneCache>> = Mutex::new(None);

fn mill_cache() -> MutexGuard<'static, Option<MillstoneCache>> {
    MILLSTONES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn reset_recipe_cache() {
    if let Some(c) = mill_cache().as_mut() {
        c.recipes.clear();
        c.recipes_loaded = false;
    }
}

pub fn forget_world_state() {
    *mill_cache() = None;
}

fn build_milling_recipes(host: &dyn ServerHost) -> Vec<MillingRecipeSpec> {
    host.recipes_of_type("create:milling")
        .iter()
        .filter_map(|r| {
            let json = &*r.json;
            let ingredients = json["ingredients"].as_array()?;
            let first = ingredients.first()?;
            let ing = host.recipe_ingredient(&first.to_string()).ok()??;
            if ing.order.is_empty() {
                return None;
            }
            let raw_results = json["results"].as_array()?;
            let mut results = Vec::new();
            for o in raw_results {
                let stack = host.recipe_result(&o.to_string()).ok()??;
                let item = stack.item().id(&*host)?.to_owned();
                let count = stack.count().clamp(1, 255) as u8;
                let chance = o["chance"].as_f64().unwrap_or(1.0) as f32;
                results.push(MillingOutputSpec {
                    item,
                    count,
                    chance,
                });
            }
            if results.is_empty() {
                return None;
            }
            let time = json["processing_time"]
                .as_i64()
                .or_else(|| json["processingTime"].as_i64())
                .unwrap_or(100) as i32;
            Some(MillingRecipeSpec {
                inputs: ing.order.clone(),
                time,
                results,
            })
        })
        .collect()
}

fn ensure_recipes_loaded(host: &dyn ServerHost) {
    let need = mill_cache()
        .as_ref()
        .map_or(true, |c| !c.recipes_loaded);
    if need {
        let built = build_milling_recipes(host);
        let mut g = mill_cache();
        let c = g.get_or_insert_with(MillstoneCache::default);
        c.recipes = built;
        c.recipes_loaded = true;
    }
}

fn find_milling_recipe(recipes: &[MillingRecipeSpec], item_id: &str) -> Option<usize> {
    recipes
        .iter()
        .position(|r| r.inputs.iter().any(|i| i == item_id))
}

pub fn can_mill_item(host: &dyn ServerHost, item_id: &str) -> bool {
    ensure_recipes_loaded(host);
    mill_cache()
        .as_ref()
        .and_then(|c| find_milling_recipe(&c.recipes, item_id))
        .is_some()
}

/// The kind `functional_blocks.txt` gives block `id`.
/// The Create block a Design n' Decor block acts as (`create::api::blocks::acts_as`, PR4): the
/// cogwheels and large cogwheels, upstream's `DnDCogWheelBlock`s, extend Create's
/// `CogWheelBlock`, so they take Create's rules, drawing and contraption handling.
pub fn create_block_for(kind: &str) -> Option<&'static str> {
    match kind {
        "cog" => Some("create:cogwheel"),
        "large_cog" => Some("create:large_cogwheel"),
        _ => None,
    }
}

/// Whether `id` acts as one of Create's blocks (see [`create_block_for`]).
pub fn acts_as_create(id: &str) -> bool {
    kind_of(id).and_then(create_block_for).is_some()
}

fn kind_of(id: &str) -> Option<&'static str> {
    MANIFEST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .find(|(_, i)| *i == id)
        .map(|(k, _)| k)
}

/// The millstones' turning insides (`MillstoneTypeRenderer`: `dndecor:block/<id>_millstone/inner`),
/// which no blockstate names.
pub fn partial_models() -> &'static [&'static str] {
    static MODELS: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    MODELS.get_or_init(|| {
        MANIFEST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter(|(k, _)| *k == "millstone")
            .filter_map(|(_, id)| id.split_once(':'))
            .map(|(ns, path)| &*Box::leak(format!("{ns}:block/{path}/inner").into_boxed_str()))
            .collect()
    })
}

/// The turning parts of the shafts (their own model, which the chunk doesn't draw) and the
/// millstones' insides. Create draws the blocks that act as its own (cogwheels, crushing
/// wheels, display boards, the belt).
fn draw_kinetic(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::BlockEntitySubmitEvent<'_>,
) -> bool {
    use create_kinetics::TurnAxis;
    let pos = event.pos;
    let rpm = create_kinetics::client_rpm(host, pos);
    let draw = &mut *event.draw;
    match kind_of(event.block) {
        Some("shaft") => {
            let axis = create_kinetics::state_axis(host, event.state).unwrap_or(TurnAxis::Y);
            create_kinetics::draw_own_turning(host, draw, pos, event.state, axis, false, rpm)
        }
        Some("millstone") => {
            let Some((ns, path)) = event.block.split_once(':') else {
                return false;
            };
            let inner = format!("{ns}:block/{path}/inner");
            create_kinetics::draw_model_turning(draw, pos, &inner, None, TurnAxis::Y, false, rpm)
        }
        _ => false,
    }
}

/// Draws the kinetic blocks' turning parts ([`draw_kinetic`]).
struct KineticDraw;

#[mod_api::sunrise_part]
impl BlockPart for KineticDraw {}

#[mod_api::sunrise_part]
impl BlockEntityPart for KineticDraw {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }
}

pub fn register(r: &mut dyn Registrar) {
    let entries: Vec<(&str, &str)> = MANIFEST
        .lines()
        .filter_map(|l| l.split_once(' '))
        .collect();

    let kinetic_entries: Vec<(&str, &str)> = entries
        .iter()
        .copied()
        .filter(|(k, _)| {
            matches!(
                *k,
                "shaft" | "crushing_wheel" | "display_board" | "belt"
            )
        })
        .collect();
    let cogwheel_entries: Vec<(&str, &str)> = entries
        .iter()
        .copied()
        .filter(|(k, _)| create_block_for(k).is_some())
        .collect();
    let cogwheel_ids: Vec<&str> = cogwheel_entries.iter().map(|(_, id)| *id).collect();
    let millstone_ids: Vec<&str> = entries
        .iter()
        .filter(|(k, _)| *k == "millstone")
        .map(|(_, id)| *id)
        .collect();
    let container_ids: Vec<&str> = entries
        .iter()
        .filter(|(k, _)| *k == "container")
        .map(|(_, id)| *id)
        .collect();

    // 1. Storage Containers act as Create's item vaults: Create registers their
    // container (20 stacks a block, merged into one inventory when chained) and draws
    // them large. The dye click stays the port's own.
    if !container_ids.is_empty() {
        let container_be = r
            .block_entity_type("storage_container")
            .blocks(&container_ids)
            .build();
        #[cfg(not(test))]
        for &id in &container_ids {
            let _ = create::api::blocks::acts_as(r, id, &container_be, "create:item_vault");
        }
        #[cfg(test)]
        let _ = &container_be;
    }

    // 3. Stone Millstones: 10-slot container + ticking BE + kinetic part.
    if !millstone_ids.is_empty() {
        let mill_all_slots: Vec<usize> = (0..10).collect();
        let mill_outputs: Vec<usize> = (1..10).collect();
        for &id in &millstone_ids {
            let key = r.block_key(id);
            r.block_container(
                &key,
                ModContainer {
                    slots: 10,
                    faces: std::array::from_fn(|d| {
                        if d == 0 {
                            mill_outputs.clone()
                        } else {
                            mill_all_slots.clone()
                        }
                    }),
                    inputs: vec![0],
                    outputs: mill_outputs.clone(),
                    insert_rules: Vec::new(),
                    menu: None,
                },
            );
            r.block_part(key, MillstoneBlockPart);
        }
        let mill_be = r
            .block_entity_type("millstone")
            .blocks(&millstone_ids)
            .build();
        let _ = r.block_entity_part(&mill_be, MillstoneBePart);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Cog, KineticPart, register_part};
            for &id in &millstone_ids {
                let _ = register_part(r, id, &mill_be, |_| {
                    Some(
                        KineticPart::half(mod_api::Direction::Down)
                            .with_cog(Cog::Small)
                            .with_impact(4.0),
                    )
                });
            }
        }
    }

    // 4. Cogwheels and large cogwheels act as Create's (PR4): Create gives their type its
    // kinetic parts and drawing.
    if !cogwheel_ids.is_empty() {
        let cog_be = r
            .block_entity_type("dndecor_cogwheel")
            .blocks(&cogwheel_ids)
            .build();
        #[cfg(not(test))]
        for &(kind, id) in &cogwheel_entries {
            // A refusal leaves the block a plain block; the tests check both mappings are ones
            // `acts_as` takes, and the game's log says why a block fails its state check.
            if let Some(create_block) = create_block_for(kind) {
                let _ = create::api::blocks::acts_as(r, id, &cog_be, create_block);
            }
        }
        #[cfg(test)]
        let _ = &cog_be;
    }

    // 5. Shafts stay the port's own kinetic parts; crushing wheels, display boards and the
    // belt act as Create's, as upstream's are Create's blocks (`CrushingWheelBlock`,
    // `FlapDisplayBlock`, `BeltBlock`). Each family gets its own block entity type: a type can
    // be a kinetic part's or act as one of Create's, not both.
    let family = |wanted: &str| -> Vec<&str> {
        kinetic_entries
            .iter()
            .filter(|(k, _)| *k == wanted)
            .map(|(_, id)| *id)
            .collect()
    };
    let shaft_ids = family("shaft");
    if !shaft_ids.is_empty() {
        let kin_be = r.block_entity_type("dndecor_kinetic").blocks(&shaft_ids).build();
        let _ = r.block_entity_part(&kin_be, KineticDraw);
        #[cfg(not(test))]
        {
            use create::api::kinetics::{Axis, KineticPart, register_part};
            for id in &shaft_ids {
                let _ = register_part(r, id, &kin_be, |q| {
                    let axis = q
                        .property("axis")
                        .and_then(create_kinetics::parse_axis)
                        .unwrap_or(Axis::Y);
                    Some(KineticPart::shaft(axis))
                });
            }
        }
    }
    #[cfg(not(test))]
    for (wanted, create_block) in [
        ("crushing_wheel", "create:crushing_wheel"),
        ("display_board", "create:display_board"),
        ("belt", "create:belt"),
    ] {
        let ids = family(wanted);
        if ids.is_empty() {
            continue;
        }
        let be = r
            .block_entity_type(&format!("dndecor_{wanted}"))
            .blocks(&ids)
            .build();
        for id in ids {
            let _ = create::api::blocks::acts_as(r, id, &be, create_block);
        }
    }
    #[cfg(not(test))]
    register_belt_arm_point();
    #[cfg(test)]
    let _ = &family;
}

/// Mechanical arm interaction point for `dndecor:belt`, which acts as `create:belt` and so does
/// not inherit Create's built-in belt point.
#[cfg(not(test))]
fn register_belt_arm_point() {
    use create::api::arms::{Input, InteractionPoint, Point, Transfer, register_point};
    use mod_api::{Direction, ITEMS, ItemResource};

    fn insert_belt(transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
        let host = match transfer {
            Transfer::Simulate(host) => {
                let Some(be) = host.block_entity(point.level, point.pos) else {
                    return Some(stack);
                };
                // Simulate: report room if slot 0 is empty or holds a stackable item below its limit.
                return match be.item_slot(host, 0) {
                    Ok(None) => None,
                    Ok(Some(cur)) if cur.is_stackable_with(&stack) => {
                        let max = host.max_stack_size(cur.item()).unwrap_or(64);
                        if cur.count() >= max {
                            Some(stack)
                        } else {
                            let room = max - cur.count();
                            if stack.count() <= room {
                                None
                            } else {
                                stack.shrink(room)
                            }
                        }
                    }
                    _ => Some(stack),
                };
            }
            Transfer::Commit(host) => host,
        };
        let Some(cap) = point.level.capability(host, &ITEMS, point.pos, Some(Direction::Up))
        else {
            return Some(stack);
        };
        let resource = ItemResource::of(&stack);
        let offered = stack.count();
        let inserted = host
            .transaction(|host, tx| {
                mod_api::resource_util::insert_stacking(host, &cap, &resource, offered, Some(tx))
                    .map_err(drop)
            })
            .unwrap_or(0);
        if inserted >= offered {
            None
        } else {
            stack.shrink(inserted)
        }
    }

    fn take_belt(transfer: Transfer<'_>, point: Point, slot: u16, max: u8) -> Option<ItemStack> {
        let index = usize::from(slot);
        match transfer {
            Transfer::Simulate(host) => {
                let be = host.block_entity(point.level, point.pos)?;
                let mut stack = be.item_slot(host, u32::from(slot)).ok()??;
                let want = u32::from(max).min(stack.count());
                if want == 0 {
                    return None;
                }
                let _ = stack.set_count(want);
                Some(stack)
            }
            Transfer::Commit(host) => {
                let cap = point.level.capability(host, &ITEMS, point.pos, Some(Direction::Up))?;
                let resource = cap.resource(host, index)?;
                let want = u32::from(max).min(cap.amount(host, index));
                if want == 0 {
                    return None;
                }
                let taken = host
                    .transaction(|host, tx| {
                        cap.extract_at(host, tx, index, &resource, want)
                            .map_err(drop)
                    })
                    .ok()?;
                (taken > 0).then(|| resource.to_stack(taken)).flatten()
            }
        }
    }

    let _ = register_point(
        "dndecor:belt",
        InteractionPoint::new(|_, _| true, insert_belt).with_input(Input::new(|_, _| 1, take_belt)),
    );
}

/// Try to insert a dropped item stack into a `*_millstone` block if it has a `create:milling` recipe.
pub fn try_insert_landed_stack(
    host: &mut dyn ServerHost,
    dim_id: &str,
    pos: [i32; 3],
    stack: &mut Option<ItemStack>,
) {
    let Some(s) = stack.as_ref() else {
        return;
    };
    if s.components().is_some() || s.damage() != 0 {
        return;
    }
    let Some(item_id) = s.item().id(&*host).map(str::to_owned) else {
        return;
    };
    if !can_mill_item(host, &item_id) {
        return;
    }
    let Some(level) = host.level(dim_id) else {
        return;
    };
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let max = host.max_stack_size(s.item()).unwrap_or(64).clamp(1, 64);
    let cur = be.item_slot(&*host, 0).ok().flatten();
    let room = match cur.as_ref() {
        None => max,
        Some(existing) if existing.item().id(&*host) == Some(item_id.as_str()) => {
            max.saturating_sub(existing.count())
        }
        Some(_) => 0,
    };
    if room == 0 {
        return;
    }
    let take = s.count().min(room);
    if take == 0 {
        return;
    }
    let new_slot = match cur {
        None => ItemStack::new(s.item(), take),
        Some(existing) => ItemStack::new(existing.item(), existing.count() + take),
    };
    let Some(new_slot) = new_slot else {
        return;
    };
    let ok = host
        .transaction(|host, tx| {
            be.set_item_slot(host, tx, 0, Some(new_slot))
                .map(|_| ())
                .map_err(|_| ())
        })
        .is_ok();
    if ok {
        *stack = stack.take().and_then(|old| old.shrink(take));
    }
}

struct MillstoneBlockPart;

#[mod_api::sunrise_part]
impl BlockPart for MillstoneBlockPart {
    fn item_after_vertical_collision(
        &self,
        host: HostSide,
        event: &mut ItemAfterVerticalCollisionEvent<'_>,
    ) -> Flow {
        if let HostSide::Server(host) = host {
            try_insert_landed_stack(host, event.dimension, event.block_pos, event.stack);
        }
        Flow::Continue
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let click = event.click;
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let player = host.player(click.player)?;
        let be = host.block_entity(level, click.pos)?;

        let _ = host.transaction(|host, tx| {
            let mut extracted = false;
            for slot in 1..10u32 {
                if let Ok(Some(stack)) = be.item_slot(&*host, slot) {
                    if player.give_stack(host, stack).is_ok() {
                        let _ = be.set_item_slot(host, tx, slot, None);
                        extracted = true;
                    }
                }
            }
            if !extracted {
                if let Ok(Some(input_stack)) = be.item_slot(&*host, 0) {
                    if player.give_stack(host, input_stack).is_ok() {
                        let _ = be.set_item_slot(host, tx, 0, None);
                    }
                }
            }
            Ok::<(), ()>(())
        });
        Some(InteractionResult::Success)
    }
}

struct MillstoneBePart;

#[mod_api::sunrise_part]
impl BlockPart for MillstoneBePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for MillstoneBePart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        let host = event.subject.host();
        let Some(be) = host.block_entity(level, pos) else {
            return;
        };
        let rpm = {
            #[cfg(not(test))]
            {
                create_kinetics::speed(host, level, pos).unwrap_or(0.0)
            }
            #[cfg(test)]
            {
                let _ = (level, pos);
                0.0_f32
            }
        };
        if rpm == 0.0 {
            return;
        }
        ensure_recipes_loaded(host);

        let Ok(Some(input_stack)) = be.item_slot(&*host, 0) else {
            let dim = level.dimension().id(&*host).unwrap_or("minecraft:overworld").to_owned();
            if let Some(c) = mill_cache().as_mut() {
                c.states.remove(&(dim, pos));
            }
            return;
        };
        let Some(input_id) = input_stack.item().id(&*host).map(str::to_owned) else {
            return;
        };

        let mut outputs: Vec<Option<ItemStack>> = (1..10u32)
            .map(|i| be.item_slot(&*host, i).ok().flatten())
            .collect();
        let outputs_full = outputs.iter().any(|opt| {
            opt.as_ref().is_some_and(|s| {
                let lim = host.max_stack_size(s.item()).unwrap_or(64);
                s.count() >= lim
            })
        });

        let dim = level
            .dimension()
            .id(&*host)
            .unwrap_or("minecraft:overworld")
            .to_owned();
        let seed = (level.game_time(&*host).unwrap_or(0) as u64)
            ^ ((pos[0] as i64 as u64).wrapping_mul(73856093))
            ^ ((pos[1] as i64 as u64).wrapping_mul(19349663))
            ^ ((pos[2] as i64 as u64).wrapping_mul(83492791));

        let completed_results: Option<Vec<MillingOutputSpec>> = {
            let mut guard = mill_cache();
            let cache = guard.get_or_insert_with(MillstoneCache::default);
            let matched = find_milling_recipe(&cache.recipes, &input_id);
            let time = matched.map(|i| cache.recipes[i].time).unwrap_or(100);
            let state = cache.states.entry((dim, pos)).or_insert((0, None));
            let done = step_millstone_timer(
                &mut state.0,
                &mut state.1,
                rpm,
                matched,
                time,
                outputs_full,
            );
            if done {
                matched.map(|i| cache.recipes[i].results.clone())
            } else {
                None
            }
        };

        let Some(results) = completed_results else {
            return;
        };

        let next_input = input_stack.shrink(1);
        for (out_id, out_count) in roll_milling_outputs(&results, seed) {
            let Ok(ident) = Identifier::parse(&out_id) else {
                continue;
            };
            let Some(item_key) = host.item_key(&ident) else {
                continue;
            };
            let limit = host.max_stack_size(item_key).unwrap_or(64).clamp(1, 64);
            let mut rem = u32::from(out_count);
            for slot in &mut outputs {
                if rem == 0 {
                    break;
                }
                if let Some(existing) = slot.as_ref()
                    && existing.item().id(&*host) == Some(out_id.as_str())
                    && existing.count() < limit
                {
                    let add = rem.min(limit - existing.count());
                    *slot = ItemStack::new(existing.item(), existing.count() + add);
                    rem -= add;
                }
            }
            for slot in &mut outputs {
                if rem == 0 {
                    break;
                }
                if slot.is_none() {
                    let add = rem.min(limit);
                    *slot = ItemStack::new(item_key, add);
                    rem -= add;
                }
            }
        }
        let _ = host.transaction(|host, tx| {
            let _ = be.set_item_slot(host, tx, 0, next_input);
            for (i, slot) in outputs.into_iter().enumerate() {
                let _ = be.set_item_slot(host, tx, (i + 1) as u32, slot);
            }
            Ok::<(), ()>(())
        });
    }
}

#[cfg(test)]
mod draw_tests {
    use super::*;

    const PLACED: &str = include_str!("placed_blocks.txt");

    #[test]
    fn every_millstone_has_its_inside_model() {
        let models = partial_models();
        assert_eq!(models.len(), 22);
        assert!(models.contains(&"dndecor:block/amethyst_millstone/inner"));
        assert_eq!(kind_of("dndecor:amber_large_cogwheel"), Some("large_cog"));
        assert_eq!(kind_of("dndecor:amber_flywheel"), Some("shaft"));
    }

    #[test]
    fn the_cogwheels_act_as_creates_cogwheels() {
        let cogs: Vec<&str> = MANIFEST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter(|(_, id)| acts_as_create(id))
            .map(|(_, id)| id)
            .collect();
        assert_eq!(cogs.len(), 132);
        assert!(cogs.iter().all(|id| id.ends_with("cogwheel")));
        assert_eq!(create_block_for("cog"), Some("create:cogwheel"));
        assert_eq!(create_block_for("large_cog"), Some("create:large_cogwheel"));
        assert!(acts_as_create("dndecor:large_dark_metal_cogwheel"));
        assert!(!acts_as_create("dndecor:amber_flywheel"));
        assert!(!PLACED.lines().any(acts_as_create), "Create places the cogwheels");
    }

    /// The display boards, crushing wheels and belt act as Create's too, so their state
    /// carries every property Create writes (a missing one makes `acts_as` refuse the block
    /// at world open).
    #[test]
    fn the_adopted_families_have_creates_state_properties() {
        let required = |kind: &str| -> &[&str] {
            match kind {
                "display_board" => &["down", "facing", "up", "waterlogged"],
                "belt" => &["casing", "facing", "part", "slope", "waterlogged"],
                // Create's crushing wheel declares no state properties.
                "crushing_wheel" => &[],
                other => panic!("unexpected family {other}"),
            }
        };
        for (kind, id) in MANIFEST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .filter(|(k, _)| matches!(*k, "display_board" | "crushing_wheel" | "belt"))
        {
            let path = format!(
                "data/dndecor/sunrise/block/{}.json",
                id.trim_start_matches("dndecor:")
            );
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            for property in required(kind) {
                assert!(
                    text.contains(&format!("\"{property}\"")),
                    "{id} has no `{property}` property"
                );
            }
        }
    }

    /// Create draws a block acting as its cogwheel with the block's own model, and the jar's
    /// blockstates name an empty one (`minecraft:block/air`: upstream's `DnDCogwheelRenderer`
    /// draws the shaftless cog and `AllPartialModels.COGWHEEL_SHAFT` itself). So the port's
    /// blockstates draw those two.
    #[test]
    fn every_cogwheel_has_a_blockstate_of_its_shaftless_cog_and_creates_shaft() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/dndecor/blockstates");
        for id in MANIFEST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(_, id)| id)
            .filter(|id| acts_as_create(id))
        {
            let path = id.strip_prefix("dndecor:").unwrap();
            let text = std::fs::read_to_string(format!("{dir}/{path}.json"))
                .unwrap_or_else(|e| panic!("{id}: no blockstate ({e})"));
            assert!(text.contains("\"multipart\""), "{id}");
            for axis in ["x", "y", "z"] {
                assert!(text.contains(&format!("\"axis\": \"{axis}\"")), "{id}: axis {axis}");
            }
            assert_eq!(text.matches(&format!("\"dndecor:block/{path}/block_shaftless\"")).count(), 3, "{id}");
            assert_eq!(text.matches("\"create:block/cogwheel_shaft\"").count(), 3, "{id}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_covers_all_functional_and_kinetic_blocks() {
        let entries: Vec<(&str, &str)> = MANIFEST
            .lines()
            .filter_map(|l| l.split_once(' '))
            .collect();

        let kin = entries
            .iter()
            .filter(|(k, _)| {
                matches!(
                    *k,
                    "shaft" | "cog" | "large_cog" | "crushing_wheel" | "display_board" | "belt"
                )
            })
            .count();
        let mill = entries.iter().filter(|(k, _)| *k == "millstone").count();
        let cont = entries.iter().filter(|(k, _)| *k == "container").count();
        let boards = entries.iter().filter(|(k, _)| *k == "display_board").count();
        let crushers = entries.iter().filter(|(k, _)| *k == "crushing_wheel").count();

        assert_eq!(mill, 22);
        assert_eq!(boards, 32);
        assert_eq!(crushers, 22);
        assert_eq!(cont, 65);
        assert!(kin >= 250, "expected >= 250 non-millstone kinetic blocks, got {kin}");

        assert!(entries.contains(&("large_cog", "dndecor:large_dark_metal_cogwheel")));
        assert!(entries.contains(&("large_cog", "dndecor:large_industrial_cogwheel")));
        assert!(entries.contains(&("shaft", "dndecor:large_fan")));
        assert!(entries.contains(&("belt", "dndecor:belt")));
        assert!(entries.contains(&("container", "dndecor:container")));
    }
}
