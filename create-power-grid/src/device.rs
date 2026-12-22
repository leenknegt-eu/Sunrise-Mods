//! In-world electric devices: the block entities that build circuits for the
//! grid, the wire item interaction and the per-level tick.
//!
//! Wires are the grid's records rather than entities: each connector's saved
//! data lists the wires that reach its terminals, and a wire is rebuilt from
//! either end when its chunk loads. This keeps the whole server-side wire
//! network without a custom entity, at the cost of the cosmetic wire entity
//! upstream renders. A wire takes its items from the player and drops them
//! when it is cut or loses an end; [`WorldGrid`] remembers the wires that went,
//! so that an end saved before then can't bring one back.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::create_kinetics;
use crate::grid::{DeviceKind, Endpoint, ThermalOutcome, WorldGrid, ambient_temperature, WireLink};
use crate::menu::{self, Kind};
use crate::settings::Setting;
use crate::settings;
use crate::terminals::{self, TerminalBox};
use crate::wire_model;
use mod_api::{
    BlockEntityOnLoadEvent, BlockEntityPart, BlockEntitySaveAdditionalEvent, BlockEntitySideScope,
    BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockStates,
    BlockUpdateFlags, Compound, DimensionKey, Direction, ExplosionInteraction, ExplosionSettings,
    HostBlockStates, HostSide, InteractionResult, ItemStack, LevelHost, LevelRef, LevelTickPreEvent,
    OnChunkUnloadedEvent, PlayerRef, PreRemoveSideEffectsEvent, Registrar, ServerHost, SoundSource, Tag,
    Text, UseItemOnEvent, UseWithoutItemEvent,
};

static GROUNDING_ROD_TYPE: std::sync::OnceLock<mod_api::BlockEntityTypeKey> = std::sync::OnceLock::new();

thread_local! {
    /// One grid per dimension.
    static GRIDS: RefCell<HashMap<DimensionKey, WorldGrid>> = RefCell::new(HashMap::new());
    /// The terminal a player started a wire at, with the wire item.
    static PENDING: RefCell<HashMap<u128, (Endpoint, String)>> = RefCell::new(HashMap::new());
    /// Per-block tick counters, for the devices whose upstream lazy tick is slower.
    static TICKS: RefCell<HashMap<(DimensionKey, [i32; 3]), u32>> = RefCell::new(HashMap::new());
    /// The goggle reading last sent to clients, and the checks since.
    static SENT: RefCell<HashMap<(DimensionKey, [i32; 3]), ([f32; 2], u32)>> = RefCell::new(HashMap::new());
    /// The wires that lost an end with the block there, whose items drop on the next tick: a
    /// block's removal can't drop any itself.
    static LOST: RefCell<Vec<(DimensionKey, [i32; 3], WireLink)>> = const { RefCell::new(Vec::new()) };
}

/// How often a goggle reading is checked, and after how many checks it is sent unchanged, so a
/// client that just loaded the block gets it too.
const GOGGLE_TICKS: u32 = 10;
const GOGGLE_RESEND_CHECKS: u32 = 4;

/// `GroundingRodBlockEntity`'s config defaults (`CElectricity`).
const GROUNDING_MINIMUM_BLOCKS: i32 = 10;
const GROUNDING_MAXIMUM_BLOCKS: i32 = 64;
const GROUNDING_HIGHEST_RESISTANCE: f64 = 5000.0;
const GROUNDING_LOWEST_RESISTANCE: f64 = 1.0;
/// The rod's lazy tick rate.
const GROUNDING_SCAN_TICKS: u32 = 20;

/// The LV switch's contact resistance (`CResistance` from the block).
const LV_SWITCH_RESISTANCE: f64 = 0.15;
/// The MV switch's contact resistance.
const MV_SWITCH_RESISTANCE: f64 = 0.05;
/// The creative voltage source's internal resistance, the
/// `ProvidedVoltageSourceCoupling` its circuit builds.
const CREATIVE_SOURCE_RESISTANCE: f64 = 1e-4;

/// Whether a block entity is due this tick, counting per position (upstream's
/// lazy tick).
fn due(dimension: DimensionKey, pos: [i32; 3], every: u32) -> bool {
    TICKS.with(|ticks| {
        let mut ticks = ticks.borrow_mut();
        let counter = ticks.entry((dimension, pos)).or_insert(0);
        *counter += 1;
        if *counter >= every {
            *counter = 0;
            true
        } else {
            false
        }
    })
}

fn with_grid<R>(dimension: DimensionRef, f: impl FnOnce(&mut WorldGrid) -> R) -> R {
    GRIDS.with(|grids| {
        let mut grids = grids.borrow_mut();
        let grid = grids
            .entry(dimension.0)
            .or_insert_with(WorldGrid::new);
        f(grid)
    })
}

/// A dimension key that borrows nothing from the host that named it.
#[derive(Clone, Copy, Debug)]
struct DimensionRef(DimensionKey);

impl DimensionRef {
    fn of(level: LevelRef) -> Self {
        Self(level.dimension())
    }
}

/// Every device the port has a circuit for. Settings a player changes in a
/// menu come from the block entity's saved data; a fresh device uses
/// upstream's defaults.
fn device_spec(block: &str, data: &Compound) -> Option<DeviceKind> {
    let scroll = menu::scroll(data);
    Some(match block {
        "powergrid:wire_connector" => DeviceKind::Connector,
        "powergrid:grounding_rod" => DeviceKind::GroundRod,
        "powergrid:power_resistor" => DeviceKind::Resistor {
            resistance: settings::resistor_value(Setting::Resistance.read(data)),
        },
        "powergrid:creative_voltage_source" => DeviceKind::VoltageSource {
            voltage: settings::creative_value(scroll, 1.0),
            resistance: CREATIVE_SOURCE_RESISTANCE,
        },
        "powergrid:lv_switch" => DeviceKind::Switch {
            resistance: LV_SWITCH_RESISTANCE,
            on: false,
        },
        "powergrid:mv_switch" => DeviceKind::Switch {
            resistance: MV_SWITCH_RESISTANCE,
            on: false,
        },
        "powergrid:fuse_holder" => DeviceKind::Fuse {
            resistance: settings::FUSE_RESISTANCE,
            max_current: f64::from(Setting::FuseRating.read(data)),
        },
        "powergrid:current_gauge" => DeviceKind::Resistor {
            resistance: settings::Gauge::Current.series_resistance(0),
        },
        "powergrid:voltage_gauge" => DeviceKind::Resistor {
            resistance: settings::Gauge::Voltage.series_resistance(gauge_range(block, data)),
        },
        "powergrid:power_gauge" => DeviceKind::PowerMeter {
            series: settings::Gauge::Power.series_resistance(0),
            shunt: settings::Gauge::Power
                .shunt_resistance(gauge_range(block, data))
                .unwrap_or(200_000.0),
        },
        "powergrid:energy_meter" => DeviceKind::EnergyMeter {
            series: settings::ENERGY_METER_SERIES,
            shunt: settings::ENERGY_METER_SHUNT,
            wh: settings::boolean(data, settings::WH),
        },
        "powergrid:heating_coil" => DeviceKind::HeatingCoil,
        "powergrid:battery" => DeviceKind::Battery,
        "powergrid:basin_heater" => DeviceKind::BasinHeater,
        "powergrid:electric_motor" => DeviceKind::ElectricMotor {
            resistance: crate::generator::MOTOR_RESISTANCE,
        },
        "powergrid:constant_speed_motor" => DeviceKind::ConstantSpeedMotor {
            resistance: crate::generator::MOTOR_RESISTANCE,
            speed: menu::motor_speed(data),
        },
        "powergrid:generator_commutator" | "powergrid:generator_vertical_commutator" => {
            DeviceKind::Commutator {
                resistance: crate::generator::MIN_WIRE_RESISTANCE,
                inertia: crate::generator::GENERATOR_COMMUTATOR_INERTIA,
            }
        }
        "powergrid:winding" => DeviceKind::Winding {
            resistance: crate::generator::WINDING_RESISTANCE,
            inductance: crate::generator::WINDING_RESISTANCE
                * crate::generator::WINDING_INDUCTANCE_RATIO,
            // Filled from the block state when the device loads.
            magnetic_axis: 0,
        },
        _ => return None,
    })
}

/// The range set on a gauge.
fn gauge_range(block: &str, data: &Compound) -> i32 {
    Setting::of_block(block).map_or(0, |setting| setting.read(data))
}

/// Whether a block is one of the ported devices.
fn has_device(block: &str) -> bool {
    device_blocks().contains(&block)
}

/// The device blocks, once.
const DEVICE_BLOCKS: &[&str] = &[
    "powergrid:wire_connector",
    "powergrid:grounding_rod",
    "powergrid:power_resistor",
    "powergrid:creative_voltage_source",
    "powergrid:lv_switch",
    "powergrid:mv_switch",
    "powergrid:energy_meter",
    "powergrid:battery",
    "powergrid:basin_heater",
    "powergrid:fuse_holder",
    "powergrid:current_gauge",
    "powergrid:voltage_gauge",
    "powergrid:power_gauge",
    "powergrid:heating_coil",
    "powergrid:electric_motor",
    "powergrid:constant_speed_motor",
    "powergrid:generator_commutator",
    "powergrid:generator_vertical_commutator",
    "powergrid:winding",
];

fn device_blocks() -> &'static [&'static str] {
    DEVICE_BLOCKS
}

/// Blocks that are rotor assembly parts without a circuit of their own: their
/// block entities only join the assembly map.
const ROTOR_BLOCKS: &[&str] = &[
    "powergrid:generator_induction_rotor",
    "powergrid:generator_large_induction_rotor",
    "powergrid:generator_commutator",
    "powergrid:generator_vertical_commutator",
    "powergrid:generator_clutch",
];

fn rotor_blocks() -> &'static [&'static str] {
    ROTOR_BLOCKS
}

fn direction_of(name: &str) -> Direction {
    match name {
        "down" => Direction::Down,
        "up" => Direction::Up,
        "east" => Direction::East,
        "west" => Direction::West,
        "south" => Direction::South,
        _ => Direction::North,
    }
}

fn direction_from_normal(normal: [i32; 3]) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == normal)
}

/// Whether an item opens the energy meter's menu: `EnergyMeterBlock.use`
/// passes a wrench, a wire connects instead, and the wire cutter cuts.
fn energy_meter_opens(item: Option<&str>, wrench: bool) -> bool {
    !wrench
        && item != Some("powergrid:wire_cutter")
        && item.map_or(true, |id| wire_model::entry_for_item(id).is_none())
}

/// Whether Create takes a stack for a wrench.
#[cfg(not(test))]
fn is_wrench(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    create::api::wrench::is_wrench_stack(host, stack)
}

#[cfg(test)]
fn is_wrench(_host: &dyn mod_api::Host, _stack: &ItemStack) -> bool {
    false
}

/// The block's facing, from its state.
fn facing(state: BlockState, facts: &BlockStates<'_>) -> Direction {
    state
        .property(facts, "facing")
        .ok()
        .flatten()
        .map(direction_of)
        .unwrap_or(Direction::North)
}

/// The terminal boxes of a block's state, for the blocks whose upstream
/// terminal collection is ported. `None` for the others, which fall back to
/// face-based terminals.
fn terminal_boxes(block: &str, state: BlockState, facts: &BlockStates<'_>) -> Option<Vec<TerminalBox>> {
    let facing = facing(state, facts);
    let int = |name: &str| {
        state
            .property(facts, name)
            .ok()
            .flatten()
            .and_then(|value| value.parse::<i32>().ok())
    };
    let boolean = |name: &str| {
        state
            .property(facts, name)
            .ok()
            .flatten()
            .map(|value| value == "true")
    };
    Some(match block {
        "powergrid:wire_connector" => vec![terminals::connector_terminal(
            facing,
            TerminalBox::new(5.0, 0.0, 5.0, 11.0, 10.0, 11.0),
        )],
        "powergrid:grounding_rod" => vec![TerminalBox::new(6.0, 0.0, 6.0, 10.0, 2.0, 10.0)],
        "powergrid:power_resistor" => {
            let along = boolean("axis_along_first").unwrap_or(false);
            terminals::surface_terminals(
                facing,
                along,
                &[
                    TerminalBox::new(7.0, 4.0, 0.5, 9.0, 6.0, 3.0),
                    TerminalBox::new(7.0, 4.0, 13.0, 9.0, 6.0, 15.5),
                ],
            )
        }
        "powergrid:fuse_holder" => {
            let along = boolean("axis_along_first").unwrap_or(false);
            terminals::surface_terminals(
                facing,
                along,
                &[
                    TerminalBox::new(7.0, 1.0, 2.5, 9.0, 3.0, 3.5),
                    TerminalBox::new(7.0, 1.0, 12.5, 9.0, 3.0, 13.5),
                ],
            )
        }
        "powergrid:lv_switch" | "powergrid:mv_switch" => terminals::switch_terminals(
            facing,
            int("rotation").unwrap_or(0),
            &[
                TerminalBox::new(6.5, 0.0, 2.5, 9.5, 2.0, 4.5),
                TerminalBox::new(6.5, 0.0, 11.5, 9.5, 2.0, 13.5),
            ],
        ),
        // `GaugeBlock.TERMINALS_NORTH`: positive then negative.
        "powergrid:current_gauge" | "powergrid:voltage_gauge" => {
            terminals::horizontal_terminals(
                facing,
                &[
                    TerminalBox::new(14.0, 13.0, 6.0, 16.0, 15.0, 10.0),
                    TerminalBox::new(0.0, 13.0, 6.0, 2.0, 15.0, 10.0),
                ],
            )
        }
        // `PowerGaugeBlock.TERMINALS_NORTH`: series, series, common.
        "powergrid:power_gauge" => terminals::horizontal_terminals(
            facing,
            &[
                TerminalBox::new(14.0, 13.0, 6.0, 16.0, 15.0, 10.0),
                TerminalBox::new(0.0, 13.0, 6.0, 2.0, 15.0, 10.0),
                TerminalBox::new(6.0, 13.0, 13.0, 10.0, 15.0, 15.0),
            ],
        ),
        // `EnergyMeterBlock.TERMINALS_NORTH`: input, output, common.
        "powergrid:energy_meter" => terminals::horizontal_terminals(
            facing,
            &[
                TerminalBox::new(2.0, 16.0, 0.0, 5.0, 18.0, 2.0),
                TerminalBox::new(11.0, 16.0, 0.0, 14.0, 18.0, 2.0),
                TerminalBox::new(6.5, 16.0, 0.0, 9.5, 18.0, 2.0),
            ],
        ),
        // `CreativeSourceBlock.TERMINALS`.
        "powergrid:creative_voltage_source" => terminals::horizontal_terminals(
            facing,
            &[
                TerminalBox::new(9.5, 14.0, 6.5, 12.5, 16.0, 9.5),
                TerminalBox::new(3.5, 14.0, 6.5, 6.5, 16.0, 9.5),
            ],
        ),
        _ => return None,
    })
}

/// The terminal under a click: upstream checks the hit point against each
/// terminal box. Blocks without a ported collection answer by the clicked
/// face against `facing` and its opposite.
fn clicked_terminal(
    block: &str,
    state: BlockState,
    facts: &BlockStates<'_>,
    pos: [i32; 3],
    hit: mod_api::BlockHit,
) -> Option<u32> {
    if let Some(boxes) = terminal_boxes(block, state, facts) {
        let local = [
            hit.point[0] - pos[0] as f64,
            hit.point[1] - pos[1] as f64,
            hit.point[2] - pos[2] as f64,
        ];
        return boxes
            .iter()
            .position(|terminal| terminal.contains(local))
            .map(|index| index as u32);
    }
    let facing = facing(state, facts);
    let direction = direction_from_normal(hit.face)?;
    let faces = [facing, facing.opposite()];
    faces
        .iter()
        .position(|candidate| *candidate == direction)
        .map(|index| index as u32)
}

pub fn register(r: &mut dyn Registrar) {
    menu::register(r);
    let mut kinetic_kinds: Vec<(&'static str, mod_api::BlockEntityTypeKey)> = Vec::new();
    for &block in device_blocks() {
        let name = block.trim_start_matches("powergrid:");
        let kind = r.block_entity_type(name).blocks(&[block]).build();
        if block == "powergrid:grounding_rod" {
            let _ = GROUNDING_ROD_TYPE.set(kind);
        }
        let _ = r.block_entity_part(&kind, DevicePart);
        menu::bind_container(r, block);
        kinetic_kinds.push((block, kind));
    }
    // Rotor assembly parts without a circuit still need a block entity part,
    // which is what joins them to the assembly map.
    let devices = device_blocks();
    for &block in rotor_blocks() {
        if devices.contains(&block) {
            continue;
        }
        let name = block.trim_start_matches("powergrid:");
        let kind = r.block_entity_type(name).blocks(&[block]).build();
        let _ = r.block_entity_part(&kind, DevicePart);
    }
    #[cfg(not(test))]
    {
        settings::register_boxes(r, &kinetic_kinds);
        register_kinetic_parts(r, &kinetic_kinds);
    }
}

struct DevicePart;

fn block_id(state: BlockState, host: &dyn mod_api::Host) -> Option<String> {
    state.block().id(host).map(str::to_owned)
}

#[mod_api::sunrise_part]
impl BlockPart for DevicePart {
    fn use_item_on(&self, host: HostSide, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let block = block_id(event.state, &*host)?;
        let stack = click.stack.clone();
        let item_id = stack
            .as_ref()
            .and_then(|stack| stack.item().id(&*host))
            .map(str::to_owned);
        let wrench = stack.as_ref().is_some_and(|stack| is_wrench(&*host, stack));
        // A wrench on a device with a menu opens it, the port's stand-in for
        // the value boxes Create's API can't hold. The energy meter passes the wrench through,
        // as its block does.
        if wrench
            && Kind::of_block(&block).is_some_and(|kind| kind != Kind::EnergyMeter)
            && let (Some(level), Some(player)) =
                (host.level(host.dimension()), host.player(click.player))
        {
            return Some(if open_menu(host, player, level, click.pos) {
                InteractionResult::Success
            } else {
                InteractionResult::Fail
            });
        }
        // `EnergyMeterBlock.use`: any item but a wrench opens the menu.
        if block == "powergrid:energy_meter"
            && energy_meter_opens(item_id.as_deref(), wrench)
            && let (Some(level), Some(player)) =
                (host.level(host.dimension()), host.player(click.player))
        {
            return Some(if open_menu(host, player, level, click.pos) {
                InteractionResult::Success
            } else {
                InteractionResult::Fail
            });
        }
        // `FuseHolderBlock.useItemOn`: a wire closes a holder that is open or blown.
        if block == "powergrid:fuse_holder"
            && stack.as_ref().is_some_and(|stack| resets_fuse(&*host, stack))
            && let (Some(level), Some(player)) =
                (host.level(host.dimension()), host.player(click.player))
        {
            let dimension = DimensionRef::of(level);
            let state = with_grid(dimension, |grid| grid.fuse_state(click.pos));
            if state.is_some_and(|state| state != settings::FUSE_CLOSED) {
                if !crate::items::use_one(host, player, click.hand) {
                    return Some(InteractionResult::Fail);
                }
                with_grid(dimension, |grid| grid.set_fuse_state(click.pos, settings::FUSE_CLOSED));
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block_property(host, click.pos, "state", "closed", flags);
                mark_changed(host, level, click.pos);
                sound(host, level, click.pos, "powergrid:fuse_install", 1.0, 1.0);
                return Some(InteractionResult::Success);
            }
        }
        let facts = host.block_states();
        let terminal = clicked_terminal(&block, event.state, &facts, click.pos, click.hit)?;
        let stack = stack?;
        let item_id = stack.item().id(&*host)?.to_owned();
        let Some(level) = host.level(host.dimension()) else {
            return Some(InteractionResult::Fail);
        };
        let dimension = DimensionRef::of(level);
        let endpoint = Endpoint::new(click.pos, terminal);
        // The wire cutter removes every wire at this block.
        if item_id == "powergrid:wire_cutter" {
            let cut = with_grid(dimension, |grid| {
                let wires = wires_at(grid, click.pos);
                for link in &wires {
                    grid.disconnect(link.a, link.b);
                }
                wires
            });
            if !cut.is_empty() {
                sound(host, level, click.pos, "powergrid:wire_cut", 0.75, 1.25);
            }
            for link in cut {
                drop_wire(host, level, click.pos, &link);
            }
            return Some(InteractionResult::Success);
        }
        // Only wire items start or finish a connection.
        if wire_model::entry_for_item(&item_id).is_none() {
            return None;
        }

        let mut created = None;
        PENDING.with(|pending| {
            let mut pending = pending.borrow_mut();
            match pending.get(&click.player).cloned() {
                None => {
                    pending.insert(click.player, (endpoint, item_id.clone()));
                }
                Some((first, _)) if first == endpoint => {
                    pending.remove(&click.player);
                }
                Some((first, first_item)) => {
                    pending.remove(&click.player);
                    created = Some((first, first_item, endpoint));
                }
            }
        });
        let Some((first, first_item, second)) = created else {
            return Some(InteractionResult::Success);
        };
        if first_item != item_id {
            return Some(InteractionResult::Fail);
        }
        let Some(entry) = wire_model::entry_for_item(&first_item) else {
            return Some(InteractionResult::Fail);
        };
        let length = distance(first, second);
        if length > entry.maximum_length {
            return Some(InteractionResult::Fail);
        }
        // Both ends must still be there, and not joined yet, before anything is paid.
        let free = with_grid(dimension, |grid| {
            grid.has_terminal(first) && grid.has_terminal(second) && grid.wire(first, second).is_none()
        });
        let Some(player) = host.player(click.player).filter(|_| free) else {
            return Some(InteractionResult::Fail);
        };
        if !crate::items::pay(host, player, &first_item, wire_items(&entry, length)) {
            let missing = Text::translate("powergrid.message.connection_missing_items", Vec::new());
            let _ = player.action_bar(host, crate::goggles::styled(missing, "red"));
            return Some(InteractionResult::Fail);
        }
        if !with_grid(dimension, |grid| grid.connect(first, second, entry, length)) {
            return Some(InteractionResult::Fail);
        }
        mark_changed(host, level, first.pos);
        mark_changed(host, level, second.pos);
        Some(InteractionResult::Success)
    }

    fn use_without_item(&self, host: HostSide, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return None;
        };
        let block = block_id(event.state, &*host)?;
        // The energy meter opens on an empty hand too.
        if block == "powergrid:energy_meter" {
            let level = host.level(host.dimension())?;
            let player = host.player(click.player)?;
            return Some(if open_menu(host, player, level, click.pos) {
                InteractionResult::Success
            } else {
                InteractionResult::Fail
            });
        }
        // `FuseHolderBlock.useWithoutItem`: a hand takes a blown fuse out.
        if block == "powergrid:fuse_holder" {
            let level = host.level(host.dimension())?;
            let dimension = DimensionRef::of(level);
            let state = with_grid(dimension, |grid| grid.fuse_state(click.pos));
            if state == Some(settings::FUSE_BLOWN) {
                with_grid(dimension, |grid| {
                    grid.set_fuse_state(click.pos, settings::FUSE_OPEN)
                });
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block_property(host, click.pos, "state", "open", flags);
                mark_changed(host, level, click.pos);
                return Some(InteractionResult::Success);
            }
            return None;
        }
        if block != "powergrid:lv_switch" && block != "powergrid:mv_switch" {
            return None;
        }
        let facts = host.block_states();
        clicked_terminal(&block, event.state, &facts, click.pos, click.hit)?;
        let Some(level) = host.level(host.dimension()) else {
            return None;
        };
        let dimension = DimensionRef::of(level);
        let open = event
            .state
            .property(&facts, "open")
            .ok()
            .flatten()
            .map(|open| open == "true")
            .unwrap_or(false);
        with_grid(dimension, |grid| grid.set_switch(click.pos, !open));
        if let Some(next) = event.state.with(&facts, "open", if open { "false" } else { "true" }).ok() {
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
            let _ = level.set_block(host, click.pos, next, flags);
        }
        // Mirror the state into the saved data the menu reads.
        if let Some(entity) = host.block_entity(level, click.pos) {
            let mut data = Compound::new();
            data.insert("open".into(), Tag::Byte(i8::from(!open)));
            let _ = entity.merge_data(host, data);
        }
        Some(InteractionResult::Success)
    }
}

/// Opens a block entity's menu for a player.
fn open_menu(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(entity) = host.block_entity(level, pos) else {
        return false;
    };
    matches!(player.open_menu(host, entity), Ok(true))
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DevicePart {
    /// Register the device's circuit when its block entity joins a level.
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        let BlockEntitySideScope::Server(scope) = &mut event.subject else {
            return;
        };
        let Some((pos, level, data)) = scope.with_view(|view| (view.position(), view.level(), view.nbt().clone())) else {
            return;
        };
        let dimension = DimensionRef::of(level);
        let host = scope.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        let Some(block) = block_id(state, &*host) else {
            return;
        };
        // A winding is a multipart sharing one coil: every part is recorded
        // with the main part that owns the coil (`WindingBlock.getMainBlockPos`),
        // and only the main builds the circuit (`WindingBlockEntity.isMain`).
        let mut winding_axis = None;
        if block == "powergrid:winding" {
            let facts = host.block_states();
            let axis = state
                .property(&facts, "axis")
                .ok()
                .flatten()
                .map(axis_property)
                .unwrap_or(1);
            let along_first =
                state.property(&facts, "axis_along_first").ok().flatten() == Some("true");
            winding_axis = Some(winding_magnetic_axis(axis, along_first));
            let part = state
                .property(&facts, "part")
                .ok()
                .flatten()
                .and_then(|part| part.parse::<i32>().ok())
                .unwrap_or(0);
            let Some(main) = winding_main_pos(level, &*host, pos, axis) else {
                return;
            };
            let mut line = vec![pos];
            // The main records its whole line, so a part whose block entity
            // loaded before the main's is still known once the main loads.
            if part == 0 {
                for step in 1..=2 {
                    let mut check = pos;
                    check[axis] += step;
                    let Some(next) = level.block_state(&*host, check) else {
                        break;
                    };
                    if block_id(next, &*host).as_deref() != Some("powergrid:winding") {
                        break;
                    }
                    line.push(check);
                }
            }
            with_grid(dimension, |grid| {
                for part_pos in line {
                    grid.register_winding_part(part_pos, main);
                }
            });
            if part != 0 {
                return;
            }
        }
        let Some(mut kind) = device_spec(&block, &data) else {
            return;
        };
        if let DeviceKind::Winding { magnetic_axis, .. } = &mut kind {
            *magnetic_axis = winding_axis.unwrap_or(0);
        }
        let (switch_open, placed_fuse) = {
            let facts = host.block_states();
            (
                state.property(&facts, "open").ok().flatten() == Some("true"),
                state.property(&facts, "state").ok().flatten().map(settings::fuse_state_from_name),
            )
        };
        // Only rebuild a wire when the peer block is loaded and still a
        // device: a stale saved endpoint must not resurrect a wire into a
        // removed block. A peer in an unloaded chunk is kept: its endpoint
        // becomes a placeholder node and migrates when the block loads, as
        // upstream's `globalExternalNodes` does.
        let saved: Vec<SavedWire> = saved_wires(&data, pos)
            .into_iter()
            .filter(|wire| {
                let peer_loaded = level.is_loaded(&*host, wire.peer.pos);
                let peer_is_device = peer_loaded
                    && level
                        .block_state(&*host, wire.peer.pos)
                        .and_then(|state| block_id(state, &*host))
                        .is_some_and(|block| has_device(&block));
                keep_saved_wire(peer_loaded, peer_is_device)
            })
            .collect();
        let existed = with_grid(dimension, |grid| grid.device(pos).is_some());
        with_grid(dimension, |grid| {
            grid.register_device(pos, kind);
            for wire in saved {
                restore_wire(grid, pos, wire);
            }
            // A rotor assembly part joins the assembly the commutator scans.
            let facts = host.block_states();
            if let Some(part) = rotor_part_of(state, &facts, &block) {
                grid.register_rotor_part(pos, part);
            }
            match grid.device(pos).map(|device| device.kind.clone()) {
                // The temperature, `ThermalBehaviour.read`.
                Some(DeviceKind::BasinHeater | DeviceKind::HeatingCoil) => {
                    let temperature = match data.get(&"Temperature".into()) {
                        Some(Tag::Double(bits)) => Some(f64::from_bits(*bits)),
                        // A float from a world another build saved.
                        Some(Tag::Float(bits)) => Some(f32::from_bits(*bits) as f64),
                        _ => None,
                    };
                    if let Some(temperature) = temperature {
                        grid.set_heater_temperature(pos, temperature, ambient_temperature(0.8));
                    }
                }
                // `BatteryBlockEntity.read`: the stored energy, or the initial charge.
                Some(DeviceKind::Battery) => {
                    let energy = settings::number(&data, settings::ENERGY)
                        .unwrap_or(crate::battery::ACID_CAPACITY * crate::battery::ACID_INITIAL_CHARGE);
                    grid.set_battery_energy(pos, energy);
                }
                // `FuseHolderBlockEntity.read`: the saved fuse state, or for a
                // holder just placed its block's. A device still in the grid
                // keeps its live state.
                Some(DeviceKind::Fuse { .. }) if !existed => {
                    let state = settings::int(&data, settings::FUSE_STATE)
                        .or(placed_fuse)
                        .unwrap_or(settings::FUSE_OPEN);
                    grid.set_fuse_state(pos, state);
                }
                // `EnergyMeterBlockEntity.read`: the saved counter.
                Some(DeviceKind::EnergyMeter { .. }) if !existed => {
                    let energy = settings::number(&data, settings::ENERGY).unwrap_or(0.0);
                    grid.set_energy_meter(pos, energy, energy);
                }
                // `CommutatorBlockEntity.read`: the saved EMF state and winding
                // resistance, and the rotor's speed.
                Some(DeviceKind::Commutator { .. }) => {
                    if let Some(node) = grid.device_node(pos, 2) {
                        if let Some(speed) = settings::number(&data, ANGULAR_VELOCITY) {
                            grid.set_rotor_speed(node, speed as f32);
                        }
                        if let Some(emf) = settings::number(&data, EMF_STATE) {
                            grid.set_generator_emf(node, emf);
                        }
                        if let Some(resistance) = settings::number(&data, RESISTANCE) {
                            grid.set_generator_resistance(node, resistance);
                        }
                    }
                }
                // The motors' generated figures, `ElectricMotorBlockEntity.read`.
                Some(DeviceKind::ElectricMotor { .. }) if !existed => {
                    if let Some(device) = grid.device_mut(pos) {
                        device.state = crate::grid::DeviceState::Motor {
                            avg_speed: 0.0,
                            generated_speed: f32_of(&data, GENERATED_SPEED),
                        };
                    }
                }
                Some(DeviceKind::ConstantSpeedMotor { .. }) if !existed => {
                    if let Some(device) = grid.device_mut(pos) {
                        device.state = crate::grid::DeviceState::ConstantSpeedMotor {
                            avg_speed: 0.0,
                            generated_su: f32_of(&data, GENERATED_STRESS),
                        };
                    }
                }
                // The block state is the switch's visible state.
                Some(DeviceKind::Switch { .. }) => grid.set_switch(pos, !switch_open),
                _ => {}
            }
            // `GroundingRodBlockEntity.read`: a saved resistance arms the wire.
            let is_rod = GROUNDING_ROD_TYPE.get() == Some(&event.id);
            if is_rod
                && let Some(Tag::Float(bits)) = data.get(&"Resistance".into())
                && let Some(wire) = grid.device_wire(pos, 0)
            {
                let resistance = f32::from_bits(*bits) as f64;
                grid.set_switched(wire, false);
                // A corrupted saved value must not reach the wire's
                // resistance assertion.
                if resistance.is_finite() && resistance > 0.0 {
                    grid.set_switched_resistance(wire, resistance);
                    grid.set_switched(wire, true);
                }
            }
        });
        // Fill the menu's data slots.
        if let Some(kind) = Kind::of_block(&block) {
            let _ = scope.with_view(|mut view| {
                if kind == Kind::Switch {
                    view.set_nbt("open".into(), Some(Tag::Byte(i8::from(switch_open))));
                }
                menu::refresh_data(&mut view, kind)
            });
        }
    }

    /// Save this endpoint's wires into the block entity's data.
    fn block_entity_save_additional(&self, _level: &dyn LevelHost, event: &mut BlockEntitySaveAdditionalEvent<'_>) {
        let dimension = DimensionRef::of(event.level);
        let pos = event.pos;
        let mut list = Vec::new();
        with_grid(dimension, |grid| {
            for link in grid.wires() {
                if link.a.pos == pos {
                    list.push(wire_tag(link, link.a, link.b));
                } else if link.b.pos == pos {
                    list.push(wire_tag(link, link.b, link.a));
                }
            }
        });
        // The tag starts as the stored payload: a wire removed since the last
        // save must not survive in it.
        if list.is_empty() {
            event.tag.remove(&"Wires".into());
        } else {
            event.tag.insert("Wires".into(), Tag::List(list));
        }
        // `BatteryBlockEntity.write` / `EnergyMeterBlockEntity.write`: the
        // stored energy.
        let battery = with_grid(dimension, |grid| grid.battery_energy(pos));
        let meter = with_grid(dimension, |grid| grid.energy_meter(pos));
        let wh = with_grid(dimension, |grid| grid.energy_meter_precision(pos));
        let fuse = with_grid(dimension, |grid| grid.fuse_state(pos));
        if let Some(energy) = battery.or(meter.map(|(energy, _)| energy)) {
            event.tag.insert("Energy".into(), Tag::Double(energy.to_bits()));
        }
        if let Some(wh) = wh {
            event.tag.insert("Wh".into(), Tag::Byte(i8::from(wh)));
        }
        if let Some(state) = fuse {
            event.tag.insert("State".into(), Tag::Int(state));
        }
        // `ThermalBehaviour.write`: the temperature of a heater or a coil.
        match with_grid(dimension, |grid| grid.heater_temperature(pos)) {
            Some(temperature) => {
                event
                    .tag
                    .insert("Temperature".into(), Tag::Double(temperature.to_bits()));
            }
            None => {
                event.tag.remove(&"Temperature".into());
            }
        }
        // `GroundingRodBlockEntity.write`: the armed resistance.
        let is_rod = GROUNDING_ROD_TYPE.get() == Some(&event.id);
        let resistance = with_grid(dimension, |grid| {
            if !is_rod {
                return None;
            }
            let wire = grid.device_wire(pos, 0)?;
            grid.switched(wire)
                .then(|| grid.switched_resistance(wire))
                .flatten()
        });
        match resistance {
            Some(resistance) => {
                event
                    .tag
                    .insert("Resistance".into(), Tag::Float((resistance as f32).to_bits()));
            }
            None => {
                event.tag.remove(&"Resistance".into());
            }
        }
        // The generator's rotor and EMF state, and the motors' generated
        // figures (`CommutatorBlockEntity.write`, `ElectricMotorBlockEntity.write`,
        // `ConstantSpeedMotorBlockEntity.write`).
        let (commutator, motor, constant) = with_grid(dimension, |grid| {
            match grid.device(pos).map(|device| device.kind.clone()) {
                Some(DeviceKind::Commutator { .. }) => {
                    let node = grid.device_node(pos, 2);
                    (
                        Some((
                            node.and_then(|n| grid.rotor_speed(n)).unwrap_or(0.0),
                            node.and_then(|n| grid.generator_emf(n)).unwrap_or(0.0),
                            node.and_then(|n| grid.generator_base_resistance(n)).unwrap_or(0.0),
                        )),
                        None,
                        None,
                    )
                }
                Some(DeviceKind::ElectricMotor { .. }) => (
                    None,
                    Some(match grid.device_state(pos) {
                        Some(crate::grid::DeviceState::Motor { generated_speed, .. }) => {
                            *generated_speed
                        }
                        _ => 0.0,
                    }),
                    None,
                ),
                Some(DeviceKind::ConstantSpeedMotor { .. }) => (
                    None,
                    None,
                    Some(match grid.device_state(pos) {
                        Some(crate::grid::DeviceState::ConstantSpeedMotor { generated_su, .. }) => {
                            *generated_su
                        }
                        _ => 0.0,
                    }),
                ),
                _ => (None, None, None),
            }
        });
        if let Some((speed, emf, resistance)) = commutator {
            event.tag.insert(ANGULAR_VELOCITY.into(), float_tag(speed));
            event.tag.insert(EMF_STATE.into(), float_tag(emf as f32));
            event.tag.insert(RESISTANCE.into(), float_tag(resistance as f32));
        }
        if let Some(speed) = motor {
            event.tag.insert(GENERATED_SPEED.into(), float_tag(speed));
        }
        if let Some(su) = constant {
            event.tag.insert(GENERATED_STRESS.into(), float_tag(su));
        }
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state)) = event.subject.with_view(|view| {
            (view.position(), view.level(), view.state())
        }) else {
            return;
        };
        let dimension = DimensionRef::of(level);
        let block = {
            let host = event.subject.host();
            block_id(state, &*host)
        };
        let Some(block) = block else {
            return;
        };
        // Keep the basin heater's block state in step with its temperature: Create's
        // boiler reads the `blaze` property, and only a block-state change makes it
        // read the heat again (`FluidTankBlock.updateShape` from below).
        if block == "powergrid:basin_heater" {
            let temperature = with_grid(dimension, |grid| grid.heater_temperature(pos))
                .unwrap_or_else(|| ambient_temperature(0.8));
            let want = crate::basin_heater::heat_level(temperature);
            let host = event.subject.host();
            // Scoped so the state borrow ends before the block state is written.
            let stale = {
                let facts = host.block_states();
                state.property(&facts, "blaze").ok().flatten() != Some(want)
            };
            if stale {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block_property(host, pos, "blaze", want, flags);
            }
        }
        // Keep the fuse's block state in step with the electric fuse.
        if block == "powergrid:fuse_holder"
            && let Some(fuse) = with_grid(dimension, |grid| grid.fuse_state(pos))
        {
            let name = settings::fuse_state_name(fuse);
            let host = event.subject.host();
            let current = {
                let facts = host.block_states();
                state.property(&facts, "state").ok().flatten().map(str::to_owned)
            };
            if current.as_deref() != Some(name) {
                let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
                let _ = level.set_block_property(host, pos, "state", name, flags);
                if fuse == settings::FUSE_BLOWN {
                    sound(host, level, pos, "powergrid:fuse_pops", 1.0, 1.0);
                }
            }
        }
        // The grounding rod scans its ground on upstream's lazy tick.
        if block == "powergrid:grounding_rod" && due(dimension.0, pos, GROUNDING_SCAN_TICKS) {
            let host = event.subject.host();
            let start = [pos[0], pos[1] - 1, pos[2]];
            let (ground, conductive) = scan_ground(host, level, start);
            grid(dimension.0, |grid| {
                let Some(wire) = grid.device_wire(pos, 0) else {
                    return;
                };
                if ground < GROUNDING_MINIMUM_BLOCKS {
                    grid.set_switched(wire, false);
                } else {
                    let delta = (GROUNDING_HIGHEST_RESISTANCE - GROUNDING_LOWEST_RESISTANCE)
                        / GROUNDING_MAXIMUM_BLOCKS as f64;
                    let resistance = GROUNDING_HIGHEST_RESISTANCE
                        - delta * conductive.min(GROUNDING_MAXIMUM_BLOCKS) as f64;
                    grid.set_switched_resistance(wire, resistance);
                    grid.set_switched(wire, true);
                }
            });
        }
        // Refresh the menu's live data.
        if let Some(kind) = Kind::of_block(&block) {
            let _ = event.subject.with_view(|mut view| menu::refresh_data(&mut view, kind));
        }
        // Send the goggle reading to clients as one-shot update fields.
        if crate::goggles::BLOCKS.contains(&block.as_str()) && due(dimension.0, pos, GOGGLE_TICKS) {
            let range = event.subject.with_view(|view| gauge_range(&block, view.nbt())).unwrap_or(0);
            let reading = with_grid(dimension, |grid| goggle_reading(grid, &block, pos, range));
            if let Some(reading) = reading
                && goggle_due(dimension.0, pos, reading.figures())
            {
                let _ = event.subject.with_view(|mut view| view.set_client_update_fields(reading.fields()));
                let host = event.subject.host();
                let _ = level.send_block_updated(host, pos);
            }
        }
        // Generator and motor behaviour: the rotor, the winding field and the
        // motors' speed. They run after the grid solved, so they read this
        // tick's currents and set the next tick's figures.
        match block.as_str() {
            "powergrid:generator_commutator" | "powergrid:generator_vertical_commutator" => {
                tick_commutator(event, pos, level, dimension, state, &block)
            }
            "powergrid:electric_motor" => tick_motor(event, pos, level, dimension, false),
            "powergrid:constant_speed_motor" => tick_motor(event, pos, level, dimension, true),
            _ => {}
        }
    }

    /// The block is going away: drop its device from the grid.
    fn pre_remove_side_effects(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let Some(dimension) = level.dimension() else {
            return;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        TICKS.with(|ticks| ticks.borrow_mut().remove(&(dimension, pos)));
        SENT.with(|sent| sent.borrow_mut().remove(&(dimension, pos)));
        let lost = with_grid(DimensionRef(dimension), |grid| {
            let lost = wires_at(grid, pos);
            grid.remove_rotor_part(pos);
            grid.remove_winding_part(pos);
            grid.remove_device(pos);
            lost
        });
        LOST.with(|queue| {
            queue.borrow_mut().extend(lost.into_iter().map(|link| (dimension, pos, link)));
        });
    }

    fn on_chunk_unloaded(&self, host: HostSide, event: &mut OnChunkUnloadedEvent<'_>) {
        // A chunk's unload keeps its devices in the grid: the in-memory network
        // is the live state and the block entity's saved data restores it. Its
        // tick counter goes, though.
        let HostSide::Server(server) = host else {
            return;
        };
        let Some(level) = server.level(server.dimension()) else {
            return;
        };
        let dimension = level.dimension();
        TICKS.with(|ticks| ticks.borrow_mut().remove(&(dimension, event.pos)));
        SENT.with(|sent| sent.borrow_mut().remove(&(dimension, event.pos)));
    }

    fn block_entity_update_tag(&self, _event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        None
    }
}

/// The wires that end at a block.
fn wires_at(grid: &WorldGrid, pos: [i32; 3]) -> Vec<WireLink> {
    grid.wires().filter(|link| link.a.pos == pos || link.b.pos == pos).cloned().collect()
}

/// How many items a wire is made of (`WireItemEntry.itemCount`, at least one).
fn wire_items(entry: &wire_model::WireItemEntry, length: f64) -> u32 {
    entry.item_count(length).max(1) as u32
}

/// Drops the items of a wire that is gone, and has its ends saved without it.
fn drop_wire(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], link: &WireLink) {
    if let Some(item) = wire_model::item_for_entry(&link.entry) {
        crate::items::drop_at(host, level, at, item, wire_items(&link.entry, link.length));
    }
    for end in [link.a.pos, link.b.pos] {
        if level.is_loaded(&*host, end) {
            mark_changed(host, level, end);
        }
    }
}

fn sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str, volume: f32, pitch: f32) {
    let at = pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, sound, at, SoundSource::Blocks, volume, pitch, None);
}

/// Whether an item is a fuse for the holder.
fn resets_fuse(host: &dyn mod_api::Host, stack: &ItemStack) -> bool {
    mod_api::Identifier::parse("powergrid:fuse_resetting")
        .ok()
        .and_then(|id| host.tags().key(&id))
        .is_some_and(|key| host.tags().is_in_tag(stack.item(), key.typed()) == Some(true))
}

fn wire_tag(link: &WireLink, this: Endpoint, peer: Endpoint) -> Tag {
    Tag::compound([
        ("At", Tag::IntArray(this.pos.to_vec())),
        ("This", Tag::Int(this.terminal as i32)),
        ("PeerPos", Tag::IntArray(peer.pos.to_vec())),
        ("PeerTerminal", Tag::Int(peer.terminal as i32)),
        ("Type", Tag::String(wire_model::item_for_entry(&link.entry).unwrap_or("powergrid:wire").into())),
        ("Count", Tag::Int(link.count)),
        ("Length", Tag::Double(link.length.to_bits())),
        ("Temperature", Tag::Double(link.temperature.to_bits())),
    ])
}

/// One wire as a block entity saved it.
struct SavedWire {
    this: u32,
    peer: Endpoint,
    entry: wire_model::WireItemEntry,
    length: f64,
    temperature: Option<f64>,
}

/// The wires in a block entity's data. One that names another block than `pos` came with a copy
/// of that block, which has no wire of its own; a save of an older build names none.
fn saved_wires(data: &Compound, pos: [i32; 3]) -> Vec<SavedWire> {
    let Some(Tag::List(list)) = data.get(&"Wires".into()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for tag in list {
        let Tag::Compound(entry) = tag else {
            continue;
        };
        if matches!(entry.get(&"At".into()), Some(Tag::IntArray(at)) if at[..] != pos) {
            continue;
        }
        let int = |key: &str| match entry.get(&key.into()) {
            Some(Tag::Int(value)) => Some(*value),
            _ => None,
        };
        let double = |key: &str| match entry.get(&key.into()) {
            Some(Tag::Double(bits)) => Some(f64::from_bits(*bits)),
            _ => None,
        };
        let text = |key: &str| match entry.get(&key.into()) {
            Some(Tag::String(value)) => Some(value.to_string_lossy()),
            _ => None,
        };
        let (Some(this), Some(peer_pos), Some(peer_terminal), Some(kind)) = (
            int("This"),
            entry.get(&"PeerPos".into()).and_then(|tag| match tag {
                Tag::IntArray(values) if values.len() == 3 => Some([values[0], values[1], values[2]]),
                _ => None,
            }),
            int("PeerTerminal"),
            text("Type"),
        ) else {
            continue;
        };
        let Some(entry_data) = wire_model::entry_for_item(&kind) else {
            continue;
        };
        out.push(SavedWire {
            this: this.max(0) as u32,
            peer: Endpoint::new(peer_pos, peer_terminal.max(0) as u32),
            length: double("Length")
                .filter(|length| length.is_finite())
                .unwrap_or(0.0)
                .clamp(0.0, entry_data.maximum_length),
            temperature: double("Temperature")
                .filter(|t| t.is_finite() && *t >= crate::grid::ABSOLUTE_ZERO),
            entry: entry_data,
        });
    }
    out
}

fn restore_wire(grid: &mut WorldGrid, pos: [i32; 3], wire: SavedWire) {
    let first = Endpoint::new(pos, wire.this);
    if grid.restore(first, wire.peer, wire.entry, wire.length)
        && let Some(temperature) = wire.temperature
        && let Some(link) = grid.wire_mut(first, wire.peer)
    {
        link.temperature = temperature;
    }
}

/// Whether a wire saved at one endpoint is rebuilt: one whose peer is still a
/// device, or one whose peer chunk is simply unloaded (kept as a placeholder
/// until it loads). A loaded peer that is no longer a device drops it.
fn keep_saved_wire(peer_loaded: bool, peer_is_device: bool) -> bool {
    !peer_loaded || peer_is_device
}

/// `GroundingRodBlockEntity.scan`: counts solid ground and conductive blocks
/// within ten blocks, up to the thresholds.
fn scan_ground(host: &mut dyn ServerHost, level: LevelRef, start: [i32; 3]) -> (i32, i32) {
    use std::collections::{HashSet, VecDeque};
    let facts = host.block_states();
    let Ok(id) = mod_api::Identifier::parse("powergrid:conductive_ground") else {
        return (0, 0);
    };
    let tag = host.tags();
    let Some(key) = tag.key(&id) else {
        return (0, 0);
    };
    let conductive_tag = key.typed();
    let mut scanned = HashSet::new();
    let mut queue = VecDeque::from([start]);
    let mut ground = 0;
    let mut conductive = 0;
    while let Some(check) = queue.pop_front() {
        if !scanned.insert(check) {
            continue;
        }
        let Some(state) = level.block_state(&*host, check) else {
            continue;
        };
        let is_conductive = tag.block_in_tag(state.block(), conductive_tag) == Some(true);
        if is_conductive {
            conductive += 1;
        } else if ground >= GROUNDING_MINIMUM_BLOCKS {
            // Threshold reached: don't test this block.
        } else if facts.is_redstone_conductor(state) == Some(true) {
            ground += 1;
            if ground >= GROUNDING_MINIMUM_BLOCKS {
                // Threshold reached: don't scan this block's neighbours.
                continue;
            }
        }
        for direction in Direction::ALL {
            let normal = direction.normal();
            let next = [check[0] + normal[0], check[1] + normal[1], check[2] + normal[2]];
            if scanned.contains(&next) {
                continue;
            }
            let distance = (next[0] - start[0]).abs()
                + (next[1] - start[1]).abs()
                + (next[2] - start[2]).abs();
            if distance < 10
                && level
                    .block_state(&*host, next)
                    .is_some_and(|state| facts.is_air(state) != Some(true))
            {
                queue.push_back(next);
            }
        }
        if conductive >= GROUNDING_MAXIMUM_BLOCKS && ground >= GROUNDING_MINIMUM_BLOCKS {
            break;
        }
    }
    (ground, conductive)
}

fn mark_changed(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) {
    if let Some(entity) = host.block_entity(level, pos) {
        let _ = entity.set_changed(host);
    }
}

fn distance(a: Endpoint, b: Endpoint) -> f64 {
    let dx = (a.pos[0] - b.pos[0]) as f64;
    let dy = (a.pos[1] - b.pos[1]) as f64;
    let dz = (a.pos[2] - b.pos[2]) as f64;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// Ticks every dimension's grid once per level tick, then burns overheated wires.
pub fn level_tick(host: &mut dyn ServerHost, event: &LevelTickPreEvent) {
    let dimension = DimensionRef::of(event.level);
    let burnt = with_grid(dimension, |grid| {
        // `ThermalBehaviour.getAmbientTemperature` reads the biome's base
        // temperature at the wire. The pinned SDK (814d486) does not expose
        // `LevelRef::biome_at` to mods, only the hidden level_worldgen
        // backend, so the port uses plains' 0.8 as the documented default.
        let ambient = |_pos: [i32; 3]| ambient_temperature(0.8);
        let outcomes = grid.tick(true, ambient);
        if outcomes.contains(&ThermalOutcome::Overheated) {
            grid.drop_overheated()
        } else {
            Vec::new()
        }
    });
    // A burnt wire leaves nothing.
    for (a, b) in burnt {
        mark_changed(host, event.level, a.pos);
        mark_changed(host, event.level, b.pos);
    }
    // `ThermalBehaviour`: a coil held too hot takes its block with it.
    for pos in with_grid(dimension, WorldGrid::take_overheated) {
        if !event.level.is_loaded(&*host, pos) {
            continue;
        }
        let _ = event.level.destroy_block(host, pos, false, None, None, false);
        let center = pos.map(|v| f64::from(v) + 0.5);
        let settings = ExplosionSettings {
            damage_type: Some("powergrid:overloaded_machine".into()),
            ..Default::default()
        };
        let _ = event.level.explode(host, None, center, 1.0, false, ExplosionInteraction::Block, settings);
    }
    let lost = LOST.with(|queue| {
        let mut queue = queue.borrow_mut();
        let (here, elsewhere) = queue.drain(..).partition(|(at, ..)| *at == dimension.0);
        *queue = elsewhere;
        here
    });
    let lost: Vec<(DimensionKey, [i32; 3], WireLink)> = lost;
    for (_, pos, link) in lost {
        drop_wire(host, event.level, pos, &link);
    }
}

/// Forgets every grid when the server stops.
pub fn server_stopped() {
    GRIDS.with(|grids| grids.borrow_mut().clear());
    PENDING.with(|pending| pending.borrow_mut().clear());
    TICKS.with(|ticks| ticks.borrow_mut().clear());
    SENT.with(|sent| sent.borrow_mut().clear());
    LOST.with(|lost| lost.borrow_mut().clear());
}

/// What a gauge measures, its reading and the most it shows. None when it isn't one or its
/// device isn't in the grid.
#[cfg(not(test))]
pub fn gauge_reading(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<(settings::Gauge, f32, f32)> {
    let block = block_id(level.block_state(host, pos)?, host)?;
    let range = create::api::settings::get_value(host, level, pos)?;
    with_grid(DimensionRef::of(level), |grid| {
        grid.device(pos)?;
        match goggle_reading(grid, &block, pos, range)? {
            crate::goggles::Reading::Gauge { gauge, value, max } => Some((gauge, value, max)),
            _ => None,
        }
    })
}

/// What a schematic asks for a block, where it isn't the block's item alone
/// (`FuseHolderBlock.getRequiredItems`): a closed holder has a wire in it.
#[cfg(not(test))]
pub fn register_requirements() {
    use create::api::schematics::{ItemRequirement, register_item_requirement};
    let asked = register_item_requirement("powergrid:fuse_holder", |q| {
        holds_fuse(q.data, q.property("state")).then(|| {
            ItemRequirement::Items(vec![
                ("powergrid:fuse_holder".to_owned(), 1),
                ("powergrid:iron_wire".to_owned(), 1),
            ])
        })
    });
    if let Err(e) = asked {
        eprintln!("powergrid: the price of a fuse holder was refused: {e}");
    }
}

/// Whether a fuse holder in a schematic is closed.
fn holds_fuse(data: Option<&Compound>, state: Option<&str>) -> bool {
    data.and_then(|data| settings::int(data, settings::FUSE_STATE))
        .or(state.map(settings::fuse_state_from_name))
        == Some(settings::FUSE_CLOSED)
}

/// What a device with goggle lines reads after this tick's solve (`getValue` of the gauges,
/// `CreativeSourceBlockEntity.addToGoggleTooltip`'s voltage and current). A device off any
/// solved network reads zero.
fn goggle_reading(grid: &WorldGrid, block: &str, pos: [i32; 3], range: i32) -> Option<crate::goggles::Reading> {
    use crate::goggles::Reading;
    use settings::Gauge;
    let across = || grid.terminal_value(pos, 0).unwrap_or(0.0) - grid.terminal_value(pos, 1).unwrap_or(0.0);
    if block == "powergrid:creative_voltage_source" {
        // `-voltageSourceNode.getCurrent()`: the coupling is the circuit's third node.
        let current = -grid.device_node_value(pos, 2).unwrap_or(0.0);
        return Some(Reading::CreativeSource { voltage: across() as f32, current: current as f32 });
    }
    if block == crate::heating_coil::BLOCK {
        return grid.heater_temperature(pos).map(|t| Reading::Coil { temperature: t as f32 });
    }
    let gauge = crate::goggles::gauge_of(block)?;
    let wire = |index| grid.device_wire(pos, index).and_then(|wire| grid.wire_current_voltage(wire));
    let value = match gauge {
        Gauge::Current => wire(0).map_or(0.0, |(current, _)| current),
        Gauge::Voltage => across(),
        // `series.current() * shunt.potentialDifference()`.
        Gauge::Power => wire(0).map_or(0.0, |(current, _)| current) * wire(1).map_or(0.0, |(_, voltage)| voltage),
    };
    Some(Reading::Gauge { gauge, value: value as f32, max: gauge.max_value(range) as f32 })
}

/// Whether a goggle reading should go out: it changed, or enough checks passed since it last did.
fn goggle_due(dimension: DimensionKey, pos: [i32; 3], figures: [f32; 2]) -> bool {
    SENT.with(|sent| {
        let mut sent = sent.borrow_mut();
        match sent.get_mut(&(dimension, pos)) {
            Some((last, checks)) if !crate::goggles::changed(*last, figures) && *checks + 1 < GOGGLE_RESEND_CHECKS => {
                *checks += 1;
                false
            }
            _ => {
                sent.insert((dimension, pos), (figures, 0));
                true
            }
        }
    })
}

/// A device's terminal value, for a gauge or a test.
pub fn terminal_value(dimension: DimensionKey, pos: [i32; 3], terminal: u32) -> Option<f64> {
    with_grid(DimensionRef(dimension), |grid| grid.terminal_value(pos, terminal))
}

/// The grid of a dimension, for tests and the tick.
pub fn grid<R>(dimension: DimensionKey, f: impl FnOnce(&mut WorldGrid) -> R) -> R {
    with_grid(DimensionRef(dimension), f)
}

// ---------------------------------------------------------------------------
// Generator and motor machines
// ---------------------------------------------------------------------------

/// The saved rotor speed of a generator, `RotorBehaviour.write`'s key.
pub const ANGULAR_VELOCITY: &str = "AngularVelocity";
/// The saved EMF state of a commutator, `CommutatorBlockEntity.write`.
pub const EMF_STATE: &str = "EmfState";
/// The saved winding resistance of a commutator.
pub const RESISTANCE: &str = "Resistance";
/// The speed an electric motor generated, `ElectricMotorBlockEntity.write`.
pub const GENERATED_SPEED: &str = "GeneratedSpeed";
/// The stress a constant speed motor generated.
pub const GENERATED_STRESS: &str = "GeneratedStress";
/// The stress capacity a motor adds to its network.
pub const GENERATED_CAPACITY: &str = "GeneratedCapacity";
/// The stress a generator applies to its kinetic network.
pub const STRESS: &str = "Stress";

fn axis_index(direction: Direction) -> usize {
    match direction {
        Direction::East | Direction::West => 0,
        Direction::Up | Direction::Down => 1,
        Direction::North | Direction::South => 2,
    }
}

/// An `axis` property's index: 0 x, 1 y, 2 z.
fn axis_property(name: &str) -> usize {
    match name {
        "x" => 0,
        "y" => 1,
        _ => 2,
    }
}

/// `WindingBlock.getMagneticAxis`: the axis the coil's field points along.
/// The block's own axis is the coil's length; the field is across it.
fn winding_magnetic_axis(axis: usize, along_first: bool) -> usize {
    match (axis, along_first) {
        (0, true) => 1,
        (0, false) => 2,
        (1, true) => 2,
        (1, false) => 0,
        (2, true) => 1,
        (2, false) => 0,
        _ => axis,
    }
}

/// `WindingBlock.getMainBlockPos`: the part 0 at the negative end of the
/// multipart line, or None when it isn't loaded.
fn winding_main_pos(
    level: LevelRef,
    host: &dyn mod_api::Host,
    pos: [i32; 3],
    axis: usize,
) -> Option<[i32; 3]> {
    let facts = host.block_states();
    let mut check = pos;
    // The line is at most three parts (0, 1, 2).
    for _ in 0..4 {
        let state = level.block_state(host, check)?;
        if block_id(state, host).as_deref() != Some("powergrid:winding") {
            return None;
        }
        let part = state
            .property(&facts, "part")
            .ok()
            .flatten()
            .and_then(|part| part.parse::<i32>().ok())
            .unwrap_or(0);
        if part == 0 {
            return Some(check);
        }
        check[axis] -= 1;
    }
    None
}

/// The axis a machine turns on, from its resolved properties: a vertical
/// commutator is always a vertical machine
/// (`VerticalCommutatorBlock.getAssemblyRotationAxis`), a horizontal
/// commutator or a clutch turns on its facing's axis, and a rotor part on its
/// own `axis` property.
fn assembly_axis(block: &str, axis_property: Option<&str>, facing: Direction) -> usize {
    match block {
        "powergrid:generator_vertical_commutator" => 1,
        "powergrid:generator_commutator" | "powergrid:generator_clutch" => axis_index(facing),
        _ => match axis_property {
            Some("x") => 0,
            Some("y") => 1,
            Some("z") => 2,
            _ => 0,
        },
    }
}

/// The axis a machine turns on: a rotor's `axis` property, a commutator's
/// facing (a vertical commutator's always Y), a clutch's facing.
fn machine_axis(state: BlockState, facts: &BlockStates<'_>, block: &str) -> usize {
    let axis = state.property(facts, "axis").ok().flatten();
    assembly_axis(block, axis, facing(state, facts))
}

/// The axis a rotor part turns on. None for another block.
pub fn rotor_axis(state: BlockState, facts: &BlockStates<'_>, block: &str) -> Option<usize> {
    rotor_blocks().contains(&block).then(|| machine_axis(state, facts, block))
}

/// A block's rotor assembly part, if it is one.
fn rotor_part_of(state: BlockState, facts: &BlockStates<'_>, block: &str) -> Option<crate::grid::RotorPart> {
    use crate::generator::*;
    use crate::grid::RotorPart;
    let axis_property = state.property(facts, "axis").ok().flatten();
    let axis = assembly_axis(block, axis_property, facing(state, facts));
    Some(match block {
        "powergrid:generator_induction_rotor" => RotorPart::induction(
            GENERATOR_INDUCTION_ROTOR_INERTIA,
            0.5,
            1.0,
            false,
            axis,
        ),
        "powergrid:generator_large_induction_rotor" => RotorPart::induction(
            GENERATOR_LARGE_INDUCTION_ROTOR_INERTIA,
            1.0,
            4.0,
            true,
            axis,
        ),
        "powergrid:generator_commutator" | "powergrid:generator_vertical_commutator" => {
            RotorPart::plain(GENERATOR_COMMUTATOR_INERTIA, axis)
        }
        "powergrid:generator_clutch" => RotorPart::plain(GENERATOR_CLUTCH_INERTIA, axis),
        _ => return None,
    })
}

fn f32_of(data: &Compound, key: &str) -> f32 {
    match data.get(&key.into()) {
        Some(Tag::Float(bits)) => f32::from_bits(*bits),
        Some(Tag::Double(bits)) => f64::from_bits(*bits) as f32,
        Some(Tag::Int(value)) => *value as f32,
        _ => 0.0,
    }
}

fn float_tag(value: f32) -> Tag {
    Tag::Float(value.to_bits())
}

/// Whether a kinetic part's saved figures changed enough that Create should
/// re-read the part (`create::api::kinetics::refresh`).
fn figures_changed(old: &[f32], new: &[f32]) -> bool {
    old.iter()
        .zip(new)
        .any(|(old, new)| (old - new).abs() > 1e-4)
}

/// One commutator's tick: the assembly's field and resistance into its
/// coupling, and the rotor's motion and load out of it.
fn tick_commutator(
    event: &mut BlockEntityTickEvent<'_>,
    pos: [i32; 3],
    level: LevelRef,
    dimension: DimensionRef,
    state: BlockState,
    block: &str,
) {
    let axis = {
        let host = event.subject.host();
        let facts = host.block_states();
        machine_axis(state, &facts, block)
    };
    let kinetic_speed = {
        let host = event.subject.host();
        create_kinetics::speed(host, level, pos)
    };
    let (field, resistance, inertia, segments) = with_grid(dimension, |grid| {
        grid.assembly_values(pos, axis)
    });
    let resistance = resistance.max(crate::generator::MIN_WIRE_RESISTANCE);
    let inertia = inertia.max(0.01);
    let (stress, rpm) = with_grid(dimension, |grid| {
        let Some(node) = grid.device_node(pos, 2) else {
            return (0.0, 0.0);
        };
        grid.set_generator_field(node, field);
        grid.set_generator_resistance(node, resistance);
        if let Some(rotor) = grid.rotor_mut(node) {
            rotor.inertia = inertia;
        }
        let force = grid.take_rotor_force(node);
        let rpm = match kinetic_speed {
            // The port couples the rotor to Create's network directly (the
            // clutch and the segmented rotor assembly are not ported).
            Some(rpm) => {
                grid.set_rotor_speed(node, rpm);
                rpm
            }
            None => {
                let old = grid.rotor_speed(node).unwrap_or(0.0);
                let tick = crate::generator::rotor_tick(inertia, segments, old, force);
                // Upstream clamps past `rotorRPMMax` and breaks the block after
                // five ticks; the port only clamps.
                grid.set_rotor_speed(
                    node,
                    tick.angular_velocity
                        .clamp(-crate::generator::ROTOR_RPM_MAX, crate::generator::ROTOR_RPM_MAX),
                );
                tick.angular_velocity
            }
        };
        (crate::generator::stress_from_force(force), rpm)
    });
    let changed = event
        .subject
        .with_view(|mut view| {
            let old_stress = f32_of(view.nbt(), STRESS);
            let old_rpm = f32_of(view.nbt(), ANGULAR_VELOCITY);
            view.set_nbt(ANGULAR_VELOCITY.into(), Some(float_tag(rpm)));
            view.set_nbt(STRESS.into(), Some(float_tag(stress)));
            // The part's impact is stress per RPM, so both figures count.
            figures_changed(&[old_stress, old_rpm], &[stress, rpm])
        })
        .unwrap_or(false);
    if changed {
        let host = event.subject.host();
        let _ = create_kinetics::refresh(host, level, pos);
    }
}

/// One motor's tick: its coil's voltage and current into the averaged speed,
/// and the network's speed into its coil resistance.
fn tick_motor(
    event: &mut BlockEntityTickEvent<'_>,
    pos: [i32; 3],
    level: LevelRef,
    dimension: DimensionRef,
    constant: bool,
) {
    let Some((current, voltage)) = with_grid(dimension, |grid| {
        let wire = grid.device_wire(pos, 0)?;
        grid.wire_current_voltage(wire)
    }) else {
        return;
    };
    let resistance = crate::generator::MOTOR_RESISTANCE;
    let torque = f64::from(crate::generator::MOTOR_CAPACITY * crate::generator::TORQUE_FOR_STRESS);
    let step = crate::generator::motor_speed_step(voltage, resistance, torque, current);
    with_grid(dimension, |grid| {
        match grid.device_state_mut(pos) {
            Some(crate::grid::DeviceState::Motor { avg_speed, .. })
            | Some(crate::grid::DeviceState::ConstantSpeedMotor { avg_speed, .. }) => {
                *avg_speed += step as f32;
            }
            _ => {}
        }
    });
    // The dynamic coil resistance, `updateFromNetwork`.
    let (capacity, applied) = create_kinetics::stress(level, pos)
        .map(|stress| (stress.capacity, stress.impact))
        .unwrap_or((crate::generator::MOTOR_CAPACITY, 0.0));
    let load = crate::generator::motor_load(capacity, applied);
    with_grid(dimension, |grid| {
        grid.set_motor_resistance(pos, crate::generator::motor_coil_resistance(resistance, load))
    });
    if !due(dimension.0, pos, crate::generator::AVERAGING_TICKS) {
        return;
    }
    let figures = with_grid(dimension, |grid| {
        if constant {
            let speed_setting = match grid.device(pos).map(|device| device.kind.clone()) {
                Some(DeviceKind::ConstantSpeedMotor { speed, .. }) => speed,
                _ => 0,
            };
            match grid.device_state_mut(pos) {
                Some(crate::grid::DeviceState::ConstantSpeedMotor { avg_speed, generated_su }) => {
                    let speed = crate::generator::averaged_speed(avg_speed, crate::generator::MAX_RPM);
                    *generated_su = speed as f32 * crate::generator::MOTOR_CAPACITY;
                    let su = *generated_su;
                    let generated =
                        if su.abs() >= crate::generator::MOTOR_CAPACITY { speed_setting as f32 * su.signum() } else { 0.0 };
                    let capacity = if speed_setting == 0 { 0.0 } else { su.abs() / speed_setting as f32 };
                    Some((generated, capacity, su))
                }
                _ => None,
            }
        } else {
            match grid.device_state_mut(pos) {
                Some(crate::grid::DeviceState::Motor { avg_speed, generated_speed }) => {
                    let speed = crate::generator::averaged_speed(avg_speed, crate::generator::MAX_RPM);
                    *generated_speed = speed as f32;
                    Some((*generated_speed, crate::generator::MOTOR_CAPACITY, 0.0))
                }
                _ => None,
            }
        }
    });
    let Some((generated, capacity, su)) = figures else {
        return;
    };
    let changed = event
        .subject
        .with_view(|mut view| {
            let old_generated = f32_of(view.nbt(), GENERATED_SPEED);
            let old_capacity = f32_of(view.nbt(), GENERATED_CAPACITY);
            view.set_nbt(GENERATED_SPEED.into(), Some(float_tag(generated)));
            view.set_nbt(GENERATED_CAPACITY.into(), Some(float_tag(capacity)));
            if constant {
                view.set_nbt(GENERATED_STRESS.into(), Some(float_tag(su)));
            }
            figures_changed(&[old_generated, old_capacity], &[generated, capacity])
        })
        .unwrap_or(false);
    if changed {
        let host = event.subject.host();
        let _ = create_kinetics::refresh(host, level, pos);
    }
}

/// Registers the motors' and the commutator's kinetic parts
/// (`create::api::kinetics`).
#[cfg(not(test))]
fn register_kinetic_parts(
    r: &mut dyn Registrar,
    kinds: &[(&'static str, mod_api::BlockEntityTypeKey)],
) {
    use create::api::kinetics::{Axis, KineticPart, register_part};

    for (block, kind) in kinds {
        match *block {
            // A motor is a generator with one shaft end on its facing side.
            "powergrid:electric_motor" | "powergrid:constant_speed_motor" => {
                let _ = register_part(r, block, kind, |q| {
                    let facing = q
                        .property("facing")
                        .and_then(create_kinetics::parse_direction)
                        .unwrap_or(Direction::North);
                    // The speed is signed along the facing's axis, as
                    // `getGeneratedSpeed` converts it.
                    let speed = create_kinetics::convert_to_direction(
                        f32_of(q.data, GENERATED_SPEED),
                        facing,
                    );
                    let capacity = f32_of(q.data, GENERATED_CAPACITY);
                    Some(KineticPart::half(facing).generating(speed, capacity))
                });
            }
            // A commutator is a shaft that loads its network with what the
            // generator's electromagnetic force amounts to.
            "powergrid:generator_commutator" | "powergrid:generator_vertical_commutator" => {
                let _ = register_part(r, block, kind, |q| {
                    let axis = if q.property("up") == Some("true") {
                        Axis::Y
                    } else {
                        let facing = q
                            .property("facing")
                            .and_then(create_kinetics::parse_direction)
                            .unwrap_or(Direction::North);
                        create_kinetics::axis_of_direction(facing)
                    };
                    let stress = f32_of(q.data, STRESS);
                    let rpm = f32_of(q.data, ANGULAR_VELOCITY);
                    Some(KineticPart::shaft(axis).with_impact(
                        crate::generator::impact_from_stress(stress, rpm),
                    ))
                });
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire_model;

    #[test]
    fn a_saved_setting_rebuilds_the_device() {
        let mut data = Compound::new();
        // The resistor's ninth index is 1 ohm.
        settings::put_int(&mut data, settings::SCROLL_VALUE, 9);
        assert_eq!(
            device_spec("powergrid:power_resistor", &data),
            Some(DeviceKind::Resistor { resistance: 1.0 })
        );
        // A gauge's fourth range is its largest resistance.
        settings::put_int(&mut data, settings::SCROLL_VALUE, 3);
        assert_eq!(
            device_spec("powergrid:voltage_gauge", &data),
            Some(DeviceKind::Resistor { resistance: 20_000_000.0 })
        );
        // The power gauge changes its shunt, not its series wire.
        match device_spec("powergrid:power_gauge", &data) {
            Some(DeviceKind::PowerMeter { series, shunt }) => {
                assert_eq!(series, 0.05);
                assert_eq!(shunt, 20_000_000.0);
            }
            other => panic!("{other:?}"),
        }
        // The creative source's 251st step jumps to 100 V.
        settings::put_int(&mut data, settings::SCROLL_VALUE, 251);
        assert_eq!(
            device_spec("powergrid:creative_voltage_source", &data),
            Some(DeviceKind::VoltageSource { voltage: 100.0, resistance: 1e-4 })
        );
        // A fresh fuse holder is 10 A; a saved rating wins.
        let fresh = Compound::new();
        assert_eq!(
            device_spec("powergrid:fuse_holder", &fresh),
            Some(DeviceKind::Fuse { resistance: 0.2, max_current: 10.0 })
        );
    }

    #[test]
    fn the_basin_heater_is_a_registered_device_with_a_spec() {
        // Both halves are needed: the spec builds its circuit, the block list
        // registers its block entity (part, tick and saved temperature).
        assert_eq!(
            device_spec("powergrid:basin_heater", &Compound::new()),
            Some(DeviceKind::BasinHeater)
        );
        assert!(device_blocks().contains(&"powergrid:basin_heater"));
    }

    #[test]
    fn switches_keep_upstreams_contact_resistances() {
        let data = Compound::new();
        // `CResistance` from each block: 0.15 ohm for the LV switch, 0.05 for
        // the MV one.
        assert_eq!(
            device_spec("powergrid:lv_switch", &data),
            Some(DeviceKind::Switch { resistance: 0.15, on: false })
        );
        assert_eq!(
            device_spec("powergrid:mv_switch", &data),
            Some(DeviceKind::Switch { resistance: 0.05, on: false })
        );
    }

    #[test]
    fn a_windings_magnetic_axis_is_across_its_coil() {
        // `WindingBlock.getMagneticAxis`: the block's axis is the coil's
        // length, the field is across it.
        assert_eq!(winding_magnetic_axis(0, false), 2);
        assert_eq!(winding_magnetic_axis(0, true), 1);
        assert_eq!(winding_magnetic_axis(1, false), 0);
        assert_eq!(winding_magnetic_axis(1, true), 2);
        assert_eq!(winding_magnetic_axis(2, false), 0);
        assert_eq!(winding_magnetic_axis(2, true), 1);
    }

    #[test]
    fn an_assembly_axis_follows_the_machine() {
        // A vertical commutator is a vertical machine whichever half it is:
        // `VerticalCommutatorBlock.getAssemblyRotationAxis` is always Y.
        assert_eq!(
            assembly_axis(
                "powergrid:generator_vertical_commutator",
                None,
                Direction::North
            ),
            1
        );
        assert_eq!(
            assembly_axis(
                "powergrid:generator_vertical_commutator",
                None,
                Direction::East
            ),
            1
        );
        // A horizontal commutator or a clutch turns on its facing's axis.
        assert_eq!(
            assembly_axis("powergrid:generator_commutator", None, Direction::North),
            2
        );
        assert_eq!(
            assembly_axis("powergrid:generator_commutator", None, Direction::East),
            0
        );
        assert_eq!(
            assembly_axis("powergrid:generator_clutch", None, Direction::West),
            0
        );
        // A rotor part reads its own axis property.
        assert_eq!(
            assembly_axis("powergrid:generator_induction_rotor", Some("y"), Direction::North),
            1
        );
        assert_eq!(
            assembly_axis("powergrid:generator_induction_rotor", Some("z"), Direction::East),
            2
        );
    }

    #[test]
    fn the_energy_meter_passes_a_wrench_and_wires() {
        // `EnergyMeterBlock.use` returns PASS for a wrench; wires connect.
        assert!(!energy_meter_opens(Some("create:wrench"), true));
        assert!(!energy_meter_opens(Some("another:wrench"), true));
        assert!(!energy_meter_opens(Some("powergrid:wire_cutter"), false));
        assert!(!energy_meter_opens(Some("powergrid:wire"), false));
        assert!(energy_meter_opens(Some("minecraft:stick"), false));
        assert!(energy_meter_opens(None, false));
    }

    #[test]
    fn a_saved_wire_survives_an_unloaded_peer_but_not_a_removed_device() {
        // The peer's chunk is unloaded: keep it for the placeholder.
        assert!(keep_saved_wire(false, false));
        // The peer is loaded and still a device.
        assert!(keep_saved_wire(true, true));
        // The peer is loaded but the device was removed.
        assert!(!keep_saved_wire(true, false));
    }

    const A: Endpoint = Endpoint { pos: [0, 0, 0], terminal: 0 };
    const B: Endpoint = Endpoint { pos: [8, 0, 0], terminal: 0 };

    /// Two connectors, joined by a wire, and what the first saves.
    fn joined() -> (WorldGrid, Compound) {
        let mut grid = WorldGrid::new();
        grid.register_device(A.pos, DeviceKind::Connector);
        grid.register_device(B.pos, DeviceKind::Connector);
        let entry = wire_model::entry_for_item("powergrid:wire").unwrap();
        assert!(grid.connect(A, B, entry, 8.0));
        let mut data = Compound::new();
        data.insert("Wires".into(), Tag::List(vec![wire_tag(grid.wire(A, B).unwrap(), A, B)]));
        (grid, data)
    }

    fn load(grid: &mut WorldGrid, data: &Compound, pos: [i32; 3]) {
        for wire in saved_wires(data, pos) {
            restore_wire(grid, pos, wire);
        }
    }

    #[test]
    fn a_saved_wire_comes_back_from_new_and_old_saves() {
        let (_, data) = joined();
        let mut grid = WorldGrid::new();
        grid.register_device(A.pos, DeviceKind::Connector);
        load(&mut grid, &data, A.pos);
        assert_eq!(grid.wire(A, B).map(|link| (link.length, link.count)), Some((8.0, 4)));

        // An older build's wire doesn't name the block that saved it.
        let old = Tag::compound([
            ("This", Tag::Int(0)),
            ("PeerPos", Tag::IntArray(B.pos.to_vec())),
            ("PeerTerminal", Tag::Int(0)),
            ("Type", Tag::String("powergrid:wire".into())),
            ("Count", Tag::Int(4)),
            ("Length", Tag::Double(8f64.to_bits())),
            ("Temperature", Tag::Double(20f64.to_bits())),
        ]);
        let mut data = Compound::new();
        data.insert("Wires".into(), Tag::List(vec![old]));
        let mut grid = WorldGrid::new();
        grid.register_device(A.pos, DeviceKind::Connector);
        load(&mut grid, &data, A.pos);
        assert_eq!(grid.wire(A, B).map(|link| link.length), Some(8.0));
    }

    #[test]
    fn a_wire_that_dropped_its_items_does_not_come_back() {
        let (mut grid, stale) = joined();
        assert_eq!(wires_at(&grid, B.pos).len(), 1);
        grid.remove_device(B.pos);
        grid.register_device(B.pos, DeviceKind::Connector);
        load(&mut grid, &stale, A.pos);
        assert_eq!(grid.wire_count(), 0);
        // A new wire there is saved and read as any other.
        let entry = wire_model::entry_for_item("powergrid:wire").unwrap();
        assert!(grid.connect(A, B, entry, 8.0));
        assert_eq!(grid.wire_count(), 1);

        // A copy of the block elsewhere has no wire.
        let copy = [0, 5, 0];
        grid.register_device(copy, DeviceKind::Connector);
        load(&mut grid, &stale, copy);
        assert_eq!(grid.wire_count(), 1);
    }

    #[test]
    fn a_corrupt_wire_length_is_held_to_its_type() {
        let (grid, mut data) = joined();
        let mut link = grid.wire(A, B).unwrap().clone();
        for (length, read) in [(1e9, 24.0), (f64::NAN, 0.0), (-3.0, 0.0)] {
            link.length = length;
            data.insert("Wires".into(), Tag::List(vec![wire_tag(&link, A, B)]));
            assert_eq!(saved_wires(&data, A.pos)[0].length, read);
        }
        assert_eq!(wire_items(&link.entry, 0.0), 1);
        assert_eq!(wire_items(&link.entry, 24.0), 12);
    }

    #[test]
    fn a_schematic_asks_a_wire_for_a_closed_fuse_only() {
        let saved = |state| {
            let mut data = Compound::new();
            settings::put_int(&mut data, settings::FUSE_STATE, state);
            data
        };
        assert!(holds_fuse(Some(&saved(settings::FUSE_CLOSED)), Some("open")));
        assert!(!holds_fuse(Some(&saved(settings::FUSE_BLOWN)), Some("closed")));
        assert!(holds_fuse(None, Some("closed")));
        assert!(!holds_fuse(Some(&Compound::new()), Some("open")));
        assert!(!holds_fuse(None, None));
    }

    #[test]
    fn a_coil_reads_its_temperature() {
        let mut grid = WorldGrid::new();
        grid.register_device(A.pos, DeviceKind::HeatingCoil);
        grid.set_heater_temperature(A.pos, 250.0, 20.0);
        assert_eq!(
            goggle_reading(&grid, crate::heating_coil::BLOCK, A.pos, 0),
            Some(crate::goggles::Reading::Coil { temperature: 250.0 })
        );
    }

    #[test]
    fn a_changed_kinetic_figure_asks_create_to_refresh() {
        // Below the threshold nothing is refreshed.
        assert!(!figures_changed(&[1.0, 2.0], &[1.0 + 1e-5, 2.0 - 1e-5]));
        // Either figure changing is enough: the commutator's impact reads
        // both stress and RPM, and the constant speed motor's capacity.
        assert!(figures_changed(&[1.0, 2.0], &[1.0, 2.01]));
        assert!(figures_changed(&[3.0, 60.0], &[3.0, 61.0]));
    }

    #[test]
    fn a_grid_keeps_devices_per_dimension() {
        let dimension = DimensionKey::OVERWORLD;
        grid(dimension, |grid| {
            grid.register_device(
                [0, 0, 0],
                DeviceKind::VoltageSource {
                    voltage: 10.0,
                    resistance: 0.0,
                },
            );
            grid.register_device([1, 0, 0], DeviceKind::Ground { resistance: 0.001 });
            let wire = wire_model::entry_for_item("powergrid:wire").expect("a wire type");
            assert!(grid.connect(
                Endpoint::new([0, 0, 0], 1),
                Endpoint::new([1, 0, 0], 0),
                wire,
                1.0
            ));
            grid.tick(false, |_| 20.0);
        });
        let voltage = terminal_value(dimension, [0, 0, 0], 0).expect("a terminal");
        assert!((voltage - 10.0).abs() < 1e-2, "{voltage}");
        GRIDS.with(|grids| grids.borrow_mut().remove(&dimension));
    }
}
