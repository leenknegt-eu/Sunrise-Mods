//! The handrail blocks and their block entity: upstream's `AbstractHandrailBlock`,
//! `WalkwayHandrailBlock`, `EscalatorHandrailBlock` and `HandrailBlockEntity`.

use crate::blocks::{self, Slope};
use crate::state::{self, HandrailState};
use crate::walkway::connected_on_side;
use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockMetadata, BlockPart, BlockState,
    BlockUpdateFlags, Compound, Direction, Host, HostBlockStates, HostSide, InteractionResult,
    LevelHost, OnChunkUnloadedEvent, PreRemoveSideEffectsEvent, Registrar, ServerHost, Tag,
    UseItemOnEvent,
};

pub const HANDRAIL_BLOCKS: [&str; 6] = [
    blocks::METAL_WALKWAY_HANDRAIL,
    blocks::METAL_ESCALATOR_HANDRAIL,
    blocks::WOODEN_WALKWAY_HANDRAIL,
    blocks::WOODEN_ESCALATOR_HANDRAIL,
    blocks::GLASS_WALKWAY_HANDRAIL,
    blocks::GLASS_ESCALATOR_HANDRAIL,
];

pub fn register(r: &mut dyn Registrar) {
    let kind = r.block_entity_type("handrail").blocks(&HANDRAIL_BLOCKS).build();
    if let Err(e) = r.block_entity_part(&kind, HandrailPart) {
        log::error!("the handrail block entity was refused: {e:?}");
    }
    for id in HANDRAIL_BLOCKS {
        let key = r.block_key(id);
        r.block_part(key, HandrailPart);
    }
}

/// What the handrail logic needs from one handrail state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandrailInfo {
    /// Whether this is the escalator handrail block.
    pub escalator: bool,
    pub facing: Direction,
    pub side: Side,
    pub part: Part,
}

/// Upstream's `AbstractHandrailBlock.Side`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    Both,
}

impl Side {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "left" => Self::Left,
            "right" => Self::Right,
            "both" => Self::Both,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Both => "both",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Left => Self::Right,
            Self::Right => Self::Left,
            Self::Both => Self::Both,
        }
    }
}

/// The union of upstream's two handrail `Part` enums.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Start,
    Bottom,
    Middle,
    Top,
    Horizontal,
    End,
}

impl Part {
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "start" => Self::Start,
            "bottom" => Self::Bottom,
            "middle" => Self::Middle,
            "top" => Self::Top,
            "horizontal" => Self::Horizontal,
            "end" => Self::End,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Bottom => "bottom",
            Self::Middle => "middle",
            Self::Top => "top",
            Self::Horizontal => "horizontal",
            Self::End => "end",
        }
    }

    /// `AbstractHandrailBlock.isEndHandrail`.
    pub fn is_end(self) -> bool {
        self == Self::End
    }
}

impl HandrailInfo {
    pub fn read(state: BlockState, facts: &dyn BlockMetadata, host: &dyn Host) -> Option<Self> {
        let id = state.block().id(host)?;
        Self::read_with(state, facts, id)
    }

    pub fn read_with(state: BlockState, facts: &dyn BlockMetadata, id: &str) -> Option<Self> {
        let escalator = id.ends_with("_escalator_handrail") && id.starts_with("escalated:");
        if !escalator && !(id.starts_with("escalated:") && id.ends_with("_walkway_handrail")) {
            return None;
        }
        let prop = |name: &str| state.property(facts, name).ok().flatten();
        let facing = match prop("facing") {
            Some("north") => Direction::North,
            Some("east") => Direction::East,
            Some("south") => Direction::South,
            Some("west") => Direction::West,
            _ => return None,
        };
        Some(Self {
            escalator,
            facing,
            side: prop("side").and_then(Side::parse).unwrap_or(Side::Both),
            part: prop("part").and_then(Part::parse).unwrap_or(Part::Start),
        })
    }

    /// `AbstractHandrailBlock.getHandrailSlope`.
    pub fn slope(self) -> Slope {
        if !self.escalator {
            return match self.part {
                Part::Middle => Slope::Horizontal,
                _ => Slope::Terminal,
            };
        }
        match self.part {
            Part::Start | Part::End => Slope::Terminal,
            Part::Bottom => Slope::Bottom,
            Part::Middle => Slope::Middle,
            Part::Top => Slope::Top,
            Part::Horizontal => Slope::Horizontal,
        }
    }

    /// `AbstractHandrailBlock.nextSegmentPosition`.
    pub fn next_segment_position(self, pos: [i32; 3], forward: bool) -> Option<[i32; 3]> {
        let offset = if forward { 1 } else { -1 };
        if self.slope() == Slope::Terminal && self.part.is_end() == forward {
            return None;
        }
        let pos = blocks::offset_pos(pos, self.facing, offset);
        Some(match self.slope() {
            Slope::Middle => [pos[0], pos[1] + offset, pos[2]],
            Slope::Top if !forward => [pos[0], pos[1] - 1, pos[2]],
            Slope::Bottom if forward => [pos[0], pos[1] + 1, pos[2]],
            _ => pos,
        })
    }
}

/// Upstream's `getStateForSlope`: the handrail state to place above a walkway block.
pub fn state_for_slope(
    base: BlockState,
    base_info: crate::blocks::WalkInfo,
    facing: Direction,
    slope: Slope,
    side: Side,
    handrail_block: BlockState,
    facts: &dyn BlockMetadata,
) -> BlockState {
    let mut state = handrail_block;
    if let Some(s) = blocks::with_property(state, facts, "facing", direction_name(facing)) {
        state = s;
    }
    if let Some(s) = blocks::with_property(state, facts, "side", side.name()) {
        state = s;
    }
    let is_start = base_info.facing == facing;
    let escalator = base_info.kind.is_escalator();
    let part = if escalator {
        match slope {
            Slope::Horizontal => Part::Horizontal,
            Slope::Bottom => Part::Bottom,
            Slope::Middle => Part::Middle,
            Slope::Top => Part::Top,
            Slope::Terminal => {
                if is_start {
                    Part::Start
                } else {
                    Part::End
                }
            }
        }
    } else if slope != Slope::Terminal {
        Part::Middle
    } else if is_start {
        Part::Start
    } else {
        Part::End
    };
    let _ = base;
    blocks::with_property(state, facts, "part", part.name()).unwrap_or(state)
}

pub fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::Down => "down",
        Direction::Up => "up",
        Direction::North => "north",
        Direction::South => "south",
        Direction::West => "west",
        Direction::East => "east",
    }
}

pub fn state_from_nbt(tag: &Compound) -> HandrailState {
    HandrailState {
        width: blocks::int_tag(tag.get(&"Width".into())).unwrap_or(1),
        propagate_break: true,
        color: blocks::string_tag(tag.get(&"Dye".into())),
    }
}

pub struct HandrailPart;

#[mod_api::sunrise_part]
impl BlockEntityPart for HandrailPart {
    fn block_entity_tick(&self, _event: &mut BlockEntityTickEvent<'_>) {}

    fn block_entity_on_load(&self, event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
        let mod_api::BlockEntitySideScope::Server(scope) = &mut event.subject else {
            return;
        };
        let Some((pos, level, data)) = scope.with_view(|v| (v.position(), v.level(), v.nbt().clone()))
        else {
            return;
        };
        let dim = level.dimension();
        if data.contains_key(&"Width".into()) || state::handrail(dim, pos, |_| ()).is_none() {
            state::set_handrail(dim, pos, state_from_nbt(&data));
        }
    }

    fn block_entity_save_additional(
        &self,
        level_: &dyn LevelHost,
        event: &mut mod_api::BlockEntitySaveAdditionalEvent<'_>,
    ) {
        let Some(dim) = level_.dimension() else {
            return;
        };
        if let Some(saved) = state::handrail(dim, event.pos, |s| s.clone()) {
            event.tag.insert("Width".into(), Tag::Int(saved.width));
            if let Some(color) = saved.color {
                event.tag.insert("Dye".into(), Tag::String(color.as_str().into()));
            }
        }
    }

    fn block_entity_load_additional(
        &self,
        event: &mut mod_api::BlockEntityLoadAdditionalEvent<'_>,
    ) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        let dim = level.dimension();
        if event.tag.contains_key(&"Width".into()) || state::handrail(dim, pos, |_| ()).is_none() {
            state::set_handrail(dim, pos, state_from_nbt(event.tag));
        }
    }

    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        state::remove_everywhere([event.pos.x, event.pos.y, event.pos.z]);
    }

    fn on_chunk_unloaded(&self, host: HostSide, event: &mut OnChunkUnloadedEvent<'_>) {
        let HostSide::Server(host) = host else {
            return;
        };
        let Some(level) = event.block_entity.level(&*host) else {
            return;
        };
        state::remove_handrail(level.dimension(), event.pos);
    }
}


// -------------------------------------------------------------- placement

/// `AbstractWalkwayBlock.placeHandrail`: lays a handrail above a walkway (both sides of a
/// wide one), returns whether it was placed.
pub fn place_handrail(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    state: BlockState,
    player: mod_api::PlayerRef,
) -> bool {
    const MAX_ITER: i32 = 1100;
    let mut central_pos = pos;
    let mut reference_state = state;
    let Some(reference_info) = crate::walkway::walk_at(level, &*host, pos) else {
        return false;
    };
    if reference_info.slope == Slope::Terminal {
        central_pos = blocks::offset_pos(pos, reference_info.facing, 1);
        reference_state = match level.block_state(&*host, central_pos) {
            Some(s) => s,
            None => return false,
        };
        if crate::walkway::walk_at(level, &*host, central_pos).is_none() {
            return false;
        }
    }
    let Some(walkway_info) = crate::walkway::walk_at(level, &*host, central_pos) else {
        return false;
    };
    let dir = walkway_info.facing;
    let set = match blocks::WalkwaySet::of(level.block_state(&*host, central_pos).and_then(|s| s.block().id(&*host).map(str::to_owned)).as_deref().unwrap_or("")) {
        Some(set) => set,
        None => return false,
    };
    let Some(handrail_state) = block_state_of(host, set.handrail) else {
        return false;
    };

    let connected = |host: &dyn Host, face: Direction| -> bool {
        match crate::walkway::walk_at(level, host, central_pos) {
            Some(info) => connected_on_side(level, host, info, central_pos, face),
            None => false,
        }
    };
    let left_face = blocks::counter_clockwise(dir);
    if !connected(&*host, blocks::clockwise(dir)) && !connected(&*host, left_face) {
        // Place narrow.
        if handrail_at_block(&*host, level, [central_pos[0], central_pos[1] + 1, central_pos[2]]) {
            return false;
        }
        let mut positions = vec![central_pos];
        for forward in [true, false] {
            let mut iter_state = reference_state;
            let mut iter_pos = central_pos;
            for _ in 0..MAX_ITER {
                let Some(next) = next_walk_segment(host, level, iter_state, iter_pos, forward) else {
                    break;
                };
                iter_pos = next;
                let Some(s) = level.block_state(&*host, iter_pos) else {
                    return false;
                };
                iter_state = s;
                if crate::walkway::walk_at(level, &*host, iter_pos).is_none() {
                    return false;
                }
                let above = [iter_pos[0], iter_pos[1] + 1, iter_pos[2]];
                if !level.block_state(&*host, above).is_some_and(|s| can_be_replaced(s, &host.block_states(), &*host)) {
                    return false;
                }
                positions.push(iter_pos);
            }
        }
        for base_pos in positions {
            let Some(base_state) = level.block_state(&*host, base_pos) else {
                continue;
            };
            let Some(other) = crate::walkway::walk_at(level, &*host, base_pos) else {
                continue;
            };
            let above = [base_pos[0], base_pos[1] + 1, base_pos[2]];
            let place = {
                let facts = host.block_states();
                state_for_slope(base_state, other, dir, other.slope, Side::Both, handrail_state, &facts)
            };
            let _ = level.destroy_block(host, above, true, None, None, false);
            let _ = level.set_block(host, above, place, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
        level.play_sound(host, "minecraft:block.wool.place", center([pos[0], pos[1] + 1, pos[2]]), mod_api::SoundSource::Blocks, 0.5, 1.0, None);
        crate::travel::award_handrail(player, host);
        return true;
    }

    // Place wide.
    for i in 0..MAX_ITER {
        let left_pos = blocks::offset_pos(central_pos, left_face, i);
        let Some(left_info) = crate::walkway::walk_at(level, &*host, left_pos) else {
            return false;
        };
        if connected_on_side(level, &*host, left_info, left_pos, left_face) {
            continue;
        }
        reference_state = level.block_state(&*host, left_pos).unwrap_or(reference_state);
        central_pos = left_pos;
        break;
    }
    let Some(central_be) = host.block_entity(level, central_pos) else {
        return false;
    };
    let central_data = central_be.data(&*host).unwrap_or_default();
    let Some(width) = handrail_width(host, level, &central_data, central_pos) else {
        return false;
    };
    let above = [central_pos[0], central_pos[1] + 1, central_pos[2]];
    if handrail_at_block(&*host, level, above) {
        return false;
    }

    let mut left_positions = vec![central_pos];
    for forward in [true, false] {
        let mut iter_state = reference_state;
        let mut iter_pos = central_pos;
        for _ in 0..MAX_ITER {
            let Some(next) = next_walk_segment(host, level, iter_state, iter_pos, forward) else {
                break;
            };
            iter_pos = next;
            let Some(s) = level.block_state(&*host, iter_pos) else {
                return false;
            };
            iter_state = s;
            if crate::walkway::walk_at(level, &*host, iter_pos).is_none() {
                return false;
            }
            let above = [iter_pos[0], iter_pos[1] + 1, iter_pos[2]];
            if !level.block_state(&*host, above).is_some_and(|s| can_be_replaced(s, &host.block_states(), &*host)) {
                return false;
            }
            left_positions.push(iter_pos);
        }
    }

    let offset = width - 1;
    let right_central = blocks::offset_pos(central_pos, left_face, -offset);
    if crate::walkway::walk_at(level, &*host, right_central).is_none() {
        return false;
    }
    for left_base in &left_positions {
        let right_above = blocks::offset_pos(*left_base, left_face, -offset);
        let right_above = [right_above[0], right_above[1] + 1, right_above[2]];
        let left_above = [left_base[0], left_base[1] + 1, left_base[2]];
        if !level.block_state(&*host, left_above).is_some_and(|s| can_be_replaced(s, &host.block_states(), &*host))
            || !level.block_state(&*host, right_above).is_some_and(|s| can_be_replaced(s, &host.block_states(), &*host))
        {
            return false;
        }
    }

    for left_base in left_positions {
        let Some(left_base_state) = level.block_state(&*host, left_base) else {
            continue;
        };
        let Some(other) = crate::walkway::walk_at(level, &*host, left_base) else {
            continue;
        };
        let left_above = [left_base[0], left_base[1] + 1, left_base[2]];
        let left_place = {
            let facts = host.block_states();
            state_for_slope(left_base_state, other, dir, other.slope, Side::Left, handrail_state, &facts)
        };
        let left_place = with_water(host, level, left_above, left_place);
        let _ = level.destroy_block(host, left_above, true, None, None, false);
        let _ = level.set_block(host, left_above, left_place, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        if let Some(be) = host.block_entity(level, left_above) {
            let mut data = be.data(&*host).unwrap_or_default();
            data.insert("Width".into(), Tag::Int(width));
            let _ = be.merge_data(host, data);
        }

        let right_base = blocks::offset_pos(left_base, left_face, -offset);
        let Some(right_base_state) = level.block_state(&*host, right_base) else {
            continue;
        };
        let right_above = [right_base[0], right_base[1] + 1, right_base[2]];
        let right_place = {
            let facts = host.block_states();
            state_for_slope(right_base_state, other, dir, other.slope, Side::Right, handrail_state, &facts)
        };
        let right_place = with_water(host, level, right_above, right_place);
        let _ = level.destroy_block(host, right_above, true, None, None, false);
        let _ = level.set_block(host, right_above, right_place, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        if let Some(be) = host.block_entity(level, right_above) {
            let mut data = be.data(&*host).unwrap_or_default();
            data.insert("Width".into(), Tag::Int(width));
            let _ = be.merge_data(host, data);
        }
    }
    level.play_sound(host, "minecraft:block.wool.place", center([pos[0], pos[1] + 1, pos[2]]), mod_api::SoundSource::Blocks, 0.5, 1.0, None);
    crate::travel::award_handrail(player, host);
    true
}

/// `ProperWaterloggedBlock.withWater`: a placement in water is waterlogged.
fn with_water(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], state: BlockState) -> BlockState {
    let water = level
        .fluid_state(&*host, pos)
        .is_some_and(|fluid| !fluid.is_empty());
    if water {
        blocks::with_property(state, &host.block_states(), "waterlogged", "true").unwrap_or(state)
    } else {
        state
    }
}

fn handrail_width(host: &mut dyn ServerHost, level: mod_api::LevelRef, central_data: &Compound, pos: [i32; 3]) -> Option<i32> {
    // The controller's width, as `WalkwayBlockEntity.walkwayWidth`.
    let _ = central_data;
    let dim = level.dimension();
    let controller = match host.block_entity(level, pos).and_then(|be| be.data(&*host)) {
        Some(data) => match data.get(&"Controller".into()) {
            Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
            _ => None,
        },
        None => None,
    };
    if let Some(controller) = controller {
        if let Some(w) = state::walkway(dim, controller, |s| s.width) {
            if w > 0 {
                return Some(w);
            }
        }
        if let Some(be) = host.block_entity(level, controller) {
            if let Some(data) = be.data(&*host) {
                if let Some(w) = blocks::int_tag(data.get(&"Width".into())) {
                    return Some(w);
                }
            }
        }
    }
    state::walkway(dim, pos, |s| s.width).filter(|w| *w > 0)
}

/// The walkway segment after `pos` in `forward`'s direction, as
/// `WalkwayBlock.nextSegmentPosition(state, pos, forward, true)`.
fn next_walk_segment(host: &dyn Host, _level: mod_api::LevelRef, state: BlockState, pos: [i32; 3], forward: bool) -> Option<[i32; 3]> {
    let facts = host.block_states();
    let info = crate::blocks::WalkInfo::read(state, &facts, host)?;
    info.next_segment_position(pos, forward, true)
}

/// `BlockState.canBeReplaced`.
pub fn can_be_replaced(state: BlockState, facts: &mod_api::BlockStates<'_>, host: &dyn Host) -> bool {
    let _ = (facts, host);
    // Air and fluids are replaceable; a claimed block is not.
    facts.is_air(state) == Some(true)
        || state
            .block()
            .id(host)
            .is_some_and(|id| id == "minecraft:water" || id == "minecraft:lava")
}

/// The handrail at `pos` of a level, with a `Host`.
pub fn handrail_info_at(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> Option<HandrailInfo> {
    let state = level.block_state(host, pos)?;
    let facts = host.block_states();
    HandrailInfo::read(state, &facts, host)
}

/// A handrail state with its `side` property changed.
pub fn with_side(state: BlockState, side: Side, facts: &dyn BlockMetadata) -> Option<BlockState> {
    blocks::with_property(state, facts, "side", side.name())
}

/// The default state of `minecraft:air`.
pub fn air_state(host: &dyn Host) -> Option<BlockState> {
    let facts = host.block_states();
    let key = facts.key("minecraft:air")?;
    facts.default_state(key).ok()
}

/// Whether a handrail block stands at `pos`.
pub fn handrail_at_block(host: &dyn Host, level: mod_api::LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|s| s.block().id(host).map(str::to_owned))
        .is_some_and(|id| HANDRAIL_BLOCKS.contains(&id.as_str()))
}

fn block_state_of(host: &dyn Host, id: &str) -> Option<BlockState> {
    let key = host.block_states().key(id)?;
    host.block_states().default_state(key).ok()
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5]
}


// ------------------------------------------------------------ interactions

/// The glass handrail a handrail converts to.
pub fn glass_of(id: &str) -> Option<&'static str> {
    Some(match id {
        blocks::METAL_WALKWAY_HANDRAIL | blocks::WOODEN_WALKWAY_HANDRAIL => {
            blocks::GLASS_WALKWAY_HANDRAIL
        }
        blocks::METAL_ESCALATOR_HANDRAIL | blocks::WOODEN_ESCALATOR_HANDRAIL => {
            blocks::GLASS_ESCALATOR_HANDRAIL
        }
        _ => return None,
    })
}

/// Whether a handrail block is the glass one.
pub fn is_glass(id: &str) -> bool {
    id == blocks::GLASS_WALKWAY_HANDRAIL || id == blocks::GLASS_ESCALATOR_HANDRAIL
}

/// `HandrailBlockEntity.setHandrailColor`.
pub fn set_handrail_color(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    color: Option<&str>,
) -> bool {
    let dim = level.dimension();
    let current = state::handrail(dim, pos, |s| s.color.clone()).flatten();
    if current.as_deref() == color {
        return false;
    }
    let Some(info) = handrail_info_at(&*host, level, pos) else {
        return false;
    };
    state::with_handrail(dim, pos, |s| s.color = color.map(str::to_owned));
    persist_handrail(host, level, pos);
    let left = blocks::counter_clockwise(info.facing);
    let mut offset = [0, 0, 0];
    if state::handrail(dim, pos, |s| s.width).unwrap_or(1) > 1 {
        let offset_dir = if info.side == Side::Left {
            left.opposite()
        } else {
            left
        };
        let width = state::handrail(dim, pos, |s| s.width).unwrap_or(1);
        offset = [offset_dir.normal()[0] * (width - 1), 0, offset_dir.normal()[2] * (width - 1)];
        let other = [pos[0] + offset[0], pos[1], pos[2] + offset[2]];
        state::with_handrail(dim, other, |s| s.color = color.map(str::to_owned));
        persist_handrail(host, level, other);
    }
    for forward in [true, false] {
        let mut iter_pos = pos;
        let mut iter_state = info;
        for _ in 0..1100 {
            let Some(next) = iter_state.next_segment_position(iter_pos, forward) else {
                break;
            };
            iter_pos = next;
            let Some(next_info) = handrail_info_at(&*host, level, iter_pos) else {
                break;
            };
            iter_state = next_info;
            state::with_handrail(dim, iter_pos, |s| s.color = color.map(str::to_owned));
            persist_handrail(host, level, iter_pos);
            if offset != [0, 0, 0] {
                let other = [iter_pos[0] + offset[0], iter_pos[1], iter_pos[2] + offset[2]];
                state::with_handrail(dim, other, |s| s.color = color.map(str::to_owned));
                persist_handrail(host, level, other);
            }
        }
    }
    true
}

/// Writes a handrail's live fields into its data and syncs it.
fn persist_handrail(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) {
    let dim = level.dimension();
    let Some(saved) = state::handrail(dim, pos, |s| s.clone()) else {
        return;
    };
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let Some(mut data) = be.data(&*host) else {
        return;
    };
    data.insert("Width".into(), Tag::Int(saved.width));
    match saved.color {
        Some(color) => {
            data.insert("Dye".into(), Tag::String(color.as_str().into()));
        }
        None => {
            data.remove(&"Dye".into());
        }
    }
    let _ = be.replace_data(host, data);
}

/// `AbstractHandrailBlock.convertToGlass`.
pub fn convert_to_glass(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) {
    const MAX_ITER: usize = 1100;
    let dim = level.dimension();
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let Some(info) = handrail_info_at(&*host, level, pos) else {
        return;
    };
    let id = state.block().id(&*host).map(str::to_owned);
    let Some(glass_id) = id.as_deref().and_then(glass_of) else {
        return;
    };
    let Some(glass_default) = block_state_of(&*host, glass_id) else {
        return;
    };
    let width = state::handrail(dim, pos, |s| s.width).unwrap_or(1);
    let color = state::handrail(dim, pos, |s| s.color.clone()).flatten();
    state::with_handrail(dim, pos, |s| s.propagate_break = false);
    if let Some(glass) = copy_properties(state, glass_default, &host.block_states()) {
        let _ = level.set_block(host, pos, glass, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    state::with_handrail(dim, pos, |s| s.width = width);

    let left = blocks::counter_clockwise(info.facing);
    let mut offset = [0, 0, 0];
    if width > 1 {
        let offset_dir = if info.side == Side::Left {
            left.opposite()
        } else {
            left
        };
        offset = [offset_dir.normal()[0] * (width - 1), 0, offset_dir.normal()[2] * (width - 1)];
        let other = [pos[0] + offset[0], pos[1], pos[2] + offset[2]];
        if let Some(other_state) = level.block_state(&*host, other) {
            state::with_handrail(dim, other, |s| s.propagate_break = false);
            if let Some(glass) = copy_properties(other_state, glass_default, &host.block_states()) {
                let _ = level.set_block(host, other, glass, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            state::with_handrail(dim, other, |s| s.width = width);
        }
    }
    for forward in [true, false] {
        let mut iter_pos = pos;
        let mut iter_state = info;
        for _ in 0..MAX_ITER {
            let Some(next) = iter_state.next_segment_position(iter_pos, forward) else {
                break;
            };
            iter_pos = next;
            let Some(next_info) = handrail_info_at(&*host, level, iter_pos) else {
                break;
            };
            iter_state = next_info;
            if let Some(current) = level.block_state(&*host, iter_pos) {
                state::with_handrail(dim, iter_pos, |s| s.propagate_break = false);
                if let Some(glass) = copy_properties(current, glass_default, &host.block_states()) {
                    let _ = level.set_block(host, iter_pos, glass, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                }
                state::with_handrail(dim, iter_pos, |s| s.width = width);
            }
            if width > 1 {
                let other = [iter_pos[0] + offset[0], iter_pos[1], iter_pos[2] + offset[2]];
                if let Some(other_state) = level.block_state(&*host, other) {
                    state::with_handrail(dim, other, |s| s.propagate_break = false);
                    if let Some(glass) = copy_properties(other_state, glass_default, &host.block_states()) {
                        let _ = level.set_block(host, other, glass, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                    }
                    state::with_handrail(dim, other, |s| s.width = width);
                }
            }
        }
    }
    state::with_handrail(dim, pos, |s| s.color = color);
}

/// `BlockHelper.copyProperties`: every property the target block has, taken from `from`.
fn copy_properties(from: BlockState, to: BlockState, facts: &dyn BlockMetadata) -> Option<BlockState> {
    let mut out = to;
    let from_values: Vec<(String, String)> = ["facing", "side", "part", "waterlogged"]
        .iter()
        .filter_map(|name| {
            from.property(facts, name)
                .ok()
                .flatten()
                .map(|v| ((*name).to_owned(), v.to_owned()))
        })
        .collect();
    for (name, value) in from_values {
        if let Some(next) = blocks::with_property(out, facts, &name, &value) {
            out = next;
        }
    }
    Some(out)
}

#[mod_api::sunrise_part]
impl BlockPart for HandrailPart {
    fn use_item_on(
        &self,
        mut host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let state = event.state;
        // Reads first, so the host borrow ends before any write.
        let (player, level, stack, is_dye, color, glass_item, already_glass) = {
            let h = match &host {
                HostSide::Server(h) => &**h as &dyn Host,
                HostSide::Client(h) => &**h as &dyn Host,
            };
            let Some(player) = h.player(click.player) else {
                return Some(InteractionResult::Pass);
            };
            let sneaking = player.entity().is_shift_key_down(h) == Some(true);
            if sneaking || player.may_build(h) != Some(true) {
                return Some(InteractionResult::Pass);
            }
            let Some(level) = h.level(click.dimension.key().id()) else {
                return Some(InteractionResult::Pass);
            };
            let Some(stack) = click.stack else {
                return Some(InteractionResult::Pass);
            };
            let block_id = h
                .block_states()
                .name(state.block())
                .ok()
                .map(str::to_owned);
            (
                player,
                level,
                stack.clone(),
                blocks::is_dye(stack, h),
                blocks::dye_color(stack, h),
                stack.item().id(h) == Some("minecraft:glass"),
                block_id.as_deref().is_some_and(is_glass),
            )
        };
        let has_water = match &mut host {
            HostSide::Server(server) => crate::walkway::has_water(&mut **server, player, click.hand),
            HostSide::Client(_) => false,
        };
        if is_dye || has_water {
            let HostSide::Server(server) = &mut host else {
                return Some(InteractionResult::Success);
            };
            return Some(if set_handrail_color(&mut **server, level, click.pos, color) {
                InteractionResult::Success
            } else {
                InteractionResult::Pass
            });
        }
        if glass_item && !already_glass {
            if let HostSide::Server(server) = &mut host {
                convert_to_glass(&mut **server, level, click.pos);
            }
            return Some(InteractionResult::Success);
        }
        let _ = stack;
        None
    }
}

// ---------------------------------------------------------------- removal

/// `AbstractHandrailBlock.onRemove`: the rest of the handrail run goes, and the other side of
/// a wide handrail with it.
pub fn on_handrail_removed(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3]) {
    let dim = level.dimension();
    let (width, propagate_break) = state::handrail(dim, pos, |s| (s.width, s.propagate_break))
        .unwrap_or((1, true));
    if !propagate_break {
        return;
    }
    let Some(info) = handrail_info_at(&*host, level, pos) else {
        return;
    };
    for forward in [true, false] {
        let Some(other) = info.next_segment_position(pos, forward) else {
            continue;
        };
        if handrail_info_at(&*host, level, other).is_none() {
            continue;
        }
        if let Some(air) = air_state(&*host) {
            let _ = level.set_block(host, other, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
        state::remove_handrail(dim, other);
    }
    if info.side != Side::Both && width > 1 {
        let check_dir = if info.side == Side::Left {
            blocks::clockwise(info.facing)
        } else {
            blocks::counter_clockwise(info.facing)
        };
        let other = blocks::offset_pos(pos, check_dir, width - 1);
        if let Some(air) = air_state(&*host) {
            let _ = level.set_block(host, other, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
        state::remove_handrail(dim, other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(escalator: bool, side: Side, part: Part) -> HandrailInfo {
        HandrailInfo {
            escalator,
            facing: Direction::East,
            side,
            part,
        }
    }

    #[test]
    fn handrail_slopes_follow_the_part() {
        assert_eq!(info(false, Side::Both, Part::Middle).slope(), Slope::Horizontal);
        assert_eq!(info(false, Side::Both, Part::Start).slope(), Slope::Terminal);
        assert_eq!(info(true, Side::Both, Part::Bottom).slope(), Slope::Bottom);
        assert_eq!(info(true, Side::Both, Part::Top).slope(), Slope::Top);
        assert_eq!(info(true, Side::Both, Part::Horizontal).slope(), Slope::Horizontal);
        assert_eq!(info(true, Side::Both, Part::End).slope(), Slope::Terminal);
    }

    #[test]
    fn handrail_segments_walk_the_escalator() {
        let middle = info(true, Side::Both, Part::Middle);
        assert_eq!(middle.next_segment_position([0, 64, 0], true), Some([1, 65, 0]));
        assert_eq!(middle.next_segment_position([0, 64, 0], false), Some([-1, 63, 0]));
        let top = info(true, Side::Both, Part::Top);
        assert_eq!(top.next_segment_position([0, 64, 0], false), Some([-1, 63, 0]));
        assert_eq!(top.next_segment_position([0, 64, 0], true), Some([1, 64, 0]));
        let end = info(true, Side::Both, Part::End);
        // An end stops the forward walk, a start the backwards one.
        assert_eq!(end.next_segment_position([0, 64, 0], true), None);
        assert_eq!(end.next_segment_position([0, 64, 0], false), Some([-1, 64, 0]));
        let start = info(true, Side::Both, Part::Start);
        assert_eq!(start.next_segment_position([0, 64, 0], false), None);
        assert_eq!(start.next_segment_position([0, 64, 0], true), Some([1, 64, 0]));
    }

    #[test]
    fn sides_flip() {
        assert_eq!(Side::Left.opposite(), Side::Right);
        assert_eq!(Side::Both.opposite(), Side::Both);
        assert_eq!(Side::parse("left"), Some(Side::Left));
        assert_eq!(Side::parse("wat"), None);
    }
}
