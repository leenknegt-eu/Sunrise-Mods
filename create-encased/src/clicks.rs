//! Clicks that change a block: putting a casing on a shaft, cogwheel or fluid pipe
//! (`EncasableBlock.tryEncase` over Encased's own variants), the shaft ends of a configurable
//! gearbox, and the wrench on the blocks that don't act as one of Create's (`IWrenchable`).
//!
//! What a click does is a table lookup ([`click_change`]), so it can be tested without a game.

use crate::{create_kinetics, engine::encasing_target};
use mod_api::{
    BlockClick, BlockMetadata, BlockState, BlockUpdateFlags, Direction, Flow, Hand, Host,
    HostBlockStates, HostSide, InteractionResult, LevelRef, PlayerRef, RightClickBlockEvent,
    ServerHost, SoundSource,
};

pub const SHAFT: &str = "create:shaft";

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
    Encase(String),
    /// A shaft goes into this face of a configurable gearbox.
    AddShaft(Direction),
    /// The shaft in this face comes out, back to the player.
    TakeShaft(Direction),
    /// The wrench turns it about the clicked face.
    Turn,
    /// The wrench picks it up.
    PickUp,
}

fn is_gearbox(name: &str) -> bool {
    name.ends_with("_configurable_gearbox")
}

/// The blocks a plain wrench turns, as `IWrenchable` does by default.
fn turns(name: &str) -> bool {
    name == "creative_cogwheel"
        || ["_encased_chain_drive", "_adjustable_chain_gearshift", "_slicer"]
            .iter()
            .any(|kind| name.ends_with(kind))
}

/// The other blocks a sneaking wrench picks up. A plain one opens a clutch's settings, turns a
/// valve handle, and does nothing to a casing.
fn only_picked_up(name: &str) -> bool {
    matches!(name, "zinc_casing" | "creative_casing")
        || name.ends_with("_automatic_clutch")
        || name.ends_with("_valve_handle")
}

/// What using `item` on the clicked `face` of `block` changes, or none when the click is the
/// block's, the item's or Create's own. `has_shaft` tells a configurable gearbox's shaft ends.
pub fn click_change(
    block: &str,
    item: &str,
    sneaking: bool,
    face: Direction,
    has_shaft: impl Fn(Direction) -> bool,
    exists: impl Fn(&str) -> bool,
) -> Option<Change> {
    let own = block.strip_prefix("createcasing:");
    if is_wrench(item) {
        let name = own?;
        if is_gearbox(name) {
            // `ConfigurableGearboxBlock.onWrenched`, `onSneakWrenched`: sneaking reaches the far face.
            let face = if sneaking { face.opposite() } else { face };
            return Some(if has_shaft(face) { Change::TakeShaft(face) } else { Change::PickUp });
        }
        return if sneaking {
            (turns(name) || only_picked_up(name)).then_some(Change::PickUp)
        } else {
            turns(name).then_some(Change::Turn)
        };
    }
    if sneaking {
        return None;
    }
    if item == SHAFT && own.is_some_and(is_gearbox) {
        return (!has_shaft(face)).then_some(Change::AddShaft(face));
    }
    encasing_target(block, item, exists).map(Change::Encase)
}

/// `Direction.getClockWise(axis)`: a quarter turn about `about`'s axis; a direction along it
/// stays.
fn clockwise(direction: Direction, about: Direction) -> Direction {
    use Direction::{Down, East, North, South, Up, West};
    let ring = match axis_of(about) {
        "x" => [Up, North, Down, South],
        "y" => [North, East, South, West],
        _ => [Up, East, Down, West],
    };
    match ring.iter().position(|d| *d == direction) {
        Some(i) => ring[(i + 1) % 4],
        None => direction,
    }
}

pub fn axis_of(direction: Direction) -> &'static str {
    match direction {
        Direction::East | Direction::West => "x",
        Direction::Up | Direction::Down => "y",
        Direction::North | Direction::South => "z",
    }
}

fn along(axis: &str) -> Direction {
    match axis {
        "x" => Direction::East,
        "z" => Direction::South,
        _ => Direction::Up,
    }
}

/// `IWrenchable.getRotatedBlockState` for a block with an axis or a facing: the property turned
/// and its new value. `chain` is the connection axis of a drive in a chain, which turns about
/// that axis whatever face is clicked (`ChainDriveBlock.getRotatedBlockState`).
pub fn turned(
    axis: Option<&str>,
    facing: Option<&str>,
    chain: Option<&str>,
    face: Direction,
) -> Option<(&'static str, &'static str)> {
    let about = chain.map_or(face, along);
    if let Some(axis) = axis {
        return Some(("axis", axis_of(clockwise(along(axis), about))));
    }
    let facing = create_kinetics::parse_direction(facing?)?;
    Some(("facing", create_kinetics::direction_name(clockwise(facing, about))))
}

/// The shaft ends a cogwheel keeps when encased, as `(top_shaft, bottom_shaft)`: one toward each
/// neighbour along its axis with a shaft facing back (`EncasedCogwheelBlock.handleEncasing`).
pub fn shaft_ends(axis: &str, has_shaft: impl Fn(Direction) -> bool) -> (bool, bool) {
    (has_shaft(along(axis)), has_shaft(along(axis).opposite()))
}

fn face_of(click: &BlockClick<'_>) -> Direction {
    Direction::ALL
        .into_iter()
        .find(|d| d.normal() == click.hit.face)
        .unwrap_or(Direction::Up)
}

fn flag(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

fn property(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    state.property(&host.block_states(), name).ok().flatten().map(str::to_owned)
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
    let has_shaft = |face| {
        property(host, state, create_kinetics::direction_name(face)).as_deref() == Some("true")
    };
    let exists = |id: &str| host.block_key(id).is_some();
    let change = click_change(block, item, sneaking, face_of(click), has_shaft, exists)?;
    // A shaft is put into a gearbox by the block's own use, open to anyone; the rest needs
    // building rights (`WrenchItem.useOn`, `EncasableBlock`'s callers).
    (matches!(change, Change::AddShaft(_)) || player.may_build(host) == Some(true))
        .then_some((change, state))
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
    let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    match change {
        Change::Encase(target) => {
            let mut next = copied(&*host, state, target)?;
            if target.ends_with("cogwheel") {
                let axis = property(&*host, state, "axis")?;
                let (top, bottom) = shaft_ends(&axis, |face| shaft_towards(&*host, level, pos, face));
                let facts = host.block_states();
                next = next.with(&facts, "top_shaft", flag(top)).ok()?;
                next = next.with(&facts, "bottom_shaft", flag(bottom)).ok()?;
            }
            level.set_block(host, pos, next, all).ok()?;
            let _ = create_kinetics::refresh(host, level, pos);
            encase_sound(host, level, pos, next);
        }
        Change::AddShaft(face) => {
            let name = create_kinetics::direction_name(*face);
            let next = state.with(&host.block_states(), name, "true").ok()?;
            if !crate::held::use_one(host, player, click.hand) {
                return None;
            }
            level.set_block(host, pos, next, all).ok()?;
            let _ = create_kinetics::refresh(host, level, pos);
        }
        Change::TakeShaft(face) => {
            let name = create_kinetics::direction_name(*face);
            let next = state.with(&host.block_states(), name, "false").ok()?;
            level.set_block(host, pos, next, all).ok()?;
            let _ = create_kinetics::refresh(host, level, pos);
            if player.is_creative(&*host) != Some(true)
                && let Some(shaft) = crate::held::stack(&*host, SHAFT, 1)
            {
                let _ = player.give_stack(host, shaft);
            }
        }
        Change::Turn => {
            let axis = property(&*host, state, "axis");
            let chain = axis.as_deref().and_then(|axis| {
                let part = property(&*host, state, "part")?;
                let along_first = property(&*host, state, "axis_along_first")? == "true";
                (part != "none").then(|| crate::engine::connection_axis(axis, along_first))
            });
            let facing = property(&*host, state, "facing");
            let next = match turned(axis.as_deref(), facing.as_deref(), chain, face_of(click)) {
                Some((name, value)) => state.with(&host.block_states(), name, value).ok()?,
                None => state,
            };
            if next != state {
                level.set_block(host, pos, next, all).ok()?;
                let _ = create_kinetics::refresh(host, level, pos);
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
        }
        Change::PickUp => pick_up(host, level, player, pos),
    }
    Some(InteractionResult::Success)
}

/// Whether the neighbour toward `face` has a shaft end facing back at `pos`.
fn shaft_towards(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], face: Direction) -> bool {
    let to = face.normal();
    let at = [pos[0] + to[0], pos[1] + to[1], pos[2] + to[2]];
    create_kinetics::face_speed(host, level, at, face.opposite()).is_some()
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
fn pick_up(host: &mut dyn ServerHost, level: LevelRef, player: PlayerRef, pos: [i32; 3]) {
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

    fn declared(id: &str) -> bool {
        id.starts_with("create:")
            || id.strip_prefix("createcasing:").is_some_and(|name| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join(format!("data/createcasing/sunrise/block/{name}.json"))
                    .is_file()
            })
    }

    fn click(block: &str, item: &str, sneaking: bool) -> Option<Change> {
        assert!(declared(block), "{block}");
        click_change(block, item, sneaking, Up, |_| false, declared)
    }

    #[test]
    fn a_casing_encases_only_without_sneaking() {
        let encased = Some(Change::Encase("createcasing:zinc_encased_shaft".into()));
        assert_eq!(click(SHAFT, "createcasing:zinc_casing", false), encased);
        assert_eq!(click(SHAFT, "createcasing:zinc_casing", true), None);
        // Create puts on its own casings.
        assert_eq!(click(SHAFT, "create:brass_casing", false), None);
        assert_eq!(
            click("createcasing:zinc_fluid_pipe", "create:copper_casing", false),
            Some(Change::Encase("createcasing:copper_encased_zinc_fluid_pipe".into()))
        );
    }

    #[test]
    fn a_configurable_gearboxes_shafts_go_in_and_out() {
        let gearbox = "createcasing:brass_configurable_gearbox";
        let at = |item, sneaking, face, shaft: Direction| {
            click_change(gearbox, item, sneaking, face, |f| f == shaft, declared)
        };
        assert_eq!(at(WRENCH, false, North, North), Some(Change::TakeShaft(North)));
        assert_eq!(at(WRENCH, true, North, South), Some(Change::TakeShaft(South)));
        assert_eq!(at(WRENCH, false, North, South), Some(Change::PickUp));
        assert_eq!(at(WRENCH, true, North, North), Some(Change::PickUp));
        assert_eq!(at(SHAFT, false, Up, North), Some(Change::AddShaft(Up)));
        assert_eq!(at(SHAFT, false, North, North), None);
        assert_eq!(at(SHAFT, true, Up, North), None);
        // Another gearbox takes no shaft.
        assert_eq!(click("createcasing:brass_gearbox", SHAFT, false), None);
    }

    #[test]
    fn the_wrench_turns_and_picks_up_what_create_does_not() {
        for block in [
            "createcasing:brass_encased_chain_drive",
            "createcasing:zinc_adjustable_chain_gearshift",
            "createcasing:creative_cogwheel",
            "createcasing:brass_slicer",
        ] {
            assert_eq!(click(block, WRENCH, false), Some(Change::Turn), "{block}");
            assert_eq!(click(block, WRENCH, true), Some(Change::PickUp), "{block}");
        }
        for block in [
            "createcasing:brass_automatic_clutch",
            "createcasing:zinc_valve_handle",
            "createcasing:zinc_casing",
            "createcasing:creative_casing",
        ] {
            assert_eq!(click(block, WRENCH, false), None, "{block}");
            assert_eq!(click(block, WRENCH, true), Some(Change::PickUp), "{block}");
        }
    }

    /// Every block acting as one of Create's is left to Create's wrench.
    #[test]
    fn blocks_acting_as_creates_are_left_to_its_wrench() {
        let machines = include_str!("machines.txt").lines().filter_map(|l| l.splitn(3, ' ').nth(2));
        let kinetics = include_str!("kinetic_blocks.txt")
            .lines()
            .filter_map(|l| l.split_once(' '))
            .map(|(_, id)| id)
            .filter(|id| crate::kinetics::acts_as_create(id));
        for block in machines.chain(kinetics) {
            for sneaking in [false, true] {
                assert_eq!(click(block, WRENCH, sneaking), None, "{block}");
            }
        }
    }

    #[test]
    fn the_wrench_turns_about_the_clicked_face_or_the_chain() {
        assert_eq!(turned(Some("y"), None, None, Up), Some(("axis", "y")));
        assert_eq!(turned(Some("y"), None, None, East), Some(("axis", "z")));
        assert_eq!(turned(Some("y"), None, None, North), Some(("axis", "x")));
        assert_eq!(turned(Some("x"), None, None, Down), Some(("axis", "z")));
        // A drive in a chain along x stays in it.
        assert_eq!(turned(Some("y"), None, Some("x"), North), Some(("axis", "z")));
        assert_eq!(turned(None, Some("north"), None, Up), Some(("facing", "east")));
        assert_eq!(turned(None, None, None, Up), None);
    }

    /// `ConfigurableGearboxBlock.getDrops`: the shafts put in come back with the gearbox.
    #[test]
    fn a_configurable_gearbox_drops_its_shafts() {
        for casing in crate::engine::CASINGS {
            let file = format!(
                "data/createcasing/loot_table/blocks/{casing}_configurable_gearbox.json"
            );
            let table = std::fs::read_to_string(&file).expect(&file);
            assert!(table.contains(SHAFT), "{casing}");
            for face in Direction::ALL {
                let name = create_kinetics::direction_name(face);
                assert!(table.contains(&format!("\"{name}\": \"true\"")), "{casing}: {name}");
            }
        }
    }

    #[test]
    fn an_encased_cogwheel_opens_toward_the_shafts_beside_it() {
        assert_eq!(shaft_ends("y", |f| f == Up), (true, false));
        assert_eq!(shaft_ends("x", |f| f == West), (false, true));
        assert_eq!(shaft_ends("z", |_| true), (true, true));
    }
}
