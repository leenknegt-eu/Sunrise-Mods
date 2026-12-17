//! The walkway floor blocks and their block entity: upstream's `AbstractWalkwayBlock`,
//! its subclasses (`NarrowWalkwayBlock`, `WideWalkwaySideBlock`, ...), `WalkwayBlockEntity`
//! and the chain helpers in `WalkwayBlock`.
//!
//! The blocks are content declarations (data/escalated/sunrise/block/); this file owns the
//! behaviour: building and tearing the chain, the kinetic part, entity transport and the
//! item/wrench interactions.

use crate::blocks::{self, Axis, Caps, Kind, Slope, WalkInfo};
use crate::chain::{self, InitOutcome, WalkWorld};
use crate::create_api;
use crate::movement::{self, Action, Transport, V3};
use crate::state::{self, Passenger, WalkwayState};
use mod_api::{
    Hand, PlayerRef,
    BlockEntityPart, BlockEntityTickEvent, BlockEntityUpdateTagEvent, BlockMetadata, BlockPart,
    BlockState, BlockUpdateFlags, Compound, Direction, Host, HostBlockStates, HostSide,
    InteractionResult, ItemStack, LevelHost, LevelRef, OnChunkUnloadedEvent,
    PreRemoveSideEffectsEvent, Registrar, ServerHost, Tag, UseItemOnEvent, UseWithoutItemEvent,
};
use std::sync::OnceLock;

/// The water fluid, for the water-cleaning interaction.
static WATER: OnceLock<mod_api::FluidKey> = OnceLock::new();
/// Slowness, applied to mobs riding a walkway (`MobEffects.MOVEMENT_SLOWDOWN`).
static SLOWNESS: OnceLock<mod_api::EffectKey> = OnceLock::new();

/// Every walkway floor block.
pub const FLOOR_BLOCKS: [&str; 14] = [
    blocks::METAL_WALKWAY_TERMINAL,
    blocks::METAL_NARROW_WALKWAY,
    blocks::METAL_WIDE_WALKWAY_SIDE,
    blocks::METAL_WIDE_WALKWAY_CENTER,
    blocks::METAL_NARROW_ESCALATOR,
    blocks::METAL_WIDE_ESCALATOR_SIDE,
    blocks::METAL_WIDE_ESCALATOR_CENTER,
    blocks::WOODEN_WALKWAY_TERMINAL,
    blocks::WOODEN_NARROW_WALKWAY,
    blocks::WOODEN_WIDE_WALKWAY_SIDE,
    blocks::WOODEN_WIDE_WALKWAY_CENTER,
    blocks::WOODEN_NARROW_ESCALATOR,
    blocks::WOODEN_WIDE_ESCALATOR_SIDE,
    blocks::WOODEN_WIDE_ESCALATOR_CENTER,
];

pub fn register(r: &mut dyn Registrar) {
    let _ = WATER.set(r.fluid_key("minecraft:water"));
    let _ = SLOWNESS.set(r.effect_key("minecraft:slowness"));
    let kind = r.block_entity_type("walkway").blocks(&FLOOR_BLOCKS).build();
    if let Err(e) = r.block_entity_part(&kind, WalkwayPart) {
        log::error!("the walkway block entity was refused: {e:?}");
    }
    for id in FLOOR_BLOCKS {
        let key = r.block_key(id);
        r.block_part(key, WalkwayPart);
    }
    #[cfg(not(test))]
    register_kinetic_parts(r, &kind);
}

/// The kinetic part of a walkway state: it turns on the across axis, and its shaft ends are
/// the faces `hasShaftTowards` accepts.
#[cfg(not(test))]
fn register_kinetic_parts(r: &mut dyn Registrar, kind: &mod_api::BlockEntityTypeKey) {
    use create::api::kinetics::{Cog, KineticPart, PartQuery, Rotation, register_part};

    fn rotation_axis(facing: Direction) -> Axis {
        blocks::axis_of(blocks::clockwise(facing))
    }

    fn kinetic_part(q: &PartQuery<'_>, kind: Kind) -> Option<KineticPart> {
        let prop = |name: &str| q.property(name);
        let facing = match prop("facing") {
            Some("north") => Direction::North,
            Some("east") => Direction::East,
            Some("south") => Direction::South,
            Some("west") => Direction::West,
            _ => return None,
        };
        let info = WalkInfo {
            kind,
            facing,
            slope: prop("slope").and_then(Slope::parse).unwrap_or(Slope::Horizontal),
            caps: prop("caps").and_then(Caps::parse).unwrap_or(Caps::NoShaft),
            left: prop("left") == Some("true"),
            shaft: prop("shaft") == Some("true"),
        };
        let axis = match rotation_axis(facing) {
            Axis::X => create::api::kinetics::Axis::X,
            Axis::Y => create::api::kinetics::Axis::Y,
            Axis::Z => create::api::kinetics::Axis::Z,
        };
        let mut part = KineticPart::shaft(axis);
        for face in Direction::ALL {
            part.shafts[face as usize] = info.has_shaft_towards(face);
        }
        for offset in chain_neighbours(info) {
            part = part.with_propagation(CHAIN_CHANNEL, offset, 1.0);
        }
        Some(part.with_cog(Cog::None).with_rotation(Rotation::Straight))
    }

    macro_rules! kinetic_parts {
        ($($name:ident => $kind:expr),* $(,)?) => {
            $(
                fn $name(q: &PartQuery<'_>) -> Option<KineticPart> {
                    kinetic_part(q, $kind)
                }
            )*
        };
    }

    kinetic_parts! {
        terminal_part => Kind::Terminal,
        narrow_part => Kind::Narrow,
        wide_side_part => Kind::WideSide,
        wide_center_part => Kind::WideCenter,
        narrow_escalator_part => Kind::NarrowEscalator,
        wide_escalator_side_part => Kind::WideEscalatorSide,
        wide_escalator_center_part => Kind::WideEscalatorCenter,
    }

    for id in FLOOR_BLOCKS {
        let part: create::api::kinetics::PartFn = match Kind::parse(id) {
            Some(Kind::Terminal) => terminal_part,
            Some(Kind::Narrow) => narrow_part,
            Some(Kind::WideSide) => wide_side_part,
            Some(Kind::WideCenter) => wide_center_part,
            Some(Kind::NarrowEscalator) => narrow_escalator_part,
            Some(Kind::WideEscalatorSide) => wide_escalator_side_part,
            Some(Kind::WideEscalatorCenter) => wide_escalator_center_part,
            None => continue,
        };
        if let Err(e) = register_part(r, id, kind, part) {
            log::error!("`{id}` was refused as a kinetic part: {e:?}");
        }
    }
}

/// The propagation channel joining the segments of one walkway chain (PR2b, #1039).
const CHAIN_CHANNEL: &str = "escalated:walkway_chain";

/// The offsets of the segments before and after this one along its chain, flat or diagonal,
/// each turning it 1:1 (`WalkwayBlockEntity.propagateRotationTo` returns 1 for a segment of the
/// same chain that is not joined through a shaft, and `canPropagateDiagonally` adds the diagonal
/// neighbours of escalator segments). The segment at the other end must name this one back, so
/// only segments of a chain join: an escalator slope reaches the flat segments and the terminals
/// that carry the driving shafts.
fn chain_neighbours(info: WalkInfo) -> [[i32; 3]; 2] {
    [true, false].map(|forward| {
        // Outside a terminal walk every segment has both positions; a zero offset is ignored.
        info.next_segment_position([0; 3], forward, false)
            .unwrap_or_default()
    })
}

#[cfg(test)]
#[test]
fn chain_neighbours_follow_slope_and_facing() {
    let mut info = WalkInfo {
        kind: Kind::NarrowEscalator,
        facing: Direction::East,
        slope: Slope::Middle,
        caps: Caps::NoShaft,
        left: false,
        shaft: false,
    };
    // An interior slope segment names both diagonal neighbours.
    assert_eq!(chain_neighbours(info), [[1, 1, 0], [-1, -1, 0]]);
    // The bottom of the slope joins the flat segment below it and the slope above.
    info.slope = Slope::Bottom;
    assert_eq!(chain_neighbours(info), [[1, 1, 0], [-1, 0, 0]]);
    // The top of the slope joins the flat segment above it and the slope below; offsets turn
    // with the facing.
    info.slope = Slope::Top;
    info.facing = Direction::South;
    assert_eq!(chain_neighbours(info), [[0, 0, 1], [0, -1, -1]]);
    info.slope = Slope::Horizontal;
    info.kind = Kind::Narrow;
    assert_eq!(chain_neighbours(info), [[0, 0, 1], [0, 0, -1]]);
    info.slope = Slope::Terminal;
    info.kind = Kind::Terminal;
    assert_eq!(chain_neighbours(info), [[0, 0, 1], [0, 0, -1]]);
}

#[cfg(test)]
#[test]
fn consecutive_chain_segments_name_each_other_back() {
    // A rising chain: flat, bottom, middle, top, flat, facing west (uphill to the west).
    let segment = |slope| WalkInfo {
        kind: Kind::NarrowEscalator,
        facing: Direction::West,
        slope,
        caps: Caps::NoShaft,
        left: false,
        shaft: false,
    };
    let chain = [
        ([0, 0, 0], segment(Slope::Horizontal)),
        ([-1, 0, 0], segment(Slope::Bottom)),
        ([-2, 1, 0], segment(Slope::Middle)),
        ([-3, 2, 0], segment(Slope::Top)),
        ([-4, 2, 0], segment(Slope::Horizontal)),
    ];
    for pair in chain.windows(2) {
        let [(low_pos, low), (high_pos, high)] = [pair[0], pair[1]];
        let forward = chain_neighbours(low)[0];
        let back = chain_neighbours(high)[1];
        assert_eq!(
            [0, 1, 2].map(|i| low_pos[i] + forward[i]),
            high_pos,
            "{low:?} names the next segment"
        );
        assert_eq!(back, forward.map(|v| -v), "{high:?} names {low:?} back");
    }
}

/// A `WalkWorld` over the live level.
pub struct LevelWalk<'a> {
    host: &'a dyn Host,
    level: LevelRef,
}

impl<'a> LevelWalk<'a> {
    pub fn new(host: &'a dyn Host, level: LevelRef) -> Self {
        Self { host, level }
    }
}

impl WalkWorld for LevelWalk<'_> {
    fn walk(&self, pos: [i32; 3]) -> Option<WalkInfo> {
        walk_at(self.level, self.host, pos)
    }

    fn is_loaded(&self, pos: [i32; 3]) -> bool {
        self.level.is_loaded(self.host, pos)
    }

    fn has_block_entity(&self, pos: [i32; 3]) -> bool {
        self.host.block_entity(self.level, pos).is_some()
    }
}

/// The walkway state at `pos` of a level, if it is one.
pub fn walk_at(level: LevelRef, host: &dyn Host, pos: [i32; 3]) -> Option<WalkInfo> {
    let state = level.block_state(host, pos)?;
    let facts = host.block_states();
    WalkInfo::read(state, &facts, host)
}

/// The walkway state at `pos` of a level host (no `Host` needed).
pub fn walk_at_level(level: &dyn LevelHost, pos: [i32; 3]) -> Option<WalkInfo> {
    let state = level.block_state(pos)?;
    let facts = level.block_states();
    let id = level.state_block(state)?;
    WalkInfo::read_with(state, &facts, id)
}

/// Reads a walkway's live state, loading it from NBT when the table has no entry yet.
fn ensure_walkway(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<mod_api::BlockEntityRef> {
    let handle = host.block_entity(level, pos)?;
    let dim = level.dimension();
    let present = state::walkway(dim, pos, |_| ()).is_some();
    if !present {
        let data = handle.data(host)?;
        state::set_walkway(dim, pos, state_from_nbt(&data, pos));
    }
    Some(handle)
}

/// Whether saved data should replace the live state: a state switch at the same position
/// keeps the runtime entry, a real chunk load restores it. A payload with our chain keys is
/// saved data; an empty or fresh one is not.
fn should_load(tag: &Compound, dim: mod_api::DimensionKey, pos: [i32; 3]) -> bool {
    let has_saved = tag.contains_key(&"Length".into()) || tag.contains_key(&"Controller".into());
    has_saved || state::walkway(dim, pos, |_| ()).is_none()
}

/// Upstream's saved fields of `WalkwayBlockEntity`.
pub fn state_from_nbt(tag: &Compound, pos: [i32; 3]) -> WalkwayState {
    let int = |k: &str| blocks::int_tag(tag.get(&k.into()));
    let controller = match tag.get(&"Controller".into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
        _ => None,
    };
    let width_reference = match tag.get(&"WidthReferencePos".into()) {
        Some(Tag::IntArray(v)) if v.len() == 3 => [v[0], v[1], v[2]],
        _ => pos,
    };
    WalkwayState {
        controller,
        length: int("Length").unwrap_or(0),
        width: int("Width").unwrap_or(1),
        visual_progress: blocks::float_tag(tag.get(&"VisualProgress".into())).unwrap_or(0.0),
        color: blocks::string_tag(tag.get(&"Dye".into())),
        width_reference,
        update_count: 0,
        passengers: Default::default(),
    }
}

/// Writes the live state's saved fields into a tag, as upstream's `write`.
pub fn write_state(tag: &mut Compound, s: &WalkwayState, is_controller: bool) {
    if let Some(controller) = s.controller {
        tag.insert(
            "Controller".into(),
            Tag::IntArray(vec![controller[0], controller[1], controller[2]]),
        );
    }
    tag.insert("IsController".into(), Tag::Byte(i8::from(is_controller)));
    tag.insert("Length".into(), Tag::Int(s.length));
    if is_controller {
        tag.insert(
            "VisualProgress".into(),
            Tag::Float(s.visual_progress.to_bits()),
        );
        tag.insert("Width".into(), Tag::Int(s.width));
        tag.insert(
            "WidthReferencePos".into(),
            Tag::IntArray(vec![
                s.width_reference[0],
                s.width_reference[1],
                s.width_reference[2],
            ]),
        );
    }
    if let Some(color) = &s.color {
        tag.insert("Dye".into(), Tag::String(color.as_str().into()));
    }
}

pub struct WalkwayPart;

#[mod_api::sunrise_part]
impl BlockEntityPart for WalkwayPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, level, state)) = event
            .subject
            .with_view(|v| (v.position(), v.level(), v.state()))
        else {
            return;
        };
        let host = event.subject.host();
        if ensure_walkway(&*host, level, pos).is_none() {
            return;
        }
        let dim = level.dimension();
        let facts = host.block_states();
        let Some(_info) = WalkInfo::read(state, &facts, &*host) else {
            return;
        };

        // WalkwayBlockEntity.tick: build the chain the first time.
        let length = state::walkway(dim, pos, |s| s.length).unwrap_or(0);
        if length == 0 {
            let world = LevelWalk {
                host: &*host,
                level,
            };
            match chain::init_walkway(&world, pos) {
                InitOutcome::Nothing | InitOutcome::Wait => {}
                InitOutcome::Destroy(destroy) => {
                    let _ = level.destroy_block(&mut *host, destroy, true, None, None, false);
                    return;
                }
                InitOutcome::Init { controller, chain } => {
                    let len = chain.len() as i32;
                    for p in chain {
                        state::with_walkway(dim, p, |s| {
                            s.controller = Some(controller);
                            s.length = len;
                        });
                        if p != pos && let Some(be) = host.block_entity(level, p) {
                            let mut data = Compound::new();
                            data.insert(
                                "Controller".into(),
                                Tag::IntArray(vec![controller[0], controller[1], controller[2]]),
                            );
                            data.insert("Length".into(), Tag::Int(len));
                            let _ = be.merge_data(&mut *host, data);
                        }
                    }
                }
            }
        }

        let is_controller = state::walkway(dim, pos, |s| s.controller == Some(pos)).unwrap_or(false);
        let speed = create_api::speed(&*host, level, pos).unwrap_or(0.0);
        if !is_controller {
            return;
        }
        let movement_speed = movement::walkway_movement_speed(speed);
        // The counter branch that reaches zero does not update neighbours until the next
        // tick, when it takes the `<= 0` branch, as upstream's `else` does.
        let did_update = state::with_walkway(dim, pos, |s| {
            let (count, visual, did_update) =
                advance_update_counter(s.update_count, s.visual_progress, movement_speed);
            s.update_count = count;
            s.visual_progress = visual;
            did_update
        });
        if did_update {
            update_neighbours(&mut *host, level, pos);
        }

        if speed == 0.0 {
            return;
        }
        let game_time = level.game_time(&*host).unwrap_or(0);
        if game_time % 40 == 0 {
            if let Some(be) = host.block_entity(level, pos) {
                let _ = be.sync(&mut *host);
            }
        }
        move_passengers(&mut *host, level, pos, speed);
    }

    fn block_entity_on_load(&self, event: &mut mod_api::BlockEntityOnLoadEvent<'_>) {
        let mod_api::BlockEntitySideScope::Server(scope) = &mut event.subject else {
            return;
        };
        let Some((pos, level, data)) =
            scope.with_view(|v| (v.position(), v.level(), v.nbt().clone()))
        else {
            return;
        };
        if should_load(&data, level.dimension(), pos) {
            state::set_walkway(level.dimension(), pos, state_from_nbt(&data, pos));
        }
    }

    fn block_entity_save_additional(
        &self,
        _level: &dyn LevelHost,
        event: &mut mod_api::BlockEntitySaveAdditionalEvent<'_>,
    ) {
        let dim = event.level.dimension();
        let saved = state::walkway(dim, event.pos, |s| {
            (s.clone(), s.controller == Some(event.pos))
        });
        if let Some((saved, is_controller)) = saved {
            write_state(event.tag, &saved, is_controller);
        }
    }

    fn block_entity_load_additional(
        &self,
        event: &mut mod_api::BlockEntityLoadAdditionalEvent<'_>,
    ) {
        let Some((pos, level)) = event.subject.with_view(|v| (v.position(), v.level())) else {
            return;
        };
        if should_load(event.tag, level.dimension(), pos) {
            state::set_walkway(level.dimension(), pos, state_from_nbt(event.tag, pos));
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(create_api::synced_keys(event.entity.nbt()))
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
        state::remove_walkway(level.dimension(), event.pos);
    }
}

/// One tick of `WalkwayBlockEntity.tick`'s update counter: `(new count, new visual
/// progress, whether this tick runs updateNeighbors)`.
///
/// The countdown branch only decrements: a counter that reaches 0 runs the neighbour update
/// on the next tick, from the `<= 0` branch.
pub fn advance_update_counter(
    update_count: i32,
    visual_progress: f32,
    movement_speed: f32,
) -> (i32, f32, bool) {
    if update_count <= 0 {
        let mut visual = visual_progress + movement_speed;
        if visual.abs() > 0.5 {
            visual = visual.signum() * (visual.abs() % 0.5);
        }
        (0, visual, true)
    } else {
        ((update_count - 1).max(0), visual_progress, false)
    }
}

/// `WalkwayBlockEntity.updateNeighbors`.
fn update_neighbours(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let dim = level.dimension();
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let facts = host.block_states();
    let Some(info) = WalkInfo::read(state, &facts, &*host) else {
        return;
    };
    let width = state::walkway(dim, pos, |s| s.width).unwrap_or(1);
    let reference = state::walkway(dim, pos, |s| s.width_reference).unwrap_or(pos);
    let left = blocks::counter_clockwise(info.facing);
    let limit = width + 2;
    let mut iterated: Vec<[i32; 3]> = vec![pos];
    let mut second_pass: Vec<[i32; 3]> = Vec::new();
    for dir in [left, left.opposite()] {
        for i in 0..limit {
            let current = blocks::offset_pos(pos, dir, i);
            let Some(other) = walk_at(level, &*host, current) else {
                break;
            };
            if i > 0 {
                if host.block_entity(level, current).is_none() {
                    break;
                }
                if !iterated.contains(&current) {
                    iterated.push(current);
                }
                second_pass.push(current);
            }
            if !connected_on_side(level, &*host, other, current, dir) {
                break;
            }
        }
    }
    let width = iterated.len() as i32;
    let reference = if iterated.contains(&reference) {
        reference
    } else {
        pos
    };
    state::with_walkway(dim, pos, |s| {
        s.width = width;
        s.width_reference = reference;
    });
    let progress = state::walkway(dim, pos, |s| s.visual_progress).unwrap_or(0.0);
    for other in second_pass {
        state::with_walkway(dim, other, |s| {
            s.visual_progress = progress;
            s.width = width;
            s.width_reference = reference;
            s.update_count = 1;
        });
    }
}

/// `WalkwayBlock.connectedToWalkwayOnSide`, over a live state.
pub fn connected_on_side(
    level: LevelRef,
    host: &dyn Host,
    info: WalkInfo,
    pos: [i32; 3],
    face: Direction,
) -> bool {
    match info.kind {
        Kind::Terminal => {
            if face == info.facing {
                true
            } else if face == info.facing.opposite() {
                false
            } else {
                let other_pos = blocks::offset_pos(pos, info.facing, 1);
                match walk_at(level, host, other_pos) {
                    Some(other) if other.kind != Kind::Terminal => {
                        connected_on_side(level, host, other, other_pos, face)
                    }
                    _ => false,
                }
            }
        }
        Kind::WideSide | Kind::WideEscalatorSide => {
            if blocks::axis_of(face) == blocks::axis_of(info.facing) {
                true
            } else {
                let open = if info.left {
                    blocks::clockwise(info.facing)
                } else {
                    blocks::counter_clockwise(info.facing)
                };
                face == open
            }
        }
        Kind::WideCenter | Kind::WideEscalatorCenter => blocks::axis_of(face).is_horizontal(),
        _ => blocks::axis_of(face) == blocks::axis_of(info.facing),
    }
}

/// `WalkwayBlockEntity.tick`'s passenger loop.
fn move_passengers(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], speed: f32) {
    let dim = level.dimension();
    let passengers = state::with_walkway(dim, pos, |s| std::mem::take(&mut s.passengers));
    if passengers.is_empty() {
        return;
    }
    let mut survivors: Vec<(u32, Passenger)> = Vec::new();
    for (id, mut passenger) in passengers {
        let Some(entity) = host.entity(id) else {
            continue;
        };
        let alive = entity.is_alive(&*host).unwrap_or(false);
        let player = host.living(entity).and_then(|living| living.player(&*host));
        let can = alive && player.is_none_or(|p| p.entity().is_shift_key_down(&*host) != Some(true));
        let mut left = passenger.ticks_since_last_collision > 3;
        let slope = passenger.last_collided_walk.slope;
        if left && slope != Slope::Terminal && slope != Slope::Horizontal {
            let be_there = host.block_entity(level, passenger.last_collided_pos).is_some();
            if be_there {
                if let Some(bounds) = entity.bounding_box(&*host) {
                    let p = passenger.last_collided_pos.map(f64::from);
                    let min = [p[0], p[1] - 0.5, p[2]];
                    let max = [p[0] + 1.0, p[1] + 1.5, p[2] + 1.0];
                    if overlaps(bounds, min, max) {
                        passenger.refresh(
                            passenger.last_collided_pos,
                            passenger.last_collided_state,
                            passenger.last_collided_walk,
                        );
                        left = false;
                    }
                }
            }
        }
        if !can || left {
            if let Some(player) = player {
                crate::travel::stop_tracking(player);
            }
            continue;
        }

        if player.is_none() {
            if let (Some(living), Some(effect)) = (host.living(entity), SLOWNESS.get()) {
                let slowness = mod_api::ActiveEffect::new(*effect, 10, 1, false, false, false);
                living.add_effect(&mut *host, &slowness);
            }
        }
        passenger.tick();
        let position = entity.position(&*host).map(V3::of).unwrap_or_default();
        let rotation = entity.rotation(&*host).unwrap_or([0.0, 0.0]);
        let delta = entity.delta_movement(&*host).map(V3::of).unwrap_or_default();
        let living = host.living(entity);
        let step_height = if player.is_none() {
            living.and_then(|l| l.attribute_base(&*host, "minecraft:step_height"))
        } else {
            None
        };
        let (zza, xxa) = match player {
            Some(player) => crate::input::movement_of(player.uuid()),
            None => (0.0, 0.0),
        };
        let transport = Transport {
            block_pos: passenger.last_collided_pos,
            entity_pos: position,
            facing: passenger.last_collided_walk.facing,
            slope: passenger.last_collided_walk.slope,
            speed,
            moves_entities: passenger.last_collided_walk.moves_entities(),
            is_player: player.is_some(),
            is_living: living.is_some(),
            y_rot: rotation[0],
            zza,
            xxa,
            delta,
            past_ending_slope: past_ending_slope(
                &*host,
                level,
                entity,
                passenger.last_collided_pos,
                passenger.last_collided_walk.slope,
                position.y,
            ),
            step_height,
        };
        let outcome = {
            let read: &dyn Host = &*host;
            movement::transport(&transport, |movement| blocked_scan(read, level, entity, movement))
        };
        if let Some(outcome) = outcome {
            if outcome.blocked {
                passenger.ticks_since_last_collision -= 1;
            }
            // `Entity.maxUpStep`: a living non-player steps as 1.0 while it rides, then
            // gets its own step height back.
            if outcome.restore_step.is_some()
                && let Some(living) = living
            {
                let _ = living.set_attribute_base(&mut *host, "minecraft:step_height", 1.0);
            }
            for action in outcome.actions {
                match action {
                    Action::Move(delta) => {
                        let _ = entity.move_by(
                            &mut *host,
                            delta.to_array(),
                            mod_api::MoveCause::SelfMovement,
                        );
                    }
                    Action::SetDelta(v) => {
                        let _ = entity.set_delta_movement(&mut *host, v.to_array());
                    }
                    Action::SetPos(v) => {
                        let _ = entity.set_pos(&mut *host, v.to_array());
                    }
                    Action::SetOnGround(b) => {
                        let _ = entity.set_on_ground(&mut *host, b);
                    }
                    Action::ResetFall => {
                        let _ = entity.reset_fall_distance(&mut *host);
                    }
                    Action::SyncVelocity => {
                        let _ = entity.sync_velocity(&mut *host);
                    }
                }
            }
            if let Some(step) = outcome.restore_step
                && let Some(living) = living
            {
                let _ = living.set_attribute_base(&mut *host, "minecraft:step_height", step);
            }
            // The blocked path returns before upstream tracks the player.
            if !outcome.blocked && let Some(player) = player {
                let block_pos = entity
                    .block_position(&*host)
                    .unwrap_or(passenger.last_collided_pos);
                let dim = level
                    .dimension()
                    .id(&*host)
                    .unwrap_or("minecraft:overworld")
                    .to_owned();
                crate::travel::track_player_on_walkway(player, block_pos, &dim, 300);
            }
        }
        // A move can re-add the passenger through entity_inside; keep that fresh entry.
        let readded = state::walkway(dim, pos, |s| s.passengers.contains_key(&id)).unwrap_or(false);
        if !readded {
            survivors.push((id, passenger));
        }
    }
    state::with_walkway(dim, pos, |s| {
        for (id, passenger) in survivors {
            s.passengers.entry(id).or_insert(passenger);
        }
    });
}

/// Upstream's `movedPastEndingSlope`: the entity is on a slope and a walkway is at its
/// position or just below it.
fn past_ending_slope(
    host: &dyn Host,
    level: LevelRef,
    entity: mod_api::EntityRef,
    block_pos: [i32; 3],
    slope: Slope,
    entity_y: f64,
) -> bool {
    let top = 15.5 / 16.0;
    let rel = entity_y - f64::from(block_pos[1]);
    let on_slope = slope == Slope::Middle
        || slope == Slope::Top && rel < top
        || slope == Slope::Bottom && rel > top;
    if !on_slope {
        return false;
    }
    let Some(at) = entity.block_position(host) else {
        return false;
    };
    walk_at(level, host, at).is_some()
        || walk_at(level, host, [at[0], at[1] - 1, at[2]]).is_some()
}

fn overlaps(bounds: [[f64; 3]; 2], min: [f64; 3], max: [f64; 3]) -> bool {
    (0..3).all(|axis| bounds[0][axis] < max[axis] && bounds[1][axis] > min[axis])
}

/// The box the blocking scan asks for: the entity's box moved along `check` and shrunk by it
/// (`AABB.inflate` with the negated extents). `None` when the box is empty, as an AABB with a
/// minimum past its maximum intersects nothing.
pub fn scan_bounds(bounds: [[f64; 3]; 2], check: V3) -> Option<[[f64; 3]; 2]> {
    let moved_min = [
        bounds[0][0] + check.x,
        bounds[0][1] + check.y,
        bounds[0][2] + check.z,
    ];
    let moved_max = [
        bounds[1][0] + check.x,
        bounds[1][1] + check.y,
        bounds[1][2] + check.z,
    ];
    let min = [
        moved_min[0] + check.x.abs(),
        moved_min[1] + check.y.abs(),
        moved_min[2] + check.z.abs(),
    ];
    let max = [
        moved_max[0] - check.x.abs(),
        moved_max[1] - check.y.abs(),
        moved_max[2] - check.z.abs(),
    ];
    (0..3).all(|axis| min[axis] < max[axis]).then_some([min, max])
}

/// Upstream's entity-collision scan: entities in the entity's box moved along the final
/// `movement` and shrunk by it.
fn blocked_scan(host: &dyn Host, level: LevelRef, entity: mod_api::EntityRef, movement: V3) -> bool {
    let Some(bounds) = entity.bounding_box(host) else {
        return false;
    };
    let check = movement.normalize().scale(0.5);
    let Some([min, max]) = scan_bounds(bounds, check) else {
        return false;
    };
    let mut blocked = false;
    let _ = level.visit_entities_in(host, min, max, &mut |other| {
        if other != entity && !ignored_obstacle(host, entity.id(), other) {
            blocked = true;
            return std::ops::ControlFlow::Break(());
        }
        std::ops::ControlFlow::Continue(())
    });
    blocked
}

/// Entity kinds of vanilla's `HangingEntity` subclasses.
const HANGING_ENTITIES: [&str; 4] = [
    "minecraft:painting",
    "minecraft:item_frame",
    "minecraft:glow_item_frame",
    "minecraft:leash_knot",
];

/// Upstream's `shouldIgnoreBlocking` for a candidate entity.
fn ignored_obstacle(host: &dyn Host, me: u32, other: mod_api::EntityRef) -> bool {
    let hanging = other
        .kind(host)
        .and_then(|kind| kind.id(host).map(|name| name.as_str().to_owned()))
        .is_some_and(|id| HANGING_ENTITIES.contains(&id.as_str()));
    let piston_ignored = other.piston_push_reaction(host).ok().flatten()
        == Some(mod_api::PushReaction::IgnoreEntity);
    movement::should_ignore_blocking(me, other.id(), hanging, piston_ignored, |id| {
        host.entity(id)
            .and_then(|e| e.vehicle(host))
            .map(|vehicle| vec![vehicle.id()])
            .unwrap_or_default()
    })
}

/// Registers `id` as a passenger of the chain's controller.
fn add_passenger(level: &dyn LevelHost, pos: [i32; 3], entity: u32, state: BlockState, info: WalkInfo) {
    let Some(dim) = level.dimension() else {
        return;
    };
    let controller = state::walkway(dim, pos, |s| s.controller).flatten().or_else(|| {
        let be = level.block_entity(pos)?;
        let data = level.block_entity_data(be)?;
        match data.get(&"Controller".into()) {
            Some(Tag::IntArray(v)) if v.len() == 3 => Some([v[0], v[1], v[2]]),
            _ => None,
        }
    });
    let Some(controller) = controller else {
        return;
    };
    state::with_walkway(dim, controller, |s| {
        if let Some(existing) = s.passengers.get_mut(&entity) {
            if existing.ticks_since_last_collision != 0 || pos == existing.last_collided_pos {
                existing.refresh(pos, state, info);
            }
        } else {
            s.passengers.insert(entity, Passenger::new(pos, state, info));
        }
    });
}



// ------------------------------------------------------------- merging

/// `WalkwayBlock.transformFromMerge` for every walkway kind: the state this block
/// becomes when the walkway is widened (`remove` false) or narrowed (`remove` true).
#[allow(clippy::too_many_arguments)]
pub fn transform_from_merge(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    info: WalkInfo,
    left: bool,
    shaft: bool,
    remove: bool,
    replace: bool,
) -> Option<BlockState> {
    let facts = host.block_states();
    let block_id = state.block().id(host)?;
    let set = blocks::WalkwaySet::of(block_id)?;
    let set_prop = |state: BlockState, name: &str, value: &str| {
        blocks::with_property(state, &facts, name, value).unwrap_or(state)
    };
    let facing_name = crate::handrail::direction_name(info.facing);
    match info.kind {
        Kind::Narrow => {
            if remove {
                return Some(state);
            }
            let mut caps = if shaft { Caps::None } else { Caps::NoShaft };
            if shaft && (info.caps.has_right() && left || info.caps.has_left() && !left) {
                caps = Caps::Both;
            }
            Some(wide_block(set, host, level, pos, facing_name, caps, !left, None).unwrap_or(state))
        }
        Kind::NarrowEscalator => {
            if remove {
                return Some(state);
            }
            Some(wide_block(set, host, level, pos, facing_name, Caps::NoShaft, !left, Some(info.slope)).unwrap_or(state))
        }
        Kind::WideSide => {
            let mut caps = info.caps;
            if shaft && caps == Caps::NoShaft {
                caps = Caps::None;
            } else if !shaft {
                caps = Caps::NoShaft;
            }
            let state = set_prop(state, "caps", caps.name());
            let src_left = info.left;
            if remove {
                if src_left == left {
                    return Some(state);
                }
                Some(narrow_block(set, host, level, pos, facing_name, caps, None).unwrap_or(state))
            } else {
                if src_left != left {
                    return Some(state);
                }
                Some(wide_center(set, host, level, pos, facing_name, shaft, None).unwrap_or(state))
            }
        }
        Kind::WideCenter => {
            if remove {
                Some(wide_side(set, host, level, pos, facing_name, left, if shaft { Caps::None } else { Caps::NoShaft }, None).unwrap_or(state))
            } else {
                Some(set_prop(state, "shaft", if shaft { "true" } else { "false" }))
            }
        }
        Kind::WideEscalatorSide => {
            let src_left = info.left;
            if remove {
                if src_left == left {
                    return Some(state);
                }
                Some(narrow_escalator(set, host, level, pos, facing_name, info.slope).unwrap_or(state))
            } else {
                if src_left != left {
                    return Some(state);
                }
                Some(wide_escalator_center(set, host, level, pos, facing_name, info.slope).unwrap_or(state))
            }
        }
        Kind::WideEscalatorCenter => {
            if remove {
                Some(wide_escalator_side(set, host, level, pos, facing_name, left, info.slope).unwrap_or(state))
            } else {
                Some(state)
            }
        }
        Kind::Terminal => {
            if remove {
                return Some(state);
            }
            let mut caps = info.caps;
            if replace {
                if left && caps.has_right() {
                    caps = caps.toggle_right();
                } else if !left && caps.has_left() {
                    caps = caps.toggle_left();
                }
            } else if left && caps.has_right() {
                caps = caps.toggle_right();
            } else if !left && caps.has_left() {
                caps = caps.toggle_left();
            }
            Some(set_prop(state, "caps", caps.name()))
        }
    }
}

fn default_of(host: &dyn Host, id: &str) -> Option<BlockState> {
    let facts = host.block_states();
    let key = facts.key(id)?;
    facts.default_state(key).ok()
}

fn with_facing(state: BlockState, facts: &dyn mod_api::BlockMetadata, facing: &str) -> BlockState {
    blocks::with_property(state, facts, "facing", facing).unwrap_or(state)
}

fn wide_block(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    caps: Caps,
    left: bool,
    slope: Option<Slope>,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut state = default_of(host, set.wide_side)?;
    state = with_facing(state, &facts, facing);
    state = blocks::with_property(state, &facts, "caps", caps.name()).unwrap_or(state);
    state = blocks::with_property(state, &facts, "left", if left { "true" } else { "false" }).unwrap_or(state);
    if let Some(slope) = slope {
        state = blocks::with_property(state, &facts, "slope", slope_name(slope)).unwrap_or(state);
    }
    Some(state)
}

fn narrow_block(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    caps: Caps,
    slope: Option<Slope>,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut state = default_of(host, set.narrow)?;
    state = with_facing(state, &facts, facing);
    state = blocks::with_property(state, &facts, "caps", caps.name()).unwrap_or(state);
    if let Some(slope) = slope {
        state = blocks::with_property(state, &facts, "slope", slope_name(slope)).unwrap_or(state);
    }
    Some(state)
}

fn wide_center(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    shaft: bool,
    slope: Option<Slope>,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut state = default_of(host, set.wide_center)?;
    state = with_facing(state, &facts, facing);
    state = blocks::with_property(state, &facts, "shaft", if shaft { "true" } else { "false" }).unwrap_or(state);
    if let Some(slope) = slope {
        state = blocks::with_property(state, &facts, "slope", slope_name(slope)).unwrap_or(state);
    }
    Some(state)
}

fn wide_side(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    left: bool,
    caps: Caps,
    slope: Option<Slope>,
) -> Option<BlockState> {
    wide_block(set, host, _level, _pos, facing, caps, left, slope)
}

fn narrow_escalator(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    slope: Slope,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut state = default_of(host, set.narrow)?;
    state = with_facing(state, &facts, facing);
    state = blocks::with_property(state, &facts, "slope", slope_name(slope)).unwrap_or(state);
    Some(state)
}

fn wide_escalator_center(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    slope: Slope,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut state = default_of(host, set.wide_center)?;
    state = with_facing(state, &facts, facing);
    state = blocks::with_property(state, &facts, "slope", slope_name(slope)).unwrap_or(state);
    Some(state)
}

fn wide_escalator_side(
    set: blocks::WalkwaySet,
    host: &dyn Host,
    _level: LevelRef,
    _pos: [i32; 3],
    facing: &str,
    left: bool,
    slope: Slope,
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut state = default_of(host, set.wide_side)?;
    state = with_facing(state, &facts, facing);
    state = blocks::with_property(state, &facts, "left", if left { "true" } else { "false" }).unwrap_or(state);
    state = blocks::with_property(state, &facts, "slope", slope_name(slope)).unwrap_or(state);
    Some(state)
}

pub fn slope_name(slope: Slope) -> &'static str {
    match slope {
        Slope::Horizontal => "horizontal",
        Slope::Bottom => "bottom",
        Slope::Middle => "middle",
        Slope::Top => "top",
        Slope::Terminal => "terminal",
    }
}

/// `WalkwayBlockEntity.getAllBlocks`: the chain from the controller, or empty.
pub fn all_blocks(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Vec<[i32; 3]> {
    let dim = level.dimension();
    let controller = state::walkway(dim, pos, |s| s.controller).flatten();
    let length = state::walkway(dim, pos, |s| s.length).unwrap_or(0);
    let Some(controller) = controller else {
        return Vec::new();
    };
    let mut list = Vec::new();
    let mut current = controller;
    let mut terminal = false;
    for _ in 0..length {
        list.push(current);
        let Some(info) = walk_at(level, host, current) else {
            return Vec::new();
        };
        let Some(next) = info.next_segment_position(current, !terminal, terminal) else {
            break;
        };
        terminal = true;
        current = next;
    }
    list
}

/// `WalkwayBlockEntity.widthReferencePos`, from the live table.
pub fn width_reference(level: LevelRef, pos: [i32; 3]) -> [i32; 3] {
    state::walkway(level.dimension(), pos, |s| s.width_reference).unwrap_or(pos)
}

// -------------------------------------------------------------- interactions

/// `WalkwayHelper.hasWater`: the held item holds water.
pub fn has_water(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    let place = mod_api::ItemPlace::PlayerHand {
        player: player.uuid(),
        hand,
    };
    let Some(stack) = mod_api::fluid_util::first_stack_contained(host, &place) else {
        return false;
    };
    let Some(key) = stack.key() else {
        return false;
    };
    let Some(water) = WATER.get() else {
        return false;
    };
    key.is_same(&host.block_states(), *water)
}

/// The host of either side, for reads.
fn host_of<'a>(side: &'a HostSide<'_>) -> &'a dyn Host {
    match side {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

/// Changes one property of the block at `pos` in place, keeping its block entity.
fn set_property(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    key: &str,
    value: &str,
) -> bool {
    level
        .set_block_property(
            host,
            pos,
            key,
            value,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        )
        .unwrap_or(false)
}

/// `AllSoundEvents.WRENCH_REMOVE.playOnServer`.
fn wrench_remove_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let pitch = level
        .with_random(&mut *host, |r| r.next_float())
        .unwrap_or(0.5)
        * 0.5
        + 0.5;
    for name in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        level.play_sound(
            host,
            name,
            center(pos),
            mod_api::SoundSource::Blocks,
            0.25,
            0.75 * pitch,
            None,
        );
    }
}

/// `playEncaseSound` of a metal or wooden block: its sound type's place sound.
fn encase_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], metal: bool) {
    let sound = if metal {
        "minecraft:block.netherite_block.place"
    } else {
        "minecraft:block.wood.place"
    };
    level.play_sound(
        host,
        sound,
        center(pos),
        mod_api::SoundSource::Blocks,
        1.0,
        0.8,
        None,
    );
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// Whether the walkway block at `pos` is metal (for its sound), by its set.
fn is_metal(host: &dyn Host, state: BlockState) -> bool {
    state
        .block()
        .id(host)
        .is_some_and(|id| id.starts_with("escalated:metal_"))
}

/// Gives `stack` to the player, dropping what does not fit.
fn give(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: mod_api::PlayerRef, stack: ItemStack) {
    match player.give_stack(host, stack) {
        Ok(Some(left)) => {
            let _ = level.pop_resource(host, pos, left);
        }
        _ => {}
    }
}

/// The item `create:shaft`, when the game has it.
pub fn shaft_stack(host: &dyn Host) -> Option<ItemStack> {
    let id = mod_api::Identifier::parse("create:shaft").ok()?;
    let item = host.item_key(&id)?;
    ItemStack::new(item, 1)
}

/// `IWrenchable.onSneakWrenched`'s default: drops go to the inventory, the block is removed.
fn sneak_wrench_pickup(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: mod_api::PlayerRef,
    stack: &ItemStack,
) {
    if player.is_creative(&*host) != Some(true) {
        if let Ok(Some(drops)) =
            level.block_drops(host, pos, Some(stack), Some(player.entity()))
        {
            for drop in drops {
                give(host, level, pos, player, drop);
            }
        }
    }
    let _ = level.destroy_block(host, pos, false, Some(stack), Some(player.entity()), false);
    wrench_remove_sound(host, level, pos);
}

/// `NarrowWalkwayBlock.onWrenched` and friends.
fn wrench_walkway(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    info: WalkInfo,
    clicked: Direction,
    sneaking: bool,
    stack: &ItemStack,
    player: mod_api::PlayerRef,
) -> InteractionResult {
    let metal = is_metal(&*host, state);
    if sneaking {
        // `onSneakWrenched` of the block, else the default pickup.
        let shaft_removed = match info.kind {
            Kind::Narrow | Kind::WideSide if info.caps != Caps::NoShaft => {
                let key = if info.kind == Kind::Narrow { "caps" } else { "caps" };
                set_property(host, level, pos, key, "no_shaft")
            }
            Kind::WideCenter if info.shaft => set_property(host, level, pos, "shaft", "false"),
            _ => false,
        };
        if shaft_removed {
            if let Some(shaft) = shaft_stack(&*host) {
                give(host, level, pos, player, shaft);
            }
            wrench_remove_sound(host, level, pos);
            return InteractionResult::Success;
        }
        sneak_wrench_pickup(host, level, pos, player, stack);
        return InteractionResult::Success;
    }
    let mut caps = info.caps;
    let changed = match info.kind {
        Kind::Narrow => {
            if caps == Caps::NoShaft {
                return InteractionResult::Pass;
            }
            let left = blocks::counter_clockwise(info.facing);
            let right = left.opposite();
            if clicked == left {
                caps = caps.toggle_left();
            }
            if clicked == right {
                caps = caps.toggle_right();
            }
            caps != info.caps
        }
        Kind::Terminal => {
            let left = blocks::counter_clockwise(info.facing);
            let right = left.opposite();
            if clicked == left {
                caps = caps.toggle_left();
            }
            if clicked == right {
                caps = caps.toggle_right();
            }
            caps != info.caps
        }
        Kind::WideSide => {
            if caps == Caps::NoShaft {
                return InteractionResult::Pass;
            }
            let shaft_face = if info.left {
                blocks::counter_clockwise(info.facing)
            } else {
                blocks::clockwise(info.facing)
            };
            if clicked == shaft_face {
                caps = if caps == Caps::None {
                    Caps::Both
                } else {
                    Caps::None
                };
            }
            caps != info.caps
        }
        _ => return InteractionResult::Pass,
    };
    if changed {
        let _ = set_property(host, level, pos, "caps", caps.name());
        wrench_remove_sound(host, level, pos);
        let _ = metal;
        InteractionResult::Success
    } else {
        InteractionResult::Pass
    }
}

/// `WalkwayBlockEntity.applyColor`.
fn apply_color(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    color: Option<&str>,
) -> bool {
    let dim = level.dimension();
    let current = state::walkway(dim, pos, |s| s.color.clone()).flatten();
    if current.as_deref() == color {
        return false;
    }
    let Some(info) = walk_at(level, &*host, pos) else {
        return false;
    };
    let controller = state::walkway(dim, pos, |s| s.controller).flatten().unwrap_or(pos);
    let world = LevelWalk {
        host: &*host,
        level,
    };
    let chain = chain::get_walkway_chain(&world, controller);
    let left = blocks::counter_clockwise(info.facing);
    for chain_pos in chain {
        for dir in [left, left.opposite()] {
            for i in 0..256 {
                let current_pos = blocks::offset_pos(chain_pos, dir, i);
                if walk_at(level, &*host, current_pos).is_some() {
                    state::with_walkway(dim, current_pos, |s| {
                        s.color = color.map(str::to_owned);
                    });
                    persist_walkway(&mut *host, level, current_pos);
                }
                let connected = match walk_at(level, &*host, current_pos) {
                    Some(other) => connected_on_side(level, &*host, other, current_pos, dir),
                    None => false,
                };
                if !connected {
                    break;
                }
            }
        }
    }
    true
}

/// Writes the live state's saved fields into its block entity data and syncs it.
fn persist_walkway(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let dim = level.dimension();
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let Some((saved, is_controller)) =
        state::walkway(dim, pos, |s| (s.clone(), s.controller == Some(pos)))
    else {
        return;
    };
    let Some(mut data) = be.data(&*host) else {
        return;
    };
    write_state(&mut data, &saved, is_controller);
    let _ = be.replace_data(host, data);
}

#[mod_api::sunrise_part]
impl BlockPart for WalkwayPart {
    /// `AbstractWalkwayBlock.stepOn`.
    fn step_on(&self, level: mod_api::LevelRandomSide, event: &mut mod_api::StepOnEvent<'_>) {
        let mod_api::LevelRandomSide::Server(host) = level else {
            return;
        };
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(info) = walk_at_level(host, pos) else {
            return;
        };
        add_passenger(host, pos, event.entity as u32, event.state, info);
    }

    /// `AbstractWalkwayBlock.entityInside`.
    fn entity_inside(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::EntityInsideEvent<'_>,
    ) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(info) = walk_at_level(level, pos) else {
            return;
        };
        add_passenger(level, pos, event.entity as u32, event.state, info);
    }

    fn use_item_on(
        &self,
        mut host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let level = host_of(&host).level(click.dimension.key().id())?;
        let player = host_of(&host).player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(host_of(&host)) == Some(true);
        let held = click.stack.cloned();
        let clicked = blocks::direction_from_normal(click.hit.face);

        // The wrench: upstream's `IWrenchable`, which Create's wrench only answers for
        // Create's own blocks.
        if let Some(stack) = &held {
            if blocks::is_wrench(stack, host_of(&host)) {
                let HostSide::Server(h) = &mut host else {
                    return Some(InteractionResult::Success);
                };
                let Some(info) = walk_at(level, &**h, click.pos) else {
                    return Some(InteractionResult::Pass);
                };
                let Some(clicked) = clicked else {
                    return Some(InteractionResult::Pass);
                };
                let player = h.player(click.player)?;
                return Some(wrench_walkway(
                    &mut **h,
                    level,
                    click.pos,
                    event.state,
                    info,
                    clicked,
                    sneaking,
                    stack,
                    player,
                ));
            }
        }

        if sneaking || player.may_build(host_of(&host)) != Some(true) {
            return Some(InteractionResult::Pass);
        }

        // Dye or water: recolour the whole walkway.
        if let Some(stack) = &held {
            let is_dye = blocks::is_dye(stack, host_of(&host));
            let has_water = match &mut host {
                HostSide::Server(h) => has_water(&mut **h, player, click.hand),
                HostSide::Client(_) => false,
            };
            if is_dye || has_water {
                let color = blocks::dye_color(stack, host_of(&host));
                let HostSide::Server(h) = &mut host else {
                    return Some(if is_dye {
                        InteractionResult::Success
                    } else {
                        InteractionResult::Pass
                    });
                };
                return Some(if apply_color(&mut **h, level, click.pos, color) {
                    InteractionResult::Success
                } else {
                    InteractionResult::Pass
                });
            }
        }

        // A belt connector places a handrail.
        if let Some(stack) = &held {
            if blocks::is_handrail(stack, host_of(&host)) {
                let HostSide::Server(h) = &mut host else {
                    return Some(InteractionResult::Success);
                };
                let placed = crate::handrail::place_handrail(&mut **h, level, click.pos, event.state, player);
                return Some(if placed {
                    InteractionResult::Success
                } else {
                    InteractionResult::Pass
                });
            }
        }

        // A shaft joins a walkway that has a free shaft face.
        if let Some(stack) = &held {
            if blocks::is_shaft(stack, host_of(&host)) {
                let Some(info) = walk_at(level, &*host_of(&host), click.pos) else {
                    return Some(InteractionResult::Pass);
                };
                let inserted = match info.kind {
                    Kind::Narrow | Kind::WideSide if info.caps == Caps::NoShaft => {
                        Some(if info.kind == Kind::Narrow { "caps" } else { "caps" })
                    }
                    Kind::WideCenter if !info.shaft => Some("shaft"),
                    _ => None,
                };
                let Some(property) = inserted else {
                    return Some(InteractionResult::Pass);
                };
                let HostSide::Server(h) = &mut host else {
                    return Some(InteractionResult::Success);
                };
                let value = if property == "shaft" { "true" } else { "none" };
                if set_property(&mut **h, level, click.pos, property, value) {
                    if h.player(click.player).and_then(|p| p.is_creative(&**h)) != Some(true) {
                        if let Some(player) = h.player(click.player) {
                            let empty = stack.clone().shrink(1);
                            if let Some(living) = h.living(player.entity()) {
                                let _ = living.set_hand_item(&mut **h, click.hand, empty);
                            }
                        }
                    }
                    let metal = is_metal(&**h, event.state);
                    encase_sound(&mut **h, level, click.pos, metal);
                    return Some(InteractionResult::Success);
                }
                return Some(InteractionResult::Pass);
            }
        }
        None
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let _ = (host, event);
        None
    }
}

// --------------------------------------------------------------- removal

/// `AbstractWalkwayBlock.onRemove` for a walkway block: merges the sides beside the
/// removed block and turns the two neighbouring segments into shafts (or air).
///
/// Runs before the block is removed, from the `break_block` hook.
pub fn on_walkway_removed(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    _state: BlockState,
) {
    let Some(info) = walk_at(level, &*host, pos) else {
        return;
    };
    let left = blocks::counter_clockwise(info.facing);
    let connected_left = connected_on_side(level, &*host, info, pos, left);
    let connected_right = connected_on_side(level, &*host, info, pos, left.opposite());

    // At this block: merge the sides beside it.
    for dir in [left, left.opposite()] {
        let side_pos = blocks::offset_pos(pos, dir, 1);
        let Some(side_info) = walk_at(level, &*host, side_pos) else {
            continue;
        };
        if !connected_on_side(level, &*host, side_info, side_pos, dir.opposite()) {
            continue;
        }
        let side_state = match level.block_state(&*host, side_pos) {
            Some(s) => s,
            None => continue,
        };
        let side_shaft = side_info.has_walkway_shaft();
        let Some(transform) = transform_from_merge(
            &*host,
            level,
            side_pos,
            side_state,
            side_info,
            dir != left,
            side_shaft,
            true,
            false,
        ) else {
            continue;
        };
        let (color, visual) = state::walkway(level.dimension(), side_pos, |s| {
            (s.color.clone(), s.visual_progress)
        })
        .unwrap_or((None, 0.0));
        if level
            .set_block(
                host,
                side_pos,
                transform,
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            )
            .unwrap_or(false)
        {
            state::with_walkway(level.dimension(), side_pos, |s| {
                s.color = color;
                s.visual_progress = visual;
                s.update_count = 1;
            });
            persist_walkway(host, level, side_pos);
        }
    }

    // Destroy chain: the next segment each way becomes a shaft (if it had one) or air.
    let terminal = info.slope == Slope::Terminal;
    for forward in [true, false] {
        let Some(current_pos) = info.next_segment_position(pos, forward, terminal && !forward)
        else {
            continue;
        };
        let Some(current_info) = walk_at(level, &*host, current_pos) else {
            continue;
        };
        let Some(current_state) = level.block_state(&*host, current_pos) else {
            continue;
        };
        let has_pulley = current_info.has_walkway_shaft();
        let replacement = if has_pulley {
            let axis = match blocks::axis_of(current_info.rotation_axis()) {
                Axis::X => "x",
                Axis::Y => "y",
                Axis::Z => "z",
            };
            shaft_state(host, level, current_pos, axis).unwrap_or_else(|| air_or_keep(&*host, current_state))
        } else {
            air_or_keep(&*host, current_state)
        };
        let _ = level.set_block(
            host,
            current_pos,
            replacement,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        state::remove_walkway(level.dimension(), current_pos);
    }

    // The handrail above.
    let above = [pos[0], pos[1] + 1, pos[2]];
    let Some(above_info) = crate::handrail::handrail_info_at(&*host, level, above) else {
        if connected_left && connected_right {
            fix_handrail_widths(host, level, pos, info, left);
        }
        return;
    };
    if above_info.side == crate::handrail::Side::Both {
        let _ = level.destroy_block(host, above, true, None, None, false);
        return;
    }
    let handrail_width =
        state::handrail(level.dimension(), above, |s| s.width).unwrap_or(1);
    let handrail_left = blocks::counter_clockwise(above_info.facing);
    let offset_dir = if above_info.side == crate::handrail::Side::Left {
        handrail_left.opposite()
    } else {
        handrail_left
    };
    // All handrail positions of the run above.
    let mut positions = vec![above];
    for forward in [true, false] {
        let mut iter_pos = above;
        let mut iter_state = above_info;
        for _ in 0..1100 {
            let Some(next) = iter_state.next_segment_position(iter_pos, forward) else {
                break;
            };
            iter_pos = next;
            let Some(next_info) = crate::handrail::handrail_info_at(&*host, level, iter_pos) else {
                break;
            };
            iter_state = next_info;
            positions.push(iter_pos);
        }
    }
    if handrail_width == 2 {
        // Narrow handrail placement.
        for handrail_pos in positions {
            let new_pos = blocks::offset_pos(handrail_pos, offset_dir, 1);
            let Some(old_state) = level.block_state(&*host, new_pos) else {
                continue;
            };
            if crate::handrail::handrail_info_at(&*host, level, new_pos).is_none() {
                continue;
            }
            let facts = host.block_states();
            if let Some(new_state) = crate::handrail::with_side(old_state, crate::handrail::Side::Both, &facts) {
                let _ = level.set_block(host, new_pos, new_state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            state::with_handrail(level.dimension(), handrail_pos, |s| s.propagate_break = false);
            let air = crate::handrail::air_state(&*host);
            if let Some(air) = air {
                let _ = level.set_block(host, handrail_pos, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            state::remove_handrail(level.dimension(), handrail_pos);
        }
    } else {
        // Wide placement: all target positions must be replaceable.
        for handrail_pos in &positions {
            let new_pos = blocks::offset_pos(*handrail_pos, offset_dir, 1);
            if level.block_state(&*host, new_pos).is_some_and(|s| {
                !crate::handrail::can_be_replaced(s, &host.block_states(), &*host)
            }) {
                let _ = level.destroy_block(host, above, true, None, None, false);
                return;
            }
        }
        for handrail_pos in positions {
            let new_pos = blocks::offset_pos(handrail_pos, offset_dir, 1);
            let Some(place_state) = level.block_state(&*host, handrail_pos) else {
                continue;
            };
            let _ = level.destroy_block(host, new_pos, true, None, None, false);
            let _ = level.set_block(host, new_pos, place_state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            let opposite = blocks::offset_pos(new_pos, offset_dir, handrail_width - 1);
            state::with_handrail(level.dimension(), new_pos, |s| s.width = handrail_width - 1);
            state::with_handrail(level.dimension(), opposite, |s| s.width = handrail_width - 1);
            state::with_handrail(level.dimension(), handrail_pos, |s| {
                s.width = 0;
                s.propagate_break = false;
            });
            let air = crate::handrail::air_state(&*host);
            if let Some(air) = air {
                let _ = level.set_block(host, handrail_pos, air, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
            }
            state::remove_handrail(level.dimension(), handrail_pos);
        }
    }
}

/// The `else if (connectedLeft && connectedRight)` branch: a wide walkway was split, so the
/// handrail above is widened or narrowed to fit.
fn fix_handrail_widths(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    info: WalkInfo,
    left: Direction,
) {
    for dir in [left, left.opposite()] {
        let mut offset = 1;
        let mut offset_pos = blocks::offset_pos(pos, dir, offset);
        for _ in 0..256 {
            let Some(offset_info) = walk_at(level, &*host, offset_pos) else {
                return;
            };
            if !connected_on_side(level, &*host, offset_info, offset_pos, dir) {
                break;
            }
            offset += 1;
            offset_pos = blocks::offset_pos(pos, dir, offset);
        }
        let above = [offset_pos[0], offset_pos[1] + 1, offset_pos[2]];
        let Some(width) = state::handrail(level.dimension(), above, |s| s.width) else {
            continue;
        };
        if width == offset {
            continue;
        }
        let Some(above_info) = crate::handrail::handrail_info_at(&*host, level, above) else {
            continue;
        };
        let mut positions = vec![above];
        for forward in [true, false] {
            let mut iter_pos = above;
            let mut iter_state = above_info;
            for _ in 0..256 {
                let Some(next) = iter_state.next_segment_position(iter_pos, forward) else {
                    break;
                };
                iter_pos = next;
                let Some(next_info) = crate::handrail::handrail_info_at(&*host, level, iter_pos) else {
                    break;
                };
                iter_state = next_info;
                positions.push(iter_pos);
            }
        }
        if offset > 1 {
            // Widen: both sides must have room, else break the handrail.
            let mut fail = false;
            for handrail_pos in &positions {
                let other = blocks::offset_pos(*handrail_pos, dir, -offset + 1);
                if level.block_state(&*host, other).is_some_and(|s| {
                    !crate::handrail::can_be_replaced(s, &host.block_states(), &*host)
                }) {
                    fail = true;
                    break;
                }
            }
            if fail {
                for handrail_pos in positions {
                    state::with_handrail(level.dimension(), handrail_pos, |s| s.propagate_break = false);
                    let _ = level.destroy_block(host, handrail_pos, true, None, None, false);
                    state::remove_handrail(level.dimension(), handrail_pos);
                }
                continue;
            }
            for handrail_pos in positions {
                state::with_handrail(level.dimension(), handrail_pos, |s| s.width = offset);
                let Some(src_state) = level.block_state(&*host, handrail_pos) else {
                    continue;
                };
                let Some(src_info) = crate::handrail::handrail_info_at(&*host, level, handrail_pos) else {
                    continue;
                };
                let other = blocks::offset_pos(handrail_pos, dir, -offset + 1);
                let _ = level.destroy_block(host, other, true, None, None, false);
                let place_side = src_info.side.opposite();
                let facts = host.block_states();
                if let Some(new_state) = crate::handrail::with_side(src_state, place_side, &facts) {
                    let _ = level.set_block(host, other, new_state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                    state::with_handrail(level.dimension(), other, |s| s.width = offset);
                }
            }
        } else {
            // Narrow.
            for handrail_pos in positions {
                let Some(handrail_state) = level.block_state(&*host, handrail_pos) else {
                    continue;
                };
                let facts = host.block_states();
                if let Some(new_state) = crate::handrail::with_side(handrail_state, crate::handrail::Side::Both, &facts) {
                    let _ = level.set_block(host, handrail_pos, new_state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
                }
                state::with_handrail(level.dimension(), handrail_pos, |s| s.width = 1);
            }
        }
    }
    let _ = info;
}

fn shaft_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], axis: &str) -> Option<BlockState> {
    let facts = host.block_states();
    let key = facts.key("create:shaft")?;
    let state = facts.default_state(key).ok()?;
    let mut state = blocks::with_property(state, &facts, "axis", axis)?;
    let fluid = level.fluid_state(&*host, pos)?;
    if !fluid.is_empty() {
        state = blocks::with_property(state, &facts, "waterlogged", "true")?;
    }
    Some(state)
}

fn air_or_keep(host: &dyn Host, _old: BlockState) -> BlockState {
    crate::handrail::air_state(host).unwrap_or(_old)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocking_scan_box_shrinks_with_the_movement() {
        // A two-block-wide entity moved half a block along x: the asked box is inside the
        // moved one (upstream inflates by the negated extents).
        let bounds = [[0.0, 0.0, 0.0], [2.0, 2.0, 2.0]];
        let check = V3::new(0.5, 0.0, 0.0);
        assert_eq!(
            scan_bounds(bounds, check),
            Some([[1.0, 0.0, 0.0], [2.0, 2.0, 2.0]])
        );
        // A player is 0.6 wide: shrinking by 0.5 each way leaves an empty box, which finds
        // no entity (the old expansion found every neighbour).
        let player = [[0.2, 0.0, 0.2], [0.8, 1.8, 0.8]];
        assert_eq!(scan_bounds(player, check), None);
    }

    #[test]
    fn the_update_counter_runs_neighbours_one_tick_late() {
        // A countdown never updates on the tick it hits zero...
        assert_eq!(advance_update_counter(1, 0.1, 0.05), (0, 0.1, false));
        assert_eq!(advance_update_counter(2, 0.1, 0.05), (1, 0.1, false));
        // ...the next tick does, advancing the visual progress...
        assert_eq!(advance_update_counter(0, 0.1, 0.05), (0, 0.15, true));
        // ...and the progress wraps into [0, 0.5).
        let (_, wrapped, _) = advance_update_counter(0, 0.48, 0.05);
        assert!((wrapped - 0.03).abs() < 1e-6, "{wrapped}");
        let (_, negative, _) = advance_update_counter(0, -0.48, -0.05);
        assert!((negative + 0.03).abs() < 1e-6, "{negative}");
    }

    #[test]
    fn saved_state_round_trips() {
        let mut state = WalkwayState {
            controller: Some([10, 64, -3]),
            length: 7,
            width: 3,
            visual_progress: 0.25,
            color: Some("red".into()),
            width_reference: [11, 64, -3],
            update_count: 0,
            passengers: Default::default(),
        };
        let mut tag = Compound::new();
        write_state(&mut tag, &state, true);
        let back = state_from_nbt(&tag, [10, 64, -3]);
        assert_eq!(back.controller, state.controller);
        assert_eq!(back.length, 7);
        assert_eq!(back.width, 3);
        assert_eq!(back.visual_progress, 0.25);
        assert_eq!(back.color.as_deref(), Some("red"));
        assert_eq!(back.width_reference, [11, 64, -3]);

        // Only the controller writes the chain-wide fields.
        state.width = 9;
        let mut tag = Compound::new();
        write_state(&mut tag, &state, false);
        assert!(!tag.contains_key(&"Width".into()));
        assert!(tag.contains_key(&"Controller".into()));
        assert_eq!(state_from_nbt(&tag, [0, 0, 0]).width, 1);
    }

    #[test]
    fn a_payload_without_chain_keys_keeps_a_live_state() {
        with_test_dim(|| {
            let dim = test_dim();
            state::set_walkway(dim, [0, 64, 0], WalkwayState { length: 4, ..WalkwayState::default() });
            // A state switch brings an empty payload: the live entry stays.
            assert!(!should_load(&Compound::new(), dim, [0, 64, 0]));
            // Saved data replaces it.
            let mut saved = Compound::new();
            saved.insert("Length".into(), Tag::Int(9));
            assert!(should_load(&saved, dim, [0, 64, 0]));
            // A position with no entry loads.
            assert!(should_load(&Compound::new(), dim, [1, 64, 0]));
            state::remove_walkway(dim, [0, 64, 0]);
        });
    }

    fn with_test_dim<R>(f: impl FnOnce() -> R) -> R {
        f()
    }

    fn test_dim() -> mod_api::DimensionKey {
        // The state tables only need a key that compares equal to itself.
        mod_api::testing::FakeHost::new().level.level().dimension()
    }
}
