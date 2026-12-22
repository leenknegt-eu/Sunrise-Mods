//! The 16 dyed chairs (`ChairBlock extends SeatBlock`): a player sits on a chair, mobs landing
//! on one sit too, the chair's arms/back/corner states follow its neighbours, a dye recolours it
//! and a wrench flips its back flat.
//!
//! The shape calculation is upstream's `ChairBlock.calculateShape` line for line, over a small
//! neighbour view so it can be tested without a game.

use mod_api::{
    BlockPart, BlockState, BlockUpdateFlags, EntityInsideEvent, EntityJoinLevelEvent,
    EntityMountEvent, EntityRef, EntitySpawn, FallOnEvent, Flow, GeneralEntityCategory,
    GeneralSavePolicy, HostBlockStates, LevelHost, LevelRandomHost, Registrar,
    RemovalReason, RightClickBlockEvent, ServerHost, SoundSource, SpawnBody,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const SEAT_ENTITY: &str = "bits_n_bobs:seat";


/// Dye colours in vanilla's order; each names its chair and the dye item that recolours it.
pub const DYE_COLORS: [&str; 16] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray",
    "cyan", "purple", "blue", "brown", "green", "red", "black",
];

/// The chair of a dye, `bits_n_bobs:<colour>_chair`.
pub fn chair_of(color: &str) -> String {
    format!("bits_n_bobs:{color}_chair")
}

/// The chair a dye item recolours to, from its item id (`minecraft:red_dye` -> red chair).
pub fn chair_of_dye_item(item: &str) -> Option<String> {
    let path = item.strip_prefix("minecraft:")?;
    let color = path.strip_suffix("_dye")?;
    DYE_COLORS.contains(&color).then(|| chair_of(color))
}

/// Horizontal facing as vanilla's order, clockwise: north, east, south, west.
pub fn facing_index(name: &str) -> Option<usize> {
    ["north", "east", "south", "west"].iter().position(|f| *f == name)
}

pub fn facing_name(index: usize) -> &'static str {
    ["north", "east", "south", "west"][index % 4]
}

pub fn clockwise(index: usize) -> usize {
    (index + 1) % 4
}

pub fn counter_clockwise(index: usize) -> usize {
    (index + 3) % 4
}

/// One neighbour as `calculateShape` reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Neighbour {
    /// One of the mod's chairs.
    pub chair: bool,
    /// Its `facing` when it is a chair.
    pub facing: Option<usize>,
    pub corner: bool,
    pub inverted_corner: bool,
    /// A seat of Create's own family (`AllBlocks.SEATS.contains`).
    pub seat: bool,
    /// `isCollisionShapeFullBlock`.
    pub full_collision: bool,
}

/// The chair's arm/back/corner state, as `calculateShape` sets it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChairShape {
    pub left_arm: bool,
    pub right_arm: bool,
    pub corner: bool,
    pub back_flat: bool,
    pub inverted_corner: bool,
}

impl Default for ChairShape {
    fn default() -> Self {
        Self {
            left_arm: true,
            right_arm: true,
            corner: false,
            back_flat: false,
            inverted_corner: false,
        }
    }
}

/// Reads neighbours by facing-relative direction.
pub trait ChairWorld {
    /// The block `steps` clockwise quarter turns from the front: 0 front, 1 right, 2 back,
    /// 3 left (a negative step counts the other way).
    fn neighbour(&self, steps: i32) -> Neighbour;
}

/// `ChairBlock.calculateShape`: the neighbour-driven state of a chair facing `facing`.
pub fn calculate_shape(facing: usize, world: &impl ChairWorld) -> ChairShape {
    // Upstream's "left" is `facing.getClockWise()`: clockwise in vanilla's horizontal order.
    let left_state = world.neighbour(1);
    let has_connectable_left = left_state.seat
        || (left_state.chair
            && (left_state.facing == Some(facing)
                || left_state.facing == Some(counter_clockwise(facing))
                || left_state.inverted_corner));

    let right_state = world.neighbour(-1);
    let has_connectable_right = right_state.seat
        || (right_state.chair
            && (right_state.facing == Some(facing)
                || right_state.facing == Some(clockwise(facing))
                || right_state.inverted_corner));

    let front_state = world.neighbour(0);
    let has_connectable_front = front_state.chair
        && (front_state.facing == Some(counter_clockwise(facing))
            || front_state.facing == Some(clockwise(facing)));

    let back_state = world.neighbour(2);
    let mut flat_back = back_state.chair || back_state.full_collision;
    let back_corner = back_state.corner;

    let inverted_corner = back_state.chair
        && back_state.facing.is_some_and(|f| f % 2 != facing % 2)
        && (has_connectable_right || has_connectable_left)
        && !(has_connectable_right && has_connectable_left)
        && !back_corner;

    let corner = has_connectable_front && (has_connectable_left != has_connectable_right);

    if has_connectable_front {
        let corner_steps = if has_connectable_left { -1 } else { 1 };
        let corner_state = world.neighbour(corner_steps);
        flat_back = flat_back || (corner && (corner_state.chair || corner_state.full_collision));
    }

    ChairShape {
        left_arm: !has_connectable_left,
        right_arm: !has_connectable_right,
        corner,
        back_flat: flat_back,
        inverted_corner,
    }
}

// ---------------------------------------------------------------------------------------------
// The game side

/// An active seat and its rider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seat {
    pub id: u32,
    /// The rider's entity id, or 0 for a seat reclaimed from disk before its rider is read.
    pub rider: u32,
}

thread_local! {
    /// Active seat entities keyed by `(dimension, block_pos)`.
    static SEATS: RefCell<HashMap<(String, [i32; 3]), Seat>> = RefCell::new(HashMap::new());
    /// Queued sit clicks `(dimension, block_pos, player_uuid)`.
    static PENDING_SITS: RefCell<Vec<(String, [i32; 3], u128)>> = const { RefCell::new(Vec::new()) };
    /// Seat entities loaded from disk, to reclaim or discard on the next tick.
    static LOADED: RefCell<Vec<(String, u32)>> = const { RefCell::new(Vec::new()) };
    /// Entities that landed on a chair this tick `(dimension, block_pos, entity_id)`.
    static LANDED: RefCell<Vec<(String, [i32; 3], u32)>> = const { RefCell::new(Vec::new()) };
    /// Entities inside a chair this tick.
    static INSIDE: RefCell<Vec<(String, [i32; 3], u32)>> = const { RefCell::new(Vec::new()) };
}

/// Whether `id` is one of the mod's chairs.
pub fn is_chair(id: &str) -> bool {
    id.strip_prefix("bits_n_bobs:")
        .and_then(|p| p.strip_suffix("_chair"))
        .is_some_and(|c| DYE_COLORS.contains(&c))
}

/// Create's own seats, which chairs connect arms to and share the sitting rules with.
fn is_seat_kind(id: &str) -> bool {
    id == "create:seat" || (id.starts_with("create:") && id.ends_with("_seat"))
}

struct ChairPart;

#[mod_api::sunrise_part]
impl BlockPart for ChairPart {
    /// `getStateForPlacement` computes the chair's shape from its neighbours.
    fn on_place(&self, level: &mut dyn mod_api::LevelWriteHost, event: &mut mod_api::OnPlaceEvent) {
        update_shape(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
    }

    /// `updateShape`: the shape follows its neighbours.
    fn neighbor_changed(
        &self,
        level: &mut dyn mod_api::LevelWriteHost,
        event: &mut mod_api::NeighborChangedEvent,
    ) {
        if level.state_block(event.state).is_some_and(is_chair) {
            update_shape(level, [event.pos.x, event.pos.y, event.pos.z], event.state);
        }
    }

    /// `ChairBlock.updateShape` for a neighbour placed beside it.
    fn update_shape(
        &self,
        level: &mut dyn mod_api::LevelTicksHost,
        event: &mut mod_api::UpdateShapeEvent,
    ) -> Option<BlockState> {
        let id = level.state_block(event.state)?;
        if !is_chair(id) {
            return None;
        }
        Some(shape_state(level, [event.pos.x, event.pos.y, event.pos.z], event.state))
    }

    /// `SeatBlock.updateEntityAfterFallOn`: what will not sit bounces off; a mob that will
    /// sit does not.
    fn bounce_restitution(&self, _level: mod_api::LevelSide<'_>, event: &mut mod_api::BounceRestitutionEvent<'_>) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let taken = SEATS.with_borrow(|s| s.keys().any(|(_, p)| *p == pos));
        if !can_mob_sit(event.kind) || taken {
            event.factor = event.factor.max(0.66);
        }
    }

    /// `SeatBlock.fallOn`: half the fall distance, and a landing noted for seating.
    fn fall_on(&self, _level: &mut dyn LevelRandomHost, event: &mut FallOnEvent<'_>) {
        event.distance *= 0.5;
        if can_mob_sit(event.kind) {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dim = event.dimension.to_owned();
            LANDED.with_borrow_mut(|l| l.push((dim, pos, event.entity as u32)));
        }
    }

    fn entity_inside(&self, _level: &mut dyn LevelRandomHost, event: &mut EntityInsideEvent<'_>) {
        if can_mob_sit(event.kind) {
            let pos = [event.pos.x, event.pos.y, event.pos.z];
            let dim = event.dimension.to_owned();
            INSIDE.with_borrow_mut(|i| i.push((dim, pos, event.entity as u32)));
        }
    }

    /// `ChairBlock.onWrenched`: the wrench flips the back flat.
    fn use_item_on(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseItemOnEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        let click = event.click;
        let held = match &host {
            mod_api::HostSide::Server(host) => click.stack.and_then(|s| s.item().id(*host)),
            mod_api::HostSide::Client(host) => click.stack.and_then(|s| s.item().id(*host)),
        };
        if !held.is_some_and(crate::clicks::is_wrench) {
            return None;
        }
        let mod_api::HostSide::Server(host) = host else {
            // `ChairBlock.onWrenched` answers the client without changing the block.
            return Some(mod_api::InteractionResult::Success);
        };
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        if !state.block().id(&*host).is_some_and(is_chair) {
            return None;
        }
        let facts = host.block_states();
        let current = state.property(&facts, "forced_back_flat").ok().flatten() == Some("true");
        let next = state
            .with(&facts, "forced_back_flat", if current { "false" } else { "true" })
            .ok()?;
        let _ = level.set_block(
            host,
            click.pos,
            next,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        level.play_sound(
            host,
            if current { "minecraft:block.wooden_trapdoor.open" } else { "minecraft:block.wooden_trapdoor.close" },
            center(click.pos),
            SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
        Some(mod_api::InteractionResult::Success)
    }

    /// Sitting with an empty hand (vanilla's `useWithoutItem`).
    fn use_without_item(
        &self,
        host: mod_api::HostSide<'_>,
        event: &mut mod_api::UseWithoutItemEvent<'_>,
    ) -> Option<mod_api::InteractionResult> {
        let click = event.click;
        let mod_api::HostSide::Server(host) = host else {
            // `SeatBlock.useWithoutItem` answers the client without seating anyone; a sneaking
            // click passes.
            let mod_api::HostSide::Client(client) = host else {
                return None;
            };
            let sneaking = client
                .player(click.player)
                .and_then(|p| p.entity().is_shift_key_down(client))
                == Some(true);
            return (!sneaking).then_some(mod_api::InteractionResult::Success);
        };
        let dim = click.dimension.key().id().to_owned();
        let level = host.level(&dim)?;
        let state = level.block_state(&*host, click.pos)?;
        if !state.block().id(&*host).is_some_and(is_chair) {
            return None;
        }
        let sneaking = host
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(&*host))
            == Some(true);
        if sneaking || is_seat_taken_by_player(&*host, &dim, click.pos) {
            return None;
        }
        PENDING_SITS.with_borrow_mut(|q| q.push((dim, click.pos, click.player)));
        Some(mod_api::InteractionResult::Success)
    }
}

/// `SeatBlock.updateEntityAfterFallOn` at a free seat: a mob sits when it is on the ground
/// with its feet in the seat block (`sits_down` without the kind and occupancy checks, which
/// the caller makes).
pub fn should_mob_sit_on_block(pos: [i32; 3], feet: [f64; 3], on_ground: bool) -> bool {
    on_ground && feet.map(|v| v.floor() as i32) == pos
}

/// `SeatBlock.canBePickedUp`: not a shulker nor a player.
pub fn can_mob_sit(kind: &str) -> bool {
    !matches!(kind, "minecraft:shulker" | "minecraft:player")
}

/// `SeatEntity.getDismountLocationForPassenger`: the top of the half-height seat plus half a
/// block.
pub fn dismount_at(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5 + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// `SeatEntity.getCustomEntitySeatOffset`: how much higher some mobs sit than the seat's own
/// point, by their type. Create's own seat applies the same list (a cave spider is a spider,
/// a magma cube a slime's sibling but no slime, a stray or wither skeleton no skeleton).
pub fn custom_seat_offset(kind: &str) -> f64 {
    let k = kind.strip_prefix("minecraft:").unwrap_or(kind);
    match k {
        "slime" | "magma_cube" => 0.0,
        "parrot" | "cat" => f64::from(1.0f32 / 12.0),
        "skeleton" => f64::from(1.0f32 / 8.0),
        "wolf" => f64::from(1.0f32 / 16.0),
        "frog" => f64::from(1.5f32 / 16.0),
        "spider" | "cave_spider" => 1.0 / 8.0,
        "cod" => f64::from(1.0f32 / 8.0),
        "tropical_fish" | "pufferfish" => f64::from(1.0f32 / 16.0),
        "salmon" => f64::from(1.0f32 / 24.0),
        // `create:package`'s seat offset in Create.
        "create:package" => 3.0 / 32.0,
        _ => 0.0,
    }
}

/// Where the seat entity sits: the block's bottom centre, raised by the rider's own offset.
pub fn seat_anchor(pos: [i32; 3], rider_kind: &str) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + custom_seat_offset(rider_kind),
        f64::from(pos[2]) + 0.5,
    ]
}

/// Steps from the front to a neighbour: north is -z, east +x, south +z, west -x.
fn offset(facing: usize, steps: i32) -> [i32; 3] {
    match (facing as i32 + steps).rem_euclid(4) {
        0 => [0, 0, -1],
        1 => [1, 0, 0],
        2 => [0, 0, 1],
        _ => [-1, 0, 0],
    }
}

struct LevelChairs<'a> {
    host: &'a dyn LevelHost,
    pos: [i32; 3],
    facing: usize,
}

impl ChairWorld for LevelChairs<'_> {
    fn neighbour(&self, steps: i32) -> Neighbour {
        let o = offset(self.facing, steps);
        let pos = [self.pos[0] + o[0], self.pos[1] + o[1], self.pos[2] + o[2]];
        let Some(state) = self.host.block_state(pos) else {
            return Neighbour::default();
        };
        let facts = self.host.block_states();
        let id = self.host.state_block(state).unwrap_or_default();
        let prop = |name: &str| {
            state
                .property(&facts, name)
                .ok()
                .flatten()
                .map(str::to_owned)
        };
        let chair = is_chair(id);
        Neighbour {
            chair,
            facing: if chair { prop("facing").as_deref().and_then(facing_index) } else { None },
            corner: prop("corner").as_deref() == Some("true"),
            inverted_corner: prop("inverted_corner").as_deref() == Some("true"),
            seat: is_seat_kind(id),
            full_collision: self
                .host
                .collision_shape(pos)
                .is_some_and(|shape| is_full_collision(pos, &shape)),
        }
    }
}

/// Whether a collision shape is the block's whole cube, as `isCollisionShapeFullBlock` asks.
fn is_full_collision(pos: [i32; 3], shape: &mod_api::VoxelShape) -> bool {
    let mut boxes = shape.boxes();
    let Some(first) = boxes.next() else { return false };
    if boxes.next().is_some() {
        return false;
    }
    let p = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    first == [p[0], p[1], p[2], p[0] + 1.0, p[1] + 1.0, p[2] + 1.0]
        || first == [0.0, 0.0, 0.0, 1.0, 1.0, 1.0]
}

/// The chair's state with its neighbour-driven properties set.
fn shape_state(host: &dyn LevelHost, pos: [i32; 3], state: BlockState) -> BlockState {
    let facts = host.block_states();
    let facing = state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .and_then(facing_index)
        .unwrap_or(0);
    let shape = calculate_shape(facing, &LevelChairs { host, pos, facing });
    let mut state = state;
    for (name, value) in [
        ("left_arm", shape.left_arm),
        ("right_arm", shape.right_arm),
        ("corner", shape.corner),
        ("back_flat", shape.back_flat),
        ("inverted_corner", shape.inverted_corner),
    ] {
        if let Ok(s) = state.with(&facts, name, if value { "true" } else { "false" }) {
            state = s;
        }
    }
    state
}

fn update_shape(host: &mut dyn mod_api::LevelWriteHost, pos: [i32; 3], state: BlockState) {
    let next = shape_state(host, pos, state);
    if next != state {
        // Clients need the arm/corner change too: the shape update that follows sees
        // the state already right and sends nothing.
        host.set_block(
            pos,
            next,
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
    }
}

fn seat_has_passenger(host: &dyn ServerHost, seat: EntityRef) -> bool {
    let mut has = false;
    let _ = seat.visit_passengers(host, &mut |_| {
        has = true;
        std::ops::ControlFlow::Break(())
    });
    has
}

fn is_seat_taken_by_player(host: &dyn ServerHost, dim: &str, pos: [i32; 3]) -> bool {
    let Some(seat_id) = SEATS.with_borrow(|s| s.get(&(dim.to_owned(), pos)).map(|s| s.id)) else {
        return false;
    };
    let Some(seat) = host.entity(seat_id) else {
        return false;
    };
    let mut player = false;
    let _ = seat.visit_passengers(host, &mut |rider| {
        player = rider
            .kind(host)
            .and_then(|k| k.id(host))
            .is_some_and(|id| id.as_str() == "minecraft:player");
        std::ops::ControlFlow::Break(())
    });
    player
}

/// Whether a mob near a clicking player is the one that sits for it (`SeatBlock.getLeashed`):
/// one the player holds on a leash and that may sit.
pub fn leashed_sits(kind: &str, holder: Option<u32>, player: u32) -> bool {
    can_mob_sit(kind) && holder == Some(player)
}

/// `SeatBlock.getLeashed`: the first such mob within 10 blocks of the player's box.
fn leashed(host: &dyn ServerHost, level: mod_api::LevelRef, player: EntityRef) -> Option<EntityRef> {
    let [min, max] = player.bounding_box(host)?;
    let mut found = None;
    let _ = level.visit_entities_in(host, min.map(|v| v - 10.0), max.map(|v| v + 10.0), &mut |e| {
        let holder = match e.leash_holder(host) {
            Some(mod_api::LeashHolder::Entity(h)) => Some(h.id()),
            _ => None,
        };
        let sits = host.mob(e).is_some()
            && e.kind(host)
                .and_then(|k| k.id(host))
                .is_some_and(|k| leashed_sits(k.as_str(), holder, player.id()));
        if sits {
            found = Some(e);
            return std::ops::ControlFlow::Break(());
        }
        std::ops::ControlFlow::Continue(())
    });
    found
}

/// The name of whoever sits on the chair at `pos` (`EntityNameDisplaySource`), or none.
#[cfg(not(test))]
fn rider_name(host: &dyn mod_api::Host, dim: &str, pos: [i32; 3]) -> Option<String> {
    let seat = SEATS.with_borrow(|s| s.get(&(dim.to_owned(), pos)).copied())?;
    let mut name = None;
    let _ = host.entity(seat.id)?.visit_passengers(host, &mut |rider| {
        name = rider.name(host);
        std::ops::ControlFlow::Break(())
    });
    name
}

fn sit_down(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    dim: &str,
    pos: [i32; 3],
    rider: EntityRef,
) -> bool {
    if rider.vehicle(&*host).is_some() {
        rider.stop_riding(host);
    }
    if let Some(old) = SEATS.with_borrow_mut(|s| s.remove(&(dim.to_owned(), pos)))
        && let Some(old_seat) = host.entity(old.id)
    {
        old_seat.remove(host, RemovalReason::Discarded);
    }
    let rider_kind = rider
        .kind(&*host)
        .and_then(|k| k.id(&*host))
        .map(|id| id.as_str().to_owned())
        .unwrap_or_default();
    let Some(seat) = level.spawn_entity(
        host,
        SEAT_ENTITY,
        seat_anchor(pos, &rider_kind),
        &EntitySpawn::new(SpawnBody::General),
    ) else {
        return false;
    };
    if rider.start_riding(host, seat, true).is_ok() {
        if let Some(mob) = host.mob(rider) {
            mob.set_in_sitting_pose(host, true);
        }
        SEATS.with_borrow_mut(|s| s.insert(
            (dim.to_owned(), pos),
            Seat { id: seat.id(), rider: rider.id() },
        ));
        true
    } else {
        seat.discard(host);
        false
    }
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5]
}

/// Whether a chair click passes instead of acting: a sneaking player
/// (`SeatBlock.useItemOn`'s first branch) or a wrench, which the part's `use_item_on`
/// handles. Upstream checks this before the dye.
pub fn chair_click_passes(held: Option<&str>, sneaking: bool) -> bool {
    sneaking || held.is_some_and(crate::clicks::is_wrench)
}

/// `ChairBlock.useItemOn` and `useWithoutItem` on the server:
/// - a sneak passes;
/// - a wrench flips the back flat (`onWrenched`), handled here;
/// - a dye of another colour recolours the chair in place (the dye is not used);
/// - a click on a free chair queues a sit, or on one taken by a player passes.
fn chair_click(
    host: &mut dyn ServerHost,
    click: &mod_api::BlockClick<'_>,
    state: BlockState,
    dim: &str,
    pos: [i32; 3],
    held: Option<&str>,
    sneaking: bool,
) -> Option<mod_api::InteractionResult> {
    use mod_api::InteractionResult;
    let facts = host.block_states();
    let id = state.block().id(&*host).unwrap_or_default().to_owned();

    if chair_click_passes(held, sneaking) {
        // A wrench is the part's `use_item_on`, which flips the back flat.
        return None;
    }

    if let Some(item) = held
        && let Some(new_id) = chair_of_dye_item(item)
        && new_id != id
    {
        let key = host.block_key(&new_id)?;
        let next = facts.states_of(key).and_then(|r| r.iter().next()).map(|mut s| {
            for prop in [
                "facing", "left_arm", "right_arm", "back_flat", "forced_back_flat",
                "inverted_corner", "corner",
            ] {
                if let Ok(Some(v)) = state.property(&facts, prop)
                    && let Ok(u) = s.with(&facts, prop, v)
                {
                    s = u;
                }
            }
            s
        })?;
        let level = host.level(dim)?;
        let _ = level.set_block(host, pos, next, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        level.play_sound(host, "minecraft:item.dye.use", center(pos), SoundSource::Blocks, 1.0, 1.0, None);
        return Some(InteractionResult::Success);
    }

    if is_seat_taken_by_player(&*host, dim, pos) {
        return None;
    }
    PENDING_SITS.with_borrow_mut(|q| q.push((dim.to_owned(), pos, click.player)));
    Some(InteractionResult::Success)
}

pub fn register(r: &mut dyn Registrar) {
    let _ = r.declare_general_entity(
        "seat",
        GeneralEntityCategory::Misc,
        0.25,
        0.35,
        Some([0.0, 0.35, 0.0]),
        GeneralSavePolicy::Save,
        true,
        false,
        true,
        None,
        5,
        i32::MAX,
        1,
        &[],
    );
    for color in DYE_COLORS {
        let chair = chair_of(color);
        let key = r.block_key(&chair);
        r.block_part(key, ChairPart);
        #[cfg(not(test))]
        {
            use create::api::{contraptions, display};
            // A chair on a moving structure carries its rider, as Create's seats do.
            let _ = contraptions::register_seat(r, &chair);
            let _ = display::register_source(
                &chair,
                display::DisplaySource::new("bits_n_bobs:entity_name", "Entity Name", |q| {
                    rider_name(q.host, q.level.dimension_id(), q.pos).into_iter().collect()
                }),
            );
        }
    }
}

/// The chair's click: dye and sitting; the seat is spawned on the next level tick. On the
/// client it answers SUCCESS without changing anything, as upstream does, so the client does
/// not predict its own placement.
pub fn right_click_chair(host: mod_api::HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    if click.hand != mod_api::Hand::Main {
        return Flow::Continue;
    }
    let dim = click.dimension.key().id().to_owned();
    if let mod_api::HostSide::Client(client) = host {
        let Some(level) = client.level(&dim) else {
            return Flow::Continue;
        };
        let Some(state) = level.block_state(client, click.pos) else {
            return Flow::Continue;
        };
        if !state.block().id(client).is_some_and(is_chair) {
            return Flow::Continue;
        }
        let sneaking = client
            .player(click.player)
            .and_then(|p| p.entity().is_shift_key_down(client))
            == Some(true);
        if sneaking {
            return Flow::Continue;
        }
        *event.cancellation_result = mod_api::InteractionResult::Success;
        return Flow::Cancel;
    }
    let mod_api::HostSide::Server(host) = host else {
        return Flow::Continue;
    };
    let Some(level) = host.level(&dim) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(&*host, click.pos) else {
        return Flow::Continue;
    };
    let Some(id) = state.block().id(&*host).map(str::to_owned) else {
        return Flow::Continue;
    };
    if !is_chair(&id) {
        return Flow::Continue;
    }
    let held = click.stack.and_then(|s| s.item().id(&*host).map(str::to_owned));
    let sneaking = host
        .player(click.player)
        .and_then(|p| p.entity().is_shift_key_down(&*host))
        == Some(true);
    let Some(result) = chair_click(host, click, state, &dim, click.pos, held.as_deref(), sneaking) else {
        return Flow::Continue;
    };
    *event.cancellation_result = result;
    Flow::Cancel
}

/// Sits queued clicks, seats landing mobs, and drops seat entities without riders or blocks.
pub fn tick_seats(host: &mut dyn ServerHost, level: mod_api::LevelRef, dim: &str) {
    // Nothing to do on the common idle tick: no seats, no queued clicks, no landings.
    let idle = SEATS.with_borrow(|s| s.is_empty())
        && PENDING_SITS.with_borrow(|q| q.is_empty())
        && LOADED.with_borrow(|l| l.is_empty())
        && LANDED.with_borrow(|l| l.is_empty())
        && INSIDE.with_borrow(|i| i.is_empty());
    if idle {
        return;
    }

    // 1. Reclaim or discard loaded seat entities.
    let loaded: Vec<u32> = LOADED.with_borrow_mut(|l| {
        let mut mine = Vec::new();
        l.retain(|(d, id)| {
            if d == dim {
                mine.push(*id);
                false
            } else {
                true
            }
        });
        mine
    });
    for id in loaded {
        if SEATS.with_borrow(|s| s.values().any(|seat| seat.id == id)) {
            continue;
        }
        let Some(ent) = host.entity(id) else { continue };
        let Some(at) = ent.position(&*host) else { continue };
        let pos = [at[0].floor() as i32, at[1].floor() as i32, at[2].floor() as i32];
        let valid = level
            .block_state(&*host, pos)
            .and_then(|s| s.block().id(&*host))
            .is_some_and(is_chair);
        let free = valid && !SEATS.with_borrow(|s| s.contains_key(&(dim.to_owned(), pos)));
        if free {
            SEATS.with_borrow_mut(|s| s.insert((dim.to_owned(), pos), Seat { id, rider: 0 }));
        } else {
            ent.remove(host, RemovalReason::Discarded);
        }
    }

    // 2. Process queued sit clicks.
    let pending: Vec<([i32; 3], u128)> = PENDING_SITS.with_borrow_mut(|q| {
        let mut mine = Vec::new();
        q.retain(|(d, pos, uuid)| {
            if d == dim {
                mine.push((*pos, *uuid));
                false
            } else {
                true
            }
        });
        mine
    });
    for (pos, uuid) in pending {
        if is_seat_taken_by_player(&*host, dim, pos) {
            continue;
        }
        let still_valid = level
            .block_state(&*host, pos)
            .and_then(|s| s.block().id(&*host))
            .is_some_and(is_chair);
        if !still_valid {
            continue;
        }
        let Some(player) = host.player(uuid).map(|p| p.entity()) else { continue };
        // `SeatBlock.useWithoutItem`: a free seat takes the player's leashed mob before the
        // player; a mob already on it gets off for the player.
        let free = !SEATS.with_borrow(|s| s.contains_key(&(dim.to_owned(), pos)));
        let rider = if free { leashed(&*host, level, player) } else { None };
        sit_down(host, level, dim, pos, rider.unwrap_or(player));
    }

    // 3. Remove seat entities with no passengers or whose block is gone, before this tick's
    // new seats (a just-spawned rider is not readable as a passenger yet).
    let tracked: Vec<([i32; 3], Seat)> = SEATS.with_borrow(|s| {
        s.iter()
            .filter(|((d, _), _)| d == dim)
            .map(|((_, pos), &seat)| (*pos, seat))
            .collect()
    });
    for (pos, tracked_seat) in tracked {
        let id = tracked_seat.id;
        let Some(seat) = host.entity(id) else {
            SEATS.with_borrow_mut(|s| s.remove(&(dim.to_owned(), pos)));
            continue;
        };
        let block_still = level
            .block_state(&*host, pos)
            .and_then(|s| s.block().id(&*host))
            .is_some_and(is_chair);
        let still_ridden = if tracked_seat.rider != 0 {
            host.entity(tracked_seat.rider)
                .and_then(|rider| rider.vehicle(&*host))
                .is_some_and(|vehicle| vehicle.id() == id)
        } else {
            seat_has_passenger(&*host, seat)
        };
        if !block_still || !still_ridden {
            seat.remove(host, RemovalReason::Discarded);
            SEATS.with_borrow_mut(|s| s.remove(&(dim.to_owned(), pos)));
        }
    }

    // 4. Seat mobs that landed on or walked into a free chair.
    let try_mob_sit = |host: &mut dyn ServerHost, pos: [i32; 3], entity_id: u32| {
        if SEATS.with_borrow(|s| s.contains_key(&(dim.to_owned(), pos))) {
            return;
        }
        let Some(ent) = host.entity(entity_id) else { return };
        if host.mob(ent).is_none() || ent.vehicle(&*host).is_some() {
            return;
        }
        let feet = ent.position(&*host).unwrap_or_default();
        let on_ground = ent.on_ground(&*host) == Some(true);
        if !should_mob_sit_on_block(pos, feet, on_ground) {
            return;
        }
        sit_down(host, level, dim, pos, ent);
    };
    let mut landed: Vec<([i32; 3], u32)> = LANDED.with_borrow_mut(|l| {
        let mut mine = Vec::new();
        l.retain(|(d, pos, id)| {
            if d == dim { mine.push((*pos, *id)); false } else { true }
        });
        mine
    });
    landed.sort();
    landed.dedup();
    for (pos, id) in landed {
        try_mob_sit(host, pos, id);
    }
    let mut inside: Vec<([i32; 3], u32)> = INSIDE.with_borrow_mut(|i| {
        let mut mine = Vec::new();
        i.retain(|(d, pos, id)| {
            if d == dim { mine.push((*pos, *id)); false } else { true }
        });
        mine
    });
    inside.sort();
    inside.dedup();
    for (pos, id) in inside {
        try_mob_sit(host, pos, id);
    }

}

/// A rider got off: move it out of the block and drop the sitting pose.
pub fn on_mount(host: &mut dyn ServerHost, event: &mut EntityMountEvent<'_>) -> Flow {
    if event.mounting {
        return Flow::Continue;
    }
    let dim = event.dimension.to_owned();
    let found = SEATS.with_borrow(|s| {
        s.iter()
            .find(|((d, _), seat)| d == &dim && seat.id == event.vehicle)
            .map(|((_, pos), _)| *pos)
    });
    if let Some(pos) = found {
        if let Some(seat) = host.entity(event.vehicle) {
            let _ = seat.teleport_to(host, dismount_at(pos), None);
        }
        if let Some(rider) = host.entity(event.entity)
            && let Some(mob) = host.mob(rider)
        {
            mob.set_in_sitting_pose(host, false);
        }
    }
    Flow::Continue
}

/// A seat entity loaded from disk joins the reclaim list.
pub fn on_entity_join(event: &mut EntityJoinLevelEvent<'_>) -> Flow {
    if event.kind == SEAT_ENTITY {
        LOADED.with_borrow_mut(|l| l.push((event.dimension.to_owned(), event.subject.id())));
    }
    Flow::Continue
}

pub fn clear_on_stop() {
    SEATS.with_borrow_mut(HashMap::clear);
    PENDING_SITS.with_borrow_mut(Vec::clear);
    LOADED.with_borrow_mut(Vec::clear);
    LANDED.with_borrow_mut(Vec::clear);
    INSIDE.with_borrow_mut(Vec::clear);
}

// ---------------------------------------------------------------------------------------------
// Tests

#[cfg(test)]
mod tests {
    use super::*;

    struct World(HashMap<i32, Neighbour>);
    impl ChairWorld for World {
        fn neighbour(&self, steps: i32) -> Neighbour {
            self.0.get(&steps).copied().unwrap_or_default()
        }
    }
    fn chair(facing: usize) -> Neighbour {
        Neighbour { chair: true, facing: Some(facing), ..Default::default() }
    }
    fn world(pairs: &[(i32, Neighbour)]) -> World {
        World(pairs.iter().copied().collect())
    }

    #[test]
    fn only_the_players_own_leashed_mob_sits_for_it() {
        assert!(leashed_sits("minecraft:cow", Some(7), 7));
        assert!(!leashed_sits("minecraft:cow", Some(8), 7));
        assert!(!leashed_sits("minecraft:cow", None, 7));
        assert!(!leashed_sits("minecraft:shulker", Some(7), 7));
    }

    #[test]
    fn a_lone_chair_keeps_both_arms_and_a_full_back() {
        let s = calculate_shape(0, &world(&[]));
        assert_eq!(s, ChairShape::default());
    }

    #[test]
    fn a_chair_behind_makes_the_back_flat() {
        let s = calculate_shape(0, &world(&[(2, chair(0))]));
        assert!(s.back_flat);
        assert!(!s.corner);
    }

    #[test]
    fn a_full_block_behind_makes_the_back_flat() {
        let full = Neighbour { full_collision: true, ..Default::default() };
        assert!(calculate_shape(1, &world(&[(2, full)])).back_flat);
    }

    #[test]
    fn a_chair_on_the_left_drops_the_left_arm_only() {
        let s = calculate_shape(0, &world(&[(1, chair(0))]));
        assert!(!s.left_arm);
        assert!(s.right_arm);
    }

    #[test]
    fn a_chair_on_the_right_drops_the_right_arm_only() {
        let s = calculate_shape(0, &world(&[(-1, chair(0))]));
        assert!(s.left_arm);
        assert!(!s.right_arm);
    }

    #[test]
    fn a_chair_facing_the_side_also_connects() {
        // Left is clockwise (east of north). A chair there facing west (counter-clockwise of
        // north) connects; one facing east does not.
        assert!(!calculate_shape(0, &world(&[(1, chair(3))])).left_arm);
        assert!(calculate_shape(0, &world(&[(1, chair(1))])).left_arm);
    }

    #[test]
    fn an_inverted_corner_neighbour_connects_either_arm() {
        let inverted = Neighbour { chair: true, facing: Some(2), inverted_corner: true, ..Default::default() };
        assert!(!calculate_shape(0, &world(&[(1, inverted)])).left_arm);
        assert!(!calculate_shape(0, &world(&[(-1, inverted)])).right_arm);
    }

    #[test]
    fn a_corner_forms_when_a_front_chair_turns_in_with_one_side_taken() {
        let front = chair(1);
        let left = chair(0);
        let s = calculate_shape(0, &world(&[(0, front), (1, left)]));
        assert!(s.corner);
        assert!(!s.left_arm);
    }

    #[test]
    fn a_corner_needs_front_and_exactly_one_side() {
        let front = chair(1);
        assert!(!calculate_shape(0, &world(&[(0, front)])).corner);
        let left = chair(0);
        let right = chair(0);
        assert!(!calculate_shape(0, &world(&[(0, front), (1, left), (-1, right)])).corner);
    }

    #[test]
    fn a_corner_flats_its_back_against_the_diagonal_neighbour() {
        // Left connects, so the corner is counter-clockwise (west, -1).
        let front = chair(1);
        let left = chair(0);
        let full = Neighbour { full_collision: true, ..Default::default() };
        let s = calculate_shape(0, &world(&[(0, front), (1, left), (-1, full)]));
        assert!(s.corner);
        assert!(s.back_flat);
    }

    #[test]
    fn an_inverted_corner_forms_against_a_crossways_back_chair() {
        let back = chair(1);
        let left = chair(0);
        let s = calculate_shape(0, &world(&[(2, back), (1, left)]));
        assert!(s.inverted_corner);
    }

    #[test]
    fn an_inverted_corner_needs_one_side_and_no_back_corner() {
        let back = chair(1);
        assert!(!calculate_shape(0, &world(&[(2, back)])).inverted_corner);
        let cornered = Neighbour { corner: true, ..chair(1) };
        let left = chair(0);
        assert!(!calculate_shape(0, &world(&[(2, cornered), (1, left)])).inverted_corner);
    }

    #[test]
    fn create_seats_connect_arms() {
        let seat = Neighbour { seat: true, ..Default::default() };
        let s = calculate_shape(0, &world(&[(-1, seat), (1, seat)]));
        assert!(!s.left_arm && !s.right_arm);
    }

    #[test]
    fn facings_cycle_both_ways() {
        for f in 0..4 {
            assert_eq!(counter_clockwise(clockwise(f)), f);
            assert_eq!(facing_name(f), ["north", "east", "south", "west"][f]);
            assert_eq!(facing_index(facing_name(f)), Some(f));
        }
        assert_eq!(clockwise(3), 0);
        assert_eq!(counter_clockwise(0), 3);
    }

    #[test]
    fn dye_items_name_their_chairs() {
        assert_eq!(chair_of_dye_item("minecraft:red_dye"), Some("bits_n_bobs:red_chair".into()));
        assert_eq!(chair_of_dye_item("minecraft:lime_dye"), Some("bits_n_bobs:lime_chair".into()));
        assert_eq!(chair_of_dye_item("minecraft:bone_meal"), None);
        assert_eq!(chair_of_dye_item("create:red_dye"), None);
        for color in DYE_COLORS {
            assert!(is_chair(&chair_of(color)));
        }
        assert!(!is_chair("bits_n_bobs:brass_lamp"));
        assert!(!is_chair("create:red_seat"));
    }

    #[test]
    fn offsets_follow_the_facing() {
        // Facing north: front is north (-z), right is east (+x), back south, left west.
        assert_eq!(offset(0, 0), [0, 0, -1]);
        assert_eq!(offset(0, 1), [1, 0, 0]);
        assert_eq!(offset(0, 2), [0, 0, 1]);
        assert_eq!(offset(0, -1), [-1, 0, 0]);
        // Facing east: front is east.
        assert_eq!(offset(1, 0), [1, 0, 0]);
        assert_eq!(offset(1, -1), [0, 0, -1]);
    }

    #[test]
    fn a_sneaking_or_wrenching_click_passes_before_any_dye() {
        // `SeatBlock.useItemOn`: sneaking passes first, and a wrench is the part's.
        assert!(chair_click_passes(Some("minecraft:red_dye"), true));
        assert!(chair_click_passes(Some("create:wrench"), false));
        assert!(!chair_click_passes(Some("minecraft:red_dye"), false));
        assert!(!chair_click_passes(None, false));
    }

    #[test]
    fn only_shulkers_and_players_stay_off_seats() {
        assert!(can_mob_sit("minecraft:cow"));
        assert!(can_mob_sit("minecraft:zombie"));
        assert!(!can_mob_sit("minecraft:shulker"));
        assert!(!can_mob_sit("minecraft:player"));
    }

    #[test]
    fn a_mob_sits_only_on_the_ground_with_its_feet_in_the_seat() {
        assert!(should_mob_sit_on_block([1, 2, 3], [1.5, 2.0, 3.5], true));
        assert!(!should_mob_sit_on_block([1, 2, 3], [1.5, 2.0, 3.5], false));
        assert!(!should_mob_sit_on_block([1, 2, 3], [1.5, 3.0, 3.5], true));
        assert!(!should_mob_sit_on_block([1, 2, 3], [2.5, 2.0, 3.5], true));
    }

    #[test]
    fn only_a_whole_cube_is_full_collision() {
        let full = mod_api::VoxelShape::try_from_boxes(&[[0.0, 0.0, 0.0, 1.0, 1.0, 1.0]]).unwrap();
        assert!(is_full_collision([0, 0, 0], &full));
        let world = mod_api::VoxelShape::try_from_boxes(&[[3.0, 4.0, 5.0, 4.0, 5.0, 6.0]]).unwrap();
        assert!(is_full_collision([3, 4, 5], &world));
        assert!(!is_full_collision([0, 0, 0], &world));
        let slab = mod_api::VoxelShape::try_from_boxes(&[[0.0, 0.0, 0.0, 1.0, 0.5, 1.0]]).unwrap();
        assert!(!is_full_collision([0, 0, 0], &slab));
        // Two stacked halves cover the cube, so the union is full.
        let two = mod_api::VoxelShape::try_from_boxes(&[
            [0.0, 0.0, 0.0, 1.0, 0.5, 1.0],
            [0.0, 0.5, 0.0, 1.0, 1.0, 1.0],
        ])
        .unwrap();
        assert!(is_full_collision([0, 0, 0], &two));
        let empty = mod_api::VoxelShape::empty();
        assert!(!is_full_collision([0, 0, 0], &empty));
    }

    #[test]
    fn seat_points_sit_at_the_block_bottom_and_dismount_above_it() {
        assert_eq!(seat_anchor([3, 4, 5], "minecraft:cow"), [3.5, 4.0, 5.5]);
        assert_eq!(dismount_at([3, 4, 5]), [3.5, 5.0, 5.5]);
    }

    #[test]
    fn the_seat_offsets_are_creates() {
        // Create's SeatEntity.getCustomEntitySeatOffset list.
        assert_eq!(custom_seat_offset("minecraft:cow"), 0.0);
        assert_eq!(custom_seat_offset("minecraft:slime"), 0.0);
        assert_eq!(custom_seat_offset("minecraft:magma_cube"), 0.0);
        assert_eq!(custom_seat_offset("minecraft:skeleton"), f64::from(1.0f32 / 8.0));
        // A stray is no skeleton, and a cave spider is a spider.
        assert_eq!(custom_seat_offset("minecraft:stray"), 0.0);
        assert_eq!(custom_seat_offset("minecraft:cave_spider"), 1.0 / 8.0);
        assert_eq!(custom_seat_offset("minecraft:spider"), 1.0 / 8.0);
        assert_eq!(custom_seat_offset("minecraft:frog"), f64::from(1.5f32 / 16.0));
        assert_eq!(custom_seat_offset("minecraft:wolf"), f64::from(1.0f32 / 16.0));
        assert_eq!(custom_seat_offset("minecraft:salmon"), f64::from(1.0f32 / 24.0));
        assert_eq!(custom_seat_offset("create:package"), 3.0 / 32.0);
        // The prefix is stripped, so a namespaced skeleton is one.
        assert_eq!(
            custom_seat_offset("minecraft:skeleton"),
            custom_seat_offset("skeleton")
        );
        assert_eq!(seat_anchor([0, 0, 0], "minecraft:skeleton")[1], f64::from(1.0f32 / 8.0));
    }
}
