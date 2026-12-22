//! The linked levers and buttons (`LinkedTransmitterBlock` and its blocks): a lever or button with
//! a Linked Transmitter on it, which sends its signal over Create's Redstone Links.
//!
//! The transmitter is a plate beside the lever or button. The plate has the two frequency slots
//! and is where a plain wrench takes it off; the rest is the lever or button itself.

use crate::clicks::{copied, is_wrench, offset, pick_up};
use crate::engine::{
    direction_offset, is_linked_button, is_linked_lever, link_redstone_input,
    linked_button_duration, linked_input_placement, linked_input_signal, opposite_direction,
};
use crate::{create_kinetics, held};
use mod_api::{
    BlockClick, BlockEntityPart, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockFace,
    BlockMetadata, BlockPart, BlockSignalEvent, BlockState, BlockUpdateFlags, CanSurviveEvent,
    ClientHost, Compound, Direction, EquipmentSlot, Flow, GameEventContext, Hand, Host,
    HostBlockStates, HostSide, Identifier, InteractionResult, IsSignalSourceEvent, ItemStack,
    LevelHost, LevelRef, LevelSide, LevelTicksHost, LevelWriteHost, NeighbourUpdate,
    PlacementSource, Registrar, RightClickBlockEvent, ServerHost, SoundSource,
    StateForPlacementEvent, SupportType, Tag, TickBlockEvent, TickPriority, UpdateShapeEvent,
    UseItemOnEvent, UseWithoutItemEvent,
};

pub const TRANSMITTER: &str = "create_connected:linked_transmitter";
pub const ANALOG_LEVER: &str = "create_connected:linked_analog_lever";

pub const BLOCKS: [&str; 16] = [
    "create_connected:linked_lever",
    ANALOG_LEVER,
    "create_connected:linked_throttle_lever",
    "create_connected:linked_oak_button",
    "create_connected:linked_spruce_button",
    "create_connected:linked_birch_button",
    "create_connected:linked_jungle_button",
    "create_connected:linked_acacia_button",
    "create_connected:linked_dark_oak_button",
    "create_connected:linked_mangrove_button",
    "create_connected:linked_cherry_button",
    "create_connected:linked_bamboo_button",
    "create_connected:linked_crimson_button",
    "create_connected:linked_warped_button",
    "create_connected:linked_stone_button",
    "create_connected:linked_polished_blackstone_button",
];

/// Create's models of the analog lever's turning handle and its light.
pub const LEVER_MODELS: [&str; 2] =
    ["create:block/analog_lever/handle", "create:block/analog_lever/indicator"];

/// The analog lever's strength in its state, which clients draw it from.
const POWER: &str = "power";
/// `AnalogLeverBlockEntity.lastChange`: the ticks until a new strength goes out.
const CHANGE_TIMER: &str = "ChangeTimer";
const CHANGE_TICKS: i32 = 15;
/// The strength the analog lever's link sends, which follows its state once the timer ends.
const SENT: &str = "Transmitted";

fn everyone() -> BlockUpdateFlags {
    BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS
}

fn is_linked(block: &str) -> bool {
    is_linked_lever(block) || is_linked_button(block)
}

/// The lever or button inside a linked one. The throttle lever's is Create: Simulated's, which
/// Sunrise doesn't have.
pub fn base_of(linked: &str) -> Option<&'static str> {
    const BASES: [&str; 15] = [
        "minecraft:lever",
        "create:analog_lever",
        "minecraft:oak_button",
        "minecraft:spruce_button",
        "minecraft:birch_button",
        "minecraft:jungle_button",
        "minecraft:acacia_button",
        "minecraft:dark_oak_button",
        "minecraft:mangrove_button",
        "minecraft:cherry_button",
        "minecraft:bamboo_button",
        "minecraft:crimson_button",
        "minecraft:warped_button",
        "minecraft:stone_button",
        "minecraft:polished_blackstone_button",
    ];
    BASES.into_iter().find(|base| link_redstone_input(base) == Some(linked))
}

// ---------------------------------------------------------------------------------------------
// The plate

/// A point in pixels on a block facing south, turned to `facing` about the block's middle.
fn turned(px: [f64; 3], facing: Direction) -> [f64; 3] {
    let [x, y, z] = px.map(|v| v / 16.0 - 0.5);
    let (sin, cos) = match facing {
        Direction::East => (1.0, 0.0),
        Direction::North => (0.0, -1.0),
        Direction::West => (-1.0, 0.0),
        _ => (0.0, 1.0),
    };
    [x * cos + z * sin + 0.5, y + 0.5, z * cos - x * sin + 0.5]
}

fn horizontal(facing: Option<&str>) -> Direction {
    facing.and_then(create_kinetics::parse_direction).unwrap_or(Direction::North)
}

/// The transmitter's plate (`CCShapes.*_LINKED_TRANSMITTER`), as its low and high corners.
fn plate(face: Option<&str>, facing: Option<&str>) -> [[f64; 3]; 2] {
    let corners = match face {
        Some("floor") => [[0.0, 0.0, 2.0], [5.0, 1.0, 14.0]],
        Some("ceiling") => [[0.0, 15.0, 2.0], [5.0, 16.0, 14.0]],
        _ => [[11.0, 2.0, 0.0], [16.0, 14.0, 1.0]],
    };
    let [a, b] = corners.map(|corner| turned(corner, horizontal(facing)));
    [
        std::array::from_fn(|i| a[i].min(b[i])),
        std::array::from_fn(|i| a[i].max(b[i])),
    ]
}

/// Whether a click at `local`, in the block, is on the plate rather than the lever or button
/// (`LinkedTransmitterBlock.isHittingBase`).
pub fn on_plate(face: Option<&str>, facing: Option<&str>, local: [f64; 3]) -> bool {
    const REACH: f64 = 6.25e-4;
    let [low, high] = plate(face, facing);
    (0..3).all(|i| (low[i] - REACH..=high[i] + REACH).contains(&local[i]))
}

/// Where the two frequency slots are, the side they face, and how their items are turned, about y
/// and then x (`LinkedTransmitterFrequencySlot`).
fn slots(face: Option<&str>, facing: Option<&str>) -> (Direction, [[f64; 3]; 2], [f32; 2]) {
    let facing = horizontal(facing);
    let yaw = match facing {
        Direction::East => 90.0,
        Direction::North => 180.0,
        Direction::West => 270.0,
        _ => 0.0,
    };
    let (side, first, last, turn) = match face {
        Some("floor") => (Direction::Up, [2.5, 1.1, 10.5], [2.5, 1.1, 5.5], [yaw, 90.0]),
        Some("ceiling") => (Direction::Down, [2.5, 14.9, 5.5], [2.5, 14.9, 10.5], [yaw, 270.0]),
        _ => (facing, [13.5, 10.5, 1.1], [13.5, 5.5, 1.1], [yaw + 180.0, 0.0]),
    };
    (side, [first, last].map(|px| turned(px, facing)), turn)
}

// ---------------------------------------------------------------------------------------------
// The clicks

/// What a click does to a lever, button or their linked forms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Use {
    /// Nothing, but the click is spent.
    Spend,
    /// The lever flips.
    Flip,
    /// The button goes in.
    Press,
    /// The analog lever goes one up, or down.
    Step(bool),
    /// Honeycomb covers the slots, so the frequency can't be changed.
    Lock,
    /// An axe scrapes it off again.
    Unlock,
    /// The transmitter goes on this lever or button.
    Attach(&'static str),
    /// The transmitter comes off; with `true` the lever or button is picked up too.
    Detach(bool),
}

/// The state of a linked block a click asks about.
#[derive(Clone, Copy, Debug, Default)]
struct Clicked {
    plate: bool,
    locked: bool,
    powered: bool,
    sneaking: bool,
}

/// What an item does before the block's own use (`LinkedTransmitterItem.onItemUseFirst` and
/// `WrenchItem.useOn`; the wrench only gets that far on the plate, or sneaking).
fn item_use(block: &str, item: &str, at: Clicked) -> Option<Use> {
    if item == TRANSMITTER {
        return link_redstone_input(block).map(Use::Attach);
    }
    if !is_linked(block) || !is_wrench(item) || base_of(block).is_none() {
        return None;
    }
    if at.sneaking {
        Some(Use::Detach(true))
    } else {
        (at.plate && !at.locked).then_some(Use::Detach(false))
    }
}

/// `LinkedTransmitterBlock.useWax`.
fn wax_use(honeycomb: bool, axe: bool, locked: bool) -> Option<Use> {
    if honeycomb && !locked {
        Some(Use::Lock)
    } else {
        (axe && locked).then_some(Use::Unlock)
    }
}

/// `useWithoutItem`: on the plate the click is left to the link's slots, unless they are locked.
fn block_use(block: &str, at: Clicked) -> Option<Use> {
    if at.plate {
        return at.locked.then_some(Use::Spend);
    }
    if block == ANALOG_LEVER {
        return Some(Use::Step(!at.sneaking));
    }
    if at.sneaking || (is_linked_button(block) && at.powered) {
        return Some(Use::Spend);
    }
    Some(if is_linked_button(block) { Use::Press } else { Use::Flip })
}

/// The analog lever's strength after a click.
fn stepped(power: i32, up: bool) -> i32 {
    (power + if up { 1 } else { -1 }).clamp(0, 15)
}

fn property<'a>(
    facts: &'a impl BlockMetadata,
    state: BlockState,
    name: &str,
) -> Option<&'a str> {
    state.property(facts, name).ok().flatten()
}

fn local(pos: [i32; 3], point: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| point[i] - f64::from(pos[i]))
}

/// The clicked block, its state, and what the click asks about it.
fn clicked(host: &dyn Host, click: &BlockClick<'_>) -> Option<(String, BlockState, Clicked)> {
    let state = host
        .level(click.dimension.key().id())?
        .block_state(host, click.pos)?;
    let block = state.block().id(host)?.to_owned();
    let sneaking = host.player(click.player)?.entity().is_shift_key_down(host) == Some(true);
    let facts = host.block_states();
    let read = |name| state.property(&facts, name).ok().flatten();
    let at = Clicked {
        plate: on_plate(read("face"), read("facing"), local(click.pos, click.hit.point)),
        locked: read("locked") == Some("true"),
        powered: read("powered") == Some("true"),
        sneaking,
    };
    Some((block, state, at))
}

fn item_action(host: &dyn Host, click: &BlockClick<'_>) -> Option<(Use, BlockState)> {
    if click.hand != Hand::Main {
        return None;
    }
    let item = click.stack?.item().id(host)?;
    let (block, state, at) = clicked(host, click)?;
    let action = item_use(&block, item, at)?;
    (host.player(click.player)?.may_build(host) == Some(true)).then_some((action, state))
}

/// The `right_click_block` hook, for the transmitter and the wrench.
pub fn right_click(mut host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let action = match &host {
        HostSide::Client(host) => item_action(&**host, click),
        HostSide::Server(host) => item_action(&**host, click),
    };
    let Some((action, state)) = action else {
        return Flow::Continue;
    };
    if let HostSide::Server(host) = host.reborrow()
        && perform(host, click, action, state).is_none()
    {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn sound_at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    sound: &str,
    volume: f32,
    pitch: f32,
) {
    level.play_sound(host, sound, crate::center(pos), SoundSource::Blocks, volume, pitch, None);
}

/// A button's click (`BlockSetType`), going in or out.
fn button_sound(block: &str, on: bool) -> String {
    let kind = match block.strip_prefix("create_connected:linked_").unwrap_or(block) {
        "stone_button" | "polished_blackstone_button" => "stone_button",
        "cherry_button" => "cherry_wood_button",
        "bamboo_button" => "bamboo_wood_button",
        "crimson_button" | "warped_button" => "nether_wood_button",
        _ => "wooden_button",
    };
    format!("minecraft:block.{kind}.click_{}", if on { "on" } else { "off" })
}

/// Sets the block to `next` and tells the blocks around it and behind it.
fn power(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], next: BlockState) {
    if level.set_block(host, pos, next, everyone()).is_ok() {
        notify(host, level, pos, next);
    }
}

fn notify(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let behind = {
        let facts = host.block_states();
        attached_to(property(&facts, state, "face"), property(&facts, state, "facing"))
    };
    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    let _ = level.update_neighbors(host, offset(pos, behind), state, NeighbourUpdate::Neighbours);
}

/// The direction of the block a lever or button is on.
fn attached_to(face: Option<&str>, facing: Option<&str>) -> Direction {
    match face {
        Some("floor") => Direction::Down,
        Some("ceiling") => Direction::Up,
        _ => opposite_direction(horizontal(facing)),
    }
}

fn perform(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    action: Use,
    state: BlockState,
) -> Option<()> {
    let level = host.level(click.dimension.key().id())?;
    let player = host.player(click.player)?;
    let pos = click.pos;
    let block = state.block().id(&*host)?.to_owned();
    let with = |host: &dyn ServerHost, state: BlockState, name: &str, value: &str| {
        state.with(&host.block_states(), name, value).ok()
    };
    let changed = |host: &mut dyn ServerHost, event: &str, state: BlockState| {
        let context = GameEventContext {
            source_entity: Some(player.entity()),
            affected_state: Some(state),
        };
        let _ = level.game_event(host, event, crate::center(pos), context);
    };
    match action {
        Use::Spend => {}
        Use::Flip => {
            let on = property(&host.block_states(), state, "powered") != Some("true");
            let next = with(&*host, state, "powered", if on { "true" } else { "false" })?;
            power(host, level, pos, next);
            sound_at(host, level, pos, "minecraft:block.lever.click", 0.3, if on { 0.6 } else { 0.5 });
            let event = if on { "minecraft:block_activate" } else { "minecraft:block_deactivate" };
            changed(host, event, next);
        }
        Use::Press => {
            let next = with(&*host, state, "powered", "true")?;
            power(host, level, pos, next);
            let ticks = i32::try_from(linked_button_duration(&block)).unwrap_or(20);
            let _ =
                level.schedule_block_tick(host, pos, state.block(), ticks, TickPriority::Normal);
            sound_at(host, level, pos, &button_sound(&block, true), 1.0, 1.0);
            changed(host, "minecraft:block_activate", next);
        }
        Use::Step(up) => {
            let before = strength(&host.block_states(), state);
            let after = stepped(before, up);
            if after != before {
                let next = with(&*host, state, POWER, &after.to_string())?;
                // The blocks around it hear of it once it has rested (`AnalogLeverBlockEntity`).
                level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS).ok()?;
                let entity = host.block_entity(level, pos)?;
                let timer = Compound::from([(CHANGE_TIMER.into(), Tag::Int(CHANGE_TICKS))]);
                let _ = entity.merge_data_quiet(host, timer);
            }
            let pitch = 0.25 + (after as f32 + 5.0) / 15.0 * 0.5;
            sound_at(host, level, pos, "minecraft:block.lever.click", 0.2, pitch);
        }
        Use::Lock => {
            let next = with(&*host, state, "locked", "true")?;
            if !held::use_one(host, player, click.hand) {
                return None;
            }
            level.set_block(host, pos, next, everyone()).ok()?;
            changed(host, "minecraft:block_change", next);
            let _ = level.level_event(host, 3003, pos, 0);
        }
        Use::Unlock => {
            let next = with(&*host, state, "locked", "false")?;
            level.set_block(host, pos, next, everyone()).ok()?;
            changed(host, "minecraft:block_change", next);
            sound_at(host, level, pos, "minecraft:item.axe.wax_off", 1.0, 1.0);
            let _ = level.level_event(host, 3004, pos, 0);
            if player.is_creative(&*host) != Some(true)
                && let Some(living) = host.living(player.entity())
            {
                let slot = match click.hand {
                    Hand::Main => EquipmentSlot::MainHand,
                    Hand::Off => EquipmentSlot::OffHand,
                };
                let _ = living.hurt_and_break(host, slot, 1);
            }
        }
        Use::Attach(linked) => {
            let next = released(&*host, copied(&*host, state, linked)?, linked);
            if !held::use_one(host, player, click.hand) {
                return None;
            }
            power(host, level, pos, next);
            sound_at(host, level, pos, "create:controller_put", 1.0, 1.0);
        }
        Use::Detach(all) => {
            let base = base_of(&block)?;
            let next = released(&*host, copied(&*host, state, base)?, base);
            power(host, level, pos, next);
            sound_at(host, level, pos, "create:controller_take", 1.0, 1.0);
            if player.is_creative(&*host) != Some(true)
                && let Some(stack) = held::stack(&*host, TRANSMITTER, 1)
            {
                let _ = player.give_stack(host, stack);
            }
            if all {
                pick_up(host, level, player, pos);
            }
        }
    }
    Some(())
}

/// A button is let go when its transmitter goes on or comes off (`checkPressed`): nothing times
/// the new block.
fn released(host: &dyn ServerHost, state: BlockState, block: &str) -> BlockState {
    if block.ends_with("_button") {
        state.with(&host.block_states(), "powered", "false").unwrap_or(state)
    } else {
        state
    }
}

fn strength(facts: &impl BlockMetadata, state: BlockState) -> i32 {
    property(facts, state, POWER).and_then(|p| p.parse().ok()).unwrap_or(0)
}

// ---------------------------------------------------------------------------------------------
// The parts

struct LinkedInputPart;

fn answer(
    mut host: HostSide<'_>,
    click: &BlockClick<'_>,
    state: BlockState,
    action: Option<Use>,
) -> Option<InteractionResult> {
    let action = action?;
    if let HostSide::Server(host) = host.reborrow()
        && action != Use::Spend
    {
        perform(host, click, action, state)?;
    }
    Some(if action == Use::Spend { InteractionResult::Consume } else { InteractionResult::Success })
}

fn is_axe(host: &dyn Host, stack: &ItemStack) -> bool {
    Identifier::parse("minecraft:axes")
        .ok()
        .and_then(|tag| host.tags().key(&tag))
        .is_some_and(|tag| host.tags().is_in_tag(stack.item(), tag.typed()) == Some(true))
}

/// Whether the block behind still holds it (`FaceAttachedHorizontalDirectionalBlock.canAttach`).
/// A view that can't tell keeps it.
fn held_up(level: &dyn LevelHost, pos: [i32; 3], state: BlockState) -> bool {
    let facts = level.block_states();
    let behind = attached_to(property(&facts, state, "face"), property(&facts, state, "facing"));
    let toward = match opposite_direction(behind) {
        Direction::Down => BlockFace::Down,
        Direction::Up => BlockFace::Up,
        Direction::North => BlockFace::North,
        Direction::South => BlockFace::South,
        Direction::West => BlockFace::West,
        Direction::East => BlockFace::East,
    };
    let to = direction_offset(behind);
    let at = [pos[0] + to[0], pos[1] + to[1], pos[2] + to[2]];
    level.block_face_sturdy(at, toward, SupportType::Full).unwrap_or(true)
}

#[mod_api::sunrise_part]
impl BlockPart for LinkedInputPart {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let yaw = match event.context.source {
            PlacementSource::Player { yaw, .. } => yaw,
            _ => 0.0,
        };
        let (face, facing) = linked_input_placement(event.context.face, yaw);
        let s = level
            .state_with_property(event.state, "face", face)
            .unwrap_or(event.state);
        let s = level.state_with_property(s, "facing", facing).unwrap_or(s);
        Some(Some(s))
    }

    fn use_item_on(
        &self,
        host: HostSide<'_>,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let action = {
            let host: &dyn Host = match &host {
                HostSide::Client(host) => &**host,
                HostSide::Server(host) => &**host,
            };
            let stack = event.click.stack?;
            let locked = property(&host.block_states(), event.state, "locked") == Some("true");
            let honeycomb = stack.item().id(host) == Some("minecraft:honeycomb");
            wax_use(honeycomb, is_axe(host, stack), locked)
        };
        answer(host, event.click, event.state, action)
    }

    fn use_without_item(
        &self,
        host: HostSide<'_>,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let action = {
            let host: &dyn Host = match &host {
                HostSide::Client(host) => &**host,
                HostSide::Server(host) => &**host,
            };
            if host.player(event.click.player)?.is_spectator(host) == Some(true) {
                return Some(InteractionResult::Pass);
            }
            let (block, _, at) = clicked(host, event.click)?;
            block_use(&block, at)
        };
        if action.is_none() {
            return Some(InteractionResult::Pass);
        }
        answer(host, event.click, event.state, action)
    }

    fn can_survive(&self, level: LevelSide, event: &mut CanSurviveEvent) -> Option<bool> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        Some(held_up(level, [event.pos.x, event.pos.y, event.pos.z], event.state))
    }

    /// It breaks with its drops once the block it is on is gone.
    fn update_shape(
        &self,
        level: &mut dyn LevelTicksHost,
        event: &mut UpdateShapeEvent,
    ) -> Option<BlockState> {
        let behind = {
            let facts = level.block_states();
            attached_to(property(&facts, event.state, "face"), property(&facts, event.state, "facing"))
        };
        if event.direction != behind
            || held_up(&*level, [event.pos.x, event.pos.y, event.pos.z], event.state)
        {
            return None;
        }
        level.block_state_id("minecraft:air")
    }

    /// The scheduled tick that lets a button go (`ButtonBlock.tick`). It is saved with the chunk,
    /// so a button pressed as the world closes still comes out.
    fn tick_block(&self, level: &mut dyn LevelWriteHost, event: &mut TickBlockEvent) -> Flow {
        let pressed = {
            let facts = level.block_states();
            property(&facts, event.state, "powered") == Some("true")
        };
        if pressed && level.state_block(event.state).is_some_and(is_linked_button) {
            RELEASED.with_borrow_mut(|all| {
                all.push((
                    event.dimension.key().id().to_owned(),
                    [event.pos.x, event.pos.y, event.pos.z],
                ));
            });
        }
        Flow::Cancel
    }

    fn is_signal_source(&self, _level: &dyn LevelHost, event: &mut IsSignalSourceEvent) {
        event.source = true;
    }

    fn block_signal(&self, level: &dyn LevelHost, event: &mut BlockSignalEvent) {
        let facts = level.block_states();
        let analog = property(&facts, event.state, POWER).and_then(|p| p.parse::<i32>().ok());
        let strength = analog.unwrap_or_else(|| {
            powered_signal(property(&facts, event.state, "powered"))
        });
        let reached = linked_input_signal(
            property(&facts, event.state, "face").unwrap_or("wall"),
            property(&facts, event.state, "facing").unwrap_or("north"),
            strength > 0,
            Direction::ALL[event.face as usize],
            event.direct,
        );
        event.signal = if reached > 0 { strength } else { 0 };
    }
}

thread_local! {
    /// The buttons whose time was up this tick. A block tick's own view of the level can't tell
    /// the block behind or play a sound, so the level's tick finishes them.
    static RELEASED: std::cell::RefCell<Vec<(String, [i32; 3])>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Lets go of the buttons whose time was up.
pub fn release_buttons(host: &mut dyn ServerHost, level: LevelRef, dim: &str) {
    let due: Vec<_> =
        RELEASED.with_borrow_mut(|all| all.extract_if(.., |(at, _)| at == dim).collect());
    for (_, pos) in due {
        let Some(state) = level.block_state(&*host, pos) else { continue };
        let Some(block) = state.block().id(&*host).map(str::to_owned) else { continue };
        if !is_linked_button(&block) {
            continue;
        }
        let Ok(next) = state.with(&host.block_states(), "powered", "false") else { continue };
        power(host, level, pos, next);
        sound_at(host, level, pos, &button_sound(&block, false), 1.0, 1.0);
        let context = GameEventContext { source_entity: None, affected_state: Some(next) };
        let _ = level.game_event(host, "minecraft:block_deactivate", crate::center(pos), context);
    }
}

pub fn clear() {
    RELEASED.with_borrow_mut(Vec::clear);
}

/// The analog lever's timer and its turning handle.
struct AnalogLeverPart;

#[mod_api::sunrise_part]
impl BlockPart for AnalogLeverPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for AnalogLeverPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let new = event.subject.with_view(|v| {
            let old = v.nbt().get(&SENT.into()).is_none();
            (old && v.nbt().get(&CHANGE_TIMER.into()).is_none()).then(|| (v.position(), v.level()))
        });
        if let Some(Some((pos, level))) = new {
            let host = event.subject.host();
            let sent = switched_on(host, level, pos);
            event.subject.with_view(|mut v| v.set_nbt(SENT.into(), Some(Tag::Int(sent))));
            #[cfg(not(test))]
            create::api::links::notify_signal_change(event.subject.host(), level, pos);
            return;
        }
        let Some(Some((pos, level, left))) = event.subject.with_view(|mut v| {
            let Some(Tag::Int(left @ 1..)) = v.nbt().get(&CHANGE_TIMER.into()) else {
                return None;
            };
            let left = (*left).min(CHANGE_TICKS) - 1;
            v.set_nbt(CHANGE_TIMER.into(), Some(Tag::Int(left)));
            Some((v.position(), v.level(), left))
        }) else {
            return;
        };
        if left > 0 {
            return;
        }
        let host = event.subject.host();
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        if state.block().id(&*host) != Some(ANALOG_LEVER) {
            return;
        }
        let (strength, next) = {
            let facts = host.block_states();
            let strength = strength(&facts, state);
            let on = if strength > 0 { "true" } else { "false" };
            (strength, state.with(&facts, "powered", on).unwrap_or(state))
        };
        event.subject.with_view(|mut v| v.set_nbt(SENT.into(), Some(Tag::Int(strength))));
        let host = event.subject.host();
        power(host, level, pos, next);
        #[cfg(not(test))]
        create::api::links::notify_signal_change(host, level, pos);
    }

    /// `AnalogLeverRenderer`: the handle leans a quarter turn at full strength, and the light goes
    /// from dark to bright red.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        if event.block != ANALOG_LEVER {
            return;
        }
        let (strength, tip, yaw) = {
            let facts = host.block_states();
            let tip = match property(&facts, event.state, "face") {
                Some("floor") => 0.0,
                Some("ceiling") => 180.0,
                _ => 90.0,
            };
            let yaw = match horizontal(property(&facts, event.state, "facing")) {
                Direction::East => 90.0,
                Direction::North => 180.0,
                Direction::West => 270.0,
                _ => 0.0,
            };
            (strength(&facts, event.state), tip, yaw)
        };
        let draw = &mut *event.draw;
        draw.push();
        draw.rotate_about([0.0, 1.0, 0.0], yaw, [0.5; 3]);
        draw.rotate_about([1.0, 0.0, 0.0], tip, [0.5; 3]);
        if let Some(light) = create_kinetics::model(LEVER_MODELS[1]) {
            let _ = draw.model(light, 0xFF00_0000 | light_color(strength));
        }
        draw.rotate_about(
            [1.0, 0.0, 0.0],
            strength as f32 / 15.0 * 90.0,
            [0.5, 1.0 / 16.0, 0.5],
        );
        if let Some(handle) = create_kinetics::model(LEVER_MODELS[0]) {
            let _ = draw.model(handle, 0xFFFF_FFFF);
        }
        draw.pop();
        draw.keep();
    }
}

/// The strength of a lever that never sent one. Before 0.2.6 the lever was only on or off, at 15:
/// one saved switched on is brought to that strength.
fn switched_on(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> i32 {
    let Some(state) = level.block_state(&*host, pos) else {
        return 0;
    };
    let next = {
        let facts = host.block_states();
        if state.block().id(&*host) != Some(ANALOG_LEVER) {
            return 0;
        }
        let strength = strength(&facts, state);
        if strength > 0 || property(&facts, state, "powered") != Some("true") {
            return strength;
        }
        state.with(&facts, POWER, "15")
    };
    if let Ok(next) = next {
        power(host, level, pos, next);
    }
    15
}

/// `Color.mixColors(0x2C0300, 0xCD0000, strength / 15)`.
fn light_color(strength: i32) -> u32 {
    let mix = |from: f32, to: f32| (from + (to - from) * strength as f32 / 15.0) as u32;
    (mix(44.0, 205.0) << 16) | (mix(3.0, 0.0) << 8)
}

/// What the lever or button sends over its link.
fn sent_signal(powered: Option<&str>, analog: bool, data: &Compound) -> i32 {
    if !analog {
        return powered_signal(powered);
    }
    match data.get(&SENT.into()) {
        Some(Tag::Int(sent)) => (*sent).clamp(0, 15),
        _ => 0,
    }
}

fn powered_signal(powered: Option<&str>) -> i32 {
    if powered == Some("true") { 15 } else { 0 }
}

pub fn register(r: &mut dyn Registrar) {
    for id in BLOCKS {
        let key = r.block_key(id);
        r.block_part(key, LinkedInputPart);
    }
    let kind = r.block_entity_type("linked_transmitter").blocks(&BLOCKS).build();
    let _ = r.block_entity_part(&kind, AnalogLeverPart);
    #[cfg(not(test))]
    {
        use create::api::goggles::{for_goggles, register_goggle_tooltip};
        use create::api::links::{FrequencySlot, LinkParticipant, LinkSlots, register_link};
        for id in BLOCKS {
            let registered = register_link(r, id, &kind, |query| {
                let face = query.property("face");
                let shown = if query.property("locked") == Some("true") {
                    LinkSlots::none()
                } else {
                    let (side, at, [yaw, tip]) = slots(face, query.property("facing"));
                    let [first, last] =
                        at.map(|at| FrequencySlot::new(at, side).with_rotation(yaw, tip));
                    LinkSlots::new(first, last)
                };
                Some(LinkParticipant::transmitter(shown, |signal| {
                    sent_signal(
                        signal.property("powered"),
                        signal.property(POWER).is_some(),
                        signal.data,
                    )
                }))
            });
            if let Err(error) = registered {
                log::error!("could not register {id} as a link transmitter: {error}");
            }
        }
        let tooltip = register_goggle_tooltip(ANALOG_LEVER, |q, lines| {
            let power = q.properties.iter().find(|(name, _)| *name == POWER);
            let Some((_, power)) = power else {
                return false;
            };
            let text = mod_api::Text::translate(
                "create.tooltip.analogStrength",
                vec![mod_api::Text::literal(*power)],
            );
            lines.push(for_goggles(text, 0));
            true
        });
        if let Err(error) = tooltip {
            log::error!("the linked analog lever's goggle line was refused: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::Value;

    fn block_json(id: &str) -> Value {
        let name = id.strip_prefix("create_connected:").unwrap();
        let file = format!("data/create_connected/sunrise/block/{name}.json");
        mod_api::serde_json::from_str(&std::fs::read_to_string(&file).expect(&file)).unwrap()
    }

    #[test]
    fn every_linked_block_goes_back_to_what_it_was_made_of() {
        for id in BLOCKS {
            match base_of(id) {
                Some(base) => assert_eq!(link_redstone_input(base), Some(id)),
                None => assert_eq!(id, "create_connected:linked_throttle_lever"),
            }
        }
    }

    /// The slots were on the lever or button itself, where they took the clicks meant for it.
    #[test]
    fn the_frequency_slots_are_on_the_transmitters_plate() {
        for face in ["wall", "floor", "ceiling"] {
            for facing in ["north", "south", "east", "west"] {
                let (side, at, _) = slots(Some(face), Some(facing));
                let [low, high] = plate(Some(face), Some(facing));
                let out = direction_offset(side);
                for slot in at {
                    for i in 0..3 {
                        if out[i] == 0 {
                            assert!((low[i]..=high[i]).contains(&slot[i]), "{face} {facing}");
                        }
                    }
                    let axis = (0..3).find(|i| out[*i] != 0).unwrap();
                    let surface = if out[axis] > 0 { high[axis] } else { low[axis] };
                    let height = (slot[axis] - surface) * f64::from(out[axis]);
                    assert!((0.0..0.01).contains(&height), "{face} {facing}: {height}");
                }
                assert!(!on_plate(Some(face), Some(facing), [0.5; 3]));
            }
        }
    }

    /// Each declared outline has the plate among its boxes, where a click is taken for it.
    #[test]
    fn the_plate_is_part_of_every_outline() {
        for id in BLOCKS {
            let json = block_json(id);
            let shapes = json["shapes"]["values"].as_object().unwrap();
            for face in ["wall", "floor", "ceiling"] {
                for facing in ["north", "south", "east", "west"] {
                    let key = format!("{face},{facing}");
                    let boxes = shapes
                        .iter()
                        .find(|(name, _)| name.starts_with(&key))
                        .unwrap_or_else(|| panic!("{id}: {key}"))
                        .1;
                    let [low, high] = plate(Some(face), Some(facing));
                    let same = |b: &Value| {
                        (0..3).all(|i| {
                            (b[i].as_f64().unwrap() - low[i]).abs() < 1e-6
                                && (b[i + 3].as_f64().unwrap() - high[i]).abs() < 1e-6
                        })
                    };
                    assert!(boxes.as_array().unwrap().iter().any(same), "{id}: {key}");
                }
            }
        }
    }

    #[test]
    fn clicks_go_to_the_plate_or_the_lever() {
        let lever = "create_connected:linked_lever";
        let button = "create_connected:linked_oak_button";
        let at = Clicked::default();
        let plate = Clicked { plate: true, ..at };
        let sneaking = Clicked { sneaking: true, ..at };
        assert_eq!(block_use(lever, at), Some(Use::Flip));
        assert_eq!(block_use(lever, plate), None, "left to the link's slots");
        assert_eq!(block_use(lever, Clicked { locked: true, ..plate }), Some(Use::Spend));
        assert_eq!(block_use(lever, Clicked { locked: true, ..at }), Some(Use::Flip));
        assert_eq!(block_use(lever, sneaking), Some(Use::Spend));
        assert_eq!(block_use(button, at), Some(Use::Press));
        assert_eq!(block_use(button, Clicked { powered: true, ..at }), Some(Use::Spend));
        assert_eq!(block_use(ANALOG_LEVER, at), Some(Use::Step(true)));
        assert_eq!(block_use(ANALOG_LEVER, sneaking), Some(Use::Step(false)));
    }

    #[test]
    fn the_transmitter_goes_on_and_the_wrench_takes_it_off() {
        let lever = "create_connected:linked_lever";
        let at = Clicked::default();
        let plate = Clicked { plate: true, ..at };
        assert_eq!(item_use("minecraft:lever", TRANSMITTER, at), Some(Use::Attach(lever)));
        assert_eq!(item_use("create:analog_lever", TRANSMITTER, at), Some(Use::Attach(ANALOG_LEVER)));
        assert_eq!(item_use(lever, TRANSMITTER, at), None);
        assert_eq!(item_use(lever, "create:wrench", at), None, "the lever itself flips");
        assert_eq!(item_use(lever, "create:wrench", plate), Some(Use::Detach(false)));
        assert_eq!(item_use(lever, "create:wrench", Clicked { locked: true, ..plate }), None);
        let sneaking = Clicked { sneaking: true, ..at };
        assert_eq!(item_use(lever, "create:wrench", sneaking), Some(Use::Detach(true)));
        assert_eq!(item_use("minecraft:lever", "create:wrench", at), None);
    }

    #[test]
    fn honeycomb_locks_and_an_axe_unlocks() {
        assert_eq!(wax_use(true, false, false), Some(Use::Lock));
        assert_eq!(wax_use(true, false, true), None);
        assert_eq!(wax_use(false, true, true), Some(Use::Unlock));
        assert_eq!(wax_use(false, true, false), None);
    }

    /// The analog lever was a plain one, on at 15 or off.
    #[test]
    fn the_analog_lever_has_sixteen_strengths() {
        assert_eq!((stepped(0, true), stepped(15, true)), (1, 15));
        assert_eq!((stepped(3, false), stepped(0, false)), (2, 0));
        let power = &block_json(ANALOG_LEVER)["state_properties"][POWER];
        assert!(!power.is_null());
        assert_eq!((light_color(0), light_color(15)), (0x2C_0300, 0xCD_0000));
        let data = Compound::from([(SENT.into(), Tag::Int(7))]);
        assert_eq!(sent_signal(Some("true"), true, &data), 7);
        assert_eq!(sent_signal(Some("true"), true, &Compound::new()), 0);
        assert_eq!(sent_signal(Some("true"), false, &data), 15);
        assert_eq!(sent_signal(Some("false"), false, &data), 0);
    }

    #[test]
    fn buttons_click_as_what_they_are_made_of() {
        let sound = |name: &str, on| button_sound(&format!("create_connected:linked_{name}"), on);
        assert_eq!(sound("oak_button", true), "minecraft:block.wooden_button.click_on");
        assert_eq!(sound("stone_button", false), "minecraft:block.stone_button.click_off");
        assert_eq!(sound("warped_button", true), "minecraft:block.nether_wood_button.click_on");
        assert_eq!(sound("cherry_button", true), "minecraft:block.cherry_wood_button.click_on");
    }
}
