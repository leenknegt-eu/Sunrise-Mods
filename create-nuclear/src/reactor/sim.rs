//! One reactor tick, ported from `ReactorControllerBlockEntity` and the
//! services it delegates to (`ReactorHeatUpdateCoordinator`,
//! `ReactorMeltdownMonitor`, `ReactorAlarmCoordinator`, `ConsumptionCycleManager`).
//!
//! This is the whole server-side state machine as plain data so it can be
//! tested without the game; the block entity only feeds it the world's facts
//! and applies its answers.

use std::collections::BTreeMap;

use super::blueprint::BlueprintData;
use super::logic::{
    self, Equilibrium, FluidFacts, HeatBalance, HeatLevel, MeltdownMonitor, MeltdownNotice,
    MeltdownState, OverheatController,
};

/// A reactor fluid type (`ReactorFluidType`, `CNReactorFluidTypes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReactorFluidFacts {
    pub max_heat: i32,
    pub efficiency: i32,
}

/// `CNReactorFluidTypes.bootstrap`: water and liquid nitrogen are typed; any
/// other fluid resolves to the fallback, which has no type.
pub fn fluid_type(fluid_id: &str) -> Option<ReactorFluidFacts> {
    match fluid_id {
        "minecraft:water" => Some(ReactorFluidFacts {
            max_heat: 2048,
            efficiency: 1000,
        }),
        "createnuclear:nitrogen" => Some(ReactorFluidFacts {
            max_heat: 8196,
            efficiency: 100,
        }),
        _ => None,
    }
}

/// The facts about the world one tick needs.
#[derive(Clone, Debug, Default)]
pub struct TickFacts {
    /// The configured pattern, when a blueprint with data is in the controller.
    pub blueprint: Option<BlueprintData>,
    /// Rods held by the input blocks, by item id.
    pub available_items: BTreeMap<String, i32>,
    /// The first loaded input tank's contents.
    pub fluid: Option<(String, i32)>,
    /// How many fluid input blocks the reactor tracks.
    pub fluid_inputs: usize,
    pub assembled: bool,
    /// How many output blocks the reactor tracks.
    pub outputs: usize,
    /// The assembled multiblock's size: 5, 7 or 9.
    pub size: i32,
    pub game_time: i64,
}

/// What the tick decided.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TickResult {
    /// `canRun`: the pattern's fuel is all present and some fluid input exists.
    pub can_run: bool,
    /// The heat now stored on the blueprint (this tick's).
    pub heat: i32,
    /// The heat the danger flag and the alarms were judged on (last tick's).
    pub danger_heat: i32,
    pub heat_level: Option<HeatLevel>,
    pub danger: bool,
    /// Millibuckets of coolant to pull from the input tanks.
    pub fluid_extract: i32,
    /// Rods to pull from the input inventories, by item id.
    pub rods: Vec<(String, i32)>,
    /// RPM per output block, in tracked order; `None` while the heat is in
    /// the danger band, where upstream skips `rotateOutputs` and the outputs
    /// keep their last applied speed.
    pub output_speeds: Option<Vec<i32>>,
    pub meltdown: MeltdownState,
    pub notice: MeltdownNotice,
    /// The controller's `active` state property.
    pub active: bool,
}

/// One rod timer (`ConsumableTimer`).
#[derive(Clone, Debug, PartialEq)]
pub struct CycleTimer {
    pub item: String,
    pub remaining: i32,
    pub max: i32,
    pub count_in_pattern: i32,
}

/// `ConsumptionCycleManager`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConsumptionCycle {
    timers: Vec<CycleTimer>,
    snapshot: BTreeMap<String, i32>,
}

impl ConsumptionCycle {
    /// The timer for `item`, for tests and saves.
    pub fn timer(&self, item: &str) -> Option<&CycleTimer> {
        self.timers.iter().find(|t| t.item == item)
    }

    pub fn timers(&self) -> &[CycleTimer] {
        &self.timers
    }

    pub fn is_empty(&self) -> bool {
        self.timers.is_empty()
    }

    pub fn clear(&mut self) {
        self.timers.clear();
        self.snapshot.clear();
    }

    /// The pattern's rod counts, one per slot, by item id.
    fn rod_counts(blueprint: &BlueprintData) -> BTreeMap<String, i32> {
        let mut counts = BTreeMap::new();
        for (item, count) in blueprint.read_item_counts() {
            if logic::is_rod(logic::rod_for_item(&item)) {
                counts.insert(item, count);
            }
        }
        counts
    }

    fn start_cycle(&mut self, blueprint: &BlueprintData) {
        self.timers.clear();
        for (item, count) in Self::rod_counts(blueprint) {
            let rod = logic::rod_for_item(&item);
            self.timers.push(CycleTimer {
                item,
                remaining: logic::consumable_timer(rod, count),
                max: logic::consumable_timer(rod, count),
                count_in_pattern: count,
            });
        }
        self.snapshot = Self::rod_counts(blueprint);
    }

    fn reset_cycle(&mut self, blueprint: &BlueprintData) {
        let counts = Self::rod_counts(blueprint);
        let mut updated = Vec::new();
        for (item, count) in counts {
            let rod = logic::rod_for_item(&item);
            let ticks = logic::consumable_timer(rod, count);
            match self.timers.iter().find(|t| t.item == item) {
                Some(existing) => {
                    let mut existing = existing.clone();
                    existing.max = ticks;
                    existing.remaining = ticks;
                    existing.count_in_pattern = count;
                    updated.push(existing);
                }
                None => updated.push(CycleTimer {
                    item,
                    remaining: ticks,
                    max: ticks,
                    count_in_pattern: count,
                }),
            }
        }
        self.timers = updated;
        self.snapshot = Self::rod_counts(blueprint);
    }

    fn pattern_changed(&self, blueprint: &BlueprintData) -> bool {
        Self::rod_counts(blueprint) != self.snapshot
    }

    /// `ConsumptionCycleManager.update`: start a cycle, reset it when the
    /// pattern changed (checked only when `check_pattern_change`), then tick.
    /// Returns the item ids to pull from the inputs.
    pub fn update(
        &mut self,
        blueprint: Option<&BlueprintData>,
        check_pattern_change: bool,
    ) -> Vec<(String, i32)> {
        let empty = blueprint.is_none_or(BlueprintData::is_empty);
        if self.is_empty() && !empty {
            self.start_cycle(blueprint.expect("not empty"));
        }
        let mut consumed = Vec::new();
        if self.is_empty() {
            return consumed;
        }
        let Some(blueprint) = blueprint else {
            return consumed;
        };
        if check_pattern_change && self.pattern_changed(blueprint) {
            self.reset_cycle(blueprint);
        }
        let mut kept = Vec::new();
        for mut timer in std::mem::take(&mut self.timers) {
            if timer.remaining > 0 {
                timer.remaining -= 1;
            }
            if timer.remaining <= 0 {
                consumed.push((timer.item.clone(), 1));
                if timer.count_in_pattern > 1 {
                    timer.remaining = timer.max;
                    kept.push(timer);
                }
            } else {
                kept.push(timer);
            }
        }
        self.timers = kept;
        consumed
    }

    /// Save as `{timers, snapshot}`.
    pub fn write(&self, c: &mut mod_api::Compound) {
        let timers = self
            .timers
            .iter()
            .map(|t| {
                let mut e = mod_api::Compound::new();
                e.insert("item".into(), mod_api::Tag::String(t.item.as_str().into()));
                e.insert("remainingTicks".into(), mod_api::Tag::Int(t.remaining));
                e.insert("maxTicks".into(), mod_api::Tag::Int(t.max));
                e.insert(
                    "countInPattern".into(),
                    mod_api::Tag::Int(t.count_in_pattern),
                );
                mod_api::Tag::Compound(e)
            })
            .collect();
        let mut snapshot = mod_api::Compound::new();
        for (item, count) in &self.snapshot {
            snapshot.insert(item.as_str().into(), mod_api::Tag::Int(*count));
        }
        c.insert("timers".into(), mod_api::Tag::List(timers));
        c.insert("snapshot".into(), mod_api::Tag::Compound(snapshot));
    }

    /// Read `{timers, snapshot}`, tolerating missing or malformed entries.
    pub fn read(c: &mod_api::Compound) -> Self {
        let mut cycle = Self::default();
        if let Some(mod_api::Tag::List(list)) = c.get(&"timers".into()) {
            for entry in list {
                let mod_api::Tag::Compound(e) = entry else {
                    continue;
                };
                let text = |key: &str| match e.get(&key.into()) {
                    Some(mod_api::Tag::String(s)) => s.to_string_lossy(),
                    _ => String::new(),
                };
                let int = |key: &str| match e.get(&key.into()) {
                    Some(mod_api::Tag::Int(v)) => *v,
                    _ => 0,
                };
                let item = text("item");
                if item.is_empty() {
                    continue;
                }
                cycle.timers.push(CycleTimer {
                    item,
                    remaining: int("remainingTicks"),
                    max: int("maxTicks"),
                    count_in_pattern: int("countInPattern"),
                });
            }
        }
        if let Some(mod_api::Tag::Compound(snapshot)) = c.get(&"snapshot".into()) {
            for (item, value) in snapshot {
                if let mod_api::Tag::Int(count) = value {
                    cycle.snapshot.insert(item.to_string_lossy(), *count);
                }
            }
        }
        cycle
    }
}

/// The reactor's whole saved state.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReactorSim {
    pub heat: i32,
    pub last_applied_output_heat: i32,
    pub heat_balance: HeatBalance,
    pub overheat: OverheatController,
    pub fluid: logic::FluidConsumption,
    pub meltdown: MeltdownMonitor,
    pub cycle: ConsumptionCycle,
}

impl ReactorSim {
    pub fn new() -> Self {
        Self {
            overheat: OverheatController::new(),
            meltdown: MeltdownMonitor::new(),
            ..Self::default()
        }
    }

    /// `ReactorHeatUpdateCoordinator.calculateHeatBalance`: weight each rod the
    /// pattern asks for by its ratio, limited to what is available.
    pub fn calculate_heat_balance(
        blueprint: &BlueprintData,
        available_items: &BTreeMap<String, i32>,
    ) -> HeatBalance {
        let mut heat_points = 0;
        let mut cooling_points = 0;
        for (item, required) in blueprint.read_item_counts() {
            let available = available_items.get(&item).copied().unwrap_or(0);
            let count_to_use = required.min(available);
            if count_to_use <= 0 {
                continue;
            }
            let rod = logic::rod_for_item(&item);
            if !logic::is_rod(rod) {
                continue;
            }
            let weighted = rod.ratio * count_to_use;
            if logic::is_fuel(rod) {
                heat_points += weighted;
            } else if logic::is_cooled(rod) {
                cooling_points += weighted;
            }
        }
        HeatBalance::new(heat_points, cooling_points)
    }

    /// `ReactorHeatUpdateCoordinator.canRun`.
    pub fn can_run(facts: &TickFacts) -> bool {
        let Some(blueprint) = facts.blueprint.as_ref() else {
            return false;
        };
        if blueprint.is_empty() || facts.fluid_inputs == 0 || !facts.assembled {
            return false;
        }
        let mut has_any_fuel = false;
        for (item, required) in blueprint.read_item_counts() {
            let available = facts.available_items.get(&item).copied().unwrap_or(0);
            let rod = logic::rod_for_item(&item);
            if logic::is_rod(rod) && logic::is_fuel(rod) {
                has_any_fuel = true;
                let _ = required;
                if available <= 0 {
                    return false;
                }
            }
        }
        has_any_fuel
    }

    /// Run one tick of the controller's logic.
    pub fn tick(&mut self, facts: &TickFacts) -> TickResult {
        // The alarm/meltdown danger flag is judged on the heat written by the
        // previous tick, as upstream deliberately keeps it one tick behind.
        let current_heat = self.heat;
        let mut result = TickResult {
            danger_heat: current_heat,
            ..TickResult::default()
        };

        let level = HeatLevel::of(current_heat, facts.size);
        let danger = level == HeatLevel::Danger;
        result.danger = danger;
        result.heat_level = Some(level);
        let (meltdown, notice) = self.meltdown.tick(danger, facts.game_time);
        result.meltdown = meltdown;
        result.notice = notice;
        if meltdown == MeltdownState::Explode {
            return result;
        }

        if let Some(blueprint) = facts.blueprint.as_ref().filter(|b| !b.is_empty()) {
            self.heat_balance = Self::calculate_heat_balance(blueprint, &facts.available_items);
        }

        let can_run = Self::can_run(facts);
        result.can_run = can_run;

        if !can_run {
            // `updateHeatOnly`: reset to zero unless the full pattern is present.
            let mut heat = 0;
            if let Some(blueprint) = facts.blueprint.as_ref().filter(|b| !b.is_empty())
                && facts.assembled
            {
                let all_available = blueprint.read_item_counts().iter().all(|(item, required)| {
                    facts.available_items.get(item).copied().unwrap_or(0) >= *required
                });
                if all_available {
                    heat = self.calculate_heat(facts);
                }
            }
            self.heat = heat;
            result.output_speeds = Some(logic::output_speeds(facts.outputs, facts.assembled, 0));
            result.active = false;
            result.heat = heat;
            return result;
        }

        let previous_heat = self.heat;
        self.heat = self.calculate_heat(facts);
        let _ = previous_heat;

        // Coolant consumption.
        if let Some((_, amount)) = &facts.fluid {
            let efficiency = facts
                .fluid
                .as_ref()
                .and_then(|(id, _)| fluid_type(id))
                .map_or(-1, |t| t.efficiency);
            result.fluid_extract = self.fluid.tick(
                *amount,
                efficiency,
                facts.size,
                self.overheat.liquid_timer(),
            );
        }

        // Rod consumption.
        result.rods = self
            .cycle
            .update(facts.blueprint.as_ref(), facts.game_time % 20 == 0);

        // Output speed, only while the heat is not in the danger band.
        if HeatLevel::is_not_danger(self.heat, facts.size) {
            if (self.heat - self.last_applied_output_heat).abs() >= logic::RPM_DIVIDER / 2 {
                self.last_applied_output_heat = self.heat;
            }
            result.output_speeds = Some(logic::output_speeds(
                facts.outputs,
                facts.assembled,
                self.last_applied_output_heat,
            ));
        }
        // In the danger band `output_speeds` stays `None`: upstream's
        // `isNotDanger` guard skips `rotateOutputs`, so each output block keeps
        // whatever speed it was last given.

        result.active = facts.assembled;
        result.heat = self.heat;
        result
    }

    /// `HeatManager.calculateHeat`: update the overheat malus, then compute.
    fn calculate_heat(&mut self, facts: &TickFacts) -> i32 {
        let fluid = facts.fluid.as_ref().map(|(id, amount)| {
            let t = fluid_type(id);
            FluidFacts {
                amount: *amount,
                max_heat: t.map_or(-1, |t| t.max_heat),
                efficiency: t.map_or(-1, |t| t.efficiency),
            }
        });
        self.overheat
            .update_state(self.heat_balance, self.heat, fluid);
        let pattern = facts
            .blueprint
            .as_ref()
            .map(BlueprintData::rod_slots)
            .unwrap_or_default();
        let heat = logic::compute_heat(&pattern, &facts.available_items, self.overheat.over_heat());
        // `(int)` truncation toward zero, as Java's cast.
        heat as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reactor::blueprint::{PatternData, StackRef};

    fn data(rods: &[(usize, &str, u32)]) -> BlueprintData {
        let mut pattern: Vec<PatternData> = (0..57)
            .map(|slot| PatternData { slot, stack: None })
            .collect();
        let mut fuel = 0;
        let mut cooled = 0;
        for (slot, item, count) in rods {
            pattern[*slot] = PatternData {
                slot: *slot as i32,
                stack: Some(StackRef::new(*item, *count)),
            };
            if *item == logic::URANIUM_ROD.item || *item == logic::THORIUM_ROD.item {
                fuel += 1;
            } else {
                cooled += 1;
            }
        }
        BlueprintData {
            count_cooled_rod: cooled,
            count_fuel_rod: fuel,
            pattern,
        }
    }

    fn facts(blueprint: BlueprintData, items: &[(&str, i32)]) -> TickFacts {
        TickFacts {
            blueprint: Some(blueprint),
            available_items: items
                .iter()
                .map(|(id, count)| ((*id).to_owned(), *count))
                .collect(),
            fluid: Some(("minecraft:water".into(), 1000)),
            fluid_inputs: 1,
            assembled: true,
            outputs: 2,
            size: 5,
            game_time: 0,
        }
    }

    #[test]
    fn the_reactor_runs_with_fuel_and_a_fluid_input() {
        let blueprint = data(&[(0, logic::URANIUM_ROD.item, 1)]);
        let f = facts(blueprint, &[(logic::URANIUM_ROD.item, 4)]);
        assert!(ReactorSim::can_run(&f));
        // No fluid input, no run.
        assert!(!ReactorSim::can_run(&TickFacts {
            fluid_inputs: 0,
            ..f.clone()
        }));
        // No fuel, no run.
        assert!(!ReactorSim::can_run(&TickFacts {
            blueprint: Some(data(&[(0, logic::GRAPHITE_ROD.item, 1)])),
            ..f.clone()
        }));
        // No blueprint, no run.
        assert!(!ReactorSim::can_run(&TickFacts {
            blueprint: None,
            ..f.clone()
        }));
    }

    #[test]
    fn a_running_reactor_makes_heat_and_drives_its_outputs() {
        let mut sim = ReactorSim::new();
        let blueprint = data(&[(0, logic::URANIUM_ROD.item, 1)]);
        let f = facts(blueprint, &[(logic::URANIUM_ROD.item, 4)]);
        let mut last = 0;
        for _ in 0..200 {
            last = sim.tick(&f).heat;
        }
        assert!(last > 0);
        let result = sim.tick(&f);
        assert!(result.can_run);
        // 1000 mB of water: the 5x5 divisor draws ~11 a tick, so something is extracted.
        assert!(result.fluid_extract > 0);
        let speeds = result.output_speeds.unwrap();
        assert_eq!(speeds.len(), 2);
        assert!(speeds.iter().all(|s| *s >= 0));
    }

    #[test]
    fn the_danger_band_leaves_the_outputs_alone() {
        let mut sim = ReactorSim::new();
        // One uranium rod: 64 heat, below the 5x5 danger line, so outputs turn.
        let calm = data(&[(0, logic::URANIUM_ROD.item, 1)]);
        let result = sim.tick(&facts(calm.clone(), &[(logic::URANIUM_ROD.item, 1)]));
        assert_eq!(result.output_speeds, Some(vec![1, 1]));
        // Three adjacent uranium rods: 320 heat, above 256.
        let hot = data(&[
            (0, logic::URANIUM_ROD.item, 1),
            (1, logic::URANIUM_ROD.item, 1),
            (2, logic::URANIUM_ROD.item, 1),
        ]);
        let result = sim.tick(&facts(hot.clone(), &[(logic::URANIUM_ROD.item, 3)]));
        assert_eq!(result.heat, 320);
        // The rotation guard reads the recalculated heat, so it already skips.
        assert_eq!(result.output_speeds, None);
        // The alarm/danger flag is deliberately one tick behind (it reads the
        // heat written last tick), so it reports danger on the next tick.
        let result = sim.tick(&facts(hot, &[(logic::URANIUM_ROD.item, 3)]));
        assert!(result.danger);
        assert_eq!(result.output_speeds, None);
        // Back below the danger line, the last applied heat drives them again.
        let result = sim.tick(&facts(calm, &[(logic::URANIUM_ROD.item, 1)]));
        assert_eq!(result.output_speeds, Some(vec![1, 1]));
    }

    #[test]
    fn losing_fuel_stops_the_reactor_and_zeros_the_heat() {
        let mut sim = ReactorSim::new();
        let blueprint = data(&[(0, logic::URANIUM_ROD.item, 1)]);
        for _ in 0..50 {
            sim.tick(&facts(blueprint.clone(), &[(logic::URANIUM_ROD.item, 4)]));
        }
        assert!(sim.heat > 0);
        let f = facts(blueprint, &[]);
        let result = sim.tick(&f);
        assert!(!result.can_run);
        assert_eq!(result.heat, 0);
        assert_eq!(result.output_speeds, Some(vec![0, 0]));
    }

    #[test]
    fn a_danger_heat_starts_the_meltdown_countdown() {
        let mut sim = ReactorSim::new();
        sim.heat = 300; // above the 5x5 danger line of 256
        let f = TickFacts {
            available_items: BTreeMap::new(),
            fluid_inputs: 1,
            assembled: true,
            ..TickFacts::default()
        };
        let result = sim.tick(&f);
        assert!(result.danger);
        assert_eq!(result.meltdown, MeltdownState::Critical);
        // 299 more danger ticks explode.
        for _ in 0..299 {
            sim.heat = 300;
            let result = sim.tick(&f);
            if result.meltdown == MeltdownState::Explode {
                return;
            }
        }
        panic!("the reactor never exploded");
    }

    #[test]
    fn the_cycle_consumes_one_rod_per_timer() {
        // Two slots holding uranium: the pattern counts slots, so the timer
        // is the 3600 lifetime, not half of it.
        let blueprint = data(&[
            (0, logic::URANIUM_ROD.item, 2),
            (1, logic::URANIUM_ROD.item, 2),
        ]);
        let mut cycle = ConsumptionCycle::default();
        let mut consumed = Vec::new();
        // Two rods in the pattern: the 3600-tick lifetime is shared, 1800 each.
        for _ in 0..1800 {
            consumed.extend(cycle.update(Some(&blueprint), false));
        }
        assert_eq!(consumed, vec![(logic::URANIUM_ROD.item.to_owned(), 1)]);
        // count 2 keeps the timer for the next unit.
        assert!(cycle.timer(logic::URANIUM_ROD.item).is_some());
        for _ in 0..1800 {
            consumed.extend(cycle.update(Some(&blueprint), false));
        }
        assert_eq!(consumed.len(), 2);
        // Upstream resets a timer whose pattern count is above one instead of
        // removing it, so it keeps consuming every lifetime.
        assert!(cycle.timer(logic::URANIUM_ROD.item).is_some());
    }

    #[test]
    fn a_changed_pattern_resets_the_cycle() {
        let first = data(&[(0, logic::URANIUM_ROD.item, 1)]);
        let second = data(&[
            (0, logic::URANIUM_ROD.item, 1),
            (1, logic::URANIUM_ROD.item, 1),
        ]);
        let mut cycle = ConsumptionCycle::default();
        cycle.update(Some(&first), false);
        assert_eq!(
            cycle.timer(logic::URANIUM_ROD.item).unwrap().remaining,
            3599
        );
        // The changed pattern resets the timer to its lifetime over the new
        // slot count, then the same update ticks it once.
        cycle.update(Some(&second), true);
        assert_eq!(
            cycle.timer(logic::URANIUM_ROD.item).unwrap().remaining,
            1799
        );
    }

    #[test]
    fn the_cycle_round_trips_through_its_saved_compound() {
        let blueprint = data(&[(0, logic::URANIUM_ROD.item, 2)]);
        let mut cycle = ConsumptionCycle::default();
        for _ in 0..10 {
            cycle.update(Some(&blueprint), false);
        }
        let mut c = mod_api::Compound::new();
        cycle.write(&mut c);
        let back = ConsumptionCycle::read(&c);
        assert_eq!(back, cycle);
    }

    #[test]
    fn fluid_types_resolve_water_and_nitrogen() {
        assert_eq!(
            fluid_type("minecraft:water"),
            Some(ReactorFluidFacts {
                max_heat: 2048,
                efficiency: 1000
            })
        );
        assert_eq!(fluid_type("createnuclear:nitrogen").unwrap().max_heat, 8196);
        assert_eq!(fluid_type("minecraft:lava"), None);
    }

    #[test]
    fn the_heat_balance_weights_by_ratio() {
        let blueprint = data(&[
            (0, logic::URANIUM_ROD.item, 1),
            (1, logic::GRAPHITE_ROD.item, 1),
            (2, logic::THORIUM_ROD.item, 1),
        ]);
        let items: BTreeMap<String, i32> = [
            (logic::URANIUM_ROD.item.to_owned(), 1),
            (logic::GRAPHITE_ROD.item.to_owned(), 1),
            (logic::THORIUM_ROD.item.to_owned(), 1),
        ]
        .into();
        let balance = ReactorSim::calculate_heat_balance(&blueprint, &items);
        // Uranium ratio 2 + thorium 1 = 3 heat; graphite 1 cooler.
        assert_eq!(balance, HeatBalance::new(3, 1));
    }

    #[test]
    fn a_rod_that_is_not_a_rod_counts_for_nothing() {
        let blueprint = data(&[(0, "minecraft:dirt", 1)]);
        let items: BTreeMap<String, i32> = [("minecraft:dirt".to_owned(), 5)].into();
        assert_eq!(
            ReactorSim::calculate_heat_balance(&blueprint, &items),
            HeatBalance::new(0, 0)
        );
    }

    #[test]
    fn the_equilibrium_target_is_six_heat_per_cooler() {
        // Six uranium (ratio 2 each = 12 heat) and two graphite (1 each) = 6:1.
        let mut rods = Vec::new();
        for slot in 0..8 {
            rods.push((
                slot,
                if slot < 6 {
                    logic::URANIUM_ROD.item
                } else {
                    logic::GRAPHITE_ROD.item
                },
                1,
            ));
        }
        let blueprint = data(&rods);
        let items: BTreeMap<String, i32> = [
            (logic::URANIUM_ROD.item.to_owned(), 6),
            (logic::GRAPHITE_ROD.item.to_owned(), 2),
        ]
        .into();
        let balance = ReactorSim::calculate_heat_balance(&blueprint, &items);
        assert_eq!(balance, HeatBalance::new(12, 2));
        assert_eq!(balance.resolve(), Equilibrium::Balanced);
    }

    #[test]
    fn the_danger_threshold_follows_the_size() {
        let mut sim = ReactorSim::new();
        sim.heat = 500;
        let at = |size| TickFacts {
            assembled: true,
            fluid_inputs: 1,
            size,
            ..TickFacts::default()
        };
        // 500 is danger at size 5 but not at 9.
        assert!(!sim.tick(&at(9)).danger);
        sim.heat = 500;
        assert!(sim.tick(&at(5)).danger);
    }
}
