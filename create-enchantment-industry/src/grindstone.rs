//! The Mechanical Grindstone, which a player holds items to, and the Grindstone Drain, which
//! grinds the item on it under a grindstone turning the other way.

use crate::machine::{self, Dice, Machine, item_id, new_stack, one, transmuted};
use crate::printer::{FluidChoice, fluid_ingredient};
use crate::registry::{self, Rules};
use crate::rules::{self, BOOK, ENCHANTED_BOOK};
use crate::{addons, create_kinetics, goggles, legacy, tank};
use mod_api::serde_json::Value;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart, CanPlaceItemEvent,
    Compound, FallOnEvent, Hand, HostBlockStates, HostSide, Identifier, InteractionResult, ItemKey, ItemStack,
    LevelRandomHost, LevelRef, ModContainer, ModContainerInsertRule, ModFluidTanks, PlayerRef,
    Registrar, ReloadContext, ServerHost, Tag, UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashSet;
use std::ops::ControlFlow;

pub const GRINDSTONE: &str = "create_enchantment_industry:mechanical_grindstone";
pub const DRAIN: &str = "create_enchantment_industry:grindstone_drain";
/// The drain's tank (`mechanicalGrindstoneFluidCapacity`).
pub const CAPACITY: u32 = 1000;

/// The drain's slots: the item it grinds, and what came of it.
const SLOTS: usize = 10;
/// `ProcessingInventory`'s `remainingTime` and `appliedRecipe`.
const TIME: &str = "ProcessingTime";
const APPLIED: &str = "AppliedRecipe";
/// `GRINDING_TIME`: how long a ground item takes to leave.
const LEAVING: f32 = 20.0;

// Recipes -----------------------------------------------------------------------------------------

struct Recipe {
    inputs: HashSet<ItemKey>,
    results: Vec<(ItemStack, f32)>,
    /// The fluid it takes, or the one it gives.
    takes: Option<(FluidChoice, u32)>,
    gives: Option<(String, u32)>,
    duration: i32,
    polishing: bool,
}

thread_local! {
    static RECIPES: RefCell<Vec<Recipe>> = const { RefCell::new(Vec::new()) };
    /// The drains an item fell on since they last ticked.
    static LANDED: RefCell<HashSet<(String, [i32; 3])>> = RefCell::new(HashSet::new());
}

pub fn forget() {
    LANDED.with_borrow_mut(HashSet::clear);
}

/// A result that is a fluid: it has an `amount`, an item a `count`.
fn fluid_result(json: &Value) -> Option<(String, u32)> {
    let amount = u32::try_from(json.get("amount")?.as_u64()?).ok()?;
    let fluid = json.get("id").or_else(|| json.get("fluid"))?.as_str()?;
    Some((fluid.to_owned(), amount))
}

pub fn load(cx: &dyn ReloadContext) {
    let mut loaded = Vec::new();
    for (kind, polishing) in [
        ("create_enchantment_industry:grinding", false),
        ("create:sandpaper_polishing", true),
    ] {
        for recipe in cx.recipes_of_type(kind).iter() {
            let list = |key: &str| -> Vec<Value> {
                recipe.json.get(key).and_then(Value::as_array).cloned().unwrap_or_default()
            };
            let ingredients = list("ingredients");
            let Some(item) = ingredients.iter().find(|json| fluid_ingredient(json).is_none()) else {
                continue;
            };
            let Ok(Some(resolved)) = cx.recipe_ingredient(&item.to_string()) else {
                continue;
            };
            let results = list("results");
            let made = |json: &Value| {
                let chance = json.get("chance").and_then(Value::as_f64).unwrap_or(1.0);
                Some((cx.recipe_result(&json.to_string()).ok()??, chance as f32))
            };
            loaded.push(Recipe {
                inputs: resolved
                    .items
                    .iter()
                    .filter_map(|id| cx.item_key(&Identifier::parse(id).ok()?))
                    .collect(),
                takes: ingredients.iter().find_map(fluid_ingredient),
                gives: results.iter().find_map(fluid_result),
                results: results
                    .iter()
                    .filter(|json| fluid_result(json).is_none())
                    .filter_map(made)
                    .collect(),
                duration: recipe
                    .json
                    .get("processing_time")
                    .and_then(Value::as_i64)
                    .map_or(0, |time| time.clamp(0, 72_000) as i32),
                polishing,
            });
            // `CAN_BE_AUTOMATED`.
            if polishing && recipe.id.ends_with("_manual_only") {
                loaded.pop();
            }
        }
    }
    RECIPES.set(loaded);
}

/// Asks the first recipe for `item`, a grinding one before a polishing one.
fn recipe<T>(item: ItemKey, polishing: bool, ask: impl FnOnce(&Recipe) -> T) -> Option<T> {
    RECIPES.with_borrow(|list| {
        list.iter()
            .find(|r| r.polishing == polishing && r.inputs.contains(&item))
            .map(ask)
    })
}

// Grinding as a grindstone does -------------------------------------------------------------------

/// Whether an item is worth grinding: it has enchantments, curses alone too.
fn is_enchanted(stack: &ItemStack, id: &str) -> bool {
    stack.count() == 1 && !registry::enchantments(stack, id).is_empty()
}

/// `GrindstoneHelper.removeNonCursesFrom`.
fn ground(host: &dyn ServerHost, stack: &ItemStack, rules: &Rules<'_>) -> Option<ItemStack> {
    let id = item_id(host, stack);
    let mut left = registry::enchantments(stack, &id);
    left.retain(|(id, _)| rules.is_curse(id));
    let mut out = one(stack)?;
    registry::set_enchantments(&mut out, &id, &left);
    if id == ENCHANTED_BOOK && left.is_empty() {
        // The book keeps the rest, and nothing of what it had stored.
        out = transmuted(host, &out, BOOK)?;
        out.copy_component_from(&new_stack(host, BOOK)?, "minecraft:stored_enchantments");
    }
    let cost = rules::curses_repair_cost(left.len());
    let cost = Compound::from([("minecraft:repair_cost".into(), Tag::Int(cost))]);
    out.apply_components(&cost).ok()?;
    Some(out)
}

/// What two damaged items of one kind come to (`mergeItems`): the damage left.
pub fn merged_damage(max: u32, first: u32, second: u32) -> u32 {
    let durability = max.saturating_sub(first) + max.saturating_sub(second) + max * 5 / 100;
    max.saturating_sub(durability)
}

/// `computeResult` for an item held to the grindstone and the one in the other hand.
fn grind(host: &dyn ServerHost, top: &ItemStack, bottom: Option<&ItemStack>) -> Option<(ItemStack, i32)> {
    let rules = registry::rules(host);
    let id = item_id(host, top);
    let list = registry::enchantments(top, &id);
    let Some(bottom) = bottom else {
        return is_enchanted(top, &id)
            .then(|| Some((ground(host, top, &rules)?, rules.grinding_cost(&list))))?;
    };
    if top.count() > 1 || bottom.count() > 1 || top.item() != bottom.item() {
        return None;
    }
    let max = host.max_damage(top.item()).unwrap_or(0);
    let other = registry::enchantments(bottom, &id);
    let mut merged = list.clone();
    for (enchantment, level) in &other {
        let has = rules::level_in(&merged, enchantment);
        if !rules.is_curse(enchantment) || has == 0 {
            rules::set_level(&mut merged, enchantment, has.max(*level));
        }
    }
    let mut out = one(top)?;
    if max > 0 {
        out.set_damage(merged_damage(max, top.damage(), bottom.damage()));
    } else if host.max_stack_size(top.item()).unwrap_or(1) < 2
        || mod_api::ItemResource::of(top) != mod_api::ItemResource::of(bottom)
    {
        return None;
    }
    registry::set_enchantments(&mut out, &id, &merged);
    let mut out = ground(host, &out, &rules)?;
    if max == 0 {
        out.set_count(2).ok()?;
    }
    let cost = rules.grinding_cost(&list).saturating_add(rules.grinding_cost(&other));
    Some((out, cost))
}

// The player's grindstone --------------------------------------------------------------------------

/// `ExperienceHelper.award`: mends the player's items first, as an orb does.
fn award(host: &mut dyn ServerHost, player: PlayerRef, experience: i32) {
    if experience > 0 {
        let left = player.repair_items_with_xp(host, experience).unwrap_or(experience);
        if left > 0 {
            player.give_experience_points(host, left);
        }
    }
}

fn set_hand(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: Option<ItemStack>) -> bool {
    host.living(player.entity())
        .is_some_and(|living| living.set_hand_item(host, hand, stack) == Ok(true))
}

/// `MechanicalGrindstoneBlock.useItemOn`, for the grindstone or the drain at `machine`.
fn hold_to(
    machine: &mut Machine<'_>,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
) -> Option<InteractionResult> {
    let host = &*machine.host;
    let speed = create_kinetics::speed(host, machine.level, machine.pos)?.abs();
    if player.is_secondary_use_active(host) == Some(true) || speed < 30.0 {
        return None;
    }
    let creative = player.has_infinite_materials(host) == Some(true);
    if let Some(polished) = recipe(stack.item(), true, |r| r.results.first().cloned()).flatten() {
        let group = host.item_cooldown_group(stack);
        let fake = player.is_fake(host) == Some(true);
        if !fake && player.has_item_cooldown(host, &group) == Some(true) {
            return None;
        }
        if !machine::take_held(machine.host, player, hand, 1) {
            return None;
        }
        if !fake {
            player.set_item_cooldown(machine.host, &group, 10);
        }
        let (level, pos) = (machine.level, machine.pos);
        if stack.count() == 1 && !creative {
            set_hand(machine.host, player, hand, Some(polished.0));
        } else {
            machine::give(machine.host, level, pos, player, polished.0);
        }
        machine.sound("create:sanding_short", [1.0, 0.0], [1.0, 0.0]);
        return Some(InteractionResult::Success);
    }
    let other = match hand {
        Hand::Main => Hand::Off,
        Hand::Off => Hand::Main,
    };
    let bottom = machine::held(host, player, other);
    let (made, cost) = grind(host, stack, bottom.as_ref())?;
    if !set_hand(machine.host, player, hand, Some(made)) {
        return None;
    }
    if bottom.is_some() {
        set_hand(machine.host, player, other, None);
    }
    let mut dice = Dice::new(machine.host, machine.level);
    let experience = rules::grindstone_xp(cost, &mut |bound| dice.below(bound));
    award(machine.host, player, experience);
    let _ = machine.level.level_event(machine.host, 1042, machine.pos, 0);
    Some(InteractionResult::Success)
}

/// An empty hand takes the item off the drain below, and a fast grindstone hurts it.
fn take_from_below(machine: &mut Machine<'_>, player: PlayerRef, hand: Hand) -> Option<InteractionResult> {
    let [x, y, z] = machine.pos;
    let speed = create_kinetics::speed(&*machine.host, machine.level, machine.pos)
        .unwrap_or(0.0)
        .abs();
    let creative = player.is_creative(&*machine.host) == Some(true);
    let below = [x, y - 1, z];
    let state = machine.level.block_state(&*machine.host, below)?;
    if state.block().id(&*machine.host) != Some(DRAIN) {
        return None;
    }
    let mut drain = Machine {
        host: &mut *machine.host,
        level: machine.level,
        pos: below,
    };
    let stack = drain.slot(0)?;
    let idle = Compound::from([(TIME.into(), float(-1.0)), (APPLIED.into(), Tag::Byte(0))]);
    if !drain.set_slot(0, None, idle) {
        return None;
    }
    if !set_hand(machine.host, player, hand, Some(stack.clone())) {
        machine::give(machine.host, machine.level, below, player, stack);
    }
    if !creative && speed >= 32.0 {
        let kind = "create_enchantment_industry:grind";
        let _ = player.entity().hurt(machine.host, kind, speed / 32.0, None, None);
    }
    Some(InteractionResult::Success)
}

/// The block part of both: `true` is the grindstone, `false` the drain, which takes only what is
/// held to its top.
struct Clicks(bool);

#[mod_api::sunrise_part]
impl BlockPart for Clicks {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if !self.0 && click.hit.face != [0, 1, 0] {
            return None;
        }
        let HostSide::Server(host) = host else {
            return None;
        };
        if addons::is_wrench(&*host, stack) {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let pos = click.pos;
        hold_to(&mut Machine { host, level, pos }, player, click.hand, stack)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return None;
        };
        if !self.0 || click.stack.is_some() {
            return None;
        }
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let pos = click.pos;
        take_from_below(&mut Machine { host, level, pos }, player, click.hand)
    }

    fn fall_on(&self, level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        let _ = level;
        if !self.0 && event.kind == "minecraft:item" {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            LANDED.with_borrow_mut(|landed| landed.insert((event.dimension.to_owned(), pos)));
        }
    }
}

// The grindstone's block entity -------------------------------------------------------------------

/// The grindstone's own model turning. Older versions' grindstones ground the items put in them
/// and kept the experience: what one still holds falls out.
struct Grindstone;

#[mod_api::sunrise_part]
impl BlockPart for Grindstone {}

#[mod_api::sunrise_part]
impl BlockEntityPart for Grindstone {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let axis = create_kinetics::state_axis(host, event.state).unwrap_or(create_kinetics::TurnAxis::Y);
        let rpm = create_kinetics::client_rpm(host, event.pos);
        let draw = &mut *event.draw;
        if create_kinetics::draw_own_turning(host, draw, event.pos, event.state, axis, false, rpm) {
            create_kinetics::keep_unless_flashing(draw, event.pos);
        }
    }

    fn can_place_item(&self, _event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(false)
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let found = event.subject.with_view(|mut v| {
            let (level, pos) = (v.level(), v.position());
            let held = tank::experience(v.nbt(), 0).unwrap_or(0);
            let fresh = v.nbt().get(&"fluids".into()).is_none();
            let kept = legacy::take(level.dimension_id(), pos, held, fresh).unwrap_or(held);
            let mut items = Vec::new();
            for slot in 0..SLOTS as u32 {
                if let Some(stack) = v.item_slot(slot).and_then(|slot| slot.to_owned())
                    && v.set_item_slot(slot, None).is_ok()
                {
                    items.push(stack);
                }
            }
            if !fresh {
                v.set_nbt("fluids".into(), None);
            }
            (level, pos, kept, items)
        });
        let Some((level, pos, kept, items)) = found else {
            return;
        };
        let host = event.subject.host();
        for stack in items {
            let _ = level.pop_resource(host, pos, stack);
        }
        if kept > 0 {
            let [x, y, z] = machine::center(pos);
            level.award_experience(host, x, y, z, kept);
        }
    }
}

// The drain ----------------------------------------------------------------------------------------

fn float(value: f32) -> Tag {
    Tag::Float(value.to_bits())
}

fn time(data: &Compound) -> f32 {
    match data.get(&TIME.into()) {
        Some(Tag::Float(bits)) => {
            let time = f32::from_bits(*bits);
            if time.is_finite() { time.min(72_000.0) } else { -1.0 }
        }
        _ => -1.0,
    }
}

/// `getRelativeSpeed`: the slower of two stones turning against each other.
pub fn relative_speed(own: f32, above: f32) -> f32 {
    if own * above < 0.0 { own.abs().min(above.abs()) } else { 0.0 }
}

/// What a tick takes off the time left.
pub fn per_tick(relative: f32) -> f32 {
    (relative / 24.0).clamp(1.0, 128.0)
}

/// `getOutputSide`: the way a ground item leaves.
pub fn output_side(facing: &str, speed: f32) -> [i32; 3] {
    let speed = if matches!(facing, "west" | "north") { -speed } else { speed };
    let clockwise = match facing {
        "north" => [1, 0, 0],
        "east" => [0, 0, 1],
        "south" => [-1, 0, 0],
        _ => [0, 0, -1],
    };
    if speed > 0.0 { clockwise } else { clockwise.map(|c| -c) }
}

/// What a drain does in a tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// There is nothing to do.
    Idle,
    /// An item is new: work out its time.
    Start,
    Time(f32),
    /// The item is ground now; what comes of it leaves later.
    Apply,
    /// It leaves.
    Eject,
}

pub fn step(time: f32, applied: bool, holds: bool, relative: f32) -> Step {
    if relative == 0.0 || (time < 0.0 && !holds) {
        return Step::Idle;
    }
    if time == -1.0 && !applied {
        return Step::Start;
    }
    let left = time - per_tick(relative);
    match (applied, left) {
        (false, ..5.0) => Step::Apply,
        (true, ..=0.0) => Step::Eject,
        _ => Step::Time(left),
    }
}

fn duration(stack: &ItemStack, id: &str) -> i32 {
    recipe(stack.item(), false, |r| r.duration)
        .or_else(|| recipe(stack.item(), true, |_| 50))
        .unwrap_or_else(|| if is_enchanted(stack, id) { 50 } else { 10 })
}

/// The drain's tank after `amount` of `fluid` goes in, when all of it fits.
fn filled(data: &Compound, fluid: &str, amount: u32) -> Option<Tag> {
    let (held, has) = tank::read(data, 0);
    let same = held.as_deref().is_none_or(|held| {
        held == fluid || (tank::is_experience(held) && tank::is_experience(fluid))
    });
    let total = has.checked_add(amount).filter(|total| same && *total <= CAPACITY)?;
    Some(tank::list(&[(Some(held.as_deref().unwrap_or(fluid)), total)]))
}

/// `applyRecipe`: what the one item becomes, and the tank after it; `None` leaves it as it is.
fn apply(
    host: &dyn ServerHost,
    data: &Compound,
    stack: &ItemStack,
    dice: &mut Dice,
) -> Option<(Vec<ItemStack>, Option<Tag>)> {
    let ground_by_recipe = recipe(stack.item(), false, |r| {
        let fluids = if let Some((choice, amount)) = &r.takes {
            let (held, has) = tank::read(data, 0);
            let held = held.filter(|held| choice.takes(host, held) && has >= *amount)?;
            Some(tank::list(&[(Some(&held), has - amount)]))
        } else if let Some((fluid, amount)) = &r.gives {
            Some(filled(data, fluid, *amount)?)
        } else {
            None
        };
        let results = r
            .results
            .iter()
            .filter(|(_, chance)| *chance >= 1.0 || dice.unit() < *chance)
            .map(|(stack, _)| stack.clone())
            .collect();
        Some((results, fluids))
    });
    if let Some(Some(made)) = ground_by_recipe {
        return Some(made);
    }
    if let Some(polished) = recipe(stack.item(), true, |r| r.results.first().cloned()).flatten() {
        return Some((vec![polished.0], None));
    }
    let (made, cost) = grind(host, stack, None)?;
    let experience = rules::grindstone_xp(cost, &mut |bound| dice.below(bound));
    let fluids = filled(data, tank::EXPERIENCE, experience.max(0) as u32)?;
    Some((vec![made], Some(fluids)))
}

/// The part of the drain's own block entity type.
struct Drain;

#[mod_api::sunrise_part]
impl BlockPart for Drain {}

impl Drain {
    fn land(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3]) {
        let landed = LANDED.with_borrow_mut(|landed| {
            !landed.is_empty() && landed.remove(&(level.dimension_id().to_owned(), pos))
        });
        if !landed {
            return;
        }
        let host = event.subject.host();
        let [x, y, z] = pos.map(f64::from);
        let mut found = None;
        let _ = level.visit_entities_in(
            &*host,
            [x, y + 0.7, z],
            [x + 1.0, y + 1.2, z + 1.0],
            &mut |entity| match host.item_entity(entity) {
                Some(item) if entity.is_alive(&*host) == Some(true) => {
                    found = item.with_stack(&*host, |stack| stack.project()).flatten().map(|s| (item, s));
                    ControlFlow::Break(())
                }
                _ => ControlFlow::Continue(()),
            },
        );
        let Some((entity, stack)) = found else {
            return;
        };
        let taken = event
            .subject
            .with_view(|mut v| {
                (0..SLOTS as u32).all(|slot| v.item_slot(slot).is_none_or(|slot| slot.to_owned().is_none()))
                    && fits(v.nbt(), &stack)
                    && one(&stack).is_some_and(|one| v.set_item_slot(0, Some(one)).is_ok())
            })
            .unwrap_or(false);
        if taken {
            let host = event.subject.host();
            match stack.shrink(1) {
                Some(left) => drop(entity.set_stack(host, Some(left))),
                None => drop(entity.entity().discard(host)),
            }
        }
    }
}

/// Whether the drain's tank has room for what `stack` gives (its `insertItem`). A slot's rule has
/// no host to ask what the item is, so what it stores counts like what it has.
fn fits(data: &Compound, stack: &ItemStack) -> bool {
    let mut list = registry::enchantments(stack, "");
    list.extend(registry::enchantments(stack, ENCHANTED_BOOK));
    let enchanted = registry::known_grinding_cost(&list).max(0) as u32;
    let by_recipe = recipe(stack.item(), false, |r| r.gives.as_ref().map_or(0, |g| g.1)).unwrap_or(0);
    let room = CAPACITY.saturating_sub(tank::read(data, 0).1);
    enchanted.max(by_recipe) <= room
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Drain {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        let items = &event.entity.items;
        let empty = items.iter().all(Option::is_none);
        Some(event.slot == 0 && empty && fits(&event.entity.nbt, event.stack))
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(goggles::update_tag(event.entity.nbt()))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos, state, mut data)) = event
            .subject
            .with_view(|v| (v.level(), v.position(), v.state(), v.nbt().clone()))
        else {
            return;
        };
        let put = |event: &mut BlockEntityTickEvent<'_>, data: &mut Compound, key: &str, tag: Tag| {
            data.insert(key.into(), tag.clone());
            event.subject.with_view(|mut v| v.set_nbt(key.into(), Some(tag)));
        };
        if let Some(held) = tank::experience(&data, 0) {
            let fresh = data.get(&"fluids".into()).is_none();
            if let Some(old) = legacy::take(level.dimension_id(), pos, held, fresh)
                && old != held
            {
                put(event, &mut data, "fluids", tank::experience_list(&[old]));
            }
        }
        // Read once, so that `can_place_item` knows what enchantments are worth.
        drop(registry::rules(&*event.subject.host()));
        Self::land(event, level, pos);
        let stacks = event
            .subject
            .with_view(|v| {
                (0..SLOTS as u32)
                    .map(|slot| v.item_slot(slot).and_then(|slot| slot.to_owned()))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let host = event.subject.host();
        let facing = {
            let facts = host.block_states();
            let facing = state.property(&facts, "facing").ok().flatten();
            facing.unwrap_or("north").to_owned()
        };
        let own = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
        let above = above_speed(&*host, level, pos, &facing);
        let applied = tank::flag(&data, APPLIED);
        let holds = stacks.iter().any(Option::is_some);
        match step(time(&data), applied, holds, relative_speed(own, above)) {
            Step::Idle => {}
            Step::Start => {
                let first = stacks.first().and_then(Option::as_ref);
                let time = first.map_or(0, |stack| duration(stack, &item_id(&*host, stack)));
                put(event, &mut data, TIME, float(time as f32));
            }
            Step::Time(left) => put(event, &mut data, TIME, float(left)),
            Step::Apply => {
                let mut dice = Dice::new(host, level);
                if let Some(stack) = stacks.first().and_then(Option::as_ref)
                    && let Some(item) = one(stack)
                {
                    // What can't be ground leaves as it is.
                    let (made, fluids) = apply(&*host, &data, &item, &mut dice)
                        .unwrap_or_else(|| (vec![item], None));
                    // A hopper can leave a whole stack: the rest of it is ground after this one.
                    let rest = stack.clone().shrink(1);
                    if let Some(fluids) = fluids {
                        put(event, &mut data, "fluids", fluids);
                    }
                    event.subject.with_view(|mut v| {
                        let _ = v.set_item_slot(0, rest);
                        for (slot, stack) in (1..SLOTS as u32).zip(made) {
                            let _ = v.set_item_slot(slot, Some(stack));
                        }
                    });
                    let _ = level.level_event(event.subject.host(), 1042, pos, 0);
                }
                put(event, &mut data, APPLIED, Tag::Byte(1));
                put(event, &mut data, TIME, float(LEAVING));
            }
            Step::Eject => {
                let side = output_side(&facing, own).map(f64::from);
                let [x, y, z] = machine::center(pos);
                let motion = [side[0] / 16.0, 0.125, side[2] / 16.0];
                for (slot, stack) in stacks.into_iter().enumerate().skip(1) {
                    let Some(stack) = stack else { continue };
                    let gone = event
                        .subject
                        .with_view(|mut v| v.set_item_slot(slot as u32, None).is_ok());
                    if gone == Some(true) {
                        let host = event.subject.host();
                        let (x, z) = (x + side[0] * 0.5, z + side[2] * 0.5);
                        let _ = level.spawn_item_with_motion(host, x, y + 0.5, z, stack, motion, 10);
                    }
                }
                put(event, &mut data, APPLIED, Tag::Byte(0));
                put(event, &mut data, TIME, float(-1.0));
            }
        }
        goggles::sync(event.subject.host(), level, pos, &data);
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        crate::give_back(event, 1);
    }

    /// `GrindstoneDrainRenderer`: the mechanical grindstone's model on the drain's axis, turning.
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        let facing =
            create_kinetics::state_facing(host, event.state).unwrap_or(mod_api::Direction::North);
        let axis = create_kinetics::TurnAxis::of(facing);
        let state = format!("{GRINDSTONE}[axis={}]", axis.name());
        let rpm = create_kinetics::client_rpm(host, event.pos);
        let draw = &mut *event.draw;
        if create_kinetics::draw_state_turning(host, draw, event.pos, &state, axis, false, rpm) {
            create_kinetics::keep_unless_flashing(draw, event.pos);
        }
    }
}

/// The speed of the grindstone above a drain facing `facing`, if it turns on the same axis.
fn above_speed(host: &dyn ServerHost, level: LevelRef, [x, y, z]: [i32; 3], facing: &str) -> f32 {
    let above = [x, y + 1, z];
    let axis = if matches!(facing, "north" | "south") { "z" } else { "x" };
    let Some(state) = level.block_state(host, above) else {
        return 0.0;
    };
    if state.block().id(host) != Some(GRINDSTONE)
        || state.property(&host.block_states(), "axis").ok().flatten() != Some(axis)
    {
        return 0.0;
    }
    create_kinetics::speed(host, level, above).unwrap_or(0.0)
}

pub fn register(r: &mut dyn Registrar) {
    let grindstone = r.block_key(GRINDSTONE);
    // No side reaches the slots: they are only what an older version left in them.
    r.block_container(
        &grindstone,
        ModContainer {
            slots: SLOTS,
            ..ModContainer::default()
        },
    );
    r.block_part(grindstone, Clicks(true));
    let be = r
        .block_entity_type("mechanical_grindstone")
        .blocks(&[GRINDSTONE])
        .build();
    if let Err(e) = r.block_entity_part(&be, Grindstone) {
        log::error!("the mechanical grindstone was refused: {e:?}");
    }

    let drain = r.block_key(DRAIN);
    let mut insert_rules = vec![ModContainerInsertRule::Any; SLOTS];
    insert_rules[0] = ModContainerInsertRule::OnlyWhenEmpty;
    r.block_container(
        &drain,
        ModContainer {
            slots: SLOTS,
            // Every side but the bottom.
            faces: std::array::from_fn(|face| if face == 0 { Vec::new() } else { vec![0] }),
            inputs: vec![0],
            insert_rules,
            ..ModContainer::default()
        },
    );
    let mut tank = ModFluidTanks::default();
    tank.tanks = vec![CAPACITY as i32];
    // `faces` can't follow the block's facing: the side its shaft is on is the one too many.
    tank.faces = std::array::from_fn(|face| if face < 2 { Vec::new() } else { vec![0] });
    tank.inputs = vec![0];
    tank.outputs = vec![0];
    r.block_fluids(&drain, tank);
    r.block_part(drain, Clicks(false));
    // Not with the other machines: a type with a kinetic block can't have a settings box.
    let drain_be = r.block_entity_type("grindstone_drain").blocks(&[DRAIN]).build();
    if let Err(e) = r.block_entity_part(&drain_be, Drain) {
        log::error!("the grindstone drain was refused: {e:?}");
    }
    #[cfg(not(test))]
    {
        use create::api::kinetics::{Axis, KineticPart, register_part};
        let turning = register_part(r, GRINDSTONE, &be, |q| {
            let axis = q
                .property("axis")
                .and_then(create_kinetics::parse_axis)
                .unwrap_or(Axis::Y);
            Some(KineticPart::shaft(axis).with_impact(4.0))
        });
        let drained = register_part(r, DRAIN, &drain_be, |q| {
            let facing = q
                .property("facing")
                .and_then(create_kinetics::parse_direction)
                .unwrap_or(mod_api::Direction::North);
            Some(KineticPart::half(facing).with_impact(4.0))
        });
        for refused in [turning.err(), drained.err()].into_iter().flatten() {
            log::error!("a grindstone was refused as a kinetic block: {refused}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn the_stones_grind_only_against_each_other() {
        assert_eq!(relative_speed(64.0, -32.0), 32.0);
        assert_eq!(relative_speed(-16.0, 256.0), 16.0);
        assert_eq!(relative_speed(64.0, 64.0), 0.0);
        assert_eq!(relative_speed(64.0, 0.0), 0.0);
        assert_eq!([1.0, 24.0, 256.0].map(per_tick), [1.0, 1.0, 256.0 / 24.0]);
    }

    #[test]
    fn an_item_is_ground_and_then_leaves() {
        let mut time = -1.0;
        let mut applied = false;
        let mut seen = Vec::new();
        for _ in 0..200 {
            match step(time, applied, true, 24.0) {
                Step::Idle => panic!("it holds an item"),
                Step::Start => (time, applied) = (50.0, false),
                Step::Time(left) => time = left,
                Step::Apply => {
                    seen.push("ground");
                    (time, applied) = (LEAVING, true);
                }
                Step::Eject => {
                    seen.push("left");
                    break;
                }
            }
        }
        assert_eq!(seen, ["ground", "left"]);
        assert_eq!(step(-1.0, false, false, 24.0), Step::Idle);
        assert_eq!(step(30.0, false, true, 0.0), Step::Idle, "nothing turns");
    }

    #[test]
    fn a_ground_item_leaves_to_the_side_the_drain_turns() {
        assert_eq!(output_side("south", 16.0), [-1, 0, 0]);
        assert_eq!(output_side("north", 16.0), [-1, 0, 0]);
        assert_eq!(output_side("east", -16.0), [0, 0, -1]);
    }

    #[test]
    fn a_drain_takes_only_what_fits_whole() {
        let data = Compound::from([("fluids".into(), tank::experience_list(&[990]))]);
        assert!(filled(&data, tank::EXPERIENCE, 11).is_none());
        assert_eq!(filled(&data, tank::EXPERIENCE, 10), Some(tank::experience_list(&[1000])));
        let water = Compound::from([("fluids".into(), tank::list(&[(Some("minecraft:water"), 5)]))]);
        assert!(filled(&water, tank::EXPERIENCE, 1).is_none());
        // An older version's drain can hold more than its tank.
        let old = Compound::from([("fluids".into(), tank::experience_list(&[8000]))]);
        assert!(filled(&old, tank::EXPERIENCE, 1).is_none());
    }

    #[test]
    fn two_worn_items_mend_each_other() {
        assert_eq!(merged_damage(100, 80, 70), 45);
        assert_eq!(merged_damage(100, 10, 10), 0);
    }

    #[test]
    fn a_result_with_an_amount_is_a_fluid() {
        assert_eq!(
            fluid_result(&json!({"id": "a:xp", "amount": 27})),
            Some(("a:xp".to_owned(), 27))
        );
        assert_eq!(fluid_result(&json!({"id": "a:nugget", "count": 2})), None);
    }

    #[test]
    fn a_saved_time_is_kept_sane() {
        let of = |time: f32| super::time(&Compound::from([(TIME.into(), float(time))]));
        assert_eq!(of(f32::NAN), -1.0);
        assert_eq!(of(f32::MAX), 72_000.0);
        assert_eq!(super::time(&Compound::new()), -1.0);
    }
}
