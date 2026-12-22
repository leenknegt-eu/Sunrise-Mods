//! The reactor controller and the multiblock it drives.
//!
//! Ported from `ReactorControllerBlock`/`BlockEntity`, `ReactorAssembler`,
//! `ReactorPattern` and the controller services. The simulation itself lives
//! in [`crate::reactor::sim`]; this file reads the world into it and applies
//! its answers.
//!
//! The assembled flag is a block-state property as upstream has it. Assembly
//! is decided where the multiblock parts can write it (their `on_place`),
//! and the controller's tick persists the structure it finds; a controller
//! tick also revalidates an assembled reactor every 20 ticks, where upstream
//! is told by each part's removal.

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart, BlockUpdateFlags,
    Compound, Host, HostBlockStates, HostSide, HostTransaction, InteractionResult, ItemStack,
    LevelRef, OnPlaceEvent, ServerHost, SoundSource, Tag, UseItemOnEvent, UseWithoutItemEvent,
};

use super::display::{self, Figures};
use super::logic;
use super::pattern::{self, Direction, ReactorBlocks};
use super::sim::{ReactorSim, TickFacts};

/// The controller's blueprint slot.
const BLUEPRINT_SLOT: u32 = 0;

/// The saved data of the controller, with upstream's key names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    pub size: i32,
    pub facing: Option<String>,
    /// `[min_x, max_x, min_y, max_y, min_z, max_z]`.
    pub bounds: Option<[i32; 6]>,
    pub inputs: Vec<[i32; 3]>,
    pub outputs: Vec<[i32; 3]>,
    pub fluid_inputs: Vec<[i32; 3]>,
    pub alarms: Vec<[i32; 3]>,
    pub frame_min_y: Option<i32>,
    pub frame_max_y: Option<i32>,
    pub cycle: Option<Compound>,
}

/// Vanilla's `BlockPos.asLong`.
pub fn pack_pos([x, y, z]: [i32; 3]) -> i64 {
    ((i64::from(x) & 0x3FF_FFFF) << 38)
        | ((i64::from(z) & 0x3FF_FFFF) << 12)
        | (i64::from(y) & 0xFFF)
}

/// Vanilla's `BlockPos.getX`.
pub fn unpack_pos(packed: i64) -> [i32; 3] {
    let x = (packed >> 38) as i32;
    let y = ((packed << 52) >> 52) as i32;
    let z = ((packed << 26) >> 38) as i32;
    [x, y, z]
}

fn read_positions(c: &Compound, key: &str) -> Vec<[i32; 3]> {
    match c.get(&key.into()) {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|entry| match entry.get("p") {
                Some(Tag::Long(packed)) => Some(unpack_pos(*packed)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn write_positions(c: &mut Compound, key: &str, positions: &[[i32; 3]]) {
    let list = positions
        .iter()
        .map(|pos| {
            let mut entry = Compound::new();
            entry.insert("p".into(), Tag::Long(pack_pos(*pos)));
            Tag::Compound(entry)
        })
        .collect();
    c.insert(key.into(), Tag::List(list));
}

impl Saved {
    /// Read the controller's saved data.
    pub fn read(c: &Compound) -> Self {
        let int = |key: &str| match c.get(&key.into()) {
            Some(Tag::Int(n)) => Some(*n),
            _ => None,
        };
        let bounds = match c.get(&"reactorPose".into()) {
            Some(Tag::IntArray(values)) if values.len() == 6 => Some([
                values[0], values[1], values[2], values[3], values[4], values[5],
            ]),
            _ => None,
        };
        Self {
            size: int("reactorSize").unwrap_or(0),
            facing: match c.get(&"reactorFacing".into()) {
                Some(Tag::String(s)) => Some(s.to_string_lossy()),
                _ => None,
            },
            bounds,
            inputs: read_positions(c, "ReactorInput"),
            outputs: read_positions(c, "ReactorOutputs"),
            fluid_inputs: read_positions(c, "ReactorInputFluid"),
            alarms: read_positions(c, "ReactorAlarms"),
            frame_min_y: int("frameColumnMinY"),
            frame_max_y: int("frameColumnMaxY"),
            cycle: match c.get(&"cycleManager".into()) {
                Some(Tag::Compound(cycle)) => Some(cycle.clone()),
                _ => None,
            },
        }
    }

    /// The saved data as a compound of upstream's keys.
    pub fn to_data(&self) -> Compound {
        let mut c = Compound::new();
        c.insert("reactorSize".into(), Tag::Int(self.size));
        c.insert(
            "reactorFacing".into(),
            Tag::String(self.facing.clone().unwrap_or_default().as_str().into()),
        );
        if let Some(b) = self.bounds {
            c.insert(
                "reactorPose".into(),
                Tag::IntArray(vec![b[0], b[1], b[2], b[3], b[4], b[5]]),
            );
        }
        write_positions(&mut c, "ReactorInput", &self.inputs);
        write_positions(&mut c, "ReactorOutputs", &self.outputs);
        write_positions(&mut c, "ReactorInputFluid", &self.fluid_inputs);
        write_positions(&mut c, "ReactorAlarms", &self.alarms);
        if let Some(y) = self.frame_min_y {
            c.insert("frameColumnMinY".into(), Tag::Int(y));
        }
        if let Some(y) = self.frame_max_y {
            c.insert("frameColumnMaxY".into(), Tag::Int(y));
        }
        if let Some(cycle) = &self.cycle {
            c.insert("cycleManager".into(), Tag::Compound(cycle.clone()));
        }
        c
    }

    /// What is left once the multiblock is broken.
    pub fn disassembled(&self) -> Self {
        Self {
            cycle: self.cycle.clone(),
            ..Self::default()
        }
    }

    /// The reactor facing as a pattern direction.
    pub fn facing(&self) -> Option<Direction> {
        self.facing.as_deref().and_then(Direction::from_str)
    }

    /// Whether `pos` is inside the assembled reactor.
    pub fn in_range(&self, pos: [i32; 3]) -> bool {
        self.bounds.is_some_and(|b| pattern::inside(b, pos))
    }

    /// The simulation this saved data restores: the heat from the blueprint
    /// and the consumption cycle timers from `cycleManager`.
    pub fn restore_sim(&self, blueprint_heat: i32) -> ReactorSim {
        let mut sim = ReactorSim::new();
        sim.heat = blueprint_heat;
        if let Some(cycle) = &self.cycle {
            sim.cycle = crate::reactor::sim::ConsumptionCycle::read(cycle);
        }
        sim
    }
}

/// The block ids of the reactor's own blocks.
pub fn reactor_blocks() -> ReactorBlocks {
    ReactorBlocks::of_mod("createnuclear")
}

/// `ReactorPattern.findControllerPos`: scan the 19x11x19 box around the part
/// for controllers, assembling (or disassembling) as upstream does.
///
/// `on_place` can only write blocks, not block-entity data, so assembly sets
/// the controller's `assembled` property and the controller's tick persists
/// the structure.
pub fn find_controller(level: &mut dyn mod_api::LevelWriteHost, part_pos: [i32; 3], first: bool) {
    let blocks = reactor_blocks();
    let mut candidates = Vec::new();
    {
        let view: &dyn mod_api::LevelHost = &*level;
        let (min, max) = pattern::controller_search_box(part_pos);
        for y in min[1]..=max[1] {
            for x in min[0]..=max[0] {
                for z in min[2]..=max[2] {
                    let pos = [x, y, z];
                    let Some(state) = view.block_state(pos) else {
                        continue;
                    };
                    if view.state_block(state) == Some(super::blocks::CONTROLLER) {
                        candidates.push(pos);
                    }
                }
            }
        }
    }

    for controller in candidates {
        let Some(entity) = level.block_entity(controller) else {
            continue;
        };
        let view: &dyn mod_api::LevelHost = &*level;
        let in_range = view
            .block_entity_data(entity)
            .map(|data| Saved::read(&data).in_range(part_pos))
            .unwrap_or(false);
        let states = view.block_states();
        let assembled = level
            .block_state(controller)
            .and_then(|state| state.property(&states, "assembled").ok().flatten())
            .map(|value| value == "true")
            .unwrap_or(false);
        let matches = {
            let view: &dyn mod_api::LevelHost = &*level;
            let at = |p: [i32; 3]| {
                view.block_state(p)
                    .and_then(|state| view.state_block(state).map(str::to_owned))
            };
            pattern::find_structure(&blocks, &at, controller).is_some()
        };
        if first {
            if (in_range || !assembled) && matches {
                let _ = level.set_block_property(
                    controller,
                    "assembled",
                    "true",
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
        } else if in_range && assembled && !matches {
            let _ = level.set_block_property(
                controller,
                "assembled",
                "false",
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
        }
        if in_range {
            return;
        }
    }
}

/// Persist an assembled reactor's structure: size, facing, bounds and the IO
/// blocks on the shell. Returns the saved data, or `None` when the pattern
/// doesn't match.
pub fn scan_structure(
    host: &mut dyn ServerHost,
    level: LevelRef,
    controller_pos: [i32; 3],
) -> Option<Saved> {
    let blocks = reactor_blocks();
    let matched = {
        let host: &dyn Host = &*host;
        let at = |p: [i32; 3]| {
            level
                .block_state(host, p)
                .and_then(|state| state.block().id(host).map(str::to_owned))
        };
        pattern::find_structure(&blocks, &at, controller_pos)?
    };
    let bounds = pattern::structure_bound(controller_pos, matched.size, matched.facing);

    let mut saved = Saved {
        size: matched.size,
        facing: Some(matched.facing.as_str().to_owned()),
        bounds: Some(bounds),
        ..Saved::default()
    };

    let mut frame_min_y = i32::MAX;
    let mut frame_max_y = i32::MIN;
    let [min_x, max_x, min_y, max_y, min_z, max_z] = bounds;
    for y in min_y..=max_y {
        let y_boundary = y == min_y || y == max_y;
        for x in min_x..=max_x {
            let x_boundary = x == min_x || x == max_x;
            for z in min_z..=max_z {
                let z_boundary = z == min_z || z == max_z;
                if !(y_boundary || x_boundary || z_boundary) {
                    continue;
                }
                let pos = [x, y, z];
                let host: &dyn Host = &*host;
                let Some(state) = level.block_state(host, pos) else {
                    continue;
                };
                let Some(id) = state.block().id(host).map(str::to_owned) else {
                    continue;
                };
                let offset = [
                    x - controller_pos[0],
                    y - controller_pos[1],
                    z - controller_pos[2],
                ];
                match id.as_str() {
                    super::blocks::OUTPUT => saved.outputs.push(offset),
                    super::blocks::ROD_INPUT => saved.inputs.push(offset),
                    super::blocks::FLUID_INPUT => saved.fluid_inputs.push(offset),
                    super::blocks::ALARM => saved.alarms.push(offset),
                    super::blocks::FRAME => {
                        frame_min_y = frame_min_y.min(y);
                        frame_max_y = frame_max_y.max(y);
                    }
                    _ => {}
                }
            }
        }
    }
    if frame_min_y != i32::MAX {
        saved.frame_min_y = Some(frame_min_y);
        saved.frame_max_y = Some(frame_max_y);
    }
    Some(saved)
}

/// The SDK's `BlockPos` as the tuple the reactor's pure code uses.
fn to_array(pos: mod_api::BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Brings the outputs of a reactor to a stop.
fn stop_outputs(
    host: &mut dyn ServerHost,
    level: LevelRef,
    controller: [i32; 3],
    outputs: &[[i32; 3]],
) {
    for offset in outputs {
        let pos = add(controller, *offset);
        if let Some(output) = host.block_entity(level, pos) {
            let _ = output.merge_data_quiet(
                host,
                Compound::from([("generatedSpeed".into(), Tag::Int(0))]),
            );
            crate::create_api::refresh_output(host, level, pos);
        }
    }
}

/// `ReactorAssembler.disassemble`: the parts are let go, the outputs and alarms with them. The
/// rods' lifetimes stay with the controller.
fn disassemble(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], saved: &Saved) -> Saved {
    stop_outputs(host, level, pos, &saved.outputs);
    for offset in &saved.alarms {
        let at = add(pos, *offset);
        let alarm = level
            .block_state(&*host, at)
            .is_some_and(|state| state.block().id(&*host) == Some(super::blocks::ALARM));
        if alarm {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block_property(host, at, "powered", "false", flags);
        }
    }
    level.play_sound(
        host,
        "createnuclear:reactor/assembly_disassembly/motor_disassemble",
        pos.map(|v| f64::from(v) + 0.5),
        SoundSource::Blocks,
        1.0,
        1.0,
        None,
    );
    saved.disassembled()
}

/// The controller block and its block entity.
pub struct ControllerPart;

#[mod_api::sunrise_part]
impl BlockPart for ControllerPart {
    /// `ReactorControllerBlock.setPlacedBy`: assemble when placed.
    fn on_place(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut OnPlaceEvent) {
        find_controller(level, to_array(event.pos), true);
    }

    /// `ReactorControllerBlock.neighborChanged`: an assembled reactor whose
    /// neighbour changed is checked for a break.
    fn neighbor_changed(
        &self,
        level: &mut dyn mod_api::LevelWriteHost,
        event: &mut mod_api::NeighborChangedEvent,
    ) {
        let assembled = {
            let states = level.block_states();
            event.state.property(&states, "assembled").ok().flatten() == Some("true")
        };
        if assembled {
            find_controller(level, to_array(event.pos), false);
        }
    }

    /// `ReactorControllerBlock.useItemOn`: the blueprint goes in, or comes out.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let current = entity.item_slot(&*host, BLUEPRINT_SLOT).ok().flatten();
        // A controller that holds a blueprint passes what is in the hand, a display link say.
        if current.is_some() {
            return None;
        }

        // With a blueprint in hand and an empty slot, insert it.
        if let Some(stack) = click.stack
            && super::blocks::controller_accepts(stack, &*host)
        {
            let data = stack.get(&crate::components::BlueprintComponent);
            if data.is_some_and(|data| data.has_rods()) {
                let player = host.player(click.player)?;
                let hand = click.hand;
                let stack = stack.clone();
                let _ = host.transaction(|host, tx| -> Result<(), ()> {
                    entity
                        .set_item_slot(host, tx, BLUEPRINT_SLOT, Some(stack))
                        .map_err(|_| ())?;
                    if let Some(living) = host.living(player.entity()) {
                        let _ = living.set_hand_item(host, hand, None);
                    }
                    Ok(())
                });
                level.play_sound(
                    host,
                    "createnuclear:reactor/activation",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    2.0,
                    1.0,
                    None,
                );
                return Some(InteractionResult::Success);
            }
        }
        Some(InteractionResult::Success)
    }

    /// `ReactorControllerBlock.useItemOn` with an empty hand: take the blueprint back.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let entity = host.block_entity(level, click.pos)?;
        let stack = entity.item_slot(&*host, BLUEPRINT_SLOT).ok().flatten()?;
        let player = host.player(click.player)?;
        let hand = click.hand;

        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            entity
                .set_item_slot(host, tx, BLUEPRINT_SLOT, None)
                .map_err(|_| ())?;
            if let Some(living) = host.living(player.entity()) {
                let _ = living.set_hand_item(host, hand, Some(stack.clone()));
            }
            Ok(())
        });
        // Blueprint removed: the multiblock stays assembled but stops.
        let outputs = entity
            .data(&*host)
            .map(|data| Saved::read(&data).outputs)
            .unwrap_or_default();
        stop_outputs(host, level, click.pos, &outputs);
        level.play_sound(
            host,
            "createnuclear:reactor/shut_off",
            [
                f64::from(click.pos[0]) + 0.5,
                f64::from(click.pos[1]) + 0.5,
                f64::from(click.pos[2]) + 0.5,
            ],
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(InteractionResult::Success)
    }
}

// ---------------------------------------------------------------------------
// The controller's tick
// ---------------------------------------------------------------------------

/// The per-instance simulation state. Upstream keeps it in block-entity
/// fields, so a reload resets it (the meltdown countdown included); the map is
/// keyed by the block entity's identity and cleared when it unloads.
static SIMS: std::sync::Mutex<
    Option<std::collections::HashMap<mod_api::BlockEntityRef, ReactorSim>>,
> = std::sync::Mutex::new(None);

fn sims() -> std::sync::MutexGuard<
    'static,
    Option<std::collections::HashMap<mod_api::BlockEntityRef, ReactorSim>>,
> {
    SIMS.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

type Place = (mod_api::DimensionKey, [i32; 3]);

/// The loaded controllers and the box of each one's reactor, for what asks from another block.
static REACTORS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<Place, Option<[i32; 6]>>>,
> = std::sync::LazyLock::new(Default::default);

fn reactors() -> std::sync::MutexGuard<'static, std::collections::HashMap<Place, Option<[i32; 6]>>>
{
    REACTORS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The controller at a block, or of the assembled reactor the block is part of
/// (`MultiblockHelpers.getControllerForPart`).
pub fn controller_of(dimension: mod_api::DimensionKey, pos: [i32; 3]) -> Option<[i32; 3]> {
    let reactors = reactors();
    if reactors.contains_key(&(dimension, pos)) {
        return Some(pos);
    }
    reactors
        .iter()
        .find(|((at, _), bounds)| {
            *at == dimension && bounds.is_some_and(|bounds| pattern::inside(bounds, pos))
        })
        .map(|((_, controller), _)| *controller)
}

/// Drop one controller's simulation when its block entity goes.
pub fn forget_sim(handle: mod_api::BlockEntityRef) {
    if let Some(map) = sims().as_mut() {
        map.remove(&handle);
    }
}

/// Drop every simulation (world closed).
pub fn forget_all_sims() {
    *sims() = None;
    reactors().clear();
}

/// What the tick read from the resident block entity.
struct Snapshot {
    handle: mod_api::BlockEntityRef,
    pos: [i32; 3],
    level: LevelRef,
    state: mod_api::BlockState,
    saved: Saved,
    /// The figures last kept, and sent, for displays.
    shown: Option<Figures>,
    blueprint: Option<ItemStack>,
}

/// What the tick writes back.
struct Outcome {
    data: Compound,
    blueprint: Option<ItemStack>,
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ControllerPart {
    /// `ReactorControllerBlockEntity.tick`.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(snapshot) = event.subject.with_view(|v| Snapshot {
            handle: v.handle(),
            pos: v.position(),
            level: v.level(),
            state: v.state(),
            saved: Saved::read(v.nbt()),
            shown: Figures::read(v.nbt()),
            blueprint: v.item_slot(BLUEPRINT_SLOT).and_then(|s| s.to_owned()),
        }) else {
            return;
        };
        let outcome = {
            let host = event.subject.host();
            tick_world(host, &snapshot)
        };
        if let Some(outcome) = outcome {
            let shown = outcome.data.get(&display::KEY.into()).is_some();
            event.subject.with_view(|mut v| {
                // A broken reactor has no box: an old one must not outlive it.
                if outcome.data.get(&"reactorPose".into()).is_none() {
                    v.set_nbt("reactorPose".into(), None);
                }
                for (key, tag) in outcome.data {
                    v.set_nbt(key, Some(tag));
                }
                if let Some(stack) = outcome.blueprint {
                    let _ = v.set_item_slot(BLUEPRINT_SLOT, Some(stack));
                }
            });
            if shown {
                let _ = snapshot
                    .level
                    .send_block_updated(event.subject.host(), snapshot.pos);
            }
        }
    }

    /// The client gets the figures goggles show.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let shown = event.entity.nbt().get(&display::KEY.into())?.clone();
        Some(Compound::from([(display::KEY.into(), shown)]))
    }

    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        if let Some(dimension) = level.dimension() {
            reactors().remove(&(dimension, to_array(event.pos)));
        }
    }

    /// `ReactorControllerInventory.isItemValid`: only a blueprint enters slot 0.
    fn can_place_item(&self, event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        if event.slot != 0 {
            return Some(false);
        }
        Some(super::blocks::is_blueprint_item(event.stack.item()))
    }

    /// Release the simulation with the block entity.
    fn on_chunk_unloaded(&self, host: HostSide, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        forget_sim(event.block_entity);
        if let HostSide::Server(host) = host
            && let Some(level) = host.level(host.dimension())
        {
            reactors().remove(&(level.dimension(), event.pos));
        }
    }
}

/// One server tick of the controller: assembly persistence, then the reactor.
fn tick_world(host: &mut dyn ServerHost, snapshot: &Snapshot) -> Option<Outcome> {
    let pos = snapshot.pos;
    let level = snapshot.level;
    let (assembled, active) = {
        let facts = host.block_states();
        let assembled = snapshot.state.property(&facts, "assembled").ok().flatten() == Some("true");
        let active = snapshot.state.property(&facts, "active").ok().flatten() == Some("true");
        (assembled, active)
    };
    let game_time = level.game_time(&*host).unwrap_or(0);
    let mut saved = snapshot.saved.clone();

    // A block beside the controller that changed can have broken the reactor since.
    if !assembled && saved.bounds.is_some() {
        saved = disassemble(host, level, pos, &saved);
    }
    // The structure is persisted once the parts have flagged it assembled.
    if assembled && saved.bounds.is_none() {
        match scan_structure(host, level, pos) {
            Some(scanned) => {
                saved = scanned;
                // `ReactorAssembler.assemble`'s cue, only on the transition.
                level.play_sound(
                    host,
                    "createnuclear:reactor/assembly_disassembly/motor_assemble",
                    [
                        f64::from(pos[0]) + 0.5,
                        f64::from(pos[1]) + 0.5,
                        f64::from(pos[2]) + 0.5,
                    ],
                    SoundSource::Blocks,
                    1.0,
                    1.0,
                    None,
                );
            }
            None => {
                let _ = level.set_block_property(
                    host,
                    pos,
                    "assembled",
                    "false",
                    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                );
            }
        }
    }
    // Upstream hears each part's removal and each IO block's placement; a
    // full rescan once a second is the event-free equivalent, and it also
    // keeps the tracked IO lists current.
    if assembled && saved.bounds.is_some() && game_time % 20 == 0 {
        let rescan = scan_structure(host, level, pos);
        let Some(scanned) = rescan else {
            let _ = level.set_block_property(
                host,
                pos,
                "assembled",
                "false",
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
            return Some(Outcome {
                data: disassemble(host, level, pos, &saved).to_data(),
                blueprint: None,
            });
        };
        let structure_changed = scanned.size != saved.size
            || scanned.facing != saved.facing
            || scanned.bounds != saved.bounds
            || scanned.inputs != saved.inputs
            || scanned.outputs != saved.outputs
            || scanned.fluid_inputs != saved.fluid_inputs
            || scanned.alarms != saved.alarms
            || scanned.frame_min_y != saved.frame_min_y
            || scanned.frame_max_y != saved.frame_max_y;
        if structure_changed {
            saved.size = scanned.size;
            saved.facing = scanned.facing;
            saved.bounds = scanned.bounds;
            saved.inputs = scanned.inputs;
            saved.outputs = scanned.outputs;
            saved.fluid_inputs = scanned.fluid_inputs;
            saved.alarms = scanned.alarms;
            saved.frame_min_y = scanned.frame_min_y;
            saved.frame_max_y = scanned.frame_max_y;
        }
    }

    reactors().insert((level.dimension(), pos), saved.bounds);

    // The blueprint and its stored heat.
    let (blueprint_data, blueprint_heat) = match snapshot.blueprint.as_ref() {
        Some(stack) => (
            stack.get(&crate::components::BlueprintComponent),
            stack
                .get(&crate::components::HeatComponent)
                .unwrap_or(0.0)
                .round() as i32,
        ),
        None => (None, 0),
    };

    // Rods held by the input blocks.
    let mut available: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    for off in &saved.inputs {
        let p = add(pos, *off);
        let Some(entity) = host.block_entity(level, p) else {
            continue;
        };
        if let Ok(Some(stack)) = entity.item_slot(&*host, 0)
            && let Some(id) = stack.item().id(&*host)
        {
            *available.entry(id.to_owned()).or_insert(0) += stack.count() as i32;
        }
    }

    // The first loaded coolant, and what all inputs hold.
    let mut fluid = None;
    let mut fluids = std::collections::BTreeMap::new();
    let mut capacity = 0;
    for off in &saved.fluid_inputs {
        let p = add(pos, *off);
        let Some(entity) = host.block_entity(level, p) else {
            continue;
        };
        let Some(data) = entity.data(&*host) else {
            continue;
        };
        let (id, amount) = crate::fluid_util::tank_fluid(&data, 0);
        capacity += super::blocks::FLUID_INPUT_CAPACITY;
        if let Some(id) = &id {
            *fluids.entry(id.clone()).or_insert(0) += amount;
        }
        if fluid.is_none()
            && let Some(id) = id
            && amount > 0
        {
            fluid = Some((id, amount));
        }
    }

    let figures =
        (game_time % display::INTERVAL == 0 || snapshot.shown.is_none()).then(|| Figures {
            blueprint: blueprint_data.as_ref().is_some_and(|data| !data.is_empty()),
            assembled,
            size: saved.size,
            heat: blueprint_heat,
            rods: available.clone(),
            fluids,
            capacity,
        });

    let tick_facts = TickFacts {
        blueprint: blueprint_data.clone().filter(|data| !data.is_empty()),
        available_items: available,
        fluid: fluid.clone(),
        fluid_inputs: saved.fluid_inputs.len(),
        assembled,
        outputs: saved.outputs.len(),
        size: if saved.size > 0 { saved.size } else { 5 },
        game_time,
    };

    let result = {
        let mut guard = sims();
        let map = guard.get_or_insert_with(std::collections::HashMap::new);
        map.entry(snapshot.handle)
            // The heat the danger flag reads lives on the blueprint; the cycle
            // timers were saved with the controller.
            .or_insert_with(|| saved.restore_sim(blueprint_heat))
            .tick(&tick_facts)
    };

    // The `active` block property, recomputed every tick.
    if active != result.active {
        let _ = level.set_block_property(
            host,
            pos,
            "active",
            if result.active { "true" } else { "false" },
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
    }

    // Alarms follow the danger flag.
    for off in &saved.alarms {
        let p = add(pos, *off);
        let Some(state) = level.block_state(&*host, p) else {
            continue;
        };
        if state.block().id(&*host) != Some(super::blocks::ALARM) {
            continue;
        }
        let powered = {
            let facts = host.block_states();
            state.property(&facts, "powered").ok().flatten() == Some("true")
        };
        if powered != result.danger {
            let _ = level.set_block_property(
                host,
                p,
                "powered",
                if result.danger { "true" } else { "false" },
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
        }
    }

    // Consume rods.
    let mut rods = result.rods.clone();
    if !rods.is_empty() {
        for off in &saved.inputs {
            let p = add(pos, *off);
            let Some(entity) = host.block_entity(level, p) else {
                continue;
            };
            let Ok(Some(stack)) = entity.item_slot(&*host, 0) else {
                continue;
            };
            let Some(id) = stack.item().id(&*host) else {
                continue;
            };
            let Some(entry) = rods.iter_mut().find(|(item, left)| item == id && *left > 0) else {
                continue;
            };
            let take = entry.1.min(stack.count() as i32);
            if take <= 0 {
                continue;
            }
            let left = stack.shrink(take as u32);
            let _ = host.transaction(|host, tx| -> Result<(), ()> {
                entity
                    .set_item_slot(host, tx, 0, left.clone())
                    .map_err(|_| ())?;
                Ok(())
            });
            entry.1 -= take;
        }
    }

    // Consume coolant.
    if result.fluid_extract > 0 {
        let mut remaining = result.fluid_extract;
        for off in &saved.fluid_inputs {
            if remaining <= 0 {
                break;
            }
            let p = add(pos, *off);
            let Some(entity) = host.block_entity(level, p) else {
                continue;
            };
            let Some(data) = entity.data(&*host) else {
                continue;
            };
            let (_, amount) = crate::fluid_util::tank_fluid(&data, 0);
            let drained = remaining.min(amount);
            if drained <= 0 {
                continue;
            }
            if let Some(fluids) = crate::fluid_util::drain(&data, 0, drained) {
                let _ = entity.merge_data_quiet(host, Compound::from([("fluids".into(), fluids)]));
                remaining -= drained;
            }
        }
    }

    // Drive the outputs. In the danger band there is nothing to drive: the
    // outputs keep their last applied speed, as upstream's skipped
    // `rotateOutputs` leaves them.
    let output_speeds = result.output_speeds.clone().unwrap_or_default();
    if result.output_speeds.is_some() {
        for (index, off) in saved.outputs.iter().enumerate() {
            let p = add(pos, *off);
            let Some(entity) = host.block_entity(level, p) else {
                continue;
            };
            let speed = output_speeds.get(index).copied().unwrap_or(0);
            let current =
                entity
                    .data(&*host)
                    .and_then(|data| match data.get(&"generatedSpeed".into()) {
                        Some(mod_api::Tag::Int(n)) => Some(*n),
                        Some(mod_api::Tag::Float(f)) => Some(f32::from_bits(*f) as i32),
                        _ => None,
                    });
            if current == Some(speed) {
                continue;
            }
            let _ = entity.merge_data_quiet(
                host,
                Compound::from([("generatedSpeed".into(), mod_api::Tag::Int(speed))]),
            );
            crate::create_api::refresh_output(host, level, p);
        }
    }

    // Meltdown.
    if result.meltdown == logic::MeltdownState::Explode {
        let size = tick_facts.size;
        let fuel = blueprint_data
            .as_ref()
            .map_or(0, |data| data.count_fuel_rod);
        let explosion_size = logic::explosion_size(size, fuel);
        let center = [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 5.5,
            f64::from(pos[2]) + 0.5,
        ];
        let radius = (explosion_size.ceil() * 15.0).max(1.0);
        let settings = mod_api::ExplosionSettings {
            damage_type: Some("createnuclear:radiation".into()),
            ..Default::default()
        };
        let _ = level.explode(
            host,
            None,
            center,
            radius,
            true,
            mod_api::ExplosionInteraction::Mob,
            settings,
        );
        let _ = level.destroy_block(host, pos, false, None, None, false);
        forget_sim(snapshot.handle);
        return None;
    }

    // Save the cycle timers with the controller.
    saved.cycle = Some({
        let mut cycle = Compound::new();
        {
            let mut guard = sims();
            if let Some(map) = guard.as_mut()
                && let Some(sim) = map.get(&snapshot.handle)
            {
                sim.cycle.write(&mut cycle);
            }
        }
        cycle
    });

    let mut data = saved.to_data();
    if let Some(figures) = figures.filter(|figures| snapshot.shown.as_ref() != Some(figures)) {
        data.insert(display::KEY.into(), figures.to_tag());
    }

    // Heat lives on the blueprint, as upstream stores it.
    let mut blueprint = None;
    if result.heat != blueprint_heat
        && let Some(stack) = snapshot.blueprint.as_ref()
    {
        let mut stack = stack.clone();
        if stack
            .set(&crate::components::HeatComponent, result.heat as f32)
            .is_ok()
        {
            blueprint = Some(stack);
        }
    }

    Some(Outcome { data, blueprint })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_pack_and_unpack_like_vanilla() {
        for pos in [
            [0, 0, 0],
            [1, 2, 3],
            [-1, -64, -30_000_000],
            [1000, 320, 1000],
            [-5, 70, 9],
        ] {
            assert_eq!(unpack_pos(pack_pos(pos)), pos, "round trip of {pos:?}");
        }
        // Vanilla's layout: x in the top 26 bits, z next, y in the low 12.
        assert_eq!(pack_pos([24, 9, 41]), ((24i64) << 38) | ((41i64) << 12) | 9);
    }

    #[test]
    fn saved_data_round_trips_through_its_compound() {
        let saved = Saved {
            size: 7,
            facing: Some("west".into()),
            bounds: Some([-4, 0, -3, 3, -2, 2]),
            inputs: vec![[0, 0, 2], [1, -2, 0]],
            outputs: vec![[0, 1, 0]],
            fluid_inputs: vec![[-2, 0, 0]],
            alarms: vec![[2, 0, 0]],
            frame_min_y: Some(60),
            frame_max_y: Some(64),
            cycle: Some(Compound::from([("timers".into(), Tag::List(Vec::new()))])),
        };
        assert_eq!(Saved::read(&saved.to_data()), saved);
        // Missing data reads as empty.
        assert_eq!(Saved::read(&Compound::new()), Saved::default());
        // A malformed bounds array is ignored.
        let mut c = Compound::new();
        c.insert("reactorPose".into(), Tag::IntArray(vec![1, 2]));
        assert_eq!(Saved::read(&c).bounds, None);
    }

    #[test]
    fn a_broken_reactor_keeps_its_rods_lifetimes_and_no_parts() {
        let cycle = Some(Compound::from([("timers".into(), Tag::List(Vec::new()))]));
        let saved = Saved {
            size: 7,
            bounds: Some([0, 6, 0, 6, 0, 6]),
            outputs: vec![[0, 1, 0]],
            cycle: cycle.clone(),
            ..Saved::default()
        };
        let broken = saved.disassembled();
        assert_eq!(
            broken,
            Saved {
                cycle,
                ..Saved::default()
            }
        );
        // Its box has no key, which the tick takes for removing the old one.
        assert!(broken.to_data().get(&"reactorPose".into()).is_none());
    }

    #[test]
    fn a_part_finds_the_controller_of_its_reactor() {
        let here = mod_api::DimensionKey::OVERWORLD;
        let (built, loose) = ([1_000, 70, 0], [1_100, 70, 0]);
        reactors().insert((here, built), Some([996, 1_000, 68, 72, -2, 2]));
        reactors().insert((here, loose), None);
        assert_eq!(controller_of(here, [996, 68, 2]), Some(built));
        assert_eq!(controller_of(here, built), Some(built));
        // A controller without a reactor answers for itself, not for blocks beside it.
        assert_eq!(controller_of(here, loose), Some(loose));
        assert_eq!(controller_of(here, [1_101, 70, 0]), None);
        assert_eq!(controller_of(mod_api::DimensionKey::NETHER, built), None);
    }

    #[test]
    fn in_range_checks_the_saved_bounds() {
        let saved = Saved {
            bounds: Some([0, 4, -3, 3, -2, 2]),
            ..Saved::default()
        };
        assert!(saved.in_range([0, 0, 0]));
        assert!(saved.in_range([4, 3, 2]));
        assert!(!saved.in_range([5, 0, 0]));
        assert!(!Saved::default().in_range([0, 0, 0]));
    }

    #[test]
    fn the_saved_cycle_is_restored_into_the_simulation() {
        let mut timer = Compound::new();
        timer.insert(
            "item".into(),
            Tag::String("createnuclear:uranium_rod".into()),
        );
        timer.insert("remainingTicks".into(), Tag::Int(123));
        timer.insert("maxTicks".into(), Tag::Int(1800));
        timer.insert("countInPattern".into(), Tag::Int(2));
        let cycle = Compound::from([
            ("timers".into(), Tag::List(vec![Tag::Compound(timer)])),
            (
                "snapshot".into(),
                Tag::Compound(Compound::from([(
                    "createnuclear:uranium_rod".into(),
                    Tag::Int(2),
                )])),
            ),
        ]);
        let saved = Saved {
            cycle: Some(cycle),
            ..Saved::default()
        };
        let sim = saved.restore_sim(7);
        assert_eq!(sim.heat, 7);
        assert_eq!(
            sim.cycle
                .timer("createnuclear:uranium_rod")
                .map(|t| t.remaining),
            Some(123)
        );
        // No saved cycle: a fresh one.
        assert!(Saved::default().restore_sim(0).cycle.is_empty());
    }

    #[test]
    fn the_facing_reads_back_as_a_direction() {
        let saved = Saved {
            facing: Some("east".into()),
            ..Saved::default()
        };
        assert_eq!(saved.facing(), Some(Direction::East));
        assert_eq!(Saved::default().facing(), None);
        let weird = Saved {
            facing: Some("sideways".into()),
            ..Saved::default()
        };
        assert_eq!(weird.facing(), None);
    }
}
