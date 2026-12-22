//! Pure Rust rules for Create: Connected (no game types, unit-tested directly).

use mod_api::Direction;

/// Map a catalyst-filling item clicked onto `empty_fan_catalyst` to the filled catalyst block ID.
pub fn fill_fan_catalyst(item_id: &str) -> Option<String> {
    let direct = match item_id {
        "minecraft:water_bucket" => Some("create_connected:fan_splashing_catalyst"),
        "minecraft:lava_bucket" => Some("create_connected:fan_blasting_catalyst"),
        "minecraft:campfire" => Some("create_connected:fan_smoking_catalyst"),
        "minecraft:soul_campfire" => Some("create_connected:fan_haunting_catalyst"),
        "minecraft:powder_snow_bucket" => Some("create_connected:fan_freezing_catalyst"),
        "minecraft:dragon_head" => Some("create_connected:fan_ending_catalyst_dragon_head"),
        "minecraft:dragon_breath" => Some("create_connected:fan_ending_catalyst_dragons_breath"),
        "minecraft:wither_rose" => Some("create_connected:fan_withering_catalyst"),
        "create:chocolate_bucket" => Some("create_connected:fan_chocolate_coating_catalyst"),
        "create:honey_bucket" => Some("create_connected:fan_honey_coating_catalyst"),
        _ => None,
    };
    if let Some(id) = direct {
        return Some(id.to_owned());
    }
    if let Some(color) = item_id
        .strip_prefix("minecraft:")
        .and_then(|s| s.strip_suffix("_dye"))
    {
        return Some(format!("create_connected:{color}_fan_dyeing_catalyst"));
    }
    None
}

/// Whether `block_id` is a filled fan catalyst that can be emptied back to `empty_fan_catalyst`.
pub fn is_filled_fan_catalyst(block_id: &str) -> bool {
    let Some(path) = block_id.strip_prefix("create_connected:") else {
        return false;
    };
    path != "empty_fan_catalyst" && path.ends_with("_catalyst")
}

/// The items that place another block than their own.
pub const PLACING_ITEMS: [&str; 6] = [
    "create_connected:vertical_brass_gearbox",
    "create_connected:vertical_parallel_gearbox",
    "create_connected:vertical_six_way_gearbox",
    "create_connected:charged_kinetic_battery",
    "create_connected:copycat_box",
    "create_connected:copycat_catwalk",
];

/// The block one of [`PLACING_ITEMS`] places.
pub fn special_item_placement(item_id: &str) -> Option<&'static str> {
    match item_id {
        "create_connected:vertical_brass_gearbox" => Some("create_connected:brass_gearbox"),
        "create_connected:vertical_parallel_gearbox" => Some("create_connected:parallel_gearbox"),
        "create_connected:vertical_six_way_gearbox" => Some("create_connected:six_way_gearbox"),
        "create_connected:charged_kinetic_battery" => Some("create_connected:kinetic_battery"),
        "create_connected:copycat_box" | "create_connected:copycat_catwalk" => {
            Some("create_connected:copycat_board")
        }
        _ => None,
    }
}

/// The axis a vertical gearbox is placed on (`VerticalGearboxItem.updateCustomBlockEntityTag`):
/// off the axis of the shafts beside it when they agree, else across the player's look.
/// `shaft` tells whether the block to that side has a shaft end toward the gearbox.
pub fn vertical_gearbox_axis(yaw: f32, shaft: impl Fn(Direction) -> bool) -> &'static str {
    let across = |axis: &str| if axis == "x" { "z" } else { "x" };
    let mut beside = None;
    for side in [Direction::North, Direction::South, Direction::West, Direction::East] {
        if shaft(side) {
            let axis = direction_axis(side);
            if beside.is_some_and(|other| other != axis) {
                beside = None;
                break;
            }
            beside = Some(axis);
        }
    }
    beside.map_or_else(
        || across(if matches!(horizontal_from_yaw(yaw), "east" | "west") { "x" } else { "z" }),
        across,
    )
}

/// Upgrade a vanilla lever or button clicked with `linked_transmitter` to its linked counterpart.
pub fn link_redstone_input(block_id: &str) -> Option<&'static str> {
    match block_id {
        "minecraft:lever" => Some("create_connected:linked_lever"),
        "minecraft:oak_button" => Some("create_connected:linked_oak_button"),
        "minecraft:spruce_button" => Some("create_connected:linked_spruce_button"),
        "minecraft:birch_button" => Some("create_connected:linked_birch_button"),
        "minecraft:jungle_button" => Some("create_connected:linked_jungle_button"),
        "minecraft:acacia_button" => Some("create_connected:linked_acacia_button"),
        "minecraft:dark_oak_button" => Some("create_connected:linked_dark_oak_button"),
        "minecraft:mangrove_button" => Some("create_connected:linked_mangrove_button"),
        "minecraft:cherry_button" => Some("create_connected:linked_cherry_button"),
        "minecraft:bamboo_button" => Some("create_connected:linked_bamboo_button"),
        "minecraft:crimson_button" => Some("create_connected:linked_crimson_button"),
        "minecraft:warped_button" => Some("create_connected:linked_warped_button"),
        "minecraft:stone_button" => Some("create_connected:linked_stone_button"),
        "minecraft:polished_blackstone_button" => {
            Some("create_connected:linked_polished_blackstone_button")
        }
        "create:analog_lever" => Some("create_connected:linked_analog_lever"),
        _ => None,
    }
}

pub fn is_linked_lever(block_id: &str) -> bool {
    matches!(
        block_id,
        "create_connected:linked_lever"
            | "create_connected:linked_analog_lever"
            | "create_connected:linked_throttle_lever"
    )
}

pub fn is_linked_button(block_id: &str) -> bool {
    block_id.starts_with("create_connected:linked_") && block_id.ends_with("_button")
}

/// Button hold duration in ticks (20 for stone/blackstone, 30 for wood).
pub fn linked_button_duration(block_id: &str) -> u32 {
    if matches!(
        block_id,
        "create_connected:linked_stone_button"
            | "create_connected:linked_polished_blackstone_button"
    ) {
        20
    } else {
        30
    }
}

/// Compute `(face, facing)` when placing a linked lever/button on `clicked_face` with `player_yaw`.
pub fn linked_input_placement(clicked_face: Direction, player_yaw: f32) -> (&'static str, &'static str) {
    let look = horizontal_from_yaw(player_yaw);
    match clicked_face {
        Direction::Up => ("floor", look),
        Direction::Down => ("ceiling", look),
        Direction::North => ("wall", "north"),
        Direction::South => ("wall", "south"),
        Direction::West => ("wall", "west"),
        Direction::East => ("wall", "east"),
    }
}

fn horizontal_from_yaw(yaw: f32) -> &'static str {
    ["south", "west", "north", "east"][((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize]
}

/// Redstone signal emitted by a linked lever or button on outward face `query_face`.
pub fn linked_input_signal(
    face: &str,
    facing: &str,
    powered: bool,
    query_face: Direction,
    direct: bool,
) -> i32 {
    if !powered {
        return 0;
    }
    if direct {
        let attached = match face {
            "floor" => Direction::Down,
            "ceiling" => Direction::Up,
            _ => match facing {
                "north" => Direction::South,
                "south" => Direction::North,
                "west" => Direction::East,
                _ => Direction::West,
            },
        };
        if query_face == attached { 15 } else { 0 }
    } else {
        15
    }
}

/// `CServer.batteryCapacity` default: the most a Kinetic Battery holds, in su-hours.
pub const BATTERY_CAPACITY_SU_HOURS: f64 = 512.0;
/// The most charge a Kinetic Battery holds, in stress-unit ticks (`getMaxBatteryLevel`).
pub const BATTERY_MAX_LEVEL: f64 = BATTERY_CAPACITY_SU_HOURS * 3600.0 * 20.0;
/// `CServer.batteryDischargeRPM` default.
pub const BATTERY_DISCHARGE_RPM: f32 = 64.0;
/// The Kinetic Battery's `CStress` capacity, per RPM it drives while discharging.
pub const BATTERY_CAPACITY_PER_RPM: f32 = 32.0;
/// The Kinetic Battery's `CStress` impact, per RPM while it charges.
pub const BATTERY_IMPACT_PER_RPM: f32 = 64.0;

/// `KineticBatteryBlockEntity.getCrudeBatteryLevel`: the charge as `0..=total`, with the ends
/// kept for empty and full.
pub fn battery_crude_level(level: f64, total: u32) -> u32 {
    if level >= BATTERY_MAX_LEVEL {
        total
    } else if level <= 0.0 || !level.is_finite() {
        0
    } else {
        ((level / BATTERY_MAX_LEVEL) * f64::from(total.saturating_sub(1))).floor() as u32 + 1
    }
}

/// `KineticBatteryBlock.isCurrentStageComplete`: full while charging, empty while discharging.
pub fn battery_stage_complete(power: u8, level_prop: u32) -> bool {
    if power > 0 {
        level_prop == 0
    } else {
        level_prop == 5
    }
}

/// `KineticBatteryBlock.calculatePower`: the `power` a battery takes, 15 from a redstone signal
/// or one less than a battery beside it along its facing.
pub fn battery_power(has_signal: bool, neighbour_powers: &[u8]) -> u8 {
    if has_signal {
        15
    } else {
        neighbour_powers
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .saturating_sub(1)
    }
}

/// `KineticBatteryBlockEntity.getGeneratedSpeed`: the signed RPM a discharging, not yet empty
/// battery drives at: `convertToDirection(rpm, facing)`, reversed by the clockwise option
/// (`ScrollValue` 0, the default).
pub fn battery_generated_speed(facing: &str, scroll_value: i32) -> f32 {
    let toward = if is_positive_facing(facing) {
        BATTERY_DISCHARGE_RPM
    } else {
        -BATTERY_DISCHARGE_RPM
    };
    if scroll_value == 0 { -toward } else { toward }
}

/// A charging battery's level after a tick (`KineticBatteryBlockEntity.tick`): it adds its
/// stress impact times its theoretical speed while it turns and its network has capacity.
pub fn battery_charge_tick(
    level: f64,
    speed: f32,
    theoretical_speed: f32,
    network_capacity: f32,
) -> f64 {
    if speed == 0.0 || level >= BATTERY_MAX_LEVEL || !(network_capacity > 0.0) {
        return level;
    }
    (level + f64::from(BATTERY_IMPACT_PER_RPM) * f64::from(theoretical_speed.abs()))
        .min(BATTERY_MAX_LEVEL)
}

/// The load a discharging battery covers each tick (`updateConsumedStress`): what its network
/// applies beyond the capacity of the other sources, shared among `batteries` discharging
/// batteries.
pub fn battery_consumed_stress(applied: f32, capacity: f32, batteries: usize) -> f32 {
    let n = batteries.max(1) as f32;
    let own = n * BATTERY_CAPACITY_PER_RPM * BATTERY_DISCHARGE_RPM;
    let others = (capacity - own).max(0.0);
    ((applied - others) / n).max(0.0)
}

/// A discharging battery's level after a tick: it drains what it covers while it turns.
pub fn battery_discharge_tick(level: f64, speed: f32, consumed: f32) -> f64 {
    if speed == 0.0 || level <= 0.0 {
        return level;
    }
    (level - f64::from(consumed.max(0.0))).max(0.0)
}

/// Whether `facing` points along its axis' positive direction (`Direction.AxisDirection`).
pub fn is_positive_facing(facing: &str) -> bool {
    matches!(facing, "up" | "south" | "east")
}

/// `HandCrankBlockEntity.getGeneratedSpeed` for a crank wheel (`getRotationSpeed` 32): 32 RPM
/// while `in_use`, reversed when turned `backwards`, as `convertToDirection` along `facing`.
pub fn crank_generated_speed(in_use: i32, backwards: bool, facing: &str) -> f32 {
    if in_use <= 0 {
        return 0.0;
    }
    let speed = if backwards { -32.0 } else { 32.0 };
    if is_positive_facing(facing) { speed } else { -speed }
}

/// `FreewheelClutchBlockEntity.onKineticUpdate`: it couples while its own speed turns the way
/// its direction option says (`ScrollValue` 0 turns negative, 1 positive). A stopped clutch
/// uncouples.
pub fn freewheel_coupled(speed: f32, scroll_value: i32) -> bool {
    if !speed.is_finite() || speed == 0.0 {
        return false;
    }
    let wanted = if scroll_value == 0 { -1.0 } else { 1.0 };
    speed.signum() == wanted
}

/// `CentrifugalClutchBlockEntity.onKineticUpdate`: it couples at or above the threshold's
/// magnitude, or, for a negative threshold, at or below it (a turning clutch either way).
pub fn centrifugal_coupled(speed: f32, threshold: i32) -> bool {
    if !speed.is_finite() || speed == 0.0 {
        return false;
    }
    let abs = speed.abs();
    let limit = threshold.unsigned_abs() as f32;
    if threshold < 0 { abs <= limit } else { abs >= limit }
}

/// The thresholds a sneaking wrench cycles a Centrifugal Clutch through (upstream scrolls
/// -256..=256, 64 by default).
pub fn cycle_centrifugal_threshold(cur: i32) -> i32 {
    match cur {
        16 => 32,
        32 => 64,
        64 => 128,
        128 => 256,
        256 => -16,
        -16 => -32,
        -32 => -64,
        -64 => -128,
        -128 => -256,
        _ => 16,
    }
}

/// `OverstressClutchBlock.ClutchState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClutchState {
    Coupled,
    Uncoupling,
    Uncoupled,
}

impl ClutchState {
    pub fn parse(s: &str) -> Self {
        match s {
            "uncoupling" => Self::Uncoupling,
            "uncoupled" => Self::Uncoupled,
            _ => Self::Coupled,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Coupled => "coupled",
            Self::Uncoupling => "uncoupling",
            Self::Uncoupled => "uncoupled",
        }
    }
}

/// One tick of an Overstress Clutch (`OverstressClutchBlockEntity.onKineticUpdate` and
/// `OverstressClutchBlock.tick`): the new state and its remaining uncoupling delay. `max_delay`
/// is its delay setting in ticks (1 by default).
pub fn overstress_clutch_step(
    state: ClutchState,
    powered: bool,
    overstressed: bool,
    delay: i32,
    max_delay: i32,
) -> (ClutchState, i32) {
    if state == ClutchState::Uncoupled && powered {
        // A rising redstone signal resets it, unless the network is still overstressed.
        return (
            if overstressed { state } else { ClutchState::Coupled },
            delay,
        );
    }
    if !powered && overstressed && state == ClutchState::Coupled {
        return (ClutchState::Uncoupling, max_delay.max(1) - 1);
    }
    let mut state = state;
    let mut delay = delay;
    if !overstressed && state == ClutchState::Uncoupling {
        state = ClutchState::Coupled;
    }
    if state == ClutchState::Uncoupling {
        if powered {
            state = ClutchState::Coupled;
            delay = 0;
        } else if delay <= 0 {
            state = ClutchState::Uncoupled;
        } else {
            delay -= 1;
        }
    }
    (state, delay)
}

/// `OverstressClutchBlockEntity.resetClutch` (a wrench): an uncoupled clutch couples again when
/// its network is no longer overstressed.
pub fn overstress_clutch_reset(state: ClutchState, overstressed: bool) -> ClutchState {
    if state == ClutchState::Uncoupled && !overstressed {
        ClutchState::Coupled
    } else {
        state
    }
}

/// Map a Brass Gearbox hit normal + axis to which `face_1_flipped`..`face_4_flipped` property was clicked,
/// or `None` when clicking a face along `axis` (which has no shaft end, `BrassGearboxBlock.getFaceId == 0`).
pub fn brass_gearbox_hit_prop(axis: &str, hit_face: [i32; 3]) -> Option<&'static str> {
    match (axis, hit_face) {
        ("y", [0, 0, -1]) | ("x", [0, -1, 0]) | ("z", [0, -1, 0]) => Some("face_1_flipped"),
        ("y", [0, 0, 1]) | ("x", [0, 1, 0]) | ("z", [0, 1, 0]) => Some("face_2_flipped"),
        ("y", [-1, 0, 0]) | ("x", [0, 0, -1]) | ("z", [-1, 0, 0]) => Some("face_3_flipped"),
        ("y", [1, 0, 0]) | ("x", [0, 0, 1]) | ("z", [1, 0, 0]) => Some("face_4_flipped"),
        _ => None,
    }
}

/// `Direction.getAxisDirection() == AxisDirection.POSITIVE` (Up, South, East).
pub fn direction_positive(d: Direction) -> bool {
    matches!(d, Direction::Up | Direction::South | Direction::East)
}

/// The axis `d` lies on, as a blockstate `axis` value.
pub fn direction_axis(d: Direction) -> &'static str {
    match d {
        Direction::East | Direction::West => "x",
        Direction::Up | Direction::Down => "y",
        Direction::North | Direction::South => "z",
    }
}

/// `ParallelGearboxBlockEntity.getRotationSpeedModifier`: an end turns with the source when both
/// face the same way along their axis, and back when they don't.
pub fn parallel_gearbox_ratio(from: Direction, to: Direction) -> f32 {
    if direction_positive(to) == direction_positive(from) {
        1.0
    } else {
        -1.0
    }
}

/// `SixWayGearboxBlockEntity.getRotationSpeedModifier`: like a parallel gearbox between ends on
/// the same side of the block, but an end on the block's `axis` turns at half speed off it (and
/// its opposite at twice), or the other way round coming from off the axis.
pub fn six_way_gearbox_ratio(axis: &str, from: Direction, to: Direction) -> f32 {
    let mut modifier = if direction_positive(to) == direction_positive(from) {
        1.0
    } else {
        -1.0
    };
    let to_on_axis = direction_axis(to) == axis;
    let from_on_axis = direction_axis(from) == axis;
    if to_on_axis != from_on_axis {
        modifier *= if to_on_axis { -0.5 } else { -2.0 };
    }
    modifier
}

/// `BrassGearboxBlock.getFaceId`: a shaft end's place among the four ends around `axis`, in
/// vanilla direction order, 1-based; 0 for a face along `axis` (which has no shaft end).
pub fn brass_gearbox_face_id(axis: &str, face: Direction) -> usize {
    let mut id = 0;
    for d in Direction::ALL {
        if direction_axis(d) == axis {
            continue;
        }
        id += 1;
        if d == face {
            return id;
        }
    }
    0
}

/// `BrassGearboxBlock.isFaceFlipped`: the `face_N_flipped` state of face `id` (`true` for any
/// other id, as upstream's default case).
pub fn brass_gearbox_face_flipped(flips: [bool; 4], id: usize) -> bool {
    id.checked_sub(1)
        .and_then(|i| flips.get(i))
        .copied()
        .unwrap_or(false)
}

/// `BrassGearboxBlockEntity.getRotationSpeedModifier`: the axis direction adjustment times both
/// ends' flips, each flipped end inverting.
pub fn brass_gearbox_ratio(
    axis: &str,
    flips: [bool; 4],
    from: Direction,
    to: Direction,
) -> f32 {
    let axis_adjust = if direction_positive(to) == direction_positive(from) {
        1.0
    } else {
        -1.0
    };
    let flip = |d: Direction| {
        if brass_gearbox_face_flipped(flips, brass_gearbox_face_id(axis, d)) {
            -1.0
        } else {
            1.0
        }
    };
    axis_adjust * flip(to) * flip(from)
}

/// `FreewheelClutchBlockEntity.getRotationSpeedModifier` (the Centrifugal Clutch's is the same):
/// an uncoupled clutch opens only its `facing` (output) end, whichever end drives it.
pub fn clutch_ratio(facing: Direction, uncoupled: bool, _from: Direction, to: Direction) -> f32 {
    if uncoupled && to == facing { 0.0 } else { 1.0 }
}

/// `ChainDriveBlock.getConnectionAxis`: the axis a chain runs along, one of the two other than
/// the drive's own.
pub fn chain_connection_axis(axis: &str, along_first: bool) -> &'static str {
    match (axis, along_first) {
        ("x", true) => "y",
        ("x", false) => "z",
        ("y", true) => "x",
        ("y", false) => "z",
        ("z", true) => "x",
        ("z", false) => "y",
        _ => "z",
    }
}

/// The chain an `encased_chain_cogwheel` state runs on, as `(along, positive, negative)` for
/// `Chain::new`: `ChainDriveBlock.getConnectionAxis`, and `Part`'s reach (`START` and `MIDDLE`
/// reach the positive side, `MIDDLE` and `END` the negative one).
pub fn chain_cogwheel_link(
    axis: &str,
    axis_along_first: bool,
    part: &str,
) -> (&'static str, bool, bool) {
    let along = chain_connection_axis(axis, axis_along_first);
    let positive = matches!(part, "start" | "middle");
    let negative = matches!(part, "end" | "middle");
    (along, positive, negative)
}

/// A chain drive beside a chain cogwheel, as `ChainDriveBlock.updateShape` reads it: its
/// `axis`, `part` and `axis_along_first` state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChainDriveState<'a> {
    pub axis: &'a str,
    pub part: &'a str,
    pub along_first: bool,
}

/// One `ChainDriveBlock.updateShape` of a chain cogwheel: its `part` and `axis_along_first`
/// after `face`'s neighbour became `neighbour` (`None` for a block that isn't a chain drive).
fn chain_update_shape<'a>(
    part: &'static str,
    along_first: bool,
    axis: &str,
    face: Direction,
    neighbour: Option<ChainDriveState<'a>>,
) -> (&'static str, bool) {
    let connection_axis = chain_connection_axis(axis, along_first);
    let face_axis = direction_axis(face);
    let facing_along_first = if axis == "x" {
        face_axis == "y"
    } else {
        face_axis == "x"
    };
    let positive = direction_positive(face);
    if axis == face_axis {
        return (part, along_first);
    }
    let Some(n) = neighbour else {
        if facing_along_first != along_first || part == "none" {
            return (part, along_first);
        }
        if part == "middle" {
            return (if positive { "end" } else { "start" }, along_first);
        }
        if (part == "start") == positive {
            return ("none", along_first);
        }
        return (part, along_first);
    };
    let other_part = match n.part {
        "start" | "middle" | "end" => n.part,
        _ => "none",
    };
    let other_connection_axis = chain_connection_axis(n.axis, n.along_first);
    if n.axis == face_axis {
        return (part, along_first);
    }
    if other_part != "none" && other_connection_axis != face_axis {
        return (part, along_first);
    }
    let mut part = part;
    let mut along_first = along_first;
    if part == "none" {
        part = if positive { "start" } else { "end" };
        along_first = facing_along_first;
    } else if connection_axis != face_axis {
        return (part, along_first);
    }
    if (part == "start") != positive {
        part = "middle";
    }
    (part, along_first)
}

/// The chain drive shape (`part`, `axis_along_first`) a cogwheel at `axis` takes from the drives
/// beside it: `ChainDriveBlock.getStateForPlacement` and `updateAfterWrenched` run `updateShape`
/// over every direction, in vanilla's order.
pub fn chain_cogwheel_shape<'a>(
    axis: &str,
    neighbours: &[(Direction, Option<ChainDriveState<'a>>)],
) -> (&'static str, bool) {
    let mut part: &'static str = "none";
    let mut along_first = false;
    for &(face, neighbour) in neighbours {
        (part, along_first) = chain_update_shape(part, along_first, axis, face, neighbour);
    }
    (part, along_first)
}

/// `StressImpactScrollValueBehaviour.convertValue`: the stress a Kinetic Bridge applies per RPM
/// for its setting (40 by default, 16 SU/RPM).
pub fn bridge_impact(scroll_value: i32) -> f32 {
    let abs = scroll_value.unsigned_abs().min(2048);
    let result = 2f64.powf(f64::from(abs) / 10.0);
    if abs < 40 {
        result as f32
    } else {
        result.trunc() as f32
    }
}

/// `(rpm, capacity_per_rpm)` a `kinetic_bridge_destination` drives its network with: its source
/// bridge's own speed, with the stress the source applies per RPM as its capacity
/// (`getGeneratedSpeed`, `calculateAddedStressCapacity`).
pub fn compute_bridge_output(src_speed: f32, src_impact: f32) -> (f32, f32) {
    if !src_speed.is_finite() || src_speed == 0.0 {
        return (0.0, 0.0);
    }
    (src_speed, src_impact.max(0.0))
}

/// Direction from `inventory_access_port` toward its attached inventory
/// (`DirectedDirectionalBlock.getTargetDirection`).
pub fn inventory_access_target_dir(target: &str, facing: &str) -> Direction {
    match target {
        "floor" => Direction::Down,
        "ceiling" => Direction::Up,
        _ => crate::create_kinetics::parse_direction(facing).unwrap_or(Direction::North),
    }
}

/// Negative and positive directions along `axis`.
pub fn axis_endpoints(axis: &str) -> (Direction, Direction) {
    match axis {
        "x" => (Direction::West, Direction::East),
        "z" => (Direction::North, Direction::South),
        _ => (Direction::Down, Direction::Up),
    }
}

pub fn direction_offset(d: Direction) -> [i32; 3] {
    match d {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        Direction::East => [1, 0, 0],
    }
}

pub fn opposite_direction(d: Direction) -> Direction {
    match d {
        Direction::Down => Direction::Up,
        Direction::Up => Direction::Down,
        Direction::North => Direction::South,
        Direction::South => Direction::North,
        Direction::West => Direction::East,
        Direction::East => Direction::West,
    }
}

/// Sequenced Pulse Generator instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PulseInstruction {
    Output { ticks: u32, power: u8 },
    Wait { ticks: u32 },
    Loop,
    End,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PulseProgramState {
    pub running: bool,
    pub index: usize,
    pub timer: u32,
    pub output_power: u8,
}

/// Preset instruction sequences for `sequenced_pulse_generator`.
pub fn pulse_preset_instructions(preset: u8) -> &'static [PulseInstruction] {
    match preset % 4 {
        0 => &[
            PulseInstruction::Output { ticks: 10, power: 15 },
            PulseInstruction::End,
        ],
        1 => &[
            PulseInstruction::Output { ticks: 10, power: 15 },
            PulseInstruction::Wait { ticks: 10 },
            PulseInstruction::Output { ticks: 10, power: 15 },
            PulseInstruction::End,
        ],
        2 => &[
            PulseInstruction::Output { ticks: 10, power: 15 },
            PulseInstruction::Wait { ticks: 10 },
            PulseInstruction::Loop,
        ],
        _ => &[
            PulseInstruction::Output { ticks: 20, power: 15 },
            PulseInstruction::End,
        ],
    }
}

pub fn pulse_preset_key(preset: u8) -> &'static str {
    match preset % 4 {
        0 => "create_connected.sunrise.pulse_generator.preset.single",
        1 => "create_connected.sunrise.pulse_generator.preset.double",
        2 => "create_connected.sunrise.pulse_generator.preset.loop",
        _ => "create_connected.sunrise.pulse_generator.preset.long",
    }
}

/// Advance the Sequenced Pulse Generator program by one tick.
pub fn step_pulse_program(
    program: &[PulseInstruction],
    state: &mut PulseProgramState,
    trigger_rising: bool,
    reset_rising: bool,
) {
    if reset_rising {
        *state = PulseProgramState::default();
        return;
    }
    if trigger_rising {
        state.running = true;
        state.index = 0;
        state.timer = 0;
    }
    if !state.running {
        state.output_power = 0;
        return;
    }
    let mut jumps = 0u8;
    loop {
        if state.index >= program.len() {
            state.running = false;
            state.output_power = 0;
            return;
        }
        match program[state.index] {
            PulseInstruction::End => {
                state.running = false;
                state.output_power = 0;
                return;
            }
            PulseInstruction::Loop => {
                jumps += 1;
                if jumps > 2 {
                    state.running = false;
                    state.output_power = 0;
                    return;
                }
                state.index = 0;
                state.timer = 0;
            }
            PulseInstruction::Output { ticks, power } => {
                if state.timer == 0 {
                    state.timer = ticks.max(1);
                }
                state.output_power = power.min(15);
                state.timer -= 1;
                if state.timer == 0 {
                    state.index += 1;
                }
                return;
            }
            PulseInstruction::Wait { ticks } => {
                if state.timer == 0 {
                    state.timer = ticks.max(1);
                }
                state.output_power = 0;
                state.timer -= 1;
                if state.timer == 0 {
                    state.index += 1;
                }
                return;
            }
        }
    }
}

/// Output face of `sequenced_pulse_generator` (`opposite(facing)` like vanilla `DiodeBlock`).
pub fn pulse_gen_output_face(facing: &str) -> Direction {
    match facing {
        "north" => Direction::South,
        "south" => Direction::North,
        "west" => Direction::East,
        _ => Direction::West,
    }
}

pub fn pulse_gen_signal(facing: &str, output_power: u8, query_face: Direction) -> i32 {
    if output_power == 0 {
        return 0;
    }
    if query_face == pulse_gen_output_face(facing) {
        i32::from(output_power.min(15))
    } else {
        0
    }
}

/// `Entity.getViewVector` of a look in degrees.
pub fn look_vector(yaw: f32, pitch: f32) -> [f64; 3] {
    let (yaw, pitch) = (f64::from(yaw).to_radians(), f64::from(pitch).to_radians());
    [-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos()]
}

/// The six directions, the one nearest to the look first (`Direction.orderedByNearest`).
pub fn nearest_directions(yaw: f32, pitch: f32) -> [Direction; 6] {
    let look = look_vector(yaw, pitch);
    let along = |d: Direction| {
        direction_offset(d).iter().zip(look).map(|(n, l)| f64::from(*n) * l).sum::<f64>()
    };
    let mut all = Direction::ALL;
    all.sort_by(|a, b| along(*b).total_cmp(&along(*a)));
    all
}

/// `BlockPlaceContext.getNearestLookingDirections`: as [`nearest_directions`], but the clicked
/// block comes first.
pub fn placement_directions(yaw: f32, pitch: f32, clicked_face: Direction) -> [Direction; 6] {
    let mut all = nearest_directions(yaw, pitch);
    let toward = opposite_direction(clicked_face);
    if let Some(i) = all.iter().position(|d| *d == toward) {
        all[..=i].rotate_right(1);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They were always on x.
    #[test]
    fn a_vertical_gearbox_is_placed_off_the_shafts_beside_it_or_across_the_look() {
        let none = |_| false;
        assert_eq!(vertical_gearbox_axis(0.0, none), "x");
        assert_eq!(vertical_gearbox_axis(90.0, none), "z");
        assert_eq!(vertical_gearbox_axis(0.0, |d| d == Direction::East), "z");
        assert_eq!(vertical_gearbox_axis(90.0, |d| direction_axis(d) == "z"), "x");
        // Shafts on both axes don't decide.
        assert_eq!(vertical_gearbox_axis(90.0, |_| true), "z");
    }

    #[test]
    fn placement_tries_the_clicked_block_and_then_the_nearest_directions() {
        use Direction::{Down, East, North, South, Up, West};
        assert_eq!(nearest_directions(0.0, 0.0)[0], South);
        assert_eq!(nearest_directions(90.0, 10.0)[..2], [West, Down]);
        assert_eq!(nearest_directions(0.0, -80.0)[0], Up);
        let all = placement_directions(0.0, 10.0, West);
        assert_eq!(all[0], East);
        assert_eq!(all[1..3], [South, Down]);
        assert_eq!(all[5], North);
    }

    /// It pointed away from the block it is placed on.
    #[test]
    fn an_access_port_reaches_the_way_it_faces() {
        use Direction::{Down, East, North, Up};
        assert_eq!(inventory_access_target_dir("wall", "north"), North);
        assert_eq!(inventory_access_target_dir("wall", "east"), East);
        assert_eq!(inventory_access_target_dir("floor", "east"), Down);
        assert_eq!(inventory_access_target_dir("ceiling", "east"), Up);
    }

    #[test]
    fn fills_and_recognizes_fan_catalysts() {
        assert_eq!(
            fill_fan_catalyst("minecraft:water_bucket").as_deref(),
            Some("create_connected:fan_splashing_catalyst")
        );
        assert_eq!(
            fill_fan_catalyst("minecraft:cyan_dye").as_deref(),
            Some("create_connected:cyan_fan_dyeing_catalyst")
        );
        assert!(is_filled_fan_catalyst(
            "create_connected:fan_blasting_catalyst"
        ));
        assert!(!is_filled_fan_catalyst(
            "create_connected:empty_fan_catalyst"
        ));
    }

    #[test]
    fn resolves_vertical_gearboxes_and_linked_inputs() {
        for item in PLACING_ITEMS {
            assert!(special_item_placement(item).is_some(), "{item}");
        }
        assert_eq!(
            link_redstone_input("minecraft:lever"),
            Some("create_connected:linked_lever")
        );
    }

    #[test]
    fn battery_levels_and_power_follow_upstream() {
        assert_eq!(battery_crude_level(0.0, 5), 0);
        assert_eq!(battery_crude_level(1.0, 5), 1);
        assert_eq!(battery_crude_level(BATTERY_MAX_LEVEL * 0.5, 5), 3);
        assert_eq!(battery_crude_level(BATTERY_MAX_LEVEL * 0.99, 5), 4);
        assert_eq!(battery_crude_level(BATTERY_MAX_LEVEL, 5), 5);
        assert_eq!(battery_crude_level(BATTERY_MAX_LEVEL, 15), 15);
        // 512 su-hours of 20 ticks of 3600 seconds.
        assert_eq!(BATTERY_MAX_LEVEL, 36_864_000.0);
        // A signal powers it fully; a neighbour battery passes one less.
        assert_eq!(battery_power(true, &[]), 15);
        assert_eq!(battery_power(false, &[0, 9]), 8);
        assert_eq!(battery_power(false, &[0, 0]), 0);
        // Complete: full while charging, empty while discharging.
        assert!(battery_stage_complete(0, 5));
        assert!(!battery_stage_complete(0, 4));
        assert!(battery_stage_complete(1, 0));
        assert!(!battery_stage_complete(15, 5));
    }

    #[test]
    fn a_battery_discharges_at_64_rpm_turned_by_its_option() {
        // `convertToDirection(64, facing) * (clockwise ? -1 : 1)`: clockwise is the default.
        assert_eq!(battery_generated_speed("up", 0), -64.0);
        assert_eq!(battery_generated_speed("down", 0), 64.0);
        assert_eq!(battery_generated_speed("north", 0), 64.0);
        assert_eq!(battery_generated_speed("up", 1), 64.0);
        assert_eq!(battery_generated_speed("west", 1), -64.0);
        // 32 SU per RPM of 64 RPM.
        assert_eq!(BATTERY_CAPACITY_PER_RPM * BATTERY_DISCHARGE_RPM, 2048.0);
    }

    #[test]
    fn a_battery_charges_with_its_impact_times_its_speed() {
        let tick = |level, speed, capacity| battery_charge_tick(level, speed, speed, capacity);
        assert_eq!(tick(0.0, 16.0, 1.0), 1024.0);
        assert_eq!(tick(0.0, -16.0, 1.0), 1024.0);
        // Stopped, overstressed (speed 0), or on a network with no capacity: no charge.
        assert_eq!(tick(5.0, 0.0, 1.0), 5.0);
        assert_eq!(battery_charge_tick(5.0, 0.0, 16.0, 1.0), 5.0);
        assert_eq!(tick(5.0, 16.0, 0.0), 5.0);
        // Never past full.
        assert_eq!(tick(BATTERY_MAX_LEVEL - 1.0, 256.0, 1.0), BATTERY_MAX_LEVEL);
    }

    #[test]
    fn a_discharging_battery_covers_the_load_its_network_has_no_other_capacity_for() {
        // One battery alone: it covers all of the load.
        assert_eq!(battery_consumed_stress(1000.0, 2048.0, 1), 1000.0);
        // With 512 SU of other sources it covers the rest.
        assert_eq!(battery_consumed_stress(1000.0, 2048.0 + 512.0, 1), 488.0);
        // And nothing while the others cover it.
        assert_eq!(battery_consumed_stress(400.0, 2048.0 + 512.0, 1), 0.0);
        // Two batteries share it.
        assert_eq!(battery_consumed_stress(1000.0, 4096.0, 2), 500.0);
        assert_eq!(battery_discharge_tick(10.0, 64.0, 4.0), 6.0);
        assert_eq!(battery_discharge_tick(3.0, 64.0, 4.0), 0.0);
        assert_eq!(battery_discharge_tick(10.0, 0.0, 4.0), 10.0);
    }

    #[test]
    fn crank_wheels_turn_32_rpm_while_in_use_in_the_direction_clicked() {
        assert_eq!(crank_generated_speed(10, false, "up"), 32.0);
        assert_eq!(crank_generated_speed(10, true, "up"), -32.0);
        assert_eq!(crank_generated_speed(10, false, "north"), -32.0);
        assert_eq!(crank_generated_speed(10, true, "west"), 32.0);
        assert_eq!(crank_generated_speed(0, false, "up"), 0.0);
    }

    #[test]
    fn clutches_evaluate_their_own_speed_against_their_options() {
        // The default option couples on a negative speed, whatever the facing.
        assert!(freewheel_coupled(-32.0, 0));
        assert!(!freewheel_coupled(32.0, 0));
        assert!(freewheel_coupled(32.0, 1));
        assert!(!freewheel_coupled(-32.0, 1));
        // A stopped clutch uncouples.
        assert!(!freewheel_coupled(0.0, 0));

        assert!(!centrifugal_coupled(32.0, 64));
        assert!(centrifugal_coupled(64.0, 64));
        assert!(centrifugal_coupled(-128.0, 64));
        assert!(!centrifugal_coupled(0.0, 0));
        // A negative threshold couples at or below its magnitude, but not at standstill.
        assert!(centrifugal_coupled(32.0, -64));
        assert!(centrifugal_coupled(64.0, -64));
        assert!(!centrifugal_coupled(65.0, -64));
        assert!(!centrifugal_coupled(0.0, -64));
        assert_eq!(cycle_centrifugal_threshold(64), 128);
        assert_eq!(cycle_centrifugal_threshold(256), -16);
        assert_eq!(cycle_centrifugal_threshold(-256), 16);
    }

    #[test]
    fn an_overstress_clutch_uncouples_after_its_delay_and_resets() {
        use ClutchState::*;
        // Overstressed: uncoupling, then uncoupled after the delay (1 tick by default).
        let (s, d) = overstress_clutch_step(Coupled, false, true, 0, 1);
        assert_eq!((s, d), (Uncoupling, 0));
        assert_eq!(overstress_clutch_step(s, false, true, d, 1), (Uncoupled, 0));
        // A longer delay counts down.
        let (s, d) = overstress_clutch_step(Coupled, false, true, 0, 3);
        assert_eq!((s, d), (Uncoupling, 2));
        assert_eq!(overstress_clutch_step(s, false, true, d, 3), (Uncoupling, 1));
        assert_eq!(overstress_clutch_step(Uncoupling, false, true, 1, 3), (Uncoupling, 0));
        assert_eq!(overstress_clutch_step(Uncoupling, false, true, 0, 3), (Uncoupled, 0));
        // Relief in time couples it again, and a powered clutch never uncouples.
        assert_eq!(overstress_clutch_step(Uncoupling, false, false, 2, 3).0, Coupled);
        assert_eq!(overstress_clutch_step(Coupled, true, true, 0, 1).0, Coupled);
        assert_eq!(overstress_clutch_step(Uncoupling, true, true, 2, 3), (Coupled, 0));
        // Redstone resets an uncoupled one, once the overstress is gone; a wrench the same.
        assert_eq!(overstress_clutch_step(Uncoupled, true, false, 0, 1).0, Coupled);
        assert_eq!(overstress_clutch_step(Uncoupled, true, true, 0, 1).0, Uncoupled);
        assert_eq!(overstress_clutch_step(Uncoupled, false, false, 0, 1).0, Uncoupled);
        assert_eq!(overstress_clutch_reset(Uncoupled, false), Coupled);
        assert_eq!(overstress_clutch_reset(Uncoupled, true), Uncoupled);
        assert_eq!(overstress_clutch_reset(Uncoupling, false), Uncoupling);
        assert_eq!(ClutchState::parse("uncoupling").name(), "uncoupling");
    }

    #[test]
    fn sequenced_pulse_generator_executes_output_wait_loop_end() {
        let double = pulse_preset_instructions(1);
        let mut state = PulseProgramState::default();
        // Trigger rising edge: 10 ticks on, 10 ticks off, 10 ticks on, then End.
        step_pulse_program(double, &mut state, true, false);
        assert_eq!(state.output_power, 15);
        for _ in 0..9 {
            step_pulse_program(double, &mut state, false, false);
            assert_eq!(state.output_power, 15);
        }
        for _ in 0..10 {
            step_pulse_program(double, &mut state, false, false);
            assert_eq!(state.output_power, 0);
        }
        for _ in 0..10 {
            step_pulse_program(double, &mut state, false, false);
            assert_eq!(state.output_power, 15);
        }
        step_pulse_program(double, &mut state, false, false);
        assert_eq!(state.output_power, 0);
        assert!(!state.running);

        // Loop preset repeats continuously until reset.
        let looped = pulse_preset_instructions(2);
        let mut loop_state = PulseProgramState::default();
        step_pulse_program(looped, &mut loop_state, true, false);
        for _ in 0..19 {
            step_pulse_program(looped, &mut loop_state, false, false);
        }
        step_pulse_program(looped, &mut loop_state, false, false);
        assert!(loop_state.running);
        assert_eq!(loop_state.output_power, 15);
        step_pulse_program(looped, &mut loop_state, false, true);
        assert!(!loop_state.running);
        assert_eq!(loop_state.output_power, 0);
    }

    #[test]
    fn linked_inputs_and_pulse_gen_emit_signals_on_expected_faces() {
        assert_eq!(
            linked_input_signal("wall", "north", true, Direction::South, true),
            15
        );
        assert_eq!(
            linked_input_signal("wall", "north", true, Direction::East, true),
            0
        );
        assert_eq!(
            linked_input_signal("wall", "north", true, Direction::East, false),
            15
        );
        assert_eq!(
            linked_input_signal("floor", "north", true, Direction::Down, true),
            15
        );
        assert_eq!(pulse_gen_signal("north", 15, Direction::South), 15);
        assert_eq!(pulse_gen_signal("north", 15, Direction::North), 0);
    }

    #[test]
    fn a_kinetic_bridge_passes_its_speed_and_the_stress_it_applies() {
        // The default setting 40 is 16 SU per RPM; below 40 it is a fractional 2^(n/10).
        assert_eq!(bridge_impact(40), 16.0);
        assert_eq!(bridge_impact(0), 1.0);
        assert_eq!(bridge_impact(10), 2.0);
        assert!((bridge_impact(25) - 2f32.powf(2.5)).abs() < 1e-5);
        assert_eq!(bridge_impact(105), 1448.0);
        assert_eq!(bridge_impact(-40), 16.0);
        assert_eq!(compute_bridge_output(0.0, 16.0), (0.0, 0.0));
        assert_eq!(compute_bridge_output(-32.0, 16.0), (-32.0, 16.0));
    }

    #[test]
    fn brass_gearbox_hit_prop_ignores_faces_along_axis() {
        assert_eq!(brass_gearbox_hit_prop("y", [0, 0, -1]), Some("face_1_flipped"));
        assert_eq!(brass_gearbox_hit_prop("y", [1, 0, 0]), Some("face_4_flipped"));
        assert_eq!(brass_gearbox_hit_prop("y", [0, 1, 0]), None);
        assert_eq!(brass_gearbox_hit_prop("x", [1, 0, 0]), None);
        assert_eq!(brass_gearbox_hit_prop("z", [0, 0, -1]), None);
    }

    fn ratios(f: impl Fn(Direction, Direction) -> f32) -> [[f32; 6]; 6] {
        Direction::ALL.map(|from| Direction::ALL.map(|to| f(from, to)))
    }

    #[test]
    fn parallel_gearbox_turns_with_ends_facing_the_same_way() {
        // `ParallelGearboxBlockEntity.getRotationSpeedModifier`: same AxisDirection, +1; else -1.
        let table = ratios(parallel_gearbox_ratio);
        assert_eq!(
            table,
            [
                [1.0, -1.0, 1.0, -1.0, 1.0, -1.0],  // Down, negative
                [-1.0, 1.0, -1.0, 1.0, -1.0, 1.0],  // Up, positive
                [1.0, -1.0, 1.0, -1.0, 1.0, -1.0],  // North, negative
                [-1.0, 1.0, -1.0, 1.0, -1.0, 1.0],  // South, positive
                [1.0, -1.0, 1.0, -1.0, 1.0, -1.0],  // West, negative
                [-1.0, 1.0, -1.0, 1.0, -1.0, 1.0],  // East, positive
            ]
        );
    }

    #[test]
    fn six_way_gearbox_halves_and_doubles_the_axis_ends() {
        // `SixWayGearboxBlockEntity.getRotationSpeedModifier` with axis Y: the parallel
        // gearbox pattern, times -2 toward a side end or -0.5 toward an axis end when the
        // source is on the other side of the axis.
        let table = ratios(|from, to| six_way_gearbox_ratio("y", from, to));
        assert_eq!(
            table,
            [
                [1.0, -1.0, -2.0, 2.0, -2.0, 2.0],
                [-1.0, 1.0, 2.0, -2.0, 2.0, -2.0],
                [-0.5, 0.5, 1.0, -1.0, 1.0, -1.0],
                [0.5, -0.5, -1.0, 1.0, -1.0, 1.0],
                [-0.5, 0.5, 1.0, -1.0, 1.0, -1.0],
                [0.5, -0.5, -1.0, 1.0, -1.0, 1.0],
            ]
        );
        // Another axis: on-axis to side is still 2x, side to on-axis still 0.5x.
        assert_eq!(six_way_gearbox_ratio("x", Direction::East, Direction::Up), -2.0);
        assert_eq!(six_way_gearbox_ratio("x", Direction::Up, Direction::East), -0.5);
        assert_eq!(six_way_gearbox_ratio("x", Direction::North, Direction::Up), -1.0);
    }

    #[test]
    fn brass_gearbox_inverts_by_axis_direction_and_both_ends_flips() {
        // The default face flips: FACE_1 and FACE_2 true, FACE_3 and FACE_4 false, axis Y.
        let default = [true, true, false, false];
        let table = ratios(|from, to| brass_gearbox_ratio("y", default, from, to));
        assert_eq!(
            table,
            [
                [1.0, -1.0, -1.0, 1.0, 1.0, -1.0],
                [-1.0, 1.0, 1.0, -1.0, -1.0, 1.0],
                [-1.0, 1.0, 1.0, -1.0, -1.0, 1.0],
                [1.0, -1.0, -1.0, 1.0, 1.0, -1.0],
                [1.0, -1.0, -1.0, 1.0, 1.0, -1.0],
                [-1.0, 1.0, 1.0, -1.0, -1.0, 1.0],
            ]
        );
        // Axis X orders its ends Down, Up, North, South; faces along the axis have no flip.
        assert_eq!(brass_gearbox_face_id("x", Direction::Down), 1);
        assert_eq!(brass_gearbox_face_id("x", Direction::South), 4);
        assert_eq!(brass_gearbox_face_id("x", Direction::East), 0);
        assert_eq!(brass_gearbox_face_id("y", Direction::North), 1);
        assert_eq!(brass_gearbox_face_id("y", Direction::East), 4);
        let other = [true, false, true, false];
        let table = ratios(|from, to| brass_gearbox_ratio("x", other, from, to));
        assert_eq!(
            table,
            [
                [1.0, 1.0, 1.0, 1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0, -1.0, 1.0],
                [1.0, 1.0, 1.0, 1.0, -1.0, 1.0],
                [-1.0, -1.0, -1.0, -1.0, 1.0, -1.0],
                [1.0, 1.0, 1.0, 1.0, -1.0, 1.0],
            ]
        );
        assert_eq!(brass_gearbox_face_flipped(default, 0), false);
        assert_eq!(brass_gearbox_face_flipped(default, 1), true);
        assert_eq!(brass_gearbox_face_flipped(default, 4), false);
    }

    #[test]
    fn an_uncoupled_clutch_opens_only_its_output_face() {
        // `getRotationSpeedModifier`: 0 on FACING while uncoupled, 1 everywhere else.
        let table = ratios(|from, to| clutch_ratio(Direction::North, true, from, to));
        for (from_i, from) in Direction::ALL.into_iter().enumerate() {
            for (to_i, to) in Direction::ALL.into_iter().enumerate() {
                let expected = if to == Direction::North { 0.0 } else { 1.0 };
                assert_eq!(table[from_i][to_i], expected, "{from:?} -> {to:?}");
            }
        }
        // Driven from the output face, it still turns the input face.
        assert_eq!(
            clutch_ratio(Direction::North, true, Direction::North, Direction::South),
            1.0
        );
        // Coupled, every end passes.
        assert_eq!(
            ratios(|from, to| clutch_ratio(Direction::North, false, from, to)),
            [[1.0; 6]; 6]
        );
    }

    #[test]
    fn chain_cogwheel_links_reach_the_sides_its_part_names() {
        // `ChainDriveBlock.getConnectionAxis` and `Part` (START/MIDDLE positive, MIDDLE/END
        // negative). The connection axis is never the drive's own.
        assert_eq!(chain_cogwheel_link("y", false, "middle"), ("z", true, true));
        assert_eq!(chain_cogwheel_link("y", true, "start"), ("x", true, false));
        assert_eq!(chain_cogwheel_link("y", true, "end"), ("x", false, true));
        assert_eq!(chain_cogwheel_link("y", false, "none"), ("z", false, false));
        assert_eq!(chain_cogwheel_link("x", true, "middle"), ("y", true, true));
        assert_eq!(chain_cogwheel_link("x", false, "start"), ("z", true, false));
        assert_eq!(chain_cogwheel_link("z", true, "end"), ("x", false, true));
        assert_eq!(chain_cogwheel_link("z", false, "middle"), ("y", true, true));
        for axis in ["x", "y", "z"] {
            for along_first in [false, true] {
                for part in ["none", "start", "middle", "end"] {
                    assert_ne!(chain_cogwheel_link(axis, along_first, part).0, axis);
                }
            }
        }
    }

    fn chain(axis: &'static str, part: &'static str, along_first: bool) -> ChainDriveState<'static> {
        ChainDriveState {
            axis,
            part,
            along_first,
        }
    }

    #[test]
    fn chain_cogwheel_shape_follows_its_neighbouring_drives() {
        use Direction::*;
        // A drive along z beside the cogwheel's north end: the cogwheel joins the chain's
        // negative side (END).
        assert_eq!(
            chain_cogwheel_shape("y", &[(North, Some(chain("y", "middle", false)))]),
            ("end", false)
        );
        // Drives on both ends make it MIDDLE, reaching both ways.
        assert_eq!(
            chain_cogwheel_shape(
                "y",
                &[
                    (North, Some(chain("y", "middle", false))),
                    (South, Some(chain("y", "middle", false))),
                ]
            ),
            ("middle", false)
        );
        // A drive along x on the west side connects along the first coordinate.
        assert_eq!(
            chain_cogwheel_shape("y", &[(West, Some(chain("y", "middle", true)))]),
            ("end", true)
        );
        // Removing the north drive leaves only the positive reach.
        assert_eq!(
            chain_cogwheel_shape(
                "y",
                &[
                    (North, None),
                    (South, Some(chain("y", "middle", false))),
                ]
            ),
            ("start", false)
        );
        // A drive whose chain runs along another axis is not joined, and leaves the shape.
        assert_eq!(
            chain_cogwheel_shape("y", &[(North, Some(chain("y", "start", true)))]),
            ("none", false)
        );
        // Faces along the cogwheel's own axis are never chain links.
        assert_eq!(
            chain_cogwheel_shape("y", &[(Up, Some(chain("y", "middle", false)))]),
            ("none", false)
        );
    }
}
