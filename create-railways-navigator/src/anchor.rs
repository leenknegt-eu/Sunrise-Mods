//! The penalty anchor: a block on the track that routes crossing it pay for, so trains prefer
//! another way. A redstone signal from above or below weakens it, a comparator reads what is left.
//!
//! It stands on the track picked with its item, as Create's own track blocks do. Create keeps the
//! track (`TargetTrack`) and the cost on its railway; this module keeps the cost up to date.

use crate::old_blocks;
use crate::wrench::is_wrench;
use mod_api::{
    AnalogOutputEvent, BlockEntityEvent, BlockEntityPart, BlockEntityTickEvent, BlockPart,
    BlockState, BlockUpdateFlags, Component, Compound, Direction, Hand, HasAnalogOutputEvent, Host,
    HostBlockStates, HostSide, Identifier, InteractionResult, ItemPart, ItemStack, LevelRandomHost,
    LevelRef, LevelSide, NeighbourUpdate, OnBlockPlacedByEvent, PlayerRef, Registrar, ServerHost,
    SoundSource, Tag, Text, UseItemOnEvent, UseOnEvent,
};

pub const ANCHOR: &str = "createrailwaysnavigator:penalty_anchor";
pub const MAX_PENALTY: i32 = 1000;
/// The wrench sets it in steps of ten.
pub const STEP: i32 = 10;
const DEFAULT_PENALTY: i32 = 50;

const PENALTY: &str = "Penalty";
/// The redstone signal it was last seen with.
const SIGNAL: &str = "Signal";
/// The cost the railway was last told.
const APPLIED: &str = "Applied";
/// Where the picked track is, on the item.
const PICKED: &str = "createrailwaysnavigator:track";
/// `TrackTargetingBlockItem`: a block stands less than this far from its track.
const REACH: i64 = 16;

pub fn register(r: &mut dyn Registrar) {
    let kind = r
        .block_entity_type("penalty_anchor_block_entity")
        .blocks(&[ANCHOR])
        .build();
    if let Err(e) = r.block_entity_part(&kind, Anchor) {
        log::error!("the penalty anchor's block entity was refused: {e:?}");
    }
    let key = r.item_key(ANCHOR);
    r.item_part(key, AnchorItem);
    #[cfg(not(test))]
    {
        use create::api::trains::points::{PointSpec, register_point};
        // Switched off it costs nothing but stays on the track.
        if let Err(e) = register_point(r, ANCHOR, &kind, |q| {
            Some(PointSpec::new(effective(q.data).unsigned_abs(), false))
        }) {
            log::error!("the penalty anchor is no point on the track: {e}");
        }
    }
}

fn int(data: &Compound, key: &str) -> Option<i32> {
    match data.get(&key.into()) {
        Some(Tag::Int(v)) => Some(*v),
        _ => None,
    }
}

/// The nearest cost the wrench can set.
fn allowed(penalty: i32) -> i32 {
    penalty.clamp(0, MAX_PENALTY) / STEP * STEP
}

/// The cost it is set to.
fn penalty(data: &Compound) -> i32 {
    int(data, PENALTY).map_or(DEFAULT_PENALTY, allowed)
}

/// The cost left under its redstone signal: none at full strength.
fn effective(data: &Compound) -> i32 {
    let signal = int(data, SIGNAL).unwrap_or(0).clamp(0, 15);
    penalty(data) * (15 - signal) / 15
}

/// What a comparator reads: 1 to 15 while it costs anything.
fn comparator(cost: i32) -> i32 {
    if cost <= 0 {
        0
    } else {
        1 + cost * 14 / MAX_PENALTY
    }
}

/// The signal it gets from above and below.
fn signal(host: &dyn Host, level: LevelRef, [x, y, z]: [i32; 3]) -> Option<i32> {
    let above = level.signal(host, [x, y + 1, z], Direction::Up)?;
    let below = level.signal(host, [x, y - 1, z], Direction::Down)?;
    Some(above.max(below).clamp(0, 15))
}

/// Tells the railway the cost at `pos`. None when it can't be told now.
#[cfg(not(test))]
fn apply(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<bool> {
    use create::api::trains::points::{RefreshError, refresh};
    match refresh(host, level, pos) {
        Ok(()) => Some(true),
        Err(RefreshError::Unavailable) => None,
        Err(_) => Some(false),
    }
}

#[cfg(test)]
fn apply(_: &dyn ServerHost, _: LevelRef, _: [i32; 3]) -> Option<bool> {
    None
}

fn with_flag(host: &dyn Host, state: BlockState, key: &str, on: bool) -> BlockState {
    let on = if on { "true" } else { "false" };
    state.with(&host.block_states(), key, on).unwrap_or(state)
}

fn tick(event: &mut BlockEntityTickEvent<'_>) {
    let Some((entity, pos, level)) = event
        .subject
        .with_view(|v| (v.handle(), v.position(), v.level()))
    else {
        return;
    };
    let host = event.subject.host();
    let (Some(signal), Some(mut data)) = (signal(&*host, level, pos), entity.data(&*host)) else {
        return;
    };
    if int(&data, SIGNAL) != Some(signal) {
        data.insert(SIGNAL.into(), Tag::Int(signal));
        let change = Compound::from([(SIGNAL.into(), Tag::Int(signal))]);
        if entity.merge_data(host, change).is_err() {
            return;
        }
    }
    let Some(state) = level.block_state(&*host, pos) else {
        return;
    };
    let cost = effective(&data);
    let shown = with_flag(&*host, state, "has_input", signal > 0);
    let shown = with_flag(&*host, shown, "enabled", cost > 0);
    if shown != state {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        let _ = level.set_block(host, pos, shown, flags);
    }
    if int(&data, APPLIED) == Some(cost) || apply(&*host, level, pos).is_none() {
        return;
    }
    let change = Compound::from([(APPLIED.into(), Tag::Int(cost))]);
    let _ = entity.merge_data(host, change);
    let _ = level.update_neighbors(host, pos, shown, NeighbourUpdate::OutputSignal);
}

/// Gives the anchors of an earlier version in a loaded chunk their block entities, which makes
/// them points on the railway. They hold no picked track, as that version stored none: Create
/// then takes the straight track right beside the anchor, if there is one.
pub fn upgrade_chunk(host: &mut dyn ServerHost, level: LevelRef, chunk: [i32; 2]) {
    for pos in old_blocks::find(&*host, level, chunk, &[ANCHOR]) {
        if !old_blocks::give_entity(host, level, pos) {
            log::warn!("the penalty anchor at {pos:?} got no block entity");
        }
    }
}

/// The cost the anchor at `pos` is set to; None when there is none.
pub fn setting(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<i32> {
    let state = level.block_state(host, pos)?;
    if state.block().id(host) != Some(ANCHOR) {
        return None;
    }
    Some(penalty(&host.block_entity(level, pos)?.data(host)?))
}

/// Sets the cost of the anchor at `pos`; its next tick tells the railway.
pub fn set(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], penalty: i32) {
    if setting(&*host, level, pos).is_none() {
        return;
    }
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let data = Compound::from([(PENALTY.into(), Tag::Int(allowed(penalty)))]);
    if let Err(e) = entity.merge_data(host, data) {
        log::warn!("the penalty anchor at {pos:?} was not set: {e:?}");
    }
}

struct Anchor;

#[mod_api::sunrise_part]
impl BlockPart for Anchor {
    /// A wrench on one of its sides sets the cost.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?;
        if click.hit.face[1] != 0 {
            return None;
        }
        match host {
            HostSide::Client(host) => {
                let sneaks = host.local_player()?.entity().is_shift_key_down(&*host) == Some(true);
                (!sneaks && is_wrench(&*host, stack)).then_some(InteractionResult::Success)
            }
            HostSide::Server(host) => {
                let player = host.player(click.player)?;
                // Sneaking picks the block up, which is the wrench's own use.
                if !is_wrench(&*host, stack)
                    || player.entity().is_shift_key_down(&*host) == Some(true)
                {
                    return None;
                }
                let level = host.level(click.dimension.key().id())?;
                crate::navigator::open_anchor(host, player, level, click.pos);
                Some(InteractionResult::Success)
            }
        }
    }

    fn has_analog_output(&self, _level: &dyn mod_api::LevelHost, event: &mut HasAnalogOutputEvent) {
        event.output = true;
    }

    fn analog_output(&self, level: &mut dyn LevelRandomHost, event: &mut AnalogOutputEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        event.output = level
            .block_entity(pos)
            .and_then(|entity| level.block_entity_data(entity))
            .map_or(0, |data| comparator(effective(&data)));
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Anchor {
    fn block_entity(
        &self,
        _level: LevelSide,
        _event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        Some(Compound::from([(
            PENALTY.into(),
            Tag::Int(DEFAULT_PENALTY),
        )]))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick(event);
    }
}

/// `minecraft:custom_data`, where the item keeps its picked track.
struct CustomData;

impl Component for CustomData {
    type Value = Compound;

    fn id(&self) -> &str {
        "minecraft:custom_data"
    }

    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }

    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

fn position(tag: Option<&Tag>) -> Option<[i32; 3]> {
    match tag {
        Some(Tag::IntArray(p)) => p[..].try_into().ok(),
        _ => None,
    }
}

fn picked(stack: &ItemStack) -> Option<[i32; 3]> {
    position(stack.get(&CustomData)?.get(&PICKED.into()))
}

fn pick(stack: &mut ItemStack, track: Option<[i32; 3]>) {
    let mut custom = stack.get(&CustomData).unwrap_or_default();
    match track {
        Some(track) => {
            custom.insert(PICKED.into(), Tag::IntArray(track.to_vec()));
        }
        None => {
            custom.remove(&PICKED.into());
        }
    }
    if custom.is_empty() {
        stack.remove(&CustomData);
    } else {
        let _ = stack.set(&CustomData, custom);
    }
}

/// `closerThan`.
fn within_reach(track: [i32; 3], placed: [i32; 3]) -> bool {
    let far: i64 = track
        .iter()
        .zip(placed)
        .map(|(t, p)| i64::from(*t).abs_diff(i64::from(p)).min(1 << 20) as i64)
        .map(|d| d * d)
        .sum();
    far < REACH * REACH
}

/// Whether a track of this shape can be picked: one with a single way over it.
fn can_pick(shape: &str) -> bool {
    shape != "none" && !shape.starts_with("cr_")
}

/// The anchor's block entity data with the track picked for it, as Create's track blocks keep it.
/// The pick itself does not stay in the components the block took from the item.
fn placed_data(mut data: Compound, pos: [i32; 3], track: [i32; 3]) -> Option<Compound> {
    let mut from = Vec::with_capacity(3);
    for i in 0..3 {
        from.push(track[i].checked_sub(pos[i])?);
    }
    data.insert("TargetTrack".into(), Tag::IntArray(from));
    // The way it faces: it costs the same both ways.
    data.insert("TargetDirection".into(), Tag::Byte(0));
    if let Some(Tag::Compound(components)) = data.get_mut(&"components".into()) {
        if let Some(Tag::Compound(custom)) = components.get_mut(&"minecraft:custom_data".into()) {
            custom.remove(&PICKED.into());
            if custom.is_empty() {
                components.remove(&"minecraft:custom_data".into());
            }
        }
        if components.is_empty() {
            data.remove(&"components".into());
        }
    }
    Some(data)
}

/// The shape of the track at `pos`; None for any other block.
fn track_shape(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<String> {
    let state = level.block_state(host, pos)?;
    let tags = host.tags();
    let tag = tags.key(&Identifier::parse("create:tracks").ok()?)?.typed();
    if tags.block_in_tag(state.block(), tag) != Some(true) {
        return None;
    }
    let states = host.block_states();
    let shape = state.property(&states, "shape").ok()??;
    Some(shape.to_owned())
}

fn say(host: &mut dyn ServerHost, player: PlayerRef, key: &str, colour: Option<&str>) {
    let mut line = Text::translate(key, Vec::new());
    if let Some(colour) = colour {
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some(colour.to_owned());
        line = line.with_style(style);
    }
    let _ = player.action_bar(host, line);
}

fn click(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], sound: (&str, f32, f32)) {
    let at = pos.map(|v| f64::from(v) + 0.5);
    let (id, volume, pitch) = sound;
    level.play_sound(host, id, at, SoundSource::Blocks, volume, pitch, None);
}

fn hold(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand, stack: ItemStack) {
    if let Some(living) = host.living(player.entity()) {
        let _ = living.set_hand_item(host, hand, Some(stack));
    }
}

struct AnchorItem;

#[mod_api::sunrise_part]
impl ItemPart for AnchorItem {
    /// `TrackTargetingBlockItem.useOn`: a click on a track picks it, sneaking lets go of it, and
    /// only with one picked near enough is the block placed.
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let track = picked(event.stack);
        let host = match host {
            HostSide::Client(host) => {
                let level = host.level(host.dimension())?;
                let sneaks = host.local_player()?.entity().is_shift_key_down(&*host) == Some(true);
                if (sneaks && track.is_some()) || track_shape(&*host, level, event.pos).is_some() {
                    return Some(InteractionResult::Success);
                }
                return track.is_none().then_some(InteractionResult::Fail);
            }
            HostSide::Server(host) => host,
        };
        let player = host.player(event.player)?;
        let level = player.entity().level(&*host)?;
        let pos = event.pos;
        if track.is_some() && player.entity().is_shift_key_down(&*host) == Some(true) {
            let mut stack = event.stack.clone();
            pick(&mut stack, None);
            hold(host, player, event.hand, stack);
            say(host, player, "create.track_target.clear", None);
            click(host, level, pos, ("create:controller_click", 1.0, 0.5));
            return Some(InteractionResult::SuccessServer);
        }
        if let Some(shape) = track_shape(&*host, level, pos) {
            if !can_pick(&shape) {
                say(
                    host,
                    player,
                    "create.track_target.no_junctions",
                    Some("red"),
                );
                click(host, level, pos, ("create:deny", 0.5, 1.0));
                return Some(InteractionResult::Fail);
            }
            let mut stack = event.stack.clone();
            pick(&mut stack, Some(pos));
            hold(host, player, event.hand, stack);
            say(host, player, "create.track_target.set", None);
            click(host, level, pos, ("create:controller_click", 1.0, 1.0));
            return Some(InteractionResult::SuccessServer);
        }
        let Some(track) = track else {
            say(host, player, "create.track_target.missing", Some("red"));
            return Some(InteractionResult::Fail);
        };
        let here = level.block_state(&*host, pos)?;
        let placed = if host.block_states().replaceable(here) == Some(true) {
            pos
        } else {
            [0, 1, 2].map(|i| pos[i].saturating_add(event.face[i]))
        };
        if !within_reach(track, placed) {
            say(host, player, "create.track_target.too_far", Some("red"));
            return Some(InteractionResult::Fail);
        }
        None
    }

    fn on_block_placed_by(&self, host: &mut dyn ServerHost, event: &mut OnBlockPlacedByEvent<'_>) {
        let (level, pos) = (event.level, event.pos);
        let Some(track) = picked(event.stack) else {
            return;
        };
        if event.state.block().id(&*host) != Some(ANCHOR) {
            return;
        }
        let Some(entity) = host.block_entity(level, pos) else {
            return;
        };
        let data = entity.data(&*host).unwrap_or_default();
        let Some(data) = placed_data(data, pos, track) else {
            return;
        };
        if let Err(e) = entity.replace_data(host, data) {
            log::warn!("the penalty anchor at {pos:?} has no track: {e:?}");
            return;
        }
        let on_track = apply(&*host, level, pos) != Some(false);
        let Some(player) = event.placer else {
            return;
        };
        for hand in [Hand::Main, Hand::Off] {
            let held = host
                .living(player.entity())
                .and_then(|living| living.with_hand_item(&*host, hand, |s| s.project()))
                .flatten();
            if let Some(mut stack) = held
                && picked(&stack).is_some()
            {
                pick(&mut stack, None);
                hold(host, player, hand, stack);
            }
        }
        if on_track {
            say(host, player, "create.track_target.success", Some("green"));
        } else {
            // Create tells only now whether another block stands there already.
            say(
                host,
                player,
                "createrailwaysnavigator.sunrise.anchor.no_place",
                Some("red"),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(penalty: i32, signal: i32) -> Compound {
        Compound::from([
            (PENALTY.into(), Tag::Int(penalty)),
            (SIGNAL.into(), Tag::Int(signal)),
        ])
    }

    #[test]
    fn a_new_anchor_costs_fifty() {
        assert_eq!(effective(&Compound::new()), 50);
        assert_eq!(penalty(&Compound::new()), 50);
    }

    #[test]
    fn redstone_weakens_it_until_it_is_off() {
        for (set, signal, cost) in [
            (1000, 0, 1000),
            (1000, 1, 933),
            (300, 5, 200),
            (50, 14, 3),
            (1000, 15, 0),
            (0, 0, 0),
        ] {
            assert_eq!(effective(&data(set, signal)), cost, "{set} at {signal}");
        }
    }

    #[test]
    fn a_comparator_reads_what_is_left() {
        for (cost, output) in [(0, 0), (1, 1), (50, 1), (72, 2), (500, 8), (1000, 15)] {
            assert_eq!(comparator(cost), output, "{cost}");
        }
    }

    #[test]
    fn a_saved_cost_is_kept_to_what_can_be_set() {
        for (saved, kept) in [(-20, 0), (57, 50), (640, 640), (i32::MAX, 1000)] {
            assert_eq!(penalty(&data(saved, 0)), kept);
        }
        assert_eq!(effective(&data(1000, -3)), 1000);
        assert_eq!(effective(&data(1000, 99)), 0);
    }

    #[test]
    fn only_a_track_with_one_way_can_be_picked() {
        for shape in ["zo", "xo", "pd", "nd", "an", "tw"] {
            assert!(can_pick(shape), "{shape}");
        }
        for shape in ["none", "cr_o", "cr_d", "cr_ndz"] {
            assert!(!can_pick(shape), "{shape}");
        }
    }

    #[test]
    fn a_track_is_near_below_sixteen_blocks() {
        assert!(within_reach([15, 0, 0], [0, 0, 0]));
        assert!(!within_reach([16, 0, 0], [0, 0, 0]));
        assert!(!within_reach([12, 12, 0], [0, 0, 0]));
        assert!(!within_reach([i32::MAX, 0, 0], [i32::MIN, 0, 0]));
    }

    #[test]
    fn a_placed_anchor_keeps_its_track_from_where_it_stands() {
        let custom = Compound::from([
            (PICKED.into(), Tag::IntArray(vec![12, 64, -3])),
            ("other:key".into(), Tag::Int(1)),
        ]);
        let mut before = data(50, 0);
        before.insert(
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:custom_data".into(),
                Tag::Compound(custom),
            )])),
        );
        let after = placed_data(before, [10, 65, 0], [12, 64, -3]).unwrap();
        assert_eq!(
            position(after.get(&"TargetTrack".into())),
            Some([2, -1, -3])
        );
        assert_eq!(penalty(&after), 50);
        let Some(Tag::Compound(components)) = after.get(&"components".into()) else {
            panic!("the item's other data went");
        };
        let Some(Tag::Compound(custom)) = components.get(&"minecraft:custom_data".into()) else {
            panic!("the item's other data went");
        };
        assert_eq!(custom.len(), 1);
        // With nothing else there, nothing is left of it.
        let only = Compound::from([(PICKED.into(), Tag::IntArray(vec![12, 64, -3]))]);
        let before = Compound::from([(
            "components".into(),
            Tag::Compound(Compound::from([(
                "minecraft:custom_data".into(),
                Tag::Compound(only),
            )])),
        )]);
        let after = placed_data(before, [10, 65, 0], [12, 64, -3]).unwrap();
        assert!(after.get(&"components".into()).is_none());
        assert!(placed_data(Compound::new(), [i32::MIN, 0, 0], [5, 0, 0]).is_none());
    }
}
