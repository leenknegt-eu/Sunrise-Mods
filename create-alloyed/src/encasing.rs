//! In-world encasing: right-clicking a Create shaft or cogwheel with a bronze
//! or steel casing replaces it with this port's encased form.
//!
//! Upstream injects into Create's `ShaftBlock.useItemOn` and
//! `CogWheelBlock.useItemOn` (`EncasingHelper.tryEncase`): the clicked block is
//! swapped for the matching encased block, the casing is used up, and the
//! previous casing, if any, comes back. Sunrise has no mixin for another mod's
//! block, but the global `right_click_block` hook sees the click first.

use crate::held;
use mod_api::{
    BlockMetadata, BlockUpdateFlags, Direction, Flow, Hand, HostBlockStates, HostSide,
    InteractionResult, LevelRef, Registrar, RightClickBlockEvent, SoundSource,
};

pub const BRONZE_CASING: &str = "alloyed:bronze_casing";
pub const STEEL_CASING: &str = "alloyed:steel_casing";

/// The encased blocks, acting as Create's own encased forms (PR4).
pub const ENCASED_SHAFTS: [&str; 2] = ["alloyed:bronze_encased_shaft", "alloyed:steel_encased_shaft"];
pub const ENCASED_COGS: [&str; 2] = [
    "alloyed:bronze_encased_cogwheel",
    "alloyed:steel_encased_cogwheel",
];
pub const ENCASED_LARGE_COGS: [&str; 2] = [
    "alloyed:bronze_encased_large_cogwheel",
    "alloyed:steel_encased_large_cogwheel",
];

pub fn register(r: &mut dyn Registrar) {
    let mut all: Vec<&str> = Vec::new();
    all.extend(ENCASED_SHAFTS);
    all.extend(ENCASED_COGS);
    all.extend(ENCASED_LARGE_COGS);
    let kind = r.block_entity_type("encased_kinetic").blocks(&all).build();
    #[cfg(not(test))]
    {
        for id in ENCASED_SHAFTS {
            let _ = create::api::blocks::acts_as(r, id, &kind, "create:andesite_encased_shaft");
        }
        for id in ENCASED_COGS {
            let _ = create::api::blocks::acts_as(r, id, &kind, "create:andesite_encased_cogwheel");
        }
        for id in ENCASED_LARGE_COGS {
            let _ = create::api::blocks::acts_as(
                r,
                id,
                &kind,
                "create:andesite_encased_large_cogwheel",
            );
        }
    }
    #[cfg(test)]
    let _ = kind;
}

/// The encased block a click makes, as `EncasingHelper.getSteelEncasedVariant`
/// and its bronze twin choose it: a shaft, a small cogwheel or a large one.
pub fn target(block: &str, casing: &str) -> Option<&'static str> {
    let metal = match casing {
        BRONZE_CASING => "bronze",
        STEEL_CASING => "steel",
        _ => return None,
    };
    match block {
        "create:shaft" => Some(match metal {
            "bronze" => "alloyed:bronze_encased_shaft",
            _ => "alloyed:steel_encased_shaft",
        }),
        "create:cogwheel" => Some(match metal {
            "bronze" => "alloyed:bronze_encased_cogwheel",
            _ => "alloyed:steel_encased_cogwheel",
        }),
        "create:large_cogwheel" => Some(match metal {
            "bronze" => "alloyed:bronze_encased_large_cogwheel",
            _ => "alloyed:steel_encased_large_cogwheel",
        }),
        _ => None,
    }
}

/// The shaft ends a cogwheel keeps when encased, as `(top_shaft, bottom_shaft)`:
/// `EncasedCogwheelBlock.handleEncasing` cycles the positive end for each neighbour along the
/// axis whose `hasShaftTowards` the face back.
pub fn shaft_ends(axis: &str, has_shaft: impl Fn(Direction) -> bool) -> (bool, bool) {
    let (positive, negative) = match axis {
        "x" => (Direction::East, Direction::West),
        "z" => (Direction::South, Direction::North),
        _ => (Direction::Up, Direction::Down),
    };
    (has_shaft(positive), has_shaft(negative))
}

fn offset(pos: [i32; 3], normal: [i32; 3]) -> [i32; 3] {
    [pos[0] + normal[0], pos[1] + normal[1], pos[2] + normal[2]]
}

/// The encased state keeping the clicked block's shared properties, and for a
/// cogwheel the shaft ends its neighbours have.
fn encased_state(
    host: &mut dyn mod_api::ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: mod_api::BlockState,
    target: mod_api::BlockKey,
    cog: bool,
) -> Option<mod_api::BlockState> {
    let facts = host.block_states();
    let mut next = facts.default_state(target).ok()?;
    let axis = state.property(&facts, "axis").ok().flatten()?;
    next = next.with(&facts, "axis", axis).ok()?;
    #[cfg(not(test))]
    if cog {
        // `EncasedCogwheelBlock.handleEncasing`: keep a shaft end toward each
        // neighbour with a shaft facing back.
        let read: &dyn mod_api::ServerHost = &*host;
        let (top, bottom) = shaft_ends(axis, |face| {
            let at = offset(pos, face.normal());
            create::api::kinetics::face_speed(read, level, at, face.opposite()).is_some()
        });
        let flag = |on: bool| if on { "true" } else { "false" };
        next = next
            .with(&facts, "top_shaft", flag(top))
            .and_then(|s| s.with(&facts, "bottom_shaft", flag(bottom)))
            .ok()?;
    }
    #[cfg(test)]
    let _ = (cog, level, pos);
    Some(next)
}

/// Whether the click encases: the held item is a casing and the block one of
/// Create's bare shaft or cogwheels.
pub fn encasing(block: &str, held: &str) -> Option<&'static str> {
    target(block, held)
}

/// Whether a click may encase: `ShaftBlock.useItemOn` and `CogWheelBlock.useItemOn` pass for
/// a sneaking player or one who may not build.
pub fn can_encase(sneaking: Option<bool>, may_build: Option<bool>) -> bool {
    sneaking != Some(true) && may_build == Some(true)
}

pub fn right_click(host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    match host {
        HostSide::Server(host) => server(host, event),
        HostSide::Client(host) => client(host, event),
    }
}

/// `if (level.isClientSide) return ItemInteractionResult.SUCCESS;`: predict
/// the casing without placing it.
fn client(host: &dyn mod_api::ClientHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    if click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = click.stack else {
        return Flow::Continue;
    };
    let dim = click.dimension.key().id().to_owned();
    let Some(level) = host.level(&dim) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(host, click.pos) else {
        return Flow::Continue;
    };
    let (Some(block), Some(item)) = (state.block().id(host), stack.item().id(host)) else {
        return Flow::Continue;
    };
    if target(block, item).is_none() {
        return Flow::Continue;
    }
    let Some(player) = host.player(click.player) else {
        return Flow::Continue;
    };
    if !can_encase(
        player.entity().is_shift_key_down(host),
        player.may_build(host),
    ) {
        return Flow::Continue;
    }
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

fn server(host: &mut dyn mod_api::ServerHost, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    if click.hand != Hand::Main {
        return Flow::Continue;
    }
    let Some(stack) = click.stack else {
        return Flow::Continue;
    };
    let held_id = stack.item().id(&*host).map(str::to_owned);
    let Some(held_id) = held_id else {
        return Flow::Continue;
    };
    let dim = click.dimension.key().id().to_owned();
    let Some(level) = host.level(&dim) else {
        return Flow::Continue;
    };
    let Some(state) = level.block_state(&*host, click.pos) else {
        return Flow::Continue;
    };
    let block_id = state
        .block()
        .id(&*host)
        .map(str::to_owned)
        .unwrap_or_default();
    let Some(target_id) = encasing(&block_id, &held_id) else {
        return Flow::Continue;
    };
    let Some(player) = host.player(click.player) else {
        return Flow::Continue;
    };
    if !can_encase(
        player.entity().is_shift_key_down(&*host),
        player.may_build(&*host),
    ) {
        return Flow::Continue;
    }
    let Some(target_key) = host.block_key(target_id) else {
        return Flow::Continue;
    };
    let cog = target_id.ends_with("cogwheel");
    let Some(next) = encased_state(host, level, click.pos, state, target_key, cog) else {
        return Flow::Continue;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, click.pos, next, flags) != Ok(true) {
        return Flow::Continue;
    }
    if !held::use_one(host, player, click.hand) {
        let _ = level.set_block(host, click.pos, state, flags);
        return Flow::Continue;
    }
    let sound = if held_id == STEEL_CASING {
        "minecraft:block.netherite_block.place"
    } else {
        "minecraft:block.copper.place"
    };
    level.play_sound(
        host,
        sound,
        [
            f64::from(click.pos[0]) + 0.5,
            f64::from(click.pos[1]) + 0.5,
            f64::from(click.pos[2]) + 0.5,
        ],
        SoundSource::Blocks,
        0.8,
        1.0,
        None,
    );
    *event.cancellation_result = InteractionResult::Success;
    Flow::Cancel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn casings_encase_shafts_and_cogwheels() {
        assert_eq!(
            target("create:shaft", BRONZE_CASING),
            Some("alloyed:bronze_encased_shaft")
        );
        assert_eq!(
            target("create:shaft", STEEL_CASING),
            Some("alloyed:steel_encased_shaft")
        );
        assert_eq!(
            target("create:cogwheel", BRONZE_CASING),
            Some("alloyed:bronze_encased_cogwheel")
        );
        assert_eq!(
            target("create:large_cogwheel", STEEL_CASING),
            Some("alloyed:steel_encased_large_cogwheel")
        );
    }

    #[test]
    fn other_blocks_and_items_are_left_alone() {
        assert_eq!(target("create:shaft", "create:andesite_casing"), None);
        assert_eq!(target("minecraft:stone", BRONZE_CASING), None);
        assert_eq!(target("create:gearbox", STEEL_CASING), None);
    }

    #[test]
    fn a_sneaking_player_or_one_who_may_not_build_does_not_encase() {
        assert!(can_encase(Some(false), Some(true)));
        assert!(!can_encase(Some(true), Some(true)));
        assert!(!can_encase(Some(false), Some(false)));
        // An unread sneaking flag is not a sneaking player.
        assert!(can_encase(None, Some(true)));
    }

    #[test]
    fn shaft_ends_follow_the_axis() {
        assert_eq!(shaft_ends("x", |d| d == Direction::East), (true, false));
        assert_eq!(shaft_ends("x", |d| d == Direction::West), (false, true));
        assert_eq!(shaft_ends("y", |d| d == Direction::Up), (true, false));
        assert_eq!(shaft_ends("y", |d| d == Direction::Down), (false, true));
        assert_eq!(shaft_ends("z", |d| d == Direction::South), (true, false));
        assert_eq!(shaft_ends("z", |d| d == Direction::North), (false, true));
        assert_eq!(shaft_ends("z", |_| false), (false, false));
    }

    #[test]
    fn offsets_follow_the_direction() {
        assert_eq!(offset([1, 2, 3], Direction::Up.normal()), [1, 3, 3]);
        assert_eq!(offset([1, 2, 3], Direction::West.normal()), [0, 2, 3]);
    }
}
