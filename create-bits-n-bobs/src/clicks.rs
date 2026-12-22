//! Clicks that turn one block into another: putting a casing on Create's shafts, cogwheels,
//! fluid pipes and extension poles and on the flanged cogwheels (`EncasableBlock.tryEncase`
//! over `EncasingRegistry`'s variants, `TrussBlockItem.useOn`), filling an empty pole sleeve,
//! and the wrench on the blocks that aren't one of Create's in another skin (`IWrenchable`).
//!
//! What a click does is a table lookup ([`click_change`]), so it can be tested without a game.

use mod_api::{
    BlockClick, BlockMetadata, BlockState, BlockUpdateFlags, Direction, Flow, Hand, Host,
    HostBlockStates, HostSide, InteractionResult, LevelRef, PlayerRef, RightClickBlockEvent,
    ServerHost, SoundSource,
};

/// The wrench: Create's own or one an addon registered with it.
pub fn is_wrench(item: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(item);
    #[cfg(test)]
    return item == "create:wrench";
}

const TRUSS: &str = "bits_n_bobs:industrial_truss";
const FLUID_PIPE: &str = "create:fluid_pipe";
const EXTENSION_POLE: &str = "create:piston_extension_pole";

/// The four casings of the encased poles and flanged cogwheels: the item, and the name its
/// blocks begin with.
pub const CASINGS: [(&str, &str); 4] = [
    ("create:andesite_casing", "andesite"),
    ("create:brass_casing", "brass"),
    ("create:industrial_iron_block", "industrial_iron"),
    ("create:weathered_iron_block", "weathered_iron"),
];

/// The encased piston extension poles (`BnbEncasedBlockLists.ENCASED_PISTON_EXTENSION_POLE`).
pub const ENCASED_POLES: [&str; 4] = [
    "bits_n_bobs:andesite_encased_piston_extension_pole",
    "bits_n_bobs:brass_encased_piston_extension_pole",
    "bits_n_bobs:industrial_iron_encased_piston_extension_pole",
    "bits_n_bobs:weathered_iron_encased_piston_extension_pole",
];

/// The encased form of `block` when `casing` is used on it, or none. Create's own andesite and
/// brass forms of its shafts and cogwheels are Create's to make.
pub fn encased_form(block: &str, casing: &str) -> Option<String> {
    if casing == TRUSS {
        return (block == "create:shaft").then(|| "bits_n_bobs:industrial_truss_shaft".to_owned());
    }
    let (_, name) = CASINGS.iter().find(|(item, _)| *item == casing)?;
    let iron = name.ends_with("_iron");
    let form = match block {
        "create:shaft" if iron => "encased_shaft",
        "create:cogwheel" if iron => "encased_cogwheel",
        "create:large_cogwheel" if iron => "encased_large_cogwheel",
        "bits_n_bobs:small_flanged_cogwheel" => "encased_flanged_cogwheel",
        "bits_n_bobs:large_flanged_cogwheel" => "encased_large_flanged_cogwheel",
        EXTENSION_POLE => "encased_piston_extension_pole",
        _ => return None,
    };
    Some(format!("bits_n_bobs:{name}_{form}"))
}

/// What a click with an item turns a block into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    /// A casing goes on: the encased block, keeping the state's shared properties.
    Encase(String),
    /// The truss goes over a fluid pipe.
    TrussPipe,
    /// An extension pole goes back into an empty sleeve.
    FillSleeve,
    /// The wrench leaves this block of Create's, keeping the state's shared properties.
    Uncase(&'static str),
    /// The wrench takes the truss off a pipe, whose ends stay open.
    UncasePipe,
    /// The wrench turns it about the clicked face.
    Turn,
    /// The wrench picks it up.
    PickUp,
}

/// The blocks a plain wrench only turns, as `IWrenchable` does by default. The lightbulb, the
/// chairs and the nixie displays answer the wrench themselves.
fn turns(block: &str) -> bool {
    ENCASED_POLES.contains(&block)
        || matches!(
            block,
            crate::fluids::INDUSTRIAL_TRUSS_PIPE
                | TRUSS
                | crate::lights::BRASS_LAMP
                | crate::lights::HEADLAMP
                | crate::grating::INDUSTRIAL_GRATING
                | crate::grating::INDUSTRIAL_GRATING_PANEL
        )
}

/// What using `item` on `block` changes, or none when the click is the block's or the item's own.
pub fn click_change(block: &str, item: &str, sneaking: bool, empty_sleeve: bool) -> Option<Change> {
    if is_wrench(item) {
        if !sneaking {
            return turns(block).then_some(Change::Turn);
        }
        return match block {
            crate::kinetics::CHAIN_PULLEY => Some(Change::Uncase("create:rope_pulley")),
            crate::fluids::INDUSTRIAL_TRUSS_PIPE => Some(Change::UncasePipe),
            _ if ENCASED_POLES.contains(&block) => Some(Change::Uncase(EXTENSION_POLE)),
            _ if turns(block)
                || block == crate::lights::LIGHTBULB
                || crate::chairs::is_chair(block)
                || crate::display::is_nixie(block) =>
            {
                Some(Change::PickUp)
            }
            _ => None,
        };
    }
    // `TrussBlockItem.useOn` is the item's use, so it works sneaking too.
    if item == TRUSS && block == FLUID_PIPE {
        return Some(Change::TrussPipe);
    }
    if sneaking {
        return None;
    }
    if item == EXTENSION_POLE && empty_sleeve && ENCASED_POLES.contains(&block) {
        return Some(Change::FillSleeve);
    }
    encased_form(block, item).map(Change::Encase)
}

/// `TrussBlockItem.getAxisOfPipe`: the axis a pipe's open ends share, else the clicked face's.
/// (A pipe with no open end has no axis upstream; it takes the face's here.)
pub fn pipe_axis(open: impl Fn(Direction) -> bool, clicked: Direction) -> &'static str {
    let mut single = None;
    for direction in Direction::ALL {
        if !open(direction) {
            continue;
        }
        let axis = crate::display::axis_of(direction);
        if *single.get_or_insert(axis) != axis {
            return axis_name(clicked);
        }
    }
    single.map_or(axis_name(clicked), |a| ["x", "y", "z"][usize::from(a)])
}

fn axis_name(direction: Direction) -> &'static str {
    ["x", "y", "z"][usize::from(crate::display::axis_of(direction))]
}

/// `Direction.getClockWise(axis)`: a quarter turn about `about`'s axis; a direction along it
/// stays.
pub fn clockwise(direction: Direction, about: Direction) -> Direction {
    use Direction::{Down, East, North, South, Up, West};
    let ring = match crate::display::axis_of(about) {
        0 => [Up, North, Down, South],
        1 => [North, East, South, West],
        _ => [Up, East, Down, West],
    };
    match ring.iter().position(|d| *d == direction) {
        Some(i) => ring[(i + 1) % 4],
        None => direction,
    }
}

/// `IWrenchable.getRotatedBlockState` for the port's own blocks: the property turned and its new
/// value, or none for a block without a direction.
pub fn turned(
    axis: Option<&str>,
    facing: Option<&str>,
    face: Direction,
) -> Option<(&'static str, &'static str)> {
    if let Some(axis) = axis {
        let along = match axis {
            "x" => Direction::East,
            "z" => Direction::South,
            _ => Direction::Up,
        };
        return Some(("axis", axis_name(clockwise(along, face))));
    }
    let facing = Direction::ALL
        .into_iter()
        .find(|d| Some(crate::display::facing_name(*d)) == facing)?;
    Some(("facing", crate::display::facing_name(clockwise(facing, face))))
}

/// The shaft ends a cogwheel keeps when encased, as `(top_shaft, bottom_shaft)`: one toward each
/// neighbour along its axis with a shaft facing back (`EncasedCogwheelBlock.handleEncasing`).
pub fn shaft_ends(axis: &str, has_shaft: impl Fn(Direction) -> bool) -> (bool, bool) {
    let (positive, negative) = match axis {
        "x" => (Direction::East, Direction::West),
        "z" => (Direction::South, Direction::North),
        _ => (Direction::Up, Direction::Down),
    };
    (has_shaft(positive), has_shaft(negative))
}

fn face_of(click: &BlockClick<'_>) -> Direction {
    Direction::ALL
        .into_iter()
        .find(|d| d.normal() == click.hit.face)
        .unwrap_or(Direction::Up)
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
    let empty = state.property(&host.block_states(), "empty").ok().flatten() == Some("true");
    let change = click_change(block, item, sneaking, empty)?;
    // Filling a sleeve is the block's own use, open to anyone; the rest needs building rights.
    (change == Change::FillSleeve || player.may_build(host) == Some(true)).then_some((change, state))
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
fn copied(host: &dyn ServerHost, from: BlockState, to: &str) -> Option<BlockState> {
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

fn center(pos: [i32; 3]) -> [f64; 3] {
    pos.map(|v| f64::from(v) + 0.5)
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
    let property = |host: &dyn ServerHost, name: &str| {
        state
            .property(&host.block_states(), name)
            .ok()
            .flatten()
            .map(str::to_owned)
    };
    match change {
        Change::Encase(target) => {
            let mut next = copied(&*host, state, target)?;
            if target.ends_with("cogwheel") {
                let axis = property(&*host, "axis")?;
                let (top, bottom) = shaft_ends(&axis, |face| shaft_towards(&*host, level, pos, face));
                let facts = host.block_states();
                next = next.with(&facts, "top_shaft", flag(top)).ok()?;
                next = next.with(&facts, "bottom_shaft", flag(bottom)).ok()?;
            }
            level.set_block(host, pos, next, all).ok()?;
            // `EncasableBlock.playEncaseSound`.
            place_sound(host, level, pos, next, |volume, pitch| ((volume + 1.0) / 2.0, pitch * 0.8));
        }
        Change::TrussPipe => {
            let open = |d: Direction| property(&*host, crate::display::facing_name(d)).as_deref() == Some("true");
            let axis = pipe_axis(open, face_of(click));
            let facts = host.block_states();
            let mut next = facts
                .default_state(host.block_key(crate::fluids::INDUSTRIAL_TRUSS_PIPE)?)
                .ok()?
                .with(&facts, "axis", axis)
                .ok()?;
            if let Some(wet) = property(&*host, "waterlogged") {
                next = next.with(&facts, "waterlogged", &wet).ok()?;
            }
            level.set_block(host, pos, next, all).ok()?;
            place_sound(host, level, pos, next, |_, _| (0.5, 1.25));
        }
        Change::FillSleeve => {
            if !crate::held::use_one(host, player, click.hand) {
                return None;
            }
            let _ = level.set_block_property(host, pos, "empty", "false", BlockUpdateFlags::CLIENTS);
        }
        Change::Uncase(target) => {
            let next = copied(&*host, state, target)?;
            level.block_break_effect(host, pos, state);
            level.set_block(host, pos, next, all).ok()?;
        }
        Change::UncasePipe => {
            let axis = property(&*host, "axis")?;
            let mut next = copied(&*host, state, FLUID_PIPE)?;
            let facts = host.block_states();
            for d in Direction::ALL {
                next = next
                    .with(&facts, crate::display::facing_name(d), flag(axis_name(d) == axis))
                    .ok()?;
            }
            level.block_break_effect(host, pos, state);
            // `FluidPipeBlock.updateBlockState`: the pipe joins what stands beside it.
            let next = level.update_from_neighbour_shapes(host, pos, next).ok()?;
            level.set_block(host, pos, next, all).ok()?;
        }
        Change::Turn => {
            let turn = turned(
                property(&*host, "axis").as_deref(),
                property(&*host, "facing").as_deref(),
                face_of(click),
            );
            let next = match turn {
                Some((name, value)) => state.with(&host.block_states(), name, value).ok()?,
                None => state,
            };
            if level.can_survive(&*host, pos, next) != Ok(true) {
                return Some(InteractionResult::Pass);
            }
            let next = level.update_from_neighbour_shapes(host, pos, next).ok()?;
            if next != state {
                level.set_block(host, pos, next, all).ok()?;
                let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) + 0.5;
                level.play_sound(
                    host,
                    "create:wrench_rotate",
                    center(pos),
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

fn flag(on: bool) -> &'static str {
    if on { "true" } else { "false" }
}

/// Whether the neighbour toward `face` has a shaft end facing back at `pos`.
fn shaft_towards(host: &dyn ServerHost, level: LevelRef, pos: [i32; 3], face: Direction) -> bool {
    #[cfg(not(test))]
    {
        let at = crate::grating::offset_pos(pos, face);
        create::api::kinetics::face_speed(host, level, at, face.opposite()).is_some()
    }
    #[cfg(test)]
    {
        let _ = (host, level, pos, face);
        false
    }
}

/// The place sound of `state`, at a volume and pitch from its own.
fn place_sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    tune: impl Fn(f32, f32) -> (f32, f32),
) {
    let Some(sound) = host.block_states().sound(state) else {
        return;
    };
    let (volume, pitch) = tune(sound.volume, sound.pitch);
    level.play_sound(
        host,
        sound.place.as_str(),
        center(pos),
        SoundSource::Blocks,
        volume,
        pitch,
        None,
    );
}

/// `IWrenchable.onSneakWrenched`: the block goes to the player, or nowhere in creative.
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
            center(pos),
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

    fn block_json(id: &str) -> Option<mod_api::serde_json::Value> {
        let name = id.strip_prefix("bits_n_bobs:")?;
        let path = format!(
            "{}/data/bits_n_bobs/sunrise/block/{name}.json",
            env!("CARGO_MANIFEST_DIR")
        );
        mod_api::serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
    }

    #[test]
    fn every_encased_block_is_made_by_its_casing() {
        let plain = [
            "create:shaft",
            "create:cogwheel",
            "create:large_cogwheel",
            "bits_n_bobs:small_flanged_cogwheel",
            "bits_n_bobs:large_flanged_cogwheel",
            EXTENSION_POLE,
        ];
        let mut made = std::collections::BTreeSet::new();
        for casing in CASINGS.iter().map(|(item, _)| *item).chain([TRUSS]) {
            for block in plain {
                if let Some(form) = encased_form(block, casing) {
                    assert!(block_json(&form).is_some(), "{form} is not declared");
                    assert!(made.insert(form.clone()), "{form} twice");
                }
            }
        }
        for (id, _) in crate::kinetics::ENCASED_SHAFTS
            .iter()
            .chain(crate::kinetics::ENCASED_COGWHEELS)
            .chain(crate::kinetics::ENCASED_LARGE_COGWHEELS)
            .chain(crate::kinetics::TRUSS_SHAFT)
        {
            assert!(made.contains(*id), "nothing makes {id}");
        }
        for id in ENCASED_POLES {
            assert!(made.contains(id), "nothing makes {id}");
        }
        assert_eq!(made.len(), 19);
    }

    #[test]
    fn creates_own_encased_shafts_and_cogwheels_are_left_to_create() {
        assert_eq!(encased_form("create:shaft", "create:andesite_casing"), None);
        assert_eq!(encased_form("create:cogwheel", "create:brass_casing"), None);
        assert_eq!(encased_form("minecraft:stone", "create:brass_casing"), None);
    }

    #[test]
    fn a_sneaking_player_places_the_casing_instead() {
        let iron = "create:industrial_iron_block";
        assert!(click_change("create:shaft", iron, false, false).is_some());
        assert_eq!(click_change("create:shaft", iron, true, false), None);
        // The truss' own use covers a pipe either way.
        for sneaking in [false, true] {
            assert_eq!(
                click_change(FLUID_PIPE, TRUSS, sneaking, false),
                Some(Change::TrussPipe)
            );
        }
    }

    #[test]
    fn only_an_empty_sleeve_takes_a_pole() {
        let sleeve = ENCASED_POLES[1];
        assert_eq!(
            click_change(sleeve, EXTENSION_POLE, false, true),
            Some(Change::FillSleeve)
        );
        assert_eq!(click_change(sleeve, EXTENSION_POLE, false, false), None);
        assert_eq!(click_change("minecraft:stone", EXTENSION_POLE, false, true), None);
    }

    #[test]
    fn the_wrench_uncases_turns_and_picks_up() {
        let wrench = |block, sneaking| click_change(block, "create:wrench", sneaking, false);
        assert_eq!(
            wrench(crate::kinetics::CHAIN_PULLEY, true),
            Some(Change::Uncase("create:rope_pulley"))
        );
        assert_eq!(wrench(ENCASED_POLES[0], true), Some(Change::Uncase(EXTENSION_POLE)));
        assert_eq!(wrench(ENCASED_POLES[0], false), Some(Change::Turn));
        assert_eq!(wrench("bits_n_bobs:industrial_truss_pipe", true), Some(Change::UncasePipe));
        assert_eq!(wrench("bits_n_bobs:industrial_truss_pipe", false), Some(Change::Turn));
        assert_eq!(wrench("bits_n_bobs:red_chair", true), Some(Change::PickUp));
        assert_eq!(wrench("bits_n_bobs:nixie_board", true), Some(Change::PickUp));
        // Answered by the blocks themselves, by Create, or by nobody.
        assert_eq!(wrench("bits_n_bobs:red_chair", false), None);
        assert_eq!(wrench("bits_n_bobs:lightbulb", false), None);
        assert_eq!(wrench("bits_n_bobs:industrial_iron_encased_shaft", true), None);
        assert_eq!(wrench("bits_n_bobs:andesite_tiles", true), None);
    }

    #[test]
    fn a_pipe_keeps_its_line_and_a_corner_takes_the_clicked_axis() {
        use Direction::{East, North, Up, West};
        assert_eq!(pipe_axis(|d| matches!(d, East | West), Up), "x");
        assert_eq!(pipe_axis(|d| d == North, Up), "z");
        assert_eq!(pipe_axis(|d| matches!(d, East | North), Up), "y");
        assert_eq!(pipe_axis(|_| false, North), "z");
    }

    #[test]
    fn the_wrench_turns_about_the_clicked_face() {
        use Direction::{Down, East, North, Up};
        assert_eq!(turned(Some("x"), None, Up), Some(("axis", "z")));
        assert_eq!(turned(Some("y"), None, Down), Some(("axis", "y")));
        assert_eq!(turned(Some("y"), None, East), Some(("axis", "z")));
        assert_eq!(turned(None, Some("north"), Up), Some(("facing", "east")));
        assert_eq!(turned(None, Some("up"), North), Some(("facing", "east")));
        assert_eq!(turned(None, Some("up"), Up), Some(("facing", "up")));
        assert_eq!(turned(None, None, Up), None);
    }

    #[test]
    fn a_cogwheel_keeps_the_shaft_ends_it_meets() {
        assert_eq!(shaft_ends("x", |d| d == Direction::East), (true, false));
        assert_eq!(shaft_ends("y", |d| d == Direction::Down), (false, true));
        assert_eq!(shaft_ends("z", |_| true), (true, true));
    }
}
