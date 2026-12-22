//! The Diesel, Modular Diesel and Huge Diesel Engines and the Powered Engine Shaft: what they burn,
//! what they drive and where their shaft ends are (`DieselEngineBlock(Entity)`,
//! `ModularDieselEngineBlock(Entity)`, `HugeDieselEngineBlock(Entity)`,
//! `PoweredEngineShaftBlock(Entity)`).
//!
//! Create's side is `create::api::kinetics`: the Diesel Engine and the Modular Diesel Engine's
//! first segment are generators, the Huge Diesel Engine is not kinetic at all (it feeds the
//! Powered Engine Shaft two blocks in front of it, which generates for it).

use crate::create_kinetics;
use crate::goggles;
use crate::fuel::{self, EngineKind, Fuel, Generated, Upgrade};
use crate::held;
use crate::machines::{
    DIESEL_ENGINE, HUGE_DIESEL_ENGINE, LARGE_DIESEL_ENGINE, POWERED_SHAFT, fluid_in_tag, read_tank,
    make_tank_list,
};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockMetadata as _, BlockPart, BlockState, BlockUpdateFlags, Compound,
    Direction, Host, HostBlockStates, LevelRef, ServerHost, SetPlacedByEvent, Tag,
};

/// `ModularDieselEngineBlockEntity.getMaxLength`.
pub const MODULAR_MAX_LENGTH: i32 = 21;
/// The Diesel and Modular Diesel Engines' tank (`SmartFluidTankBehaviour.single(this, 1000)`).
pub const ENGINE_TANK_MB: i32 = 1_000;

/// The fuel a fluid is, by its id or the fluid tags `fuel_type/*.json` name.
pub fn fuel_for(host: &dyn ServerHost, fluid_id: &str) -> Option<Fuel> {
    fuel::fuel_of_fluid(fluid_id).or_else(|| {
        fuel::FUEL_TAGS
            .iter()
            .find(|(tag, _)| fluid_in_tag(host, fluid_id, tag))
            .map(|(_, fuel)| *fuel)
    })
}

/// Which engine a block is.
pub fn kind_of(block_id: &str) -> Option<EngineKind> {
    match block_id {
        DIESEL_ENGINE => Some(EngineKind::Normal),
        LARGE_DIESEL_ENGINE => Some(EngineKind::Modular),
        HUGE_DIESEL_ENGINE => Some(EngineKind::Huge),
        _ => None,
    }
}

fn step(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

/// `Direction.getAxisDirection() == POSITIVE`: what `convertToDirection` turns by.
pub fn is_positive(d: Direction) -> bool {
    matches!(d, Direction::Up | Direction::East | Direction::South)
}

fn axis_index(d: Direction) -> usize {
    match d {
        Direction::East | Direction::West => 0,
        Direction::Up | Direction::Down => 1,
        Direction::North | Direction::South => 2,
    }
}

fn along(pos: [i32; 3], axis: usize, n: i32) -> [i32; 3] {
    let mut p = pos;
    p[axis] += n;
    p
}

fn offset(pos: [i32; 3], d: Direction, n: i32) -> [i32; 3] {
    let s = step(d);
    [pos[0] + s[0] * n, pos[1] + s[1] * n, pos[2] + s[2] * n]
}

fn f32_of(nbt: &Compound, key: &str) -> f32 {
    match nbt.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        _ => 0.0,
    }
}

fn float_tag(v: f32) -> Tag {
    Tag::Float(v.to_bits())
}

/// What an engine's block entity keeps.
#[derive(Clone, Debug, Default)]
struct Snapshot {
    tank: (Option<String>, i32),
    debt: f32,
    upgrade: Upgrade,
    rpm: f32,
    capacity: f32,
    shown: (f32, bool),
}

impl Snapshot {
    fn read(nbt: &Compound) -> Self {
        Self {
            tank: read_tank(nbt, 0),
            debt: f32_of(nbt, "FuelDebt"),
            upgrade: match nbt.get(&"Upgrade".into()) {
                Some(Tag::String(s)) => Upgrade::from_id(&s.to_string_lossy()),
                _ => Upgrade::None,
            },
            rpm: f32_of(nbt, "GenRpm"),
            capacity: f32_of(nbt, "GenCap"),
            shown: (
                f32_of(nbt, goggles::DRIVES),
                matches!(nbt.get(&goggles::OVERSTRESSED.into()), Some(Tag::Byte(b)) if *b != 0),
            ),
        }
    }
}

/// The burn of one tick: the tank and the carried debt after it. Nothing burns while the engine
/// has no fuel or throttle, or its network is overstressed (`!isOverStressed()`).
fn burn(
    snap: &Snapshot,
    fuel: Option<Fuel>,
    length: u32,
    throttle: f32,
    upgrade: Upgrade,
    overstressed: bool,
) -> ((Option<String>, i32), f32) {
    let (mut fluid, mut amount) = snap.tank.clone();
    let mut debt = snap.debt;
    if let Some(fuel) = fuel
        && !overstressed
        && amount > 0
    {
        let (whole, left) =
            fuel::settle_debt(debt, fuel::burn_per_tick(fuel, length, throttle, upgrade));
        debt = left;
        if whole > 0 {
            amount = (amount - whole as i32).max(0);
            if amount == 0 {
                fluid = None;
                debt = 0.0;
            }
        }
    }
    ((fluid, amount), debt)
}

/// How much of a segment's fuel the controller takes (`ModularDieselEngineBlockEntity`'s tank is
/// the controller's alone): none of another fluid, and no more than its room.
fn transfer(own: &(Option<String>, i32), ctrl: &(Option<String>, i32), capacity: i32) -> i32 {
    if own.1 <= 0 || own.0.is_none() {
        return 0;
    }
    if ctrl.1 > 0 && ctrl.0 != own.0 {
        return 0;
    }
    own.1.min((capacity - ctrl.1.max(0)).max(0))
}

/// Whether two stored generated figures differ enough to tell Create.
fn differs(a: f32, b: f32) -> bool {
    (a - b).abs() > 1e-3
}

struct EngineTickPart;

#[mod_api::sunrise_part]
impl BlockPart for EngineTickPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for EngineTickPart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        submit_kinetic(host, event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, snap)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), Snapshot::read(v.nbt())))
        else {
            return;
        };
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let outcome = {
            let host = event.subject.host();
            let Some(state) = level.block_state(&*host, pos) else {
                return;
            };
            let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
                return;
            };
            let Some(kind) = kind_of(&block_id) else {
                return;
            };
            let facing = state
                .property(&host.block_states(), "facing")
                .ok()
                .flatten()
                .and_then(create_kinetics::parse_direction);
            let Some(facing) = facing else {
                return;
            };
            // `POWERED` follows the redstone around the block, not the engine running.
            let want_powered = if level.has_neighbor_signal(&*host, pos) {
                "true"
            } else {
                "false"
            };
            let next = {
                let facts = host.block_states();
                if state.property(&facts, "powered").ok().flatten() != Some(want_powered) {
                    state.with(&facts, "powered", want_powered).ok()
                } else {
                    None
                }
            };
            if let Some(next) = next {
                let _ = level.set_block(host, pos, next, flags);
            }
            match kind {
                EngineKind::Normal => tick_normal(host, level, pos, facing, &snap),
                EngineKind::Modular => tick_modular(host, level, pos, facing, &snap),
                EngineKind::Huge => tick_huge(host, level, pos, facing, &snap),
            }
        };
        let Some(outcome) = outcome else {
            return;
        };
        let generated_changed =
            differs(outcome.generated.rpm, snap.rpm) || differs(outcome.generated.capacity, snap.capacity);
        let tank_changed = outcome.tank != snap.tank;
        let debt_changed = outcome.debt != snap.debt;
        let shown = outcome.shown.filter(|shown| *shown != snap.shown);
        if tank_changed
            || debt_changed
            || generated_changed
            || outcome.clear_upgrade
            || shown.is_some()
        {
            event.subject.with_view(|mut v| {
                if let Some((drives, stressed)) = shown {
                    v.set_nbt(goggles::DRIVES.into(), Some(float_tag(drives)));
                    v.set_nbt(goggles::OVERSTRESSED.into(), Some(Tag::Byte(stressed.into())));
                }
                if outcome.clear_upgrade {
                    v.set_nbt("Upgrade".into(), None);
                }
                if debt_changed {
                    v.set_nbt("FuelDebt".into(), Some(float_tag(outcome.debt)));
                }
                if generated_changed {
                    v.set_nbt("GenRpm".into(), Some(float_tag(outcome.generated.rpm)));
                    v.set_nbt("GenCap".into(), Some(float_tag(outcome.generated.capacity)));
                }
                if tank_changed {
                    v.set_nbt(
                        "fluids".into(),
                        Some(make_tank_list(&[(
                            outcome.tank.0.as_deref(),
                            outcome.tank.1,
                        )])),
                    );
                }
            });
        }
        if generated_changed {
            let _ = create_kinetics::refresh(event.subject.host(), level, pos);
        }
        sync_goggles(event, level, pos);
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(goggles::update_tag(event.entity.nbt()))
    }
}

/// Sends what the ticking block entity's clients show, if it changed.
pub fn sync_goggles(event: &mut BlockEntityTickEvent<'_>, level: LevelRef, pos: [i32; 3]) {
    if let Some(nbt) = event.subject.with_view(|v| v.nbt().clone()) {
        goggles::sync(event.subject.host(), level, pos, &nbt);
    }
}

/// What a tick decided for an engine.
struct Outcome {
    tank: (Option<String>, i32),
    debt: f32,
    generated: Generated,
    /// The engine's own upgrade was passed on to its controller or dropped.
    clear_upgrade: bool,
    /// The Huge Diesel Engine's goggle figures: the stress it gives and whether its shaft is
    /// overstressed.
    shown: Option<(f32, bool)>,
}

fn overstressed(level: LevelRef, pos: [i32; 3]) -> bool {
    create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed)
}

fn signal_at(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    level.best_neighbor_signal(host, pos).unwrap_or(0).clamp(0, 15)
}

fn fuel_in(host: &dyn ServerHost, snap: &Snapshot) -> Option<Fuel> {
    if snap.tank.1 <= 0 {
        return None;
    }
    snap.tank.0.as_deref().and_then(|f| fuel_for(host, f))
}

/// The Diesel Engine: a generator on its own.
fn tick_normal(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Direction,
    snap: &Snapshot,
) -> Option<Outcome> {
    let fuel = fuel_in(&*host, snap);
    let throttle = fuel::throttle(signal_at(&*host, level, pos));
    let generated = fuel::generated(
        EngineKind::Normal,
        fuel,
        1,
        throttle,
        snap.upgrade,
        is_positive(facing),
    );
    let (tank, debt) = burn(
        snap,
        fuel,
        1,
        throttle,
        snap.upgrade,
        overstressed(level, pos),
    );
    Some(Outcome {
        tank,
        debt,
        generated,
        clear_upgrade: false,
        shown: None,
    })
}

fn block_is(host: &dyn Host, level: LevelRef, pos: [i32; 3], id: &str) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| s.block().id(host).map(|b| b == id))
        .unwrap_or(false)
}

fn facing_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Direction> {
    let state = level.block_state(host, pos)?;
    state
        .property(&host.block_states(), "facing")
        .ok()
        .flatten()
        .and_then(create_kinetics::parse_direction)
}

/// Whether the block at `pos` is a Modular Diesel Engine segment on `axis`.
fn is_segment(host: &dyn Host, level: LevelRef, pos: [i32; 3], axis: usize) -> bool {
    block_is(host, level, pos, LARGE_DIESEL_ENGINE)
        && facing_at(host, level, pos).is_some_and(|f| axis_index(f) == axis)
}

/// The controller (the segment lowest along the axis) and the length of the engine `pos` is in.
pub fn modular_extent(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    axis: usize,
) -> ([i32; 3], i32) {
    let mut controller = pos;
    for _ in 0..MODULAR_MAX_LENGTH {
        let before = along(controller, axis, -1);
        if is_segment(host, level, before, axis) {
            controller = before;
        } else {
            break;
        }
    }
    let mut length = 1;
    while length < MODULAR_MAX_LENGTH && is_segment(host, level, along(controller, axis, length), axis)
    {
        length += 1;
    }
    (controller, length)
}

/// The controller of the Modular Diesel Engine `pos` is in; `None` where there is none.
#[cfg_attr(test, allow(dead_code))]
pub fn controller_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    if !block_is(host, level, pos, LARGE_DIESEL_ENGINE) {
        return None;
    }
    let axis = axis_index(facing_at(host, level, pos)?);
    Some(modular_extent(host, level, pos, axis).0)
}

/// The Modular Diesel Engine: the controller drives the whole row, the other segments pass their
/// fuel and upgrade on to it.
fn tick_modular(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Direction,
    snap: &Snapshot,
) -> Option<Outcome> {
    let axis = axis_index(facing);
    let (controller, length) = modular_extent(&*host, level, pos, axis);
    if controller != pos {
        return Some(pass_to_controller(host, level, controller, snap));
    }
    let signal = (0..length)
        .map(|i| signal_at(&*host, level, along(pos, axis, i)))
        .max()
        .unwrap_or(0);
    let throttle = fuel::throttle(signal);
    let fuel = fuel_in(&*host, snap);
    let generated = fuel::generated(
        EngineKind::Modular,
        fuel,
        length as u32,
        throttle,
        snap.upgrade,
        is_positive(facing),
    );
    let (tank, debt) = burn(
        snap,
        fuel,
        length as u32,
        throttle,
        snap.upgrade,
        overstressed(level, pos),
    );
    Some(Outcome {
        tank,
        debt,
        generated,
        clear_upgrade: false,
        shown: None,
    })
}

/// A segment that is not the controller: no generation of its own, its fuel and upgrade go to the
/// controller (`ModularDieselEngineBlockEntity.tick`, and its tank being the controller's).
fn pass_to_controller(
    host: &mut dyn ServerHost,
    level: LevelRef,
    controller: [i32; 3],
    snap: &Snapshot,
) -> Outcome {
    let mut tank = snap.tank.clone();
    if let Some(be) = host.block_entity(level, controller) {
        let data = be.data(&*host).unwrap_or_default();
        let ctrl_tank = read_tank(&data, 0);
        let moved = transfer(&tank, &ctrl_tank, ENGINE_TANK_MB);
        let mut update = Compound::new();
        if moved > 0 {
            let fluid = tank.0.clone();
            update.insert(
                "fluids".into(),
                make_tank_list(&[(fluid.as_deref(), ctrl_tank.1.max(0) + moved)]),
            );
            tank.1 -= moved;
            if tank.1 <= 0 {
                tank = (None, 0);
            }
        }
        let ctrl_upgrade = match data.get(&"Upgrade".into()) {
            Some(Tag::String(s)) => Upgrade::from_id(&s.to_string_lossy()),
            _ => Upgrade::None,
        };
        let mut give_back = false;
        if snap.upgrade != Upgrade::None {
            if ctrl_upgrade == Upgrade::None {
                update.insert("Upgrade".into(), Tag::String(snap.upgrade.id().into()));
            } else {
                give_back = true;
            }
        }
        if !update.is_empty() {
            let _ = be.merge_data(host, update);
        }
        if give_back && let Some(item) = snap.upgrade.item() {
            held::drop_at(host, level, controller, item, 1);
        }
    }
    Outcome {
        tank,
        debt: 0.0,
        generated: Generated::default(),
        clear_upgrade: snap.upgrade != Upgrade::None,
        shown: None,
    }
}

/// The shaft a Huge Diesel Engine drives: two blocks in front of it, turning on another axis.
pub fn huge_shaft(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Direction,
) -> Option<[i32; 3]> {
    let shaft = offset(pos, facing, 2);
    if !block_is(host, level, shaft, POWERED_SHAFT) {
        return None;
    }
    (axis_at(host, level, shaft)? != axis_index(facing)).then_some(shaft)
}

fn axis_of_property(s: &str) -> Option<usize> {
    match s {
        "x" => Some(0),
        "y" => Some(1),
        "z" => Some(2),
        _ => None,
    }
}

fn pos_key(pos: [i32; 3]) -> String {
    format!("{},{},{}", pos[0], pos[1], pos[2])
}

fn parse_pos_key(key: &str) -> Option<[i32; 3]> {
    let mut it = key.split(',').map(|n| n.parse::<i32>().ok());
    Some([it.next()??, it.next()??, it.next()??])
}

/// The engines a Powered Engine Shaft is told of: `(capacity per RPM, RPM)` each, by position
/// (`PoweredEngineShaftBlockEntity.engines`).
pub fn shaft_engines(nbt: &Compound) -> Vec<([i32; 3], f32, f32)> {
    let Some(Tag::Compound(engines)) = nbt.get(&"Engines".into()) else {
        return Vec::new();
    };
    engines
        .iter()
        .filter_map(|(key, tag)| {
            let pos = parse_pos_key(&key.to_string_lossy())?;
            let Tag::Compound(c) = tag else {
                return None;
            };
            Some((pos, f32_of(c, "Capacity"), f32_of(c, "Speed")))
        })
        .collect()
}

/// What a Powered Engine Shaft generates for its engines' figures.
pub fn shaft_generation(nbt: &Compound) -> Generated {
    let figures: Vec<(f32, f32)> = shaft_engines(nbt)
        .into_iter()
        .map(|(_, cap, speed)| (cap, speed))
        .collect();
    fuel::shaft_generated(&figures)
}

fn engine_entry(capacity: f32, speed: f32) -> Tag {
    Tag::Compound(Compound::from([
        ("Capacity".into(), float_tag(capacity)),
        ("Speed".into(), float_tag(speed)),
    ]))
}

/// What to merge into a shaft's data for it to know `engine` gives `contribution`; `None` when it
/// knows already. Merging adds to a compound and never takes from it, so an engine that gives
/// nothing any more keeps an entry of zeros.
fn engine_patch(
    shaft: &Compound,
    engine: [i32; 3],
    contribution: Option<(f32, f32)>,
) -> Option<Compound> {
    let given = |figures: &(f32, f32)| *figures != (0.0, 0.0);
    let known = shaft_engines(shaft)
        .into_iter()
        .find(|(pos, _, _)| *pos == engine)
        .map(|(_, capacity, speed)| (capacity, speed));
    if known.filter(given) == contribution.filter(given) {
        return None;
    }
    let (capacity, speed) = contribution.unwrap_or_default();
    let entry = Compound::from([(
        pos_key(engine).as_str().into(),
        engine_entry(capacity, speed),
    )]);
    Some(Compound::from([("Engines".into(), Tag::Compound(entry))]))
}

/// Tells the shaft at `shaft` what the engine at `engine` gives it (`update`/`removeGenerator`),
/// and the network when that changed.
fn tell_shaft(
    host: &mut dyn ServerHost,
    level: LevelRef,
    shaft: [i32; 3],
    engine: [i32; 3],
    contribution: Option<(f32, f32)>,
) {
    let Some(be) = host.block_entity(level, shaft) else {
        return;
    };
    let data = be.data(&*host).unwrap_or_default();
    let Some(patch) = engine_patch(&data, engine, contribution) else {
        return;
    };
    let _ = be.merge_data(host, patch);
    let _ = create_kinetics::refresh(host, level, shaft);
}

/// The Huge Diesel Engine: not a generator, it tells its Powered Engine Shaft what it gives.
fn tick_huge(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: Direction,
    snap: &Snapshot,
) -> Option<Outcome> {
    let fuel = fuel_in(&*host, snap);
    let throttle = fuel::throttle(signal_at(&*host, level, pos));
    power_shaft(host, level, pos, facing);
    let shaft = huge_shaft(&*host, level, pos, facing);
    let contribution = fuel::huge_contribution(fuel, throttle);
    let stressed = shaft.is_some_and(|s| overstressed(level, s));
    if let Some(shaft) = shaft {
        // It tells the shaft every tick, an overstressed one too; only its burning stops.
        tell_shaft(host, level, shaft, pos, contribution);
    }
    let (tank, debt) = if shaft.is_some() && contribution.is_some() {
        burn(snap, fuel, 1, throttle, snap.upgrade, stressed)
    } else {
        (snap.tank.clone(), snap.debt)
    };
    Some(Outcome {
        tank,
        debt,
        generated: Generated::default(),
        clear_upgrade: false,
        shown: Some((
            goggles::drives(contribution.filter(|_| shaft.is_some()), throttle),
            stressed,
        )),
    })
}

/// The Powered Engine Shaft forgets engines that are gone or no longer face it
/// (`HugeDieselEngineBlockEntity.remove`, `PoweredEngineShaftBlock.stillValid`).
struct ShaftTickPart;

#[mod_api::sunrise_part]
impl BlockPart for ShaftTickPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for ShaftTickPart {
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        submit_kinetic(host, event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, engines)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), shaft_engines(v.nbt())))
        else {
            return;
        };
        let host = event.subject.host();
        if !block_is(&*host, level, pos, POWERED_SHAFT) {
            return;
        }
        for (engine, _, _) in engines {
            if !drives_shaft(&*host, level, engine, pos) {
                tell_shaft(host, level, pos, engine, None);
            }
        }
        // `PoweredShaftBlock.tick`: with no engine facing it, it is Create's shaft again.
        let alone = SHAFT_SIDES.iter().all(|side| {
            let engine = offset(pos, *side, 2);
            level.block_state(&*host, engine).is_some() && !drives_shaft(&*host, level, engine, pos)
        });
        if alone {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            replace_shaft(host, level, pos, "create:shaft", flags);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        Some(goggles::update_tag(event.entity.nbt()))
    }
}

const SHAFT_SIDES: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// Whether the block at `engine` is a Huge Diesel Engine driving the shaft at `shaft`.
fn drives_shaft(host: &dyn Host, level: LevelRef, engine: [i32; 3], shaft: [i32; 3]) -> bool {
    block_is(host, level, engine, HUGE_DIESEL_ENGINE)
        && facing_at(host, level, engine).is_some_and(|facing| {
            offset(engine, facing, 2) == shaft
                && axis_at(host, level, shaft).is_some_and(|axis| axis != axis_index(facing))
        })
}

/// The axis of the block at `pos`, as [`axis_index`] counts them.
fn axis_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<usize> {
    level
        .block_state(host, pos)?
        .property(&host.block_states(), "axis")
        .ok()
        .flatten()
        .and_then(axis_of_property)
}

/// Puts shaft block `id` in place of the shaft at `pos`, on its axis and as waterlogged.
fn replace_shaft(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    flags: BlockUpdateFlags,
) {
    let (Some(old), Some(key)) = (level.block_state(&*host, pos), host.block_key(id)) else {
        return;
    };
    let next = {
        let facts = host.block_states();
        facts.default_state(key).ok().map(|mut next| {
            for name in ["axis", "waterlogged"] {
                if let Some(value) = old.property(&facts, name).ok().flatten()
                    && let Ok(set) = next.with(&facts, name, value)
                {
                    next = set;
                }
            }
            next
        })
    };
    if let Some(next) = next {
        let _ = level.set_block(host, pos, next, flags);
    }
}

/// Create's shaft two blocks in front of a Huge Diesel Engine, across its facing, becomes a
/// Powered Engine Shaft (`HugeDieselEngineBlock.onPlace`, and `ShaftBlockMixin` for a shaft placed
/// after the engine).
fn power_shaft(host: &mut dyn ServerHost, level: LevelRef, engine: [i32; 3], facing: Direction) {
    let shaft = offset(engine, facing, 2);
    if block_is(&*host, level, shaft, "create:shaft")
        && axis_at(&*host, level, shaft).is_some_and(|axis| axis != axis_index(facing))
    {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        replace_shaft(host, level, shaft, POWERED_SHAFT, flags);
    }
}

/// An engine of `kind` takes `upgrade` (`EngineUpgrades.canAddOn`).
pub fn can_take(kind: EngineKind, upgrade: Upgrade) -> bool {
    upgrade != Upgrade::None && upgrade.fits(kind)
}

fn target_engine_pos(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    kind: EngineKind,
) -> [i32; 3] {
    if kind != EngineKind::Modular {
        return pos;
    }
    let facing = state
        .property(&host.block_states(), "facing")
        .ok()
        .flatten()
        .and_then(create_kinetics::parse_direction);
    match facing {
        Some(f) => modular_extent(host, level, pos, axis_index(f)).0,
        None => pos,
    }
}

/// Installs `upgrade` onto the engine (or its modular controller) when none is installed yet,
/// consuming one item via `take_item` only if installation is valid.
pub fn try_install_upgrade(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    kind: EngineKind,
    upgrade: Upgrade,
    take_item: impl FnOnce(&mut dyn ServerHost) -> bool,
) -> bool {
    if !can_take(kind, upgrade) {
        return false;
    }
    let target = target_engine_pos(&*host, level, pos, state, kind);
    let Some(be) = host.block_entity(level, target) else {
        return false;
    };
    let data = be.data(&*host).unwrap_or_default();
    let existing = match data.get(&"Upgrade".into()) {
        Some(Tag::String(s)) => Upgrade::from_id(&s.to_string_lossy()),
        _ => Upgrade::None,
    };
    if existing != Upgrade::None {
        return false;
    }
    if !take_item(host) {
        return false;
    }
    let _ = be.merge_data(host, Compound::from([("Upgrade".into(), Tag::String(upgrade.id().into()))]));
    let _ = create_kinetics::refresh(host, level, target);
    true
}

/// Removes an installed upgrade from the engine (or its modular controller), returning it.
pub fn try_remove_upgrade(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    kind: EngineKind,
) -> Option<Upgrade> {
    let target = target_engine_pos(&*host, level, pos, state, kind);
    let be = host.block_entity(level, target)?;
    let data = be.data(&*host).unwrap_or_default();
    let existing = match data.get(&"Upgrade".into()) {
        Some(Tag::String(s)) => Upgrade::from_id(&s.to_string_lossy()),
        _ => Upgrade::None,
    };
    if existing == Upgrade::None {
        return None;
    }
    let _ = be.merge_data(host, Compound::from([("Upgrade".into(), Tag::String(Upgrade::None.id().into()))]));
    let _ = create_kinetics::refresh(host, level, target);
    Some(existing)
}

/// A placed Huge Diesel Engine takes the shaft in front of it ([`power_shaft`]).
struct HugeEngineBlockPart;

#[mod_api::sunrise_part]
impl BlockPart for HugeEngineBlockPart {
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(facing) = event
            .state
            .property(&host.block_states(), "facing")
            .ok()
            .flatten()
            .and_then(create_kinetics::parse_direction)
        else {
            return;
        };
        power_shaft(host, event.level, event.pos, facing);
    }
}

/// The diesel engines' pistons, one model for each tenth of their shaft's turn (`ENGINE_PISTONS_*`,
/// `MODULAR_ENGINE_PISTONS_*`, `ENGINE_PISTONS_VERTICAL_*`).
const PISTON_MODELS: [&str; 15] = [
    "createdieselgenerators:block/diesel_engine/pistons/pistons_0",
    "createdieselgenerators:block/diesel_engine/pistons/pistons_1",
    "createdieselgenerators:block/diesel_engine/pistons/pistons_2",
    "createdieselgenerators:block/diesel_engine/pistons/pistons_3",
    "createdieselgenerators:block/diesel_engine/pistons/pistons_4",
    "createdieselgenerators:block/diesel_engine/pistons/vertical_0",
    "createdieselgenerators:block/diesel_engine/pistons/vertical_1",
    "createdieselgenerators:block/diesel_engine/pistons/vertical_2",
    "createdieselgenerators:block/diesel_engine/pistons/vertical_3",
    "createdieselgenerators:block/diesel_engine/pistons/vertical_4",
    "createdieselgenerators:block/modular_diesel_engine/pistons/pistons_0",
    "createdieselgenerators:block/modular_diesel_engine/pistons/pistons_1",
    "createdieselgenerators:block/modular_diesel_engine/pistons/pistons_2",
    "createdieselgenerators:block/modular_diesel_engine/pistons/pistons_3",
    "createdieselgenerators:block/modular_diesel_engine/pistons/pistons_4",
];

/// The standalone models the engines draw.
pub fn partial_models() -> &'static [&'static str] {
    &PISTON_MODELS
}

/// The piston frame (0 to 4) for a shaft turned `angle` degrees (`DieselEngineRenderer`: the
/// turn, tripled, in tenths; out to frame 4 and back).
pub fn piston_frame(angle: f32) -> usize {
    let tenth = ((angle.abs() * 3.0) % 360.0 / 36.0) as usize;
    match tenth {
        9 | 2 => 1,
        8 | 3 => 2,
        7 | 4 => 3,
        6 | 5 => 4,
        _ => 0,
    }
}

/// `facing.toYRot()`.
fn y_rot(facing: Direction) -> f32 {
    match facing {
        Direction::West => 90.0,
        Direction::North => 180.0,
        Direction::East => 270.0,
        _ => 0.0,
    }
}

/// Draws the turning parts of the engines, the powered shaft, the pumpjack's crank and bearing,
/// the girder shaft and the burner, as upstream's renderers do (`DieselEngineRenderer`,
/// `ModularDieselEngineRenderer`, `ShaftRenderer`, `KineticBlockEntityRenderer`,
/// `NoShaftBearingRenderer`). Returns whether anything was drawn and whether the draw may be kept
/// (the pistons are picked frame by frame).
pub fn draw_kinetic(
    host: &dyn mod_api::ClientHost,
    event: &mut mod_api::BlockEntitySubmitEvent<'_>,
) -> (bool, bool) {
    use create_kinetics::TurnAxis;
    let pos = event.pos;
    let draw = &mut *event.draw;
    match event.block {
        DIESEL_ENGINE | LARGE_DIESEL_ENGINE => {
            let facing = create_kinetics::state_facing(host, event.state).unwrap_or(Direction::North);
            let axis = TurnAxis::of(facing);
            let rpm = create_kinetics::client_rpm(host, pos);
            let shaft = create_kinetics::draw_shaft(host, draw, pos, axis, rpm);
            let frame = piston_frame(create_kinetics::turned_angle(draw, pos, axis, false, rpm));
            draw.push();
            let model = if event.block == LARGE_DIESEL_ENGINE {
                draw.rotate_about([0.0, 1.0, 0.0], y_rot(facing), [0.5; 3]);
                PISTON_MODELS[10 + frame]
            } else if axis == TurnAxis::Y {
                let down = facing == Direction::Down;
                draw.rotate_about([0.0, 1.0, 0.0], if down { 180.0 } else { 270.0 }, [0.5; 3]);
                if down {
                    draw.rotate_about([0.0, 0.0, 1.0], 180.0, [0.5; 3]);
                }
                PISTON_MODELS[5 + frame]
            } else {
                draw.rotate_about([0.0, 1.0, 0.0], y_rot(facing), [0.5; 3]);
                PISTON_MODELS[frame]
            };
            let pistons = create_kinetics::draw_model(draw, model, pos);
            draw.pop();
            (shaft | pistons, rpm == 0.0)
        }
        POWERED_SHAFT => {
            let axis = create_kinetics::state_axis(host, event.state).unwrap_or(TurnAxis::X);
            let rpm = create_kinetics::client_rpm(host, pos);
            let drew =
                create_kinetics::draw_own_turning(host, draw, pos, event.state, axis, false, rpm);
            (drew, true)
        }
        crate::machines::PUMPJACK_BEARING | crate::machines::PUMPJACK_BEARING_B => {
            // At rest: the bearing's angle is its contraption's, which isn't ported.
            let facing = create_kinetics::state_facing(host, event.state).unwrap_or(Direction::Up);
            let state = format!(
                "create:part_bearing_top[facing={}]",
                create_kinetics::direction_name(facing)
            );
            (create_kinetics::draw_state(host, draw, &state, pos), true)
        }
        HUGE_DIESEL_ENGINE | crate::machines::CHEMICAL_TURRET => (false, true),
        _ => (create_kinetics::draw_shaft_through(host, draw, pos), true),
    }
}

/// Submits [`draw_kinetic`]'s draw, kept unless it is picked frame by frame or flashing.
pub fn submit_kinetic(host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) {
    let (drew, keep) = draw_kinetic(host, event);
    if drew && keep {
        create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
    }
}

/// Registers the engines' and the shaft's block and block entity parts.
pub fn register_parts(
    r: &mut dyn mod_api::Registrar,
    engine_be: &mod_api::BlockEntityTypeKey,
    kinetic_be: &mod_api::BlockEntityTypeKey,
) {
    let huge_k = r.block_key(HUGE_DIESEL_ENGINE);
    r.block_part(huge_k, HugeEngineBlockPart);
    let _ = r.block_entity_part(engine_be, EngineTickPart);
    let _ = r.block_entity_part(kinetic_be, ShaftTickPart);
}

#[cfg(not(test))]
pub fn register_kinetic_parts(
    r: &mut dyn mod_api::Registrar,
    engine_be: &mod_api::BlockEntityTypeKey,
    kinetic_be: &mod_api::BlockEntityTypeKey,
) {
    use create::api::kinetics::{Axis, KineticPart, register_part};

    fn generating(part: KineticPart, data: &Compound) -> KineticPart {
        let rpm = f32_of(data, "GenRpm");
        let capacity = f32_of(data, "GenCap");
        if rpm != 0.0 && capacity > 0.0 {
            part.generating(rpm, capacity)
        } else {
            part
        }
    }

    // The Diesel Engine: `hasShaftTowards` on both ends of its facing axis, `getRotationAxis` that axis.
    // The Modular Diesel Engine: the same along its horizontal facing; only its controller generates.
    for id in [DIESEL_ENGINE, LARGE_DIESEL_ENGINE] {
        let _ = register_part(r, id, engine_be, |q| {
            let facing = q
                .property("facing")
                .and_then(create_kinetics::parse_direction)
                .unwrap_or(Direction::North);
            let part = KineticPart::shaft(create_kinetics::axis_of_direction(facing));
            Some(generating(part, q.data))
        });
    }

    // The Powered Engine Shaft is a shaft that generates what its Huge Diesel Engines tell it.
    let _ = register_part(r, POWERED_SHAFT, kinetic_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let part = KineticPart::shaft(axis);
        let g = shaft_generation(q.data);
        if g.rpm > 0.0 && g.capacity > 0.0 {
            Some(part.generating(g.rpm, g.capacity))
        } else {
            Some(part)
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tank(f: &str, n: i32) -> (Option<String>, i32) {
        (Some(f.to_owned()), n)
    }

    #[test]
    fn pistons_go_out_to_frame_four_and_back_each_tenth_of_a_turn() {
        let frames: Vec<usize> = (0..12).map(|i| piston_frame(i as f32 * 12.0)).collect();
        assert_eq!(frames, [0, 0, 1, 2, 3, 4, 4, 3, 2, 1, 0, 0]);
        assert_eq!(piston_frame(-24.0), piston_frame(24.0));
    }

    #[test]
    fn engines_are_told_apart_and_turn_the_way_they_face() {
        assert_eq!(kind_of(DIESEL_ENGINE), Some(EngineKind::Normal));
        assert_eq!(kind_of(LARGE_DIESEL_ENGINE), Some(EngineKind::Modular));
        assert_eq!(kind_of(HUGE_DIESEL_ENGINE), Some(EngineKind::Huge));
        assert_eq!(kind_of("create:shaft"), None);
        for d in [Direction::Up, Direction::East, Direction::South] {
            assert!(is_positive(d));
        }
        for d in [Direction::Down, Direction::West, Direction::North] {
            assert!(!is_positive(d));
        }
        assert_eq!(offset([1, 2, 3], Direction::West, 2), [-1, 2, 3]);
        assert_eq!(along([1, 2, 3], 2, -1), [1, 2, 2]);
        assert_eq!(axis_index(Direction::Down), 1);
    }

    #[test]
    fn burning_drains_a_millibucket_every_twenty_ticks_until_empty() {
        let mut snap = Snapshot {
            tank: tank("createdieselgenerators:diesel", 2),
            ..Snapshot::default()
        };
        let mut ticks = 0;
        while snap.tank.1 > 0 && ticks < 1_000 {
            let (t, d) = burn(&snap, Some(fuel::DIESEL), 1, 1.0, Upgrade::None, false);
            snap.tank = t;
            snap.debt = d;
            ticks += 1;
        }
        assert_eq!(snap.tank, (None, 0));
        // 0.05 mB a tick: two mB take about forty ticks.
        assert!((39..=41).contains(&ticks), "{ticks}");
        assert_eq!(snap.debt, 0.0);
    }

    #[test]
    fn an_overstressed_or_unthrottled_engine_burns_nothing() {
        let snap = Snapshot {
            tank: tank("createdieselgenerators:diesel", 500),
            debt: 0.5,
            ..Snapshot::default()
        };
        let (t, d) = burn(&snap, Some(fuel::DIESEL), 1, 1.0, Upgrade::None, true);
        assert_eq!((t, d), (snap.tank.clone(), 0.5));
        // Full redstone: throttle 0, so no fuel throttle either.
        let (t, d) = burn(&snap, Some(fuel::DIESEL), 1, fuel::throttle(15), Upgrade::None, false);
        assert_eq!((t, d), (snap.tank.clone(), 0.5));
        let (t, _) = burn(&snap, None, 1, 1.0, Upgrade::None, false);
        assert_eq!(t, snap.tank);
    }

    #[test]
    fn a_throttled_engine_burns_slower_and_a_longer_one_faster() {
        let full = fuel::burn_per_tick(fuel::DIESEL, 1, 1.0, Upgrade::None);
        let third = fuel::burn_per_tick(fuel::DIESEL, 1, fuel::throttle(10), Upgrade::None);
        assert!(third < full);
        assert!((third - 0.05 * (0.25 + 0.75 / 3.0)).abs() < 1e-6);
        let long = fuel::burn_per_tick(fuel::DIESEL, 5, 1.0, Upgrade::None);
        assert!((long - 5.0 * full).abs() < 1e-6);
    }

    #[test]
    fn a_segment_hands_its_fuel_to_the_controller_up_to_its_room() {
        let own = tank("a:diesel", 300);
        assert_eq!(transfer(&own, &(None, 0), 1_000), 300);
        assert_eq!(transfer(&own, &tank("a:diesel", 900), 1_000), 100);
        assert_eq!(transfer(&own, &tank("a:diesel", 1_000), 1_000), 0);
        assert_eq!(transfer(&own, &tank("a:ethanol", 10), 1_000), 0);
        assert_eq!(transfer(&(None, 0), &(None, 0), 1_000), 0);
    }

    #[test]
    fn the_shaft_adds_its_engines_figures_from_its_saved_data() {
        let mut engines = Compound::new();
        engines.insert("1,64,-2".into(), engine_entry(73.0, 224.0));
        engines.insert("5,64,-2".into(), engine_entry(32.0, 192.0));
        let mut nbt = Compound::new();
        nbt.insert("Engines".into(), Tag::Compound(engines));
        let mut found = shaft_engines(&nbt);
        found.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], ([1, 64, -2], 73.0, 224.0));
        let g = shaft_generation(&nbt);
        assert_eq!(g.rpm, 224.0);
        assert_eq!(g.capacity, 105.0);
        assert_eq!(shaft_generation(&Compound::new()), Generated::default());
        assert_eq!(parse_pos_key(&pos_key([-3, 70, 8])), Some([-3, 70, 8]));
        assert_eq!(parse_pos_key("1,2"), None);
    }

    /// `/data merge`, as the game merges a block entity's data: compounds are merged key by key.
    fn merge(into: &mut Compound, patch: &Compound) {
        for (key, value) in patch.iter() {
            if let (Tag::Compound(new), Some(Tag::Compound(old))) = (value, into.get_mut(key)) {
                merge(old, new);
            } else {
                into.insert(key.clone(), value.clone());
            }
        }
    }

    #[test]
    fn a_shaft_stops_generating_for_an_engine_that_gives_nothing_any_more() {
        let mut shaft = Compound::new();
        let (a, b) = ([0, 64, 0], [4, 64, 0]);
        for (engine, figures) in [(a, (73.0, 224.0)), (b, (32.0, 192.0))] {
            let patch = engine_patch(&shaft, engine, Some(figures)).expect("news to the shaft");
            merge(&mut shaft, &patch);
            assert_eq!(engine_patch(&shaft, engine, Some(figures)), None, "told once");
        }
        assert_eq!(shaft_generation(&shaft).capacity, 105.0);
        let patch = engine_patch(&shaft, a, None).expect("news to the shaft");
        merge(&mut shaft, &patch);
        assert_eq!(engine_patch(&shaft, a, None), None, "told once");
        let left = shaft_generation(&shaft);
        assert_eq!((left.rpm, left.capacity), (192.0, 32.0));
        let patch = engine_patch(&shaft, b, None).expect("news to the shaft");
        merge(&mut shaft, &patch);
        assert_eq!(shaft_generation(&shaft), Generated::default());
        assert_eq!(engine_patch(&Compound::new(), a, None), None);
    }

    #[test]
    fn the_turbocharger_fits_two_of_the_three_engines() {
        assert!(can_take(EngineKind::Normal, Upgrade::Turbocharger));
        assert!(can_take(EngineKind::Modular, Upgrade::Turbocharger));
        assert!(!can_take(EngineKind::Huge, Upgrade::Turbocharger));
        assert!(can_take(EngineKind::Huge, Upgrade::Silencer));
        assert!(!can_take(EngineKind::Normal, Upgrade::None));
    }
}
