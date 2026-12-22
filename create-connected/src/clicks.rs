//! Clicks that change a block: the wrench on the blocks that don't act as one of Create's
//! (`IWrenchable` and the blocks' own `onWrenched`), and the casings that go on a cross connector
//! (`EncasableBlock.tryEncase`).
//!
//! What a click does is a table lookup ([`click_change`]), so it can be tested without a game.

use crate::create_kinetics;
use mod_api::{
    BlockClick, BlockMetadata, BlockState, BlockUpdateFlags, Direction, Flow, Hand, Host,
    HostBlockStates, HostSide, InteractionResult, LevelRef, PlayerRef, RightClickBlockEvent,
    ServerHost, SoundSource,
};

pub const CROSS_CONNECTOR: &str = "create_connected:cross_connector";

/// The wrench: Create's own or one an addon registered with it.
pub fn is_wrench(item: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(item);
    #[cfg(test)]
    return item == "create:wrench";
}

/// What a click with an item does to a block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A casing goes on: the encased block, keeping the state's shared properties.
    Encase(&'static str),
    /// The casing comes off, with the block's breaking effect.
    Uncase(&'static str),
    /// The wrench turns it about the clicked face.
    Turn,
    /// The wrench changes this property; `true` with the block's breaking effect.
    Set(&'static str, &'static str, bool),
    /// The wrench picks it up.
    PickUp,
    /// The wrench does nothing to it, but the click is spent.
    Nothing,
}

/// The encased cross connector a casing makes.
fn encased_connector(casing: &str) -> Option<&'static str> {
    match casing {
        "create:andesite_casing" => Some("create_connected:andesite_encased_cross_connector"),
        "create:brass_casing" => Some("create_connected:brass_encased_cross_connector"),
        _ => None,
    }
}

pub fn is_encased_connector(block: &str) -> bool {
    block.starts_with("create_connected:") && block.ends_with("_encased_cross_connector")
}

/// What using `item` on the clicked `face` of `block` changes, or none when the click is handled
/// elsewhere: by the block's own part, by Create or by the game. `property` reads the state's.
pub fn click_change<'a>(
    block: &str,
    item: &str,
    sneaking: bool,
    face: Direction,
    property: impl Fn(&str) -> Option<&'a str>,
) -> Option<Change> {
    if !is_wrench(item) {
        return (block == CROSS_CONNECTOR && !sneaking)
            .then(|| encased_connector(item).map(Change::Encase))
            .flatten();
    }
    let name = block.strip_prefix("create_connected:")?;
    // A linked lever or button gives its transmitter back (`linked_inputs`).
    if name.starts_with("linked_") {
        return None;
    }
    if sneaking {
        return match name {
            // The port's stand-in for upstream's scroll boxes.
            "centrifugal_clutch" | "freewheel_clutch" | "kinetic_battery" => None,
            _ if is_encased_connector(block) => Some(Change::Uncase(CROSS_CONNECTOR)),
            _ => Some(Change::PickUp),
        };
    }
    match name {
        // Handled where their state is: the dashboard's display, the clutch's reset, a copycat's
        // material, a catalyst's contents.
        "dashboard" | "overstress_clutch" => None,
        _ if name.starts_with("copycat_") => None,
        _ if crate::engine::is_filled_fan_catalyst(block) => None,
        "kinetic_bridge" | "kinetic_bridge_destination" => None,
        // `BrassGearboxBlock.onWrenched`: the end clicked turns the other way.
        "brass_gearbox" => {
            let flipped = crate::engine::brass_gearbox_hit_prop(
                property("axis").unwrap_or("y"),
                face.normal(),
            )?;
            let next = if property(flipped) == Some("true") { "false" } else { "true" };
            Some(Change::Set(flipped, next, false))
        }
        // `BrassChuteBlock.onWrenched`: a chute going down opens and closes its window.
        "brass_chute" => match property("shape") {
            Some("intersection") => None,
            Some("encased") => Some(Change::Set("shape", "normal", true)),
            shape if property("facing") == Some("down") => {
                let next = if shape == Some("window") { "normal" } else { "window" };
                Some(Change::Set("shape", next, false))
            }
            _ => Some(Change::Nothing),
        },
        "fluid_vessel" | "creative_fluid_vessel" => {
            let next = if property("shape") == Some("plain") { "window" } else { "plain" };
            Some(Change::Set("shape", next, false))
        }
        _ if property("axis").or(property("facing")).is_some() => Some(Change::Turn),
        _ => Some(Change::Nothing),
    }
}

/// `Direction.getClockWise(axis)`: a quarter turn about `about`'s axis; a direction along it
/// stays.
pub fn clockwise(direction: Direction, about: Direction) -> Direction {
    use Direction::{Down, East, North, South, Up, West};
    let ring = match crate::engine::direction_axis(about) {
        "x" => [Up, North, Down, South],
        "y" => [North, East, South, West],
        _ => [Up, East, Down, West],
    };
    match ring.iter().position(|d| *d == direction) {
        Some(i) => ring[(i + 1) % 4],
        None => direction,
    }
}

/// The properties a wrench on `face` changes, and their new values.
///
/// `IWrenchable.getRotatedBlockState`, `ChainDriveBlock`'s about its chain, the access port's
/// through its target (`DirectedDirectionalBlock.getRotatedBlockState`), and the crank wheels',
/// whose axis follows their facing.
pub fn turned<'a>(
    property: impl Fn(&str) -> Option<&'a str>,
    face: Direction,
) -> Vec<(&'static str, &'static str)> {
    use crate::engine::{axis_endpoints, direction_axis};
    let along = |axis: &str| axis_endpoints(axis).1;
    let facing = property("facing").and_then(create_kinetics::parse_direction);
    if let (Some(target), Some(facing)) = (property("target"), property("facing"))
        && direction_axis(face) != "y"
    {
        let target = crate::engine::inventory_access_target_dir(target, facing);
        let mut next = clockwise(target, face);
        if !crate::engine::direction_positive(face) {
            next = next.opposite();
        }
        return match next {
            Direction::Up => vec![("target", "ceiling")],
            Direction::Down => vec![("target", "floor")],
            _ => vec![("target", "wall"), ("facing", create_kinetics::direction_name(next))],
        };
    }
    if let Some(facing) = facing {
        let next = clockwise(facing, face);
        let mut set = vec![("facing", create_kinetics::direction_name(next))];
        if property("axis").is_some() {
            set.push(("axis", direction_axis(next)));
        }
        return set;
    }
    let Some(axis) = property("axis") else {
        return Vec::new();
    };
    let about = match property("part") {
        None | Some("none") => face,
        Some(part) => along(
            crate::engine::chain_cogwheel_link(axis, property("axis_along_first") == Some("true"), part).0,
        ),
    };
    vec![("axis", direction_axis(clockwise(along(axis), about)))]
}

pub fn face_of(click: &BlockClick<'_>) -> Direction {
    Direction::ALL
        .into_iter()
        .find(|d| d.normal() == click.hit.face)
        .unwrap_or(Direction::Up)
}

pub fn offset(pos: [i32; 3], to: Direction) -> [i32; 3] {
    let n = to.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

/// The change a click makes, read the same way on both sides.
fn change_of(host: &dyn Host, click: &BlockClick<'_>) -> Option<(Change, BlockState)> {
    if click.hand != Hand::Main {
        return None;
    }
    let item = click.stack?.item().id(host)?;
    let state = host
        .level(click.dimension.key().id())?
        .block_state(host, click.pos)?;
    let block = state.block().id(host)?;
    let player = host.player(click.player)?;
    let sneaking = player.entity().is_shift_key_down(host) == Some(true);
    let facts = host.block_states();
    let property = |name: &str| state.property(&facts, name).ok().flatten();
    let change = click_change(block, item, sneaking, face_of(click), property)?;
    (player.may_build(host) == Some(true)).then_some((change, state))
}

/// The `right_click_block` hook. The client answers success and changes nothing, as upstream.
pub fn right_click(host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let result = match host {
        HostSide::Client(host) => change_of(host, click).map(|_| InteractionResult::Success),
        HostSide::Server(host) => change_of(&*host, click)
            .and_then(|(change, state)| apply(host, click, &change, state)),
    };
    let Some(result) = result else {
        return Flow::Continue;
    };
    *event.cancellation_result = result;
    Flow::Cancel
}

/// `BlockHelper.copyProperties`: `to`'s default state with every property of `from` it has.
pub fn copied(host: &dyn Host, from: BlockState, to: &str) -> Option<BlockState> {
    let facts = host.block_states();
    let mut next = facts.default_state(host.block_key(to)?).ok()?;
    let mut visit = |name: &str, value: &str| {
        if let Ok(s) = next.with(&facts, name, value) {
            next = s;
        }
    };
    let _ = from.visit_properties(&facts, &mut visit);
    Some(next)
}

fn apply(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    change: &Change,
    state: BlockState,
) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let player = host.player(click.player)?;
    let pos = click.pos;
    let set = |host: &mut dyn ServerHost, next: BlockState| {
        let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        level.set_block(host, pos, next, all).ok()?;
        let _ = create_kinetics::refresh(host, level, pos);
        Some(())
    };
    match change {
        Change::Encase(target) => {
            let next = copied(&*host, state, target)?;
            set(host, next)?;
            encase_sound(host, level, pos, next);
        }
        Change::Uncase(target) => {
            let next = copied(&*host, state, target)?;
            let _ = level.block_break_effect(host, pos, state);
            set(host, next)?;
        }
        Change::Set(name, value, broken) => {
            let next = state.with(&host.block_states(), name, value).ok()?;
            if *broken {
                let _ = level.block_break_effect(host, pos, state);
            }
            set(host, next)?;
        }
        Change::Turn => {
            let next = {
                let facts = host.block_states();
                let property = |name: &str| state.property(&facts, name).ok().flatten();
                turned(property, face_of(click))
                    .into_iter()
                    .try_fold(state, |s, (name, value)| s.with(&facts, name, value).ok())
            };
            // A block that can't face there stays as it is.
            if let Some(next) = next.filter(|next| *next != state) {
                set(host, next)?;
                wrench_sound(host, level, pos);
            }
        }
        Change::PickUp => pick_up(host, level, player, pos),
        Change::Nothing => {}
    }
    Some(InteractionResult::Success)
}


/// `IWrenchable.playRotateSound`.
fn wrench_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) + 0.5;
    level.play_sound(
        host,
        "create:wrench_rotate",
        crate::center(pos),
        SoundSource::Blocks,
        0.25,
        1.25 * pitch,
        None,
    );
}

/// `EncasableBlock.playEncaseSound`: the encased block's place sound, lower.
fn encase_sound(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], state: BlockState) {
    let Some(sound) = host.block_states().sound(state) else {
        return;
    };
    level.play_sound(
        host,
        sound.place.as_str(),
        crate::center(pos),
        SoundSource::Blocks,
        (sound.volume + 1.0) / 2.0,
        sound.pitch * 0.8,
        None,
    );
}

/// `IWrenchable.onSneakWrenched`: the block's drops go to the player, or nowhere in creative.
pub fn pick_up(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, pos: [i32; 3]) {
    let creative = player.is_creative(&*host) == Some(true);
    if player.break_canceled(host, pos) != Some(false) {
        return;
    }
    // `Block.getDrops`, whatever tool the block needs: the player's own break
    // (`PlayerRef::destroy_block`) would leave nothing of one that needs a pickaxe.
    let breaker = Some(player.entity());
    let Ok(Some(drops)) = level.destroy_block(host, pos, !creative, None, breaker, true) else {
        return;
    };
    for stack in drops {
        let _ = player.give_stack(host, stack);
    }
    let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) * 0.5 + 0.5;
    for sound in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        level.play_sound(
            host,
            sound,
            crate::center(pos),
            SoundSource::Blocks,
            0.25,
            0.75 * pitch,
            None,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Direction::{Down, East, North, South, Up, West};

    const WRENCH: &str = "create:wrench";

    fn at(
        block: &str,
        item: &str,
        sneaking: bool,
        face: Direction,
        state: &[(&str, &'static str)],
    ) -> Option<Change> {
        let block = format!("create_connected:{block}");
        let read = |name: &str| state.iter().find(|(n, _)| *n == name).map(|(_, v)| *v);
        click_change(&block, item, sneaking, face, read)
    }

    fn turn(state: &[(&str, &'static str)], face: Direction) -> Vec<(&'static str, &'static str)> {
        turned(|name| state.iter().find(|(n, _)| *n == name).map(|(_, v)| *v), face)
    }

    #[test]
    fn casings_go_on_a_cross_connector_and_a_sneaking_wrench_takes_them_off() {
        let state = [("axis", "x")];
        let brass = Change::Encase("create_connected:brass_encased_cross_connector");
        assert_eq!(at("cross_connector", "create:brass_casing", false, Up, &state), Some(brass));
        assert_eq!(at("cross_connector", "create:brass_casing", true, Up, &state), None);
        assert_eq!(at("cross_connector", "create:copper_casing", false, Up, &state), None);
        for encased in ["andesite_encased_cross_connector", "brass_encased_cross_connector"] {
            assert_eq!(at(encased, WRENCH, true, Up, &state), Some(Change::Uncase(CROSS_CONNECTOR)));
            assert_eq!(at(encased, WRENCH, false, Up, &state), Some(Change::Turn));
            assert_eq!(at(encased, "create:andesite_casing", false, Up, &state), None);
        }
        assert_eq!(at("cross_connector", WRENCH, true, Up, &state), Some(Change::PickUp));
    }

    /// A plain wrench flips the end clicked; it did nothing before, as only sneaking did.
    #[test]
    fn a_plain_wrench_flips_a_brass_gearboxes_end() {
        let state = [("axis", "y"), ("face_1_flipped", "true"), ("face_4_flipped", "false")];
        let flip = |face| at("brass_gearbox", WRENCH, false, face, &state);
        assert_eq!(flip(North), Some(Change::Set("face_1_flipped", "false", false)));
        assert_eq!(flip(East), Some(Change::Set("face_4_flipped", "true", false)));
        assert_eq!(flip(Up), None);
        assert_eq!(at("brass_gearbox", WRENCH, true, North, &state), Some(Change::PickUp));
    }

    #[test]
    fn a_wrench_opens_a_chutes_window_and_takes_its_casing() {
        let chute = |facing, shape| {
            at("brass_chute", WRENCH, false, North, &[("facing", facing), ("shape", shape)])
        };
        assert_eq!(chute("down", "normal"), Some(Change::Set("shape", "window", false)));
        assert_eq!(chute("down", "window"), Some(Change::Set("shape", "normal", false)));
        assert_eq!(chute("north", "encased"), Some(Change::Set("shape", "normal", true)));
        assert_eq!(chute("north", "normal"), Some(Change::Nothing));
        assert_eq!(chute("north", "intersection"), None);
    }

    #[test]
    fn a_sneaking_wrench_picks_up_what_keeps_no_setting_there() {
        for block in [
            "item_silo",
            "fluid_vessel",
            "copycat_slab",
            "dashboard",
            "inventory_bridge",
            "overstress_clutch",
            "fan_blasting_catalyst",
            "empty_fan_catalyst",
            "kinetic_bridge",
            "crank_wheel",
        ] {
            assert_eq!(at(block, WRENCH, true, Up, &[]), Some(Change::PickUp), "{block}");
        }
        for block in ["centrifugal_clutch", "freewheel_clutch", "kinetic_battery"] {
            assert_eq!(at(block, WRENCH, true, Up, &[("facing", "up")]), None, "{block}");
            let plain = at(block, WRENCH, false, Up, &[("facing", "up")]);
            assert_eq!(plain, Some(Change::Turn), "{block}");
        }
        assert_eq!(at("linked_lever", WRENCH, true, Up, &[]), None);
        assert_eq!(at("item_silo", WRENCH, false, Up, &[("large", "false")]), Some(Change::Nothing));
    }

    #[test]
    fn the_wrench_turns_about_the_clicked_face() {
        assert_eq!(turn(&[("axis", "y")], Up), [("axis", "y")]);
        assert_eq!(turn(&[("axis", "y")], East), [("axis", "z")]);
        assert_eq!(turn(&[("axis", "y")], North), [("axis", "x")]);
        assert_eq!(turn(&[("facing", "north")], Up), [("facing", "east")]);
        assert_eq!(turn(&[("facing", "up")], South), [("facing", "east")]);
        // A crank wheel's axis is its facing's.
        let crank = [("facing", "north"), ("axis", "z")];
        assert_eq!(turn(&crank, Down), [("facing", "east"), ("axis", "x")]);
        assert_eq!(turn(&crank, East), [("facing", "down"), ("axis", "y")]);
        assert!(turn(&[], Up).is_empty());
    }

    #[test]
    fn the_wrench_turns_an_access_port_through_its_target() {
        let wall = [("target", "wall"), ("facing", "north")];
        assert_eq!(turn(&wall, Up), [("facing", "east")]);
        assert_eq!(turn(&wall, East), [("target", "floor")]);
        assert_eq!(turn(&wall, West), [("target", "ceiling")]);
        let floor = [("target", "floor"), ("facing", "north")];
        assert_eq!(turn(&floor, East), [("target", "wall"), ("facing", "south")]);
    }
}
