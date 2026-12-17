//! PR2 Create kinetic parts, Fluid Vessels (`FLUIDS`), Brass Chute / Inventory Bridge / Access
//! Port (`ITEMS`), Sequenced Pulse Generator, and Linked Lever/Button redstone for Create: Connected.

use crate::create_kinetics;
use crate::engine::{
    ClutchState, PulseProgramState, axis_endpoints, bridge_impact, centrifugal_coupled,
    compute_bridge_output, direction_offset, freewheel_coupled, inventory_access_target_dir,
    linked_input_placement, linked_input_signal, opposite_direction, overstress_clutch_step,
    pulse_gen_output_face, pulse_gen_signal, pulse_preset_instructions, step_pulse_program,
};
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockSignalEvent, BlockState,
    BlockUpdateFlags, Compound, Direction, FLUIDS, FluidResource, FluidStack, HostBlockStates,
    ITEMS, IsSignalSourceEvent, ItemResource, LevelHost, LevelRef, LevelSide, ModContainer,
    ModFluidTanks, NeighbourUpdate, Overanswered, PlacementSource, Registrar, ResourceHandler,
    ServerHost, StateForPlacementEvent, StorageSlot, Tag, TransactionContext, TransactionError,
    resource_util,
};
use std::cell::Cell;

/// The blocks with a kinetic block entity upstream. The cross connectors have none: they only
/// forward a neighbour's connection, which no `create::api` part can do.
pub const KINETIC_BLOCKS: [&str; 16] = [
    "create_connected:parallel_gearbox",
    "create_connected:six_way_gearbox",
    "create_connected:brass_gearbox",
    "create_connected:inverted_clutch",
    "create_connected:inverted_gearshift",
    "create_connected:brake",
    "create_connected:freewheel_clutch",
    "create_connected:centrifugal_clutch",
    "create_connected:overstress_clutch",
    "create_connected:shear_pin",
    "create_connected:encased_chain_cogwheel",
    "create_connected:crank_wheel",
    "create_connected:large_crank_wheel",
    "create_connected:kinetic_battery",
    "create_connected:kinetic_bridge",
    "create_connected:kinetic_bridge_destination",
];

pub const FLUID_VESSEL: &str = "create_connected:fluid_vessel";
pub const CREATIVE_FLUID_VESSEL: &str = "create_connected:creative_fluid_vessel";
pub const PULSE_GENERATOR: &str = "create_connected:sequenced_pulse_generator";
pub const BRASS_CHUTE: &str = "create_connected:brass_chute";
pub const INVENTORY_BRIDGE: &str = "create_connected:inventory_bridge";
pub const INVENTORY_ACCESS_PORT: &str = "create_connected:inventory_access_port";

pub const LINKED_INPUT_BLOCKS: [&str; 16] = [
    "create_connected:linked_lever",
    "create_connected:linked_analog_lever",
    "create_connected:linked_throttle_lever",
    "create_connected:linked_oak_button",
    "create_connected:linked_spruce_button",
    "create_connected:linked_birch_button",
    "create_connected:linked_jungle_button",
    "create_connected:linked_acacia_button",
    "create_connected:linked_dark_oak_button",
    "create_connected:linked_mangrove_button",
    "create_connected:linked_cherry_button",
    "create_connected:linked_bamboo_button",
    "create_connected:linked_crimson_button",
    "create_connected:linked_warped_button",
    "create_connected:linked_stone_button",
    "create_connected:linked_polished_blackstone_button",
];

thread_local! {
    /// Cycle guard for chained `inventory_bridge` / `inventory_access_port` capability lookups.
    static BRIDGE_DEPTH: Cell<u8> = const { Cell::new(0) };
}

/// `CentrifugalClutchBlockEntity.DEFAULT_SPEED`.
pub const CENTRIFUGAL_DEFAULT_THRESHOLD: i32 = 64;
/// `KineticBridgeBlockEntity`'s default stress setting (16 SU/RPM, `StressImpactScrollValueBehaviour`).
pub const BRIDGE_DEFAULT_SCROLL: i32 = 40;

/// The chain drive shape of an `encased_chain_cogwheel` at `pos`: its `part` and
/// `axis_along_first` from the chain drives beside it (`ChainDriveBlock.updateShape`), set when
/// they differ. Placement, a wrench turning its axis or a drive arriving or leaving reshapes it.
fn reshape_chain_cogwheel(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
) {
    use crate::engine::{ChainDriveState, chain_cogwheel_shape};
    let facts = host.block_states();
    let axis = state
        .property(&facts, "axis")
        .ok()
        .flatten()
        .unwrap_or("y")
        .to_owned();
    let part = state
        .property(&facts, "part")
        .ok()
        .flatten()
        .unwrap_or("none")
        .to_owned();
    let along_first =
        state.property(&facts, "axis_along_first").ok().flatten() == Some("true");
    // The chain drives beside it: its own kind and Create's encased chain drive and adjustable
    // chain gearshift, all shaped by `part`/`axis_along_first`.
    let mut raw: Vec<(Direction, Option<(String, String, bool)>)> = Vec::new();
    for face in Direction::ALL {
        let off = direction_offset(face);
        let npos = [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]];
        let neighbour = level.block_state(&*host, npos).and_then(|s| {
            let id = s.block().id(&*host)?;
            if !matches!(
                id,
                "create_connected:encased_chain_cogwheel"
                    | "create:encased_chain_drive"
                    | "create:adjustable_chain_gearshift"
            ) {
                return None;
            }
            Some((
                s.property(&facts, "axis").ok().flatten().unwrap_or("y").to_owned(),
                s.property(&facts, "part").ok().flatten().unwrap_or("none").to_owned(),
                s.property(&facts, "axis_along_first").ok().flatten() == Some("true"),
            ))
        });
        raw.push((face, neighbour));
    }
    let neighbours: Vec<(Direction, Option<ChainDriveState<'_>>)> = raw
        .iter()
        .map(|(face, n)| {
            (
                *face,
                n.as_ref().map(|(axis, part, along_first)| ChainDriveState {
                    axis,
                    part,
                    along_first: *along_first,
                }),
            )
        })
        .collect();
    let (want_part, want_along_first) = chain_cogwheel_shape(&axis, &neighbours);
    if want_part == part && want_along_first == along_first {
        return;
    }
    let next = {
        let facts = host.block_states();
        state
            .with(&facts, "part", want_part)
            .and_then(|s| {
                s.with(
                    &facts,
                    "axis_along_first",
                    if want_along_first { "true" } else { "false" },
                )
            })
            .ok()
    };
    if let Some(next) = next {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, next, flags);
    }
}

struct ConnectedKineticPart;

#[mod_api::sunrise_part]
impl BlockPart for ConnectedKineticPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for ConnectedKineticPart {
    /// The turning parts upstream's renderers draw (`CCBlockEntityTypes`): Create's half shafts on
    /// the gearboxes, clutches, brake and battery (`SplitShaftRenderer`, `*GearboxRenderer`,
    /// `KineticBatteryRenderer`), the encased chain cogwheel's cog (`EncasedCogRenderer.small`),
    /// the shear pin's own model (`BracketedKineticBlockEntityRenderer`), the crank wheels' wheel
    /// and handle (`CrankWheelVisual`) and the kinetic bridge's coupler (`KineticBridgeRenderer`).
    fn block_entity_submit(
        &self,
        host: &dyn mod_api::ClientHost,
        event: &mut mod_api::BlockEntitySubmitEvent<'_>,
    ) {
        if draw_kinetic(host, event) {
            create_kinetics::keep_unless_flashing(&mut *event.draw, event.pos);
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, in_use, scroll_value, delay)) = event.subject.with_view(|v| {
            let int_of = |k: &str| match v.nbt().get(&k.into()) {
                Some(Tag::Int(n)) => Some(*n),
                _ => None,
            };
            (
                v.position(),
                v.level(),
                int_of("InUse").unwrap_or(0),
                int_of("ScrollValue"),
                int_of("Delay").unwrap_or(0),
            )
        }) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let Some(block_id) = state.block().id(&*host).map(str::to_owned) else {
            return;
        };

        // 1. Crank wheels count their use down and stop generating at 0 (`HandCrankBlockEntity.tick`).
        if matches!(
            block_id.as_str(),
            "create_connected:crank_wheel" | "create_connected:large_crank_wheel"
        ) && in_use > 0
        {
            let next = in_use - 1;
            event.subject.with_view(|mut v| {
                v.set_nbt("InUse".into(), Some(Tag::Int(next)));
            });
            if next == 0 {
                let host = event.subject.host();
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        // 2. Shear Pin breaks itself when its kinetic network is overstressed.
        if block_id == "create_connected:shear_pin"
            && create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed)
        {
            let _ = level.destroy_block(host, pos, false, None, None, false);
            return;
        }

        // 3. Overstress Clutch: uncouples a delay after its network is overstressed, couples
        // again once the redstone signal returns or a wrench resets it.
        if block_id == "create_connected:overstress_clutch" {
            let sig = level.has_neighbor_signal(&*host, pos);
            let overstressed = create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed);
            let (cur_state, cur_powered) = {
                let facts = host.block_states();
                (
                    ClutchState::parse(
                        state.property(&facts, "state").ok().flatten().unwrap_or("coupled"),
                    ),
                    state.property(&facts, "powered").ok().flatten() == Some("true"),
                )
            };
            let max_delay = scroll_value.unwrap_or(1).max(1);
            let (want_state, want_delay) =
                overstress_clutch_step(cur_state, sig, overstressed, delay, max_delay);
            if want_delay != delay {
                event.subject.with_view(|mut v| {
                    v.set_nbt("Delay".into(), Some(Tag::Int(want_delay)));
                });
            }
            let host = event.subject.host();
            if want_state != cur_state || sig != cur_powered {
                let next_state = {
                    let facts = host.block_states();
                    state
                        .with(&facts, "powered", if sig { "true" } else { "false" })
                        .and_then(|s| s.with(&facts, "state", want_state.name()))
                        .ok()
                };
                if let Some(u) = next_state {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, pos, u, flags);
                }
            }
            return;
        }

        // 4. Freewheel & Centrifugal Clutch: couple on the block's own speed (direction or
        // threshold), unless its network is overstressed.
        if matches!(
            block_id.as_str(),
            "create_connected:freewheel_clutch" | "create_connected:centrifugal_clutch"
        ) {
            let cur_uncoupled = {
                let facts = host.block_states();
                state.property(&facts, "uncoupled").ok().flatten() == Some("true")
            };
            let overstressed = create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed);
            let speed = create_kinetics::speed(&*host, level, pos).unwrap_or(0.0);
            let want_coupled = if block_id == "create_connected:freewheel_clutch" {
                freewheel_coupled(speed, scroll_value.unwrap_or(0))
            } else {
                centrifugal_coupled(speed, scroll_value.unwrap_or(CENTRIFUGAL_DEFAULT_THRESHOLD))
            };
            if !overstressed && want_coupled == cur_uncoupled {
                let next_state = {
                    let facts = host.block_states();
                    state
                        .with(&facts, "uncoupled", if want_coupled { "false" } else { "true" })
                        .ok()
                };
                if let Some(u) = next_state {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, pos, u, flags);
                }
            }
            return;
        }

        // 5. Redstone-controlled blocks (brake, inverted_clutch, inverted_gearshift).
        if matches!(
            block_id.as_str(),
            "create_connected:brake"
                | "create_connected:inverted_clutch"
                | "create_connected:inverted_gearshift"
        ) {
            let sig = level.has_neighbor_signal(&*host, pos);
            let want = if sig { "true" } else { "false" };
            let next_state = {
                let facts = host.block_states();
                let cur = state.property(&facts, "powered").ok().flatten();
                if cur != Some(want) {
                    state.with(&facts, "powered", want).ok()
                } else {
                    None
                }
            };
            if let Some(u) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
                let _ = create_kinetics::refresh(host, level, pos);
            }
            return;
        }

        // 6. Encased Chain Cogwheel: its chain drive shape follows the drives beside it
        // (`ChainDriveBlock.updateShape`).
        if block_id == "create_connected:encased_chain_cogwheel" {
            reshape_chain_cogwheel(host, level, pos, state);
        }
    }
}

struct PulseGenPart;

#[mod_api::sunrise_part]
impl BlockPart for PulseGenPart {
    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let facts = level.block_states();
        let Some(facing) = event.state.property(&facts, "facing").ok().flatten() else {
            return;
        };
        let powering = event.state.property(&facts, "powering").ok().flatten() == Some("true");
        let power = if powering { 15 } else { 0 };
        let face = Direction::ALL[event.face as usize];
        event.signal = pulse_gen_signal(facing, power, face);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for PulseGenPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, mut prog, preset, was_in, was_side)) = event.subject.with_view(|v| {
            let nbt = v.nbt();
            let int_of = |k: &str| match nbt.get(&k.into()) {
                Some(Tag::Int(n)) => (*n).max(0) as u32,
                _ => 0,
            };
            let byte_of = |k: &str| matches!(nbt.get(&k.into()), Some(Tag::Byte(b)) if *b != 0);
            let prog = PulseProgramState {
                running: byte_of("PulseRunning"),
                index: int_of("PulseIndex") as usize,
                timer: int_of("PulseTimer"),
                output_power: int_of("OutputPower").min(15) as u8,
            };
            let preset = int_of("PulsePreset") as u8;
            (v.position(), v.level(), prog, preset, byte_of("WasIn"), byte_of("WasSide"))
        }) else {
            return;
        };

        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let facing = {
            let facts = host.block_states();
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .unwrap_or("north")
                .to_owned()
        };
        let back_dir = create_kinetics::parse_direction(&facing).unwrap_or(Direction::North);
        let back_off = direction_offset(back_dir);
        let back_pos = [pos[0] + back_off[0], pos[1] + back_off[1], pos[2] + back_off[2]];
        let sig_in = level.signal(&*host, back_pos, back_dir).unwrap_or(0) > 0;

        let side_dirs = match back_dir {
            Direction::North | Direction::South => [Direction::West, Direction::East],
            _ => [Direction::North, Direction::South],
        };
        let sig_side = side_dirs.iter().any(|&d| {
            let o = direction_offset(d);
            let nb = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
            level.signal(&*host, nb, d).unwrap_or(0) > 0
        });

        let instructions = pulse_preset_instructions(preset);
        step_pulse_program(instructions, &mut prog, sig_in && !was_in, sig_side && !was_side);

        event.subject.with_view(|mut v| {
            v.set_nbt("PulseRunning".into(), Some(Tag::Byte(if prog.running { 1 } else { 0 })));
            v.set_nbt("PulseIndex".into(), Some(Tag::Int(prog.index as i32)));
            v.set_nbt("PulseTimer".into(), Some(Tag::Int(prog.timer as i32)));
            v.set_nbt("OutputPower".into(), Some(Tag::Int(i32::from(prog.output_power))));
            v.set_nbt("WasIn".into(), Some(Tag::Byte(if sig_in { 1 } else { 0 })));
            v.set_nbt("WasSide".into(), Some(Tag::Byte(if sig_side { 1 } else { 0 })));
        });

        let host = event.subject.host();
        let want_in = if sig_in { "true" } else { "false" };
        let want_side = if sig_side { "true" } else { "false" };
        let want_out = if prog.output_power > 0 { "true" } else { "false" };
        let next_state = {
            let facts = host.block_states();
            if state.property(&facts, "powered").ok().flatten() != Some(want_in)
                || state.property(&facts, "powered_side").ok().flatten() != Some(want_side)
                || state.property(&facts, "powering").ok().flatten() != Some(want_out)
            {
                state
                    .with(&facts, "powered", want_in)
                    .and_then(|s| s.with(&facts, "powered_side", want_side))
                    .and_then(|s| s.with(&facts, "powering", want_out))
                    .ok()
            } else {
                None
            }
        };
        if let Some(u) = next_state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, pos, u, flags);
            let out_dir = pulse_gen_output_face(&facing);
            let o = direction_offset(out_dir);
            let front = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
            let _ = level.neighbor_changed(host, front, u);
            let _ = level.update_neighbors(
                host,
                front,
                u,
                NeighbourUpdate::NeighboursExcept(opposite_direction(out_dir)),
            );
        }
    }
}

struct LinkedInputPart;

#[mod_api::sunrise_part]
impl BlockPart for LinkedInputPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let yaw = match event.context.source {
            PlacementSource::Player { yaw, .. } => yaw,
            _ => 0.0,
        };
        let (face, facing) = linked_input_placement(event.context.face, yaw);
        let s = level
            .state_with_property(event.state, "face", face)
            .unwrap_or(event.state);
        let s = level.state_with_property(s, "facing", facing).unwrap_or(s);
        Some(Some(s))
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let facts = level.block_states();
        let powered = event.state.property(&facts, "powered").ok().flatten() == Some("true");
        if !powered {
            return;
        }
        let face = event
            .state
            .property(&facts, "face")
            .ok()
            .flatten()
            .unwrap_or("wall");
        let facing = event
            .state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north");
        let q = Direction::ALL[event.face as usize];
        event.signal = linked_input_signal(face, facing, powered, q, event.direct);
    }
}

/// Creative Fluid Vessel: infinite drain of configured `"CreativeFluid"`, infinite void insert.
struct CreativeFluidHandler {
    level: LevelRef,
    pos: [i32; 3],
}

const CREATIVE_VESSEL_CAPACITY: u32 = 1_000_000_000;

impl CreativeFluidHandler {
    fn configured_fluid(&self, host: &mut dyn ServerHost) -> Option<FluidResource> {
        let be = host.block_entity(self.level, self.pos)?;
        let data = be.data(&*host)?;
        let id = match data.get(&"CreativeFluid".into()) {
            Some(Tag::String(s)) => s.to_string_lossy(),
            _ => return None,
        };
        if id.is_empty() {
            return None;
        }
        let fk = host.fluid_key(&id)?;
        Some(FluidResource::of(&FluidStack::new(fk, 1)))
    }
}

impl ResourceHandler<FluidResource> for CreativeFluidHandler {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        1
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        if index == 0 {
            self.configured_fluid(host)
        } else {
            None
        }
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index == 0 && self.configured_fluid(host).is_some() {
            CREATIVE_VESSEL_CAPACITY
        } else {
            0
        }
    }

    fn capacity(
        &self,
        _host: &mut dyn ServerHost,
        index: usize,
        _resource: Option<&FluidResource>,
    ) -> u32 {
        if index == 0 {
            CREATIVE_VESSEL_CAPACITY
        } else {
            0
        }
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        _resource: &FluidResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        Ok(if index == 0 { amount } else { 0 })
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
        if index == 0 && self.configured_fluid(host).as_ref() == Some(resource) {
            Ok(amount)
        } else {
            Ok(0)
        }
    }
}

/// Forwarding `ITEMS` handler used by `inventory_bridge` and `inventory_access_port`.
struct ForwardingItemHandler {
    level: LevelRef,
    targets: Vec<([i32; 3], Option<Direction>)>,
}

impl ForwardingItemHandler {
    fn resolve<R>(
        &self,
        host: &mut dyn ServerHost,
        mut f: impl FnMut(&mut dyn ServerHost, &mod_api::Capability<dyn ResourceHandler<ItemResource>>) -> R,
        default: R,
    ) -> R {
        let depth = BRIDGE_DEPTH.get();
        if depth >= 8 {
            return default;
        }
        BRIDGE_DEPTH.set(depth + 1);
        let mut out = default;
        for &(tpos, tside) in &self.targets {
            if let Some(cap) = self.level.capability(host, &ITEMS, tpos, tside) {
                out = f(host, &cap);
                break;
            }
        }
        BRIDGE_DEPTH.set(depth);
        out
    }
}

impl ResourceHandler<ItemResource> for ForwardingItemHandler {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.resolve(host, |h, cap| cap.size(h), 0)
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.resolve(host, |h, cap| cap.resource(h, index), None)
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.resolve(host, |h, cap| cap.amount(h, index), 0)
    }

    fn capacity(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
        resource: Option<&ItemResource>,
    ) -> u32 {
        self.resolve(host, |h, cap| cap.capacity(h, index, resource), 0)
    }

    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        self.resolve(host, |h, cap| cap.is_valid(h, index, resource), false)
    }

    fn backing(&self, host: &mut dyn ServerHost, index: usize) -> Option<StorageSlot> {
        self.resolve(host, |h, cap| cap.backing(h, index), None)
    }

    fn insert_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let depth = BRIDGE_DEPTH.get();
        if depth >= 8 {
            return Ok(0);
        }
        BRIDGE_DEPTH.set(depth + 1);
        let mut res = Ok(0);
        for &(tpos, tside) in &self.targets {
            if let Some(cap) = self.level.capability(host, &ITEMS, tpos, tside) {
                res = cap.insert_at(host, tx, index, resource, amount);
                break;
            }
        }
        BRIDGE_DEPTH.set(depth);
        res
    }

    fn extract_at(
        &self,
        host: &mut dyn ServerHost,
        tx: &TransactionContext,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> Result<u32, TransactionError<Overanswered>> {
        if !host.transaction_matches(Some(tx)) {
            return Err(TransactionError::InvalidContext);
        }
        let depth = BRIDGE_DEPTH.get();
        if depth >= 8 {
            return Ok(0);
        }
        BRIDGE_DEPTH.set(depth + 1);
        let mut res = Ok(0);
        for &(tpos, tside) in &self.targets {
            if let Some(cap) = self.level.capability(host, &ITEMS, tpos, tside) {
                res = cap.extract_at(host, tx, index, resource, amount);
                break;
            }
        }
        BRIDGE_DEPTH.set(depth);
        res
    }
}

struct BrassChutePart;

#[mod_api::sunrise_part]
impl BlockPart for BrassChutePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for BrassChutePart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let facing = {
            let facts = host.block_states();
            state
                .property(&facts, "facing")
                .ok()
                .flatten()
                .unwrap_or("down")
                .to_owned()
        };
        let out_dir = create_kinetics::parse_direction(&facing).unwrap_or(Direction::Down);
        let out_off = direction_offset(out_dir);
        let out_pos = [pos[0] + out_off[0], pos[1] + out_off[1], pos[2] + out_off[2]];
        let above = [pos[0], pos[1] + 1, pos[2]];

        // Pull up to 16 items from container above into chute slot.
        if let (Some(src), Some(dst)) = (
            level.capability(host, &ITEMS, above, Some(Direction::Down)),
            level.capability(host, &ITEMS, pos, Some(Direction::Up)),
        ) {
            let _ = resource_util::move_resources(host, &src, &dst, |_| true, 16, None);
        }
        // Push up to 16 items from chute slot into container along `facing`.
        if let (Some(src), Some(dst)) = (
            level.capability(host, &ITEMS, pos, Some(out_dir)),
            level.capability(host, &ITEMS, out_pos, Some(opposite_direction(out_dir))),
        ) {
            let _ = resource_util::move_resources(host, &src, &dst, |_| true, 16, None);
        }
    }
}

struct InventoryBridgePart;

#[mod_api::sunrise_part]
impl BlockPart for InventoryBridgePart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for InventoryBridgePart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let axis = {
            let facts = host.block_states();
            state
                .property(&facts, "axis")
                .ok()
                .flatten()
                .unwrap_or("y")
                .to_owned()
        };
        let (neg_dir, pos_dir) = axis_endpoints(&axis);
        let neg_off = direction_offset(neg_dir);
        let pos_off = direction_offset(pos_dir);
        let neg_has = level
            .capability(
                host,
                &ITEMS,
                [pos[0] + neg_off[0], pos[1] + neg_off[1], pos[2] + neg_off[2]],
                Some(opposite_direction(neg_dir)),
            )
            .is_some();
        let pos_has = level
            .capability(
                host,
                &ITEMS,
                [pos[0] + pos_off[0], pos[1] + pos_off[1], pos[2] + pos_off[2]],
                Some(opposite_direction(pos_dir)),
            )
            .is_some();
        let want_neg = if neg_has { "true" } else { "false" };
        let want_pos = if pos_has { "true" } else { "false" };
        let next_state = {
            let facts = host.block_states();
            if state.property(&facts, "attached_negative").ok().flatten() != Some(want_neg)
                || state.property(&facts, "attached_positive").ok().flatten() != Some(want_pos)
            {
                state
                    .with(&facts, "attached_negative", want_neg)
                    .and_then(|s| s.with(&facts, "attached_positive", want_pos))
                    .ok()
            } else {
                None
            }
        };
        if let Some(u) = next_state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, pos, u, flags);
        }
    }
}

struct InventoryAccessPortPart;

#[mod_api::sunrise_part]
impl BlockPart for InventoryAccessPortPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for InventoryAccessPortPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let (target, facing) = {
            let facts = host.block_states();
            (
                state
                    .property(&facts, "target")
                    .ok()
                    .flatten()
                    .unwrap_or("wall")
                    .to_owned(),
                state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .unwrap_or("north")
                    .to_owned(),
            )
        };
        let dir = inventory_access_target_dir(&target, &facing);
        let off = direction_offset(dir);
        let attached = level
            .capability(
                host,
                &ITEMS,
                [pos[0] + off[0], pos[1] + off[1], pos[2] + off[2]],
                Some(opposite_direction(dir)),
            )
            .is_some();
        let want = if attached { "true" } else { "false" };
        let next_state = {
            let facts = host.block_states();
            if state.property(&facts, "attached").ok().flatten() != Some(want) {
                state.with(&facts, "attached", want).ok()
            } else {
                None
            }
        };
        if let Some(u) = next_state {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, pos, u, flags);
        }
    }
}

/// The partial models [`draw_kinetic`] draws that no blockstate names.
pub const PARTIAL_MODELS: [&str; 4] = [
    "create_connected:block/crank_wheel/handle",
    "create_connected:block/large_crank_wheel/handle",
    "create_connected:block/kinetic_bridge/source_coupler",
    "create_connected:block/kinetic_bridge/destination_coupler",
];

fn draw_kinetic(host: &dyn mod_api::ClientHost, event: &mut mod_api::BlockEntitySubmitEvent<'_>) -> bool {
    use create_kinetics::{TurnAxis, client_rpm, draw_half_shafts, ALL_DIRECTIONS};
    let pos = event.pos;
    let draw = &mut *event.draw;
    let facing = create_kinetics::state_facing(host, event.state).unwrap_or(Direction::North);
    match event.block {
        "create_connected:shear_pin" => {
            let axis = create_kinetics::state_axis(host, event.state).unwrap_or(TurnAxis::Y);
            let rpm = client_rpm(host, pos);
            create_kinetics::draw_own_turning(host, draw, pos, event.state, axis, false, rpm)
        }
        "create_connected:crank_wheel" | "create_connected:large_crank_wheel" => {
            let large = event.block == "create_connected:large_crank_wheel";
            let axis = TurnAxis::of(facing);
            let rpm = client_rpm(host, pos);
            let handle = if large { PARTIAL_MODELS[1] } else { PARTIAL_MODELS[0] };
            let wheel =
                create_kinetics::draw_own_turning(host, draw, pos, event.state, axis, large, rpm);
            let opposite = create_kinetics::opposite(facing);
            create_kinetics::draw_model_turning(draw, pos, handle, Some(opposite), axis, large, rpm)
                | wheel
        }
        "create_connected:kinetic_bridge" | "create_connected:kinetic_bridge_destination" => {
            let destination = event.block == "create_connected:kinetic_bridge_destination";
            let face = if destination {
                facing
            } else {
                create_kinetics::opposite(facing)
            };
            let coupler = if destination { PARTIAL_MODELS[3] } else { PARTIAL_MODELS[2] };
            let rpm = client_rpm(host, pos);
            let shaft = create_kinetics::draw_half_shaft(host, draw, pos, face, rpm);
            create_kinetics::draw_model_turning(draw, pos, coupler, Some(face), TurnAxis::of(face), false, rpm)
                | shaft
        }
        "create_connected:encased_chain_cogwheel" => {
            let axis = create_kinetics::state_axis(host, event.state).unwrap_or(TurnAxis::Y);
            let rpm = client_rpm(host, pos);
            let cog = create_kinetics::draw_shaftless_cog(host, draw, pos, axis, false, rpm);
            draw_half_shafts(host, draw, pos, &ALL_DIRECTIONS) | cog
        }
        _ => draw_half_shafts(host, draw, pos, &ALL_DIRECTIONS),
    }
}

pub fn register(r: &mut dyn Registrar) {
    let kin_be = r
        .block_entity_type("connected_kinetic")
        .blocks(&KINETIC_BLOCKS)
        .build();
    let _ = r.block_entity_part(&kin_be, ConnectedKineticPart);

    // Fluid Vessel (8,000 mB finite tank) & Creative Fluid Vessel (infinite drain / void insert).
    let vessel_key = r.block_key(FLUID_VESSEL);
    let mut cfg = ModFluidTanks::default();
    cfg.tanks = vec![8_000];
    cfg.faces = std::array::from_fn(|_| vec![0]);
    cfg.inputs = vec![0];
    cfg.outputs = vec![0];
    r.block_fluids(&vessel_key, cfg);

    let creative_key = r.block_key(CREATIVE_FLUID_VESSEL);
    r.block_capability(&FLUIDS, &creative_key, |_level, side, _state, _be, offer| {
        offer.offer(|| {
            Box::new(CreativeFluidHandler {
                level: side.level,
                pos: side.pos,
            })
        });
    });

    let _ = r
        .block_entity_type("fluid_vessel")
        .blocks(&[FLUID_VESSEL, CREATIVE_FLUID_VESSEL])
        .build();

    // Sequenced Pulse Generator block entity & redstone source.
    let pg_be = r
        .block_entity_type("sequenced_pulse_generator")
        .blocks(&[PULSE_GENERATOR])
        .build();
    let _ = r.block_entity_part(&pg_be, PulseGenPart);

    // Linked Levers & Buttons redstone source & placement.
    for id in LINKED_INPUT_BLOCKS {
        let key = r.block_key(id);
        r.block_part(key, LinkedInputPart);
    }

    // Brass Chute (`ITEMS` 1-slot container + auto pull/push).
    let chute_key = r.block_key(BRASS_CHUTE);
    r.block_container(
        &chute_key,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![0],
            insert_rules: Vec::new(),
            menu: None,
        },
    );
    let chute_be = r
        .block_entity_type("brass_chute")
        .blocks(&[BRASS_CHUTE])
        .build();
    let _ = r.block_entity_part(&chute_be, BrassChutePart);

    // Inventory Bridge (`ITEMS` forwarding across `axis`).
    let bridge_key = r.block_key(INVENTORY_BRIDGE);
    r.block_capability(&ITEMS, &bridge_key, |level, side, state, _be, offer| {
        let facts = level.block_states();
        let axis = state.property(&facts, "axis").ok().flatten().unwrap_or("y");
        let (neg_dir, pos_dir) = axis_endpoints(axis);
        let ordered = if side.side == Some(pos_dir) {
            [neg_dir, pos_dir]
        } else {
            [pos_dir, neg_dir]
        };
        let targets = ordered
            .into_iter()
            .map(|d| {
                let o = direction_offset(d);
                (
                    [side.pos[0] + o[0], side.pos[1] + o[1], side.pos[2] + o[2]],
                    Some(opposite_direction(d)),
                )
            })
            .collect();
        offer.offer(|| {
            Box::new(ForwardingItemHandler {
                level: side.level,
                targets,
            })
        });
    });
    let inv_bridge_be = r
        .block_entity_type("inventory_bridge")
        .blocks(&[INVENTORY_BRIDGE])
        .build();
    let _ = r.block_entity_part(&inv_bridge_be, InventoryBridgePart);

    // Inventory Access Port (`ITEMS` forwarding to attached inventory on `target`/`facing`).
    let port_key = r.block_key(INVENTORY_ACCESS_PORT);
    r.block_capability(&ITEMS, &port_key, |level, side, state, _be, offer| {
        let facts = level.block_states();
        let target = state
            .property(&facts, "target")
            .ok()
            .flatten()
            .unwrap_or("wall");
        let facing = state
            .property(&facts, "facing")
            .ok()
            .flatten()
            .unwrap_or("north");
        let dir = inventory_access_target_dir(target, facing);
        let o = direction_offset(dir);
        let targets = vec![(
            [side.pos[0] + o[0], side.pos[1] + o[1], side.pos[2] + o[2]],
            Some(opposite_direction(dir)),
        )];
        offer.offer(|| {
            Box::new(ForwardingItemHandler {
                level: side.level,
                targets,
            })
        });
    });
    let port_be = r
        .block_entity_type("inventory_access_port")
        .blocks(&[INVENTORY_ACCESS_PORT])
        .build();
    let _ = r.block_entity_part(&port_be, InventoryAccessPortPart);

    #[cfg(not(test))]
    {
        register_kinetic_parts(r, &kin_be);
        for id in [
            "create_connected:cross_connector",
            "create_connected:andesite_encased_cross_connector",
            "create_connected:brass_encased_cross_connector",
        ] {
            if let Err(error) = create::api::kinetics::register_forwarder(r, id, |query| {
                cross_connector_axes(query.property("axis"))
            }) {
                log::error!("could not register {id} as a kinetic forwarder: {error}");
            }
        }
    }
}

fn cross_connector_axes(axis: Option<&str>) -> [bool; 3] {
    match axis {
        Some("x") => [false, true, true],
        Some("y") => [true, false, true],
        Some("z") => [true, true, false],
        _ => [false; 3],
    }
}

#[cfg(test)]
#[test]
fn cross_connector_passes_only_the_two_perpendicular_axes() {
    assert_eq!(cross_connector_axes(Some("x")), [false, true, true]);
    assert_eq!(cross_connector_axes(Some("y")), [true, false, true]);
    assert_eq!(cross_connector_axes(Some("z")), [true, true, false]);
    assert_eq!(cross_connector_axes(None), [false; 3]);
}

#[cfg(not(test))]
fn register_kinetic_parts(r: &mut dyn Registrar, kin_be: &mod_api::BlockEntityTypeKey) {
    use crate::engine::{
        BATTERY_CAPACITY_PER_RPM, BATTERY_IMPACT_PER_RPM, battery_generated_speed,
        battery_stage_complete, crank_generated_speed,
    };
    use create::api::kinetics::{
        Axis, Chain, Cog, KineticPart, PartQuery, Rotation, register_part,
    };

    // Parallel Gearbox: 4 shaft ends around `axis`, an end turning with the source when both
    // face the same way along their axis and back when they don't
    // (`ParallelGearboxBlockEntity.getRotationSpeedModifier`).
    let _ = register_part(r, "create_connected:parallel_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        Some(KineticPart::gearbox(axis).with_rotation(Rotation::faces(|from, to| {
            crate::engine::parallel_gearbox_ratio(from, to)
        })))
    });

    // Six-Way Gearbox: shaft ends on all 6 faces, with the `axis` ends at half speed off the
    // axis and twice at it (or the other way round from off the axis)
    // (`SixWayGearboxBlockEntity.getRotationSpeedModifier`).
    let _ = register_part(r, "create_connected:six_way_gearbox", kin_be, |q| {
        let axis_name = q.property("axis").unwrap_or("y");
        let axis = create_kinetics::parse_axis(axis_name).unwrap_or(Axis::Y);
        let mut p = KineticPart::gearbox(axis);
        p.shafts = [true; 6];
        Some(p.with_rotation(Rotation::faces(|from, to| {
            crate::engine::six_way_gearbox_ratio(axis_name, from, to)
        })))
    });

    // Brass Gearbox: 4 shaft ends around `axis`, each end's ratio from the source end times both
    // ends' flips (`BrassGearboxBlockEntity.getRotationSpeedModifier`).
    let _ = register_part(r, "create_connected:brass_gearbox", kin_be, |q| {
        let axis_name = q.property("axis").unwrap_or("y");
        let axis = create_kinetics::parse_axis(axis_name).unwrap_or(Axis::Y);
        let flips = ["face_1_flipped", "face_2_flipped", "face_3_flipped", "face_4_flipped"]
            .map(|prop| q.property(prop) == Some("true"));
        Some(
            KineticPart::gearbox(axis)
                .with_rotation(Rotation::faces(|from, to| {
                    crate::engine::brass_gearbox_ratio(axis_name, flips, from, to)
                })),
        )
    });

    // Inverted Clutch: uncoupled when unpowered, coupled when powered.
    let _ = register_part(r, "create_connected:inverted_clutch", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let powered = q.property("powered") == Some("true");
        let rot = if powered {
            Rotation::Straight
        } else {
            Rotation::Split(0.0)
        };
        Some(KineticPart::shaft(axis).with_rotation(rot))
    });

    // Inverted Gearshift: reverses when unpowered, straight when powered.
    let _ = register_part(r, "create_connected:inverted_gearshift", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let powered = q.property("powered") == Some("true");
        let rot = if powered {
            Rotation::Straight
        } else {
            Rotation::Split(-1.0)
        };
        Some(KineticPart::shaft(axis).with_rotation(rot))
    });

    // Brake: high stress impact when powered to stop the network.
    let _ = register_part(r, "create_connected:brake", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let powered = q.property("powered") == Some("true");
        Some(KineticPart::shaft(axis).with_impact(if powered { 16_384.0 } else { 0.0 }))
    });

    // Freewheel & Centrifugal clutches.
    for id in [
        "create_connected:freewheel_clutch",
        "create_connected:centrifugal_clutch",
    ] {
        let _ = register_part(r, id, kin_be, |q| {
            let face = q
                .property("facing")
                .and_then(create_kinetics::parse_direction)
                .unwrap_or(mod_api::Direction::North);
            let uncoupled = q.property("uncoupled") == Some("true");
            // Uncoupled, only the output (`facing`) end opens; the input end still drives through
            // (`FreewheelClutchBlockEntity.getRotationSpeedModifier`).
            let rot = if uncoupled {
                Rotation::faces(|from, to| crate::engine::clutch_ratio(face, uncoupled, from, to))
            } else {
                Rotation::Straight
            };
            Some(
                KineticPart::shaft(create_kinetics::axis_of_direction(face)).with_rotation(rot),
            )
        });
    }

    // Overstress Clutch.
    let _ = register_part(r, "create_connected:overstress_clutch", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        let uncoupled = q.property("state") == Some("uncoupled");
        let rot = if uncoupled {
            Rotation::Split(0.0)
        } else {
            Rotation::Straight
        };
        Some(KineticPart::shaft(axis).with_rotation(rot))
    });

    // Shear Pin: a plain shaft (it breaks itself when its network is overstressed, see the tick).
    let _ = register_part(r, "create_connected:shear_pin", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis))
    });

    // Encased Chain Cogwheel: a small cog on a shaft, and a chain drive joining the drives its
    // `part` reaches along its connection axis, at a plain chain's modifier of 1
    // (`ChainDriveBlock`; no stress impact upstream).
    let _ = register_part(r, "create_connected:encased_chain_cogwheel", kin_be, |q| {
        let axis_name = q.property("axis").unwrap_or("y");
        let axis = create_kinetics::parse_axis(axis_name).unwrap_or(Axis::X);
        let part = KineticPart::shaft(axis).with_cog(Cog::Small);
        let part_name = q.property("part").unwrap_or("none");
        let along_first = q.property("axis_along_first") == Some("true");
        let (along, positive, negative) =
            crate::engine::chain_cogwheel_link(axis_name, along_first, part_name);
        let along = create_kinetics::parse_axis(along).unwrap_or(Axis::Z);
        Some(part.with_chain(Chain::new(along, positive, negative)))
    });

    // Crank Wheel & Large Crank Wheel: a hand-crank source (32 RPM, 8 SU/RPM) while `InUse`
    // counts down from 10, with the shaft toward `FACING.opposite` (`HandCrankBlock.hasShaftTowards`).
    fn crank_wheel_part(q: &PartQuery<'_>, cog: Cog) -> Option<KineticPart> {
        let facing = q.property("facing").unwrap_or("north");
        let face = create_kinetics::parse_direction(facing).unwrap_or(mod_api::Direction::North);
        let in_use = match q.data.get(&"InUse".into()) {
            Some(Tag::Int(n)) => *n,
            _ => 0,
        };
        let backwards = matches!(q.data.get(&"Backwards".into()), Some(Tag::Byte(b)) if *b != 0);
        let part = KineticPart::half(create_kinetics::opposite(face)).with_cog(cog);
        Some(if in_use > 0 {
            part.generating(crank_generated_speed(in_use, backwards, facing), 8.0)
        } else {
            part
        })
    }
    let _ = register_part(r, "create_connected:crank_wheel", kin_be, |q| {
        crank_wheel_part(q, Cog::Small)
    });
    let _ = register_part(r, "create_connected:large_crank_wheel", kin_be, |q| {
        crank_wheel_part(q, Cog::Large)
    });

    // Kinetic Battery: a split shaft whose back end only connects while its stage is complete
    // (full while charging, empty while discharging), then a plain shaft. Charging it applies
    // 64 SU/RPM; discharging it drives 64 RPM with 32 SU/RPM (`ScrollValue` 0 turns clockwise).
    let _ = register_part(r, "create_connected:kinetic_battery", kin_be, |q| {
        let facing = q.property("facing").unwrap_or("north");
        let face = create_kinetics::parse_direction(facing).unwrap_or(mod_api::Direction::North);
        let power = q.property("power").and_then(|p| p.parse::<u8>().ok()).unwrap_or(0);
        let level = q.property("level").and_then(|l| l.parse::<u32>().ok()).unwrap_or(0);
        if battery_stage_complete(power, level) {
            return Some(KineticPart::shaft(create_kinetics::axis_of_direction(face)));
        }
        let part = KineticPart::half(face);
        if power > 0 {
            let scroll = match q.data.get(&"ScrollValue".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            Some(part.generating(battery_generated_speed(facing, scroll), BATTERY_CAPACITY_PER_RPM))
        } else {
            Some(part.with_impact(BATTERY_IMPACT_PER_RPM))
        }
    });

    // Kinetic Bridge (source): applies the stress its setting names, 16 SU/RPM by default
    // (`ScrollValue` 40), with its shaft toward `FACING.opposite`.
    let _ = register_part(r, "create_connected:kinetic_bridge", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let scroll = match q.data.get(&"ScrollValue".into()) {
            Some(Tag::Int(n)) => *n,
            _ => BRIDGE_DEFAULT_SCROLL,
        };
        Some(KineticPart::half(create_kinetics::opposite(face)).with_impact(bridge_impact(scroll)))
    });
    // Kinetic Bridge Destination: drives at its source's speed, with the source's stress as its
    // capacity, with its shaft toward `FACING` (`KineticBridgeDestinationBlock.hasShaftTowards`).
    let _ = register_part(r, "create_connected:kinetic_bridge_destination", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let rpm = match q.data.get(&"BridgeRpm".into()) {
            Some(Tag::Float(bits)) => f32::from_bits(*bits),
            _ => 0.0,
        };
        let cap = match q.data.get(&"BridgeCap".into()) {
            Some(Tag::Float(bits)) => f32::from_bits(*bits),
            _ => 0.0,
        };
        let part = KineticPart::half(face);
        Some(if rpm != 0.0 && cap > 0.0 {
            part.generating(rpm, cap)
        } else {
            part
        })
    });
}

/// `HandCrankBlockEntity.turn`: start (or keep) a 10-tick hand-crank impulse on a `crank_wheel`
/// or `large_crank_wheel`, backwards when `backwards` (a sneaking player).
pub fn crank_wheel_click(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    backwards: bool,
) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let (was_in_use, was_backwards) = be
        .data(&*host)
        .map(|d| {
            (
                matches!(d.get(&"InUse".into()), Some(Tag::Int(n)) if *n > 0),
                matches!(d.get(&"Backwards".into()), Some(Tag::Byte(b)) if *b != 0),
            )
        })
        .unwrap_or((false, false));
    let _ = be.merge_data(
        host,
        Compound::from([
            ("InUse".into(), Tag::Int(10)),
            ("Backwards".into(), Tag::Byte(i8::from(backwards))),
        ]),
    );
    if !was_in_use || was_backwards != backwards {
        create_kinetics::refresh(host, level, pos)
    } else {
        true
    }
}

/// Sync a linked `kinetic_bridge_destination` from its source `kinetic_bridge` network
/// (`KineticBridgeDestinationBlockEntity.getGeneratedSpeed` / `calculateAddedStressCapacity`).
pub fn sync_bridge_destination(
    host: &mut dyn ServerHost,
    dest_level: LevelRef,
    dest_pos: [i32; 3],
    src_level: LevelRef,
    src_pos: [i32; 3],
) {
    let src_valid = src_level
        .block_state(&*host, src_pos)
        .and_then(|s| s.block().id(&*host))
        == Some("create_connected:kinetic_bridge");
    let (rpm, cap) = if src_valid {
        let spd = create_kinetics::speed(&*host, src_level, src_pos).unwrap_or(0.0);
        let scroll = host
            .block_entity(src_level, src_pos)
            .and_then(|be| be.data(&*host))
            .and_then(|d| match d.get(&"ScrollValue".into()) {
                Some(Tag::Int(n)) => Some(*n),
                _ => None,
            })
            .unwrap_or(BRIDGE_DEFAULT_SCROLL);
        compute_bridge_output(spd, bridge_impact(scroll))
    } else {
        (0.0, 0.0)
    };
    let Some(be) = host.block_entity(dest_level, dest_pos) else {
        return;
    };
    let (prev_rpm, prev_cap) = be
        .data(&*host)
        .map(|d| {
            let r = match d.get(&"BridgeRpm".into()) {
                Some(Tag::Float(bits)) => f32::from_bits(*bits),
                _ => 0.0,
            };
            let c = match d.get(&"BridgeCap".into()) {
                Some(Tag::Float(bits)) => f32::from_bits(*bits),
                _ => 0.0,
            };
            (r, c)
        })
        .unwrap_or((0.0, 0.0));
    if (prev_rpm - rpm).abs() > 1e-3 || (prev_cap - cap).abs() > 1e-3 {
        let _ = be.merge_data(
            host,
            Compound::from([
                ("BridgeRpm".into(), Tag::Float(rpm.to_bits())),
                ("BridgeCap".into(), Tag::Float(cap.to_bits())),
            ]),
        );
        let _ = create_kinetics::refresh(host, dest_level, dest_pos);
    }
}
