//! The tweaked lectern controller block and its block entity.
//!
//! Upstream's `TweakedLecternControllerBlock` is a lectern holding a tweaked
//! linked controller, and `TweakedLecternControllerBlockEntity` is the state in
//! it: who is using it, the controller's frequency items, whether full precision
//! axis values are used, and the button/axis state a client sends. The state
//! decoded here; the server's wireless link output is in `wireless`.

use crate::controller::ControllerData;
use crate::output::{AXES, ControllerRedstoneOutput};
use std::cell::RefCell;
use std::sync::OnceLock;
use mod_api::{
    AnalogOutputEvent, BlockEntityPart, BlockEntityRef, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart, BlockState, BlockUpdateFlags, Compound, Hand,
    HasAnalogOutputEvent, Host, HostBlockStates, HostSide, InteractionResult, ItemStack, JavaString, ItemKey, LevelRandomHost, LevelRef,
    PlayerRef, PreRemoveSideEffectsEvent, Registrar, ServerHost, SoundSource, Tag, UseItemOnEvent, UseWithoutItemEvent,
};

/// The block's id.
pub const BLOCK: &str = "create_tweaked_controllers:tweaked_lectern_controller";
/// The controller item it holds.
pub const CONTROLLER: &str = "create_tweaked_controllers:tweaked_linked_controller";
/// The player persistent-data flag upstream sets while a player uses a lectern
/// (`IsUsingLecternController`).
pub const USER_FLAG: &str = "IsUsingLecternController";

/// Upstream's saved `UseFullPrecision`.
const USE_FULL_PRECISION: &str = "UseFullPrecision";
/// Upstream's saved `ControllerData` (an `ItemContainerContents`).
const CONTROLLER_DATA: &str = "ControllerData";
/// Upstream's saved `User` (a UUID int array).
const USER: &str = "User";
/// A transient data slot holding `deactivatedThisTick`, which upstream keeps in
/// memory: set when a user stops in a tick so the same tick cannot start again.
const DEACTIVATED_SLOT: u32 = 0;

static CONTROLLER_KEY: OnceLock<ItemKey> = OnceLock::new();

thread_local! {
    /// The users of lecterns that are gone, whose flag the next level tick takes off.
    static LEFT: RefCell<Vec<u128>> = const { RefCell::new(Vec::new()) };
}

/// `TweakedLecternControllerBlock.getRequiredItems`: a lectern and a controller.
#[cfg(not(test))]
fn register_schematic_cost() {
    use create::api::schematics::{ItemRequirement, register_item_requirement};
    let refused = register_item_requirement(BLOCK, |_| {
        Some(ItemRequirement::Items(vec![
            ("minecraft:lectern".into(), 1),
            (CONTROLLER.into(), 1),
        ]))
    });
    if let Err(e) = refused {
        log::error!("the tweaked lectern controller's schematic cost was refused: {e}");
    }
}

/// Takes the flag off the players whose lectern is gone (`dropController`'s `stopUsing`).
pub fn release_users(host: &mut dyn ServerHost) {
    for user in LEFT.with_borrow_mut(std::mem::take) {
        if let Some(player) = host.player(user) {
            set_using_flag(host, player, false);
        }
    }
}

/// The block and block entity parts of the tweaked lectern controller.
pub fn register(r: &mut dyn Registrar) {
    let block = r.block_key(BLOCK);
    let _ = CONTROLLER_KEY.set(r.item_key(CONTROLLER));
    r.block_part(block, LecternBlockPart);
    let kind = r
        .block_entity_type("tweaked_lectern_controller")
        .blocks(&[BLOCK])
        .build();
    #[cfg(not(test))]
    register_schematic_cost();
    if let Err(e) = r.block_entity_part(&kind, LecternBlockEntityPart) {
        log::error!("the tweaked lectern controller's block entity was refused: {e:?}");
    }
}

/// The saved lectern state, as upstream's block entity keeps it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Saved {
    /// The controller's frequency items.
    pub controller: ControllerData,
    /// The player using the lectern, as a UUID.
    pub user: Option<u128>,
    /// Whether axis values are sent in full precision.
    pub use_full_precision: bool,
}

impl Saved {
    /// The saved keys, with `ControllerData` left as its raw tag for the host
    /// to decode.
    fn read_raw(nbt: &Compound) -> (Option<Tag>, Option<u128>, bool) {
        (
            nbt.get(&JavaString::from(CONTROLLER_DATA)).cloned(),
            read_uuid(nbt.get(&JavaString::from(USER))),
            matches!(nbt.get(&JavaString::from(USE_FULL_PRECISION)), Some(Tag::Byte(value)) if *value != 0),
        )
    }

    /// The saved state, decoding the controller data against `host`.
    pub fn read(host: &dyn Host, nbt: &Compound) -> Self {
        let (data, user, use_full_precision) = Self::read_raw(nbt);
        Self {
            controller: ControllerData::decode(host, data.as_ref()),
            user,
            use_full_precision,
        }
    }

    /// Write the saved keys into `nbt`, as upstream's `write` does: precision and
    /// controller data always, the user only while there is one.
    pub fn write(&self, host: &dyn Host, nbt: &mut Compound) {
        nbt.insert(
            USE_FULL_PRECISION.into(),
            Tag::Byte(i8::from(self.use_full_precision)),
        );
        nbt.insert(CONTROLLER_DATA.into(), self.controller.encode(host));
        match self.user {
            Some(user) => {
                nbt.insert(USER.into(), uuid_tag(user));
            }
            None => {
                nbt.remove(&JavaString::from(USER));
            }
        }
    }

}

/// A UUID as `CompoundTag.putUUID` writes it: four ints, most significant first.
pub fn uuid_tag(uuid: u128) -> Tag {
    Tag::IntArray(
        (0..4)
            .map(|i| ((uuid >> (96 - i * 32)) as u32) as i32)
            .collect(),
    )
}

/// `CompoundTag.hasUUID` and `getUUID`: an int array of exactly four ints.
pub fn read_uuid(tag: Option<&Tag>) -> Option<u128> {
    let Tag::IntArray(parts) = tag? else {
        return None;
    };
    if parts.len() != 4 {
        return None;
    }
    let mut uuid = 0u128;
    for (i, part) in parts.iter().enumerate() {
        uuid |= u128::from(*part as u32) << (96 - i * 32);
    }
    Some(uuid)
}

/// The button and axis state a client sends, upstream's `output` and `axis`.
#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    /// The packed buttons and axes.
    pub output: ControllerRedstoneOutput,
    /// The full precision axis values.
    pub axis: [f32; AXES],
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            output: ControllerRedstoneOutput::new(),
            axis: [0.0; AXES],
        }
    }
}

impl Controls {
    /// `ReceiveButtonStates`: the encoded buttons.
    pub fn receive_buttons(&mut self, value: i16) {
        self.output.decode_buttons(value);
    }

    /// `ReceiveAxisStates`: the packed axes.
    pub fn receive_axis(&mut self, value: i32) {
        self.output.decode_axis(value);
    }

    /// `ReceiveFullStates`: the full precision axes.
    pub fn receive_full(&mut self, value: [f32; AXES]) {
        self.axis = value;
    }

    /// `GetButton`.
    pub fn button(&self, index: usize) -> bool {
        self.output.buttons[index]
    }

    /// `GetAxis`.
    pub fn axis_value(&self, index: usize, use_full_precision: bool) -> f32 {
        if use_full_precision {
            self.axis[index]
        } else {
            self.output.get_axis(index, false)
        }
    }
}

/// `TweakedLecternControllerBlockEntity.playerInRange`: the player's position within
/// 0.4 of its block interaction range of the block's centre.
pub fn player_in_range(host: &dyn Host, player: PlayerRef, pos: [i32; 3]) -> bool {
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let Some(reach) = living.attribute_value(host, "minecraft:block_interaction_range")
    else {
        return false;
    };
    let Some(at) = living.entity().position(host) else {
        return false;
    };
    in_range(at, reach, pos)
}

/// The reach test itself: within 0.4 of the block interaction range of the
/// block's centre.
pub fn in_range(at: [f64; 3], interaction_range: f64, pos: [i32; 3]) -> bool {
    let reach = 0.4 * interaction_range;
    distance_sq(at, pos) < reach * reach
}

/// The squared distance from `at` to the centre of the block at `pos`.
fn distance_sq(at: [f64; 3], pos: [i32; 3]) -> f64 {
    (0..3)
        .map(|i| (at[i] - (f64::from(pos[i]) + 0.5)).powi(2))
        .sum()
}

/// `TweakedLecternControllerBlockEntity.playerIsUsingLectern`: the persistent flag.
pub fn player_is_using_lectern(host: &dyn Host, player: PlayerRef) -> bool {
    player.persistent_data(host)
        .is_some_and(|data| data.get(&JavaString::from(USER_FLAG)).is_some())
}

/// Sets or removes the player's `IsUsingLecternController` flag
/// (`player.getPersistentData().putBoolean/remove`).
fn set_using_flag(host: &mut dyn ServerHost, player: PlayerRef, using: bool) {
    let key = JavaString::from(USER_FLAG);
    let value = using.then_some(Tag::Byte(1));
    let _ = player.set_persistent_data_key(host, &key, value.as_ref());
}

/// `startUsing`: the user and the player's flag.
fn start_using(host: &mut dyn ServerHost, entity: BlockEntityRef, player: PlayerRef) {
    if let Some(uuid) = player.entity().uuid(host) {
        let mut saved = read_saved(host, entity);
        saved.user = Some(uuid);
        write_saved(host, entity, &saved);
    }
    set_using_flag(host, player, true);
    let _ = entity.sync(host);
}

/// `stopUsing`: clear the user and flag, and keep the rest of this tick from
/// starting again.
fn stop_using(host: &mut dyn ServerHost, entity: BlockEntityRef, player: Option<PlayerRef>) {
    let mut saved = read_saved(host, entity);
    saved.user = None;
    write_saved(host, entity, &saved);
    if let Some(player) = player {
        set_using_flag(host, player, false);
    }
    let _ = entity.set_data_slot(host, DEACTIVATED_SLOT, 1);
    let _ = entity.sync(host);
}

/// Whether a user stopped earlier in this tick (`deactivatedThisTick`).
fn deactivated_this_tick(host: &dyn Host, entity: BlockEntityRef) -> bool {
    entity
        .data_slots(host)
        .and_then(|slots| slots.first().copied())
        .is_some_and(|value| value != 0)
}

/// The transient data slots the lectern keeps in memory start absent after a
/// load; size the one holding `deactivatedThisTick`.
fn ensure_slots(host: &mut dyn ServerHost, entity: BlockEntityRef) {
    if entity.data_slots(&*host).is_none_or(|slots| slots.is_empty()) {
        let _ = entity.set_data_slots(host, vec![0]);
    }
}

/// The saved state of a lectern, read from its block entity.
fn read_saved(host: &dyn Host, entity: BlockEntityRef) -> Saved {
    entity
        .data(host)
        .map(|nbt| Saved::read(host, &nbt))
        .unwrap_or_default()
}

#[cfg(not(test))]
pub fn wireless_controller(
    host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef,
) -> Option<ControllerData> {
    if level.block_state(host, pos)?.block().id(host)? != BLOCK
        || !player_in_range(host, player, pos)
        || !player_is_using_lectern(host, player)
    {
        return None;
    }
    let saved = read_saved(host, host.block_entity(level, pos)?);
    (saved.user? == player.entity().uuid(host)?).then_some(saved.controller)
}

/// Replace a lectern's saved state. The whole payload is rewritten because a
/// key (the user) may have to go.
fn write_saved(host: &mut dyn ServerHost, entity: BlockEntityRef, saved: &Saved) {
    let mut nbt = entity.data(&*host).unwrap_or_default();
    saved.write(&*host, &mut nbt);
    let _ = entity.replace_data_quiet(host, nbt);
}

/// `tryStartUsing`: no one (and no stop this tick), the player not already using
/// another lectern, in range.
pub fn try_start_using(host: &mut dyn ServerHost, entity: BlockEntityRef, player: PlayerRef) {
    ensure_slots(host, entity);
    let saved = read_saved(host, entity);
    if deactivated_this_tick(host, entity) || saved.user.is_some() {
        return;
    }
    if player_is_using_lectern(host, player) {
        return;
    }
    let Some(pos) = entity.position(&*host) else {
        return;
    };
    if player_in_range(host, player, pos) {
        start_using(host, entity, player);
    }
}

/// `tryStopUsing`: only the lectern's own user may stop it.
pub fn try_stop_using(host: &mut dyn ServerHost, entity: BlockEntityRef, player: PlayerRef) {
    let saved = read_saved(host, entity);
    if saved.user.is_some() && saved.user == player.entity().uuid(host) {
        stop_using(host, entity, Some(player));
    }
}

/// `TweakedLecternControllerBlockEntity.tick`'s server half: validate the user,
/// dropping them when gone, out of range or no longer using a lectern.
fn tick_lectern(host: &mut dyn ServerHost, entity: BlockEntityRef) {
    ensure_slots(host, entity);
    if deactivated_this_tick(&*host, entity) {
        let _ = entity.set_data_slot(host, DEACTIVATED_SLOT, 0);
    }
    let saved = read_saved(host, entity);
    let Some(user) = saved.user else {
        return;
    };
    let Some(player) = host.player(user) else {
        stop_using(host, entity, None);
        return;
    };
    let Some(pos) = entity.position(&*host) else {
        return;
    };
    if !player_in_range(host, player, pos) || !player_is_using_lectern(host, player) {
        stop_using(host, entity, Some(player));
    }
}

/// `setController`: the controller's frequency data, and the put sound.
fn set_controller(host: &mut dyn ServerHost, entity: BlockEntityRef, controller: &ItemStack) {
    let contents = crate::controller::controller_contents(host, controller);
    let mut saved = read_saved(host, entity);
    saved.controller = contents;
    write_saved(host, entity, &saved);
    if let (Some(pos), Some(level)) = (entity.position(&*host), entity.level(&*host)) {
        play(host, level, pos, "minecraft:item.book.put");
    }
}

/// `swapControllers`: the held controller goes into the lectern, and the one
/// there goes into the hand (or is dropped when the hand cannot take it).
pub fn swap_controllers(
    host: &mut dyn ServerHost,
    entity: BlockEntityRef,
    stack: &ItemStack,
    player: PlayerRef,
    hand: Hand,
    state: BlockState,
) {
    let new_controller = stack.clone();
    let Some(living) = host.living(player.entity()) else {
        return;
    };
    let saved = read_saved(host, entity);
    let old_controller = crate::controller::controller_stack(host, &saved.controller);
    let emptied = living.set_hand_item(host, hand, None).unwrap_or(false);
    let hand_empty = living
        .with_hand_item(&*host, hand, |stack| stack.project())
        .flatten()
        .is_none();
    if !(emptied
        && hand_empty
        && old_controller.is_some_and(|old| living.set_hand_item(host, hand, Some(old)).unwrap_or(false)))
    {
        drop_controller(host, entity, state);
    }
    set_controller(host, entity, &new_controller);
}

/// `replaceLectern`: a plain lectern becomes a tweaked one holding `controller`,
/// one of which is taken from `hand` unless the player is in creative.
pub fn replace_lectern(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    lectern_state: BlockState,
    hand: Hand,
    controller: &ItemStack,
    player: PlayerRef,
) {
    let facts = host.block_states();
    let Some(default) = host.block_state_id(BLOCK) else {
        return;
    };
    let (Ok(Some(facing)), Ok(Some(powered))) = (
        lectern_state.property(&facts, "facing"),
        lectern_state.property(&facts, "powered"),
    ) else {
        return;
    };
    let Ok(tweaked) = default.with(&facts, "facing", facing) else {
        return;
    };
    let Ok(tweaked) = tweaked.with(&facts, "powered", powered) else {
        return;
    };
    let controller = if player.is_creative(host) == Some(true) {
        controller.clone()
    } else {
        let Some(living) = host.living(player.entity()) else {
            return;
        };
        let Some(held) = living
            .with_hand_item(&*host, hand, |stack| stack.project())
            .flatten()
        else {
            return;
        };
        let _ = living.set_hand_item(host, hand, held.shrink(1));
        controller.clone()
    };
    if level
        .set_block(
            host,
            pos,
            tweaked,
            BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
        )
        .unwrap_or(false)
        && let Some(entity) = host.block_entity(level, pos)
    {
        set_controller(host, entity, &controller);
    }
}

/// `replaceWithLectern`: the tweaked lectern becomes a plain one, dropping its
/// controller (upstream's `onRemove` does the drop when the block is replaced).
pub fn replace_with_lectern(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
) {
    let facts = host.block_states();
    let Some(plain) = host.block_state_id("minecraft:lectern") else {
        return;
    };
    let (Ok(Some(facing)), Ok(Some(powered))) = (
        state.property(&facts, "facing"),
        state.property(&facts, "powered"),
    ) else {
        return;
    };
    let Ok(lectern) = plain.with(&facts, "facing", facing) else {
        return;
    };
    let Ok(lectern) = lectern.with(&facts, "powered", powered) else {
        return;
    };
    play(host, level, pos, "minecraft:entity.item_frame.remove_item");
    // Replacing the block drops the controller (`pre_remove_side_effects`).
    let _ = level.set_block(
        host,
        pos,
        lectern,
        BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS,
    );
}

/// `dropController`: stop the user and spawn the controller in front of the lectern.
pub fn drop_controller(host: &mut dyn ServerHost, entity: BlockEntityRef, state: BlockState) {
    let saved = read_saved(host, entity);
    if let Some(user) = saved.user
        && let Some(player) = host.player(user)
    {
        stop_using(host, entity, Some(player));
    }
    let Some(pos) = entity.position(&*host) else {
        return;
    };
    let Some(level) = entity.level(&*host) else {
        return;
    };
    let facts = host.block_states();
    let dir = state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .unwrap_or("north");
    let (dx, dz) = match dir {
        "east" => (1.0, 0.0),
        "west" => (-1.0, 0.0),
        "south" => (0.0, 1.0),
        _ => (0.0, -1.0),
    };
    if let Some(stack) = crate::controller::controller_stack(host, &saved.controller) {
        let _ = level.spawn_item(
            host,
            f64::from(pos[0]) + 0.5 + 0.25 * dx,
            f64::from(pos[1]) + 1.0,
            f64::from(pos[2]) + 0.5 + 0.25 * dz,
            stack,
            10,
        );
    }
    // `controllerData = EMPTY` on what is left: `stopUsing` has already cleared the
    // user, so re-read instead of writing the pre-stop copy back.
    let mut cleared = read_saved(host, entity);
    cleared.controller = ControllerData::default();
    write_saved(host, entity, &cleared);
}

/// Play a sound at the block.
fn play(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: &str) {
    level.play_sound(
        host,
        sound,
        [
            f64::from(pos[0]) + 0.5,
            f64::from(pos[1]) + 0.5,
            f64::from(pos[2]) + 0.5,
        ],
        SoundSource::Blocks,
        1.0,
        1.0,
        None,
    );
}

/// The block behaviour: using the lectern.
struct LecternBlockPart;

#[mod_api::sunrise_part]
impl BlockPart for LecternBlockPart {
    /// `TweakedLecternControllerBlock.useWithoutItem`.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let HostSide::Server(host) = host else {
            return None;
        };
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let level = host.level(click.dimension.key().id())?;
        if !sneaking {
            if !player_in_range(host, player, click.pos) {
                return Some(InteractionResult::Pass);
            }
            if let Some(entity) = host.block_entity(level, click.pos) {
                try_start_using(host, entity, player);
            }
            return Some(InteractionResult::Success);
        }
        replace_with_lectern(host, level, click.pos, event.state);
        Some(InteractionResult::Success)
    }

    /// `TweakedLecternControllerBlock.getAnalogOutputSignal`: always 15.
    fn has_analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    /// `TweakedLecternControllerBlock.getAnalogOutputSignal`: always 15.
    fn analog_output(
        &self,
        _level: &mut dyn mod_api::LevelRandomHost,
        event: &mut AnalogOutputEvent,
    ) {
        event.output = 15;
    }

    /// `TweakedLecternControllerBlock.useItemOn` is `LecternBlock`'s: a lectern that
    /// already holds its book answers `TRY_WITH_EMPTY_HAND` whatever is in hand, so the
    /// game goes on to `useWithoutItem` (start using, or a sneaking conversion). The
    /// template is no lectern, so the book-placement branch of an empty lectern is not
    /// ported; the port's lectern always has its book.
    fn use_item_on(
        &self,
        _host: HostSide,
        _event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        Some(InteractionResult::TryWithEmptyHand)
    }
}

/// The block entity behaviour: the user-validation tick and the client tag.
struct LecternBlockEntityPart;

#[mod_api::sunrise_part]
impl BlockEntityPart for LecternBlockEntityPart {
    /// `TweakedLecternControllerBlock.onRemove`: the controller drops, whatever takes the block
    /// away.
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let (data, user, _) = Saved::read_raw(event.entity.nbt());
        if let Some(user) = user {
            LEFT.with_borrow_mut(|left| left.push(user));
        }
        let stack = CONTROLLER_KEY
            .get()
            .and_then(|key| crate::controller::stack_of_saved(*key, data));
        if let Some(stack) = stack {
            let _ = event.effects.drop_slot(Some(stack));
        }
    }

    /// `TweakedLecternControllerBlockEntity.tick`, server half.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some(entity) = event.subject.with_view(|view| view.handle()) else {
            return;
        };
        let host = event.subject.host();
        tick_lectern(host, entity);
    }

    /// `getUpdateTag`: the user, precision and controller data, so a client can
    /// follow who uses the lectern and with what. The keys are copied as saved,
    /// as upstream's tag is its save data.
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        for key in [CONTROLLER_DATA, USER, USE_FULL_PRECISION] {
            if let Some(value) = event.entity.nbt().get(&JavaString::from(key)) {
                tag.insert(key.into(), value.clone());
            }
        }
        Some(tag)
    }
}

/// The block entity part has no block hooks of its own; `BlockEntityPart`
/// extends `BlockPart`.
#[mod_api::sunrise_part]
impl BlockPart for LecternBlockEntityPart {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuids_are_four_ints_most_significant_first() {
        let uuid = 0x0123456789abcdef_fedcba9876543210_u128;
        let tag = uuid_tag(uuid);
        assert_eq!(
            tag,
            Tag::IntArray(vec![
                0x01234567,
                0x89abcdef_u32 as i32,
                0xfedcba98_u32 as i32,
                0x76543210
            ])
        );
        assert_eq!(read_uuid(Some(&tag)), Some(uuid));
        assert_eq!(read_uuid(None), None);
        assert_eq!(read_uuid(Some(&Tag::IntArray(vec![1, 2, 3]))), None);
        assert_eq!(read_uuid(Some(&Tag::Int(4))), None);
    }

    #[test]
    fn the_saved_keys_round_trip() {
        let host = mod_api::testing::FakeHost::new();
        let mut saved = Saved {
            controller: ControllerData::default(),
            user: Some(42),
            use_full_precision: true,
        };
        let mut nbt = Compound::new();
        saved.write(&host, &mut nbt);
        assert_eq!(Saved::read(&host, &nbt), saved);
        saved.user = None;
        saved.use_full_precision = false;
        saved.write(&host, &mut nbt);
        assert!(!nbt.contains_key(&JavaString::from(USER)));
        assert_eq!(Saved::read(&host, &nbt), saved);
    }

    #[test]
    fn in_range_is_forty_percent_of_the_block_interaction_range() {
        // A 4.5 block interaction range gives a 1.8 reach.
        assert!(in_range([0.5, 0.5, 0.5], 4.5, [0, 0, 0]));
        assert!(in_range([1.5, 0.5, 0.5], 4.5, [0, 0, 0]));
        assert!(!in_range([2.5, 0.5, 0.5], 4.5, [0, 0, 0]));
        // Just past the reach is outside it.
        assert!(!in_range([2.4, 0.5, 0.5], 4.5, [0, 0, 0]));
    }

    #[test]
    fn the_distance_is_to_the_block_centre() {
        assert_eq!(distance_sq([0.5, 0.5, 0.5], [0, 0, 0]), 0.0);
        assert_eq!(distance_sq([1.5, 0.5, 0.5], [0, 0, 0]), 1.0);
        assert_eq!(distance_sq([0.5, 0.5, 0.5], [1, 0, 0]), 1.0);
    }

    #[test]
    fn controls_decode_buttons_and_axes() {
        let mut controls = Controls::default();
        controls.receive_buttons(0b101);
        assert!(controls.button(0));
        assert!(!controls.button(1));
        assert!(controls.button(2));
        controls.receive_axis(0);
        assert_eq!(controls.axis_value(0, false), 0.0);
        controls.receive_full([0.25, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(controls.axis_value(0, true), 0.25);
        assert_eq!(controls.axis_value(0, false), 0.0);
    }

    #[test]
    fn a_negative_axis_is_minus_its_magnitude_over_fifteen() {
        let mut controls = Controls::default();
        controls.receive_axis(0x10 | 0x07);
        assert_eq!(controls.axis_value(0, false), -7.0 / 15.0);
    }
}
