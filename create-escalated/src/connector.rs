//! The walkway steps items: upstream's `WalkwayConnectorItem`, which builds a walkway or
//! escalator between two shafts (or walkway ends), and the data component that remembers
//! the first terminal clicked.

use crate::blocks::{self, Axis, Kind, Slope, WalkInfo};
use crate::walkway;
use mod_api::{
    BlockMetadata, BlockState, BlockUpdateFlags, Hand, Host, HostBlockStates, HostSide,
    InteractionResult, ItemPart, ItemStack, LevelRef, PlayerRef, Registrar, ServerHost, Tag,
    UseOnEvent,
};

pub const METAL_STEPS: &str = "escalated:metal_walkway_steps";
pub const WOODEN_STEPS: &str = "escalated:wooden_walkway_steps";

pub fn register(r: &mut dyn Registrar) {
    for id in [METAL_STEPS, WOODEN_STEPS] {
        let key = r.item_key(id);
        r.item_part(key, ConnectorPart);
    }
}

/// The blocks one steps item places, upstream's fields.
#[derive(Clone, Copy)]
pub struct Connector {
    pub terminal: &'static str,
    pub walkway: &'static str,
    pub escalator: &'static str,
    pub other_blocks: [&'static str; 5],
}

pub const METAL_CONNECTOR: Connector = Connector {
    terminal: blocks::METAL_WALKWAY_TERMINAL,
    walkway: blocks::METAL_NARROW_WALKWAY,
    escalator: blocks::METAL_NARROW_ESCALATOR,
    other_blocks: [
        blocks::METAL_WIDE_WALKWAY_SIDE,
        blocks::METAL_WIDE_WALKWAY_CENTER,
        blocks::METAL_WIDE_ESCALATOR_SIDE,
        blocks::METAL_WIDE_ESCALATOR_CENTER,
        blocks::METAL_WALKWAY_TERMINAL,
    ],
};

pub const WOODEN_CONNECTOR: Connector = Connector {
    terminal: blocks::WOODEN_WALKWAY_TERMINAL,
    walkway: blocks::WOODEN_NARROW_WALKWAY,
    escalator: blocks::WOODEN_NARROW_ESCALATOR,
    other_blocks: [
        blocks::WOODEN_WIDE_WALKWAY_SIDE,
        blocks::WOODEN_WIDE_WALKWAY_CENTER,
        blocks::WOODEN_WIDE_ESCALATOR_SIDE,
        blocks::WOODEN_WIDE_ESCALATOR_CENTER,
        blocks::WOODEN_WALKWAY_TERMINAL,
    ],
};

impl Connector {
    pub fn of(item: &str) -> Option<Self> {
        match item {
            METAL_STEPS => Some(METAL_CONNECTOR),
            WOODEN_STEPS => Some(WOODEN_CONNECTOR),
            _ => None,
        }
    }

    fn can_extend(&self, host: &dyn Host, state: BlockState) -> bool {
        state
            .block()
            .id(host)
            .is_some_and(|id| id == self.terminal || self.other_blocks.contains(&id))
    }
}

/// The server config's maxima (`EscalatedServerCfg`). There is no config hook for a
/// server-side mod value yet, so the port uses upstream's defaults.
pub const MAX_WALKWAY_LENGTH: i32 = 128;
pub const MAX_ESCALATOR_HEIGHT: i32 = 32;
pub const MAX_WALKWAY_WIDTH: i32 = 10;
pub const MAX_ESCALATOR_WIDTH: i32 = 10;

struct ConnectorPart;

/// The item id a click holds.
fn item_id<'a>(host: &'a dyn Host, stack: &'a ItemStack) -> Option<&'a str> {
    stack.item().id(host)
}

/// The first terminal stored on the stack.
fn first_terminal(stack: &ItemStack) -> Option<[i32; 3]> {
    let components = stack.components()?;
    match components.as_nbt().get(&blocks::FIRST_TERMINAL_COMPONENT.into())? {
        Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    }
}

/// Sets or removes the first terminal component, keeping the stack's other components.
fn set_first_terminal(stack: &mut ItemStack, pos: Option<[i32; 3]>) -> bool {
    let mut patch = stack
        .components()
        .map(|c| c.as_nbt().clone())
        .unwrap_or_default();
    match pos {
        Some(p) => {
            patch.insert(
                blocks::FIRST_TERMINAL_COMPONENT.into(),
                Tag::IntArray(vec![p[0], p[1], p[2]]),
            );
        }
        None => {
            patch.remove(&blocks::FIRST_TERMINAL_COMPONENT.into());
        }
    }
    stack.set_components(patch).is_ok()
}

/// Writes the held stack back to the player's hand.
fn write_hand(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: Option<&ItemStack>) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    match living.set_hand_item(host, hand, stack.cloned()) {
        Ok(ok) => ok,
        Err(_) => false,
    }
}

/// `ShaftBlock.isShaft`: Create's plain shaft.
fn is_shaft(host: &dyn Host, state: BlockState) -> bool {
    state.block().id(host) == Some("create:shaft")
}

/// `validateAxis`: the position holds a shaft or a walkway.
fn validate_axis(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.is_loaded(host, pos)
        && level.block_state(host, pos).is_some_and(|state| {
            is_shaft(host, state) || walkway::walk_at(level, host, pos).is_some()
        })
}

/// The `axis` property of a shaft state, else a walkway's rotation axis.
fn shaft_axis_of(host: &dyn Host, state: BlockState) -> Option<Axis> {
    if is_shaft(host, state) {
        let facts = host.block_states();
        return match blocks::property(state, &facts, "axis")? {
            "x" => Some(Axis::X),
            "y" => Some(Axis::Y),
            "z" => Some(Axis::Z),
            _ => None,
        };
    }
    let facts = host.block_states();
    let info = WalkInfo::read(state, &facts, host)?;
    Some(blocks::axis_of(info.rotation_axis()))
}

fn replaceable(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .is_some_and(|state| crate::handrail::can_be_replaced(state, &host.block_states(), host))
}

/// `WalkwayConnectorItem.canConnect`.
pub fn can_connect(
    host: &dyn Host,
    level: LevelRef,
    connector: Connector,
    first: [i32; 3],
    second: [i32; 3],
) -> bool {
    if !level.is_loaded(host, first) || !level.is_loaded(host, second) {
        return false;
    }
    let Some(first_state) = level.block_state(host, first) else {
        return false;
    };
    let Some(second_state) = level.block_state(host, second) else {
        return false;
    };
    let mut shaft_axis = Axis::Y;
    if is_shaft(host, first_state) {
        shaft_axis = axis_of_state(host, first_state).unwrap_or(Axis::Y);
    } else if walkway::walk_at(level, host, first).is_some() {
        if let Some(info) = walkway::walk_at(level, host, first) {
            shaft_axis = blocks::axis_of(info.rotation_axis());
        }
    }
    if shaft_axis == Axis::Y {
        return false;
    }
    let diff = [second[0] - first[0], second[1] - first[1], second[2] - first[2]];
    let (x, y, z) = (diff[0], diff[1], diff[2]);
    let mut escalator = y != 0;

    // Walkway extension.
    if shaft_axis.choose(x, y, z).abs() == 1 {
        let actual_diff = [shaft_axis.choose(x, 0, 0), 0, shaft_axis.choose(0, 0, z)];
        if !(is_shaft(host, first_state) && connector.can_extend(host, second_state)
            || connector.can_extend(host, first_state) && is_shaft(host, second_state))
        {
            return false;
        }
        let extending_escalator;
        if is_shaft(host, first_state) {
            extending_escalator = walkway::walk_at(level, host, second)
                .is_some_and(|_| is_escalator_at(host, level, second));
        } else {
            extending_escalator = is_escalator_at(host, level, first);
        }
        if !extending_escalator && y != 0 {
            return false;
        }
        let mut actual_diff = actual_diff;
        let second_axis = shaft_axis_of(host, second_state).unwrap_or(Axis::Y);
        if !is_shaft(host, second_state) {
            actual_diff = [-actual_diff[0], 0, -actual_diff[2]];
        }
        if shaft_axis != second_axis {
            return false;
        }
        let mut list = Vec::new();
        let mut match_speed = 0.0f32;
        let mut width = 1;
        if let Some(be) = host.block_entity(level, first) {
            if let Some(data) = be.data(host) {
                list = all_blocks_from_data(host, level, first, &data);
                match_speed = host
                    .block_entity(level, first)
                    .and_then(|_| crate::create_api::theoretical_speed(level, first))
                    .unwrap_or(0.0);
                width = crate::state::walkway(level.dimension(), first, |s| s.width).unwrap_or(1);
            }
        } else if let Some(be) = host.block_entity(level, second) {
            if let Some(data) = be.data(host) {
                list = all_blocks_from_data(host, level, second, &data);
                match_speed = crate::create_api::theoretical_speed(level, second).unwrap_or(0.0);
                width = crate::state::walkway(level.dimension(), second, |s| s.width).unwrap_or(1);
            }
        }
        if list.is_empty() {
            return false;
        }
        let size = list.len();
        let y1 = list[0][1];
        if list.iter().any(|p| p[1] != y1) {
            escalator = true;
        }
        let max_width = if escalator {
            MAX_ESCALATOR_WIDTH
        } else {
            MAX_WALKWAY_WIDTH
        };
        if width >= max_width {
            return false;
        }
        for (i, pos) in list.iter().enumerate() {
            let dest = [pos[0] + actual_diff[0], pos[1] + actual_diff[1], pos[2] + actual_diff[2]];
            let Some(current_state) = level.block_state(host, dest) else {
                return false;
            };
            let correct_shaft = is_shaft(host, current_state)
                && axis_of_state(host, current_state) == Some(shaft_axis);
            let empty = crate::handrail::can_be_replaced(current_state, &host.block_states(), host);
            if ((i == 0 || i == size - 1) && !correct_shaft) || (!correct_shaft && !empty) {
                return false;
            }
            if escalator && i != 0 && i != size - 1 && !empty {
                return false;
            }
            if correct_shaft {
                let Some(speed2) = crate::create_api::theoretical_speed(level, dest) else {
                    return false;
                };
                if match_speed.signum() != speed2.signum() && match_speed != 0.0 && speed2 != 0.0 {
                    return false;
                }
            }
        }
        return true;
    }
    if (escalator && (second[1] - first[1]).abs() > MAX_ESCALATOR_HEIGHT)
        || (!escalator && distance(first, second) > f64::from(MAX_WALKWAY_LENGTH))
    {
        return false;
    }
    if shaft_axis.choose(x, y, z) != 0 {
        return false;
    }
    if escalator && x.abs() != y.abs() + 3 && z.abs() != y.abs() + 3 {
        return false;
    }
    if !escalator && (x.abs() == 1 || z.abs() == 1) {
        return false;
    }
    if !is_shaft(host, first_state) || !is_shaft(host, second_state) {
        return false;
    }
    if shaft_axis_of(host, second_state) != Some(shaft_axis) {
        return false;
    }
    let Some(speed1) = crate::create_api::theoretical_speed(level, first) else {
        return false;
    };
    let Some(speed2) = crate::create_api::theoretical_speed(level, second) else {
        return false;
    };
    if speed1.signum() != speed2.signum() && speed1 != 0.0 && speed2 != 0.0 {
        return false;
    }
    let mut first = first;
    let mut second = second;
    let step = [
        diff[0].signum(),
        diff[1].signum(),
        diff[2].signum(),
    ];
    if escalator {
        let first_lower = y > 0;
        let mut lower = if first_lower { first } else { second };
        let mut upper = if first_lower { second } else { first };
        let sgn = if first_lower { 1 } else { -1 };
        lower = [lower[0] + sgn * step[0], lower[1], lower[2] + sgn * step[2]];
        let mut special = vec![lower];
        special.push([upper[0] - sgn * step[0], upper[1], upper[2] - sgn * step[2]]);
        upper = [upper[0] - sgn * step[0] * 2, upper[1], upper[2] - sgn * step[2] * 2];
        special.push(upper);
        for p in &special {
            if let Some(block_state) = level.block_state(host, *p) {
                if is_shaft(host, block_state)
                    && axis_of_state(host, block_state) == Some(shaft_axis)
                    && (*p == lower || *p == upper)
                {
                    continue;
                }
                if !crate::handrail::can_be_replaced(block_state, &host.block_states(), host) {
                    return false;
                }
            }
        }
        first = if first_lower { lower } else { upper };
        second = if first_lower { upper } else { lower };
    }
    let mut limit = 1000;
    let mut current = [first[0] + step[0], first[1] + step[1], first[2] + step[2]];
    while current != second && limit > 0 {
        limit -= 1;
        if let Some(block_state) = level.block_state(host, current) {
            let shaft_here = !escalator
                && is_shaft(host, block_state)
                && axis_of_state(host, block_state) == Some(shaft_axis);
            if shaft_here {
                current = [current[0] + step[0], current[1] + step[1], current[2] + step[2]];
                continue;
            }
            if !crate::handrail::can_be_replaced(block_state, &host.block_states(), host) {
                return false;
            }
        }
        current = [current[0] + step[0], current[1] + step[1], current[2] + step[2]];
    }
    true
}

fn axis_of_state(host: &dyn Host, state: BlockState) -> Option<Axis> {
    let facts = host.block_states();
    match blocks::property(state, &facts, "axis")? {
        "x" => Some(Axis::X),
        "y" => Some(Axis::Y),
        "z" => Some(Axis::Z),
        _ => None,
    }
}

fn is_escalator_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(info) = walkway::walk_at(level, host, pos) else {
        return false;
    };
    if info.kind == Kind::Terminal {
        return crate::chain::terminal_is_escalator(
            &walkway::LevelWalk::new(host, level),
            pos,
            info.facing,
        );
    }
    info.kind.is_escalator()
}

fn distance(a: [i32; 3], b: [i32; 3]) -> f64 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (f64::from(d[0]).powi(2) + f64::from(d[1]).powi(2) + f64::from(d[2]).powi(2)).sqrt()
}

/// `WalkwayBlockEntity.getAllBlocks` from a saved block-entity payload.
fn all_blocks_from_data(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    data: &mod_api::Compound,
) -> Vec<[i32; 3]> {
    let _ = data;
    let mut list = walkway::all_blocks(host, level, pos);
    if list.is_empty() {
        // Fall back to the saved chain fields.
        let saved = walkway::state_from_nbt(data, pos);
        if let Some(controller) = saved.controller {
            let mut current = controller;
            let mut terminal = false;
            for _ in 0..saved.length.max(0) {
                list.push(current);
                let Some(info) = walkway::walk_at(level, host, current) else {
                    return Vec::new();
                };
                let Some(next) = info.next_segment_position(current, !terminal, terminal) else {
                    break;
                };
                terminal = true;
                current = next;
            }
        }
    }
    list
}

/// `getFacingFromTo`.
fn facing_from_to(start: [i32; 3], end: [i32; 3]) -> Direction {
    let axis = if start[0] == end[0] { Axis::Z } else { Axis::X };
    let diff = [end[0] - start[0], 0, end[2] - start[2]];
    let positive = axis.choose(diff[0], 0, diff[2]) > 0;
    blocks::from_axis_and_positive(axis, positive)
}

/// `getWalkwayChainBetween`.
fn walkway_chain_between(
    start: [i32; 3],
    end: [i32; 3],
    escalator: bool,
    direction: Direction,
) -> Vec<[i32; 3]> {
    let mut positions = Vec::new();
    let mut limit = 1000;
    let mut direction = direction;
    let mut start = start;
    let mut end = end;
    if escalator {
        let first_lower = end[1] - start[1] > 0;
        let lower = if first_lower { start } else { end };
        let upper = if first_lower { end } else { start };
        if !first_lower {
            direction = direction.opposite();
        }
        positions.push(blocks::offset_pos(upper, direction, -1));
        positions.push(blocks::offset_pos(upper, direction, -2));
        start = blocks::offset_pos(lower, direction, 1);
        end = blocks::offset_pos(upper, direction, -2);
    }
    let mut current = start;
    loop {
        positions.push(current);
        current = blocks::offset_pos(current, direction, 1);
        if escalator {
            current[1] += 1;
        }
        if current == end || limit == 0 {
            break;
        }
        limit -= 1;
    }
    if !escalator {
        positions.remove(0);
    }
    positions
}

use mod_api::Direction;

impl ConnectorPart {
    fn use_on(&self, host: &mut dyn ServerHost, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let connector = Connector::of(item_id(&*host, event.stack)?)?;
        let Some(player) = host.player(event.player) else {
            return Some(InteractionResult::Fail);
        };
        let Some(level) = player.entity().level(&*host) else {
            return Some(InteractionResult::Fail);
        };
        let pos = event.pos;
        let valid_axis = validate_axis(&*host, level, pos);

        let mut held = Some(event.stack.clone());
        if player.entity().is_shift_key_down(&*host) == Some(true) {
            if let Some(stack) = &mut held {
                set_first_terminal(stack, None);
            }
            write_hand(host, player, event.hand, held.as_ref());
            return Some(InteractionResult::Success);
        }
        if !valid_axis {
            return Some(InteractionResult::Fail);
        }

        let mut first_terminal = held.as_ref().and_then(first_terminal);
        if let Some(first) = first_terminal {
            if !validate_axis(&*host, level, first)
                || distance(first, pos) > f64::from(MAX_WALKWAY_LENGTH * 2)
            {
                if let Some(stack) = &mut held {
                    set_first_terminal(stack, None);
                }
                first_terminal = None;
            }
        }

        if let Some(first) = first_terminal {
            if !can_connect(&*host, level, connector, first, pos) {
                return Some(InteractionResult::Fail);
            }
            if first != pos {
                create_steps(host, level, connector, first, pos);
                crate::travel::award_walkway(player, host);
                if player.is_creative(&*host) != Some(true) {
                    held = held.and_then(|stack| stack.shrink(1));
                }
            }
            if held.is_some() {
                if let Some(stack) = &mut held {
                    set_first_terminal(stack, None);
                }
                let group = item_id(&*host, event.stack).unwrap_or(METAL_STEPS).to_owned();
                let _ = player.set_item_cooldown(host, &group, 5);
            }
            write_hand(host, player, event.hand, held.as_ref());
            return Some(InteractionResult::Success);
        }

        if let Some(stack) = &mut held {
            set_first_terminal(stack, Some(pos));
        }
        write_hand(host, player, event.hand, held.as_ref());
        Some(InteractionResult::Success)
    }
}

/// `WalkwayConnectorItem.createSteps`.
pub fn create_steps(
    host: &mut dyn ServerHost,
    level: LevelRef,
    connector: Connector,
    start: [i32; 3],
    end: [i32; 3],
) {
    let _ = level.play_sound(
        host,
        "minecraft:block.chain.place",
        [
            f64::from(start[0] + end[0]) * 0.5 + 0.5,
            f64::from(start[1] + end[1]) * 0.5 + 0.5,
            f64::from(start[2] + end[2]) * 0.5 + 0.5,
        ],
        mod_api::SoundSource::Blocks,
        0.5,
        1.0,
        None,
    );
    let diff = [end[0] - start[0], end[1] - start[1], end[2] - start[2]];
    let (x, y, z) = (diff[0], diff[1], diff[2]);
    let escalator = y != 0;
    let Some(first_state) = level.block_state(&*host, start) else {
        return;
    };
    let Some(shaft_axis) = shaft_axis_of(&*host, first_state) else {
        return;
    };
    if shaft_axis == Axis::Y {
        return;
    }

    // Walkway extension.
    if shaft_axis.choose(x, y, z).abs() == 1 {
        let mut actual_diff = [shaft_axis.choose(x, 0, 0), 0, shaft_axis.choose(0, 0, z)];
        let mut list = Vec::new();
        let mut reference_pos = start;
        if let Some(data) = host.block_entity(level, start).and_then(|be| be.data(&*host)) {
            list = all_blocks_from_data(&*host, level, start, &data);
            reference_pos = walkway::width_reference(level, start);
        } else if let Some(data) = host.block_entity(level, end).and_then(|be| be.data(&*host)) {
            list = all_blocks_from_data(&*host, level, end, &data);
            actual_diff = [-actual_diff[0], 0, -actual_diff[2]];
            reference_pos = walkway::width_reference(level, end);
        }
        if list.is_empty() {
            return;
        }
        list.reverse();
        let size = list.len();
        let face = blocks::direction_from_normal([
            actual_diff[0].signum(),
            actual_diff[1].signum(),
            actual_diff[2].signum(),
        ])
        .unwrap_or(Direction::North);
        for i in 0..size {
            let src_pos = list[i];
            let dest_pos = [src_pos[0] + actual_diff[0], src_pos[1] + actual_diff[1], src_pos[2] + actual_diff[2]];
            let Some(src_state) = level.block_state(&*host, src_pos) else {
                continue;
            };
            let Some(src_info) = walkway::walk_at(level, &*host, src_pos) else {
                continue;
            };
            let dest_shaft = level
                .block_state(&*host, dest_pos)
                .is_some_and(|s| is_shaft(&*host, s));
            let color = crate::state::walkway(level.dimension(), src_pos, |s| s.color.clone()).flatten();
            let visual = crate::state::walkway(level.dimension(), src_pos, |s| s.visual_progress).unwrap_or(0.0);
            let mut left = blocks::counter_clockwise(src_info.facing) == face;
            if i == 0 || i == size - 1 {
                left = !left;
            }
            let src_shaft = src_info.has_walkway_shaft();
            let replace_src = walkway::transform_from_merge(
                &*host, level, src_pos, src_state, src_info, left, src_shaft, false, true,
            );
            let place = walkway::transform_from_merge(
                &*host, level, src_pos, src_state, src_info, !left, dest_shaft, false, false,
            );
            if let Some(replace_src) = replace_src {
                let _ = level.set_block(host, src_pos, replace_src, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            if let Some(place) = place {
                let _ = level.set_block(host, dest_pos, place, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            crate::state::with_walkway(level.dimension(), src_pos, |s| {
                s.color = color.clone();
                s.visual_progress = visual;
                s.width_reference = reference_pos;
            });
            crate::state::with_walkway(level.dimension(), dest_pos, |s| {
                s.color = color.clone();
                s.visual_progress = visual;
                s.width_reference = reference_pos;
            });
        }
        // Move handrails, if they can move; otherwise break them.
        for i in 0..size {
            let src_pos = list[i];
            let dest_pos = [src_pos[0] + actual_diff[0], src_pos[1] + actual_diff[1], src_pos[2] + actual_diff[2]];
            let above_src = [src_pos[0], src_pos[1] + 1, src_pos[2]];
            if crate::handrail::handrail_at_block(&*host, level, above_src) {
                let above_dest = [dest_pos[0], dest_pos[1] + 1, dest_pos[2]];
                if !replaceable(&*host, level, above_dest) {
                    let _ = level.destroy_block(host, above_src, true, None, None, false);
                    return;
                }
            }
        }
        for i in 0..size {
            let src_pos = list[i];
            let dest_pos = [src_pos[0] + actual_diff[0], src_pos[1] + actual_diff[1], src_pos[2] + actual_diff[2]];
            let above_src = [src_pos[0], src_pos[1] + 1, src_pos[2]];
            let Some(above_src_state) = level.block_state(&*host, above_src) else {
                continue;
            };
            let Some(handrail_info) = crate::handrail::handrail_info_at(&*host, level, above_src) else {
                continue;
            };
            let _ = above_src_state;
            let above_dest = [dest_pos[0], dest_pos[1] + 1, dest_pos[2]];
            let mut width = 1;
            let forward = handrail_info.facing;
            let handrail_left = blocks::counter_clockwise(forward);
            if handrail_info.side == crate::handrail::Side::Both {
                let dest_side = if face == handrail_left {
                    crate::handrail::Side::Left
                } else {
                    crate::handrail::Side::Right
                };
                let src_side = dest_side.opposite();
                if let Some(state) = level.block_state(&*host, above_src) {
                    if let Some(new) = crate::handrail::with_side(state, dest_side, &host.block_states()) {
                        let _ = level.set_block(host, above_src, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                    }
                }
                if let Some(state) = level.block_state(&*host, above_dest) {
                    if let Some(new) = crate::handrail::with_side(state, src_side, &host.block_states()) {
                        let _ = level.set_block(host, above_dest, new, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                    }
                }
            } else {
                if let Some(state) = level.block_state(&*host, above_src) {
                    let _ = level.set_block(host, above_dest, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                }
                width = crate::state::handrail(level.dimension(), above_src, |s| s.width).unwrap_or(1);
                if let Some(air) = crate::handrail::air_state(&*host) {
                    let _ = level.set_block(
                        host,
                        above_src,
                        air,
                        BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
                    );
                }
            }
            width += 1;
            crate::state::with_handrail(level.dimension(), above_dest, |s| s.width = width);
            let opposite = blocks::offset_pos(above_dest, face.opposite(), width - 1);
            crate::state::with_handrail(level.dimension(), opposite, |s| s.width = width);
        }
        return;
    }

    let mut facing = facing_from_to(start, end);
    let Some(start_terminal) = terminal_state(
        &*host, connector.terminal, facing, &host.block_states(),
    ) else {
        return;
    };
    let Some(end_terminal) = terminal_state(
        &*host, connector.terminal, facing.opposite(), &host.block_states(),
    ) else {
        return;
    };
    let _ = level.set_block(host, start, start_terminal, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    let _ = level.set_block(host, end, end_terminal, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);

    let walkways_to_create = walkway_chain_between(start, end, escalator, facing);
    if escalator && end[1] - start[1] <= 0 {
        facing = facing.opposite();
    }
    let mut failed = false;
    let mut placed = Vec::new();
    for pos in &walkways_to_create {
        let Some(existing) = level.block_state(&*host, *pos) else {
            failed = true;
            break;
        };
        if hard_block(&*host, existing) {
            failed = true;
            break;
        }
        let existing_shaft = is_shaft(&*host, existing);
        if !crate::handrail::can_be_replaced(existing, &host.block_states(), &*host) {
            let _ = level.destroy_block(host, *pos, false, None, None, false);
        }
        let Some(place) = placed_walkway(&*host, connector, escalator, facing, existing_shaft) else {
            continue;
        };
        let _ = level.set_block(host, *pos, place, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        placed.push(*pos);
    }

    if !failed {
        if escalator {
            let first_lower = end[1] - start[1] > 0;
            let lower = if first_lower { start } else { end };
            let upper = if first_lower { end } else { start };
            let horizontal_pos = blocks::offset_pos(upper, facing, -1);
            if let Some(state) = level.block_state(&*host, horizontal_pos) {
                set_slope(host, level, horizontal_pos, state, Slope::Horizontal);
            }
            let top_pos = blocks::offset_pos(upper, facing, -2);
            if let Some(state) = level.block_state(&*host, top_pos) {
                set_slope(host, level, top_pos, state, Slope::Top);
            }
            let bottom_pos = blocks::offset_pos(lower, facing, 1);
            if let Some(state) = level.block_state(&*host, bottom_pos) {
                set_slope(host, level, bottom_pos, state, Slope::Bottom);
            }
        }
        return;
    }

    for pos in placed {
        let state = level.block_state(&*host, pos);
        if state.is_some() && walkway::walk_at(level, &*host, pos).is_some() {
            let _ = level.destroy_block(host, pos, false, None, None, false);
        }
    }
}

/// Whether the state is unbreakable (`getDestroySpeed == -1`).
fn hard_block(host: &dyn Host, state: BlockState) -> bool {
    host.block_states().destroy_speed(state) == Some(-1.0)
}

fn set_slope(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState, slope: Slope) {
    let facts = host.block_states();
    if let Some(next) = blocks::with_property(state, &facts, "slope", walkway::slope_name(slope)) {
        let _ = level.set_block(host, pos, next, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
}

fn terminal_state(_host: &dyn Host, id: &str, facing: Direction, facts: &dyn BlockMetadata) -> Option<BlockState> {
    let key = facts.key(id)?;
    let state = facts.default_state(key).ok()?;
    blocks::with_property(state, facts, "facing", crate::handrail::direction_name(facing))
}

fn placed_walkway(
    host: &dyn Host,
    connector: Connector,
    escalator: bool,
    facing: Direction,
    shaft: bool,
) -> Option<BlockState> {
    let facts = host.block_states();
    if escalator {
        let key = facts.key(connector.escalator)?;
        let state = facts.default_state(key).ok()?;
        let state = blocks::with_property(state, &facts, "facing", crate::handrail::direction_name(facing))?;
        blocks::with_property(state, &facts, "slope", "middle")
    } else {
        let key = facts.key(connector.walkway)?;
        let state = facts.default_state(key).ok()?;
        let state = blocks::with_property(state, &facts, "facing", crate::handrail::direction_name(facing))?;
        blocks::with_property(state, &facts, "caps", if shaft { "none" } else { "no_shaft" })
    }
}

#[mod_api::sunrise_part]
impl ItemPart for ConnectorPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(h) = host else {
            return Some(InteractionResult::Success);
        };
        self.use_on(&mut *h, event)
    }
}
