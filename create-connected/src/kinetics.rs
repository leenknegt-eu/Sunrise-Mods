//! PR2 Create kinetic parts, Fluid Vessels (`FLUIDS`), Brass Chute / Inventory Bridge / Access
//! Port (`ITEMS`), Sequenced Pulse Generator, and Linked Lever/Button redstone for Create: Connected.

use crate::create_kinetics;
use crate::engine::{
    PulseProgramState, axis_endpoints, centrifugal_uncoupled, compute_bridge_output,
    direction_offset, freewheel_uncoupled, inventory_access_target_dir, linked_input_placement,
    linked_input_signal, opposite_direction, pulse_gen_output_face, pulse_gen_signal,
    pulse_preset_instructions, step_pulse_program,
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

pub const KINETIC_BLOCKS: [&str; 19] = [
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
    "create_connected:cross_connector",
    "create_connected:andesite_encased_cross_connector",
    "create_connected:brass_encased_cross_connector",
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

struct ConnectedKineticPart;

#[mod_api::sunrise_part]
impl BlockPart for ConnectedKineticPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for ConnectedKineticPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, crank_ticks, threshold)) = event.subject.with_view(|v| {
            let ct = match v.nbt().get(&"CrankTicks".into()) {
                Some(Tag::Int(n)) => *n,
                _ => 0,
            };
            let thr = match v.nbt().get(&"Threshold".into()) {
                Some(Tag::Int(n)) if *n > 0 => *n as f32,
                _ => 64.0,
            };
            (v.position(), v.level(), ct, thr)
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

        // 1. Crank wheels count down and stop generating after 10 ticks.
        if matches!(
            block_id.as_str(),
            "create_connected:crank_wheel" | "create_connected:large_crank_wheel"
        ) && crank_ticks > 0
        {
            let next = crank_ticks - 1;
            event.subject.with_view(|mut v| {
                v.set_nbt("CrankTicks".into(), Some(Tag::Int(next)));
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

        // 3. Overstress Clutch decouples on overstress AND resets on rising redstone signal.
        if block_id == "create_connected:overstress_clutch" {
            let sig = level.has_neighbor_signal(&*host, pos);
            let want_pow = if sig { "true" } else { "false" };
            let overstressed = create_kinetics::stress(level, pos).is_some_and(|s| s.overstressed);
            let (next_state, state_changed) = {
                let facts = host.block_states();
                let was_pow = state.property(&facts, "powered").ok().flatten() == Some("true");
                let cur_state = state.property(&facts, "state").ok().flatten().unwrap_or("coupled");
                let want_state = if sig && !was_pow && cur_state != "coupled" {
                    "coupled"
                } else if cur_state == "coupled" && overstressed {
                    "uncoupled"
                } else {
                    cur_state
                };
                let changed = want_state != cur_state;
                let updated = if (if was_pow { "true" } else { "false" }) != want_pow || changed {
                    state
                        .with(&facts, "powered", want_pow)
                        .and_then(|s| s.with(&facts, "state", want_state))
                        .ok()
                } else {
                    None
                };
                (updated, changed)
            };
            if let Some(u) = next_state {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block(host, pos, u, flags);
                if state_changed {
                    let _ = create_kinetics::refresh(host, level, pos);
                }
            }
            return;
        }

        // 4. Freewheel Clutch & Centrifugal Clutch: evaluate speed/direction/threshold and refresh.
        if matches!(
            block_id.as_str(),
            "create_connected:freewheel_clutch" | "create_connected:centrifugal_clutch"
        ) {
            let (facing_str, cur_uncoupled) = {
                let facts = host.block_states();
                let f = state
                    .property(&facts, "facing")
                    .ok()
                    .flatten()
                    .unwrap_or("north")
                    .to_owned();
                let u = state.property(&facts, "uncoupled").ok().flatten() == Some("true");
                (f, u)
            };
            let input_speed = clutch_input_speed(&*host, level, pos, &facing_str);
            let want_uncoupled = if block_id == "create_connected:freewheel_clutch" {
                freewheel_uncoupled(&facing_str, input_speed)
            } else {
                centrifugal_uncoupled(input_speed, threshold)
            };
            if want_uncoupled != cur_uncoupled {
                let next_state = {
                    let facts = host.block_states();
                    state
                        .with(&facts, "uncoupled", if want_uncoupled { "true" } else { "false" })
                        .ok()
                };
                if let Some(u) = next_state {
                    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                    let _ = level.set_block(host, pos, u, flags);
                    let _ = create_kinetics::refresh(host, level, pos);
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
        }
    }
}

fn clutch_input_speed(
    host: &dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    facing: &str,
) -> f32 {
    if let Some(s) = create_kinetics::speed(host, level, pos)
        && s != 0.0
    {
        return s;
    }
    if let Some(dir) = create_kinetics::parse_direction(facing) {
        for d in [dir, opposite_direction(dir)] {
            let o = direction_offset(d);
            let nb = [pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]];
            if let Some(s) = create_kinetics::face_speed(host, level, nb, opposite_direction(d))
                && s != 0.0
            {
                return s;
            }
        }
    }
    0.0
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
    register_kinetic_parts(r, &kin_be);
}

#[cfg(not(test))]
fn register_kinetic_parts(r: &mut dyn Registrar, kin_be: &mod_api::BlockEntityTypeKey) {
    use create::api::kinetics::{Axis, Cog, KineticPart, Rotation, register_part};

    // Parallel Gearbox: 4 shaft ends around `axis`, all rotating in the SAME direction.
    let _ = register_part(r, "create_connected:parallel_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        Some(KineticPart::gearbox(axis).with_rotation(Rotation::Straight))
    });

    // Six-Way Gearbox: shaft ends on all 6 faces.
    let _ = register_part(r, "create_connected:six_way_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let mut p = KineticPart::gearbox(axis);
        p.shafts = [true; 6];
        Some(p)
    });

    // Brass Gearbox: 4 shaft ends around `axis`.
    // PR2 `Rotation` only supports `Straight`, `Gearbox`, and `Split(f32)` (not per-face flips),
    // so when all 4 faces are flipped we switch to `Rotation::Straight` and otherwise `Rotation::Gearbox`.
    let _ = register_part(r, "create_connected:brass_gearbox", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::Y);
        let all_flipped = ["face_1_flipped", "face_2_flipped", "face_3_flipped", "face_4_flipped"]
            .into_iter()
            .all(|prop| q.property(prop) == Some("true"));
        let part = KineticPart::gearbox(axis);
        Some(if all_flipped {
            part.with_rotation(Rotation::Straight)
        } else {
            part
        })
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
            let rot = if uncoupled {
                Rotation::Split(0.0)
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

    // Shear Pin & Cross Connectors.
    for id in [
        "create_connected:shear_pin",
        "create_connected:cross_connector",
        "create_connected:andesite_encased_cross_connector",
        "create_connected:brass_encased_cross_connector",
    ] {
        let _ = register_part(r, id, kin_be, |q| {
            let axis = q
                .property("axis")
                .and_then(create_kinetics::parse_axis)
                .unwrap_or(Axis::X);
            Some(KineticPart::shaft(axis))
        });
    }

    // Encased Chain Cogwheel.
    let _ = register_part(r, "create_connected:encased_chain_cogwheel", kin_be, |q| {
        let axis = q
            .property("axis")
            .and_then(create_kinetics::parse_axis)
            .unwrap_or(Axis::X);
        Some(KineticPart::shaft(axis).with_cog(Cog::Small))
    });

    // Crank Wheel & Large Crank Wheel (hand-crankable kinetic source; shaft points into attached block).
    let _ = register_part(r, "create_connected:crank_wheel", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let shaft_face = create_kinetics::opposite(face);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::half(shaft_face).with_cog(Cog::Small);
        Some(if active {
            part.generating(32.0, 8.0)
        } else {
            part
        })
    });
    let _ = register_part(r, "create_connected:large_crank_wheel", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let shaft_face = create_kinetics::opposite(face);
        let active = matches!(q.data.get(&"CrankTicks".into()), Some(Tag::Int(n)) if *n > 0);
        let part = KineticPart::half(shaft_face).with_cog(Cog::Large);
        Some(if active {
            part.generating(32.0, 8.0)
        } else {
            part
        })
    });

    // Kinetic Battery: 4 SU/RPM while charging, 0 impact when full, 32 RPM / 16 SU/RPM when discharging.
    let _ = register_part(r, "create_connected:kinetic_battery", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        let discharging =
            matches!(q.data.get(&"Discharging".into()), Some(Tag::Byte(b)) if *b != 0);
        let full = matches!(q.data.get(&"Full".into()), Some(Tag::Byte(b)) if *b != 0);
        let part = KineticPart::half(face);
        if discharging {
            Some(part.generating(32.0, 16.0))
        } else if full {
            Some(part.with_impact(0.0))
        } else {
            Some(part.with_impact(4.0))
        }
    });

    // Kinetic Bridge (sender) & Kinetic Bridge Destination (receiver).
    let _ = register_part(r, "create_connected:kinetic_bridge", kin_be, |q| {
        let face = q
            .property("facing")
            .and_then(create_kinetics::parse_direction)
            .unwrap_or(mod_api::Direction::North);
        Some(KineticPart::half(create_kinetics::opposite(face)))
    });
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
        let part = KineticPart::half(create_kinetics::opposite(face));
        Some(if rpm != 0.0 && cap > 0.0 {
            part.generating(rpm, cap)
        } else {
            part
        })
    });
}

/// Start a 10-tick hand-crank impulse on a `crank_wheel` or `large_crank_wheel`.
pub fn crank_wheel_click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(be) = host.block_entity(level, pos) else {
        return false;
    };
    let _ = be.merge_data(host, Compound::from([("CrankTicks".into(), Tag::Int(10))]));
    create_kinetics::refresh(host, level, pos)
}

/// Update `Discharging` / `Full` flags on a Kinetic Battery BE and refresh Create kinetics on change.
pub fn set_battery_mode(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    discharging: bool,
    full: bool,
) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let (prev_d, prev_f) = be
        .data(&*host)
        .map(|d| {
            (
                matches!(d.get(&"Discharging".into()), Some(Tag::Byte(b)) if *b != 0),
                matches!(d.get(&"Full".into()), Some(Tag::Byte(b)) if *b != 0),
            )
        })
        .unwrap_or((false, false));
    if prev_d != discharging || prev_f != full {
        let _ = be.merge_data(
            host,
            Compound::from([
                ("Discharging".into(), Tag::Byte(if discharging { 1 } else { 0 })),
                ("Full".into(), Tag::Byte(if full { 1 } else { 0 })),
            ]),
        );
        let _ = create_kinetics::refresh(host, level, pos);
    }
}

/// Sync a linked `kinetic_bridge_destination` from its source `kinetic_bridge` network.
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
        let st = create_kinetics::stress(src_level, src_pos).map(|s| (s.impact, s.capacity, s.overstressed));
        compute_bridge_output(spd, st)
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
