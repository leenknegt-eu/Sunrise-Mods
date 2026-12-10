//! The Alloy Forge: a 9-input, 1-fuel, 1-output machine that crafts
//! `alloyed:forging` (shapeless) and `alloyed:forging_shaped` recipes.
//!
//! Upstream's `ForgeBlockEntity` keeps its own `ItemStackHandler` of 11 slots
//! (0..8 ingredients, 9 fuel, 10 result), a `ContainerData` of progress, max
//! progress, lit time and fuel amount, and ticks recipes from `RecipeManager`.
//! Here the slots are the engine's [`ModContainer`], the progress fields are the
//! block entity's saved NBT and menu data slots, and the recipes are read from
//! the server's recipe table by this port's own matching code.

use mod_api::{
    AnimateTickEvent, BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockUpdateFlags,
    CanPlaceItemEvent, ClientHost, Compound, Host, HostBlockStates, HostSide, InteractionResult,
    ItemStack, LevelRef, MenuPart, MenuSlotRulesEvent, ModContainer, ParticleKey, ParticleOptions,
    Registrar, ServerHost, SoundPlay, SoundSource, Tag, UseWithoutItemEvent,
};
use std::sync::OnceLock;
use std::sync::{RwLock, RwLockReadGuard};

pub const BLOCK: &str = "alloyed:forge";
pub const MENU: &str = "alloyed:forge";
/// Ingredient slots (upstream's `INGREDIENT_SLOTS`).
pub const INPUTS: std::ops::Range<u32> = 0..9;
/// The fuel slot.
pub const FUEL: u32 = 9;
/// The result slot (upstream's `RESULT_SLOT_INDEX`).
pub const RESULT: u32 = 10;
pub const SLOTS: usize = 11;
/// `ForgeBlockEntity`'s default `maxProgress`.
pub const DEFAULT_MAX_PROGRESS: i32 = 72;
/// The default `cookingtime` of both forging recipe codecs.
pub const DEFAULT_COOK_TIME: i32 = 200;

const RECIPE_SHAPED: &str = "alloyed:forging_shaped";
const RECIPE_SHAPELESS: &str = "alloyed:forging";

const PROGRESS: &str = "forge.progress";
const LIT_TIME: &str = "forge.lit_time";
const MAX_PROGRESS: &str = "forge.max_progress";
const FUEL_AMOUNT: &str = "forge.fuel_amount";
/// The inputs last seen, so a slot change resets progress as upstream's
/// `ItemStackHandler.onContentsChanged` does for slots 0..8.
const INPUTS_SEEN: &str = "forge.inputs_seen";

static SMOKE: OnceLock<ParticleKey> = OnceLock::new();
static FLAME: OnceLock<ParticleKey> = OnceLock::new();

/// `ForgeBlockEntity`'s item handler as the engine's container.
///
/// `getSlotsForFace`: ingredients from above, fuel from the sides, the result
/// from below. `canPlaceItemThroughFace` takes nothing in the result slot;
/// `canTakeItemThroughFace` is true for every slot a face reaches, so a hopper
/// above may also pull ingredients and one at a side may pull fuel.
pub fn container() -> ModContainer {
    let inputs: Vec<usize> = INPUTS.map(|s| s as usize).collect();
    ModContainer {
        slots: SLOTS,
        // Direction numbers: down, up, north, south, west, east.
        faces: [
            vec![RESULT as usize],
            inputs,
            vec![FUEL as usize],
            vec![FUEL as usize],
            vec![FUEL as usize],
            vec![FUEL as usize],
        ],
        inputs: (0..=FUEL as usize).collect(),
        outputs: (0..SLOTS).collect(),
        insert_rules: Vec::new(),
        menu: Some(MENU.to_owned()),
        ..Default::default()
    }
}

pub fn register(r: &mut dyn Registrar) {
    let _ = SMOKE.set(r.particle_key("minecraft:smoke"));
    let _ = FLAME.set(r.particle_key("minecraft:flame"));
    let key = r.block_key(BLOCK);
    r.block_container(&key, container());
    let kind = r.block_entity_type("forge").blocks(&[BLOCK]).build();
    if let Err(error) = r.block_entity_part(&kind, ForgeEntityPart) {
        log::error!("the forge's block entity was refused: {error:?}");
    }
    r.block_part(key, ForgeBlockPart);
    r.menu_part(MENU, ForgeMenuPart);
}

// ---------------------------------------------------------------------------
// Recipes
// ---------------------------------------------------------------------------

/// One ingredient of a forging recipe, as the server parsed it.
pub type Need = mod_api::Ingredient;

/// A shaped forging pattern: `width` by `height` cells, row-major, `None` for
/// a hole (a space in the pattern).
#[derive(Clone, Debug)]
pub struct Shaped {
    pub width: usize,
    pub height: usize,
    pub cells: Vec<Option<Need>>,
}

/// A forging recipe the Forge can run.
#[derive(Clone, Debug)]
pub struct Rule {
    pub shaped: Option<Shaped>,
    pub shapeless: Option<Vec<Need>>,
    pub result: ItemStack,
    pub cook_time: i32,
}

/// Every forging recipe in force, published on each server data load so a
/// `/reload` re-reads tags with it.
#[derive(Default)]
struct Rules {
    shaped: Vec<Rule>,
    shapeless: Vec<Rule>,
}

static RULES: RwLock<Option<Rules>> = RwLock::new(None);

fn rules() -> RwLockReadGuard<'static, Option<Rules>> {
    RULES.read().unwrap_or_else(|e| e.into_inner())
}

/// Forgets the published recipes (the server is starting or has stopped).
pub fn clear() {
    *RULES.write().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Read the server's forging recipes, resolving each ingredient against the
/// tags in force (`RecipeManager`'s recipe table).
pub fn publish(context: &dyn mod_api::ReloadContext) {
    let mut shaped = Vec::new();
    let mut shapeless = Vec::new();
    for (kind, out) in [
        (RECIPE_SHAPED, &mut shaped),
        (RECIPE_SHAPELESS, &mut shapeless),
    ] {
        for recipe in context.recipes_of_type(kind).iter() {
            let json = &recipe.json;
            let Ok(Some(result)) = context.recipe_result(&json["result"].to_string()) else {
                continue;
            };
            let cook_time = json["cookingtime"]
                .as_i64()
                .unwrap_or(DEFAULT_COOK_TIME as i64) as i32;
            if let Some(pattern) = json.get("pattern").and_then(|p| p.as_array()) {
                let Some(key) = json.get("key").and_then(|k| k.as_object()) else {
                    continue;
                };
                let height = pattern.len();
                let Some(width) = pattern
                    .first()
                    .and_then(|r| r.as_str())
                    .map(|r| r.chars().count())
                else {
                    continue;
                };
                if height == 0 || width == 0 || height > 3 || width > 3 {
                    continue;
                }
                let mut cells = Vec::with_capacity(width * height);
                let mut ok = true;
                'rows: for row in pattern {
                    let Some(row) = row.as_str().filter(|r| r.chars().count() == width) else {
                        ok = false;
                        break;
                    };
                    for c in row.chars() {
                        if c == ' ' {
                            cells.push(None);
                        } else {
                            let Some(need) = key
                                .get(&c.to_string())
                                .and_then(|v| context.recipe_ingredient(&v.to_string()).ok().flatten())
                            else {
                                ok = false;
                                break 'rows;
                            };
                            cells.push(Some(need));
                        }
                    }
                }
                if ok {
                    out.push(Rule {
                        shaped: Some(Shaped {
                            width,
                            height,
                            cells,
                        }),
                        shapeless: None,
                        result,
                        cook_time,
                    });
                }
                continue;
            }
            let Some(ingredients) = json.get("ingredients").and_then(|i| i.as_array()) else {
                continue;
            };
            let needs: Option<Vec<Need>> = ingredients
                .iter()
                .map(|v| context.recipe_ingredient(&v.to_string()).ok().flatten())
                .collect();
            let Some(shapeless) = needs else {
                continue;
            };
            out.push(Rule {
                shaped: None,
                shapeless: Some(shapeless),
                result,
                cook_time,
            });
        }
    }
    log::info!(
        "alloyed: {} shaped and {} shapeless forging recipes",
        shaped.len(),
        shapeless.len()
    );
    *RULES.write().unwrap_or_else(|e| e.into_inner()) = Some(Rules { shaped, shapeless });
}

/// The first recipe the nine input slots satisfy: shaped recipes first, then
/// shapeless, as upstream's two `CachedCheck`s are asked.
pub fn plan(host: &dyn Host, slots: &[Option<ItemStack>]) -> Option<Rule> {
    let guard = rules();
    let rules = guard.as_ref()?;
    let test = |need: &Need, stack: &ItemStack| need.test(host, stack);
    let inputs = &slots[..INPUTS.end as usize];
    find_shaped(rules.shaped.iter(), inputs, &test)
        .or_else(|| find_shapeless(rules.shapeless.iter(), inputs, &test))
        .cloned()
}

/// The first shapeless recipe the nine input slots satisfy, as
/// `StackedItemContents.canCraft` does: every ingredient takes one whole slot.
pub fn find_shapeless<'a>(
    rules: impl IntoIterator<Item = &'a Rule>,
    slots: &[Option<ItemStack>],
    test: &dyn Fn(&Need, &ItemStack) -> bool,
) -> Option<&'a Rule> {
    let filled: Vec<&ItemStack> = slots.iter().flatten().collect();
    rules.into_iter().find(|rule| {
        let Some(ingredients) = &rule.shapeless else {
            return false;
        };
        ingredients.len() == filled.len() && assignable(ingredients, &filled, test)
    })
}

/// Whether every ingredient takes a distinct slot (a perfect matching).
pub fn assignable(
    ingredients: &[Need],
    stacks: &[&ItemStack],
    test: &dyn Fn(&Need, &ItemStack) -> bool,
) -> bool {
    fn augment(
        ingredient: usize,
        ingredients: &[Need],
        stacks: &[&ItemStack],
        assigned: &mut [Option<usize>],
        seen: &mut [bool],
        test: &dyn Fn(&Need, &ItemStack) -> bool,
    ) -> bool {
        for (slot, stack) in stacks.iter().enumerate() {
            if seen[slot] || !test(&ingredients[ingredient], stack) {
                continue;
            }
            seen[slot] = true;
            if assigned[slot].is_none()
                || augment(
                    assigned[slot].unwrap(),
                    ingredients,
                    stacks,
                    assigned,
                    seen,
                    test,
                )
            {
                assigned[slot] = Some(ingredient);
                return true;
            }
        }
        false
    }
    if ingredients.len() > stacks.len() {
        return false;
    }
    let mut assigned = vec![None; stacks.len()];
    (0..ingredients.len()).all(|i| {
        augment(
            i,
            ingredients,
            stacks,
            &mut assigned,
            &mut vec![false; stacks.len()],
            test,
        )
    })
}

/// The first shaped recipe the 3x3 grid satisfies, in either orientation at
/// any offset, as vanilla's `ShapedRecipePattern.matches(CraftingInput)`.
pub fn find_shaped<'a>(
    rules: impl IntoIterator<Item = &'a Rule>,
    slots: &[Option<ItemStack>],
    test: &dyn Fn(&Need, &ItemStack) -> bool,
) -> Option<&'a Rule> {
    rules.into_iter().find(|rule| {
        rule.shaped
            .as_ref()
            .is_some_and(|shaped| shaped_matches(shaped, slots, test))
    })
}

/// `ShapedRecipePattern.matches` on a fixed 3x3 grid: the pattern fits at any
/// offset, normal or mirrored, and every cell outside it is empty.
pub fn shaped_matches(
    shaped: &Shaped,
    slots: &[Option<ItemStack>],
    test: &dyn Fn(&Need, &ItemStack) -> bool,
) -> bool {
    if slots.len() != 9 || shaped.width > 3 || shaped.height > 3 {
        return false;
    }
    for oy in 0..=(3 - shaped.height) {
        for ox in 0..=(3 - shaped.width) {
            for mirror in [false, true] {
                let mut ok = true;
                'grid: for row in 0..3 {
                    for col in 0..3 {
                        let inside = col >= ox
                            && row >= oy
                            && col < ox + shaped.width
                            && row < oy + shaped.height;
                        let need = if inside {
                            let px = col - ox;
                            let py = row - oy;
                            let px = if mirror { shaped.width - 1 - px } else { px };
                            shaped.cells[py * shaped.width + px].as_ref()
                        } else {
                            None
                        };
                        match (need, &slots[row * 3 + col]) {
                            (Some(need), Some(stack)) if test(need, stack) => {}
                            (None, None) => {}
                            _ => {
                                ok = false;
                                break 'grid;
                            }
                        }
                    }
                }
                if ok {
                    return true;
                }
            }
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Saved state
// ---------------------------------------------------------------------------

/// The machine's saved counters, as upstream's block entity keeps them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Saved {
    pub progress: i32,
    pub max_progress: i32,
    pub lit_time: i32,
    pub fuel_amount: i32,
    pub inputs_seen: i64,
}

impl Saved {
    pub fn read(nbt: &Compound) -> Self {
        let int = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::Int(v)) => *v,
            _ => 0,
        };
        let inputs_seen = match nbt.get(&INPUTS_SEEN.into()) {
            Some(Tag::Long(v)) => *v,
            _ => 0,
        };
        Self {
            progress: int(PROGRESS),
            max_progress: int(MAX_PROGRESS),
            lit_time: int(LIT_TIME),
            fuel_amount: int(FUEL_AMOUNT),
            inputs_seen,
        }
    }

    fn write(&self, view: &mut mod_api::BlockEntityView<'_>) {
        view.set_nbt(PROGRESS.into(), Some(Tag::Int(self.progress)));
        view.set_nbt(MAX_PROGRESS.into(), Some(Tag::Int(self.max_progress)));
        view.set_nbt(LIT_TIME.into(), Some(Tag::Int(self.lit_time)));
        view.set_nbt(FUEL_AMOUNT.into(), Some(Tag::Int(self.fuel_amount)));
        view.set_nbt(INPUTS_SEEN.into(), Some(Tag::Long(self.inputs_seen)));
    }

    fn data(&self) -> [i32; 4] {
        [self.progress, self.max_progress, self.lit_time, self.fuel_amount]
    }
}

/// A cheap fingerprint of the nine input slots, for noticing a change
/// between ticks without allocating: each slot's item registry id, count and
/// damage, mixed with FNV-1a. Zero for an empty grid.
pub fn input_fingerprint(host: &dyn Host, slots: &[Option<ItemStack>]) -> i64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for slot in &slots[..INPUTS.end as usize] {
        let (id, count, damage) = match slot {
            Some(stack) => (
                u64::from(stack.item().registry_id(host).unwrap_or(u32::MAX)),
                u64::from(stack.count()),
                u64::from(stack.damage()),
            ),
            None => (u64::MAX, 0, 0),
        };
        for value in [id, count, damage] {
            hash ^= value;
            hash = hash.wrapping_mul(0x100_0000_01b3);
        }
    }
    hash as i64
}

/// Upstream's `resetProgress`: no recipe, progress 0, the default max.
pub fn reset(saved: &mut Saved) {
    saved.progress = 0;
    saved.max_progress = DEFAULT_MAX_PROGRESS;
}

/// One tick's progress with a matching rule: with fire, count toward the cook time (true when
/// the craft is ready); without it, upstream's `hasRecipe` is false and `resetProgress` runs.
pub fn advance(saved: &mut Saved, cook_time: i32, burned: bool) -> bool {
    if !burned {
        reset(saved);
        return false;
    }
    saved.max_progress = cook_time;
    saved.progress += 1;
    saved.progress == saved.max_progress
}

/// The arrow's drawn width out of 26 for `progress` of `max`.
pub fn arrow_width(progress: i32, max: i32) -> i32 {
    if max != 0 && progress != 0 {
        progress * 26 / max
    } else {
        0
    }
}

/// The flame's drawn height out of 17 for `lit` of `fuel`.
pub fn flame_height(lit: i32, fuel: i32) -> i32 {
    if fuel == 0 {
        return 0;
    }
    let percentage = lit as f32 / fuel as f32;
    (percentage * 17.0) as i32
}

// ---------------------------------------------------------------------------
// The block entity
// ---------------------------------------------------------------------------

pub struct ForgeBlockPart;

#[mod_api::sunrise_part]
impl BlockPart for ForgeBlockPart {
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        match host {
            // Upstream opens the menu on the server and answers SUCCESS_SERVER
            // on the client, which does not swing the arm.
            HostSide::Client(_) => Some(InteractionResult::SuccessServer),
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let forge = host.block_entity(level, click.pos)?;
                let player = host.player(click.player)?;
                match player.open_menu(host, forge) {
                    Ok(true) => Some(InteractionResult::SuccessServer),
                    _ => Some(InteractionResult::Fail),
                }
            }
        }
    }

    /// `ForgeBlock.animateTick`: crackle and the front's smoke and flame.
    fn animate_tick(&self, host: &mut dyn ClientHost, event: &mut AnimateTickEvent<'_>) {
        let facts = host.block_states();
        if event.state.property(&facts, "lit").ok().flatten() != Some("true") {
            return;
        }
        let pos = event.pos;
        let (x, y, z) = (
            f64::from(pos.x) + 0.5,
            f64::from(pos.y),
            f64::from(pos.z) + 0.5,
        );
        let random = &mut *event.random;
        if random.next_int_bound(10) == 0 {
            let sound = SoundPlay::at("alloyed:forge_crackle", SoundSource::Blocks, [x, y + 0.5, z])
                .with_volume(0.5 + random.next_float())
                .with_pitch(random.next_float() * 0.7 + 0.6);
            let _ = host.play_local_sound(&sound, 0);
        }
        let facing = event
            .state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north");
        let (step_x, step_z) = step(facing);
        let r1 = random.next_double() * 0.6 - 0.3;
        let r2 = if step_x != 0 { f64::from(step_x) * 0.52 } else { r1 };
        let r3 = random.next_double() * 6.0 / 16.0;
        let r4 = if step_z != 0 { f64::from(step_z) * 0.52 } else { r1 };
        let at = [x + r2, y + r3, z + r4];
        for particle in [SMOKE.get(), FLAME.get()].into_iter().flatten() {
            let options = ParticleOptions::simple(*particle);
            let _ = host.add_particle(&options, at, [0.0; 3]);
        }
    }

}

pub struct ForgeEntityPart;

// A block entity part is a block part too; its block hooks live on
// [`ForgeBlockPart`], and only the entity hooks are attached here.
#[mod_api::sunrise_part]
impl BlockPart for ForgeEntityPart {}

impl ForgeEntityPart {
    /// One machine tick (`ForgeBlockEntity.tick`), from the saved counters and slots.
    fn tick(event: &mut BlockEntityTickEvent<'_>) {
        // One loan to read the machine.
        let Some((pos, level, state, handle, mut saved, mut slots)) =
            event.subject.with_view(|v| {
                let slots: [Option<ItemStack>; SLOTS] = std::array::from_fn(|slot| {
                    v.item_slot(slot as u32).and_then(|s| s.to_owned())
                });
                (
                    v.position(),
                    v.level(),
                    v.state(),
                    v.handle(),
                    Saved::read(v.nbt()),
                    slots,
                )
            })
        else {
            return;
        };
        let before = saved;
        let changed = {
        let host = event.subject.host();
        // A changed input slot resets the craft, as upstream's handler does.
        if input_fingerprint(&*host, &slots) != saved.inputs_seen {
            reset(&mut saved);
            saved.inputs_seen = input_fingerprint(&*host, &slots);
        }

        // `tick`: burn the remaining fuel, then progress a matching recipe.
        let lit_before = saved.lit_time > 0;
        if lit_before {
            saved.lit_time -= 1;
        } else {
            saved.lit_time = 0;
        }
        let mut lit_flag = lit_before;
        let mut matched = plan(&*host, &slots);
        // `hasRecipe`: the result slot must be empty or stackable.
        if let Some(slot) = &slots[RESULT as usize]
            && host.max_stack_size(slot.item()).unwrap_or(64) <= 1
        {
            matched = None;
        }
        match matched {
            Some(rule) => {
                let fueled = saved.lit_time > 0;
                let burned = fueled || burn_fuel(&mut saved, &mut slots, host);
                // `tick`'s `setChanged(..., true)` lights the block whenever it
                // progresses, including the tick that just lit fresh fuel.
                lit_flag = burned;
                if advance(&mut saved, rule.cook_time, burned) {
                    craft(&mut saved, &mut slots, &rule, state, pos, level, host);
                }
            }
            None => reset(&mut saved),
        }

        let lit = if lit_flag { "true" } else { "false" };
        let _ = level.set_block_property(
            host,
            pos,
            "lit",
            lit,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );

        saved.inputs_seen = input_fingerprint(&*host, &slots);
        let changed = saved != before;
        if changed {
            let _ = handle.set_changed(host);
        }
        changed
        };

        // Write the counters, slots and menu data back.
        event.subject.with_view(|mut view| {
            saved.write(&mut view);
            for (slot, stack) in slots.iter().enumerate() {
                let current = view.item_slot(slot as u32).and_then(|s| s.to_owned());
                if current != *stack {
                    let _ = view.set_item_slot(slot as u32, stack.clone());
                }
            }
            for (index, value) in saved.data().iter().enumerate() {
                view.set_data_slot(index as u32, *value);
            }
        });
        let _ = changed;
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ForgeEntityPart {
    fn block_entity_on_load(&self, event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
        let mod_api::BlockEntitySideScope::Server(scope) = &mut event.subject else {
            return;
        };
        scope.with_view(|mut view| {
            let saved = Saved::read(view.nbt());
            view.set_data_slots(&saved.data());
        });
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        Self::tick(event);
    }

    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        // `ForgeBlockEntity.canPlaceItem`: the result slot takes nothing.
        // The fuel slot's burn-time rule needs the level's fuel values, which
        // this query has no Host for; the menu checks it, and unburnable fuel
        // just sits in the slot.
        match event.slot {
            slot if slot == RESULT as usize => Some(false),
            _ => None,
        }
    }
}

/// Whether a stack may go in the fuel slot: anything with a burn time, and a
/// bucket (`FurnaceFuelSlot.isBucket`), whose empty form the furnace leaves.
pub fn fuel_accepted(host: &dyn Host, item: mod_api::ItemKey) -> bool {
    if host.item_burn_time(item).is_some_and(|t| t > 0) {
        return true;
    }
    item.id(host)
        .is_some_and(|id| id == "minecraft:bucket" || id.ends_with("_bucket"))
}

/// `ForgeBlockEntity.burnFuel`: consume one fuel item when the fire is out.
fn burn_fuel(saved: &mut Saved, slots: &mut [Option<ItemStack>; SLOTS], host: &mut dyn ServerHost) -> bool {
    if saved.lit_time != 0 {
        return false;
    }
    let Some(fuel) = slots[FUEL as usize].clone() else {
        return false;
    };
    let Some(burn) = host.item_burn_time(fuel.item()).filter(|t| *t > 0) else {
        return false;
    };
    saved.fuel_amount = burn;
    saved.lit_time = burn;
    if fuel.count() > 1 {
        match fuel.shrink(1) {
            Some(left) => {
                slots[FUEL as usize] = Some(left);
                true
            }
            None => false,
        }
    } else {
        slots[FUEL as usize] = host.item_crafting_remainder(&fuel);
        true
    }
}

/// `ForgeBlockEntity.craftItem`: take one item from each ingredient slot, leave
/// each one's crafting remainder in front of the Forge, and put the result in
/// the result slot.
#[allow(clippy::too_many_arguments)]
fn craft(
    saved: &mut Saved,
    slots: &mut [Option<ItemStack>; SLOTS],
    rule: &Rule,
    state: mod_api::BlockState,
    pos: [i32; 3],
    level: LevelRef,
    host: &mut dyn ServerHost,
) {
    let facing = {
        let facts = host.block_states();
        state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north")
            .to_owned()
    };
    let direction = counter_clockwise(&facing);
    for slot in INPUTS {
        let Some(stack) = &slots[slot as usize] else {
            continue;
        };
        if let Some(remainder) = host.item_crafting_remainder(stack) {
            let (dx, dz) = step(direction);
            let _ = level.spawn_item_with_motion(
                host,
                f64::from(pos[0]) + 0.5 + f64::from(dx) * 0.25,
                f64::from(pos[1]) + 0.7,
                f64::from(pos[2]) + 0.5 + f64::from(dz) * 0.25,
                remainder,
                [f64::from(dx) * 0.08, 0.25, f64::from(dz) * 0.08],
                10,
            );
        }
    }
    for slot in INPUTS {
        slots[slot as usize] = slots[slot as usize].take().and_then(|stack| stack.shrink(1));
    }
    slots[RESULT as usize] = match slots[RESULT as usize].clone() {
        Some(mut held) if held.same_item(&rule.result) && held.same_components(&rule.result) => {
            let total = held.count().saturating_add(rule.result.count());
            // Upstream's `copyWithCount` can overflow the stack limit; a write
            // that the registry refuses keeps the slot as it was.
            let before = held.clone();
            if held.set_count(total).is_ok() { Some(held) } else { Some(before) }
        }
        _ => Some(rule.result.clone()),
    };
    reset(saved);
}

fn counter_clockwise(facing: &str) -> &'static str {
    match facing {
        "north" => "west",
        "west" => "south",
        "south" => "east",
        _ => "north",
    }
}

fn step(direction: &str) -> (i32, i32) {
    match direction {
        "north" => (0, -1),
        "south" => (0, 1),
        "west" => (-1, 0),
        _ => (1, 0),
    }
}

// ---------------------------------------------------------------------------
// The menu
// ---------------------------------------------------------------------------

pub struct ForgeMenuPart;

#[mod_api::sunrise_part]
impl MenuPart for ForgeMenuPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != MENU || event.slot != FUEL as usize {
            return;
        }
        // `ModFuelSlot.mayPlace`: furnace fuel or a bucket.
        event.may_place = fuel_accepted(host, event.stack.item());
    }
}

// ---------------------------------------------------------------------------
// The screen
// ---------------------------------------------------------------------------

/// `ForgeScreen`: the 176x166 forge GUI with a progress arrow and a flame.
pub fn screen(
    _host: &dyn mod_api::ClientHost,
    _open: mod_api::MenuScreenOpen<'_>,
) -> Option<mod_api::MenuScreen> {
    use mod_api::{DrawContext, MenuScreen, MenuScreenFrame, MenuScreenLayout, ScreenSlot};
    let slot = |x: f32, y: f32| {
        Some(ScreenSlot {
            position: [x, y],
            no_item_icon: None,
            ..Default::default()
        })
    };
    let slots = vec![
        slot(30.0, 17.0),
        slot(48.0, 17.0),
        slot(66.0, 17.0),
        slot(30.0, 35.0),
        slot(48.0, 35.0),
        slot(66.0, 35.0),
        slot(30.0, 53.0),
        slot(48.0, 53.0),
        slot(66.0, 53.0),
        slot(93.0, 53.0),
        slot(124.0, 18.0),
    ];
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 166.0,
        slots,
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(
        |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.sprite(
                "alloyed:gui/forge_gui",
                [0.0, 0.0, 176.0, 166.0],
                [ox, oy, 176.0, 166.0],
                None,
            );
            let data = |i: usize| frame.data.get(i).copied().unwrap_or(0);
            let progress = arrow_width(data(0), data(1));
            if progress > 0 {
                draw.sprite(
                    "alloyed:gui/forge_gui",
                    [176.0, 14.0, progress as f32, 17.0],
                    [ox + 89.0, oy + 17.0, progress as f32, 17.0],
                    None,
                );
            }
            let height = flame_height(data(2), data(3));
            if height > 0 {
                let offset = 15 - height;
                draw.sprite(
                    "alloyed:gui/forge_gui",
                    [176.0, offset as f32, 14.0, height as f32],
                    [ox + 94.0, oy + 36.0 + offset as f32, 14.0, height as f32],
                    None,
                );
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;
    use mod_api::{Identifier, ItemStack};

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids: Vec<Identifier> = [
            "minecraft:iron_ingot",
            "minecraft:gold_ingot",
            "minecraft:stick",
            "minecraft:copper_ingot",
            "minecraft:iron_nugget",
            "minecraft:oak_log",
            "minecraft:oak_planks",
            "alloyed:steel_ingot",
        ]
        .iter()
        .map(|id| Identifier::parse(id).unwrap())
        .collect();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    fn need(id: &str) -> Need {
        Need::of(vec![id.to_owned()])
    }

    fn test<'a>(host: &'a FakeHost) -> impl Fn(&Need, &ItemStack) -> bool + 'a {
        move |need, stack| {
            stack
                .item()
                .id(host)
                .is_some_and(|id| need.items.contains(id))
        }
    }

    #[test]
    fn shaped_patterns_match_anywhere_and_mirrored() {
        let h = host();
        let t = test(&h);
        let shaped = Shaped {
            width: 2,
            height: 3,
            cells: vec![
                Some(need("minecraft:iron_ingot")),
                Some(need("minecraft:iron_ingot")),
                Some(need("minecraft:stick")),
                Some(need("minecraft:iron_ingot")),
                Some(need("minecraft:stick")),
                None,
            ],
        };
        // "XX" / "#X" / "# " at the top-left.
        let mut slots: Vec<Option<ItemStack>> = vec![None; 9];
        slots[0] = Some(stack(&h, "minecraft:iron_ingot", 1));
        slots[1] = Some(stack(&h, "minecraft:iron_ingot", 1));
        slots[3] = Some(stack(&h, "minecraft:stick", 1));
        slots[4] = Some(stack(&h, "minecraft:iron_ingot", 1));
        slots[6] = Some(stack(&h, "minecraft:stick", 1));
        assert!(shaped_matches(&shaped, &slots, &t));
        // Mirrored: "XX" / "X#" / " #".
        let mut mirrored: Vec<Option<ItemStack>> = vec![None; 9];
        mirrored[0] = Some(stack(&h, "minecraft:iron_ingot", 1));
        mirrored[1] = Some(stack(&h, "minecraft:iron_ingot", 1));
        mirrored[3] = Some(stack(&h, "minecraft:iron_ingot", 1));
        mirrored[4] = Some(stack(&h, "minecraft:stick", 1));
        mirrored[7] = Some(stack(&h, "minecraft:stick", 1));
        assert!(shaped_matches(&shaped, &mirrored, &t));
        // An extra item outside the pattern refuses it.
        let mut extra = slots.clone();
        extra[8] = Some(stack(&h, "minecraft:iron_ingot", 1));
        assert!(!shaped_matches(&shaped, &extra, &t));
        // A wrong item refuses it.
        let mut wrong = slots.clone();
        wrong[0] = Some(stack(&h, "minecraft:gold_ingot", 1));
        assert!(!shaped_matches(&shaped, &wrong, &t));
        // A missing item refuses it.
        let mut missing = slots.clone();
        missing[3] = None;
        assert!(!shaped_matches(&shaped, &missing, &t));
        // Moved to the bottom-right corner.
        let mut shifted: Vec<Option<ItemStack>> = vec![None; 9];
        shifted[4] = Some(stack(&h, "minecraft:iron_ingot", 1));
        shifted[5] = Some(stack(&h, "minecraft:iron_ingot", 1));
        shifted[7] = Some(stack(&h, "minecraft:stick", 1));
        shifted[8] = Some(stack(&h, "minecraft:iron_ingot", 1));
        // The stick that was at row 2 col 0 has no cell there.
        assert!(!shaped_matches(&shaped, &shifted, &t));
    }

    #[test]
    fn shapeless_needs_one_slot_per_ingredient() {
        let h = host();
        let t = test(&h);
        let rule = Rule {
            shaped: None,
            shapeless: Some(vec![
                need("minecraft:copper_ingot"),
                need("minecraft:iron_nugget"),
                need("minecraft:iron_nugget"),
            ]),
            result: stack(&h, "minecraft:copper_ingot", 1),
            cook_time: 200,
        };
        let slots = vec![
            Some(stack(&h, "minecraft:copper_ingot", 1)),
            Some(stack(&h, "minecraft:iron_nugget", 1)),
            Some(stack(&h, "minecraft:iron_nugget", 1)),
        ];
        assert!(find_shapeless([&rule], &slots, &t).is_some());
        // Two nuggets in one slot are one unit, as the stacked contents count it.
        let stacked = vec![
            Some(stack(&h, "minecraft:copper_ingot", 1)),
            Some(stack(&h, "minecraft:iron_nugget", 2)),
        ];
        assert!(find_shapeless([&rule], &stacked, &t).is_none());
        // A fourth item refuses it.
        let extra = vec![
            Some(stack(&h, "minecraft:copper_ingot", 1)),
            Some(stack(&h, "minecraft:iron_nugget", 1)),
            Some(stack(&h, "minecraft:iron_nugget", 1)),
            Some(stack(&h, "minecraft:gold_ingot", 1)),
        ];
        assert!(find_shapeless([&rule], &extra, &t).is_none());
    }

    #[test]
    fn each_ingredient_gets_a_distinct_slot() {
        let ingredients = vec![
            Need::of(vec!["minecraft:oak_log".into()]),
            Need::of(vec!["minecraft:oak_planks".into()]),
        ];
        let h = host();
        let log = stack(&h, "minecraft:oak_log", 1);
        let planks = stack(&h, "minecraft:oak_planks", 1);
        let any_is = |need: &Need, stack: &ItemStack| {
            stack
                .item()
                .id(&h)
                .is_some_and(|id| need.items.contains(id))
        };
        assert!(assignable(&ingredients, &[&log, &planks], &any_is));
        assert!(!assignable(&ingredients, &[&log, &log], &any_is));
    }

    #[test]
    fn the_forge_container_follows_upstream_faces() {
        let c = container();
        assert_eq!(c.slots, SLOTS);
        assert_eq!(c.faces[0], vec![RESULT as usize]); // down: the result
        assert_eq!(c.faces[1], (0..9).collect::<Vec<_>>()); // up: ingredients
        for side in 2..6 {
            assert_eq!(c.faces[side], vec![FUEL as usize]); // sides: fuel
        }
        assert_eq!(c.inputs, (0..=FUEL as usize).collect::<Vec<_>>());
        // `canTakeItemThroughFace` is always true, so every slot may leave.
        assert_eq!(c.outputs, (0..SLOTS).collect::<Vec<_>>());
    }

    #[test]
    fn progress_and_flame_scale_as_upstream_draws_them() {
        assert_eq!(arrow_width(0, 72), 0);
        assert_eq!(arrow_width(36, 72), 13);
        assert_eq!(arrow_width(72, 72), 26);
        assert_eq!(arrow_width(10, 0), 0);
        assert_eq!(flame_height(0, 1600), 0);
        assert_eq!(flame_height(800, 1600), 8);
        assert_eq!(flame_height(1600, 1600), 17);
        assert_eq!(flame_height(100, 0), 0);
    }

    #[test]
    fn counters_round_trip_through_nbt() {
        let saved = Saved {
            progress: 7,
            max_progress: 200,
            lit_time: 42,
            fuel_amount: 1600,
            inputs_seen: -3,
        };
        let mut nbt = Compound::new();
        nbt.insert(PROGRESS.into(), Tag::Int(7));
        nbt.insert(MAX_PROGRESS.into(), Tag::Int(200));
        nbt.insert(LIT_TIME.into(), Tag::Int(42));
        nbt.insert(FUEL_AMOUNT.into(), Tag::Int(1600));
        nbt.insert(INPUTS_SEEN.into(), Tag::Long(-3));
        assert_eq!(Saved::read(&nbt), saved);
        assert_eq!(Saved::read(&Compound::new()), Saved::default());
        assert_eq!(saved.data(), [7, 200, 42, 1600]);
    }

    #[test]
    fn reset_returns_to_the_default_max() {
        let mut saved = Saved {
            progress: 50,
            max_progress: 300,
            ..Saved::default()
        };
        reset(&mut saved);
        assert_eq!(saved.progress, 0);
        assert_eq!(saved.max_progress, DEFAULT_MAX_PROGRESS);
    }

    #[test]
    fn progress_resets_when_the_fire_goes_out() {
        // Upstream's tick resets when hasRecipe is false, which no fire makes it.
        let mut saved = Saved {
            progress: 5,
            max_progress: 200,
            ..Saved::default()
        };
        assert!(!advance(&mut saved, 100, false));
        assert_eq!(saved.progress, 0);
        assert_eq!(saved.max_progress, DEFAULT_MAX_PROGRESS);
        // With fire it counts to the cook time and reports the craft.
        let mut saved = Saved {
            progress: 99,
            max_progress: 100,
            ..Saved::default()
        };
        assert!(advance(&mut saved, 100, true));
        assert_eq!(saved.progress, 100);
        assert_eq!(saved.max_progress, 100);
    }

    #[test]
    fn the_forges_remainder_flies_against_its_facing() {
        assert_eq!(counter_clockwise("north"), "west");
        assert_eq!(counter_clockwise("west"), "south");
        assert_eq!(counter_clockwise("south"), "east");
        assert_eq!(counter_clockwise("east"), "north");
        assert_eq!(step("north"), (0, -1));
        assert_eq!(step("east"), (1, 0));
        assert_eq!(step("south"), (0, 1));
        assert_eq!(step("west"), (-1, 0));
    }
}
