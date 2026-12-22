//! The reactor's arithmetic, ported from Create Nuclear's Java sources.
//!
//! Each function names the upstream class it comes from. The values are
//! upstream's defaults from `CRods`, `CReactorHeat` and `CRadiation`, which
//! the port uses as constants (the port has no config screen).

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Rod types (api/multiblock/rods/RodType.java, CNItems.java, CRods.java)
// ---------------------------------------------------------------------------

/// A rod's category (`RodType.TypeRod`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RodKind {
    /// Generates heat.
    Fuel,
    /// Absorbs heat.
    Cooler,
    /// The sentinel for "not a rod".
    None,
}

/// One rod type's figures (`RodType`, values from `CRods`).
#[derive(Clone, Debug, PartialEq)]
pub struct RodStats {
    /// The item id this rod is.
    pub item: &'static str,
    /// Base heat contribution.
    pub base_heat: i32,
    /// Heat changed by each adjacent rod.
    pub proximity_heat: f32,
    /// Lifetime in ticks.
    pub timer: i32,
    /// Weight in the heat balance.
    pub ratio: i32,
    pub kind: RodKind,
}

/// The default when an item has no rod type (`ItemRodTypesValue.DEFAULT_ROD_TYPE`).
pub const FALLBACK_ROD: RodStats = RodStats {
    item: "minecraft:air",
    base_heat: -1,
    proximity_heat: -1.0,
    timer: -1,
    ratio: 1,
    kind: RodKind::None,
};

/// `CNItems.URANIUM_ROD` with `CRods`' defaults.
pub const URANIUM_ROD: RodStats = RodStats {
    item: "createnuclear:uranium_rod",
    base_heat: 64,
    proximity_heat: 32.0,
    timer: 3600,
    ratio: 2,
    kind: RodKind::Fuel,
};

/// `CNItems.THORIUM_ROD` with `CRods`' defaults.
pub const THORIUM_ROD: RodStats = RodStats {
    item: "createnuclear:thorium_rod",
    base_heat: 16,
    proximity_heat: 8.0,
    timer: 3600,
    ratio: 1,
    kind: RodKind::Fuel,
};

/// `CNItems.GRAPHITE_ROD` with `CRods`' defaults.
pub const GRAPHITE_ROD: RodStats = RodStats {
    item: "createnuclear:graphite_rod",
    base_heat: -32,
    proximity_heat: -0.25,
    timer: 3600,
    ratio: 1,
    kind: RodKind::Cooler,
};

/// The mod's registered rod types, in upstream's registration order.
pub const RODS: [RodStats; 3] = [URANIUM_ROD, THORIUM_ROD, GRAPHITE_ROD];

/// `RodType.resolveRodType` for a known item id: the fallback when the item
/// is not a rod.
pub fn rod_for_item(id: &str) -> &'static RodStats {
    RODS.iter()
        .find(|rod| rod.item == id)
        .unwrap_or(&FALLBACK_ROD)
}

/// `RodType.isNotEmptyItem`.
pub fn is_rod(rod: &RodStats) -> bool {
    rod.item != "minecraft:air"
}

/// `TypeRodPredicate.isFuel(RodType)`.
pub fn is_fuel(rod: &RodStats) -> bool {
    rod.kind == RodKind::Fuel
}

/// `TypeRodPredicate.isCooled(RodType)`.
pub fn is_cooled(rod: &RodStats) -> bool {
    rod.kind == RodKind::Cooler
}

// ---------------------------------------------------------------------------
// Heat balance (reactorLogic/HeatBalance.java)
// ---------------------------------------------------------------------------

/// The target fuel:cooler ratio at equilibrium (`HeatBalance.TARGET_RATIO`).
pub const TARGET_RATIO: i32 = 6;

/// Thermal balance of a pattern (`HeatBalance`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeatBalance {
    pub heat_points: i32,
    pub cooling_points: i32,
}

/// `HeatBalance.resolve`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Equilibrium {
    Balanced,
    Overheating,
    Overcooling,
}

impl HeatBalance {
    pub fn new(heat_points: i32, cooling_points: i32) -> Self {
        Self {
            heat_points,
            cooling_points,
        }
    }

    /// `HeatBalance.resolve`: no cooler with fuel is overheating; otherwise
    /// compare the ratio against the 6:1 target.
    pub fn resolve(self) -> Equilibrium {
        if self.cooling_points == 0 {
            return if self.heat_points > 0 {
                Equilibrium::Overheating
            } else {
                Equilibrium::Balanced
            };
        }
        let ratio = f64::from(self.heat_points) / f64::from(self.cooling_points);
        let target = f64::from(TARGET_RATIO);
        if ratio > target {
            Equilibrium::Overheating
        } else if ratio < target {
            Equilibrium::Overcooling
        } else {
            Equilibrium::Balanced
        }
    }
}

// ---------------------------------------------------------------------------
// Heat level (content/multiblock/IHeat.java, CReactorHeat.java)
// ---------------------------------------------------------------------------

/// `IHeat.HeatLevel`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatLevel {
    None,
    Safety,
    Caution,
    Warning,
    Danger,
}

/// The danger threshold for a reactor size (`CReactorHeat`'s defaults).
pub fn danger_threshold(reactor_size: i32) -> i32 {
    match reactor_size {
        7 => 1024,
        9 => 4096,
        _ => 256,
    }
}

impl HeatLevel {
    /// `IHeat.HeatLevel.of`.
    pub fn of(heat: i32, reactor_size: i32) -> Self {
        if heat < 0 {
            return Self::None;
        }
        let heat = heat.abs();
        let danger = danger_threshold(reactor_size);
        let caution = (danger as f64 * 0.75) as i32;
        let warning = (danger as f64 * 0.90) as i32;
        if heat > 0 && heat < caution {
            Self::Safety
        } else if heat >= caution && heat < warning {
            Self::Caution
        } else if heat >= warning && heat <= danger {
            Self::Warning
        } else if heat > danger {
            Self::Danger
        } else {
            Self::None
        }
    }

    /// `IHeat.HeatLevel.isNotDanger`.
    pub fn is_not_danger(heat: i32, reactor_size: i32) -> bool {
        Self::of(heat, reactor_size) != Self::Danger
    }
}

// ---------------------------------------------------------------------------
// Pattern grid (reactorLogic/DefaultHeatCalculator.java)
// ---------------------------------------------------------------------------

/// `DefaultHeatCalculator.FORMATTED_PATTERN`: 9 rows of the blueprint's 57
/// slots, 99 for no slot.
pub const FORMATTED_PATTERN: [[i32; 9]; 9] = [
    [99, 99, 99, 0, 1, 2, 99, 99, 99],
    [99, 99, 3, 4, 5, 6, 7, 99, 99],
    [99, 8, 9, 10, 11, 12, 13, 14, 99],
    [15, 16, 17, 18, 19, 20, 21, 22, 23],
    [24, 25, 26, 27, 28, 29, 30, 31, 32],
    [33, 34, 35, 36, 37, 38, 39, 40, 41],
    [99, 42, 43, 44, 45, 46, 47, 48, 99],
    [99, 99, 49, 50, 51, 52, 53, 99, 99],
    [99, 99, 99, 54, 55, 56, 99, 99, 99],
];

/// How many blueprint slots there are (`ReactorBluePrintItem.getItemStorage`).
pub const PATTERN_SLOTS: usize = 57;

/// `DefaultHeatCalculator.buildNeighborsBySlot`: each slot's orthogonal
/// neighbours in [`FORMATTED_PATTERN`].
pub fn neighbors_by_slot() -> Vec<Vec<usize>> {
    let mut result = vec![Vec::new(); PATTERN_SLOTS];
    for (row, line) in FORMATTED_PATTERN.iter().enumerate() {
        for (col, slot) in line.iter().enumerate() {
            if *slot == 99 {
                continue;
            }
            let mut neighbours = Vec::new();
            for (dr, dc) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
                let (nr, nc) = (row as i32 + dr, col as i32 + dc);
                if nr < 0 || nr >= 9 || nc < 0 || nc >= 9 {
                    continue;
                }
                let neighbour = FORMATTED_PATTERN[nr as usize][nc as usize];
                if neighbour != 99 {
                    neighbours.push(neighbour as usize);
                }
            }
            result[*slot as usize] = neighbours;
        }
    }
    result
}

/// One slot of a configured blueprint: the rod there, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PatternRod {
    pub item: String,
}

/// `DefaultHeatCalculator.computeHeat`.
///
/// `pattern` is the blueprint's 57 slots, `available_items` the rods held by
/// the reactor's inputs (count per item id), and `over_heat` the malus
/// accumulated by the overheat controller.
pub fn compute_heat(
    pattern: &[Option<PatternRod>],
    available_items: &BTreeMap<String, i32>,
    over_heat: f64,
) -> f64 {
    let neighbours = neighbors_by_slot();
    let mut available = available_items.clone();
    let mut actual: BTreeMap<usize, &PatternRod> = BTreeMap::new();

    for (slot, stack) in pattern.iter().enumerate() {
        let Some(stack) = stack else { continue };
        let count = available.get_mut(&stack.item);
        match count {
            Some(count) if *count > 0 => {
                *count -= 1;
                actual.insert(slot, stack);
            }
            _ => {}
        }
    }

    let mut heat = 0.0;
    for (slot, stack) in &actual {
        let rod = rod_for_item(&stack.item);
        if !is_rod(rod) || rod.kind == RodKind::None {
            continue;
        }
        heat += f64::from(rod.base_heat);
        for neighbour_slot in &neighbours[*slot] {
            let Some(neighbour) = actual.get(neighbour_slot) else {
                continue;
            };
            let neighbour_rod = rod_for_item(&neighbour.item);
            if !is_rod(neighbour_rod) {
                continue;
            }
            if is_fuel(rod) && is_fuel(neighbour_rod) {
                heat += f64::from(rod.proximity_heat);
            } else if is_cooled(rod) && is_fuel(neighbour_rod) {
                heat += f64::from(neighbour_rod.base_heat) * f64::from(rod.proximity_heat);
            }
        }
    }
    (heat + over_heat).max(0.0)
}

// ---------------------------------------------------------------------------
// Overheat controller (reactorLogic/DefaultOverheatController.java)
// ---------------------------------------------------------------------------

/// `DefaultOverheatController`: a malus that grows while the pattern
/// overheats or the coolant is missing or too hot.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OverheatController {
    timer: i32,
    limiter: i32,
    over_heat: f64,
}

/// What the reactor holds of one fluid type, for the malus decision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FluidFacts {
    pub amount: i32,
    /// `ReactorFluidType.maxHeat`.
    pub max_heat: i32,
    /// `ReactorFluidType.efficiency`.
    pub efficiency: i32,
}

impl OverheatController {
    pub fn new() -> Self {
        Self {
            timer: 0,
            limiter: 30,
            over_heat: 0.0,
        }
    }

    /// `DefaultOverheatController.updateState`.
    pub fn update_state(
        &mut self,
        heat_balance: HeatBalance,
        current_heat: i32,
        fluid: Option<FluidFacts>,
    ) {
        let fluid_amount = fluid.map_or(0, |f| f.amount);
        let fluid_efficiency = fluid.map_or(-1, |f| f.efficiency);
        let exceeds_fluid_max_heat = fluid.is_some_and(|f| current_heat.abs() > f.max_heat);

        let rod_malus = heat_balance.resolve() == Equilibrium::Overheating;
        let fluid_malus =
            fluid_efficiency == -1 || fluid_amount < fluid_efficiency || exceeds_fluid_max_heat;

        let malus_points = i32::from(rod_malus) + i32::from(fluid_malus);

        if malus_points > 0 {
            self.timer += 1;
            if self.timer >= self.limiter {
                self.over_heat += f64::from(malus_points);
                self.timer = 0;
                self.limiter = (self.limiter - malus_points).max(2);
            }
        } else {
            self.timer = 0;
            self.limiter = 30;
            if self.over_heat > 0.0 {
                self.over_heat -= 2.0;
            } else {
                self.over_heat = 0.0;
            }
        }
    }

    /// `DefaultOverheatController.getOverHeat`.
    pub fn over_heat(&self) -> f64 {
        self.over_heat
    }

    /// `DefaultOverheatController.getLiquidTimer`, the fixed 3600.
    pub fn liquid_timer(&self) -> i32 {
        3600
    }

    /// The malus state as saved: `(timer, limiter, over_heat)`.
    pub fn saved(&self) -> (i32, i32, f64) {
        (self.timer, self.limiter, self.over_heat)
    }

    /// Restore the malus state from a save.
    pub fn restore(&mut self, timer: i32, limiter: i32, over_heat: f64) {
        self.timer = timer;
        self.limiter = limiter.max(2);
        self.over_heat = over_heat;
    }
}

// ---------------------------------------------------------------------------
// Fluid consumption (service/FluidConsumptionRateCalculator.java)
// ---------------------------------------------------------------------------

/// The coolant drawn per tick, in millibuckets, kept as a fractional buffer.
///
/// `amount_per_cycle` is the fluid type's efficiency divided by the reactor
/// size's liquid divisor; the buffer accumulates it and whole units are
/// extracted as they come due.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FluidConsumption {
    buffer: f64,
}

impl FluidConsumption {
    /// `FluidConsumptionRateCalculator.tick`: returns the new buffer and how
    /// much to extract this tick.
    ///
    /// `fluid_amount` is what the first loaded input holds, `efficiency` its
    /// type's efficiency, and `liquid_timer` the heat service's 3600.
    pub fn tick(
        &mut self,
        fluid_amount: i32,
        efficiency: i32,
        reactor_size: i32,
        liquid_timer: i32,
    ) -> i32 {
        if fluid_amount <= 1 {
            return 0;
        }
        let mut amount_per_cycle = f64::from(efficiency);
        let timer = f64::from(liquid_timer);
        match reactor_size {
            5 => amount_per_cycle /= timer / 40.0,
            7 => amount_per_cycle /= timer / 147.0,
            9 => amount_per_cycle /= timer / 360.0,
            _ => {}
        }
        self.buffer += amount_per_cycle;
        if self.buffer >= 1.0 {
            let to_extract = self.buffer.floor() as i32;
            self.buffer -= f64::from(to_extract);
            return to_extract;
        }
        0
    }

    /// The buffer as saved.
    pub fn buffer(&self) -> f64 {
        self.buffer
    }

    /// Restore a saved buffer.
    pub fn set_buffer(&mut self, buffer: f64) {
        self.buffer = buffer;
    }
}

// ---------------------------------------------------------------------------
// Meltdown countdown (service/ReactorMeltdownMonitor.java)
// ---------------------------------------------------------------------------

/// Ticks of continuous danger before the reactor explodes.
pub const EXPLOSION_THRESHOLD_TICKS: i32 = 300;
/// Last seconds of the countdown shown as the flashing "meltdown in" message.
pub const CRITICAL_WINDOW_SECONDS: i32 = 10;

/// `IReactorMeltdownMonitor.MeltdownState`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeltdownState {
    #[default]
    None,
    Critical,
    Explode,
}

/// What the countdown says to show this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MeltdownNotice {
    /// Nothing.
    #[default]
    None,
    /// `notification.reactor.overheating`, every 20 ticks above the critical window.
    Overheating,
    /// `notification.reactor.meltdown_in` with the seconds left, flashing.
    MeltdownIn { seconds: i32, white: bool },
    /// `notification.reactor.stabilized`, the tick danger ends after a countdown.
    Stabilized,
    /// `notification.reactor.critical_failure` title.
    CriticalFailure,
}

/// `ReactorMeltdownMonitor`: the 300-tick danger countdown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeltdownMonitor {
    explosion_count_down: i32,
}

impl MeltdownMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// `ReactorMeltdownMonitor.tick`, without the notifications. Returns the
    /// state and what to announce.
    pub fn tick(&mut self, is_danger: bool, game_time: i64) -> (MeltdownState, MeltdownNotice) {
        if !is_danger {
            let was_counting = self.explosion_count_down > 0;
            self.explosion_count_down = 0;
            return (
                MeltdownState::None,
                if was_counting {
                    MeltdownNotice::Stabilized
                } else {
                    MeltdownNotice::None
                },
            );
        }

        self.explosion_count_down += 1;
        let seconds_left = (EXPLOSION_THRESHOLD_TICKS - self.explosion_count_down) / 20;

        let notice = if seconds_left <= CRITICAL_WINDOW_SECONDS && seconds_left > 0 {
            MeltdownNotice::MeltdownIn {
                seconds: seconds_left,
                white: (game_time / 5) % 2 == 0,
            }
        } else if seconds_left > CRITICAL_WINDOW_SECONDS && self.explosion_count_down % 20 == 0 {
            MeltdownNotice::Overheating
        } else {
            MeltdownNotice::None
        };

        if self.explosion_count_down >= EXPLOSION_THRESHOLD_TICKS {
            (MeltdownState::Explode, MeltdownNotice::CriticalFailure)
        } else {
            (MeltdownState::Critical, notice)
        }
    }

    /// The count so far, as saved.
    pub fn count_down(&self) -> i32 {
        self.explosion_count_down
    }

    /// Restore a saved count.
    pub fn set_count_down(&mut self, ticks: i32) {
        self.explosion_count_down = ticks;
    }
}

/// `ReactorMeltdownExecutor.computeExplosionSize`.
pub fn explosion_size(reactor_size: i32, count_fuel_rod: i32) -> f32 {
    let structure_factor = reactor_size as f32 / 5.0;
    let fuel_impact = (count_fuel_rod.max(0) as f32).sqrt() * 0.3;
    (1.5 + fuel_impact * structure_factor).clamp(1.0, 10.0)
}

// ---------------------------------------------------------------------------
// Output rotation (manager/ReactorOutputManager.java)
// ---------------------------------------------------------------------------

/// The RPM divider between reactor heat and output speed.
pub const RPM_DIVIDER: i32 = 32;

/// `ReactorOutputManager.rotateOutputs`: how fast each output turns.
/// Returns one RPM per output, in tracked order.
pub fn output_speeds(outputs: usize, assembled: bool, rotation: i32) -> Vec<i32> {
    if outputs == 0 {
        return Vec::new();
    }
    let total_rpm = rotation / RPM_DIVIDER;
    let remaining = total_rpm % outputs as i32;
    (0..outputs)
        .map(|i| {
            let divided = total_rpm / outputs as i32 + i32::from((i as i32) < remaining);
            if assembled { divided.max(0) } else { 0 }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Rod consumption (controller/consumable/*)
// ---------------------------------------------------------------------------

/// `ItemConsumable.computeTimer`: the lifetime of one rod unit shared by the
/// whole pattern count.
pub fn consumable_timer(rod: &RodStats, count: i32) -> i32 {
    let base = rod.timer.max(1);
    (base / count.max(1)).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rods(items: &[(usize, &str)]) -> Vec<Option<PatternRod>> {
        let mut pattern = vec![None; PATTERN_SLOTS];
        for (slot, item) in items {
            pattern[*slot] = Some(PatternRod {
                item: (*item).to_owned(),
            });
        }
        pattern
    }

    #[test]
    fn every_pattern_slot_has_its_orthogonal_neighbours() {
        let neighbours = neighbors_by_slot();
        assert_eq!(neighbours.len(), PATTERN_SLOTS);
        // Slot 0 is the top of the 3-wide first row: it touches slot 4 below
        // and slot 1 to its right.
        assert_eq!(neighbours[0], vec![4, 1]);
        // Slot 1 is row 0 column 4: the row below it (row 1, column 4) is slot 5,
        // then its row neighbours to the right (2) and left (0), in the
        // source's offset order down, up, right, left.
        assert_eq!(neighbours[1], vec![5, 2, 0]);
        // The centre slot 28 is surrounded by 19, 37, 27, 29.
        assert_eq!(neighbours[28], vec![37, 19, 29, 27]);
        // Slot 56 is the bottom-right of the last row: 52 above and 55 left.
        assert_eq!(neighbours[56], vec![52, 55]);
    }

    #[test]
    fn the_pattern_grid_holds_each_slot_once() {
        let mut seen: Vec<i32> = FORMATTED_PATTERN
            .iter()
            .flatten()
            .copied()
            .filter(|slot| *slot != 99)
            .collect();
        seen.sort_unstable();
        assert_eq!(seen, (0..PATTERN_SLOTS as i32).collect::<Vec<_>>());
    }

    #[test]
    fn two_adjacent_uranium_rods_add_both_proximities() {
        // Slot 0 and 1 are adjacent; each counts the other, so 64+32 twice.
        let pattern = rods(&[(0, URANIUM_ROD.item), (1, URANIUM_ROD.item)]);
        let available = BTreeMap::from([(URANIUM_ROD.item.to_owned(), 2)]);
        assert_eq!(compute_heat(&pattern, &available, 0.0), 192.0);
    }

    #[test]
    fn a_graphite_rod_cooled_beside_fuel_adds_fuel_base_times_its_proximity() {
        // Graphite at slot 0 (base -32), uranium at slot 1: graphite sees uranium
        // (cooler+fuel: 64 * -0.25 = -16); uranium sees graphite (fuel+cooler: no rule).
        let pattern = rods(&[(0, GRAPHITE_ROD.item), (1, URANIUM_ROD.item)]);
        let available = BTreeMap::from([
            (GRAPHITE_ROD.item.to_owned(), 1),
            (URANIUM_ROD.item.to_owned(), 1),
        ]);
        assert_eq!(compute_heat(&pattern, &available, 0.0), 16.0); // (-32 - 16 + 64).max(0)
    }

    #[test]
    fn rods_are_limited_by_what_the_inputs_hold_in_slot_order() {
        // Three uranium slots in the pattern, only one rod available: the first
        // slot (0) is the one counted.
        let pattern = rods(&[
            (0, URANIUM_ROD.item),
            (1, URANIUM_ROD.item),
            (2, URANIUM_ROD.item),
        ]);
        let available = BTreeMap::from([(URANIUM_ROD.item.to_owned(), 1)]);
        assert_eq!(compute_heat(&pattern, &available, 0.0), 64.0);
    }

    #[test]
    fn over_heat_is_added_and_the_total_never_goes_negative() {
        let pattern = rods(&[(0, GRAPHITE_ROD.item)]);
        let available = BTreeMap::from([(GRAPHITE_ROD.item.to_owned(), 1)]);
        // A lone graphite rod's -32 is floored to 0 with no malus.
        assert_eq!(compute_heat(&pattern, &available, 0.0), 0.0);
        // With a malus the total is still floored, as upstream's Math.max(0, ...).
        assert_eq!(compute_heat(&pattern, &available, 40.5), 8.5);
        // A lone uranium rod's 64 plus the malus is above the floor.
        let pattern = rods(&[(0, URANIUM_ROD.item)]);
        let available = BTreeMap::from([(URANIUM_ROD.item.to_owned(), 1)]);
        assert_eq!(compute_heat(&pattern, &available, 7.5), 71.5);
    }

    #[test]
    fn the_heat_balance_compares_against_six_to_one() {
        assert_eq!(HeatBalance::new(6, 1).resolve(), Equilibrium::Balanced);
        assert_eq!(HeatBalance::new(7, 1).resolve(), Equilibrium::Overheating);
        assert_eq!(HeatBalance::new(5, 1).resolve(), Equilibrium::Overcooling);
        // No cooler: fuel overheats, nothing is balanced.
        assert_eq!(HeatBalance::new(0, 0).resolve(), Equilibrium::Balanced);
        assert_eq!(HeatBalance::new(3, 0).resolve(), Equilibrium::Overheating);
    }

    #[test]
    fn heat_levels_follow_the_tier_thresholds() {
        // 5x5: danger 256, caution 192, warning 230 (230.4 truncated).
        assert_eq!(HeatLevel::of(-1, 5), HeatLevel::None);
        assert_eq!(HeatLevel::of(0, 5), HeatLevel::None);
        assert_eq!(HeatLevel::of(1, 5), HeatLevel::Safety);
        assert_eq!(HeatLevel::of(191, 5), HeatLevel::Safety);
        assert_eq!(HeatLevel::of(192, 5), HeatLevel::Caution);
        assert_eq!(HeatLevel::of(229, 5), HeatLevel::Caution);
        assert_eq!(HeatLevel::of(230, 5), HeatLevel::Warning);
        assert_eq!(HeatLevel::of(256, 5), HeatLevel::Warning);
        assert_eq!(HeatLevel::of(257, 5), HeatLevel::Danger);
        // 7x7 and 9x9 raise the danger line.
        assert_eq!(HeatLevel::of(257, 7), HeatLevel::Safety);
        assert_eq!(HeatLevel::of(4097, 9), HeatLevel::Danger);
        assert!(HeatLevel::is_not_danger(256, 5));
        assert!(!HeatLevel::is_not_danger(257, 5));
    }

    #[test]
    fn the_overheat_controller_accelerates_while_malused() {
        let mut c = OverheatController::new();
        let bad = HeatBalance::new(12, 1);
        let fluid = FluidFacts {
            amount: 1000,
            max_heat: 2048,
            efficiency: 1000,
        };
        // 30 ticks of malus add one point, and the limiter shrinks by one.
        for _ in 0..30 {
            c.update_state(bad, 0, Some(fluid));
        }
        assert_eq!(c.over_heat(), 1.0);
        // A good tick decays two points, but the source checks the value
        // before subtracting, so the one point can go one below zero for a tick.
        let good = HeatBalance::new(1, 1);
        c.update_state(good, 0, Some(fluid));
        assert_eq!(c.over_heat(), -1.0);
        c.update_state(good, 0, Some(fluid));
        assert_eq!(c.over_heat(), 0.0);
        // Missing fluid is a malus too.
        let mut c = OverheatController::new();
        for _ in 0..30 {
            c.update_state(HeatBalance::new(0, 0), 0, None);
        }
        assert_eq!(c.over_heat(), 1.0);
    }

    #[test]
    fn the_overheat_state_round_trips() {
        let mut c = OverheatController::new();
        for _ in 0..35 {
            c.update_state(HeatBalance::new(12, 1), 0, None);
        }
        let saved = c.saved();
        let mut back = OverheatController::new();
        back.restore(saved.0, saved.1, saved.2);
        assert_eq!(back, c);
        // A restored limiter never drops below two.
        back.restore(0, 0, 0.0);
        assert_eq!(back.saved().1, 2);
    }

    #[test]
    fn fluid_consumption_scales_by_reactor_size() {
        // Water efficiency 1000, liquid timer 3600.
        // Efficiency 900: 10 mB a tick at size 5 (900 / 90), 90 at size 9 (900 / 10).
        let mut small = FluidConsumption::default();
        let mut total = 0;
        for _ in 0..90 {
            total += small.tick(10_000, 900, 5, 3600);
        }
        assert_eq!(total, 900);
        let mut large = FluidConsumption::default();
        let mut total = 0;
        for _ in 0..10 {
            total += large.tick(10_000, 900, 9, 3600);
        }
        assert_eq!(total, 900);
        // The 7x7 divisor is 3600/147, so 900 / (3600/147) = 36.75 a tick:
        // 147 ticks give 5402, the floors of the running buffer.
        let mut medium = FluidConsumption::default();
        let mut total = 0;
        for _ in 0..147 {
            total += medium.tick(10_000, 900, 7, 3600);
        }
        assert_eq!(total, 5402);
        // A fluid with almost none left draws nothing.
        assert_eq!(FluidConsumption::default().tick(1, 1000, 5, 3600), 0);
    }

    #[test]
    fn the_meltdown_counts_300_danger_ticks() {
        let mut m = MeltdownMonitor::new();
        let mut last = MeltdownState::None;
        for tick in 0..299 {
            let (state, _) = m.tick(true, tick);
            last = state;
        }
        assert_eq!(last, MeltdownState::Critical);
        let (state, notice) = m.tick(true, 299);
        assert_eq!(state, MeltdownState::Explode);
        assert_eq!(notice, MeltdownNotice::CriticalFailure);
        // Danger ending resets the count and says so once.
        let mut m = MeltdownMonitor::new();
        for _ in 0..50 {
            m.tick(true, 0);
        }
        assert_eq!(
            m.tick(false, 0),
            (MeltdownState::None, MeltdownNotice::Stabilized)
        );
        assert_eq!(
            m.tick(false, 0),
            (MeltdownState::None, MeltdownNotice::None)
        );
        assert_eq!(m.count_down(), 0);
    }

    #[test]
    fn the_meltdown_flashes_in_the_last_ten_seconds() {
        let mut m = MeltdownMonitor::new();
        // 300 - count = 200 -> 10 seconds left at count 100.
        for _ in 0..100 {
            m.tick(true, 0);
        }
        let (_, notice) = m.tick(true, 0);
        assert_eq!(
            notice,
            MeltdownNotice::MeltdownIn {
                seconds: 9,
                white: true
            }
        );
        let (_, notice) = m.tick(true, 5);
        assert_eq!(
            notice,
            MeltdownNotice::MeltdownIn {
                seconds: 9,
                white: false
            }
        );
        // Above the critical window, the overheating notice comes every 20 ticks.
        let mut m = MeltdownMonitor::new();
        let mut notices = 0;
        for _ in 0..100 {
            if m.tick(true, 0).1 == MeltdownNotice::Overheating {
                notices += 1;
            }
        }
        assert_eq!(notices, 4);
    }

    #[test]
    fn the_explosion_grows_with_size_and_fuel_but_is_clamped() {
        assert_eq!(explosion_size(5, 0), 1.5);
        assert!(explosion_size(9, 40) > explosion_size(9, 10));
        assert!(explosion_size(7, 10) > explosion_size(5, 10));
        assert_eq!(explosion_size(9, 100_000), 10.0);
    }

    #[test]
    fn output_speed_is_split_evenly_with_the_remainder_first() {
        assert_eq!(output_speeds(0, true, 100), Vec::<i32>::new());
        // 100/32 = 3 RPM over 2 outputs: 2 and 1.
        assert_eq!(output_speeds(2, true, 100), vec![2, 1]);
        // 3 outputs of 3: 1 each.
        assert_eq!(output_speeds(3, true, 96), vec![1, 1, 1]);
        // Disassembled stops them, and negative heat never reverses.
        assert_eq!(output_speeds(2, false, 100), vec![0, 0]);
        assert_eq!(output_speeds(2, true, -100), vec![0, 0]);
    }

    #[test]
    fn rod_timers_share_the_lifetime_across_the_pattern_count() {
        assert_eq!(consumable_timer(&URANIUM_ROD, 1), 3600);
        assert_eq!(consumable_timer(&URANIUM_ROD, 2), 1800);
        assert_eq!(consumable_timer(&URANIUM_ROD, 0), 3600);
        assert_eq!(consumable_timer(&FALLBACK_ROD, 1), 1);
    }

    #[test]
    fn rods_are_resolved_by_item_id_with_a_fallback() {
        assert_eq!(rod_for_item("createnuclear:uranium_rod"), &URANIUM_ROD);
        assert_eq!(rod_for_item("createnuclear:graphite_rod"), &GRAPHITE_ROD);
        assert_eq!(rod_for_item("minecraft:dirt"), &FALLBACK_ROD);
        assert!(is_fuel(&URANIUM_ROD));
        assert!(is_fuel(&THORIUM_ROD));
        assert!(is_cooled(&GRAPHITE_ROD));
        assert!(!is_rod(&FALLBACK_ROD));
    }
}
