//! The Tesla Coil over a belt or depot (`TeslaCoilBeltCallbacks`, `TeslaCoilBlockEntity`): facing
//! up, two above it, the coil fills items that hold FE and works charging recipes.

use crate::figures::{self, styled, translate};
use mod_api::{BlockUpdateFlags, Compound, HostBlockStates, LevelRef, ServerHost, Tag, Text};
use std::cell::RefCell;
use std::collections::HashMap;

pub const BLOCK: &str = "createaddition:tesla_coil";
/// `tesla_coil_charge_rate`: the FE/t it charges an item with.
#[cfg(not(test))]
const CHARGE_RATE: u64 = 5_000;
/// `tesla_coil_recipe_charge_rate`: the most FE/t a recipe takes.
const RECIPE_RATE: u64 = 2_000;
/// `tesla_coil_hurt_energy_required`: what it must hold to spark on a redstone signal.
const SPARK_FE: u64 = 1_000;
/// How long it sparks after it last worked.
const SPARK_TICKS: u32 = 10;
/// The ticks left of the recipe under it, in its client data; -1 while it has no FE to charge
/// with.
pub const TIME: &str = "GoggleTime";

/// What a coil is charging.
#[derive(Debug, Clone, PartialEq)]
pub struct Charge<I> {
    item: Option<I>,
    /// The FE put into it so far.
    pub done: u64,
    /// What a recipe takes in all, and a tick (`max_charge_rate`).
    cost: u64,
    rate: u64,
    /// The FE of the last ticks, up to twenty.
    history: Vec<u64>,
    next: usize,
    sparks: u32,
}

impl<I> Default for Charge<I> {
    fn default() -> Self {
        Self { item: None, done: 0, cost: 0, rate: 0, history: Vec::new(), next: 0, sparks: 0 }
    }
}

impl<I: PartialEq> Charge<I> {
    /// Starts over for another item; the same one goes on.
    pub fn take_up(&mut self, item: I, cost: u64, rate: u64) {
        if self.item.as_ref() != Some(&item) {
            *self = Self { item: Some(item), sparks: self.sparks, ..Self::default() };
        }
        (self.cost, self.rate) = (cost, rate);
    }

    /// The FE it asks for this tick (`chargeRecipe`).
    pub fn wants(&self) -> u64 {
        RECIPE_RATE.min(self.cost.saturating_sub(self.done)).min(self.rate)
    }

    /// Puts `fe` in: true when that finished the recipe, and it starts on the next item.
    pub fn put(&mut self, fe: u64) -> bool {
        if self.history.len() < 20 {
            self.history.push(fe);
        } else {
            self.history[self.next] = fe;
        }
        self.next = (self.next + 1) % 20;
        self.done += fe;
        if fe > 0 {
            self.sparks = SPARK_TICKS;
        }
        let finished = self.done >= self.cost;
        if finished {
            self.done = 0;
        }
        finished
    }

    /// `onObserved`: the ticks left at the last ticks' mean rate, -1 at none, 0 with no recipe.
    pub fn time_left(&self) -> i64 {
        if self.item.is_none() || self.history.is_empty() {
            return 0;
        }
        match self.history.iter().sum::<u64>() / self.history.len() as u64 {
            0 => -1,
            mean => (self.cost.saturating_sub(self.done) / mean) as i64,
        }
    }
}

type Coils = HashMap<(String, [i32; 3]), Charge<mod_api::ItemStack>>;

thread_local! {
    static COILS: RefCell<Coils> = RefCell::new(HashMap::new());
}

pub fn forget() {
    COILS.with_borrow_mut(HashMap::clear);
}

pub fn removed(dim: &str, pos: [i32; 3]) {
    COILS.with_borrow_mut(|c| c.remove(&(dim.to_owned(), pos)));
}

pub fn time_left(dim: &str, pos: [i32; 3]) -> i64 {
    COILS.with_borrow(|c| c.get(&(dim.to_owned(), pos)).map_or(0, Charge::time_left))
}

/// One tick of a coil holding `stored` FE: it sparks (`powered`) while it works, and on a redstone
/// signal.
pub fn tick(host: &mut dyn ServerHost, level: LevelRef, dim: &str, pos: [i32; 3], stored: u64) {
    let signal = stored >= SPARK_FE && level.has_neighbor_signal(host, pos);
    let sparks = COILS.with_borrow_mut(|coils| {
        let key = (dim.to_owned(), pos);
        if signal {
            coils.entry(key.clone()).or_default().sparks = SPARK_TICKS;
        }
        let coil = coils.get_mut(&key)?;
        let on = coil.sparks > 0;
        coil.sparks = coil.sparks.saturating_sub(1);
        Some(on)
    });
    let value = if sparks == Some(true) { "true" } else { "false" };
    let next = level.block_state(&*host, pos).and_then(|state| {
        let facts = host.block_states();
        let shown = state.property(&facts, "powered").ok().flatten()?;
        (shown != value).then(|| state.with(&facts, "powered", value).ok()).flatten()
    });
    if let Some(next) = next {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, next, flags);
    }
}

/// `addToGoggleTooltip`: nothing in a recipe's last second.
pub fn goggle_lines(data: &Compound) -> Vec<(u8, Text)> {
    let left = match data.get(&TIME.into()) {
        Some(Tag::Long(t)) => *t,
        _ => 0,
    };
    let time = match left {
        -1 => "∞".to_owned(),
        t if t > 20 => figures::time(t),
        _ => return Vec::new(),
    };
    vec![
        (0, translate("createaddition.tooltip.charging.info")),
        (
            1,
            Text::literal("")
                .append(styled(translate("createaddition.tooltip.charging.time_remaining"), "gray"))
                .append(styled(Text::literal(format!(" {time}")), "aqua")),
        ),
    ]
}

#[cfg(not(test))]
pub fn register() {
    use create::api::{goggles, processing};
    if let Err(e) = processing::register_belt_processing(BLOCK, process) {
        log::error!("the Tesla Coil's belt processing was refused: {e}");
    }
    if let Err(e) = goggles::register_goggle_tooltip(BLOCK, |q, lines| {
        let own = goggle_lines(q.data);
        lines.extend(own.into_iter().map(|(i, text)| goggles::for_goggles(text, i)));
        !lines.is_empty()
    }) {
        log::error!("the Tesla Coil's goggle lines were refused: {e}");
    }
}

/// `onItemReceived` and `whenItemHeld`.
#[cfg(not(test))]
fn process(
    q: &mut create::api::processing::ProcessingQuery<'_>,
) -> create::api::processing::Process {
    use create::api::processing::Process;
    use mod_api::{Direction, SoundSource};

    let (level, pos, item) = (q.level(), q.block_pos(), q.item().clone());
    let facing = level
        .block_state(q.host(), pos)
        .and_then(|state| crate::connector::facing_of(q.host(), state));
    let Some(dim) = level.dimension().id(q.host()).map(str::to_owned) else {
        return Process::Pass;
    };
    if facing != Some(Direction::Up) {
        return Process::Pass;
    }
    if !q.locked() {
        return Process::Hold;
    }
    let key = (dim.clone(), pos);
    let stored = crate::with_grid(&dim, |g| g.nodes.get(&pos).map_or(0, |n| n.stored_fe));
    let host = q.host_mut();

    if stored >= u64::from(item.count())
        && let Some((moved, charged)) = fill(host, item.clone(), stored.min(CHARGE_RATE))
    {
        crate::with_grid(&dim, |g| g.consume(pos, moved));
        COILS.with_borrow_mut(|c| c.entry(key).or_default().sparks = SPARK_TICKS);
        // The belt's stack can't be changed in place: it goes back charged, and is asked about
        // again as held.
        return Process::convert(None, vec![charged]);
    }

    let recipe = item.item().id(&*host).and_then(crate::lookup_charging);
    let Some(recipe) = recipe else {
        COILS.with_borrow_mut(|c| c.remove(&key));
        return Process::Pass;
    };
    let Some(one) = item.clone().split(1).taken else {
        return Process::Pass;
    };
    let wants = COILS.with_borrow_mut(|coils| {
        let coil = coils.entry(key.clone()).or_default();
        coil.take_up(one, recipe.energy_fe, recipe.max_rate);
        coil.wants()
    });
    let fe = crate::with_grid(&dim, |g| g.consume(pos, wants));
    let finished = COILS.with_borrow_mut(|c| c.entry(key).or_default().put(fe));
    if !finished {
        return Process::Hold;
    }
    let at = crate::center(pos);
    let zap = "createaddition:little_zap";
    let _ = level.play_sound(host, zap, at, SoundSource::Blocks, 0.1, 1.0, None);
    Process::convert(item.shrink(1), vec![recipe.output])
}

/// Up to `most` FE put into an item that holds FE: how much, and the item. None when it isn't
/// one, or is full.
#[cfg(not(test))]
fn fill(
    host: &mut dyn ServerHost,
    stack: mod_api::ItemStack,
    most: u64,
) -> Option<(u64, mod_api::ItemStack)> {
    use mod_api::{EnergyHandler as _, HostTransaction as _, ITEM_ENERGY};
    let most = u32::try_from(most).unwrap_or(u32::MAX);
    let (moved, filled) = host
        .scratch_stack(stack, |host, tx, place| {
            let store = place.capability(host, &ITEM_ENERGY).ok_or(())?;
            let moved = store.insert(host, tx, most).map_err(|_| ())?;
            if moved > 0 { Ok(moved) } else { Err(()) }
        })
        .ok()?;
    Some((u64::from(moved), filled?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recipe_takes_its_fe_at_the_slowest_of_its_rates() {
        let mut coil = Charge::default();
        coil.take_up("book", 1_000, 360);
        assert_eq!(coil.wants(), 360);
        assert!(!coil.put(360) && !coil.put(360));
        assert_eq!(coil.wants(), 280, "only what is missing");
        assert!(coil.put(280));
        assert_eq!((coil.done, coil.wants()), (0, 360), "the next one of the stack");
        coil.take_up("ingot", 90_000, 1_000_000);
        assert_eq!(coil.wants(), 2_000);
    }

    #[test]
    fn another_item_starts_over_and_the_same_goes_on() {
        let mut coil = Charge::default();
        coil.take_up("book", 1_000, 100);
        coil.put(100);
        coil.take_up("book", 1_000, 100);
        assert_eq!(coil.done, 100);
        coil.take_up("rod", 1_000, 100);
        assert_eq!((coil.done, coil.time_left()), (0, 0));
    }

    #[test]
    fn the_time_left_follows_the_last_twenty_ticks() {
        let mut coil = Charge::default();
        assert_eq!(coil.time_left(), 0);
        coil.take_up("book", 100_000, 200);
        coil.put(0);
        assert_eq!(coil.time_left(), -1, "no FE");
        for _ in 0..20 {
            coil.put(200);
        }
        assert_eq!(coil.time_left(), (100_000 - 4_000) / 200);
    }

    #[test]
    fn goggles_show_the_time_left_but_not_the_last_second() {
        let lines = |t| goggle_lines(&Compound::from([(TIME.into(), Tag::Long(t))]));
        assert!(lines(0).is_empty() && lines(20).is_empty());
        assert!(goggle_lines(&Compound::new()).is_empty());
        assert!(format!("{:?}", lines(-1)[1].1).contains('∞'));
        assert!(format!("{:?}", lines(400)[1].1).contains("20s"));
    }
}
