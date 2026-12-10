//! The mod's items: the hypertube placement wand, the tube attachments and the
//! plain crafting items.
//!
//! Ported from `HypertubeItem` and `TubeAttachmentItem`.

use crate::block_entities::{faces_connectable_host, mutate_tube};
use crate::blocks::{can_place_attachment, payload_at_host, refresh_tube_state};
use crate::connection::{BezierConnection, Connection, SimpleConnection};
use crate::math::{center, direction_from_name, relative};
use crate::state::{AttachmentKind, TubeKind, TubeState};
use mod_api::{
    Direction, Hand, Host, HostBlockStates, HostSide, InteractionResult, ItemPart, ItemStack,
    LevelRef, PlayerRef, Registrar, ServerHost, Text, UseOnEvent,
};

/// The custom data key holding the tube-connecting state on the held stack.
const CUSTOM_DATA: &str = "minecraft:custom_data";
const GLINT: &str = "minecraft:enchantment_glint_override";
const ROOT: &str = "create_hypertube";
const CONNECTING_FROM: &str = "connecting_from";
const HYPERTUBE: &str = "create_hypertube:hypertube";
const REDSTONE_DETECTOR: &str = "create_hypertube:redstone_detector_tube_attachment";
const TUBE_SCANNER: &str = "create_hypertube:tube_scanner_attachment";

/// Register the item parts.
pub fn register(r: &mut dyn Registrar) {
    let hypertube = r.item_key(HYPERTUBE);
    r.item_part(hypertube, HypertubeItemPart);
    let detector = r.item_key(REDSTONE_DETECTOR);
    r.item_part(
        detector,
        AttachmentItemPart {
            attachment: AttachmentKind::RedstoneDetector,
        },
    );
    let scanner = r.item_key(TUBE_SCANNER);
    r.item_part(
        scanner,
        AttachmentItemPart {
            attachment: AttachmentKind::TubeScanner,
        },
    );
}

// ---------------------------------------------------------------------------
// Stack data: upstream's two data components, kept in minecraft:custom_data.
// ---------------------------------------------------------------------------

fn custom_data(stack: &ItemStack) -> Option<mod_api::Compound> {
    let components = stack.components()?;
    let Tag::Compound(data) = components.as_nbt().get(&CUSTOM_DATA.into())? else {
        return None;
    };
    let Tag::Compound(root) = data.get(&ROOT.into())? else {
        return None;
    };
    Some(root.clone())
}

use mod_api::Tag;

/// `HypertubeItem.isFoil`: a pending connection, or the glint override.
pub fn is_foil(stack: &ItemStack) -> bool {
    if custom_data(stack).is_some_and(|data| data.get(&CONNECTING_FROM.into()).is_some()) {
        return true;
    }
    let Some(components) = stack.components() else {
        return false;
    };
    components.as_nbt().contains_key(&GLINT.into())
}

/// The pending connection stored on the stack.
pub fn pending_connection(stack: &ItemStack) -> Option<SimpleConnection> {
    let data = custom_data(stack)?;
    let Tag::Compound(from) = data.get(&CONNECTING_FROM.into())? else {
        return None;
    };
    let pos = match from.get(&"pos".into())? {
        Tag::IntArray(values) if values.len() == 3 => [values[0], values[1], values[2]],
        _ => return None,
    };
    let direction_name = match from.get(&"direction".into())? {
        Tag::String(value) => value.to_string_lossy(),
        _ => return None,
    };
    let direction = direction_from_name(&direction_name)?;
    let offset = crate::connection::tag_float_value(from.get(&"offset".into())).unwrap_or(0.0);
    Some(SimpleConnection::new(pos, direction, offset))
}

fn connection_tag(connection: SimpleConnection) -> Tag {
    Tag::compound([
        (
            "pos",
            Tag::IntArray(vec![
                connection.pos[0],
                connection.pos[1],
                connection.pos[2],
            ]),
        ),
        (
            "direction",
            Tag::String(crate::math::direction_name(connection.direction).into()),
        ),
        ("offset", crate::connection::tag_float(connection.offset)),
    ])
}

/// Write (or clear) the pending connection on the held stack.
fn set_pending(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
    connection: Option<SimpleConnection>,
) -> bool {
    let mut stack = stack.clone();
    let mut patch = mod_api::Compound::new();
    // Keep any other custom data the stack carries.
    let mut data = match stack
        .components()
        .and_then(|components| components.as_nbt().get(&CUSTOM_DATA.into()))
    {
        Some(Tag::Compound(compound)) => compound.clone(),
        _ => mod_api::Compound::new(),
    };
    match connection {
        Some(connection) => {
            data.insert(
                ROOT.into(),
                Tag::compound([(CONNECTING_FROM, connection_tag(connection))]),
            );
            patch.insert(CUSTOM_DATA.into(), Tag::Compound(data));
            patch.insert(GLINT.into(), Tag::Byte(1));
        }
        None => {
            data.remove(&ROOT.into());
            if data.is_empty() {
                patch.insert(format!("!{CUSTOM_DATA}").as_str().into(), Tag::End);
            } else {
                patch.insert(CUSTOM_DATA.into(), Tag::Compound(data));
            }
            patch.insert(format!("!{GLINT}").as_str().into(), Tag::End);
        }
    }
    if stack.apply_components(&patch).is_err() {
        return false;
    }
    let slot = match hand {
        Hand::Main => player.selected_slot(&*host).map(|slot| slot as u32),
        Hand::Off => Some(40),
    };
    let Some(slot) = slot else {
        return false;
    };
    player.set_inventory_slot(host, slot, Some(stack)).is_ok()
}

/// `Inventory.placeItemBackInInventory` for the player's held stack slot.
fn main_hand_slot(host: &mut dyn ServerHost, player: PlayerRef) -> Option<u32> {
    player.selected_slot(&*host).map(|slot| slot as u32)
}

// ---------------------------------------------------------------------------
// Hypertube item
// ---------------------------------------------------------------------------

struct HypertubeItemPart;

#[mod_api::sunrise_part]
impl ItemPart for HypertubeItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let stack = event.stack;
        let pos = event.pos;
        let face = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.face)?;
        let HostSide::Server(host) = host else {
            // `HypertubeItem.useOn` leaves the client to the server.
            return Some(InteractionResult::Success);
        };
        if event.hand == Hand::Off {
            return None;
        }
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);

        if sneaking && !is_foil(stack) {
            return None;
        }

        if !is_foil(stack) {
            let response = select(&*host, level, pos, face, stack);
            if response.valid {
                if let Some(connection) = response.connection {
                    let _ = set_pending(host, player, event.hand, stack, Some(connection));
                }
                play_at(
                    host,
                    level,
                    pos,
                    "minecraft:block.item_frame.add_item",
                    0.75,
                    1.0,
                );
                return Some(InteractionResult::Success);
            }
            if let Some(message) = response.message {
                let _ = player.action_bar(host, Text::translate(message, Vec::new()));
            }
            return None;
        }

        let Some(simple) = pending_connection(stack) else {
            return None;
        };
        if sneaking {
            set_pending(host, player, event.hand, stack, None);
            let _ = player.action_bar(
                host,
                Text::translate("placement.create_hypertube.conn_cleared", Vec::new()),
            );
            return Some(InteractionResult::Success);
        }
        if simple.pos == pos {
            play_at(
                host,
                level,
                pos,
                "minecraft:block.item_frame.remove_item",
                1.0,
                1.0,
            );
            return Some(InteractionResult::Fail);
        }

        let clicked_is_tube = level
            .block_state(&*host, pos)
            .and_then(|state| state.block().id(&*host).map(str::to_owned))
            .is_some_and(|id| crate::travel::is_tube_connection(&id));
        if clicked_is_tube {
            let success =
                handle_hypertube_clicked(host, level, player, simple, pos, face, event.hand);
            let (sound, volume, pitch) = if success {
                ("minecraft:block.iron_block.place", 1.0, 0.8)
            } else {
                ("minecraft:block.note_block.bass", 1.0, 0.5)
            };
            play_at(host, level, pos, sound, volume, pitch);
            return Some(InteractionResult::Fail);
        }

        // `ModServerEvents.playerPlaceBlock`: a pending connection must be
        // valid before the block is placed.
        let place_pos = placement_position(host, level, pos, face);
        let rotation = player.entity().rotation(&*host).unwrap_or([0.0, 0.0]);
        let final_direction = crate::engine::connection_direction(rotation[0], rotation[1]);
        let mut bezier = BezierConnection::new(
            simple,
            Some(SimpleConnection::new(place_pos, final_direction, 0.0)),
        );
        if bezier.is_angle_too_high() {
            let fallback = BezierConnection::new(
                simple,
                Some(SimpleConnection::new(
                    place_pos,
                    final_direction.opposite(),
                    0.0,
                )),
            );
            if !fallback.is_angle_too_high() {
                bezier = fallback;
            }
        }
        if !validate_placement(host, level, player, &bezier) {
            return Some(InteractionResult::Fail);
        }
        None
    }
}

/// Where a block item would place: the clicked block when replaceable, else
/// its neighbour on the clicked face.
fn placement_position(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    face: Direction,
) -> [i32; 3] {
    let replaceable = level
        .block_state(&*host, pos)
        .and_then(|state| host.block_states().replaceable(state))
        .unwrap_or(false);
    if replaceable {
        pos
    } else {
        crate::math::relative(pos, face)
    }
}

/// `TubeUtils.checkPlayerPlacingBlockValidation` without consuming items.
fn validate_placement(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    bezier: &BezierConnection,
) -> bool {
    let (valid, message) = bezier.validation();
    if !valid {
        if !message.is_empty() {
            let _ = player.action_bar(host, Text::translate(message, Vec::new()));
        }
        return false;
    }
    let response = check_survival_items(host, player, bezier.distance() as i32, true);
    if !response.valid {
        if let Some(message) = response.message {
            let _ = player.action_bar(host, Text::translate(message, Vec::new()));
        }
        return false;
    }
    if let Some(message) = check_block_collision(&*host, level, bezier) {
        let _ = player.action_bar(host, Text::translate(message, Vec::new()));
        return false;
    }
    true
}

/// `HypertubeBlock.setPlacedBy`: a placed tube starts or continues a connection.
pub fn placed_by(host: &mut dyn ServerHost, event: &mut mod_api::SetPlacedByEvent<'_>) {
    let Some(placer) = event.placer else {
        return;
    };
    let Some(living) = host.living(placer) else {
        return;
    };
    let Some(player) = living.player(&*host) else {
        return;
    };
    let Some(stack) = event.stack else {
        return;
    };
    let pos = event.pos;
    let level = event.level;
    let sneaking = player.entity().is_shift_key_down(&*host).unwrap_or(false);
    let rotation = player.entity().rotation(&*host).unwrap_or([0.0, 0.0]);

    if !is_foil(stack) {
        if !sneaking {
            let facing = crate::engine::placement_facing(
                rotation[1],
                crate::math::horizontal_facing(rotation[0]),
            );
            continue_from(host, level, player, pos, Some(facing));
        }
        return;
    }

    let Some(connection_from) = pending_connection(stack) else {
        return;
    };
    let final_direction = crate::engine::connection_direction(rotation[0], rotation[1]);
    let mut bezier = BezierConnection::new(
        connection_from,
        Some(SimpleConnection::new(pos, final_direction, 0.0)),
    );
    if bezier.is_angle_too_high() {
        let fallback = BezierConnection::new(
            connection_from,
            Some(SimpleConnection::new(pos, final_direction.opposite(), 0.0)),
        );
        if !fallback.is_angle_too_high() {
            bezier = fallback;
        }
    }
    if !validate_placement(host, level, player, &bezier) {
        play_at(
            host,
            level,
            pos,
            "minecraft:block.note_block.bass",
            1.0,
            0.5,
        );
        return;
    }
    let Some(other) = tube_at_host(&*host, level, connection_from.pos) else {
        return;
    };
    if !other.has_connection_available() {
        let _ = player.action_bar(
            host,
            Text::translate("placement.create_hypertube.invalid_conn", Vec::new()),
        );
        return;
    }
    let _ = check_survival_items(host, player, bezier.distance() as i32 + 1, false);
    set_connection(
        host,
        level,
        connection_from.pos,
        Connection::Bezier(bezier.clone()),
    );
    set_connection(host, level, pos, Connection::Simple(connection_from));
    if let Some(state) = level.block_state(&*host, pos)
        && state.block().id(&*host) == Some(HYPERTUBE)
    {
        let (ns, ew, ud, _) = crate::engine::tube_axis_flags(&[final_direction], true);
        let _ = crate::blocks::set_state_props(
            host,
            level,
            pos,
            state,
            &[
                ("north_south", if ns { "true" } else { "false" }),
                ("east_west", if ew { "true" } else { "false" }),
                ("up_down", if ud { "true" } else { "false" }),
                ("connected", "true"),
            ],
        );
    }
    let next = bezier.to.map(|to| to.direction.opposite());
    continue_from(host, level, player, pos, next);
}

fn play_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sound: &str,
    volume: f32,
    pitch: f32,
) {
    level.play_sound(
        host,
        sound,
        center(pos).to_array(),
        mod_api::SoundSource::Blocks,
        volume,
        pitch,
        None,
    );
}

/// A placement answer: valid, or the message key explaining why not.
pub struct Response {
    pub valid: bool,
    pub message: Option<&'static str>,
    pub connection: Option<SimpleConnection>,
}

impl Response {
    fn ok(connection: Option<SimpleConnection>) -> Self {
        Self {
            valid: true,
            message: None,
            connection,
        }
    }

    fn invalid(message: &'static str) -> Self {
        Self {
            valid: false,
            message: Some(message),
            connection: None,
        }
    }
}

/// `HypertubeItem.select`: the clicked tube face becomes the connection origin.
fn select(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    direction: Direction,
    stack: &ItemStack,
) -> Response {
    let Some(state) = level.block_state(host, pos) else {
        return Response {
            valid: false,
            message: None,
            connection: None,
        };
    };
    let Some(block) = state.block().id(host) else {
        return Response {
            valid: false,
            message: None,
            connection: None,
        };
    };
    if !crate::travel::is_tube_connection(block) {
        return Response {
            valid: false,
            message: None,
            connection: None,
        };
    }
    let Some(tube) = tube_at_host(host, level, pos) else {
        return Response {
            valid: false,
            message: None,
            connection: None,
        };
    };
    let connectable = tube.faces_connectable(
        pos,
        &crate::block_entities::base_connected_faces(state, block, &host.block_states())
            .unwrap_or_default(),
    );
    if !connectable.contains(&direction) || is_connected(host, level, pos, direction) {
        return Response::invalid("placement.create_hypertube.cant_conn_to_face");
    }
    // The stack write happens in the caller through the inventory.
    let _ = stack;
    Response::ok(Some(SimpleConnection::new(
        pos,
        direction,
        tube.connection_offset(direction),
    )))
}

/// `ITubeConnection.isConnected(world, pos, facing)`: the neighbour on `facing`
/// is a tube connection.
fn is_connected(host: &dyn Host, level: LevelRef, pos: [i32; 3], facing: Direction) -> bool {
    let neighbour = relative(pos, facing);
    level
        .block_state(host, neighbour)
        .and_then(|state| state.block().id(host).map(str::to_owned))
        .is_some_and(|id| crate::travel::is_tube_connection(&id))
}

fn tube_at_host(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<TubeState> {
    let state = level.block_state(host, pos)?;
    let kind = TubeKind::from_block_id(state.block().id(host)?)?;
    if kind == TubeKind::Path {
        return None;
    }
    Some(crate::block_entities::tube_from_payload(
        &payload_at_host(host, level, pos)?,
        pos,
        kind,
    ))
}

/// `TubePlacement.handleHypertubeClicked`.
fn handle_hypertube_clicked(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    simple: SimpleConnection,
    pos: [i32; 3],
    direction: Direction,
    _hand: Hand,
) -> bool {
    let Some(other) = tube_at_host(&*host, level, simple.pos) else {
        let _ = player.action_bar(
            host,
            Text::translate("placement.create_hypertube.no_other_tube_found", Vec::new()),
        );
        return false;
    };
    let Some(this) = tube_at_host(&*host, level, pos) else {
        return false;
    };
    if !other.has_connection_available() || !this.has_connection_available() {
        let _ = player.action_bar(
            host,
            Text::translate("placement.create_hypertube.cant_conn_tubes", Vec::new()),
        );
        return false;
    }

    let mut connection = BezierConnection::new(
        simple,
        Some(SimpleConnection::new(
            pos,
            direction.opposite(),
            -this.connection_offset(direction.opposite()),
        )),
    );
    let mut inverted = false;
    if connection.is_angle_too_high() {
        let fallback = BezierConnection::new(
            simple,
            Some(SimpleConnection::new(
                pos,
                direction,
                -this.connection_offset(direction),
            )),
        );
        if !fallback.is_angle_too_high() {
            inverted = true;
            connection = fallback;
        }
    }

    let (mut valid, message) = connection.validation();
    let mut message = (!message.is_empty()).then_some(message);
    if valid {
        let response = check_survival_items(host, player, connection.distance() as i32, true);
        valid = response.valid;
        message = response.message;
    }
    if valid && let Some(reason) = check_block_collision(&*host, level, &connection) {
        valid = false;
        message = Some(reason);
    }
    if valid
        && let Some(reason) = check_clicked_hypertube(
            &*host,
            level,
            pos,
            if inverted {
                direction.opposite()
            } else {
                direction
            },
        )
    {
        valid = false;
        message = Some(reason);
    }
    if !valid {
        if let Some(message) = message {
            let _ = player.action_bar(host, Text::translate(message, Vec::new()));
        }
        return false;
    }
    let _ = check_survival_items(host, player, connection.distance() as i32, false);

    let connection = Connection::Bezier(connection);
    set_connection(
        host,
        level,
        pos,
        Connection::Simple(connection.this_connection()),
    );
    set_connection(host, level, simple.pos, connection.clone());
    let _ = player.action_bar(
        host,
        Text::translate("placement.create_hypertube.success_conn", Vec::new()),
    );
    play_at(
        host,
        level,
        pos,
        "minecraft:block.item_frame.add_item",
        1.0,
        1.0,
    );
    continue_from(
        host,
        level,
        player,
        pos,
        Some(if inverted {
            direction.opposite()
        } else {
            direction
        }),
    );
    true
}

/// `TubeUtils.checkClickedHypertube`.
fn check_clicked_hypertube(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
    direction: Direction,
) -> Option<&'static str> {
    let tube = tube_at_host(host, level, pos)?;
    let state = level.block_state(host, pos)?;
    let block = state.block().id(host)?;
    let base = crate::block_entities::base_connected_faces(state, block, &host.block_states())
        .unwrap_or_default();
    if !tube.faces_connectable(pos, &base).contains(&direction) {
        return Some("placement.create_hypertube.cant_conn_to_face");
    }
    None
}

/// `TubeUtils.checkBlockCollision`.
fn check_block_collision(
    host: &dyn Host,
    level: LevelRef,
    connection: &BezierConnection,
) -> Option<&'static str> {
    let points = connection.bezier_points(connection.from.pos);
    for block in crate::collision::occupied(&points) {
        if level.has_collisions(
            host,
            [
                f64::from(block[0]),
                f64::from(block[1]),
                f64::from(block[2]),
                f64::from(block[0]) + 1.0,
                f64::from(block[1]) + 1.0,
                f64::from(block[2]) + 1.0,
            ],
        ) == Some(true)
        {
            return Some("placement.create_hypertube.block_collision");
        }
    }
    None
}

/// `TubeUtils.checkSurvivalItems`: enough hypertubes in the inventory, optionally
/// consuming them.
fn check_survival_items(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    needed: i32,
    simulate: bool,
) -> Response {
    if player.is_creative(&*host).unwrap_or(false) {
        return Response::ok(None);
    }
    let selected = player.selected_slot(&*host).unwrap_or(0);
    let mut found = 0i32;
    let mut writes: Vec<(u32, Option<ItemStack>)> = Vec::new();
    let Some(hypertube) = host.item_key(&mod_api::Identifier::parse(HYPERTUBE).unwrap()) else {
        return Response::invalid("placement.create_hypertube.no_enough_tubes");
    };
    let read = player.with_inventory(&*host, |view| {
        let mut order: Vec<u32> = (0..36u32)
            .filter(|slot| *slot as usize != selected)
            .collect();
        order.push(selected as u32);
        order.push(40);
        for slot in order {
            let Some(stack) = view.get(slot) else {
                continue;
            };
            if stack.item() != hypertube {
                continue;
            }
            if found >= needed {
                continue;
            }
            let count = stack.count() as i32;
            if !simulate {
                let remaining = count - (needed - found).min(count);
                let mut owned = stack.project()?;
                if remaining == 0 {
                    writes.push((slot, None));
                } else {
                    let _ = owned.set_count(remaining as u32);
                    writes.push((slot, Some(owned)));
                }
            }
            found += count;
        }
        Some(())
    });
    if read.is_none() {
        return Response::invalid("placement.create_hypertube.no_enough_tubes");
    }
    if found < needed {
        return Response::invalid("placement.create_hypertube.no_enough_tubes");
    }
    if !simulate {
        for (slot, stack) in writes {
            let _ = player.set_inventory_slot(host, slot, stack);
        }
    }
    Response::ok(None)
}

/// Store a connection on a tube and update its block state.
fn set_connection(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    connection: Connection,
) {
    let bezier = connection.this_entrance_connection().cloned();
    mutate_tube(host, level, pos, |tube| {
        tube.set_connection(connection);
    });
    if let Some(state) = level.block_state(&*host, pos)
        && state.block().id(&*host) == Some(crate::blocks::HYPERTUBE)
    {
        refresh_tube_state(host, level, pos, state);
    }
    if let Some(bezier) = bezier {
        crate::filler::place(host, level, &bezier);
    }
}

/// `TubePlacement.continueFrom`: keep the wand going from the next free face.
fn continue_from(
    host: &mut dyn ServerHost,
    level: LevelRef,
    player: PlayerRef,
    pos: [i32; 3],
    used_face: Option<Direction>,
) -> bool {
    let Some(slot) = main_hand_slot(host, player) else {
        return false;
    };
    let Some(stack) = player
        .with_inventory(&*host, |view| {
            view.get(slot).and_then(|stack| stack.project())
        })
        .flatten()
    else {
        return false;
    };
    if stack.item().id(&*host) != Some(HYPERTUBE) {
        return false;
    }
    let Some(tube) = tube_at_host(&*host, level, pos) else {
        let _ = set_pending(host, player, Hand::Main, &stack, None);
        return false;
    };
    let Some(next_face) = next_connectable_face(host, level, pos, &tube, used_face) else {
        let _ = set_pending(host, player, Hand::Main, &stack, None);
        return false;
    };
    set_pending(
        host,
        player,
        Hand::Main,
        &stack,
        Some(SimpleConnection::new(
            pos,
            next_face,
            tube.connection_offset(next_face),
        )),
    )
}

fn next_connectable_face(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    tube: &TubeState,
    used_face: Option<Direction>,
) -> Option<Direction> {
    if !tube.has_connection_available() {
        return None;
    }
    let mut faces = faces_connectable_host(&*host, level, pos)?;
    faces.retain(|face| tube.connection_in_direction(pos, *face).is_none());
    if faces.is_empty() {
        return None;
    }
    let ahead = used_face.map(Direction::opposite);
    match ahead {
        Some(ahead) if faces.contains(&ahead) => Some(ahead),
        _ => faces.first().copied(),
    }
}

// ---------------------------------------------------------------------------
// Tube attachment items
// ---------------------------------------------------------------------------

struct AttachmentItemPart {
    attachment: AttachmentKind,
}

#[mod_api::sunrise_part]
impl ItemPart for AttachmentItemPart {
    fn use_on(&self, host: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        if event.hand == Hand::Off {
            return None;
        }
        let face = Direction::ALL
            .into_iter()
            .find(|direction| direction.normal() == event.face)?;
        let player = host.player(event.player)?;
        let level = player.level(&*host)?;
        let pos = event.pos;
        let state = level.block_state(&*host, pos)?;
        let kind = TubeKind::from_block_id(state.block().id(&*host)?)?;
        if !matches!(
            kind,
            TubeKind::Entrance | TubeKind::Accelerator | TubeKind::Junction
        ) {
            return Some(InteractionResult::Fail);
        }
        let Some(tube) = tube_at_host(&*host, level, pos) else {
            return Some(InteractionResult::Fail);
        };
        if tube.attachment(face).is_some() {
            return Some(InteractionResult::Fail);
        }
        let facing = crate::blocks::property(state, &*host, "facing")
            .and_then(|name| direction_from_name(&name))
            .unwrap_or(Direction::North);
        if !can_place_attachment(kind, facing, face) {
            return Some(InteractionResult::Fail);
        }
        mutate_tube(host, level, pos, |tube| {
            tube.set_attachment(face, Some(self.attachment));
        });
        // Consume one of the held stack (`ItemStack.consume` keeps creative players' stacks).
        if player.is_creative(&*host) != Some(true) {
            let stack = event.stack;
            if let Some(slot) = main_hand_slot(host, player) {
                let remaining = stack.count().saturating_sub(1);
                let replacement = if remaining == 0 {
                    None
                } else {
                    let mut reduced = stack.clone();
                    reduced.set_count(remaining).ok();
                    Some(reduced)
                };
                let _ = player.set_inventory_slot(host, slot, replacement);
            }
        }
        play_at(host, level, pos, "create:wrench_rotate", 1.0, 1.0);
        Some(InteractionResult::Success)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_with(connection: Option<SimpleConnection>) -> mod_api::Compound {
        let mut root = mod_api::Compound::new();
        if let Some(connection) = connection {
            root.insert(CONNECTING_FROM.into(), connection_tag(connection));
        }
        root
    }

    fn pending_from_root(root: &mod_api::Compound) -> Option<SimpleConnection> {
        let Tag::Compound(from) = root.get(&CONNECTING_FROM.into())? else {
            return None;
        };
        let pos = match from.get(&"pos".into())? {
            Tag::IntArray(values) if values.len() == 3 => [values[0], values[1], values[2]],
            _ => return None,
        };
        let direction = direction_from_name(&match from.get(&"direction".into())? {
            Tag::String(value) => value.to_string_lossy(),
            _ => return None,
        })?;
        let offset = crate::connection::tag_float_value(from.get(&"offset".into())).unwrap_or(0.0);
        Some(SimpleConnection::new(pos, direction, offset))
    }

    #[test]
    fn pending_connection_round_trips_through_custom_data() {
        let connection = SimpleConnection::new([3, 64, -2], Direction::West, 0.4);
        let root = root_with(Some(connection));
        assert_eq!(pending_from_root(&root), Some(connection));
    }

    #[test]
    fn missing_or_malformed_data_reads_as_none() {
        assert_eq!(pending_from_root(&mod_api::Compound::new()), None);
        let mut root = mod_api::Compound::new();
        root.insert(
            CONNECTING_FROM.into(),
            Tag::Compound(mod_api::Compound::new()),
        );
        assert_eq!(pending_from_root(&root), None);
        let mut bad = mod_api::Compound::new();
        bad.insert("pos".into(), Tag::IntArray(vec![1, 2]));
        let mut root = mod_api::Compound::new();
        root.insert(CONNECTING_FROM.into(), Tag::Compound(bad));
        assert_eq!(pending_from_root(&root), None);
    }

    #[test]
    fn horizontal_facing_matches_vanilla() {
        use crate::math::horizontal_facing;
        assert_eq!(horizontal_facing(0.0), Direction::South);
        assert_eq!(horizontal_facing(90.0), Direction::West);
        assert_eq!(horizontal_facing(180.0), Direction::North);
        assert_eq!(horizontal_facing(-90.0), Direction::East);
        assert_eq!(horizontal_facing(360.0), Direction::South);
    }
}
