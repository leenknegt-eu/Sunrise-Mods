//! The Slicer's cutting: its `sliceanddice:cutting` recipe type, and the belt/depot
//! processing that runs it.
//!
//! Upstream is `CuttingProcessingRecipe` (a Create `ProcessingRecipe` with a `tool`
//! ingredient), `SlicerBlockEntity.recipeFor`/`tryProcessOnBelt` and Create's
//! `BeltPressingCallbacks` for the timing of a press over a belt or depot. The recipe type is
//! registered as a read-only kind: the engine loads `sliceanddice:cutting` files and this mod
//! matches them in memory. The processing is `create::api::processing`.
//!
//! The belt processing builds only with Create (`#[cfg(not(test))]`), so in tests the
//! recipe matching it drives reads as unused; the plain parts have their own tests.
#![cfg_attr(test, allow(dead_code))]

use mod_api::serde_json::Value;
use mod_api::{Host, Identifier, ItemStack, RandomSource, Recipe, Registrar};
use std::sync::{Arc, Mutex, PoisonError};

/// The recipe type and serializer id, upstream's `SDRecipeTypes.CUTTING`.
pub const TYPE: &str = "sliceanddice:cutting";

/// Create's `PressingBehaviour.CYCLE`.
pub const CYCLE: i32 = 240;
/// Create's `PressingBehaviour.CYCLE / 2`: the head's lowest point, where the item is processed.
pub const HALF_CYCLE: i32 = CYCLE / 2;
/// `create-sunrise`'s `gauge::MEDIUM_SPEED`, Create's `kinetics.mediumSpeed` default: the
/// Slicer needs `SpeedLevel.MEDIUM`.
pub const MEDIUM_SPEED: f32 = 30.0;

/// One item a cutting recipe makes, with its chance.
#[derive(Clone, Debug, PartialEq)]
pub struct CuttingOutput {
    /// The item id.
    pub id: String,
    /// How many.
    pub count: u32,
    /// The chance, 1 always.
    pub chance: f32,
}

/// A decoded `sliceanddice:cutting` recipe.
#[derive(Clone, Debug, PartialEq)]
pub struct CuttingRecipe {
    /// The id `<namespace>:<path>`.
    pub id: String,
    /// The item ingredients, at most one for the Slicer.
    pub ingredients: Vec<mod_api::Ingredient>,
    /// Whether the recipe also takes fluid ingredients (the Slicer refuses those).
    pub has_fluid_ingredients: bool,
    /// The tool the Slicer must hold.
    pub tool: Option<mod_api::Ingredient>,
    /// What it makes.
    pub results: Vec<CuttingOutput>,
}

impl CuttingRecipe {
    /// `SlicerBlockEntity.recipeFor`'s filter: one item ingredient, no fluids, a tool, the
    /// item matches the ingredient and the held tool matches the tool ingredient.
    pub fn matches(&self, host: &dyn Host, stack: &ItemStack, tool: Option<&ItemStack>) -> bool {
        if self.ingredients.len() != 1 || self.has_fluid_ingredients {
            return false;
        }
        let (Some(tool), Some(tool_ingredient)) = (tool, &self.tool) else {
            return false;
        };
        self.ingredients[0].test(host, stack) && tool_ingredient.test(host, tool)
    }
}

/// `ProcessingOutput.rollOutput`: a result and how many of it the chance left, none for zero.
/// An output under a chance draws once per item of its count.
pub fn roll_output(output: &CuttingOutput, random: &mut dyn RandomSource) -> Option<u32> {
    if output.chance < 1.0 {
        let mut count = output.count;
        for _ in 0..output.count {
            if random.next_float() > output.chance {
                count -= 1;
            }
        }
        (count > 0).then_some(count)
    } else {
        Some(output.count)
    }
}

/// `ProcessingRecipe.rollResults`: each output rolled, its id and the count left.
pub fn roll_counts(results: &[CuttingOutput], random: &mut dyn RandomSource) -> Vec<(String, u32)> {
    results
        .iter()
        .filter_map(|output| roll_output(output, random).map(|count| (output.id.clone(), count)))
        .collect()
}

/// `RecipeApplier.applyRecipeOn`'s stack building for one item: equal stacks merged up to
/// their stack size, then the input's crafting remainder.
pub fn stacks(host: &dyn Host, rolled: Vec<(String, u32)>, input: &ItemStack) -> Vec<ItemStack> {
    let mut stacks: Vec<ItemStack> = Vec::new();
    for (id, count) in rolled {
        let Some(key) = Identifier::parse(&id)
            .ok()
            .and_then(|id| host.item_key(&id))
        else {
            continue;
        };
        let Some(mut stack) = ItemStack::new(key, count.clamp(1, 99)) else {
            continue;
        };
        let max = host.max_stack_size(key).unwrap_or(64).max(1);
        let matching: Vec<usize> = stacks
            .iter()
            .enumerate()
            .filter(|(_, previous)| previous.same_item(&stack) && previous.same_components(&stack))
            .map(|(index, _)| index)
            .collect();
        for index in matching {
            if stack.count() == 0 {
                break;
            }
            let previous = &mut stacks[index];
            let room = max.saturating_sub(previous.count());
            let moved = room.min(stack.count());
            if moved > 0 && previous.grow(moved).is_ok() {
                let _ = stack.set_count(stack.count() - moved);
            }
        }
        if stack.count() > 0 {
            stacks.push(stack);
        }
    }
    if let Some(remainder) = host.item_crafting_remainder(input) {
        stacks.push(remainder);
    }
    stacks
}

/// Whether a recipe ingredient JSON is one of Create's fluid ingredients: an object with an
/// `amount` (item ingredients have none).
pub fn is_fluid_ingredient(value: &Value) -> bool {
    value.get("amount").is_some()
}

/// Decodes a `sliceanddice:cutting` recipe's JSON.
pub fn parse(id: &str, host: &dyn Host, json: &Value) -> Result<CuttingRecipe, String> {
    let ingredients = json
        .get("ingredients")
        .and_then(Value::as_array)
        .ok_or("no ingredients")?;
    let mut item_ingredients = Vec::new();
    let mut has_fluid_ingredients = false;
    for ingredient in ingredients {
        if is_fluid_ingredient(ingredient) {
            has_fluid_ingredients = true;
            continue;
        }
        match host.recipe_ingredient(&ingredient.to_string()) {
            Ok(Some(parsed)) => item_ingredients.push(parsed),
            _ => return Err(format!("unreadable ingredient {ingredient}")),
        }
    }
    let tool = json
        .get("tool")
        .and_then(|tool| host.recipe_ingredient(&tool.to_string()).ok().flatten());
    let results = json
        .get("results")
        .and_then(Value::as_array)
        .ok_or("no results")?
        .iter()
        .filter_map(output)
        .collect();
    Ok(CuttingRecipe {
        id: id.to_owned(),
        ingredients: item_ingredients,
        has_fluid_ingredients,
        tool,
        results,
    })
}

/// One item result of a processing recipe (`ProcessingOutput.CODEC_NEW`): `id`, an optional
/// `count` and `chance`. Fluid results (an `amount`) are not items.
fn output(value: &Value) -> Option<CuttingOutput> {
    if value.get("amount").is_some() {
        return None;
    }
    let id = value.get("id")?.as_str()?.to_owned();
    let count = value
        .get("count")
        .and_then(Value::as_u64)
        .unwrap_or(1)
        .clamp(1, 99) as u32;
    let chance = value
        .get("chance")
        .and_then(Value::as_f64)
        .map(|chance| chance as f32)
        .unwrap_or(1.0)
        .clamp(0.0, 1.0);
    Some(CuttingOutput { id, count, chance })
}

/// The decoded recipes, kept once per data load.
static RECIPES: Mutex<Option<Arc<[CuttingRecipe]>>> = Mutex::new(None);

/// Drops the recipes kept from the previous load.
pub fn clear_cache() {
    *RECIPES.lock().unwrap_or_else(PoisonError::into_inner) = None;
}

/// The recipes of `sliceanddice:cutting`, decoded, from the cache when the load didn't change.
fn recipes(host: &dyn Host) -> Arc<[CuttingRecipe]> {
    if let Some(cached) = RECIPES
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
    {
        return cached;
    }
    let decoded: Arc<[CuttingRecipe]> = host
        .recipes_of_type(TYPE)
        .iter()
        .filter_map(
            |recipe: &Recipe| match parse(&recipe.id, host, &recipe.json) {
                Ok(parsed) => Some(parsed),
                Err(why) => {
                    log::warn!("sliceanddice: cutting recipe {} skipped: {why}", recipe.id);
                    None
                }
            },
        )
        .collect();
    *RECIPES.lock().unwrap_or_else(PoisonError::into_inner) = Some(decoded.clone());
    decoded
}

/// A matched recipe, kept by the load's shared table so the per-tick lookup copies nothing.
#[derive(Clone)]
pub struct Found {
    recipes: Arc<[CuttingRecipe]>,
    index: usize,
}

impl Found {
    /// The matched recipe.
    pub fn recipe(&self) -> &CuttingRecipe {
        &self.recipes[self.index]
    }
}

/// The first recipe `stack` matches with `tool`, in load order (`recipeFor`'s
/// `recipes.firstOrNull`).
pub fn matching(host: &dyn Host, stack: &ItemStack, tool: Option<&ItemStack>) -> Option<Found> {
    let recipes = recipes(host);
    let index = recipes
        .iter()
        .position(|recipe| recipe.matches(host, stack, tool))?;
    Some(Found { recipes, index })
}

/// The loaded recipe `id`, for the basin's tool check (`hasRequiredTool`).
pub fn by_id(host: &dyn Host, id: &str) -> Option<Found> {
    let recipes = recipes(host);
    let index = recipes.iter().position(|recipe| recipe.id == id)?;
    Some(Found { recipes, index })
}

/// `IRotate.SpeedLevel.MEDIUM` check: `isSpeedRequirementFulfilled`, the absolute speed at
/// least the medium speed.
pub fn speed_requirement_met(speed: f32) -> bool {
    speed.abs() >= MEDIUM_SPEED
}

/// `SlicerBlockEntity.correctDirection`: the configured `ignore_rotation`, or a negative
/// speed.
pub fn correct_direction(speed: f32, ignore_rotation: bool) -> bool {
    ignore_rotation || speed < 0.0
}

/// `SlicerBlockEntity.canProcess`: the direction correct and the speed requirement met.
pub fn can_process(speed: f32, ignore_rotation: bool) -> bool {
    correct_direction(speed, ignore_rotation) && speed_requirement_met(speed)
}

/// `PressingBehaviour.getRunningTickSpeed`: how much a press's ticks advance in one game
/// tick, from its speed, `(int) Mth.lerp(clamp(|speed| / 512, 0, 1), 1, 60)`.
pub fn running_tick_speed(speed: f32) -> i32 {
    if speed == 0.0 {
        return 0;
    }
    let t = (speed.abs() / 512.0).clamp(0.0, 1.0);
    (1.0 + t * 59.0) as i32
}

/// The Slicer's press state, kept in its block entity as `PressingBehaviour` keeps its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PressState {
    /// `PressingBehaviour.running`.
    pub running: bool,
    /// `PressingBehaviour.runningTicks`.
    pub ticks: i32,
    /// The game time of the last advance, so a tick advances once.
    pub last_tick: i64,
    /// Whether this cycle has already made its item.
    pub converted: bool,
    /// Whether the cycle presses a basin (`PressingBehaviour.Mode.BASIN`) rather than a belt
    /// or depot item (`Mode.BELT`).
    pub basin: bool,
}

impl PressState {
    /// Starts a cycle over a new item (`PressingBehaviour.start`).
    pub fn start(&mut self, game_time: i64) {
        self.running = true;
        self.ticks = 0;
        self.last_tick = game_time;
        self.converted = false;
        self.basin = false;
    }

    /// Starts a cycle over the basin below (`startProcessingBasin`, `start(Mode.BASIN)`).
    pub fn start_basin(&mut self, game_time: i64) {
        self.start(game_time);
        self.basin = true;
    }

    /// The press's ticks up to `game_time` at `speed`: returns true when the head reached
    /// its lowest point (`runningTicks` crossed `CYCLE / 2`). The press runs on game time,
    /// as Create's does, so a cycle finishes even while no item is under it.
    pub fn advance(&mut self, speed: f32, game_time: i64) -> bool {
        let elapsed = (game_time - self.last_tick).max(0);
        self.last_tick = game_time;
        if !self.running || elapsed == 0 {
            return false;
        }
        let advanced = elapsed.saturating_mul(i64::from(running_tick_speed(speed)));
        let ticks = i64::from(self.ticks)
            .saturating_add(advanced)
            .min(i64::from(i32::MAX)) as i32;
        let previous = self.ticks;
        self.ticks = ticks;
        if previous < HALF_CYCLE && self.ticks >= HALF_CYCLE {
            self.ticks = HALF_CYCLE;
            return true;
        }
        false
    }

    /// Whether the cycle is over: `runningTicks > CYCLE`.
    pub fn finished(&mut self) -> bool {
        if self.running && self.ticks > CYCLE {
            self.running = false;
            return true;
        }
        false
    }
}

/// The saved keys, upstream's `PressingBehaviour`'s own for the first two.
const RUNNING: &str = "Running";
const TICKS: &str = "Ticks";
const LAST_TICK: &str = "LastTick";
const CONVERTED: &str = "Converted";
/// `PressingBehaviour`'s saved `Mode` ordinal: 1 for `BELT`, 2 for `BASIN`.
const MODE: &str = "Mode";
const MODE_BELT: i32 = 1;
const MODE_BASIN: i32 = 2;

impl PressState {
    /// Reads the state from a block entity's saved compound.
    pub fn read(nbt: &mod_api::Compound) -> Self {
        let int = |key: &str| match nbt.get(&key.into()) {
            Some(mod_api::Tag::Int(value)) => *value,
            _ => 0,
        };
        let boolean = |key: &str| match nbt.get(&key.into()) {
            Some(mod_api::Tag::Byte(value)) => *value != 0,
            _ => false,
        };
        let long = |key: &str| match nbt.get(&key.into()) {
            Some(mod_api::Tag::Long(value)) => *value,
            _ => 0,
        };
        Self {
            running: boolean(RUNNING),
            ticks: int(TICKS),
            last_tick: long(LAST_TICK),
            converted: boolean(CONVERTED),
            basin: int(MODE) == MODE_BASIN,
        }
    }

    /// The state as the fields written back to the block entity.
    pub fn to_data(self) -> mod_api::Compound {
        mod_api::Compound::from([
            (RUNNING.into(), mod_api::Tag::Byte(i8::from(self.running))),
            (TICKS.into(), mod_api::Tag::Int(self.ticks)),
            (LAST_TICK.into(), mod_api::Tag::Long(self.last_tick)),
            (
                CONVERTED.into(),
                mod_api::Tag::Byte(i8::from(self.converted)),
            ),
            (
                MODE.into(),
                mod_api::Tag::Int(if self.basin { MODE_BASIN } else { MODE_BELT }),
            ),
        ])
    }
}

/// Registers the cutting recipe type and its raw serializer.
///
/// In the game Create registers both (`create::api::basin::register_recipe_type`), so its
/// basin queries can match and apply `sliceanddice:cutting` recipes on a basin: the type is
/// not added to Create's own press. The belt and depot matching keeps reading the same files
/// through `recipes_of_type`. A plain `cargo test` has no `create` crate.
pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    if let Err(e) = create::api::basin::register_recipe_type(r, TYPE) {
        log::error!("sliceanddice: the cutting recipe type was refused: {e}");
    }
    #[cfg(test)]
    {
        r.register_recipe_type("cutting");
        r.register_raw_recipe_serializer("cutting", TYPE);
    }
}

/// The belt/depot processing, Create's `BeltPressingCallbacks` with the Slicer's
/// `tryProcessOnBelt`: an item is taken when a cutting recipe matches it and the held tool,
/// held while the press runs, cut at the head's lowest point, and let go when the cycle ends.
#[cfg(not(test))]
pub fn belt_process(
    q: &mut create::api::processing::ProcessingQuery<'_>,
) -> create::api::processing::Process {
    use create::api::processing::Process;
    let level = q.level();
    let block_pos = q.block_pos();
    let speed = create::api::kinetics::speed(q.host(), level, block_pos).unwrap_or(0.0);
    if speed == 0.0 {
        // `BeltPressingCallbacks`: a stopped press lets the item pass.
        return Process::Pass;
    }
    let Some(entity) = q.host().block_entity(level, block_pos) else {
        return Process::Pass;
    };
    let data = entity.data(q.host()).unwrap_or_default();
    let mut press = PressState::read(&data);
    let game_time = {
        let host = q.host_mut();
        level.game_time(&*host).unwrap_or(0)
    };
    if press.running {
        let crossed = press.advance(speed, game_time);
        if press.finished() {
            save(q.host_mut(), entity, press);
            // The item it held is let go, as `BeltPressingCallbacks` does once the press
            // stops; a new cycle on it starts on the next ask.
            if q.locked() {
                return Process::Pass;
            }
        } else if crossed && q.locked() && !press.converted {
            match convert(q, entity, speed) {
                Some(answer) => {
                    press.converted = true;
                    save(q.host_mut(), entity, press);
                    return answer;
                }
                None => {
                    // The item no longer fits: let it go, the press finishing its cycle.
                    save(q.host_mut(), entity, press);
                    return Process::Pass;
                }
            }
        } else {
            save(q.host_mut(), entity, press);
            return Process::Hold;
        }
    } else if q.locked() {
        return Process::Pass;
    }
    let tool = {
        let host = q.host();
        entity.item_slot(host, crate::slicer::TOOL).ok().flatten()
    };
    if !can_process(speed, crate::config::ignore_rotation()) {
        return Process::Pass;
    }
    if matching(q.host(), q.item(), tool.as_ref()).is_none() {
        return Process::Pass;
    }
    press.start(game_time);
    save(q.host_mut(), entity, press);
    Process::Hold
}

/// `SlicerBlockEntity.tryProcessOnBelt` without the simulate branch: the recipe for the item
/// and tool, its results rolled, the tool worn, as a conversion.
#[cfg(not(test))]
fn convert(
    q: &mut create::api::processing::ProcessingQuery<'_>,
    entity: mod_api::BlockEntityRef,
    speed: f32,
) -> Option<create::api::processing::Process> {
    use create::api::processing::Process;
    if !can_process(speed, crate::config::ignore_rotation()) {
        return None;
    }
    let level = q.level();
    let tool = {
        let host = q.host();
        entity.item_slot(host, crate::slicer::TOOL).ok().flatten()
    };
    let found = matching(q.host(), q.item(), tool.as_ref())?;
    let recipe = found.recipe();
    let rolled = level.with_random(q.host_mut(), |random| roll_counts(&recipe.results, random))?;
    let input = q.item().clone();
    let outputs = stacks(&*q.host_mut(), rolled, &input);
    wear_tool(q.host_mut(), entity, level);
    let left = q.item().clone().shrink(1);
    Some(Process::convert(left, outputs))
}

/// `SlicerBlockEntity.consumeDurability`: one point off the held tool, cleared when it breaks.
/// Belt, depot and basin cutting all wear it.
#[cfg(not(test))]
pub fn wear_tool(
    host: &mut dyn mod_api::ServerHost,
    entity: mod_api::BlockEntityRef,
    level: mod_api::LevelRef,
) {
    if !crate::config::consume_tool_durability() {
        return;
    }
    let Some(tool) = entity.item_slot(&*host, crate::slicer::TOOL).ok().flatten() else {
        return;
    };
    let Ok(worn) = tool.hurt_and_break(host, level, 1, None) else {
        return;
    };
    let _ = mod_api::HostTransaction::transaction(host, |host, tx| -> Result<(), ()> {
        entity
            .set_item_slot(host, tx, crate::slicer::TOOL, worn)
            .map_err(|_| ())?;
        Ok(())
    });
    let _ = entity.sync(host);
}

/// The press state written back to the block entity.
#[cfg(not(test))]
fn save(host: &mut dyn mod_api::ServerHost, entity: mod_api::BlockEntityRef, press: PressState) {
    let _ = entity.merge_data_quiet(host, press.to_data());
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn the_speed_rules_are_upstreams() {
        assert!(!speed_requirement_met(0.0));
        assert!(!speed_requirement_met(-16.0));
        assert!(speed_requirement_met(-30.0));
        assert!(speed_requirement_met(64.0));
        assert!(!correct_direction(16.0, false));
        assert!(correct_direction(-16.0, false));
        assert!(correct_direction(16.0, true));
        assert!(can_process(-32.0, false));
        assert!(!can_process(32.0, false));
        assert!(can_process(32.0, true));
    }

    #[test]
    fn the_running_tick_speed_follows_create() {
        assert_eq!(running_tick_speed(0.0), 0);
        assert_eq!(running_tick_speed(1.0), 1);
        // lerp(30/512, 1, 60) = 1 + 0.0586 * 59 = 4.45
        assert_eq!(running_tick_speed(30.0), 4);
        assert_eq!(running_tick_speed(-30.0), 4);
        assert_eq!(running_tick_speed(256.0), 30);
        assert_eq!(running_tick_speed(512.0), 60);
        assert_eq!(running_tick_speed(4096.0), 60);
    }

    #[test]
    fn a_press_advances_on_game_time_and_reaches_the_half_cycle() {
        let mut press = PressState::default();
        press.start(10);
        assert!(press.running);
        // The same game tick advances once: no time passed.
        assert!(!press.advance(256.0, 10));
        assert_eq!(press.ticks, 0);
        // 30 ticks of 1: four game ticks of 30 reach 120 exactly, the half cycle.
        assert!(!press.advance(256.0, 11));
        assert!(!press.advance(256.0, 12));
        assert!(!press.advance(256.0, 13));
        assert!(press.advance(256.0, 14));
        assert_eq!(press.ticks, HALF_CYCLE);
        // A gap advances it by its whole time; at CYCLE exactly it is not past it yet.
        assert!(!press.advance(256.0, 18));
        assert_eq!(press.ticks, CYCLE);
        assert!(!press.finished());
        press.advance(256.0, 19);
        assert!(press.finished());
        assert!(!press.running);
        assert!(!press.finished());
        // A press with no speed stands still.
        let mut stopped = PressState::default();
        stopped.start(0);
        assert!(!stopped.advance(0.0, 100));
        assert_eq!(stopped.ticks, 0);
    }

    #[test]
    fn the_press_state_saves_and_reads() {
        let press = PressState {
            running: true,
            ticks: 77,
            last_tick: 1234,
            converted: true,
            basin: false,
        };
        assert_eq!(PressState::read(&press.to_data()), press);
        let basin = PressState {
            basin: true,
            ..press
        };
        assert_eq!(PressState::read(&basin.to_data()), basin);
        assert_eq!(
            basin.to_data().get(&"Mode".into()),
            Some(&mod_api::Tag::Int(2))
        );
        // A cycle saved before the mode was kept is a belt cycle.
        let mut old = press.to_data();
        old.remove(&"Mode".into());
        assert!(!PressState::read(&old).basin);
        assert_eq!(
            PressState::read(&mod_api::Compound::new()),
            PressState::default()
        );
    }

    #[test]
    fn a_fluid_ingredient_is_an_object_with_an_amount() {
        assert!(is_fluid_ingredient(
            &json!({"type": "neoforge:single", "amount": 250, "fluid": "minecraft:water"})
        ));
        assert!(!is_fluid_ingredient(&json!({"item": "minecraft:apple"})));
        assert!(!is_fluid_ingredient(&json!("#c:foods/dough")));
    }

    /// A stream that always draws the same float.
    struct Fixed(f32);

    impl RandomSource for Fixed {
        fn next_int(&mut self) -> i32 {
            0
        }
        fn next_int_bound(&mut self, _: i32) -> i32 {
            0
        }
        fn next_long(&mut self) -> i64 {
            0
        }
        fn next_boolean(&mut self) -> bool {
            false
        }
        fn next_float(&mut self) -> f32 {
            self.0
        }
        fn next_double(&mut self) -> f64 {
            f64::from(self.0)
        }
        fn next_gaussian(&mut self) -> f64 {
            0.0
        }
    }

    fn output_chance(chance: f32, count: u32) -> CuttingOutput {
        CuttingOutput {
            id: "minecraft:stick".into(),
            count,
            chance,
        }
    }

    #[test]
    fn a_result_rolls_once_per_item_under_its_chance() {
        // A certain result draws nothing.
        assert_eq!(
            roll_output(&output_chance(1.0, 3), &mut Fixed(0.9)),
            Some(3)
        );
        // Each of the three items survives a draw under the chance.
        assert_eq!(
            roll_output(&output_chance(0.5, 3), &mut Fixed(0.25)),
            Some(3)
        );
        // Every draw over it loses one item; none left is no result.
        assert_eq!(roll_output(&output_chance(0.5, 3), &mut Fixed(0.75)), None);
        assert_eq!(roll_output(&output_chance(0.5, 1), &mut Fixed(0.75)), None);
        // `nextFloat() > chance` keeps an item on an exact draw of the chance; zero chance
        // still passes a draw of exactly 0, as vanilla's comparison does.
        assert_eq!(
            roll_output(&output_chance(0.0, 2), &mut Fixed(0.0)),
            Some(2)
        );
        assert_eq!(roll_output(&output_chance(0.0, 2), &mut Fixed(0.5)), None);
        // One of three survives: a draw of 0.5 is not over the chance.
        assert_eq!(
            roll_output(&output_chance(0.5, 1), &mut Fixed(0.5)),
            Some(1)
        );
    }

    #[test]
    fn rolled_results_keep_their_ids_and_counts() {
        let results = [
            CuttingOutput {
                id: "minecraft:stick".into(),
                count: 2,
                chance: 1.0,
            },
            CuttingOutput {
                id: "minecraft:apple".into(),
                count: 1,
                chance: 0.5,
            },
        ];
        assert_eq!(
            roll_counts(&results, &mut Fixed(0.9)),
            vec![("minecraft:stick".to_owned(), 2)]
        );
        assert_eq!(
            roll_counts(&results, &mut Fixed(0.1)),
            vec![
                ("minecraft:stick".to_owned(), 2),
                ("minecraft:apple".to_owned(), 1)
            ]
        );
    }

    #[test]
    fn a_result_reads_its_id_count_and_chance() {
        assert_eq!(
            output(&json!({"id": "farmersdelight:tree_bark", "count": 2, "chance": 0.5})),
            Some(CuttingOutput {
                id: "farmersdelight:tree_bark".into(),
                count: 2,
                chance: 0.5,
            })
        );
        // Defaults: one, always.
        assert_eq!(
            output(&json!({"id": "minecraft:stick"})),
            Some(CuttingOutput {
                id: "minecraft:stick".into(),
                count: 1,
                chance: 1.0,
            })
        );
        // A fluid result is not an item.
        assert_eq!(
            output(&json!({"id": "minecraft:water", "amount": 250})),
            None
        );
        assert_eq!(output(&json!({"count": 2})), None);
    }
}
