//! The Mechanical Cutter over a basin: upstream's `MechanicalCutterBlockEntity` as a
//! `BasinOperatingBlockEntity`, its press in `PressingBehaviour.Mode.BASIN`.
//!
//! Upstream cuts with Farmer's Delight's own `CuttingBoardRecipe`s in the basin: it finds the
//! first input slot the recipe's ingredient takes, removes one item, rolls the results and
//! hands them to `BasinBlockEntity.acceptOutputs`. `create::api::basin` runs only basin
//! recipes it has loaded, with no slot access, so each `farmersdelight:cutting` recipe is also
//! written, at every data load, as a [`TYPE`] basin recipe: the first ingredient, and every
//! result with its count and chance. Create then matches it against the basin (filter, input,
//! room for the outputs) and applies it (one item taken, results rolled and routed). Which
//! recipes the Cutter may use is decided as upstream decides it, at run time, from the
//! Farmer's Delight recipe: `KnifeCuttingRecipes.isKnifeRecipe` and the
//! `mechanicalCutter.basinProcessing` config.
//!
//! The decisions are here, over [`Machine`]; the game's implementation is in `crate::cutter`.

use crate::press::{HEAD_DOWN, Mode, Press, Tick};
use mod_api::serde_json::{Map, Value};
use mod_api::{Compound, Tag};

/// The basin recipe type the Farmer's Delight cutting recipes are written as.
pub const TYPE: &str = "delightfulcreators:basin_cutting";
/// How often, in game ticks, an idle Cutter looks at its basin. Create wakes its own basin
/// operators when a basin's contents change; another mod's block is not woken, so it polls,
/// as `create::api::basin`'s docs ask.
pub const CHECK_INTERVAL: i64 = 10;
/// The saved key for the recipe a basin cycle runs (upstream keeps `currentRecipe` only in
/// memory; the port keeps its id, so a reloaded cycle still cuts).
const RECIPE: &str = "BasinRecipe";

/// The basin recipe id written for the Farmer's Delight recipe `source`:
/// `delightfulcreators:basin_cutting/<namespace>/<path>`.
pub fn basin_id(source: &str) -> Option<String> {
    let (namespace, path) = source.split_once(':')?;
    Some(format!("{TYPE}/{namespace}/{path}"))
}

/// The Farmer's Delight recipe a [`basin_id`] was written for.
pub fn source_id(basin: &str) -> Option<String> {
    let rest = basin.strip_prefix(TYPE)?.strip_prefix('/')?;
    let (namespace, path) = rest.split_once('/')?;
    Some(format!("{namespace}:{path}"))
}

/// A `farmersdelight:cutting` recipe as a basin recipe: its input (`getInput`, the first
/// ingredient) and each result's item id, count and chance. None when it has no input or no
/// readable result. Processing time and heat keep Create's defaults (0, none).
pub fn convert(json: &Value) -> Option<Value> {
    let input = json.get("ingredients")?.as_array()?.first()?.clone();
    let results: Vec<Value> = json
        .get("result")?
        .as_array()?
        .iter()
        .filter_map(|entry| {
            let item = entry.get("item")?;
            let id = item.get("id")?.as_str()?;
            let mut out = Map::new();
            out.insert("id".into(), Value::from(id));
            if let Some(count) = item.get("count") {
                out.insert("count".into(), count.clone());
            }
            if let Some(chance) = entry.get("chance") {
                out.insert("chance".into(), chance.clone());
            }
            Some(Value::Object(out))
        })
        .collect();
    if results.is_empty() {
        return None;
    }
    let mut recipe = Map::new();
    recipe.insert("type".into(), Value::from(TYPE));
    recipe.insert("ingredients".into(), Value::Array(vec![input]));
    recipe.insert("results".into(), Value::Array(results));
    Some(Value::Object(recipe))
}

/// The pack files for `recipes` (`(id, json)` of every recipe the load reads): each
/// `farmersdelight:cutting` recipe as a [`TYPE`] recipe, `(path without .json, bytes)`.
pub fn pack_files(recipes: &[(String, Value)]) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for (id, json) in recipes {
        if json.get("type").and_then(Value::as_str) != Some("farmersdelight:cutting") {
            continue;
        }
        let (Some(target), Some(recipe)) = (basin_id(id), convert(json)) else {
            log::warn!("delightfulcreators: cutting recipe {id} has no basin form");
            continue;
        };
        let Some(path) = target.split_once(':').map(|(_, path)| path.to_owned()) else {
            continue;
        };
        files.push((
            format!("recipe/{path}"),
            mod_api::serde_json::to_vec(&recipe).unwrap_or_default(),
        ));
    }
    files
}

/// Every recipe file the load reads, `(id, json)`, from the winning pack of each.
pub fn read_recipes(host: &mut dyn mod_api::ServerHost) -> Vec<(String, Value)> {
    use std::io::Read;
    let ids = host.list_resources(mod_api::PackType::ServerData, "recipe", ".json");
    let mut out = Vec::new();
    for id in ids {
        let Ok(Some(mut reader)) = host.open_resource(mod_api::PackType::ServerData, &id) else {
            continue;
        };
        let mut bytes = Vec::new();
        if reader.read_to_end(&mut bytes).is_err() {
            continue;
        }
        let Ok(json) = mod_api::serde_json::from_slice(&bytes) else {
            continue;
        };
        let path = id.path().strip_prefix("recipe/").unwrap_or(id.path());
        let path = path.strip_suffix(".json").unwrap_or(path);
        out.push((format!("{}:{path}", id.namespace()), json));
    }
    out
}

/// What the Cutter reads and does this tick: `create::api::basin` on the basin two below in
/// the game, a fake in tests.
pub trait Machine {
    /// `getBasin().isPresent()`: a loaded Create basin two below.
    fn is_basin(&mut self) -> bool;
    /// `BasinBlockEntity.canContinueProcessing`.
    fn can_continue(&mut self) -> Option<bool>;
    /// The [`TYPE`] recipes Create matches against the basin (`getMatchingRecipes` without
    /// the Cutter's static filter), in Create's order.
    fn matching(&mut self) -> Option<Vec<String>>;
    /// Create's `BasinRecipe.match` for one recipe.
    fn matches(&mut self, recipe: &str) -> Option<bool>;
    /// `applyInBasin`: one item taken, the results rolled and routed.
    fn apply(&mut self, recipe: &str) -> Option<bool>;
    /// `KnifeCuttingRecipes.isKnifeRecipe` for the Farmer's Delight recipe behind `recipe`.
    fn knife_recipe(&mut self, recipe: &str) -> bool;
}

/// The Cutter's own figures this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    /// The kinetic speed, in RPM.
    pub speed: f32,
    /// `mechanicalCutter.basinProcessing`.
    pub enabled: bool,
    /// The level's game time.
    pub game_time: i64,
}

/// The press and the recipe of a basin cycle, as saved in the block entity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BasinState {
    pub press: Press,
    /// `currentRecipe`'s id.
    pub recipe: Option<String>,
}

impl BasinState {
    /// Reads the state from the block entity's saved compound.
    pub fn read(nbt: &Compound) -> Self {
        let recipe = match nbt.get(&RECIPE.into()) {
            Some(Tag::String(id)) => Some(id.to_string_lossy()).filter(|id| !id.is_empty()),
            _ => None,
        };
        Self {
            press: Press::from_data(nbt),
            recipe,
        }
    }

    /// The fields written back; an empty string stands for no recipe, as a merge cannot
    /// remove a key.
    pub fn to_data(&self) -> Compound {
        let mut data = Compound::new();
        self.press.write(&mut data);
        data.insert(
            RECIPE.into(),
            Tag::String(self.recipe.clone().unwrap_or_default().as_str().into()),
        );
        data
    }
}

/// One server tick of the Cutter's basin mode. Returns whether the state changed and must be
/// saved. A belt or depot cycle is left to the belt processing.
pub fn tick(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) -> bool {
    if !machine.is_basin() {
        if state.press.running && state.press.mode == Mode::Basin {
            // `onBasinRemoved`.
            state.press.running = false;
            state.press.ticks = 0;
            state.recipe = None;
            return true;
        }
        return false;
    }
    if state.press.running {
        if state.press.mode != Mode::Basin {
            return false;
        }
        let before = state.clone();
        match state.press.tick(inputs.speed) {
            // `PressingBehaviour.applyOnBasin`.
            Tick::Down => try_process_in_basin(state, inputs, machine),
            Tick::Done => on_pressing_completed(state, inputs, machine),
            Tick::Idle | Tick::Moving => {}
        }
        return *state != before;
    }
    if inputs.game_time.rem_euclid(CHECK_INTERVAL) == 0 {
        return update_basin(state, inputs, machine);
    }
    false
}

/// `matchBasinRecipe`: the config, a knife recipe, and Create's match.
fn match_basin_recipe(recipe: &str, inputs: Inputs, machine: &mut dyn Machine) -> bool {
    inputs.enabled && machine.knife_recipe(recipe) && machine.matches(recipe) == Some(true)
}

/// `BasinOperatingBlockEntity.updateBasin` with the Cutter's `matchStaticFilters`: start a
/// basin cycle for the first matching knife recipe.
fn update_basin(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) -> bool {
    if inputs.speed == 0.0 || state.press.running || !inputs.enabled {
        return false;
    }
    if machine.can_continue() != Some(true) {
        return false;
    }
    let Some(matching) = machine.matching() else {
        return false;
    };
    let Some(recipe) = matching.into_iter().find(|id| machine.knife_recipe(id)) else {
        return false;
    };
    state.recipe = Some(recipe);
    start_processing_basin(state);
    true
}

/// `MechanicalCutterBlockEntity.startProcessingBasin`: a fresh basin cycle, unless one is
/// running and its head has not passed the bottom.
fn start_processing_basin(state: &mut BasinState) {
    if state.press.running && state.press.ticks <= HEAD_DOWN {
        return;
    }
    state.press.start(Mode::Basin);
}

/// `tryProcessInBasin(false)`: the config on and a recipe chosen, apply it.
fn try_process_in_basin(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) {
    if !inputs.enabled {
        return;
    }
    if let Some(recipe) = &state.recipe {
        let _ = machine.apply(recipe);
    }
}

/// `onPressingCompleted`: go on with the same recipe while the basin takes it and nothing
/// waits at its spout, else look again (`basinChecker.scheduleUpdate`, run now).
fn on_pressing_completed(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) {
    if let Some(recipe) = state.recipe.clone()
        && match_basin_recipe(&recipe, inputs, machine)
        && machine.can_continue() == Some(true)
    {
        start_processing_basin(state);
        return;
    }
    update_basin(state, inputs, machine);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    #[test]
    fn ids_map_both_ways() {
        let id = basin_id("farmersdelight:cutting/onion").unwrap();
        assert_eq!(
            id,
            "delightfulcreators:basin_cutting/farmersdelight/cutting/onion"
        );
        assert_eq!(
            source_id(&id).as_deref(),
            Some("farmersdelight:cutting/onion")
        );
        assert_eq!(basin_id("no_namespace"), None);
        assert_eq!(source_id("delightfulcreators:other/a/b"), None);
        assert_eq!(source_id("delightfulcreators:basin_cutting/flat"), None);
    }

    #[test]
    fn a_cutting_recipe_converts_to_a_basin_recipe() {
        let fd = json!({
            "type": "farmersdelight:cutting",
            "ingredients": ["farmersdelight:wild_onions"],
            "result": [
                {"item": {"id": "farmersdelight:onion"}},
                {"item": {"count": 2, "id": "minecraft:magenta_dye"}},
                {"chance": 0.1, "item": {"id": "minecraft:lime_dye"}},
                {"item": {"count": 1}}
            ],
            "tool": "#c:tools/knife"
        });
        assert_eq!(
            convert(&fd),
            Some(json!({
                "type": TYPE,
                "ingredients": ["farmersdelight:wild_onions"],
                "results": [
                    {"id": "farmersdelight:onion"},
                    {"id": "minecraft:magenta_dye", "count": 2},
                    {"id": "minecraft:lime_dye", "chance": 0.1}
                ]
            }))
        );
        // Only the first ingredient is the input (`getInput`).
        let two = json!({
            "ingredients": [{"item": "create:dough"}, "minecraft:stick"],
            "result": [{"item": {"id": "farmersdelight:raw_pasta"}}]
        });
        assert_eq!(
            convert(&two).unwrap()["ingredients"],
            json!([{"item": "create:dough"}])
        );
        assert_eq!(convert(&json!({"ingredients": [], "result": []})), None);
        assert_eq!(
            convert(&json!({"ingredients": ["a:b"], "result": [{"item": {}}]})),
            None
        );
    }

    #[test]
    fn only_cutting_recipes_become_pack_files() {
        let recipes = vec![
            (
                "farmersdelight:cutting/onion".to_owned(),
                json!({
                    "type": "farmersdelight:cutting",
                    "ingredients": ["farmersdelight:wild_onions"],
                    "result": [{"item": {"id": "farmersdelight:onion"}}],
                    "tool": "#c:tools/knife"
                }),
            ),
            (
                "create:mixing/x".to_owned(),
                json!({"type": "create:mixing", "ingredients": [], "results": []}),
            ),
        ];
        let files = pack_files(&recipes);
        assert_eq!(files.len(), 1);
        assert_eq!(
            files[0].0,
            "recipe/basin_cutting/farmersdelight/cutting/onion"
        );
        let written: Value = mod_api::serde_json::from_slice(&files[0].1).unwrap();
        assert_eq!(written["type"], TYPE);
    }

    /// A basin holding `items` units, each cut taking one.
    struct Fake {
        basin: bool,
        items: u32,
        spout_waiting: bool,
        /// The recipes Create matches, and whether each is a knife recipe.
        recipes: Vec<(&'static str, bool)>,
        applied: Vec<String>,
    }

    impl Default for Fake {
        fn default() -> Self {
            Self {
                basin: true,
                items: 2,
                spout_waiting: false,
                recipes: vec![
                    (
                        "delightfulcreators:basin_cutting/farmersdelight/cutting/oak_log",
                        false,
                    ),
                    (
                        "delightfulcreators:basin_cutting/farmersdelight/cutting/onion",
                        true,
                    ),
                ],
                applied: Vec::new(),
            }
        }
    }

    const ONION: &str = "delightfulcreators:basin_cutting/farmersdelight/cutting/onion";

    impl Machine for Fake {
        fn is_basin(&mut self) -> bool {
            self.basin
        }
        fn can_continue(&mut self) -> Option<bool> {
            self.basin.then_some(!self.spout_waiting)
        }
        fn matching(&mut self) -> Option<Vec<String>> {
            self.basin.then(|| {
                if self.items == 0 {
                    Vec::new()
                } else {
                    self.recipes
                        .iter()
                        .map(|(id, _)| (*id).to_owned())
                        .collect()
                }
            })
        }
        fn matches(&mut self, _: &str) -> Option<bool> {
            self.basin.then_some(self.items > 0)
        }
        fn apply(&mut self, recipe: &str) -> Option<bool> {
            if self.items == 0 {
                return Some(false);
            }
            self.items -= 1;
            self.applied.push(recipe.to_owned());
            Some(true)
        }
        fn knife_recipe(&mut self, recipe: &str) -> bool {
            self.recipes
                .iter()
                .any(|(id, knife)| *id == recipe && *knife)
        }
    }

    /// 512 rpm: 60 cycle ticks a game tick.
    fn inputs(game_time: i64) -> Inputs {
        Inputs {
            speed: 512.0,
            enabled: true,
            game_time,
        }
    }

    fn run(
        state: &mut BasinState,
        fake: &mut Fake,
        from: i64,
        limit: i64,
        until: impl Fn(&BasinState, &Fake) -> bool,
    ) -> i64 {
        for t in from..from + limit {
            tick(state, inputs(t), fake);
            if until(state, fake) {
                return t;
            }
        }
        panic!("not reached in {limit} ticks: {state:?}");
    }

    #[test]
    fn an_idle_cutter_starts_the_first_knife_recipe_on_a_poll() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        assert!(!tick(&mut state, inputs(3), &mut fake));
        assert!(tick(&mut state, inputs(20), &mut fake));
        assert!(state.press.running);
        assert_eq!(state.press.mode, Mode::Basin);
        assert_eq!(state.recipe.as_deref(), Some(ONION));
    }

    #[test]
    fn each_cycle_cuts_once_and_restarts_while_the_basin_matches() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        tick(&mut state, inputs(0), &mut fake);
        let t = run(&mut state, &mut fake, 1, 10, |_, f| f.applied.len() == 1);
        // The cycle runs out, then `onPressingCompleted` starts the next one at once.
        let t = run(&mut state, &mut fake, t + 1, 10, |s, _| s.press.ticks == 0);
        assert!(state.press.running);
        assert_ne!(t.rem_euclid(CHECK_INTERVAL), 0, "not a poll");
        let t = run(&mut state, &mut fake, t + 1, 10, |_, f| {
            f.applied.len() == 2
        });
        // Empty now: the completed cycle finds nothing and the Cutter stays idle.
        run(&mut state, &mut fake, t + 1, 10, |s, _| !s.press.running);
        for t in t + 10..t + 40 {
            tick(&mut state, inputs(t), &mut fake);
        }
        assert!(!state.press.running);
        assert_eq!(fake.applied, vec![ONION.to_owned(), ONION.to_owned()]);
    }

    #[test]
    fn a_waiting_spout_holds_the_next_cycle_until_a_poll() {
        let mut state = BasinState::default();
        let mut fake = Fake {
            items: 5,
            ..Fake::default()
        };
        tick(&mut state, inputs(0), &mut fake);
        fake.spout_waiting = true;
        let t = run(&mut state, &mut fake, 1, 20, |s, _| !s.press.running);
        assert_eq!(fake.applied.len(), 1);
        for t in t + 1..t + 30 {
            assert!(!tick(&mut state, inputs(t), &mut fake) || state.press.running);
        }
        assert!(!state.press.running);
        fake.spout_waiting = false;
        let started = run(&mut state, &mut fake, 1000, 20, |s, _| s.press.running);
        assert_eq!(started.rem_euclid(CHECK_INTERVAL), 0);
    }

    #[test]
    fn the_config_turns_basin_processing_off() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        let off = |game_time| Inputs {
            enabled: false,
            ..inputs(game_time)
        };
        assert!(!tick(&mut state, off(0), &mut fake));
        // A cycle already running cuts nothing once it is off.
        tick(&mut state, inputs(0), &mut fake);
        for t in 1..10 {
            tick(&mut state, off(t), &mut fake);
        }
        assert!(fake.applied.is_empty());
        assert!(!state.press.running);
    }

    #[test]
    fn no_knife_recipe_no_speed_or_a_full_spout_starts_nothing() {
        for (fake, speed) in [
            (
                Fake {
                    recipes: vec![("delightfulcreators:basin_cutting/a/b", false)],
                    ..Fake::default()
                },
                64.0,
            ),
            (
                Fake {
                    spout_waiting: true,
                    ..Fake::default()
                },
                64.0,
            ),
            (
                Fake {
                    items: 0,
                    ..Fake::default()
                },
                64.0,
            ),
            (Fake::default(), 0.0),
        ] {
            let mut fake = fake;
            let mut state = BasinState::default();
            let changed = tick(
                &mut state,
                Inputs {
                    speed,
                    enabled: true,
                    game_time: 0,
                },
                &mut fake,
            );
            assert!(!changed && !state.press.running);
        }
        // Either direction turns it.
        let mut state = BasinState::default();
        assert!(tick(
            &mut state,
            Inputs {
                speed: -64.0,
                enabled: true,
                game_time: 0
            },
            &mut Fake::default()
        ));
    }

    #[test]
    fn a_removed_basin_stops_the_cycle_and_a_belt_cycle_is_left_alone() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        tick(&mut state, inputs(0), &mut fake);
        tick(&mut state, inputs(1), &mut fake);
        fake.basin = false;
        assert!(tick(&mut state, inputs(2), &mut fake));
        assert!(!state.press.running);
        assert_eq!((state.press.ticks, state.recipe.clone()), (0, None));

        let mut belt = BasinState::default();
        belt.press.start(Mode::Belt);
        let saved = belt.clone();
        assert!(!tick(&mut belt, inputs(5), &mut Fake::default()));
        assert!(!tick(
            &mut belt,
            inputs(6),
            &mut Fake {
                basin: false,
                ..Fake::default()
            }
        ));
        assert_eq!(belt, saved);
    }

    #[test]
    fn the_state_saves_its_recipe_and_reads_an_empty_one_as_none() {
        let mut state = BasinState::default();
        state.press.start(Mode::Basin);
        state.recipe = Some(ONION.into());
        assert_eq!(BasinState::read(&state.to_data()), state);
        state.recipe = None;
        assert_eq!(BasinState::read(&state.to_data()), state);
        assert_eq!(BasinState::read(&Compound::new()), BasinState::default());
    }
}
