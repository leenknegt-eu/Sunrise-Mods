//! The mod's 31 bogie blocks (`BBBogieBlock` and the `Small`/`Large`/`ExtraLarge`
//! subclasses), their table, and their registration.
//!
//! Each block is Create's `AbstractBogeyBlock` upstream: a train bogie with a
//! `BBBogieBlockEntity`. This module keeps the block, its block entity data and the
//! rotation interaction of the rotatable variants; [`crate::styles`] makes it a bogey a
//! station assembles.

use crate::data;
use crate::style_cycle::{STANDARD, Size, standard_size};
use mod_api::{
    BlockEntityEvent, BlockEntityOnLoadEvent, BlockEntityPart, BlockEntityRenderBoundingBoxEvent,
    BlockEntitySideScope, BlockEntityUpdateTagEvent, BlockPart, BlockState, ClientHost, Compound,
    Hand, Host, HostSide, InteractionResult, LevelSide, NeighbourUpdate, PlayerRef, Registrar,
    RotateEvent, ServerHost, SoundSource, StructureRotation, Tag, Text, UseWithoutItemEvent,
    WorldgenHost,
};

/// The block entity type's id: upstream's `BogieBlockEntities.BOGEY`.
pub const BLOCK_ENTITY: &str = "create_bb:bogey";

/// The sound Create plays when a bogie is turned (`AllSoundEvents.WRENCH_ROTATE`).
const WRENCH_ROTATE: &str = "create:wrench_rotate";
/// `WRENCH_ROTATE`'s variant volume: the wooden trapdoor's close at 0.25, which
/// `SoundEntry.play` multiplies with the caller's volume.
const WRENCH_ROTATE_VOLUME: f32 = 0.25;
/// `WRENCH_ROTATE`'s variant pitch, likewise multiplied with the caller's.
const WRENCH_ROTATE_PITCH: f32 = 1.25;
/// The action bar line a turn shows (`create_bb.tooltips.rotation`, from the jar's lang).
const ROTATION_TOOLTIP: &str = "create_bb.tooltips.rotation";

/// A bogie's wheel size class: one of upstream's block superclasses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BogieKind {
    /// `SmallBogieBlock`.
    Small,
    /// `LargeBogieBlock`.
    Large,
    /// `ExtraLargeBogieBlock`.
    ExtraLarge,
}

impl BogieKind {
    /// `getWheelRadius`: 6.5, 12.5 or 16.5 pixels over sixteen.
    pub const fn wheel_radius(self) -> f64 {
        match self {
            Self::Small => 6.5 / 16.0,
            Self::Large => 12.5 / 16.0,
            Self::ExtraLarge => 16.5 / 16.0,
        }
    }
}

/// Create's `BogeySizes` entry a block registers with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BogeySize {
    /// `BogeySizes.SMALL`.
    Small,
    /// `BogeySizes.LARGE`.
    Large,
}

impl BogeySize {
    /// The size's registry id.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Small => "create:small",
            Self::Large => "create:large",
        }
    }
}

/// One bogie block upstream registers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BogieBlock {
    /// The block id, `create_bb:<path>`.
    pub id: &'static str,
    /// The block superclass, which sets the wheel radius.
    pub kind: BogieKind,
    /// The `BogeySizes` entry the block registers with.
    pub size: BogeySize,
    /// The `BogeyStyle` a new block entity starts with.
    pub default_style: &'static str,
    /// `getConnectorAnchorOffset`.
    pub connector_anchor: [f32; 3],
    /// A `Rotatable*BogieBlock`: right-clicking turns it, and sneaking opens the menu.
    pub rotatable: bool,
}

const fn bogie(
    id: &'static str,
    kind: BogieKind,
    size: BogeySize,
    style: &'static str,
    anchor: [f32; 3],
    rotatable: bool,
) -> BogieBlock {
    BogieBlock {
        id,
        kind,
        size,
        default_style: style,
        connector_anchor: anchor,
        rotatable,
    }
}

/// Every bogie block, in the order upstream's `BogieBlocks` registers them.
#[rustfmt::skip]
pub const BLOCKS: [BogieBlock; 31] = [
    // Rotatable large bogies.
    bogie("create_bb:l_020_rot", BogieKind::Large, BogeySize::Small, "single_axle_long", [0.0, 7.0 / 32.0, 32.0 / 32.0], true),
    bogie("create_bb:l_040_rot", BogieKind::Large, BogeySize::Small, "double_axle_long", [0.0, 7.0 / 32.0, 60.0 / 32.0], true),
    bogie("create_bb:l_060_rot", BogieKind::Large, BogeySize::Small, "triple_axle_long", [0.0, 7.0 / 32.0, 86.0 / 32.0], true),
    bogie("create_bb:l_080_rot", BogieKind::Large, BogeySize::Small, "quadruple_axle_long", [0.0, 7.0 / 32.0, 116.0 / 32.0], true),
    bogie("create_bb:l_0100_rot", BogieKind::Large, BogeySize::Small, "quintuple_axle_long", [0.0, 7.0 / 32.0, 140.0 / 32.0], true),
    bogie("create_bb:l_0120_rot", BogieKind::Large, BogeySize::Small, "quintuple_axle_long", [0.0, 7.0 / 32.0, 172.0 / 32.0], true),
    // Rotatable extra-large bogies.
    bogie("create_bb:xl_020_rot", BogieKind::ExtraLarge, BogeySize::Large, "single_axle_long", [0.0, 7.0 / 32.0, 32.0 / 32.0], true),
    bogie("create_bb:xl_040_rot", BogieKind::ExtraLarge, BogeySize::Large, "double_axle_long", [0.0, 7.0 / 32.0, 68.0 / 32.0], true),
    bogie("create_bb:xl_060_rot", BogieKind::ExtraLarge, BogeySize::Large, "triple_axle_long", [0.0, 7.0 / 32.0, 104.0 / 32.0], true),
    bogie("create_bb:xl_080_rot", BogieKind::ExtraLarge, BogeySize::Large, "quadruple_axle_long", [0.0, 7.0 / 32.0, 140.0 / 32.0], true),
    bogie("create_bb:xl_0100_rot", BogieKind::ExtraLarge, BogeySize::Large, "quintuple_axle_long", [0.0, 7.0 / 32.0, 176.0 / 32.0], true),
    // Large bogies.
    bogie("create_bb:l_020", BogieKind::Large, BogeySize::Small, "single_axle_pistonless", [0.0, 7.0 / 32.0, 32.0 / 32.0], false),
    bogie("create_bb:l_040", BogieKind::Large, BogeySize::Small, "double_axle_pistonless", [0.0, 7.0 / 32.0, 60.0 / 32.0], false),
    bogie("create_bb:l_060", BogieKind::Large, BogeySize::Small, "triple_axle_pistonless", [0.0, 7.0 / 32.0, 86.0 / 32.0], false),
    bogie("create_bb:l_080", BogieKind::Large, BogeySize::Small, "quadruple_axle_pistonless", [0.0, 7.0 / 32.0, 116.0 / 32.0], false),
    bogie("create_bb:l_0100", BogieKind::Large, BogeySize::Small, "quintuple_axle_pistonless", [0.0, 7.0 / 32.0, 140.0 / 32.0], false),
    // Upstream registers the sextuple large bogie with the quintuple style.
    bogie("create_bb:l_0120", BogieKind::Large, BogeySize::Small, "quintuple_axle_pistonless", [0.0, 7.0 / 32.0, 172.0 / 32.0], false),
    // Extra-large bogies.
    bogie("create_bb:xl_020", BogieKind::ExtraLarge, BogeySize::Large, "single_axle_pistonless", [0.0, 7.0 / 32.0, 32.0 / 32.0], false),
    bogie("create_bb:xl_040", BogieKind::ExtraLarge, BogeySize::Large, "double_axle_pistonless", [0.0, 7.0 / 32.0, 68.0 / 32.0], false),
    bogie("create_bb:xl_060", BogieKind::ExtraLarge, BogeySize::Large, "triple_axle_pistonless", [0.0, 7.0 / 32.0, 104.0 / 32.0], false),
    bogie("create_bb:xl_080", BogieKind::ExtraLarge, BogeySize::Large, "quadruple_axle_pistonless", [0.0, 7.0 / 32.0, 140.0 / 32.0], false),
    bogie("create_bb:xl_0100", BogieKind::ExtraLarge, BogeySize::Large, "quintuple_axle_pistonless", [0.0, 7.0 / 32.0, 176.0 / 32.0], false),
    // Small trailing bogies.
    bogie("create_bb:s_020_trailing", BogieKind::Small, BogeySize::Small, "single_axle_trailing", [0.0, 7.0 / 32.0, 32.0 / 32.0], false),
    bogie("create_bb:s_040_trailing", BogieKind::Small, BogeySize::Small, "double_axle_trailing", [0.0, 7.0 / 32.0, 32.0 / 32.0], false),
    bogie("create_bb:s_060_trailing", BogieKind::Small, BogeySize::Small, "triple_axle_trailing", [0.0, 7.0 / 32.0, 32.0 / 32.0], false),
    bogie("create_bb:s_080_trailing", BogieKind::Small, BogeySize::Small, "quadruple_axle_trailing", [0.0, 7.0 / 32.0, 48.0 / 32.0], false),
    // Small standard bogies.
    bogie("create_bb:s_020_standard", BogieKind::Small, BogeySize::Small, "single_axle_bogie", [0.0, 7.0 / 32.0, 28.0 / 32.0], false),
    bogie("create_bb:s_060_standard", BogieKind::Small, BogeySize::Small, "triple_axle_bogie", [0.0, 7.0 / 32.0, 32.0 / 32.0], false),
    bogie("create_bb:s_080_standard", BogieKind::Small, BogeySize::Small, "quadruple_axle_bogie", [0.0, 7.0 / 32.0, 48.0 / 32.0], false),
    bogie("create_bb:s_0100_standard", BogieKind::Small, BogeySize::Small, "quintuple_axle_bogie", [0.0, 7.0 / 32.0, 64.0 / 32.0], false),
    // The offset single axle is rotatable too.
    bogie("create_bb:s_020_offset", BogieKind::Small, BogeySize::Small, "single_axle_offset", [0.0, 7.0 / 32.0, 0.0], true),
];

/// The block with id `id`.
pub fn by_id(id: &str) -> Option<&'static BogieBlock> {
    BLOCKS.iter().find(|block| block.id == id)
}

/// The bogie whose state is `state`, if it is one of the mod's.
fn at(state: BlockState, host: &dyn Host) -> Option<&'static BogieBlock> {
    let name = host.block_state_string(state)?;
    by_id(name.split('[').next().unwrap_or(&name))
}

/// Register the shared block entity type, whose part is every bogie's, and the bogies as
/// Create's bogeys.
pub fn register(r: &mut dyn Registrar) {
    let ids: Vec<&str> = BLOCKS.iter().map(|block| block.id).collect();
    let kind = r.block_entity_type(BLOCK_ENTITY).blocks(&ids).build();
    if let Err(e) = r.block_entity_part(&kind, BogiePart) {
        log::error!("create_bb: the bogie block entity was refused: {e:?}");
    }
    crate::styles::register(r, &kind);
}

/// A bogie's or one of Create's bogeys' size and starting style, by block id.
pub fn wrenched(id: &str) -> Option<(Size, String)> {
    if let Some(size) = standard_size(id) {
        return Some((size, STANDARD.to_owned()));
    }
    let block = by_id(id)?;
    let size = match block.size {
        BogeySize::Small => Size::Small,
        BogeySize::Large => Size::Large,
    };
    Some((size, style_id(block.default_style)))
}

/// The block and block entity part shared by every bogie block.
struct BogiePart;

#[mod_api::sunrise_part]
impl BlockPart for BogiePart {
    /// `BogieFunctionality.BogieRotationInteraction` and `BogeyMenuInteraction`:
    /// an empty main hand turns a rotatable bogie, and a sneaking empty hand
    /// opens the style menu.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        // `isInvalidInteraction`: only the main hand, and only when it is empty.
        if click.hand != Hand::Main || click.stack.is_some() {
            return None;
        }
        let block = at(event.state, host_of(&host))?;
        if !block.rotatable {
            return None;
        }
        match host {
            HostSide::Client(host) => {
                let level = host.level(click.dimension.key().id())?;
                // `be == null` passes before anything else.
                host.block_entity(level, click.pos)?;
                let shift = host
                    .player(click.player)
                    .and_then(|player| player.entity().is_shift_key_down(&*host));
                if shift == Some(true) {
                    // The menu is not ported: the bogey API draws no style of its own, so
                    // its styles would look alike. A wrench goes through them.
                    return None;
                }
                // `rotateBogie` answers FAIL on the client.
                Some(InteractionResult::Fail)
            }
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                // `be == null` passes before anything else.
                host.block_entity(level, click.pos)?;
                let player = host.player(click.player)?;
                if player.entity().is_shift_key_down(&*host) == Some(true) {
                    // Upstream opens the style selection screen here.
                    return None;
                }
                turn(host, level, click.pos, event.state, player);
                // `rotateBogie` answers CONSUME on the server.
                Some(InteractionResult::Consume)
            }
        }
    }

    /// `AbstractBogeyBlock.rotate`: a quarter turn cycles the horizontal `axis`, and a
    /// half turn or no turn leaves the state.
    fn rotate(&self, context: &dyn WorldgenHost, event: &mut RotateEvent<'_>) {
        let Some(axis) = context.state_property(event.state, "axis") else {
            return;
        };
        let Some(axis) = rotated_axis(&axis, event.rotation) else {
            return;
        };
        if let Some(state) = context.state_with_property(event.state, "axis", axis) {
            *event.rotated = state;
        }
    }
}

/// `BlockState.cycle(AXIS)` for the rotations `AbstractBogeyBlock.rotate` turns.
fn rotated_axis(axis: &str, rotation: StructureRotation) -> Option<&'static str> {
    match (axis, rotation) {
        ("x", StructureRotation::Clockwise90 | StructureRotation::Counterclockwise90) => Some("z"),
        ("z", StructureRotation::Clockwise90 | StructureRotation::Counterclockwise90) => Some("x"),
        _ => None,
    }
}

/// `BogieFunctionality.rotateBogie` on the server: flip `IsForwards`, defaulting a new
/// bogie's assembly direction to `SOUTH`, then play Create's wrench sound and show
/// the rotation tooltip.
fn turn(
    host: &mut dyn ServerHost,
    level: mod_api::LevelRef,
    pos: [i32; 3],
    state: BlockState,
    player: PlayerRef,
) {
    let Some(entity) = host.block_entity(level, pos) else {
        return;
    };
    let Some(block) = at(state, &*host) else {
        return;
    };
    let payload = entity.data(&*host).unwrap_or_default();
    let mut bogie = data::payload_bogey_data(&payload, &style_id(block.default_style));
    data::rotate(&mut bogie);
    let _ = entity.merge_data(host, data::with_bogey_data(bogie));
    let _ = level.update_neighbors(host, pos, state, NeighbourUpdate::Neighbours);
    // `new Random().nextFloat() + 0.5f`, from the level's stream.
    let pitch = wrench_rotate_pitch(
        level
            .with_random(host, |random| random.next_float())
            .unwrap_or(0.0),
    );
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    level.play_sound(
        host,
        WRENCH_ROTATE,
        at,
        SoundSource::Blocks,
        WRENCH_ROTATE_VOLUME,
        pitch,
        None,
    );
    let _ = player.action_bar(host, Text::translate(ROTATION_TOOLTIP, Vec::new()));
}

/// `AllSoundEvents.WRENCH_ROTATE`'s pitch: its variant's 1.25 times the caller's
/// `new Random().nextFloat() + 0.5f`.
fn wrench_rotate_pitch(random: f32) -> f32 {
    WRENCH_ROTATE_PITCH * (random + 0.5)
}

fn host_of<'a>(side: &'a HostSide<'_>) -> &'a dyn Host {
    match side {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for BogiePart {
    /// `AbstractBogeyBlockEntity.createBogeyData` for a new block entity: the block's
    /// default style, not upside down.
    fn block_entity(
        &self,
        _level: LevelSide,
        event: &mut BlockEntityEvent<'_>,
    ) -> Option<Compound> {
        let block = by_id(event.block)?;
        Some(data::with_bogey_data(data::default_bogey_data(&style_id(
            block.default_style,
        ))))
    }

    /// `loadAdditional`: a payload with no `BogeyData` (or one without a style, which
    /// `getBogeyData` would replace) is filled with the block's default.
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        let BlockEntitySideScope::Server(scope) = &mut event.subject else {
            return;
        };
        let Some(state) = scope.with_view(|view| view.state()) else {
            return;
        };
        let Some(block) = at(state, &*scope.host()) else {
            return;
        };
        let repaired = scope.with_view(|mut view| {
            if data::has_bogey_style(view.nbt()) {
                return false;
            }
            view.set_nbt(
                data::BOGEY_DATA_KEY.into(),
                Some(Tag::Compound(data::default_bogey_data(&style_id(
                    block.default_style,
                )))),
            )
        });
        if repaired == Some(true)
            && let Some(handle) = scope.with_view(|view| view.handle())
        {
            let _ = handle.set_changed(scope.host());
        }
    }

    /// The client reads the bogie's style and direction: send its data with the
    /// block entity's update tag.
    fn block_entity_update_tag(
        &self,
        event: &mut BlockEntityUpdateTagEvent<'_>,
    ) -> Option<Compound> {
        let data = event
            .entity
            .nbt()
            .get(&data::BOGEY_DATA_KEY.into())?
            .clone();
        let mut tag = Compound::new();
        tag.insert(data::BOGEY_DATA_KEY.into(), data);
        Some(tag)
    }

    /// `AbstractBogeyBlockEntity.createRenderBoundingBox`: the block's box inflated by
    /// two, for the bogie parts that reach past it.
    fn block_entity_render_bounding_box(
        &self,
        _host: &dyn ClientHost,
        event: &mut BlockEntityRenderBoundingBoxEvent<'_>,
    ) {
        *event.bounds = [-2.0, -2.0, -2.0, 3.0, 3.0, 3.0];
    }
}

/// A `BogeyStyle` id: upstream's style names live in the mod's namespace.
fn style_id(name: &str) -> String {
    format!("create_bb:{name}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_block_is_declared_once() {
        let ids: BTreeSet<_> = BLOCKS.iter().map(|block| block.id).collect();
        assert_eq!(ids.len(), BLOCKS.len());
        assert_eq!(BLOCKS.len(), 31);
        for block in &BLOCKS {
            assert!(block.id.starts_with("create_bb:"), "{}", block.id);
            assert_eq!(by_id(block.id), Some(block));
        }
    }

    #[test]
    fn every_block_has_its_sunrise_declaration() {
        for block in &BLOCKS {
            let path = block.id.strip_prefix("create_bb:").unwrap();
            let file = format!(
                "{}/data/create_bb/sunrise/block/{path}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            assert!(
                std::path::Path::new(&file).is_file(),
                "missing declaration {file}"
            );
        }
    }

    #[test]
    fn no_declaration_is_left_over() {
        let dir = format!(
            "{}/data/create_bb/sunrise/block",
            env!("CARGO_MANIFEST_DIR")
        );
        let declared: BTreeSet<String> = BLOCKS
            .iter()
            .map(|block| format!("{}.json", block.id.strip_prefix("create_bb:").unwrap()))
            .collect();
        let on_disk: BTreeSet<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(on_disk, declared);
    }

    #[test]
    fn the_twelve_rotatable_blocks_are_the_rot_variants_and_the_offset() {
        let rotatable: Vec<_> = BLOCKS
            .iter()
            .filter(|block| block.rotatable)
            .map(|block| block.id)
            .collect();
        assert_eq!(rotatable.len(), 12);
        for id in &rotatable {
            assert!(
                id.ends_with("_rot") || *id == "create_bb:s_020_offset",
                "{id}"
            );
        }
    }

    #[test]
    fn the_two_sizes_follow_the_wheel_class() {
        for block in &BLOCKS {
            let expected = match block.kind {
                BogieKind::Small | BogieKind::Large => BogeySize::Small,
                BogieKind::ExtraLarge => BogeySize::Large,
            };
            assert_eq!(block.size, expected, "{}", block.id);
        }
    }

    #[test]
    fn wheel_radii_are_upstreams() {
        assert_eq!(BogieKind::Small.wheel_radius(), 6.5 / 16.0);
        assert_eq!(BogieKind::Large.wheel_radius(), 12.5 / 16.0);
        assert_eq!(BogieKind::ExtraLarge.wheel_radius(), 16.5 / 16.0);
    }

    #[test]
    fn styles_are_upstreams() {
        assert_eq!(
            by_id("create_bb:l_020").unwrap().default_style,
            "single_axle_pistonless"
        );
        assert_eq!(
            by_id("create_bb:l_0120").unwrap().default_style,
            "quintuple_axle_pistonless"
        );
        assert_eq!(
            by_id("create_bb:xl_020_rot").unwrap().default_style,
            "single_axle_long"
        );
        assert_eq!(
            by_id("create_bb:s_020_offset").unwrap().default_style,
            "single_axle_offset"
        );
        assert_eq!(
            style_id("single_axle_offset"),
            "create_bb:single_axle_offset"
        );
    }

    #[test]
    fn rot_variants_pair_the_long_style_of_their_large_twin() {
        // Upstream's rotatable large and extra-large bogies of one axle count pass the
        // same `*_long` style to their constructor, so a new block entity starts with it.
        for (large, extra_large) in [
            ("l_020_rot", "xl_020_rot"),
            ("l_040_rot", "xl_040_rot"),
            ("l_060_rot", "xl_060_rot"),
            ("l_080_rot", "xl_080_rot"),
            ("l_0100_rot", "xl_0100_rot"),
        ] {
            let large = by_id(&format!("create_bb:{large}")).unwrap();
            let extra_large = by_id(&format!("create_bb:{extra_large}")).unwrap();
            assert_eq!(
                large.default_style, extra_large.default_style,
                "{}",
                large.id
            );
        }
        // The sextuple large rot bogie is upstream's other quintuple registration.
        assert_eq!(
            by_id("create_bb:l_0120_rot").unwrap().default_style,
            by_id("create_bb:l_0100_rot").unwrap().default_style
        );
    }

    #[test]
    fn a_wrench_works_on_the_mods_bogies_and_on_creates() {
        let of = |id| wrenched(id).unwrap();
        assert_eq!(of("create:large_bogey"), (Size::Large, STANDARD.to_owned()));
        assert_eq!(
            of("create_bb:xl_020"),
            (Size::Large, "create_bb:single_axle_pistonless".to_owned())
        );
        // A large bogie is its styles' small one.
        assert_eq!(
            of("create_bb:l_0120"),
            (Size::Small, "create_bb:quintuple_axle_pistonless".to_owned())
        );
        assert_eq!(wrenched("create:track"), None);
    }

    #[test]
    fn an_unknown_block_is_not_a_bogie() {
        assert_eq!(by_id("minecraft:iron_block"), None);
        assert_eq!(by_id("create_bb:nope"), None);
    }

    #[test]
    fn a_quarter_turn_cycles_the_axis() {
        // `AbstractBogeyBlock.rotate` cycles AXIS for both quarter turns and keeps the
        // state for a half turn or no turn.
        for rotation in [
            StructureRotation::Clockwise90,
            StructureRotation::Counterclockwise90,
        ] {
            assert_eq!(rotated_axis("x", rotation), Some("z"));
            assert_eq!(rotated_axis("z", rotation), Some("x"));
        }
        for rotation in [StructureRotation::None, StructureRotation::Clockwise180] {
            assert_eq!(rotated_axis("x", rotation), None);
            assert_eq!(rotated_axis("z", rotation), None);
        }
        // The vertical axis is not a state of these blocks.
        assert_eq!(rotated_axis("y", StructureRotation::Clockwise90), None);
    }

    #[test]
    fn the_wrench_sound_carries_the_variants_volume_and_pitch() {
        // `AllSoundEvents.WRENCH_ROTATE` plays the trapdoor close at .25 and 1.25 times
        // the caller's volume and `nextFloat() + .5`.
        assert_eq!(WRENCH_ROTATE_VOLUME, 0.25);
        assert_eq!(wrench_rotate_pitch(0.0), 0.625);
        assert_eq!(wrench_rotate_pitch(0.5), 1.25);
    }

    #[test]
    fn sizes_and_anchors_are_upstreams() {
        assert_eq!(BogeySize::Small.id(), "create:small");
        assert_eq!(BogeySize::Large.id(), "create:large");
        assert_eq!(
            by_id("create_bb:s_020_offset").unwrap().connector_anchor,
            [0.0, 7.0 / 32.0, 0.0]
        );
        assert_eq!(
            by_id("create_bb:l_020").unwrap().connector_anchor,
            [0.0, 7.0 / 32.0, 1.0]
        );
        assert_eq!(
            by_id("create_bb:xl_0100").unwrap().connector_anchor,
            [0.0, 7.0 / 32.0, 176.0 / 32.0]
        );
    }
}
