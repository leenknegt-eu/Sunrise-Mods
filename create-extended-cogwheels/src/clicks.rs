//! Clicks on a cogwheel: the wrench turns it and picks it up (`IWrenchable`), a shaft makes a
//! shaftless one Create's (`ShaftlessCogwheelBlock.use`), and planks or a metal change what it is
//! made of (`IDynamicMaterialBlockEntity.applyMaterialIfValid`).

use crate::cogwheel::{BLOCKS, direction_from_normal, is_large, is_shaftless, turn_state};
use crate::{create_kinetics, held, materials};
use mod_api::{
    BlockClick, BlockMetadata, BlockState, BlockUpdateFlags, Compound, Flow, Host,
    HostBlockStates, HostSide, Identifier, InteractionResult, LevelRef, PlayerRef,
    RightClickBlockEvent, ServerHost, SoundSource, Tag,
};

/// The wrench: Create's own or one an addon registered with it.
fn is_wrench(item: &str) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench(item);
    #[cfg(test)]
    return matches!(item, "create:wrench" | "mymod:registered_wrench");
}

/// What a click on a cogwheel does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// The wrench picks the cogwheel up.
    PickUp,
    /// The wrench turns the cogwheel about the clicked face's axis.
    Turn,
    /// A shaft in a shaftless cogwheel puts Create's cogwheel in its place.
    Shaft(&'static str),
    /// The cogwheel is made of this from now on.
    Material(String),
}

/// The click `item` makes on `block`, a cogwheel made of `material`. `in_tag` tells the item's
/// tags.
pub fn click_action(
    block: &str,
    material: &str,
    item: &str,
    sneaking: bool,
    in_tag: impl Fn(&str) -> bool,
) -> Option<Action> {
    if is_wrench(item) {
        return Some(if sneaking { Action::PickUp } else { Action::Turn });
    }
    if sneaking {
        return None;
    }
    if item == "create:shaft" && is_shaftless(block) {
        return Some(Action::Shaft(if is_large(block) {
            "create:large_cogwheel"
        } else {
            "create:cogwheel"
        }));
    }
    materials::of_item(item, in_tag)
        .filter(|new| new != material)
        .map(Action::Material)
}

/// The change a click makes, read the same way on both sides. Either hand acts, as upstream reads
/// the hand the click used.
fn action_of(host: &dyn Host, click: &BlockClick<'_>) -> Option<(Action, BlockState)> {
    let stack = click.stack?;
    let level = host.level(click.dimension.key().id())?;
    let state = level.block_state(host, click.pos)?;
    let block = state.block().id(host)?;
    if !BLOCKS.contains(&block) {
        return None;
    }
    let player = host.player(click.player)?;
    if player.may_build(host) != Some(true) {
        return None;
    }
    let sneaking = player.entity().is_shift_key_down(host) == Some(true);
    let data = host
        .block_entity(level, click.pos)
        .and_then(|entity| entity.data(host))
        .unwrap_or_default();
    let in_tag = |tag: &str| {
        Identifier::parse(tag)
            .ok()
            .and_then(|tag| host.tags().key(&tag))
            .is_some_and(|tag| host.tags().is_in_tag(stack.item(), tag.typed()) == Some(true))
    };
    let item = stack.item().id(host)?;
    let action = click_action(block, &materials::saved(&data), item, sneaking, in_tag)?;
    Some((action, state))
}

/// The `right_click_block` hook. The client answers success and changes nothing.
pub fn right_click(host: HostSide<'_>, event: &mut RightClickBlockEvent<'_>) -> Flow {
    let click = event.click;
    let result = match host {
        HostSide::Client(host) => action_of(host, click).map(|_| InteractionResult::Success),
        HostSide::Server(host) => {
            action_of(&*host, click).and_then(|(action, state)| act(host, click, action, state))
        }
    };
    let Some(result) = result else {
        return Flow::Continue;
    };
    *event.cancellation_result = result;
    Flow::Cancel
}

fn act(
    host: &mut dyn ServerHost,
    click: &BlockClick<'_>,
    action: Action,
    state: BlockState,
) -> Option<InteractionResult> {
    let level = host.level(click.dimension.key().id())?;
    let player = host.player(click.player)?;
    let pos = click.pos;
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    match action {
        Action::PickUp => pick_up(host, level, player, pos),
        Action::Turn => {
            let face = direction_from_normal(click.hit.face)?;
            let next = turn_state(&host.block_states(), state, face)?;
            if next != state {
                // IWrenchable.updateAfterWrenched fits the turned state to its neighbours before
                // the switch.
                let next = level.update_from_neighbour_shapes(host, pos, next).ok()?;
                level.set_block(host, pos, next, flags).ok()?;
                let _ = create_kinetics::refresh(host, level, pos);
                let pitch = level.with_random(host, |r| r.next_float()).unwrap_or(0.5) + 0.5;
                sound(host, level, pos, "create:wrench_rotate", 0.25, 1.25 * pitch);
            }
        }
        Action::Shaft(cogwheel) => {
            let next = {
                let facts = host.block_states();
                let kept = ["axis", "waterlogged"];
                let next = facts.default_state(host.block_key(cogwheel)?).ok()?;
                kept.into_iter().fold(next, |next, name| {
                    let value = state.property(&facts, name).ok().flatten();
                    value.and_then(|v| next.with(&facts, name, v).ok()).unwrap_or(next)
                })
            };
            // The write comes first: a refused one takes nothing.
            if level.set_block(host, pos, next, flags) != Ok(true) {
                return Some(InteractionResult::Fail);
            }
            let _ = held::use_one(host, player, click.hand);
        }
        Action::Material(id) => {
            let entity = host.block_entity(level, pos)?;
            let made = Compound::from([(materials::KEY.into(), Tag::String(id.as_str().into()))]);
            entity.merge_data(host, made).ok()?;
            let _ = level.block_break_effect(host, pos, state);
        }
    }
    Some(InteractionResult::Success)
}

fn sound(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    id: &str,
    volume: f32,
    pitch: f32,
) {
    let at = pos.map(|v| f64::from(v) + 0.5);
    level.play_sound(host, id, at, SoundSource::Blocks, volume, pitch, None);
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
    for id in ["create:wrench_remove", "create:wrench_remove_compounded_1"] {
        sound(host, level, pos, id, 0.25, 0.75 * pitch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(block: &str, item: &str, sneaking: bool) -> Option<Action> {
        let planks = |tag: &str| tag == "minecraft:planks" && item.ends_with("_planks");
        click_action(block, materials::DEFAULT, item, sneaking, planks)
    }

    #[test]
    fn any_registered_wrench_turns_a_cogwheel_and_picks_it_up() {
        for block in BLOCKS {
            for wrench in ["create:wrench", "mymod:registered_wrench"] {
                assert_eq!(click(block, wrench, false), Some(Action::Turn));
                assert_eq!(click(block, wrench, true), Some(Action::PickUp));
            }
            assert_eq!(click(block, "minecraft:stick", true), None);
        }
    }

    #[test]
    fn a_shaft_makes_a_shaftless_cogwheel_create_s() {
        let small = Some(Action::Shaft("create:cogwheel"));
        let large = Some(Action::Shaft("create:large_cogwheel"));
        assert_eq!(click(BLOCKS[2], "create:shaft", false), small);
        assert_eq!(click(BLOCKS[3], "create:shaft", false), large);
        // Sneaking places the shaft; a half-shaft cogwheel has its shaft already.
        assert_eq!(click(BLOCKS[2], "create:shaft", true), None);
        assert_eq!(click(BLOCKS[0], "create:shaft", false), None);
    }

    #[test]
    fn planks_and_metals_change_what_a_cogwheel_is_made_of() {
        let oak = Some(Action::Material("minecraft:oak_planks".into()));
        assert_eq!(click(BLOCKS[0], "minecraft:oak_planks", false), oak);
        assert_eq!(click(BLOCKS[0], "minecraft:oak_planks", true), None);
        // Made of that already: the planks are placed.
        assert_eq!(click(BLOCKS[0], materials::DEFAULT, false), None);
        let iron = Some(Action::Material("extendedgears:iron".into()));
        assert_eq!(click(BLOCKS[3], "minecraft:iron_ingot", false), iron);
    }
}
