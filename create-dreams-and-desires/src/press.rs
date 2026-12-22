//! The hydraulic press (`HydraulicPressBE`): Create's press with a tank. It works
//! `dndesires:hydraulic_compacting` recipes in a basin two below it, and `create:pressing` on whole
//! stacks on the belt or depot two below it or lying under it. Each stroke takes a bucket of any
//! fluid that isn't lighter than air. It needs medium speed.

use crate::basin::{self, Found};
use crate::create_kinetics::{self, parse_direction, state_facing};
use crate::gauge::{self, Tank};
use crate::leftover;
use mod_api::{
    BlockEntityOnLoadEvent, BlockEntityPart, BlockEntityRef, BlockEntitySideScope,
    BlockEntitySubmitEvent, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart,
    CanSurviveEvent, ClientHost, Compound, Direction, EntityRef, FLUIDS, FluidBoxOptions, FluidKey,
    FluidResource, FluidStack, HostSide, HostTransaction, Identifier, InteractionResult, ItemKey,
    ItemStack, LevelRef, LevelSide, ModFluidTanks, Overanswered, Registrar, ReloadContext,
    ResourceHandler, ServerHost, SoundSource, Tag, TagKey, TransactionContext, TransactionError,
    UseItemOnEvent, fluid_util,
};
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::ControlFlow;

pub const HYDRAULIC_PRESS: &str = "dndesires:hydraulic_press";
pub const COMPACTING: &str = "dndesires:hydraulic_compacting";
const PRESSING: &str = "create:pressing";

/// The tank's size, and what a stroke takes, in mB.
const TANK: i32 = 3_000;
const STROKE: i32 = 1_000;
/// `SpeedLevel.MEDIUM`.
const MEDIUM: f32 = 30.0;
/// A stroke's length in running ticks (`PressingBehaviour.CYCLE`); it hits halfway.
const CYCLE: i32 = 240;
const HIT: i32 = CYCLE / 2;
/// Ticks between two looks under an idle press (`ENTITY_SCAN`), and into a basin.
const SCAN: i64 = 10;
const BASIN_SCAN: i64 = 5;

const RUN: &str = "Press";
const SPENT: &str = "PressSpent";
/// What an older press held: its items, and the fluid this tank has no room for.
const ITEMS: &str = "Items";
const SPARE: &str = "SpareFluids";

/// What a press works on (`PressingBehaviour.Mode`), and how far its head goes down for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    World,
    Belt,
    Basin,
}

impl Mode {
    fn depth(self) -> f32 {
        match self {
            Self::World => 1.0,
            Self::Belt => 19.0 / 16.0,
            Self::Basin => 22.0 / 16.0,
        }
    }
    fn number(self) -> i32 {
        self as i32
    }
    fn of(number: i32) -> Option<Self> {
        [Self::World, Self::Belt, Self::Basin]
            .into_iter()
            .find(|mode| mode.number() == number)
    }
}

/// A stroke under way.
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub mode: Mode,
    /// Running ticks at game time `at`, growing by `step` a tick.
    pub ticks: i32,
    pub step: i32,
    pub at: i64,
    /// The basin recipe being pressed.
    pub recipe: Option<Found>,
}

/// `PressingBehaviour.getRunningTickSpeed` at the press's kinetic speed, a quarter of its shaft's.
fn step_at(rpm: f32) -> i32 {
    if rpm == 0.0 {
        return 0;
    }
    let share = (rpm.abs() * 0.25 / 512.0).clamp(0.0, 1.0);
    (1.0 + 59.0 * share) as i32
}

/// The running ticks a tick later: the press stops for one tick where it hits.
fn next(ticks: i32, step: i32) -> i32 {
    if ticks < HIT && ticks + step >= HIT {
        HIT
    } else {
        ticks + step
    }
}

impl Stroke {
    fn to_tag(&self) -> Tag {
        let mut tag = Compound::from([
            ("Mode".into(), Tag::Int(self.mode.number())),
            ("Ticks".into(), Tag::Int(self.ticks)),
            ("Step".into(), Tag::Int(self.step)),
            ("At".into(), Tag::Long(self.at)),
        ]);
        if let Some(recipe) = &self.recipe {
            tag.insert("Recipe".into(), Tag::String(recipe.id.as_str().into()));
        }
        // In a list, so that merging a new stroke into saved data replaces the old one whole.
        Tag::List(vec![Tag::Compound(tag)])
    }

    /// The stroke in the block entity's data, None at rest.
    pub fn from_data(data: &Compound) -> Option<Self> {
        let Some(Tag::List(list)) = data.get(&RUN.into()) else {
            return None;
        };
        let Some(Tag::Compound(tag)) = list.first() else {
            return None;
        };
        let int = |key: &str| match tag.get(&key.into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        };
        Some(Self {
            mode: Mode::of(int("Mode")?)?,
            ticks: int("Ticks")?.clamp(0, CYCLE + 60),
            step: int("Step")?.clamp(0, 60),
            at: match tag.get(&"At".into()) {
                Some(Tag::Long(at)) => *at,
                _ => return None,
            },
            recipe: match tag.get(&"Recipe".into()) {
                Some(Tag::String(id)) => Some(Found {
                    recipe_type: COMPACTING.into(),
                    id: id.to_string_lossy(),
                    processing_time: 0,
                }),
                _ => None,
            },
        })
    }

    /// The running ticks at game time `now` and `partial` of a tick, as the client counts them on
    /// from what it was sent.
    fn ticks_at(&self, now: i64, partial: f32) -> f32 {
        let mut ticks = self.ticks;
        // A stroke at the slowest step is over in a cycle's ticks and the one it hits in.
        for _ in 0..now.saturating_sub(self.at).clamp(0, i64::from(CYCLE) + 2) {
            ticks = next(ticks, self.step);
        }
        let after = next(ticks, self.step);
        ticks as f32 + (after - ticks) as f32 * partial
    }

    /// How far down the head is, in blocks (`getRenderedHeadOffset`).
    pub fn head(&self, now: i64, partial: f32) -> f32 {
        head_share(self.ticks_at(now, partial)) * self.mode.depth()
    }
}

/// The head's way down, 0 to 1: slowly off, then hard down, and back up at an even pace.
fn head_share(ticks: f32) -> f32 {
    let cycle = CYCLE as f32;
    if ticks < cycle * 2.0 / 3.0 {
        (ticks / cycle * 2.0).powi(3).clamp(0.0, 1.0)
    } else {
        ((cycle - ticks) / cycle * 3.0).clamp(0.0, 1.0)
    }
}

/// A `create:pressing` recipe: what it takes, and what one item gives, each with its chance.
struct Pressing {
    takes: HashSet<ItemKey>,
    gives: Vec<(ItemStack, f64)>,
}

thread_local! {
    static PRESSING_BOOK: RefCell<Vec<Pressing>> = const { RefCell::new(Vec::new()) };
    /// Set while the press asks for its own tank.
    static OWN: Cell<bool> = const { Cell::new(false) };
}

/// Reads the pressing recipes, on a data load.
pub fn load(cx: &dyn ReloadContext) {
    let book = cx
        .recipes_of_type(PRESSING)
        .iter()
        .filter_map(|recipe| {
            let takes: HashSet<ItemKey> = recipe
                .json
                .get("ingredients")?
                .as_array()?
                .iter()
                .filter_map(|one| cx.recipe_ingredient(&one.to_string()).ok().flatten())
                .flat_map(|one| one.items.clone())
                .filter_map(|id| cx.item_key(&Identifier::parse(&id).ok()?))
                .collect();
            let gives: Vec<_> = recipe
                .json
                .get("results")?
                .as_array()?
                .iter()
                .filter_map(|one| {
                    let stack = cx.recipe_result(&one.to_string()).ok().flatten()?;
                    let chance = one.get("chance").and_then(|c| c.as_f64()).unwrap_or(1.0);
                    Some((stack, chance))
                })
                .collect();
            (!takes.is_empty() && !gives.is_empty()).then_some(Pressing { takes, gives })
        })
        .collect();
    PRESSING_BOOK.set(book);
}

fn is_pressable(item: ItemKey) -> bool {
    PRESSING_BOOK.with_borrow(|book| book.iter().any(|recipe| recipe.takes.contains(&item)))
}

/// What pressing all of `stack` gives (`RecipeApplier.applyRecipeOn`): every item of it rolls for
/// each result, `roll` giving 0 to 1, and like results stack up to `most`.
fn press_stack(
    stack: &ItemStack,
    most: impl Fn(ItemKey) -> u32,
    mut roll: impl FnMut() -> f64,
) -> Option<Vec<ItemStack>> {
    PRESSING_BOOK.with_borrow(|book| {
        let recipe = book.iter().find(|r| r.takes.contains(&stack.item()))?;
        let mut out = Vec::new();
        for (result, chance) in &recipe.gives {
            let mut left = (0..stack.count())
                .filter(|_| *chance >= 1.0 || roll() < *chance)
                .count() as u32
                * result.count();
            let most = most(result.item()).max(1);
            while left > 0 {
                let mut one = result.clone();
                if one.set_count(left.min(most)).is_err() {
                    break;
                }
                left -= one.count();
                out.push(one);
            }
        }
        Some(out)
    })
}

/// The press's tank as other blocks reach it: only by its two sides without a shaft
/// (`registerCapabilities`).
struct Side {
    level: LevelRef,
    pos: [i32; 3],
    open: bool,
}

/// Whether the tank is reached through `side` of a press facing `facing`.
fn tank_side(side: Option<Direction>, facing: Option<Direction>) -> bool {
    match (side, facing) {
        (Some(Direction::Up | Direction::Down), _) | (_, None) => false,
        (None, _) => true,
        (Some(side), Some(facing)) => side != facing && side != create_kinetics::opposite(facing),
    }
}

/// The tank itself, the way the game keeps it: declared on the bottom, where [`Side`] shuts it.
fn own_tank<R>(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    ask: impl FnOnce(&mut dyn ServerHost, &dyn ResourceHandler<FluidResource>) -> R,
) -> Option<R> {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            OWN.set(self.0);
        }
    }
    let _back = Back(OWN.replace(true));
    let tank = level.capability(host, &FLUIDS, pos, Some(Direction::Down))?;
    Some(ask(host, &*tank))
}

impl Side {
    fn ask<R>(
        &self,
        host: &mut dyn ServerHost,
        otherwise: R,
        ask: impl FnOnce(&mut dyn ServerHost, &dyn ResourceHandler<FluidResource>) -> R,
    ) -> R {
        if !self.open {
            return otherwise;
        }
        own_tank(host, self.level, self.pos, ask).unwrap_or(otherwise)
    }
}

impl ResourceHandler<FluidResource> for Side {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.ask(host, 0, |host, tank| tank.size(host))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.ask(host, None, |host, tank| tank.resource(host, index))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.ask(host, 0, |host, tank| tank.amount(host, index))
    }
    fn capacity(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: Option<&FluidResource>,
    ) -> u32 {
        self.ask(host, 0, |host, tank| tank.capacity(host, index, resource))
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &FluidResource) -> bool {
        self.ask(host, false, |host, tank| tank.is_valid(host, index, resource))
    }
    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        self.ask(host, Ok(0), |host, tank| {
            tank.insert_at(host, tx, index, resource, amount)
        })
    }
    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        self.ask(host, Ok(0), |host, tank| {
            tank.extract_at(host, tx, index, resource, amount)
        })
    }
}

/// Registers the press but for its kinetic part, and gives its block entity type.
pub fn register(r: &mut dyn Registrar) -> mod_api::BlockEntityTypeKey {
    let key = r.block_key(HYDRAULIC_PRESS);
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![TANK];
    tanks.faces[Direction::Down as usize] = vec![0];
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    r.block_fluids(&key, tanks);
    let kind = r
        .block_entity_type("hydraulic_press")
        .blocks(&[HYDRAULIC_PRESS])
        .build();
    let _ = r.block_entity_part(&kind, HydraulicPress);
    r.block_entity_capability_before_game(&FLUIDS, &kind, |level, side, state, _, offer| {
        if OWN.get() {
            return;
        }
        let facing = state
            .property(&level.block_states(), "facing")
            .ok()
            .flatten()
            .and_then(parse_direction);
        let open = tank_side(side.side, facing);
        let (level, pos) = (side.level, side.pos);
        offer.offer(|| Box::new(Side { level, pos, open }));
    });
    #[cfg(not(test))]
    {
        let _ = create::api::processing::register_belt_processing(HYDRAULIC_PRESS, |query| {
            use create::api::processing::Process;
            let (level, pos) = (query.level(), query.block_pos());
            let item = query.item().clone();
            match on_belt(query.host_mut(), level, pos, &item) {
                Belt::Pass => Process::Pass,
                Belt::Hold => Process::Hold,
                Belt::Press(outputs) => Process::convert(None, outputs),
            }
        });
        let _ = create::api::goggles::register_goggle_tooltip(HYDRAULIC_PRESS, |query, lines| {
            let tanks = gauge::from_data(query.data).unwrap_or_else(|| vec![empty_tank()]);
            for (text, indent) in goggle_lines(&tanks, |fluid| query.host().fluid_name(fluid)) {
                lines.push(create::api::goggles::for_goggles(text, indent));
            }
            true
        });
    }
    kind
}

#[cfg_attr(test, allow(dead_code))]
fn empty_tank() -> Tank {
    Tank {
        fluid: String::new(),
        amount: 0,
        capacity: TANK,
    }
}

/// The press's tank in goggles (`addToGoggleTooltip`): red while there isn't a stroke in it.
fn goggle_lines(tanks: &[Tank], name: impl Fn(&str) -> String) -> Vec<(mod_api::Text, u8)> {
    let mut lines = gauge::tank_lines(tanks, name);
    if let [tank] = tanks
        && !tank.fluid.is_empty()
        && tank.amount < STROKE
        && let Some(last) = lines.last_mut()
    {
        last.0 = gauge::amount_line(tank.amount, tank.capacity, "red");
    }
    lines
}

/// The tank's fluid and amount.
fn held(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<(FluidResource, u32)> {
    own_tank(host, level, pos, |host, tank| {
        let amount = tank.amount(host, 0);
        tank.resource(host, 0)
            .filter(|_| amount > 0)
            .map(|fluid| (fluid, amount))
    })
    .flatten()
}

/// Whether a fluid is lighter than air (`c:gaseous`).
fn is_gas(host: &dyn ServerHost, fluid: &FluidResource) -> bool {
    let Some(key) = fluid.fluid().key() else {
        return false;
    };
    Identifier::parse("c:gaseous")
        .ok()
        .and_then(|tag| {
            let tag: TagKey<FluidKey> = host.tags().key(&tag)?.typed();
            key.is_in_tag(host.tags(), tag)
        })
        .unwrap_or(false)
}

/// Whether a stroke can be made (`isNotReady`): speed, and a bucket of a fluid that isn't a gas.
fn ready(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], rpm: f32) -> bool {
    rpm.abs() >= MEDIUM
        && held(host, level, pos)
            .is_some_and(|(fluid, amount)| amount >= STROKE as u32 && !is_gas(&*host, &fluid))
}

fn rpm_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> f32 {
    create_kinetics::speed(host, level, pos).unwrap_or(0.0)
}

fn stroke_of(host: &dyn ServerHost, entity: BlockEntityRef) -> Option<Stroke> {
    Stroke::from_data(&entity.data(host)?)
}

/// Keeps the stroke and tells the clients.
fn keep(host: &mut dyn ServerHost, entity: BlockEntityRef, stroke: Option<&Stroke>) {
    let tag = stroke.map_or_else(|| Tag::List(Vec::new()), Stroke::to_tag);
    let _ = entity.merge_data(host, Compound::from([(RUN.into(), tag)]));
}

fn start(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    mode: Mode,
    recipe: Option<Found>,
) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let stroke = Stroke {
        mode,
        ticks: 0,
        step: step_at(rpm_at(&*host, level, pos)),
        at: level.game_time(&*host).unwrap_or(0),
        recipe,
    };
    keep(host, entity, Some(&stroke));
}

/// What the press does with the item on the belt or depot under it.
#[derive(Debug, PartialEq)]
#[cfg_attr(test, allow(dead_code))]
enum Belt {
    Pass,
    Hold,
    Press(Vec<ItemStack>),
}

/// What an item under a press comes to, from the press's own state (`BeltPressingCallbacks`).
#[cfg_attr(test, allow(dead_code))]
fn belt_step(stroke: Option<&Stroke>, rpm: f32, pressable: bool, ready: bool) -> BeltStep {
    match stroke {
        _ if rpm == 0.0 || !pressable => BeltStep::Pass,
        None if ready => BeltStep::Start,
        None => BeltStep::Pass,
        Some(stroke) if stroke.mode == Mode::Belt && stroke.ticks == HIT && ready => {
            BeltStep::Press
        }
        Some(_) => BeltStep::Hold,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, allow(dead_code))]
enum BeltStep {
    Pass,
    Start,
    Hold,
    Press,
}

#[cfg(not(test))]
fn on_belt(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], item: &ItemStack) -> Belt {
    let rpm = rpm_at(&*host, level, pos);
    let Some(entity) = host.block_entity(level, pos) else {
        return Belt::Pass;
    };
    let stroke = stroke_of(&*host, entity);
    let ready = ready(host, level, pos, rpm);
    match belt_step(stroke.as_ref(), rpm, is_pressable(item.item()), ready) {
        BeltStep::Pass => Belt::Pass,
        BeltStep::Hold => Belt::Hold,
        BeltStep::Start => {
            start(host, level, pos, Mode::Belt, None);
            Belt::Hold
        }
        BeltStep::Press => press(host, level, item).map_or(Belt::Pass, Belt::Press),
    }
}

fn press(host: &mut dyn ServerHost, level: LevelRef, stack: &ItemStack) -> Option<Vec<ItemStack>> {
    let mut rolls = level
        .with_random(host, |random| {
            (0..stack.count() as usize * 8)
                .map(|_| f64::from(random.next_float()))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default()
        .into_iter();
    let host = &*host;
    press_stack(
        stack,
        |item| host.max_stack_size(item).unwrap_or(64),
        || rolls.next().unwrap_or(1.0),
    )
}

/// The item entities lying in the block under the press that it can press.
fn lying(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<(EntityRef, ItemStack)> {
    let min = [0, 1, 2].map(|i| f64::from(pos[i]) + 0.125 - if i == 1 { 1.0 } else { 0.0 });
    let max = min.map(|v| v + 0.75);
    let mut found = Vec::new();
    let _ = level.visit_entities_in(host, min, max, &mut |entity| {
        found.push(entity);
        ControlFlow::Continue(())
    });
    found
        .into_iter()
        .filter(|e| e.is_alive(host) != Some(false) && e.on_ground(host) == Some(true))
        .filter_map(|entity| {
            let stack = host
                .item_entity(entity)?
                .with_stack(host, |stack| stack.project())
                .flatten()?;
            is_pressable(stack.item()).then_some((entity, stack))
        })
        .collect()
}

/// `applyInWorld`: every pressable stack under it, whole.
fn press_lying(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    for (entity, stack) in lying(&*host, level, pos) {
        let (Some(outputs), Some([x, y, z]), Some(item)) = (
            press(host, level, &stack),
            entity.position(&*host),
            host.item_entity(entity),
        ) else {
            continue;
        };
        let mut outputs = outputs.into_iter();
        if item.set_stack(host, outputs.next()) != Ok(true) {
            continue;
        }
        for more in outputs {
            let _ = level.spawn_item(host, x, y, z, more, 10);
        }
    }
}

/// Takes a stroke's fluid out of the tank (`processRecipe`).
fn spend(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some((fluid, _)) = held(host, level, pos) else {
        return;
    };
    let _ = own_tank(host, level, pos, |host, tank| {
        host.transaction(|host, tx| {
            tank.extract(host, tx, &fluid, STROKE as u32)
                .map(drop)
                .map_err(drop)
        })
    });
}

/// The tank of an older press cut down to what this one holds, and the rest of its two tanks.
/// None when there is nothing to cut.
fn split_tanks(nbt: &Compound) -> Option<(Tag, Tag)> {
    let held = leftover::entries(nbt, leftover::FLUIDS);
    let over = held.first().is_some_and(|(_, amount)| *amount > TANK);
    if !over && held.iter().skip(1).all(|(_, amount)| *amount == 0) {
        return None;
    }
    let (fluid, amount) = held.first()?.clone();
    let mut spare = leftover::entries(nbt, SPARE);
    spare.push((fluid.clone(), amount - amount.min(TANK)));
    spare.extend(held.into_iter().skip(1));
    let kept = leftover::to_tag(&[(fluid, amount.min(TANK))]);
    Some((kept, leftover::to_tag(&spare)))
}

/// An older press's items come out of it, and its other fluid goes in as there is room.
fn hand_back(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3]) {
    let Some((items, mut spare)) = event.subject.with_view(|view| {
        let nbt = view.nbt();
        (nbt.get(&ITEMS.into()).cloned(), leftover::entries(nbt, SPARE))
    }) else {
        return;
    };
    let host = event.subject.host();
    if let Some(Tag::List(items)) = items
        && !items.is_empty()
    {
        let left: Vec<Tag> = items
            .into_iter()
            .filter(|item| {
                let Tag::Compound(tag) = item else { return false };
                // One that can't be read, its mod gone, stays saved.
                ItemStack::from_nbt(&*host, tag)
                    .is_none_or(|stack| level.pop_resource(host, pos, stack).is_err())
            })
            .collect();
        let left = (!left.is_empty()).then_some(Tag::List(left));
        event
            .subject
            .with_view(|mut view| view.set_nbt(ITEMS.into(), left));
    }
    if spare.is_empty() {
        return;
    }
    let host = event.subject.host();
    let poured = own_tank(host, level, pos, |host, tank| leftover::pour(host, tank, &mut spare));
    if poured == Some(true) {
        let spare = (!spare.is_empty()).then(|| leftover::to_tag(&spare));
        event
            .subject
            .with_view(|mut view| view.set_nbt(SPARE.into(), spare));
    }
}

struct HydraulicPress;

#[mod_api::sunrise_part]
impl BlockPart for HydraulicPress {
    /// It can't stand right on a basin (`canSurvive`).
    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let [x, y, z] = [event.pos.x, event.pos.y, event.pos.z];
        let below = level.block_state([x, y - 1, z])?;
        Some(level.state_block(below) != Some("create:basin"))
    }

    /// Buckets fill and empty its tank, as anything that reaches it does.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return None;
        };
        let click = event.click;
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, None)
            .then_some(InteractionResult::Success)
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for HydraulicPress {
    /// A press of an older version held more fluid, in two tanks.
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        let BlockEntitySideScope::Server(subject) = &mut event.subject else {
            return;
        };
        subject.with_view(|mut view| {
            if let Some((tank, spare)) = split_tanks(view.nbt()) {
                view.set_nbt(leftover::FLUIDS.into(), Some(tank));
                view.set_nbt(SPARE.into(), Some(spare));
            }
        });
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let nbt = event.entity.nbt();
        let mut own = Compound::new();
        for key in [RUN, gauge::TANKS] {
            if let Some(tag) = nbt.get(&key.into()) {
                own.insert(key.into(), tag.clone());
            }
        }
        Some(create_kinetics::with_synced_keys(nbt, own))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let pos = event.pos;
        let data = event.entity.nbt();
        let stroke = Stroke::from_data(data);
        let tank = gauge::from_data(data).and_then(|tanks| tanks.into_iter().next());
        let facing = state_facing(host, event.state).unwrap_or(Direction::North);
        let draw = &mut *event.draw;
        create_kinetics::draw_shaft_through(host, draw, pos);
        let down = stroke
            .as_ref()
            .map_or(0.0, |stroke| stroke.head(draw.game_time(), draw.partial()));
        draw.push();
        draw.translate([0.0, -down, 0.0]);
        create_kinetics::rotate_to_face(draw, facing);
        create_kinetics::draw_model(draw, crate::machines::PRESS_HEAD, pos);
        draw.pop();
        if let Some(tank) = tank
            && let Some(fluid) = host.fluid_key(&tank.fluid)
            && let Some(bounds) = fluid_bounds(tank.amount, tank.capacity)
        {
            draw.level_light();
            draw.fluid_box(
                &FluidStack::new(fluid, tank.amount as u32),
                bounds,
                FluidBoxOptions::new(true, 0.1),
            );
        }
        if stroke.is_none() {
            create_kinetics::keep_unless_flashing(draw, pos);
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((level, pos, entity, stroke, spent)) = event.subject.with_view(|view| {
            let nbt = view.nbt();
            (
                view.level(),
                view.position(),
                view.handle(),
                Stroke::from_data(nbt),
                matches!(nbt.get(&SPENT.into()), Some(Tag::Byte(1))),
            )
        }) else {
            return;
        };
        let host = event.subject.host();
        let now = level.game_time(&*host).unwrap_or(0);
        if (now + i64::from(pos[0]) + i64::from(pos[2])) % SCAN == 0 {
            hand_back(event, level, pos);
        }
        let host = event.subject.host();
        let rpm = rpm_at(&*host, level, pos);
        let below = [pos[0], pos[1] - 2, pos[2]];
        let Some(mut stroke) = stroke else {
            if (now + i64::from(pos[0]) + i64::from(pos[2])) % SCAN == 0 {
                show_tank(event, level, pos);
            }
            let host = event.subject.host();
            idle(host, level, pos, below, now, rpm);
            return;
        };
        if stroke.ticks == HIT && !spent && rpm != 0.0 {
            hit(host, level, pos, below, &stroke, rpm);
            let host = event.subject.host();
            // The belt under it had this tick and the last to be pressed in: the fluid goes now.
            // Upstream takes it before pressing in a basin or on the ground, so that the last
            // bucket is lost there without a result.
            spend(host, level, pos);
            event
                .subject
                .with_view(|mut view| view.set_nbt(SPENT.into(), Some(Tag::Byte(1))));
            show_tank(event, level, pos);
        }
        let host = event.subject.host();
        if stroke.ticks > CYCLE {
            // `onPressingCompleted`: on with the same recipe while the basin has what it takes.
            keep(host, entity, None);
            let again = stroke.mode == Mode::Basin
                && ready(host, level, pos, rpm)
                && stroke
                    .recipe
                    .as_ref()
                    .is_some_and(|recipe| basin::matches(host, level, below, recipe));
            if again {
                start(host, level, pos, Mode::Basin, stroke.recipe);
            }
            event.subject.with_view(|mut view| view.set_nbt(SPENT.into(), None));
            return;
        }
        let step = step_at(rpm);
        let changed = step != stroke.step;
        stroke.ticks = next(stroke.ticks, step);
        stroke.step = step;
        stroke.at = now;
        if changed {
            keep(host, entity, Some(&stroke));
        } else {
            event
                .subject
                .with_view(|mut view| view.set_nbt(RUN.into(), Some(stroke.to_tag())));
        }
    }
}

/// The head's hit: what lies in the basin or under the press, and the sound. A belt's item is
/// pressed by the belt ([`on_belt`]).
fn hit(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    below: [i32; 3],
    stroke: &Stroke,
    rpm: f32,
) {
    if ready(host, level, pos, rpm) {
        match stroke.mode {
            Mode::World => press_lying(host, level, pos),
            Mode::Basin => {
                if let Some(recipe) = &stroke.recipe {
                    basin::apply(host, level, below, recipe);
                }
            }
            Mode::Belt => {}
        }
    }
    let belt = level
        .block_state(&*host, below)
        .and_then(|state| state.block().id(&*host))
        == Some("create:belt");
    // `MECHANICAL_PRESS_ACTIVATION`, or `_ON_BELT`: the events each stands for.
    let clang = 0.75 + rpm.abs() * 0.25 / 1024.0;
    let sounds = if belt {
        [
            ("minecraft:block.wool.hit", 0.75, 1.0),
            ("minecraft:entity.item.break", 0.15, 0.75),
        ]
    } else {
        [
            ("minecraft:block.anvil.land", 0.0625, clang),
            ("minecraft:entity.item.break", 0.25, clang),
        ]
    };
    let middle = pos.map(|v| f64::from(v) + 0.5);
    for (sound, volume, pitch) in sounds {
        level.play_sound(host, sound, middle, SoundSource::Blocks, volume, pitch, None);
    }
}

/// A press at rest looks for work now and then.
fn idle(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    below: [i32; 3],
    now: i64,
    rpm: f32,
) {
    let turn = now + i64::from(pos[0]) + i64::from(pos[2]);
    if rpm == 0.0 || turn % BASIN_SCAN != 0 {
        return;
    }
    if basin::is_basin(&*host, level, below) {
        if ready(host, level, pos, rpm)
            && let Some(found) = basin::find(host, level, below, &[COMPACTING])
        {
            start(host, level, pos, Mode::Basin, Some(found));
        }
    } else if turn % SCAN == 0
        && ready(host, level, pos, rpm)
        && !lying(&*host, level, pos).is_empty()
    {
        start(host, level, pos, Mode::World, None);
    }
}

/// Sends the clients the tank when it changed, for the goggles and the window.
fn show_tank(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3]) {
    let host = event.subject.host();
    let tank = own_tank(host, level, pos, gauge::read).unwrap_or_default();
    let tag = gauge::to_tag(Some(&tank));
    let changed = event.subject.with_view(|mut view| {
        let changed = view.nbt().get(&gauge::TANKS.into()) != Some(&tag);
        if changed {
            view.set_nbt(gauge::TANKS.into(), Some(tag));
        }
        changed
    });
    if changed == Some(true) {
        let host = event.subject.host();
        if let Some(entity) = host.block_entity(level, pos) {
            let _ = entity.set_changed(host);
            let _ = entity.sync(host);
        }
    }
}

/// The box the tank's fluid fills behind the press's windows, None for hardly any.
fn fluid_bounds(amount: i32, capacity: i32) -> Option<[f32; 6]> {
    let share = amount as f32 / capacity.max(1) as f32;
    if share < 1.0 / 256.0 {
        return None;
    }
    let (low, side) = (0.8125 - 0.625, 0.093_75);
    let high = low + 0.625 * share.min(1.0);
    Some([side, low, side, 1.0 - side, high, 1.0 - side])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::tests::stack;
    use mod_api::testing::FakeHost;

    fn stroke(mode: Mode, ticks: i32, step: i32) -> Stroke {
        Stroke {
            mode,
            ticks,
            step,
            at: 100,
            recipe: None,
        }
    }

    #[test]
    fn a_stroke_stops_for_a_tick_where_it_hits() {
        for rpm in [30.0, 64.0, 128.0, -256.0] {
            let step = step_at(rpm);
            assert!(step > 0);
            let (mut ticks, mut hits, mut taken) = (0, 0, 0);
            while ticks <= CYCLE {
                ticks = next(ticks, step);
                hits += i32::from(ticks == HIT);
                taken += 1;
            }
            assert_eq!(hits, 1, "{rpm}");
            assert!(taken <= CYCLE + 1);
        }
        assert_eq!(step_at(0.0), 0);
        assert_eq!(step_at(32.0), 1);
        assert_eq!(step_at(256.0), 8);
    }

    #[test]
    fn the_head_goes_to_the_bottom_and_back() {
        assert_eq!(head_share(0.0), 0.0);
        assert_eq!(head_share(HIT as f32), 1.0);
        assert_eq!(head_share(CYCLE as f32), 0.0);
        assert_eq!(stroke(Mode::Basin, HIT, 1).head(100, 0.0), 22.0 / 16.0);
        // The client counts on from what it was sent.
        assert_eq!(stroke(Mode::Belt, 0, 8).head(115, 0.0), 19.0 / 16.0);
        assert_eq!(stroke(Mode::World, 0, 1).head(10_000, 0.0), 0.0);
        assert_eq!(stroke(Mode::World, HIT, 0).head(10_000, 0.5), 1.0);
    }

    #[test]
    fn a_stroke_is_saved_and_a_broken_one_is_none() {
        let mut one = stroke(Mode::Basin, 37, 4);
        one.recipe = Some(Found {
            recipe_type: COMPACTING.into(),
            id: "dndesires:hydraulic_compacting/tuff".into(),
            processing_time: 0,
        });
        let data = Compound::from([(RUN.into(), one.to_tag())]);
        assert_eq!(Stroke::from_data(&data), Some(one));
        assert_eq!(Stroke::from_data(&Compound::new()), None);
        let none = Compound::from([(RUN.into(), Tag::List(Vec::new()))]);
        assert_eq!(Stroke::from_data(&none), None);
        let mut wild = stroke(Mode::World, i32::MAX, i32::MIN);
        wild.at = i64::MIN;
        let data = Compound::from([(RUN.into(), wild.to_tag())]);
        let read = Stroke::from_data(&data).unwrap();
        assert!(read.ticks <= CYCLE + 60 && read.step == 0);
        assert!(read.head(i64::MAX, 1.0).is_finite());
    }

    #[test]
    fn an_item_under_it_is_held_and_pressed_at_the_hit() {
        let at = |ticks| stroke(Mode::Belt, ticks, 2);
        assert_eq!(belt_step(None, 64.0, true, true), BeltStep::Start);
        assert_eq!(belt_step(Some(&at(50)), 64.0, true, true), BeltStep::Hold);
        assert_eq!(belt_step(Some(&at(HIT)), 64.0, true, true), BeltStep::Press);
        assert_eq!(belt_step(Some(&at(150)), 64.0, true, true), BeltStep::Hold);
        // Without fluid or speed, or with nothing to press, it goes by.
        assert_eq!(belt_step(None, 64.0, true, false), BeltStep::Pass);
        assert_eq!(belt_step(None, 64.0, false, true), BeltStep::Pass);
        assert_eq!(belt_step(Some(&at(HIT)), 0.0, true, true), BeltStep::Pass);
        let basin = stroke(Mode::Basin, HIT, 2);
        assert_eq!(belt_step(Some(&basin), 64.0, true, true), BeltStep::Hold);
    }

    #[test]
    fn a_whole_stack_is_pressed_and_every_item_rolls() {
        let mut host = FakeHost::new();
        let iron = stack(&mut host, "minecraft:iron_ingot", 40);
        let sheet = stack(&mut host, "create:iron_sheet", 2);
        let extra = stack(&mut host, "minecraft:iron_nugget", 1);
        PRESSING_BOOK.set(vec![Pressing {
            takes: HashSet::from([iron.item()]),
            gives: vec![(sheet.clone(), 1.0), (extra.clone(), 0.5)],
        }]);
        assert!(is_pressable(iron.item()) && !is_pressable(sheet.item()));
        let mut turn = 0;
        let out = press_stack(&iron, |_| 64, || {
            turn += 1;
            f64::from(turn % 2)
        })
        .unwrap();
        let counts: Vec<_> = out.iter().map(|s| (s.item(), s.count())).collect();
        assert_eq!(
            counts,
            vec![(sheet.item(), 64), (sheet.item(), 16), (extra.item(), 20)]
        );
        assert_eq!(press_stack(&sheet, |_| 64, || 0.0), None);
    }

    #[test]
    fn pipes_reach_the_tank_by_the_sides_without_a_shaft() {
        let north = Some(Direction::North);
        for (side, open) in [
            (Direction::East, true),
            (Direction::West, true),
            (Direction::North, false),
            (Direction::South, false),
            (Direction::Up, false),
            (Direction::Down, false),
        ] {
            assert_eq!(tank_side(Some(side), north), open, "{side:?}");
        }
        assert!(tank_side(None, north));
    }

    #[test]
    fn goggles_show_too_little_fluid_in_red() {
        let tank = |amount| Tank {
            fluid: "minecraft:water".into(),
            amount,
            capacity: TANK,
        };
        let last = |amount| goggle_lines(&[tank(amount)], str::to_owned).pop().unwrap().0;
        assert_eq!(last(999), gauge::amount_line(999, TANK, "red"));
        assert_eq!(last(1_000), gauge::amount_line(1_000, TANK, "gold"));
        assert_eq!(goggle_lines(&[empty_tank()], str::to_owned).len(), 2);
    }

    #[test]
    fn an_older_press_keeps_all_its_fluid() {
        let entry = |id: &str, amount| (id.to_owned(), amount);
        let old = [entry("minecraft:water", 4_000), entry("minecraft:lava", 1_500)];
        let data = Compound::from([(leftover::FLUIDS.into(), leftover::to_tag(&old))]);
        let (tank, spare) = split_tanks(&data).unwrap();
        let data = Compound::from([
            (leftover::FLUIDS.into(), tank),
            (SPARE.into(), spare),
        ]);
        assert_eq!(
            leftover::entries(&data, leftover::FLUIDS),
            [entry("minecraft:water", 3_000)]
        );
        assert_eq!(
            leftover::entries(&data, SPARE),
            [entry("minecraft:water", 1_000), entry("minecraft:lava", 1_500)]
        );
        // Loaded again it stays as it is.
        assert_eq!(split_tanks(&data), None);
        assert_eq!(split_tanks(&Compound::new()), None);
    }

    #[test]
    fn the_window_shows_the_tank() {
        assert_eq!(fluid_bounds(0, TANK), None);
        let full = fluid_bounds(TANK, TANK).unwrap();
        assert!((full[1] - 0.1875).abs() < 1e-6 && (full[4] - 0.8125).abs() < 1e-6);
    }
}
