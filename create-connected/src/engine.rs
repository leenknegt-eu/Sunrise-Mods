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

/// Resolve vertical gearbox / charged battery items to their placed block and initial properties.
pub fn special_item_placement(item_id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    match item_id {
        "create_connected:vertical_brass_gearbox" => {
            Some(("create_connected:brass_gearbox", "axis", "x"))
        }
        "create_connected:vertical_parallel_gearbox" => {
            Some(("create_connected:parallel_gearbox", "axis", "x"))
        }
        "create_connected:vertical_six_way_gearbox" => {
            Some(("create_connected:six_way_gearbox", "axis", "x"))
        }
        "create_connected:charged_kinetic_battery" => {
            Some(("create_connected:kinetic_battery", "level", "5"))
        }
        "create_connected:copycat_box" | "create_connected:copycat_catwalk" => {
            Some(("create_connected:copycat_board", "", ""))
        }
        _ => None,
    }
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

/// Compute kinetic battery display level (`0..=5`) and comparator power (`0..=15`) from stored charge.
pub fn battery_levels(charge: u32, max_charge: u32) -> (&'static str, &'static str) {
    let ratio = if max_charge == 0 {
        0.0
    } else {
        (charge.min(max_charge) as f32) / (max_charge as f32)
    };
    let level = match (ratio * 5.0).round() as u32 {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        _ => "5",
    };
    let power = match (ratio * 15.0).round() as u32 {
        0 => "0",
        1 => "1",
        2 => "2",
        3 => "3",
        4 => "4",
        5 => "5",
        6 => "6",
        7 => "7",
        8 => "8",
        9 => "9",
        10 => "10",
        11 => "11",
        12 => "12",
        13 => "13",
        14 => "14",
        _ => "15",
    };
    (level, power)
}

/// Advance Kinetic Battery charging by one tick for any positive `rpm > 0.0`, returning `(next_charge, next_frac)`.
pub fn battery_charge_step(cur: u32, max_charge: u32, rpm: f32, frac: f32) -> (u32, f32) {
    if cur >= max_charge || rpm <= 0.0 || !rpm.is_finite() {
        return (cur.min(max_charge), 0.0);
    }
    let total = frac.max(0.0) + (rpm / 16.0);
    let whole = total.floor() as u32;
    let rem = total - (whole as f32);
    let next = cur.saturating_add(whole).min(max_charge);
    (next, if next >= max_charge { 0.0 } else { rem })
}

/// Freewheel Clutch uncouples only when turning opposite to its `facing` axis direction.
pub fn freewheel_uncoupled(facing: &str, signed_speed: f32) -> bool {
    if signed_speed == 0.0 || !signed_speed.is_finite() {
        return false;
    }
    let positive_face = matches!(facing, "up" | "south" | "east");
    (signed_speed > 0.0) != positive_face
}

/// Centrifugal Clutch uncouples whenever `abs(speed) < threshold` (default 64 RPM).
pub fn centrifugal_uncoupled(speed: f32, threshold: f32) -> bool {
    let abs_speed = if speed.is_finite() { speed.abs() } else { 0.0 };
    abs_speed < threshold.max(1.0)
}

pub fn cycle_centrifugal_threshold(cur: i32) -> i32 {
    match cur {
        16 => 32,
        32 => 64,
        64 => 128,
        128 => 256,
        _ => 16,
    }
}

/// Map a Brass Gearbox hit normal + axis to which `face_1_flipped`..`face_4_flipped` property was clicked.
pub fn brass_gearbox_hit_prop(axis: &str, hit_face: [i32; 3]) -> &'static str {
    match (axis, hit_face) {
        ("y", [0, 0, -1]) | ("x", [0, -1, 0]) | ("z", [0, -1, 0]) => "face_1_flipped",
        ("y", [0, 0, 1]) | ("x", [0, 1, 0]) | ("z", [0, 1, 0]) => "face_2_flipped",
        ("y", [-1, 0, 0]) | ("x", [0, 0, -1]) | ("z", [-1, 0, 0]) => "face_3_flipped",
        _ => "face_4_flipped",
    }
}

/// Compute `(rpm, capacity_per_rpm)` for a `kinetic_bridge_destination` from its linked source bridge.
pub fn compute_bridge_output(
    src_speed: f32,
    src_stress: Option<(f32, f32, bool)>,
) -> (f32, f32) {
    if !src_speed.is_finite() || src_speed == 0.0 {
        return (0.0, 0.0);
    }
    match src_stress {
        Some((_, _, true)) => (0.0, 0.0),
        Some((impact, capacity, false)) => {
            let free_su = (capacity - impact).max(0.0);
            let cap_per_rpm = (free_su / src_speed.abs()).max(8.0);
            (src_speed, cap_per_rpm)
        }
        None => (src_speed, 8.0),
    }
}

/// Direction from `inventory_access_port` toward its attached inventory.
pub fn inventory_access_target_dir(target: &str, facing: &str) -> Direction {
    match target {
        "floor" => Direction::Down,
        "ceiling" => Direction::Up,
        _ => match facing {
            "north" => Direction::South,
            "south" => Direction::North,
            "west" => Direction::East,
            _ => Direction::West,
        },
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

pub fn cycle_axis(axis: &str) -> &'static str {
    match axis {
        "y" => "x",
        "x" => "z",
        _ => "y",
    }
}

pub fn axis_of_facing(facing: &str) -> &'static str {
    match facing {
        "east" | "west" => "x",
        "up" | "down" => "y",
        _ => "z",
    }
}

pub fn rotate_horizontal(facing: &str) -> &'static str {
    match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    }
}

pub fn cycle_six_way(facing: &str) -> &'static str {
    match facing {
        "down" => "up",
        "up" => "north",
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "down",
    }
}

pub fn cycle_chute_shape(shape: &str) -> &'static str {
    match shape {
        "normal" => "window",
        "window" => "encased",
        "encased" => "intersection",
        _ => "normal",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn resolves_vertical_gearboxes_linked_inputs_and_battery_levels() {
        assert_eq!(
            special_item_placement("create_connected:vertical_brass_gearbox"),
            Some(("create_connected:brass_gearbox", "axis", "x"))
        );
        assert_eq!(
            link_redstone_input("minecraft:lever"),
            Some("create_connected:linked_lever")
        );
        assert_eq!(battery_levels(0, 1000), ("0", "0"));
        assert_eq!(battery_levels(500, 1000), ("3", "8"));
        assert_eq!(battery_levels(1000, 1000), ("5", "15"));
    }

    #[test]
    fn battery_charges_at_low_positive_rpm() {
        let mut charge = 0u32;
        let mut frac = 0.0f32;
        for _ in 0..16 {
            (charge, frac) = battery_charge_step(charge, 1200, 1.0, frac);
        }
        assert_eq!(charge, 1);
        assert!((frac - 0.0).abs() < 1e-4);

        let (c2, _) = battery_charge_step(1199, 1200, 32.0, 0.0);
        assert_eq!(c2, 1200);
    }

    #[test]
    fn clutches_evaluate_direction_and_threshold() {
        assert!(!freewheel_uncoupled("east", 32.0));
        assert!(freewheel_uncoupled("east", -32.0));
        assert!(!freewheel_uncoupled("north", -32.0));
        assert!(freewheel_uncoupled("north", 32.0));
        assert!(!freewheel_uncoupled("north", 0.0));

        assert!(centrifugal_uncoupled(32.0, 64.0));
        assert!(!centrifugal_uncoupled(64.0, 64.0));
        assert!(!centrifugal_uncoupled(-128.0, 64.0));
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
    fn kinetic_bridge_transfers_only_when_unoverstressed() {
        assert_eq!(compute_bridge_output(0.0, None), (0.0, 0.0));
        assert_eq!(compute_bridge_output(32.0, Some((512.0, 256.0, true))), (0.0, 0.0));
        let (rpm, cap) = compute_bridge_output(32.0, Some((0.0, 512.0, false)));
        assert_eq!(rpm, 32.0);
        assert_eq!(cap, 16.0);
    }
}
