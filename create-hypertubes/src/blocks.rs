//! The mod's blocks: placement states, wrench interactions, redstone, tube
//! connections and the `tube_path` filler.
//!
//! Ported from `HypertubeBlock`, `HyperEntranceBlock`, `HyperAcceleratorBlock`,
//! `HyperJunctionBlock`, `TubePathBlock` and their shared parents `TubeBlock` and
//! `ActionTubeBlock`.

use crate::block_entities::{
    faces_connectable, mutate_tube, payload_at, tube_at_pos, tube_from_payload,
};
use crate::connection::same_connection_block_pos;
use crate::engine::{JunctionMode, placement_facing, tube_axis_flags};
use crate::math::{Vec3d, direction_from_name, horizontal_facing, relative};
use crate::state::{AttachmentKind, TubeKind, TubeState};
use mod_api::{
    BlockPart, BlockState, BlockUpdateFlags, Direction, Host, HostBlockStates, HostSide,
    InteractionResult, ItemStack, LevelHost, LevelRef, LevelWriteHost, NeighborChangedEvent,
    Registrar, ServerHost, SoundSource, UseItemOnEvent,
};

pub const HYPERTUBE: &str = "create_hypertube:hypertube";
pub const ENTRANCE: &str = "create_hypertube:hypertube_entrance";
pub const ACCELERATOR: &str = "create_hypertube:hypertube_accelerator";
pub const JUNCTION: &str = "create_hypertube:hypertube_junction";
pub const TUBE_PATH: &str = "create_hypertube:tube_path";

/// `Block.UPDATE_NEIGHBORS | Block.UPDATE_CLIENTS`, Java's flag 3.
pub const UPDATE: BlockUpdateFlags = BlockUpdateFlags::from_bits_retain(3);

/// Register the block parts.
pub fn register(r: &mut dyn Registrar) {
    for block in [HYPERTUBE, ENTRANCE, ACCELERATOR, JUNCTION, TUBE_PATH] {
        let key = r.block_key(block);
        match block {
            HYPERTUBE => r.block_part(key, HypertubePart),
            ENTRANCE => r.block_part(key, EntrancePart),
            ACCELERATOR => r.block_part(key, AcceleratorPart),
            JUNCTION => r.block_part(key, JunctionPart),
            _ => r.block_part(key, TubePathPart),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

pub fn property(state: BlockState, host: &dyn Host, name: &str) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

fn bool_property(state: BlockState, host: &dyn Host, name: &str) -> bool {
    property(state, host, name).as_deref() == Some("true")
}

fn property_of_level(state: BlockState, host: &dyn LevelHost, name: &str) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, name)
        .ok()
        .flatten()
        .map(str::to_owned)
}

fn bool_of_level(state: BlockState, host: &dyn LevelHost, name: &str) -> bool {
    property_of_level(state, host, name).as_deref() == Some("true")
}

fn facing_of_level(state: BlockState, host: &dyn LevelHost) -> Direction {
    property_of_level(state, host, "facing")
        .and_then(|name| direction_from_name(&name))
        .unwrap_or(Direction::North)
}

fn direction_from_normal(normal: [i32; 3]) -> Option<Direction> {
    Direction::ALL
        .into_iter()
        .find(|direction| direction.normal() == normal)
}

/// Apply several properties and write the state once.
pub fn set_state_props(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    props: &[(&str, &str)],
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut new_state = state;
    for (name, value) in props {
        new_state = new_state.with(&facts, name, value).ok()?;
    }
    if new_state == state {
        return Some(new_state);
    }
    level.set_block(host, pos, new_state, UPDATE).ok()?;
    Some(new_state)
}

pub fn set_prop(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    name: &str,
    value: &str,
) -> Option<BlockState> {
    set_state_props(host, level, pos, state, &[(name, value)])
}

/// `with_props` for a LevelHost (read-only metadata).
fn with_props_level(
    state: BlockState,
    host: &dyn LevelHost,
    props: &[(&str, &str)],
) -> Option<BlockState> {
    let facts = host.block_states();
    let mut result = state;
    for (name, value) in props {
        result = result.with(&facts, name, value).ok()?;
    }
    Some(result)
}

/// The player's placement facing from the placement source.
fn placement_direction(context: &mod_api::PlacementContext) -> Option<Direction> {
    match context.source {
        mod_api::PlacementSource::Player { yaw, pitch, .. } => {
            Some(placement_facing(pitch, horizontal_facing(yaw)))
        }
        mod_api::PlacementSource::Directional { direction } => Some(direction),
        _ => None,
    }
}

/// `ActionTubeBlock.canPlaceAttachment`, per block kind.
pub fn can_place_attachment(kind: TubeKind, facing: Direction, side: Direction) -> bool {
    match kind {
        TubeKind::Junction => side != facing || side == Direction::Down || side == Direction::Up,
        _ => side != facing && side != facing.opposite(),
    }
}

/// Update the plain tube's block state from its saved connections
/// (`HypertubeBlock.getStateFromBlockEntity`).
pub fn refresh_tube_state(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
) {
    let Some(payload) = payload_at_host(&*host, level, pos) else {
        return;
    };
    let Some(kind) = level
        .block_state(&*host, pos)
        .and_then(|state| state.block().id(&*host))
        .and_then(TubeKind::from_block_id)
    else {
        return;
    };
    let tube = tube_from_payload(&payload, pos, kind);
    let mut directions = Vec::new();
    for connection in tube.connections() {
        if let Some(simple) = same_connection_block_pos(&connection, pos) {
            directions.push(simple.direction);
        }
    }
    let connected = !directions.is_empty();
    let (ns, ew, ud, connected) = tube_axis_flags(&directions, connected);
    let _ = set_state_props(
        host,
        level,
        pos,
        state,
        &[
            ("north_south", if ns { "true" } else { "false" }),
            ("east_west", if ew { "true" } else { "false" }),
            ("up_down", if ud { "true" } else { "false" }),
            ("connected", if connected { "true" } else { "false" }),
        ],
    );
}

/// Flip a connection's tube sampling. `face` limits it to one face when given;
/// with no match every Bezier is flipped.
fn flip_segments(tube: &mut TubeState, pos: [i32; 3], face: Option<Direction>) -> bool {
    let mut flipped = false;
    for slot in &mut tube.connections {
        let Some(connection) = slot else {
            continue;
        };
        let matches_face = match same_connection_block_pos(connection, pos) {
            Some(simple) => face.is_none_or(|face| face == simple.direction),
            None => face.is_none(),
        };
        if !matches_face {
            continue;
        }
        if let crate::connection::Connection::Bezier(bezier) = connection {
            bezier.flip_tube_segments();
            flipped = true;
        }
    }
    flipped
}

fn play_rotate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let center = crate::math::center(pos);
    level.play_sound(
        host,
        "create:wrench_rotate",
        center.to_array(),
        SoundSource::Blocks,
        1.0,
        1.0,
        None,
    );
}

fn play_remove(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let center = crate::math::center(pos);
    level.play_sound(
        host,
        "create:wrench_remove",
        center.to_array(),
        SoundSource::Blocks,
        1.0,
        1.0,
        None,
    );
}

/// Give a stack to a player, as `Inventory.placeItemBackInInventory` does.
fn give(host: &mut dyn ServerHost, player: mod_api::PlayerRef, stack: ItemStack) {
    let _ = player.give_stack(host, stack);
}

/// The block's own item stack.
fn block_item(host: &dyn Host, block: mod_api::BlockKey, count: u32) -> Option<ItemStack> {
    let item = host.block_item(block)?;
    ItemStack::new(item, count)
}

fn hypertube_stack(host: &dyn Host, count: u32) -> Option<ItemStack> {
    let id = mod_api::Identifier::parse("create_hypertube:hypertube").ok()?;
    let item = host.item_key(&id)?;
    ItemStack::new(item, count)
}

/// The item stacks of a tube's attachments, upstream `ActionTubeBlock.dropBlockToPlayer`.
fn attachment_items(host: &dyn Host, tube: &TubeState) -> Vec<ItemStack> {
    let mut stacks = Vec::new();
    for direction in tube.attachment_directions() {
        let Some(attachment) = tube.attachment(direction) else {
            continue;
        };
        let id = match attachment {
            AttachmentKind::RedstoneDetector => {
                "create_hypertube:redstone_detector_tube_attachment"
            }
            AttachmentKind::TubeScanner => "create_hypertube:tube_scanner_attachment",
        };
        if let Ok(identifier) = mod_api::Identifier::parse(id)
            && let Some(item) = host.item_key(&identifier)
            && let Some(stack) = ItemStack::new(item, 1)
        {
            stacks.push(stack);
        }
    }
    stacks
}

/// Break a tube's connections: remove the filler along each curve, clear the
/// far end's stored endpoint and return the curve lengths in blocks. Upstream
/// `TubeBlockEntity.blockBroken` / `ITubeConnectionEntity.blockBroken`.
fn break_connections(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    let Some(tube) = tube_at_host(&*host, level, pos) else {
        return 0;
    };
    let mut total = 0;
    for connection in tube.connections() {
        let resolved = match &connection {
            crate::connection::Connection::Bezier(bezier) => Some(bezier.clone()),
            crate::connection::Connection::Simple(simple) => {
                tube_at_host(&*host, level, simple.pos)
                    .and_then(|other| other.this_connection_from(*simple))
                    .and_then(|connection| match connection {
                        crate::connection::Connection::Bezier(bezier) => Some(bezier),
                        _ => None,
                    })
            }
        };
        if let Some(bezier) = &resolved {
            total += bezier.distance() as i32;
            crate::filler::remove(host, level, bezier);
        }
        let (other_pos, clear_with) = match &connection {
            crate::connection::Connection::Bezier(bezier) => {
                if bezier.to.is_some_and(|to| to.pos == pos) {
                    (bezier.from.pos, connection.clone())
                } else if let Some(to) = bezier.to {
                    (to.pos, crate::connection::Connection::Simple(bezier.from))
                } else {
                    continue;
                }
            }
            crate::connection::Connection::Simple(simple) => {
                let Some(bezier) = resolved.clone() else {
                    continue;
                };
                (simple.pos, crate::connection::Connection::Bezier(bezier))
            }
        };
        mutate_tube(host, level, other_pos, |other| {
            other.clear_connection(&clear_with);
        });
    }
    total
}

/// Give the extra tubes a broken connection's curve lengths account for, plus
/// the block's own item when wrenched.
fn wrench_drops(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    player: mod_api::PlayerRef,
    kind: TubeKind,
) {
    let creative = player.is_creative(&*host).unwrap_or(false);
    let (give_block_item, give_tubes, give_attachments) = wrench_rewards(kind, creative);
    let attachments = if give_attachments {
        tube_at_host(&*host, level, pos)
            .map(|tube| attachment_items(&*host, &tube))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    // Upstream still clears the far end and the filler in creative.
    let distance = break_connections(host, level, pos);
    if give_tubes
        && distance > 0
        && let Some(stack) = hypertube_stack(&*host, distance as u32)
    {
        give(host, player, stack);
    }
    // A wrenched hypertube gets one extra tube; other blocks get their item.
    if give_tubes && kind == TubeKind::Hypertube {
        if let Some(stack) = hypertube_stack(&*host, 1) {
            give(host, player, stack);
        }
    } else if give_block_item && let Some(stack) = block_item(&*host, state.block(), 1) {
        give(host, player, stack);
    }
    for stack in attachments {
        give(host, player, stack);
    }
}

/// What a sneak-wrench gives: `(block item, curve tubes, attachments)`.
/// Upstream `TubeBlock.playerWillDestroy` gives the block item of a wrenched
/// non-hypertube even in creative, but no tubes or attachments there.
pub fn wrench_rewards(kind: TubeKind, creative: bool) -> (bool, bool, bool) {
    if creative {
        (kind != TubeKind::Hypertube, false, false)
    } else {
        (true, true, true)
    }
}

/// The live payload of the block entity at `pos`, through a Host.
pub fn payload_at_host(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<mod_api::Compound> {
    let entity = host.block_entity(level, pos)?;
    entity.data(host)
}

/// The tube state at `pos`, through a Host.
fn tube_at_host(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<TubeState> {
    let kind = TubeKind::from_block_id(level.block_state(host, pos)?.block().id(host)?)?;
    if kind == TubeKind::Path {
        return None;
    }
    Some(tube_from_payload(
        &payload_at_host(host, level, pos)?,
        pos,
        kind,
    ))
}

/// Remove a block as a sneaking wrench does: drops are given, no loot table.
fn wrench_remove(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    player: mod_api::PlayerRef,
    kind: TubeKind,
) -> InteractionResult {
    wrench_drops(host, level, pos, state, player, kind);
    let entity = player.entity();
    let _ = level.destroy_block(host, pos, false, None, Some(entity), false);
    play_remove(host, level, pos);
    InteractionResult::Success
}

/// `AllItems.WRENCH` or a wrench another mod registered (`create::api::wrench`).
fn is_wrench(host: &dyn Host, stack: &mod_api::ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:wrench");
}

/// Handle Create's wrench, or another mod's registered one, on a mod tube block, returning `None` when the click
/// is not the wrench's.
fn wrench_click(
    host: HostSide<'_>,
    event: &mut UseItemOnEvent<'_>,
    kind: TubeKind,
) -> Option<InteractionResult> {
    let click = event.click;
    let stack = click.stack?;
    let held = host_of(&host);
    if !is_wrench(held, stack) {
        return None;
    }
    let face = direction_from_normal(click.hit.face)?;
    let HostSide::Server(host) = host else {
        return Some(InteractionResult::Success);
    };
    let level = host.level(click.dimension.key().id())?;
    let player = host.player(click.player)?;
    let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);
    if sneaking {
        return Some(wrench_remove(
            host,
            level,
            click.pos,
            event.state,
            player,
            kind,
        ));
    }
    let handled = match kind {
        TubeKind::Hypertube => wrench_hypertube(host, level, click.pos, event.state, face),
        TubeKind::Entrance => wrench_entrance(host, level, click.pos, event.state, face, player),
        TubeKind::Accelerator => {
            wrench_accelerator(host, level, click.pos, event.state, face, player)
        }
        TubeKind::Junction => wrench_junction(host, level, click.pos, event.state, face, player),
        TubeKind::Path => return None,
    };
    if handled {
        play_rotate(host, level, click.pos);
        Some(InteractionResult::Success)
    } else {
        Some(InteractionResult::Pass)
    }
}

fn wrench_hypertube(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    face: Direction,
) -> bool {
    if bool_property(state, &*host, "connected") {
        let updated = mutate_tube(host, level, pos, |tube| {
            if !flip_segments(tube, pos, Some(face)) {
                flip_segments(tube, pos, None);
            }
        });
        if updated.is_some() {
            refresh_tube_state(host, level, pos, state);
            return true;
        }
        return false;
    }
    // Rotate the axis: east-west, then up-down, then north-south, then the
    // clicked face.
    let (ns, ew, ud) = (
        bool_property(state, &*host, "north_south"),
        bool_property(state, &*host, "east_west"),
        bool_property(state, &*host, "up_down"),
    );
    let (ns, ew, ud) = if ew {
        (false, false, true)
    } else if ud {
        (true, false, false)
    } else if ns {
        (false, true, false)
    } else {
        let (ns, ew, ud, _) = tube_axis_flags(&[face], false);
        (ns, ew, ud)
    };
    set_state_props(
        host,
        level,
        pos,
        state,
        &[
            ("north_south", if ns { "true" } else { "false" }),
            ("east_west", if ew { "true" } else { "false" }),
            ("up_down", if ud { "true" } else { "false" }),
        ],
    )
    .is_some()
}

fn remove_attachment(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
    player: mod_api::PlayerRef,
    attachment: AttachmentKind,
) {
    mutate_tube(host, level, pos, |tube| {
        tube.set_attachment(face, None);
    });
    if !player.is_creative(&*host).unwrap_or(false) {
        let id = match attachment {
            AttachmentKind::RedstoneDetector => {
                "create_hypertube:redstone_detector_tube_attachment"
            }
            AttachmentKind::TubeScanner => "create_hypertube:tube_scanner_attachment",
        };
        if let Ok(identifier) = mod_api::Identifier::parse(id)
            && let Some(item) = host.item_key(&identifier)
            && let Some(stack) = ItemStack::new(item, 1)
        {
            give(host, player, stack);
        }
    }
    play_remove(host, level, pos);
}

fn wrench_entrance(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    face: Direction,
    player: mod_api::PlayerRef,
) -> bool {
    if let Some(attachment) = tube_at_host(host, level, pos).and_then(|tube| tube.attachment(face))
    {
        remove_attachment(host, level, pos, face, player, attachment);
        return true;
    }
    if mutate_tube(host, level, pos, |tube| {
        flip_segments(tube, pos, Some(face));
    })
    .is_some_and(|tube| tube.connection_in_direction(pos, face).is_some())
    {
        return true;
    }
    let locked = bool_property(state, &*host, "locked");
    let changed = set_prop(
        host,
        level,
        pos,
        state,
        "locked",
        if locked { "false" } else { "true" },
    )
    .is_some();
    if changed {
        let message = if locked {
            "block.hypertube.hyper_entrance.automatic_lock"
        } else {
            "block.hypertube.hyper_entrance.manual_lock"
        };
        let _ = player.action_bar(host, mod_api::Text::translate(message, Vec::new()));
    }
    changed
}

fn wrench_accelerator(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    face: Direction,
    player: mod_api::PlayerRef,
) -> bool {
    if let Some(attachment) = tube_at_host(host, level, pos).and_then(|tube| tube.attachment(face))
    {
        remove_attachment(host, level, pos, face, player, attachment);
        return true;
    }
    if mutate_tube(host, level, pos, |tube| {
        flip_segments(tube, pos, Some(face));
    })
    .is_some_and(|tube| tube.connection_in_direction(pos, face).is_some())
    {
        return true;
    }
    let accelerate = bool_property(state, &*host, "accelerate");
    let changed = set_prop(
        host,
        level,
        pos,
        state,
        "accelerate",
        if accelerate { "false" } else { "true" },
    )
    .is_some();
    if changed {
        let message = if accelerate {
            "block.hypertube.hyper_accelerator.brake_mode"
        } else {
            "block.hypertube.hyper_accelerator.accelerate_mode"
        };
        let _ = player.action_bar(host, mod_api::Text::translate(message, Vec::new()));
    }
    changed
}

fn wrench_junction(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    face: Direction,
    player: mod_api::PlayerRef,
) -> bool {
    let tube = tube_at_host(host, level, pos);
    let attachment = tube.as_ref().and_then(|tube| tube.attachment(face));
    let has_connection = tube
        .as_ref()
        .is_some_and(|tube| tube.connection_in_direction(pos, face).is_some());
    match junction_wrench_action(attachment.is_some(), has_connection) {
        JunctionWrench::Attachment => {
            if let Some(attachment) = attachment {
                remove_attachment(host, level, pos, face, player, attachment);
            }
            true
        }
        JunctionWrench::Flip => mutate_tube(host, level, pos, |tube| {
            flip_segments(tube, pos, Some(face));
        })
        .is_some(),
        JunctionWrench::Mode => {
            let mode = property(state, &*host, "junction_mode")
                .and_then(|name| JunctionMode::from_name(&name))
                .unwrap_or(JunctionMode::Automatic)
                .wrenched();
            set_prop(host, level, pos, state, "junction_mode", mode.name()).is_some()
        }
    }
}

/// What a wrench click on a junction does, in upstream's order
/// (`ActionTubeBlock.onWrenched` first removes the clicked face's attachment,
/// then `HyperJunctionBlock.onWrenched` flips the connection there or cycles
/// the mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JunctionWrench {
    Attachment,
    Flip,
    Mode,
}

pub fn junction_wrench_action(has_attachment: bool, has_connection: bool) -> JunctionWrench {
    if has_attachment {
        JunctionWrench::Attachment
    } else if has_connection {
        JunctionWrench::Flip
    } else {
        JunctionWrench::Mode
    }
}

fn host_of<'a>(side: &'a HostSide<'_>) -> &'a dyn Host {
    match side {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

fn level_host_of<'a>(side: &'a mod_api::LevelSide<'_>) -> &'a dyn LevelHost {
    match side {
        mod_api::LevelSide::Server(host) => *host,
        mod_api::LevelSide::Client(host) => *host,
    }
}

// ---------------------------------------------------------------------------
// Hypertube
// ---------------------------------------------------------------------------

struct HypertubePart;

#[mod_api::sunrise_part]
impl BlockPart for HypertubePart {
    fn state_for_placement(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let host = level_host_of(&level);
        let context = event.context;
        let pos = [context.pos.x, context.pos.y, context.pos.z];
        // A neighbour with a connectable face toward this position sets the axis.
        for direction in Direction::ALL {
            let neighbour = relative(pos, direction);
            if faces_connectable(host, neighbour)
                .is_some_and(|faces| faces.contains(&direction.opposite()))
            {
                let (ns, ew, ud, _) = tube_axis_flags(&[direction], true);
                return Some(Some(with_props_level(
                    event.state,
                    host,
                    &[
                        ("north_south", if ns { "true" } else { "false" }),
                        ("east_west", if ew { "true" } else { "false" }),
                        ("up_down", if ud { "true" } else { "false" }),
                        ("connected", "true"),
                    ],
                )?));
            }
        }
        let Some(facing) = placement_direction(context) else {
            return Some(Some(with_props_level(
                event.state,
                host,
                &[
                    ("north_south", "false"),
                    ("east_west", "false"),
                    ("up_down", "false"),
                    ("connected", "false"),
                ],
            )?));
        };
        let (ns, ew, ud, _) = tube_axis_flags(&[facing], false);
        Some(Some(with_props_level(
            event.state,
            host,
            &[
                ("north_south", if ns { "true" } else { "false" }),
                ("east_west", if ew { "true" } else { "false" }),
                ("up_down", if ud { "true" } else { "false" }),
                ("connected", "false"),
            ],
        )?))
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(tube) = tube_at_pos(&*level, pos) else {
            return;
        };
        let mut directions = Vec::new();
        for connection in tube.connections() {
            if let Some(simple) = same_connection_block_pos(&connection, pos) {
                directions.push(simple.direction);
            }
        }
        let connected = !directions.is_empty();
        let (ns, ew, ud, connected) = tube_axis_flags(&directions, connected);
        let mut new_state = event.state;
        for (name, value) in [
            ("north_south", if ns { "true" } else { "false" }),
            ("east_west", if ew { "true" } else { "false" }),
            ("up_down", if ud { "true" } else { "false" }),
            ("connected", if connected { "true" } else { "false" }),
        ] {
            let Some(next) = level.state_with_property(new_state, name, value) else {
                return;
            };
            new_state = next;
        }
        if new_state != event.state {
            let _ = level.set_block(pos, new_state, UPDATE);
        }
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        wrench_click(host, event, TubeKind::Hypertube)
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::SetPlacedByEvent<'_>) {
        crate::items::placed_by(host, event);
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        destroyed_by_player(host, event);
        None
    }
}

/// `TubeBlock.playerWillDestroy`: refund the tubes of the connections, then let
/// the block's loot table run.
fn destroyed_by_player(
    host: &mut dyn ServerHost,
    event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
) {
    let Some(player) = host.player(event.player) else {
        return;
    };
    let Some(level) = player.level(&*host) else {
        return;
    };
    let creative = player.is_creative(&*host).unwrap_or(false);
    // Upstream's playerWillDestroy always runs blockBroken (the filler is
    // removed and the far end cleared); only the item drops are gated on
    // creative.
    let attachments = if creative {
        Vec::new()
    } else {
        tube_at_host(&*host, level, event.pos)
            .map(|tube| attachment_items(&*host, &tube))
            .unwrap_or_default()
    };
    let distance = break_connections(host, level, event.pos);
    if creative {
        return;
    }
    let mut drops = attachments;
    if distance > 0
        && let Some(stack) = hypertube_stack(&*host, distance as u32)
    {
        drops.push(stack);
    }
    for stack in drops {
        let _ = level.spawn_item_with_motion(
            host,
            f64::from(event.pos[0]) + 0.5,
            f64::from(event.pos[1]) + 0.5,
            f64::from(event.pos[2]) + 0.5,
            stack,
            [0.0, 0.0, 0.0],
            10,
        );
    }
}

/// `Block.rotate`/`Block.mirror` for a facing block.
fn rotate_facing(context: &dyn mod_api::WorldgenHost, event: &mut mod_api::RotateEvent<'_>) {
    let Some(facing) = context
        .state_property(event.state, "facing")
        .and_then(|name| direction_from_name(&name))
    else {
        return;
    };
    let rotated = crate::engine::rotate_direction(facing, event.rotation);
    if let Some(state) =
        context.state_with_property(event.state, "facing", crate::math::direction_name(rotated))
    {
        *event.rotated = state;
    }
}

/// `Block.mirror` for a facing block.
fn mirror_facing(context: &dyn mod_api::WorldgenHost, event: &mut mod_api::MirrorEvent<'_>) {
    let Some(facing) = context
        .state_property(event.state, "facing")
        .and_then(|name| direction_from_name(&name))
    else {
        return;
    };
    let mirrored = crate::engine::mirror_direction(facing, event.mirror);
    if let Some(state) =
        context.state_with_property(event.state, "facing", crate::math::direction_name(mirrored))
    {
        *event.mirrored = state;
    }
}

/// `ActionTubeBlock.canConnectRedstone`: wire reaches a face with an attachment.
fn redstone_wire_connects(
    level: &dyn LevelHost,
    event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    kind: TubeKind,
) {
    let Some(direction) = event.direction else {
        return;
    };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let facing = facing_of_level(event.state, level);
    if !can_place_attachment(kind, facing, direction) {
        return;
    }
    if tube_at_pos_pos(level, pos)
        .is_some_and(|tube| tube.attachment_directions().contains(&direction.opposite()))
    {
        event.connected = true;
    }
}

// ---------------------------------------------------------------------------
// Entrance
// ---------------------------------------------------------------------------

struct EntrancePart;

#[mod_api::sunrise_part]
impl BlockPart for EntrancePart {
    fn state_for_placement(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let host = level_host_of(&level);
        let context = event.context;
        let facing = placement_direction(context).unwrap_or_else(|| context.face.opposite());
        let front = relative(
            [context.pos.x, context.pos.y, context.pos.z],
            facing.opposite(),
        );
        let in_front = host
            .collision_shape(front)
            .is_some_and(|shape| !shape.is_empty());
        Some(Some(with_props_level(
            event.state,
            host,
            &[
                ("facing", crate::math::direction_name(facing)),
                ("open", "false"),
                ("locked", "true"),
                (
                    "has_block_in_front",
                    if in_front { "true" } else { "false" },
                ),
            ],
        )?))
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        wrench_click(host, event, TubeKind::Entrance)
    }

    fn tick_block(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut mod_api::TickBlockEvent,
    ) -> mod_api::Flow {
        reset_power(level, event)
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        action_tube_signal(level, event);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        // `HyperEntranceBlock.updateInFrontProperty`, moved from the read-only
        // onNeighborChange hook (the SDK's is a level view) to this writable one.
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let facing = facing_of_level(event.state, level);
        let front = relative(pos, facing.opposite());
        let in_front = level
            .collision_shape(front)
            .is_some_and(|shape| !shape.is_empty());
        if in_front != bool_of_level(event.state, level, "has_block_in_front") {
            let _ = level.set_block_property(
                pos,
                "has_block_in_front",
                if in_front { "true" } else { "false" },
                UPDATE,
            );
        }
        action_tube_neighbor(level, event, TubeKind::Entrance);
    }

    fn should_redstone_wire_connect_to(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        redstone_wire_connects(level, event, TubeKind::Entrance);
    }

    fn rotate(&self, context: &dyn mod_api::WorldgenHost, event: &mut mod_api::RotateEvent<'_>) {
        rotate_facing(context, event);
    }

    fn mirror(&self, context: &dyn mod_api::WorldgenHost, event: &mut mod_api::MirrorEvent<'_>) {
        mirror_facing(context, event);
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        destroyed_by_player(host, event);
        None
    }
}

/// `ActionTubeBlock.tick`: a scanner's power pulse resets to 0.
fn reset_power(
    level: &mut dyn LevelWriteHost,
    event: &mut mod_api::TickBlockEvent,
) -> mod_api::Flow {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let power = property_of_level(event.state, level, "power")
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);
    if power > 0 {
        let _ = level.set_block_property(pos, "power", "0", UPDATE);
    }
    mod_api::Flow::Continue
}

/// `ActionTubeBlock.getSignal`: the POWER property, when an emitting attachment
/// faces `event.face`.
fn action_tube_signal(level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
    let power = property_of_level(event.state, level, "power")
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);
    if power <= 0 {
        return;
    }
    let side = event.face.opposite();
    let Some(tube) = tube_at_pos_pos(level, [event.pos.x, event.pos.y, event.pos.z]) else {
        return;
    };
    if tube
        .attachment(side)
        .is_some_and(AttachmentKind::emits_redstone)
    {
        event.signal = power;
    }
}

fn tube_at_pos_pos(level: &dyn LevelHost, pos: [i32; 3]) -> Option<TubeState> {
    let state = level.block_state(pos)?;
    let kind = TubeKind::from_block_id(level.state_block(state)?)?;
    if kind == TubeKind::Path {
        return None;
    }
    Some(tube_from_payload(&payload_at(level, pos)?, pos, kind))
}

/// `ActionTubeBlock.neighborChanged`: a redstone edge toggles the block's own
/// property and schedules the pulse reset.
fn action_tube_neighbor(
    level: &mut dyn LevelWriteHost,
    event: &mut NeighborChangedEvent,
    kind: TubeKind,
) {
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let state = event.state;
    let Some(tube) = tube_at_pos_pos(level, pos) else {
        return;
    };
    let no_emit = tube.attachment_directions_no_emit();
    let has_signal = no_emit.into_iter().any(|direction| {
        level
            .signal(relative(pos, direction), direction)
            .unwrap_or(0)
            > 0
    });
    let powered = bool_of_level(state, level, "powered");
    if has_signal && !powered {
        let _ = level.schedule_block_tick(pos, state.block(), 4);
        if let Some(new_state) = toggled_state(state, level, kind)
            .and_then(|state| level.state_with_property(state, "powered", "true"))
        {
            let _ = level.set_block(pos, new_state, UPDATE);
        }
        let _ = level.play_sound(
            "create:wrench_rotate",
            crate::math::center(pos).to_array(),
            SoundSource::Blocks,
            1.0,
            1.0,
        );
    } else if !has_signal && powered {
        if let Some(new_state) = toggled_state(state, level, kind)
            .and_then(|state| level.state_with_property(state, "powered", "false"))
        {
            let _ = level.set_block(pos, new_state, UPDATE);
        }
        let _ = level.play_sound(
            "create:wrench_rotate",
            crate::math::center(pos).to_array(),
            SoundSource::Blocks,
            1.0,
            1.0,
        );
    }
}

/// `ActionTubeBlock.onNeighborUpdate`: the property a redstone edge toggles.
fn toggled_state(state: BlockState, host: &dyn LevelHost, kind: TubeKind) -> Option<BlockState> {
    let (property, value) = match kind {
        TubeKind::Entrance => {
            let current = bool_of_level(state, host, "locked");
            ("locked", if current { "false" } else { "true" })
        }
        TubeKind::Accelerator => {
            let current = bool_of_level(state, host, "accelerate");
            ("accelerate", if current { "false" } else { "true" })
        }
        TubeKind::Junction => {
            let mode = property_of_level(state, host, "junction_mode")
                .and_then(|name| JunctionMode::from_name(&name))
                .unwrap_or(JunctionMode::Automatic);
            let next = if mode == JunctionMode::Automatic {
                JunctionMode::ForcedContinue
            } else if mode == JunctionMode::ForcedContinue {
                JunctionMode::ForcedCenter
            } else {
                JunctionMode::ForcedContinue
            };
            ("junction_mode", next.name())
        }
        _ => return None,
    };
    host.state_with_property(state, property, value)
}

// ---------------------------------------------------------------------------
// Accelerator
// ---------------------------------------------------------------------------

struct AcceleratorPart;

#[mod_api::sunrise_part]
impl BlockPart for AcceleratorPart {
    fn state_for_placement(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let host = level_host_of(&level);
        let context = event.context;
        let facing = placement_direction(context).unwrap_or_else(|| context.face.opposite());
        Some(Some(with_props_level(
            event.state,
            host,
            &[
                ("facing", crate::math::direction_name(facing)),
                ("open", "false"),
            ],
        )?))
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        wrench_click(host, event, TubeKind::Accelerator)
    }

    fn tick_block(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut mod_api::TickBlockEvent,
    ) -> mod_api::Flow {
        reset_power(level, event)
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        action_tube_signal(level, event);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        action_tube_neighbor(level, event, TubeKind::Accelerator);
    }

    fn should_redstone_wire_connect_to(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        redstone_wire_connects(level, event, TubeKind::Accelerator);
    }

    fn rotate(&self, context: &dyn mod_api::WorldgenHost, event: &mut mod_api::RotateEvent<'_>) {
        rotate_facing(context, event);
    }

    fn mirror(&self, context: &dyn mod_api::WorldgenHost, event: &mut mod_api::MirrorEvent<'_>) {
        mirror_facing(context, event);
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        destroyed_by_player(host, event);
        None
    }
}

// ---------------------------------------------------------------------------
// Junction
// ---------------------------------------------------------------------------

struct JunctionPart;

#[mod_api::sunrise_part]
impl BlockPart for JunctionPart {
    fn state_for_placement(
        &self,
        level: mod_api::LevelSide<'_>,
        event: &mut mod_api::StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let host = level_host_of(&level);
        let context = event.context;
        let facing = match context.source {
            mod_api::PlacementSource::Player { yaw, .. } => horizontal_facing(yaw).opposite(),
            mod_api::PlacementSource::Directional { direction } => direction.opposite(),
            _ => context.face.opposite(),
        };
        Some(Some(with_props_level(
            event.state,
            host,
            &[
                ("facing", crate::math::direction_name(facing)),
                ("open", "false"),
                ("junction_mode", "automatic"),
            ],
        )?))
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        wrench_click(host, event, TubeKind::Junction)
    }

    fn tick_block(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut mod_api::TickBlockEvent,
    ) -> mod_api::Flow {
        reset_power(level, event)
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut mod_api::BlockSignalEvent) {
        action_tube_signal(level, event);
    }

    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        action_tube_neighbor(level, event, TubeKind::Junction);
    }

    fn should_redstone_wire_connect_to(
        &self,
        level: &dyn LevelHost,
        event: &mut mod_api::ShouldRedstoneWireConnectToEvent,
    ) {
        redstone_wire_connects(level, event, TubeKind::Junction);
    }

    fn rotate(&self, context: &dyn mod_api::WorldgenHost, event: &mut mod_api::RotateEvent<'_>) {
        rotate_facing(context, event);
    }

    fn mirror(&self, context: &dyn mod_api::WorldgenHost, event: &mut mod_api::MirrorEvent<'_>) {
        mirror_facing(context, event);
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        destroyed_by_player(host, event);
        None
    }
}

// ---------------------------------------------------------------------------
// Tube path filler
// ---------------------------------------------------------------------------

struct TubePathPart;

#[mod_api::sunrise_part]
impl BlockPart for TubePathPart {
    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if !is_wrench(host_of(&host), stack) {
            return None;
        }
        let face = direction_from_normal(click.hit.face);
        let _ = face;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);
        if sneaking {
            sever_path(host, level, click.pos, player, true);
            play_remove(host, level, click.pos);
            return Some(InteractionResult::Success);
        }
        if let Some((owner, connection)) = owner_bezier(&*host, level, click.pos)
            && let Some(dimension) = level.dimension().id(&*host).map(str::to_owned)
        {
            let mut touched = false;
            crate::block_entities::with_server(&dimension, owner, |stored| {
                if let Some(tube) = stored.as_tube_mut() {
                    for slot in &mut tube.connections {
                        let Some(stored) = slot else {
                            continue;
                        };
                        if !stored.is_same_connection(&connection) {
                            continue;
                        }
                        if let crate::connection::Connection::Bezier(bezier) = stored {
                            bezier.flip_tube_segments();
                            touched = true;
                        }
                    }
                }
            });
            if touched && let Some(tube) = crate::block_entities::server_tube(&dimension, owner) {
                crate::travel_runtime::persist_tube(host, level, owner, &tube);
                play_rotate(host, level, click.pos);
            }
        }
        Some(InteractionResult::Success)
    }

    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let Some(player) = host.player(event.player) else {
            return None;
        };
        let Some(level) = player.level(&*host) else {
            return None;
        };
        sever_path(host, level, event.pos, player, false);
        None
    }
}

/// The owner of the filler at `pos`, from its saved payload.
fn server_path_owner(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let entity = host.block_entity(level, pos)?;
    let data = entity.data(host)?;
    crate::state::read_path(&data, pos).owner
}

/// `TubeFiller.ownerBezier`: the curve of the owner that passes through `filler`,
/// else the owner's first curve starting there.
fn owner_bezier(
    host: &dyn Host,
    level: LevelRef,
    filler: [i32; 3],
) -> Option<([i32; 3], crate::connection::Connection)> {
    let owner = server_path_owner(host, level, filler)?;
    let tube = tube_at_host(host, level, owner)?;
    let candidates: Vec<(crate::connection::Connection, Vec<Vec3d>)> = tube
        .connections()
        .into_iter()
        .filter_map(|connection| {
            let bezier = connection.this_entrance_connection()?;
            if bezier.from.pos != owner {
                return None;
            }
            let points = bezier.bezier_points(owner);
            Some((connection, points))
        })
        .collect();
    let points: Vec<Vec<Vec3d>> = candidates
        .iter()
        .map(|(_, points)| points.clone())
        .collect();
    let index = crate::collision::owning_curve(&points, filler)?;
    Some((owner, candidates[index].0.clone()))
}

/// Clear a filler's owning connection: remove the filler blocks and tell both ends,
/// dropping the curve's length in tubes.
fn sever_path(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    player: mod_api::PlayerRef,
    to_inventory: bool,
) {
    let Some(owner) = server_path_owner(&*host, level, pos) else {
        return;
    };
    let dimension = level.dimension().id(&*host).unwrap_or_default().to_owned();
    let Some(owner_tube) = crate::block_entities::server_tube(&dimension, owner) else {
        return;
    };
    let owner_state = level.block_state(&*host, owner);
    let mut severed = None;
    for connection in owner_tube.connections() {
        let Some(bezier) = connection.this_entrance_connection() else {
            continue;
        };
        let points = bezier.bezier_points(owner);
        let volume = crate::collision::occupied_volume(&points);
        if volume.contains(&pos) {
            severed = Some((connection.clone(), points));
            break;
        }
    }
    let Some((connection, points)) = severed else {
        return;
    };
    let distance = connection
        .this_entrance_connection()
        .map(|bezier| bezier.distance() as i32)
        .unwrap_or(0);
    for filler in crate::collision::occupied_volume(&points) {
        if server_path_owner(&*host, level, filler) != Some(owner) {
            continue;
        }
        let waterlogged = crate::filler::path_waterlogged(&*host, level, filler);
        let replacement = if waterlogged {
            host.block_state_id("minecraft:water")
        } else {
            host.block_state_id("minecraft:air")
        };
        if let Some(replacement) = replacement {
            let _ = level.set_block(host, filler, replacement, UPDATE);
        }
    }
    // Clear both ends.
    let from = connection.this_connection();
    let to_end = match &connection {
        crate::connection::Connection::Bezier(bezier) => bezier.to,
        crate::connection::Connection::Simple(simple) => Some(*simple),
    };
    mutate_tube(host, level, owner, |tube| {
        tube.clear_connection(&connection);
    });
    if let Some(to) = to_end
        && to.pos != owner
    {
        mutate_tube(host, level, to.pos, |tube| {
            tube.clear_connection(&crate::connection::Connection::Simple(from));
        });
    }
    if let Some(state) = owner_state {
        refresh_tube_state(host, level, owner, state);
    }
    if distance > 0
        && !player.is_creative(&*host).unwrap_or(false)
        && let Some(stack) = hypertube_stack(&*host, distance as u32)
    {
        if to_inventory {
            give(host, player, stack);
        } else {
            let _ = level.spawn_item_with_motion(
                host,
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
                stack,
                [0.0, 0.1, 0.0],
                10,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrench_click_on_a_junction_removes_an_attachment_before_flipping_or_cycling() {
        // Upstream's ActionTubeBlock.onWrenched handles the clicked face's
        // attachment first, for every action tube including the junction.
        assert_eq!(
            junction_wrench_action(true, true),
            JunctionWrench::Attachment
        );
        assert_eq!(
            junction_wrench_action(true, false),
            JunctionWrench::Attachment
        );
        assert_eq!(junction_wrench_action(false, true), JunctionWrench::Flip);
        assert_eq!(junction_wrench_action(false, false), JunctionWrench::Mode);
    }

    #[test]
    fn creative_wrench_gives_only_a_non_hypertube_block_item() {
        // Upstream: creative wrenched entrance gives its item, a hypertube nothing.
        assert_eq!(
            wrench_rewards(TubeKind::Entrance, true),
            (true, false, false)
        );
        assert_eq!(
            wrench_rewards(TubeKind::Hypertube, true),
            (false, false, false)
        );
        // Survival gives the block item, the curve tubes and attachments.
        assert_eq!(
            wrench_rewards(TubeKind::Junction, false),
            (true, true, true)
        );
    }
}
