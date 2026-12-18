//! The Mechanical Cutter: a horizontal kinetic machine that cuts the item on the belt segment
//! or depot two below it.
//!
//! Upstream's `MechanicalCutterBlockEntity` is a `BasinOperatingBlockEntity` with a
//! `PressingBehaviour`. Create's `create::api::processing` now lets another mod's block process
//! items over belts and depots, so that part runs here: the press cycle (`PressingBehaviour`),
//! Farmer's Delight cutting-board matching (`getRecipe`) and the merged, chance-rolled results
//! (`rollRecipeResults`). Its basin mode runs on `create::api::basin` (`crate::basin`, driven
//! from the block entity tick). What still needs Create internals is listed in the README.

use crate::cutting::{BoardRecipe, ResultEntry};
use crate::press::{self, Mode, Press};
use create::api::kinetics::{self, Axis, KineticPart, PartQuery};
use create::api::processing::{self, Process, ProcessingQuery};
use mod_api::serde_json::Value;
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockPart, BlockState, CanSurviveEvent, Compound, Host,
    Identifier, ItemStack, LevelRef, LevelSide, Registrar, ServerHost, StateForPlacementEvent,
};

/// Farmer's Delight's cutting-board recipe type.
const CUTTING: &str = "farmersdelight:cutting";
/// The knife upstream stands in for a tool (`KnifeCuttingRecipes.KNIFE_STAND_IN`).
const KNIFE: &str = "farmersdelight:iron_knife";

/// The block's registry id, upstream's `ModBlocks.MECHANICAL_CUTTER`.
pub const ID: &str = "delightfulcreators:mechanical_cutter";

/// Declares the block's kinetic and processing behaviour.
pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(ID);
    let kind = r.block_entity_type(ID).blocks(&[ID]).build();
    r.block_part(block, CutterBlock);
    if let Err(error) = r.block_entity_part(&kind, CutterEntity) {
        log::error!("{ID} has no basin mode: {error:?}");
    }
    if let Err(error) = create::api::basin::register_recipe_type(r, crate::basin::TYPE) {
        log::error!("{ID} has no basin recipes: {error}");
    }
    if let Err(error) = kinetics::register_part(r, ID, &kind, kinetic_part) {
        log::error!("{ID} is no kinetic part: {error}");
    }
    if let Err(error) = processing::register_belt_processing(ID, process) {
        log::error!("{ID} processes nothing: {error}");
    }
}

/// `HorizontalKineticBlock.getRotationAxis`/`hasShaftTowards`: the shaft runs along the
/// facing's axis, with an end on both of its faces.
fn kinetic_part(query: &PartQuery<'_>) -> Option<KineticPart> {
    let axis = match query.property("facing")? {
        "north" | "south" => Axis::Z,
        "east" | "west" => Axis::X,
        _ => return None,
    };
    Some(KineticPart::shaft(axis))
}

/// The press cycle of the cutter at the item below it, saved in its block entity in Create's
/// keys. `BeltPressingCallbacks` drives it: an arriving item starts the cycle when a cutting
/// recipe takes it, and at the head's lowest point the item is cut.
fn process(query: &mut ProcessingQuery<'_>) -> Process {
    let level = query.level();
    let block_pos = query.block_pos();
    let Some(entity) = query.host().block_entity(level, block_pos) else {
        return Process::Pass;
    };
    let mut press = Press::from_data(&entity.data(query.host()).unwrap_or_default());
    let speed = kinetics::speed(query.host(), level, block_pos).unwrap_or(0.0);
    let item = query.item().clone();
    if !query.locked() {
        // `BeltPressingCallbacks.onItemReceived`.
        if speed == 0.0 {
            return Process::Pass;
        }
        if press.running {
            return Process::Hold;
        }
        if board_recipe(query.host(), &item).is_none() {
            return Process::Pass;
        }
        press.start(Mode::Belt);
        save(query.host_mut(), entity, press);
        return Process::Hold;
    }
    // `BeltPressingCallbacks.whenItemHeld`.
    if speed == 0.0 || !press.running {
        return Process::Pass;
    }
    let mut answer = Process::Hold;
    if press.ticks == press::HEAD_DOWN {
        // The head's lowest point: cut one item (`tryProcessOnBelt(..., false)`).
        match board_recipe(query.host(), &item) {
            Some(recipe) => {
                let level = query.level();
                // No authoritative random stream: keep the item rather than cut it into
                // nothing.
                if let Some(outputs) = level.with_random(query.host_mut(), |random| {
                    recipe.roll(&mut || random.next_float())
                }) {
                    answer = converted(&item, outputs);
                }
            }
            None => answer = Process::Pass,
        }
    }
    // The cycle goes on after the press, as Create's block entity ticks it: the leftover is
    // held until the head is back, then received again.
    let done = press.tick(speed) == press::Tick::Done;
    save(query.host_mut(), entity, press);
    if done { Process::Pass } else { answer }
}

/// Create's `convertToAndLeaveHeld` for one cut item, or `convertTo`/`removeItem` when it was
/// the last one.
fn converted(item: &ItemStack, outputs: Vec<ItemStack>) -> Process {
    if item.count() == 1 {
        return Process::convert(None, outputs);
    }
    let mut left = item.clone();
    let _ = left.set_count(item.count() - 1);
    Process::convert(Some(left), outputs)
}

/// Saves the press into the block entity's data without a client update: there is no head
/// renderer to send it to, and the chunk save keeps it.
fn save(host: &mut dyn ServerHost, entity: BlockEntityRef, press: Press) {
    let mut patch = Compound::default();
    press.write(&mut patch);
    let _ = entity.merge_data_quiet(host, patch);
}

/// The first `farmersdelight:cutting` recipe that takes `item` with a knife, read as upstream's
/// `getRecipe`: the knife recipe check, the input ingredient, a non-empty tool ingredient that
/// takes its own first item, and the recipe's `matches`.
pub fn board_recipe(host: &dyn Host, item: &ItemStack) -> Option<BoardRecipe> {
    if item.count() == 0 {
        return None;
    }
    let knife = knife(host)?;
    for recipe in host.recipes_of_type(CUTTING).iter() {
        let json: &Value = &recipe.json;
        let Some(input_json) = json["ingredients"].get(0) else {
            continue;
        };
        let Some(tool_json) = json.get("tool") else {
            continue;
        };
        let Ok(Some(input)) = host.recipe_ingredient(&input_json.to_string()) else {
            continue;
        };
        let Ok(Some(tool)) = host.recipe_ingredient(&tool_json.to_string()) else {
            continue;
        };
        // `KnifeCuttingRecipes.isKnifeRecipe`: the tool takes a knife.
        if !tool.test(host, &knife) {
            continue;
        }
        // `CuttingBoardRecipe.matches`: the input, and the tool its own first item.
        if !input.test(host, item) {
            continue;
        }
        let Ok(keys) = tool.item_keys(host) else {
            continue;
        };
        let Some(&first) = keys.first() else {
            continue;
        };
        let Some(tool_stack) = ItemStack::new(first, 1) else {
            continue;
        };
        if !tool.test(host, &tool_stack) {
            continue;
        }
        return Some(read_results(host, json));
    }
    None
}

/// The iron knife upstream stands in for a tool (`KnifeCuttingRecipes.KNIFE_STAND_IN`).
fn knife(host: &dyn Host) -> Option<ItemStack> {
    let id = Identifier::parse(KNIFE).ok()?;
    let key = host.item_key(&id)?;
    ItemStack::new(key, 1)
}

/// `KnifeCuttingRecipes.isKnifeRecipe` for the `farmersdelight:cutting` recipe `id`: its
/// tool takes an iron knife.
fn is_knife_recipe(host: &dyn Host, id: &str) -> bool {
    let Some(knife) = knife(host) else {
        return false;
    };
    let recipes = host.recipes_of_type(CUTTING);
    let Some(recipe) = recipes.iter().find(|recipe| recipe.id == id) else {
        return false;
    };
    let Some(tool_json) = recipe.json.get("tool") else {
        return false;
    };
    matches!(
        host.recipe_ingredient(&tool_json.to_string()),
        Ok(Some(tool)) if tool.test(host, &knife)
    )
}

/// The recipe's `result` list: each entry's item (a result JSON) and chance (1 when unset).
fn read_results(host: &dyn Host, json: &Value) -> BoardRecipe {
    let entries = json["result"].as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut results = Vec::with_capacity(entries.len());
    for entry in entries {
        let chance = crate::cutting::chance(entry);
        let Some(stack) = host
            .recipe_result(&entry["item"].to_string())
            .ok()
            .flatten()
        else {
            continue;
        };
        let max_stack = host.max_stack_size(stack.item()).unwrap_or(64);
        results.push(ResultEntry {
            stack,
            chance,
            max_stack,
        });
    }
    BoardRecipe { results }
}

struct CutterBlock;

/// The block-entity side: the basin mode's tick.
struct CutterEntity;

#[mod_api::sunrise_part]
impl BlockPart for CutterEntity {}

#[mod_api::sunrise_part]
impl BlockEntityPart for CutterEntity {
    /// `BasinOperatingBlockEntity.tick` with the press's basin mode (`crate::basin::tick`),
    /// over the basin two blocks below through `create::api::basin`.
    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut state)) = event.subject.with_view(|view| {
            (
                view.position(),
                view.level(),
                crate::basin::BasinState::read(view.nbt()),
            )
        }) else {
            return;
        };
        let host = event.subject.host();
        let Some(entity) = host.block_entity(level, pos) else {
            return;
        };
        let inputs = crate::basin::Inputs {
            speed: kinetics::speed(&*host, level, pos).unwrap_or(0.0),
            enabled: crate::config::basin_processing(),
            game_time: level.game_time(&*host).unwrap_or(0),
        };
        let mut machine = GameBasin {
            host,
            level,
            below: [pos[0], pos[1] - 2, pos[2]],
        };
        if crate::basin::tick(&mut state, inputs, &mut machine) {
            let _ = entity.merge_data_quiet(machine.host, state.to_data());
        }
    }
}

/// The basin two below a Cutter, as `crate::basin` asks for it.
struct GameBasin<'h> {
    host: &'h mut dyn ServerHost,
    level: LevelRef,
    below: [i32; 3],
}

impl crate::basin::Machine for GameBasin<'_> {
    fn is_basin(&mut self) -> bool {
        create::api::basin::is_basin(&*self.host, self.level, self.below)
    }

    fn can_continue(&mut self) -> Option<bool> {
        create::api::basin::can_continue(&*self.host, self.level, self.below)
    }

    fn matching(&mut self) -> Option<Vec<String>> {
        let found = create::api::basin::matching_recipes(
            self.host,
            self.level,
            self.below,
            &[crate::basin::TYPE],
        )?;
        Some(found.into_iter().map(|recipe| recipe.id).collect())
    }

    fn matches(&mut self, recipe: &str) -> Option<bool> {
        create::api::basin::recipe_matches(
            self.host,
            self.level,
            self.below,
            crate::basin::TYPE,
            recipe,
        )
    }

    fn apply(&mut self, recipe: &str) -> Option<bool> {
        create::api::basin::apply_recipe(
            self.host,
            self.level,
            self.below,
            crate::basin::TYPE,
            recipe,
        )
    }

    fn knife_recipe(&mut self, recipe: &str) -> bool {
        crate::basin::source_id(recipe).is_some_and(|source| is_knife_recipe(&*self.host, &source))
    }
}

#[mod_api::sunrise_part]
impl BlockPart for CutterBlock {
    /// `MechanicalCutterBlock.canSurvive`: never directly above a basin.
    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let level = match level {
            LevelSide::Server(level) | LevelSide::Client(level) => level,
        };
        let below = level.block_state([event.pos.x, event.pos.y - 1, event.pos.z])?;
        Some(level.state_block(below)? != "create:basin")
    }

    /// `MechanicalCutterBlock.getStateForPlacement`: face the player. Its shaft-aligned
    /// preference reads Create's shaft ends through a server-only call, and this hook lends
    /// no `ServerHost`, so the block keeps `HorizontalKineticBlock`'s own rule.
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let facts = match level {
            LevelSide::Server(level) | LevelSide::Client(level) => level.block_states(),
        };
        let facing = crate::facing::placement_facing(&event.context.source);
        let name = crate::facing::facing_name(facing)?;
        let next = event.state.with(&facts, "facing", name).ok()?;
        Some(Some(next))
    }
}
