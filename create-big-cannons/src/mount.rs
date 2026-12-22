//! What a cannon mount carries and how it is aimed, and the parts of Create that read it: the
//! display link sources, the goggle tooltip, mechanical arms and the fixed mount's pitch box.
//!
//! Upstream's mounts carry their cannon as a contraption. Here the cannon stays in the world, so
//! a mount's cannon is found from the blocks around it.

use crate::engine::{self, CannonMaterial};
use mod_api::{
    BlockEntityPart, BlockEntityUpdateTagEvent, BlockPart, BlockState, Compound, Host,
    HostBlockStates, LevelRef, LevelSide, PlacementSource, Registrar, StateForPlacementEvent, Tag,
};

pub const CANNON_MOUNT: &str = "createbigcannons:cannon_mount";
pub const FIXED_MOUNT: &str = "createbigcannons:fixed_cannon_mount";
const EXTENSION: &str = "createbigcannons:cannon_mount_extension";
const YAW_CONTROLLER: &str = "createbigcannons:yaw_controller";

/// `CBCCfgCannons.maxCannonLength`'s default.
const MAX_CANNON_LENGTH: usize = 64;
/// The rise of a level cannon's shot when nothing sets its pitch: a quarter block per block.
const UNAIMED_RISE: f64 = 0.25;
/// `create::api::settings::DATA_KEY`, where Create keeps the fixed mount's pitch.
const PITCH_KEY: &str = "ScrollValue";

/// One block of a cannon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub id: String,
    pub facing: Option<String>,
}

/// A cannon standing in the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cannon {
    /// From the closed end to the muzzle (`initialOrientation`).
    pub dir: [i32; 3],
    pub length: u32,
    pub muzzle: [i32; 3],
    /// The closed end's block.
    pub rear: String,
    /// The weakest material and where it is.
    pub weakest: Option<(CannonMaterial, [i32; 3])>,
}

impl Cannon {
    pub fn quickfiring(&self) -> bool {
        self.rear.ends_with("_quickfiring_breech")
    }
}

/// Whether the block is a finished part of a cannon.
pub fn is_cannon_piece(id: &str) -> bool {
    let Some(path) = id.strip_prefix("createbigcannons:") else {
        return false;
    };
    let unfinished = path.starts_with("incomplete_")
        || path.starts_with("unbored_")
        || path.ends_with("_cast_mould");
    !unfinished && ["barrel", "chamber", "end", "breech"].iter().any(|part| path.contains(part))
}

fn is_closed_end(id: &str) -> bool {
    id.contains("breech") || id.ends_with("_end")
}

fn step(facing: &str) -> [i32; 3] {
    engine::facing_vector(facing).map(|v| v.round() as i32)
}

fn along(from: [i32; 3], dir: [i32; 3], by: i32) -> [i32; 3] {
    std::array::from_fn(|i| from[i] + dir[i] * by)
}

fn same_axis(a: [i32; 3], b: [i32; 3]) -> bool {
    a == b || a == b.map(|v| -v)
}

/// The cannon through `origin`, or `None` when no cannon block is there. It points away from its
/// closed end; when the ends don't tell, it points along `facing`.
pub fn scan_cannon(
    origin: [i32; 3],
    facing: &str,
    piece_at: impl Fn([i32; 3]) -> Option<Piece>,
) -> Option<Cannon> {
    let first = piece_at(origin)?;
    let axis = step(first.facing.as_deref().unwrap_or(facing));
    let walk = |sign: i32| {
        (1..MAX_CANNON_LENGTH as i32)
            .map(|by| along(origin, axis, by * sign))
            .map_while(|pos| {
                let piece = piece_at(pos)?;
                let turned = piece.facing.as_deref().is_some_and(|f| !same_axis(step(f), axis));
                (!turned).then_some((pos, piece.id))
            })
            .collect::<Vec<_>>()
    };
    let first = (origin, first.id);
    let (ahead, behind) = (walk(1), walk(-1));
    let end = |side: &[([i32; 3], String)]| side.last().unwrap_or(&first).clone();
    let (ahead_end, behind_end) = (end(&ahead), end(&behind));
    let backwards = match (is_closed_end(&ahead_end.1), is_closed_end(&behind_end.1)) {
        (true, false) => true,
        (false, true) => false,
        _ => step(facing) == axis.map(|v| -v),
    };
    let (rear, muzzle) = if backwards {
        (ahead_end, behind_end)
    } else {
        (behind_end, ahead_end)
    };
    let weakest = std::iter::once(&first)
        .chain(&behind)
        .chain(&ahead)
        .filter_map(|(pos, id)| Some((CannonMaterial::from_block_id(id)?, *pos)))
        .reduce(|weakest, next| if next.0 < weakest.0 { next } else { weakest });
    Some(Cannon {
        dir: if backwards { axis.map(|v| -v) } else { axis },
        length: (1 + ahead.len() + behind.len()) as u32,
        muzzle: muzzle.0,
        rear: rear.1,
        weakest,
    })
}

/// Where a mount's cannon may stand, the most likely place first. Upstream has it two blocks from
/// a cannon mount, away from its `vertical_direction` (`CannonMountBlockEntity.assemble`), and in
/// front of a fixed mount. Earlier versions of this port also fired a cannon on the mount's other
/// side, or directly against it, so those places still count.
pub fn cannon_places(
    mount: &str,
    pos: [i32; 3],
    facing: &str,
    vertical_direction: Option<&str>,
) -> Vec<[i32; 3]> {
    let up = |by: i32| [pos[0], pos[1] + by, pos[2]];
    match mount {
        CANNON_MOUNT => {
            let away = if vertical_direction == Some("up") { -1 } else { 1 };
            [2, 1, -2, -1].map(|by| up(by * away)).to_vec()
        }
        FIXED_MOUNT => vec![along(pos, step(facing), 1), up(1)],
        _ => vec![pos],
    }
}

/// The direction of a shot: level cannons are turned up by `pitch` degrees.
pub fn shot_direction(dir: [i32; 3], pitch: Option<i32>) -> [f64; 3] {
    let level = dir.map(f64::from);
    if dir[1] != 0 {
        return level;
    }
    match pitch {
        Some(pitch) => {
            let (sin, cos) = f64::from(pitch).to_radians().sin_cos();
            [level[0] * cos, sin, level[2] * cos]
        }
        None => [level[0], UNAIMED_RISE, level[2]],
    }
}

/// The yaw (0 to 360) and pitch in degrees the cannon shoots at.
pub fn angles(dir: [i32; 3], pitch: Option<i32>) -> (f32, f32) {
    // `Direction.toYRot`, which reads 270 for up and down.
    let yaw = match dir {
        [0, 0, 1] => 0.0,
        [-1, 0, 0] => 90.0,
        [0, 0, -1] => 180.0,
        _ => 270.0,
    };
    let shot = shot_direction(dir, pitch);
    let level = (shot[0] * shot[0] + shot[2] * shot[2]).sqrt();
    (yaw, shot[1].atan2(level).to_degrees() as f32)
}

/// The mount an extension or yaw controller at `pos` reaches, as `(mount position, the face of
/// the mount it touches)` (`ExtendsCannonMount.getCannonMount`).
fn reaches(block: &str, pos: [i32; 3], facing: &str) -> Option<([i32; 3], [i32; 3])> {
    let dir = match block {
        EXTENSION => step(facing),
        YAW_CONTROLLER => [0, 1, 0],
        _ => return None,
    };
    Some((along(pos, dir, 1), dir.map(|v| -v)))
}

/// `CannonMountBlock.hasShaftTowards`: across `facing`, and on `vertical_direction`.
fn mount_has_shaft(facing: &str, vertical_direction: &str, face: [i32; 3]) -> bool {
    let across = match facing {
        "north" | "south" => [1, 0, 0],
        _ => [0, 0, 1],
    };
    same_axis(face, across) || face == step(vertical_direction)
}

fn block_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(BlockState, String)> {
    let state = level.block_state(host, pos)?;
    Some((state, state.block().id(host)?.to_owned()))
}

fn property(host: &dyn Host, state: BlockState, name: &str) -> Option<String> {
    let facts = host.block_states();
    state.property(&facts, name).ok().flatten().map(str::to_owned)
}

/// The mount the block at `pos` is or reaches.
#[cfg_attr(test, allow(dead_code))]
pub fn mount_of(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<[i32; 3]> {
    let (state, block) = block_at(host, level, pos)?;
    if block == CANNON_MOUNT || block == FIXED_MOUNT {
        return Some(pos);
    }
    let facing = property(host, state, "facing").unwrap_or_default();
    let (mount, face) = reaches(&block, pos, &facing)?;
    let (state, block) = block_at(host, level, mount)?;
    let facing = property(host, state, "facing")?;
    let vertical = property(host, state, "vertical_direction")?;
    (block == CANNON_MOUNT && mount_has_shaft(&facing, &vertical, face)).then_some(mount)
}

/// The cannon the mount or breech at `pos` shoots.
pub fn cannon_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Cannon> {
    let (state, block) = block_at(host, level, pos)?;
    let facing = property(host, state, "facing").unwrap_or_else(|| "north".into());
    let vertical = property(host, state, "vertical_direction");
    let piece_at = |pos| {
        let (state, id) = block_at(host, level, pos)?;
        is_cannon_piece(&id).then(|| Piece { id, facing: property(host, state, "facing") })
    };
    cannon_places(&block, pos, &facing, vertical.as_deref())
        .into_iter()
        .filter_map(|origin| scan_cannon(origin, &facing, piece_at))
        .find(|cannon| block != CANNON_MOUNT || fits_mount(cannon.dir, &facing))
}

/// `CannonMountBlockEntity.assemble`: a level cannon has to lie along the mount's `facing`.
fn fits_mount(dir: [i32; 3], facing: &str) -> bool {
    dir[1] != 0 || same_axis(dir, step(facing))
}

/// The pitch in the fixed mount's data. The server and its update tag always name one while the
/// mount has a block entity.
pub fn pitch_in(data: &Compound) -> Option<i32> {
    match data.get(&PITCH_KEY.into())? {
        Tag::Int(pitch) => Some((*pitch).clamp(-45, 45)),
        _ => None,
    }
}

/// `FixedCannonMountScrollValueBehaviour`'s formatter.
pub fn pitch_text(pitch: i32) -> String {
    let sign = if pitch > 0 { "+" } else { "" };
    format!("{sign}{pitch}\u{b0}")
}

/// Keeps the fixed mount's pitch on clients, for the goggles.
pub struct FixedMountPart;

#[mod_api::sunrise_part]
impl BlockPart for FixedMountPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for FixedMountPart {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let pitch = pitch_in(event.entity.nbt()).unwrap_or(0);
        Some(Compound::from([(PITCH_KEY.into(), Tag::Int(pitch))]))
    }
}

/// The state a mount is placed in (`getStateForPlacement` of the two mounts), as the values of
/// `facing` and of `vertical_direction` or `rotation`.
fn placed(mount: &str, yaw: f32, pitch: f32, sneaking: bool) -> [(&'static str, &'static str); 2] {
    let look = ["south", "west", "north", "east"]
        [((yaw / 90.0 + 0.5).floor() as i32).rem_euclid(4) as usize];
    if mount == CANNON_MOUNT {
        let vertical = if pitch < 0.0 { "up" } else { "down" };
        return [("facing", look), ("vertical_direction", vertical)];
    }
    let nearest = match pitch {
        p if p > 45.0 => "down",
        p if p < -45.0 => "up",
        _ => look,
    };
    let facing = if sneaking { nearest } else { opposite(nearest) };
    let rotation = match nearest {
        "up" => look,
        "down" => opposite(look),
        _ => "north",
    };
    [("facing", facing), ("rotation", rotation)]
}

fn opposite(facing: &str) -> &'static str {
    match facing {
        "north" => "south",
        "south" => "north",
        "west" => "east",
        "east" => "west",
        "up" => "down",
        _ => "up",
    }
}

struct MountPlaced(&'static str);

#[mod_api::sunrise_part]
impl BlockPart for MountPlaced {
    fn state_for_placement(
        &self,
        level: LevelSide,
        event: &mut StateForPlacementEvent<'_>,
    ) -> Option<Option<BlockState>> {
        let (LevelSide::Server(level) | LevelSide::Client(level)) = level;
        let PlacementSource::Player { yaw, pitch, sneaking } = event.context.source else {
            return None;
        };
        placed(self.0, yaw, pitch, sneaking)
            .into_iter()
            .try_fold(event.state, |state, (name, value)| {
                level.state_with_property(state, name, value)
            })
            .map(Some)
    }
}

/// Registers how the mounts are placed. The first part to answer decides, so this goes before
/// `placement::register`.
pub fn register_placement(r: &mut dyn Registrar) {
    for mount in [CANNON_MOUNT, FIXED_MOUNT] {
        let key = r.block_key(mount);
        r.block_part(key, MountPlaced(mount));
    }
}

/// The fixed mount's block entity and what Create reads from the mounts.
pub fn register(r: &mut dyn Registrar) {
    let fixed = r.block_entity_type("fixed_cannon_mount").blocks(&[FIXED_MOUNT]).build();
    let _ = r.block_entity_part(&fixed, FixedMountPart);
    #[cfg(not(test))]
    with_create::register(r, &fixed);
}

/// What a cast mould costs a schematicannon (`CBCBuilderTransformers.castMould`).
#[cfg_attr(test, allow(dead_code))]
pub fn mould_cost(block: &str, sand: bool) -> Vec<(String, u32)> {
    let mut cost = vec![(block.to_owned(), 1)];
    if sand {
        cost.push(("createbigcannons:casting_sand".into(), 1));
    }
    cost
}

#[cfg(not(test))]
mod with_create {
    use super::*;
    use create::api::arms::{InteractionPoint, Point, Transfer, register_point};
    use create::api::display::{DisplaySource, SourceQuery, register_source};
    use create::api::goggles::{TooltipQuery, for_goggles, register_goggle_tooltip};
    use create::api::schematics::{ItemRequirement, register_item_requirement};
    use create::api::settings::{
        ScrollValueSpec, ValueBoxPlacement, get_value, register_scroll_value,
    };
    use mod_api::{BlockEntityTypeKey, Direction, ItemStack, Text};

    const MOULDS: [&str; 11] = [
        "createbigcannons:autocannon_barrel_cast_mould",
        "createbigcannons:autocannon_breech_cast_mould",
        "createbigcannons:autocannon_recoil_spring_cast_mould",
        "createbigcannons:cannon_end_cast_mould",
        "createbigcannons:large_cast_mould",
        "createbigcannons:medium_cast_mould",
        "createbigcannons:screw_breech_cast_mould",
        "createbigcannons:sliding_breech_cast_mould",
        "createbigcannons:small_cast_mould",
        "createbigcannons:very_large_cast_mould",
        "createbigcannons:very_small_cast_mould",
    ];

    fn check<E: std::fmt::Display>(what: &str, result: Result<(), E>) {
        if let Err(error) = result {
            log::error!("{what} was refused: {error}");
        }
    }

    pub fn register(r: &mut dyn Registrar, fixed: &BlockEntityTypeKey) {
        let pitch = ScrollValueSpec::new("Pitch Adjustment", -45, 45, 0, 1)
            .with_milestone(15)
            .with_formatter(pitch_text)
            .with_clipboard_key("Angles")
            .with_placement(
                ValueBoxPlacement::centred()
                    .with_south_offset([0.25, 0.5, 15.5 / 16.0])
                    .with_side_active(|side, q| {
                        q.property("facing").is_some_and(|f| f != side_name(side))
                    }),
            );
        check("the fixed mount's pitch", register_scroll_value(r, FIXED_MOUNT, fixed, pitch));
        for block in [CANNON_MOUNT, EXTENSION, YAW_CONTROLLER] {
            // Upstream's one source has a yaw or pitch setting in the link's screen.
            let yaw = DisplaySource::new(
                "createbigcannons:cannon_mount_yaw",
                "Cannon Yaw",
                |q| vec![display_line(q, |(yaw, _)| yaw)],
            );
            let pitch = DisplaySource::new(
                "createbigcannons:cannon_mount_pitch",
                "Cannon Pitch",
                |q| vec![display_line(q, |(_, pitch)| pitch)],
            );
            check("a cannon mount display source", register_source(block, yaw));
            check("a cannon mount display source", register_source(block, pitch));
        }
        for block in [CANNON_MOUNT, FIXED_MOUNT, EXTENSION, YAW_CONTROLLER] {
            let point = InteractionPoint::new(|_, _| true, insert);
            check("a cannon mount arm point", register_point(block, point));
        }
        for block in [CANNON_MOUNT, FIXED_MOUNT] {
            check("a mount's goggle tooltip", register_goggle_tooltip(block, tooltip));
        }
        for mould in MOULDS {
            check(
                "a cast mould's schematic cost",
                register_item_requirement(mould, |q| {
                    let sand = q.property("sand") == Some("true");
                    Some(ItemRequirement::Items(mould_cost(q.block, sand)))
                }),
            );
        }
    }

    fn side_name(side: Direction) -> &'static str {
        match side {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        }
    }

    pub fn fixed_pitch(
        host: &dyn mod_api::ServerHost,
        level: LevelRef,
        pos: [i32; 3],
    ) -> Option<i32> {
        get_value(host, level, pos)
    }

    /// `CannonMountDisplaySource.provideLine`.
    fn display_line(q: &SourceQuery<'_>, angle: fn((f32, f32)) -> f32) -> String {
        mount_of(q.host, q.level, q.pos)
            .and_then(|mount| cannon_at(q.host, q.level, mount))
            .map_or_else(
                || "No Cannon present".into(),
                |cannon| format!("{:.1}\u{ba}", angle(angles(cannon.dir, None))),
            )
    }

    /// `ExtendsCannonMount.addCannonInfoToTooltip`.
    fn tooltip(q: &TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
        let key = |key: &str| format!("createbigcannons.goggles.cannon_mount.{key}");
        let Some(cannon) = cannon_at(q.host(), q.level(), q.pos()) else {
            lines.push(for_goggles(Text::translate(key("no_cannon_present"), vec![]), 0));
            return true;
        };
        let (yaw, pitch) = angles(cannon.dir, pitch_in(q.data));
        let mut line = |name: &str, value: Text| {
            let name = colored(Text::translate(key(name), vec![]), "gray");
            lines.push(for_goggles(name.append(colored(value, "white")), 0));
        };
        line("yaw", Text::literal(format!("{yaw:.2}\u{b0}")));
        line("pitch", Text::literal(format!("{pitch:.2}\u{b0}")));
        if let Some((material, _)) = cannon.weakest {
            let charges = Text::literal(material.max_safe_charges().to_string());
            line("cannon_strength", Text::translate(key("cannon_strength.value"), vec![charges]));
        }
        true
    }

    fn colored(text: Text, color: &str) -> Text {
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some(color.into());
        text.with_style(style)
    }

    /// `CannonMountPoint.insert`, for big cannons with a quick-firing breech.
    fn insert(mut transfer: Transfer<'_>, point: Point, stack: ItemStack) -> Option<ItemStack> {
        let host = transfer.host();
        let ready = mount_of(host, point.level, point.pos).filter(|mount| {
            cannon_at(host, point.level, *mount).is_some_and(|cannon| cannon.quickfiring())
        });
        let (Some(mount), Some(item), Some(dim), Some(now)) = (
            ready,
            stack.item().id(host).map(str::to_owned),
            point.level.dimension().id(host).map(str::to_owned),
            point.level.game_time(host),
        ) else {
            return Some(stack);
        };
        let commit = matches!(transfer, Transfer::Commit(_));
        let loaded = crate::WORLD
            .with_borrow_mut(|world| world.arm_load((dim, mount), &item, now, commit));
        if !loaded {
            return Some(stack);
        }
        stack.shrink(1)
    }
}

/// The pitch the fixed mount at `pos` is set to; `None` for other blocks, and for a fixed mount
/// without a block entity.
#[cfg(not(test))]
pub fn fixed_pitch(host: &dyn mod_api::ServerHost, level: LevelRef, pos: [i32; 3]) -> Option<i32> {
    with_create::fixed_pitch(host, level, pos)
}

#[cfg(test)]
pub fn fixed_pitch(_: &dyn mod_api::ServerHost, _: LevelRef, _: [i32; 3]) -> Option<i32> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn world(blocks: &[([i32; 3], &str, &str)]) -> impl Fn([i32; 3]) -> Option<Piece> + use<> {
        let blocks: HashMap<_, _> = blocks
            .iter()
            .map(|(pos, id, facing)| {
                let id = format!("createbigcannons:{id}");
                (*pos, Piece { id, facing: Some((*facing).to_owned()) })
            })
            .collect();
        move |pos| blocks.get(&pos).filter(|piece| is_cannon_piece(&piece.id)).cloned()
    }

    #[test]
    fn a_cannon_points_away_from_its_closed_end() {
        // The breech is east of the barrels, whatever the blocks' own facings and the mount say.
        let at = world(&[
            ([0, 66, 0], "cast_iron_cannon_chamber", "east"),
            ([1, 66, 0], "bronze_quickfiring_breech", "west"),
            ([-1, 66, 0], "bronze_cannon_barrel", "east"),
            ([-2, 66, 0], "bronze_cannon_barrel", "east"),
            ([-3, 66, 0], "bronze_cannon_barrel", "north"),
        ]);
        let cannon = scan_cannon([0, 66, 0], "east", &at).unwrap();
        assert_eq!(cannon.dir, [-1, 0, 0]);
        assert_eq!((cannon.length, cannon.muzzle), (4, [-2, 66, 0]));
        assert_eq!(cannon.weakest, Some((CannonMaterial::CastIron, [0, 66, 0])));
        assert!(cannon.quickfiring());
        assert_eq!(scan_cannon([0, 70, 0], "east", &at), None);
    }

    #[test]
    fn a_lone_breech_points_along_its_facing() {
        let at = world(&[([0, 0, 0], "steel_sliding_breech", "north")]);
        let cannon = scan_cannon([0, 0, 0], "north", &at).unwrap();
        assert_eq!((cannon.dir, cannon.length), ([0, 0, -1], 1));
        assert!(!cannon.quickfiring());
    }

    #[test]
    fn moulds_and_unfinished_parts_are_no_cannon() {
        assert!(is_cannon_piece("createbigcannons:steel_screw_breech"));
        assert!(!is_cannon_piece("createbigcannons:sliding_breech_cast_mould"));
        assert!(!is_cannon_piece("createbigcannons:incomplete_steel_screw_breech"));
        assert!(!is_cannon_piece("createbigcannons:unbored_steel_cannon_barrel"));
        assert!(!is_cannon_piece("minecraft:end_stone"));
    }

    #[test]
    fn a_mount_carries_its_cannon_away_from_its_shaft() {
        let first = |mount, facing, vertical| cannon_places(mount, [0, 64, 0], facing, vertical)[0];
        assert_eq!(first(CANNON_MOUNT, "north", Some("down")), [0, 66, 0]);
        assert_eq!(first(CANNON_MOUNT, "north", Some("up")), [0, 62, 0]);
        assert_eq!(first(FIXED_MOUNT, "east", None), [1, 64, 0]);
        assert_eq!(first(FIXED_MOUNT, "down", None), [0, 63, 0]);
        // Where mounts of older worlds have it.
        assert!(cannon_places(CANNON_MOUNT, [0, 64, 0], "north", Some("up")).contains(&[0, 66, 0]));
        assert!(cannon_places(FIXED_MOUNT, [0, 64, 0], "north", None).contains(&[0, 65, 0]));
    }

    #[test]
    fn the_fixed_mounts_pitch_turns_the_shot() {
        assert_eq!(shot_direction([1, 0, 0], Some(0)), [1.0, 0.0, 0.0]);
        let up = shot_direction([0, 0, -1], Some(45));
        assert!((up[1] - 0.5_f64.sqrt()).abs() < 1e-9 && (up[2] + 0.5_f64.sqrt()).abs() < 1e-9);
        assert_eq!(shot_direction([0, 1, 0], Some(-30)), [0.0, 1.0, 0.0]);
        let (yaw, pitch) = angles([0, 0, -1], Some(-30));
        assert!(yaw == 180.0 && (pitch + 30.0).abs() < 1e-4);
        assert!((angles([-1, 0, 0], None).1 - 14.036).abs() < 1e-3);
    }

    #[test]
    fn a_saved_pitch_is_kept_in_range() {
        let data = |v| Compound::from([(PITCH_KEY.into(), Tag::Int(v))]);
        assert_eq!(pitch_in(&data(20)), Some(20));
        assert_eq!(pitch_in(&data(900)), Some(45));
        assert_eq!(pitch_in(&Compound::new()), None);
        assert_eq!([-5, 0, 5].map(pitch_text), ["-5°", "0°", "+5°"]);
    }

    #[test]
    fn mounts_are_placed_as_upstream_places_them() {
        assert_eq!(
            placed(CANNON_MOUNT, 0.0, 30.0, false),
            [("facing", "south"), ("vertical_direction", "down")]
        );
        assert_eq!(
            placed(CANNON_MOUNT, 90.0, -5.0, false),
            [("facing", "west"), ("vertical_direction", "up")]
        );
        assert_eq!(
            placed(FIXED_MOUNT, 180.0, 60.0, false),
            [("facing", "up"), ("rotation", "south")]
        );
        assert_eq!(placed(FIXED_MOUNT, 180.0, 0.0, true)[0], ("facing", "north"));
    }

    #[test]
    fn extensions_and_yaw_controllers_reach_the_mounts_shafts() {
        assert_eq!(reaches(YAW_CONTROLLER, [0, 1, 0], ""), Some(([0, 2, 0], [0, -1, 0])));
        assert!(mount_has_shaft("north", "down", [0, -1, 0]));
        assert!(!mount_has_shaft("north", "up", [0, -1, 0]));
        let (mount, face) = reaches(EXTENSION, [0, 0, 0], "east").unwrap();
        assert_eq!(mount, [1, 0, 0]);
        assert!(mount_has_shaft("south", "up", face) && !mount_has_shaft("west", "up", face));
    }

    #[test]
    fn a_packed_mould_costs_its_sand() {
        assert_eq!(mould_cost("createbigcannons:small_cast_mould", false).len(), 1);
        assert_eq!(
            mould_cost("createbigcannons:small_cast_mould", true)[1],
            ("createbigcannons:casting_sand".to_owned(), 1)
        );
    }
}
