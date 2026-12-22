//! The reactor's blocks, block entities, capabilities and parts.
//!
//! Upstream's reactor is a multiblock: a controller at its centre drives rod
//! inputs, fluid inputs, energy outputs and alarms on the shell, and the
//! controller's tick turns the whole thing into kinetic stress. This module
//! registers the blocks and wires the controller (see [`controller`]) and the
//! satellite blocks to the multiblock.

use mod_api::{
    BlockEntityPart, BlockPart, BlockUpdateFlags, Host, HostBlockStates, HostSide, ItemKey,
    LevelWriteHost, ModContainer, ModContainerInsertRule, ModFluidTanks, OnPlaceEvent, Registrar,
    ServerHost, UseItemOnEvent, UseWithoutItemEvent,
};
use std::sync::OnceLock;

use crate::reactor::controller;
use crate::reactor::logic;

pub const CONTROLLER: &str = "createnuclear:reactor_controller";
pub const CASING: &str = "createnuclear:reactor_casing";
pub const CORE: &str = "createnuclear:reactor_core";
pub const COOLER: &str = "createnuclear:reactor_cooler";
pub const FRAME: &str = "createnuclear:reactor_frame";
pub const ROD_INPUT: &str = "createnuclear:reactor_rod_input";
pub const FLUID_INPUT: &str = "createnuclear:reactor_fluid_input";
pub const OUTPUT: &str = "createnuclear:reactor_output";
pub const ALARM: &str = "createnuclear:reactor_alarm";
pub const ENRICHING_CAMPFIRE: &str = "createnuclear:enriching_campfire";

/// The default tank capacity of an unattached fluid input
/// (`ReactorFluidInputEntity.DEFAULT_CAPACITY`).
pub const FLUID_INPUT_CAPACITY: i32 = 16000;

/// The rod items, resolved at registration so slot filters can compare without a host.
static ROD_ITEMS: OnceLock<Vec<ItemKey>> = OnceLock::new();
/// The blueprint item, resolved at registration.
static BLUEPRINT_ITEM: OnceLock<ItemKey> = OnceLock::new();
/// The lava particle of the campfire's random tick.
static CAMPFIRE_LAVA: OnceLock<mod_api::ParticleKey> = OnceLock::new();

fn all_faces<T: Clone>(value: T) -> [Vec<T>; 6] {
    std::array::from_fn(|_| vec![value.clone()])
}

fn flags() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

/// Register every reactor block, block entity and capability.
pub fn register(r: &mut dyn Registrar) {
    crate::reactor::menus::register(r);
    let rods = [
        logic::URANIUM_ROD.item,
        logic::THORIUM_ROD.item,
        logic::GRAPHITE_ROD.item,
    ]
    .iter()
    .map(|id| r.item_key(id))
    .collect();
    let _ = ROD_ITEMS.set(rods);
    let _ = BLUEPRINT_ITEM.set(r.item_key("createnuclear:reactor_blueprint_item"));

    register_controller(r);
    register_multiblock_parts(r);
    register_rod_input(r);
    register_fluid_input(r);
    register_output(r);
    register_alarm(r);
    register_campfire(r);
}

fn register_controller(r: &mut dyn Registrar) {
    let key = r.block_key(CONTROLLER);
    // One blueprint slot, reachable from every face: the controller's inventory.
    r.block_container(
        &key,
        ModContainer {
            slots: 1,
            faces: all_faces(0usize),
            inputs: vec![0],
            outputs: vec![0],
            insert_rules: vec![ModContainerInsertRule::OnlyWhenEmpty],
            menu: None,
            ..Default::default()
        },
    );
    let kind = r
        .block_entity_type("reactor_controller")
        .blocks(&[CONTROLLER])
        .build();
    if let Err(e) = r.block_entity_part(&kind, controller::ControllerPart) {
        log::error!("createnuclear: the reactor controller part was refused: {e:?}");
    }
}

fn register_multiblock_parts(r: &mut dyn Registrar) {
    for (name, id) in [
        ("reactor_casing", CASING),
        ("reactor_core", CORE),
        ("reactor_cooler", COOLER),
        ("reactor_frame", FRAME),
    ] {
        let key = r.block_key(id);
        if name != "reactor_cooler" {
            let kind = r.block_entity_type(name).blocks(&[id]).build();
            let _ = r.block_entity_part(&kind, MultiblockPart);
        } else {
            r.block_part(key, MultiblockPart);
        }
    }
}

/// A block of the reactor shell tells the controller to rescan when placed.
struct MultiblockPart;

#[mod_api::sunrise_part]
impl BlockPart for MultiblockPart {
    /// `AbstractReactorMultiblockPart.onPlace`: `pattern.findController(pos, level, true)`.
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        controller::find_controller(level, to_array(event.pos), true);
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for MultiblockPart {}

/// The SDK's `BlockPos` as the tuple the reactor's pure code uses.
fn to_array(pos: mod_api::BlockPos) -> [i32; 3] {
    [pos.x, pos.y, pos.z]
}

fn register_rod_input(r: &mut dyn Registrar) {
    let key = r.block_key(ROD_INPUT);
    // `ReactorRodInputInventory`: one slot, rods only, all faces.
    r.block_container(
        &key,
        ModContainer {
            slots: 1,
            faces: all_faces(0usize),
            inputs: vec![0],
            outputs: vec![0],
            insert_rules: vec![ModContainerInsertRule::SameKind],
            // `ReactorRodInputEntity.createMenu`: the 1-slot storage menu.
            menu: Some(crate::reactor::menus::ROD_MENU.to_owned()),
            ..Default::default()
        },
    );
    let kind = r
        .block_entity_type("reactor_input")
        .blocks(&[ROD_INPUT])
        .build();
    let _ = r.block_entity_part(&kind, RodInputPart);
}

/// The rod input's slot admits only fuel or cooler rods.
struct RodInputPart;

impl RodInputPart {
    /// Whether `stack` is a fuel or cooler rod, as `isItemValid` asks.
    fn is_rod(stack: &mod_api::ItemStack) -> bool {
        ROD_ITEMS
            .get()
            .is_some_and(|rods| rods.contains(&stack.item()))
    }
}

#[mod_api::sunrise_part]
impl BlockPart for RodInputPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for RodInputPart {
    /// `ReactorRodInputInventory.isItemValid`: only rods enter slot 0.
    fn can_place_item(&self, event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        if event.slot != 0 {
            return Some(false);
        }
        Some(RodInputPart::is_rod(event.stack))
    }
}

fn register_fluid_input(r: &mut dyn Registrar) {
    let key = r.block_key(FLUID_INPUT);
    // Upstream's single tank; its capacity grows with the assembled reactor,
    // which a registered tank's fixed capacity cannot follow.
    let mut tanks = ModFluidTanks::default();
    tanks.tanks = vec![FLUID_INPUT_CAPACITY];
    tanks.faces = all_faces(0usize);
    tanks.inputs = vec![0];
    tanks.outputs = vec![0];
    r.block_fluids(&key, tanks);
    let kind = r
        .block_entity_type("reactor_fluid_input")
        .blocks(&[FLUID_INPUT])
        .build();
    let _ = r.block_entity_part(&kind, FluidInputPart);
}

/// The fluid input's tank.
struct FluidInputPart;

/// The amount in each fluid input last sent to clients.
static SENT: std::sync::LazyLock<std::sync::Mutex<Sent>> =
    std::sync::LazyLock::new(Default::default);

type Sent = std::collections::HashMap<(mod_api::DimensionKey, [i32; 3]), (Option<String>, i32)>;

fn sent() -> std::sync::MutexGuard<'static, Sent> {
    SENT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn forget_sent() {
    sent().clear();
}

#[mod_api::sunrise_part]
impl BlockPart for FluidInputPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for FluidInputPart {
    /// Sends the tank to clients, for goggles, while it changes.
    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event
            .subject
            .with_view(|view| (view.position(), view.level()))
        else {
            return;
        };
        let time = level.game_time(&*event.subject.host()).unwrap_or(0);
        if time % crate::reactor::display::INTERVAL != 0 {
            return;
        }
        let Some(held) = event
            .subject
            .with_view(|view| crate::fluid_util::tank_fluid(view.nbt(), 0))
        else {
            return;
        };
        let before = sent().insert((level.dimension(), pos), held.clone());
        if before.is_some_and(|before| before != held) {
            let _ = level.send_block_updated(event.subject.host(), pos);
        }
    }

    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<mod_api::Compound> {
        let fluids = event.entity.nbt().get(&"fluids".into())?.clone();
        Some(mod_api::Compound::from([("fluids".into(), fluids)]))
    }

    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::PreRemoveSideEffectsEvent<'_>,
    ) {
        if let Some(dimension) = level.dimension() {
            sent().remove(&(dimension, to_array(event.pos)));
        }
    }

    fn on_chunk_unloaded(&self, host: HostSide, event: &mut mod_api::OnChunkUnloadedEvent<'_>) {
        if let HostSide::Server(host) = host
            && let Some(level) = host.level(host.dimension())
        {
            sent().remove(&(level.dimension(), event.pos));
        }
    }
}

fn register_output(r: &mut dyn Registrar) {
    let kind = r
        .block_entity_type("reactor_output")
        .blocks(&[OUTPUT])
        .build();
    let _ = r.block_entity_part(&kind, OutputPart);
    crate::create_api::register_output_kinetic_part(r, &kind);
}

struct OutputPart;

#[mod_api::sunrise_part]
impl BlockPart for OutputPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for OutputPart {
    /// Keep the speed in the update tag so the client's kinetic part turns
    /// with the server's.
    fn block_entity_update_tag(
        &self,
        event: &mut mod_api::BlockEntityUpdateTagEvent<'_>,
    ) -> Option<mod_api::Compound> {
        let mut tag = crate::create_api::synced_keys(event.entity.nbt());
        if let Some(speed) = event.entity.nbt().get(&"generatedSpeed".into()) {
            tag.insert("generatedSpeed".into(), speed.clone());
        }
        Some(tag)
    }
}

fn register_alarm(r: &mut dyn Registrar) {
    let kind = r
        .block_entity_type("reactor_alarm")
        .blocks(&[ALARM])
        .build();
    let _ = r.block_entity_part(&kind, AlarmPart);
}

/// The alarm's redstone state, with the sound loop left to the client.
struct AlarmPart;

#[mod_api::sunrise_part]
impl BlockPart for AlarmPart {
    /// `ReactorAlarm.neighborChanged`: follow the redstone signal.
    fn neighbor_changed(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut mod_api::NeighborChangedEvent,
    ) {
        let powered = {
            let facts = level.block_states();
            event.state.property(&facts, "powered").ok().flatten() == Some("true")
        };
        let signal = level
            .has_neighbor_signal(to_array(event.pos))
            .unwrap_or(false);
        if powered != signal {
            let _ = level.set_block_property(
                to_array(event.pos),
                "powered",
                if signal { "true" } else { "false" },
                flags(),
            );
        }
    }

    /// `ReactorAlarm.getStateForPlacement`: start powered when placed beside a signal.
    fn on_place(&self, level: &mut dyn LevelWriteHost, event: &mut OnPlaceEvent) {
        if level
            .has_neighbor_signal(to_array(event.pos))
            .unwrap_or(false)
        {
            let _ = level.set_block_property(to_array(event.pos), "powered", "true", flags());
        }
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for AlarmPart {}

fn register_campfire(r: &mut dyn Registrar) {
    let _ = CAMPFIRE_LAVA.set(r.particle_key("minecraft:lava"));
    let campfire = r.block_key(ENRICHING_CAMPFIRE);
    r.block_part(campfire, CampfirePart);
}

/// `EnrichingCampfireBlock.animateTick`: crackle and lava specks while lit.
struct CampfirePart;

#[mod_api::sunrise_part]
impl BlockPart for CampfirePart {
    fn animate_tick(
        &self,
        host: &mut dyn mod_api::ClientHost,
        event: &mut mod_api::AnimateTickEvent<'_>,
    ) {
        let lit = {
            let facts = host.block_states();
            event.state.property(&facts, "lit").ok().flatten() == Some("true")
        };
        if !lit {
            return;
        }
        let pos = event.pos;
        let center = [
            f64::from(pos.x) + 0.5,
            f64::from(pos.y) + 0.5,
            f64::from(pos.z) + 0.5,
        ];
        if event.random.next_int_bound(10) == 0 {
            let sound = mod_api::SoundPlay::at(
                "minecraft:block.campfire.crackle",
                mod_api::SoundSource::Blocks,
                center,
            )
            .with_volume(0.5 + event.random.next_float())
            .with_pitch(event.random.next_float() * 0.7 + 0.6);
            let _ = host.play_local_sound(&sound, 0);
        }
        if event.random.next_int_bound(5) == 0 {
            let count = event.random.next_int_bound(1) + 1;
            let Some(particle) = CAMPFIRE_LAVA.get() else {
                return;
            };
            let options = mod_api::ParticleOptions::simple(*particle);
            for _ in 0..count {
                let vx = f64::from(event.random.next_float()) / 2.0;
                let vz = f64::from(event.random.next_float()) / 2.0;
                let _ = host.add_particle(&options, center, [vx, 5.0e-5, vz]);
            }
        }
    }
}

/// The blueprint-only filter of the controller slot, for `use_item_on`.
pub fn controller_accepts(stack: &mod_api::ItemStack, host: &dyn Host) -> bool {
    stack.item().id(host) == Some("createnuclear:reactor_blueprint_item")
}

/// The blueprint-only filter of the controller slot, hostless for `can_place_item`.
pub fn is_blueprint_item(item: ItemKey) -> bool {
    BLUEPRINT_ITEM.get() == Some(&item)
}

/// The block part that makes a shell block tell its controller about changes.
pub fn is_shell_block(id: &str) -> bool {
    matches!(
        id,
        CASING | CORE | COOLER | FRAME | ROD_INPUT | FLUID_INPUT | OUTPUT | ALARM
    )
}

/// Unused re-exports kept for the controller's registration helpers.
#[allow(dead_code)]
fn _markers(_: &mut UseItemOnEvent<'_>, _: &mut UseWithoutItemEvent<'_>) {}
#[allow(dead_code)]
fn _host(_: &mut dyn ServerHost) {}
#[allow(dead_code)]
fn _side(_: HostSide) {}
