//! The Slicer over a basin: upstream's `SlicerBlockEntity` as a `BasinOperatingBlockEntity`
//! with its press in `PressingBehaviour.Mode.BASIN`.
//!
//! An idle Slicer turning the right way at medium speed looks at the basin two blocks below
//! (`updateBasin`); when nothing waits in the basin's spout buffers it takes the first
//! `sliceanddice:cutting` recipe the basin matches (Create's `getMatchingRecipes` and
//! `BasinRecipe.match`, through `create::api::basin`) whose tool the held item passes, and
//! starts a basin cycle. At the head's lowest point it applies the recipe
//! (`applyBasinRecipe`), wears the tool, and goes on with the same recipe from tick 100 while
//! the basin still matches it and the tool still fits (`tryContinueWithPreviousRecipe`). A
//! removed basin stops the cycle (`onBasinRemoved`).
//!
//! The decisions are here, over [`Machine`]; the game's implementation, over
//! `create::api::basin`, is in `crate::slicer`.

use crate::cutting::{PressState, correct_direction, speed_requirement_met};
use mod_api::{Compound, Tag};

/// `SlicerBlockEntity.continueWithPreviousRecipe`: the press goes back to this tick.
pub const CONTINUE_TICKS: i32 = 100;
/// How often, in game ticks, an idle Slicer looks at its basin. Create wakes its own basin
/// operators when a basin's contents change; another mod's block is not woken, so it polls,
/// as `create::api::basin`'s docs ask.
pub const CHECK_INTERVAL: i64 = 10;
/// The saved key for the recipe a basin cycle runs (upstream keeps `currentRecipe` only in
/// memory; the port keeps its id, so a reloaded cycle still cuts).
const RECIPE: &str = "BasinRecipe";

/// What the Slicer reads and does this tick: `create::api::basin` on the basin two below in
/// the game, a fake in tests.
pub trait Machine {
    /// `getBasin().isPresent()`: a loaded Create basin two below.
    fn is_basin(&mut self) -> bool;
    /// `BasinBlockEntity.canContinueProcessing`.
    fn can_continue(&mut self) -> Option<bool>;
    /// `BasinOperatingBlockEntity.getMatchingRecipes` for the cutting type: the ids, in
    /// Create's order.
    fn matching(&mut self) -> Option<Vec<String>>;
    /// `matchBasinRecipe`: Create's `BasinRecipe.match` for one recipe.
    fn matches(&mut self, recipe: &str) -> Option<bool>;
    /// `BasinRecipe.apply` and the basin's update.
    fn apply(&mut self, recipe: &str) -> Option<bool>;
    /// `_heldItem.is(SDTags.ALLOWED_TOOLS)`.
    fn tool_allowed(&mut self) -> bool;
    /// `hasRequiredTool`: the recipe has a tool and the held item passes it.
    fn has_tool(&mut self, recipe: &str) -> bool;
    /// `consumeDurability` (the config decides whether it wears).
    fn wear_tool(&mut self);
}

/// The Slicer's own figures this tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inputs {
    /// The kinetic speed, in RPM.
    pub speed: f32,
    /// `slicer.ignore_rotation`.
    pub ignore_rotation: bool,
    /// The level's game time.
    pub game_time: i64,
}

impl Inputs {
    fn can_process(&self) -> bool {
        crate::cutting::can_process(self.speed, self.ignore_rotation)
    }
}

/// The press and the recipe of a basin cycle, as saved in the block entity.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BasinState {
    pub press: PressState,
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
            press: PressState::read(nbt),
            recipe,
        }
    }

    /// The fields written back; an empty string stands for no recipe, as a merge cannot
    /// remove a key.
    pub fn to_data(&self) -> Compound {
        let mut data = self.press.to_data();
        data.insert(
            RECIPE.into(),
            Tag::String(self.recipe.clone().unwrap_or_default().as_str().into()),
        );
        data
    }
}

/// One server tick of the Slicer's basin mode. Returns whether the state changed and must be
/// saved. A belt or depot cycle is left to the belt processing.
pub fn tick(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) -> bool {
    if !machine.is_basin() {
        if state.press.running && state.press.basin {
            // `onBasinRemoved`.
            state.press.running = false;
            state.press.ticks = 0;
            state.recipe = None;
            return true;
        }
        return false;
    }
    if state.press.running {
        if !state.press.basin {
            return false;
        }
        let before = state.press;
        if state.press.advance(inputs.speed, inputs.game_time) {
            try_process_in_basin(state, inputs, machine);
            return true;
        }
        if state.press.finished() {
            // `onPressingCompleted`: `basinChecker.scheduleUpdate()`, which runs now.
            state.recipe = None;
            update_basin(state, inputs, machine);
            return true;
        }
        return state.press != before;
    }
    if inputs.game_time.rem_euclid(CHECK_INTERVAL) == 0 {
        return update_basin(state, inputs, machine);
    }
    false
}

/// `SlicerBlockEntity.updateBasin` (`!correctDirection || super.updateBasin()`) with its
/// `getMatchingRecipes`: start a basin cycle for the first matching recipe whose tool the held
/// item passes.
fn update_basin(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) -> bool {
    if !correct_direction(inputs.speed, inputs.ignore_rotation)
        || !speed_requirement_met(inputs.speed)
        || state.press.running
    {
        return false;
    }
    if machine.can_continue() != Some(true) {
        return false;
    }
    if !machine.tool_allowed() {
        return false;
    }
    let Some(matching) = machine.matching() else {
        return false;
    };
    let Some(recipe) = matching.into_iter().find(|id| machine.has_tool(id)) else {
        return false;
    };
    state.recipe = Some(recipe);
    state.press.start_basin(inputs.game_time);
    true
}

/// `SlicerBlockEntity.tryProcessInBasin`: apply the recipe, wear the tool, and go on with the
/// same recipe while it still matches. As upstream, the tool wears even when the basin no
/// longer takes the recipe (`applyBasinRecipe` returns early, `consumeDurability` follows).
fn try_process_in_basin(state: &mut BasinState, inputs: Inputs, machine: &mut dyn Machine) {
    if !inputs.can_process() {
        return;
    }
    if let Some(recipe) = &state.recipe {
        let _ = machine.apply(recipe);
    }
    machine.wear_tool();
    // `tryContinueWithPreviousRecipe`.
    let Some(recipe) = state.recipe.clone() else {
        return;
    };
    if machine.matches(&recipe) == Some(true)
        && machine.can_continue() == Some(true)
        && machine.has_tool(&recipe)
    {
        state.press.ticks = CONTINUE_TICKS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cutting::{CYCLE, HALF_CYCLE};

    /// A basin holding `items` units, each cut taking one, and a tool with `durability` uses.
    struct Fake {
        basin: bool,
        items: u32,
        spout_waiting: bool,
        recipes: Vec<(&'static str, bool)>,
        allowed: bool,
        durability: u32,
        applied: Vec<String>,
        worn: u32,
    }

    impl Default for Fake {
        fn default() -> Self {
            Self {
                basin: true,
                items: 2,
                spout_waiting: false,
                // The first needs a tool the held one fails; the second takes it.
                recipes: vec![
                    ("sliceanddice:cutting/axe", false),
                    ("sliceanddice:cutting/knife", true),
                ],
                allowed: true,
                durability: 10,
                applied: Vec::new(),
                worn: 0,
            }
        }
    }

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
            if !self.basin {
                return None;
            }
            if self.items == 0 {
                return Some(false);
            }
            self.items -= 1;
            self.applied.push(recipe.to_owned());
            Some(true)
        }
        fn tool_allowed(&mut self) -> bool {
            self.allowed && self.durability > 0
        }
        fn has_tool(&mut self, recipe: &str) -> bool {
            self.durability > 0 && self.recipes.iter().any(|(id, fits)| *id == recipe && *fits)
        }
        fn wear_tool(&mut self) {
            self.worn += 1;
            self.durability = self.durability.saturating_sub(1);
        }
    }

    /// Fast and the right way: 60 cycle ticks a game tick.
    fn inputs(game_time: i64) -> Inputs {
        Inputs {
            speed: -512.0,
            ignore_rotation: false,
            game_time,
        }
    }

    /// Ticks from `from` until `until` holds or `limit` ticks pass; the last game time.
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
    fn an_idle_slicer_starts_the_first_recipe_its_tool_fits() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        // Off the poll tick, nothing happens.
        assert!(!tick(&mut state, inputs(1), &mut fake));
        assert!(tick(&mut state, inputs(10), &mut fake));
        assert!(state.press.running && state.press.basin);
        assert_eq!(state.recipe.as_deref(), Some("sliceanddice:cutting/knife"));
    }

    #[test]
    fn a_cycle_cuts_at_the_head_and_goes_on_from_tick_100() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        tick(&mut state, inputs(0), &mut fake);
        let t = run(&mut state, &mut fake, 1, 10, |_, f| f.applied.len() == 1);
        assert_eq!(fake.worn, 1);
        // One item left, the tool fits: the press rewinds to go on.
        assert_eq!(state.press.ticks, CONTINUE_TICKS);
        assert!(state.press.running);
        let t = run(&mut state, &mut fake, t + 1, 10, |_, f| {
            f.applied.len() == 2
        });
        assert_eq!(fake.items, 0);
        // Nothing left to match: the cycle runs out, then the Slicer looks again and stays idle.
        assert_eq!(state.press.ticks, HALF_CYCLE);
        run(&mut state, &mut fake, t + 1, 10, |s, _| !s.press.running);
        assert!(state.press.ticks > CYCLE);
        assert_eq!(state.recipe, None);
        assert_eq!(fake.worn, 2);
    }

    #[test]
    fn a_cycle_that_cannot_go_on_runs_out_and_a_later_poll_restarts() {
        let mut state = BasinState::default();
        let mut fake = Fake {
            items: 5,
            ..Fake::default()
        };
        tick(&mut state, inputs(0), &mut fake);
        // Something waits at the basin's spout by the head's lowest point: the cut is made,
        // but the press does not go on (`canContinueProcessing`).
        fake.spout_waiting = true;
        let t = run(&mut state, &mut fake, 1, 10, |_, f| f.applied.len() == 1);
        assert_eq!(state.press.ticks, HALF_CYCLE);
        let t = run(&mut state, &mut fake, t + 1, 10, |s, _| !s.press.running);
        // Still waiting: the completion's look finds nothing to do.
        assert_eq!(state.recipe, None);
        // The spout empties: the next poll starts a new cycle.
        fake.spout_waiting = false;
        let started = run(&mut state, &mut fake, t + 1, 20, |s, _| s.press.running);
        assert_eq!(started.rem_euclid(CHECK_INTERVAL), 0);
        assert_eq!(state.press.ticks, 0);
    }

    #[test]
    fn a_completed_cycle_restarts_at_once_when_the_basin_still_matches() {
        let mut state = BasinState::default();
        let mut fake = Fake {
            items: 5,
            ..Fake::default()
        };
        tick(&mut state, inputs(0), &mut fake);
        fake.spout_waiting = true;
        let t = run(&mut state, &mut fake, 1, 10, |_, f| f.applied.len() == 1);
        // Cleared before the cycle ends: `onPressingCompleted`'s look starts the next one in
        // the same tick, off the poll interval.
        fake.spout_waiting = false;
        let mut restarted = None;
        for t in t + 1..t + 10 {
            let ticks_before = state.press.ticks;
            tick(&mut state, inputs(t), &mut fake);
            if ticks_before > 0 && state.press.ticks == 0 {
                restarted = Some(t);
                break;
            }
        }
        assert!(restarted.is_some(), "no restart: {state:?}");
        assert!(state.press.running && state.press.basin);
        assert_eq!(state.recipe.as_deref(), Some("sliceanddice:cutting/knife"));
    }

    #[test]
    fn a_broken_tool_stops_the_basin_cycle() {
        let mut state = BasinState::default();
        let mut fake = Fake {
            items: 5,
            durability: 1,
            ..Fake::default()
        };
        tick(&mut state, inputs(0), &mut fake);
        let t = run(&mut state, &mut fake, 1, 10, |_, f| f.applied.len() == 1);
        assert_eq!(fake.durability, 0);
        assert_ne!(state.press.ticks, CONTINUE_TICKS);
        run(&mut state, &mut fake, t + 1, 10, |s, _| !s.press.running);
        for t in t + 10..t + 40 {
            tick(&mut state, inputs(t), &mut fake);
        }
        assert!(!state.press.running);
        assert_eq!(fake.applied.len(), 1);
    }

    #[test]
    fn the_tool_wears_even_when_the_basin_was_emptied_mid_cycle() {
        let mut state = BasinState::default();
        let mut fake = Fake::default();
        tick(&mut state, inputs(0), &mut fake);
        fake.items = 0;
        run(&mut state, &mut fake, 1, 10, |_, f| f.worn == 1);
        assert!(fake.applied.is_empty());
    }

    #[test]
    fn nothing_starts_without_an_allowed_tool_speed_or_direction() {
        for (fake, speed) in [
            (
                Fake {
                    allowed: false,
                    ..Fake::default()
                },
                -64.0,
            ),
            (
                Fake {
                    spout_waiting: true,
                    ..Fake::default()
                },
                -64.0,
            ),
            (
                Fake {
                    items: 0,
                    ..Fake::default()
                },
                -64.0,
            ),
            (Fake::default(), 64.0),
            (Fake::default(), -16.0),
            (Fake::default(), 0.0),
        ] {
            let mut fake = fake;
            let mut state = BasinState::default();
            let changed = tick(
                &mut state,
                Inputs {
                    speed,
                    ignore_rotation: false,
                    game_time: 0,
                },
                &mut fake,
            );
            assert!(!changed && !state.press.running, "speed {speed}");
        }
        // `ignore_rotation` lets the positive direction start.
        let mut state = BasinState::default();
        let started = tick(
            &mut state,
            Inputs {
                speed: 64.0,
                ignore_rotation: true,
                game_time: 0,
            },
            &mut Fake::default(),
        );
        assert!(started && state.press.running);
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
        belt.press.start(0);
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
        state.press.start_basin(42);
        state.recipe = Some("sliceanddice:cutting/minecraft/oak_log".into());
        assert_eq!(BasinState::read(&state.to_data()), state);
        state.recipe = None;
        assert_eq!(BasinState::read(&state.to_data()), state);
        assert_eq!(BasinState::read(&Compound::new()), BasinState::default());
    }
}
