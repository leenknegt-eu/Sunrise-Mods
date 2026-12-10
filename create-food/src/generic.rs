//! The generic display blocks: a plate or bowl showing any item.
//!
//! Upstream's `GenericDisplayPlateBlock` and `GenericDisplayBowlBlock` are block
//! entities holding one displayed stack: using an item puts it there (or takes
//! it back), an empty hand takes it, and the item is drawn on the block. The
//! stored stack is one engine slot that hoppers cannot reach; the block reverts
//! to its empty container when the item goes.

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockPart, Host, HostBlockStates, HostSide,
    HostTransaction, InteractionResult, ItemDisplayContext, ModContainer, Registrar, ServerHost,
    UseItemOnEvent, UseWithoutItemEvent,
};

pub const PLATE: &str = "createfood:generic_display_plate_block";
pub const BOWL: &str = "createfood:generic_display_bowl_block";

/// Registers both generic display blocks.
pub fn register(r: &mut dyn Registrar) {
    for block in [PLATE, BOWL] {
        let key = r.block_key(block);
        r.block_container(
            &key,
            ModContainer {
                slots: 1,
                // Hidden from every side: it is a display, not a container.
                ..Default::default()
            },
        );
        let kind = r
            .block_entity_type(block.trim_start_matches("createfood:"))
            .blocks(&[block])
            .build();
        // A refusal is reported by the registration itself.
        let _ = r.block_entity_part(&kind, GenericEntityPart);
        r.block_part(key, GenericBlockPart);
    }
}

/// The one slot holding the displayed stack.
pub const SLOT: u32 = 0;

/// The block's own hooks.
pub struct GenericBlockPart;

/// The block entity's hooks (the item renderer).
pub struct GenericEntityPart;

fn block_id(host: &dyn Host, state: mod_api::BlockState) -> String {
    state
        .block()
        .id(host)
        .unwrap_or("createfood:generic_display_plate_block")
        .to_owned()
}

/// The empty container a generic display turns back into.
pub fn empty_form(block: &str) -> &'static str {
    if block == BOWL {
        "createfood:bowl_block"
    } else {
        "createfood:plate_block"
    }
}

fn revert(host: &mut dyn ServerHost, level: mod_api::LevelRef, pos: [i32; 3], state: mod_api::BlockState) {
    let block = block_id(host, state);
    let Some(key) = host.block_key(empty_form(&block)) else {
        return;
    };
    let Some(mut next) = host.block_state_default(key) else {
        return;
    };
    let facts = host.block_states();
    if let Some(facing) = crate::util::prop(host, state, "facing")
        && let Ok(with) = next.with(&facts, "facing", &facing)
    {
        next = with;
    }
    let _ = level.set_block(
        host,
        pos,
        next,
        mod_api::BlockUpdateFlags::NEIGHBORS | mod_api::BlockUpdateFlags::CLIENTS,
    );
}

#[mod_api::sunrise_part]
impl BlockPart for GenericBlockPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let stack = click.stack?.clone();
        match host {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let player = host.player(click.player)?;
                let entity = host.block_entity(level, click.pos)?;
                let stored = entity.item_slot(&*host, SLOT).ok().flatten();
                match stored {
                    Some(stored) => {
                        let facing = crate::display::facing(host, event.state);
                        crate::util::drop_at_block(
                            host,
                            level,
                            click.pos,
                            stored,
                            crate::util::step_back(&facing),
                        );
                        revert(host, level, click.pos, event.state);
                    }
                    None => {
                        let mut one = stack.clone();
                        one.set_count(1).ok()?;
                        let done = host
                            .transaction(|host, tx| {
                                entity
                                    .set_item_slot(host, tx, SLOT, Some(one))
                                    .map(|_| ())
                                    .map_err(|_| ())
                            })
                            .is_ok();
                        if done {
                            crate::util::shrink_hand_unless_creative(host, player, click.hand, &stack, 1);
                        }
                    }
                }
                level.play_sound(
                    host,
                    "minecraft:block.item_frame.add_item",
                    [
                        f64::from(click.pos[0]) + 0.5,
                        f64::from(click.pos[1]) + 0.5,
                        f64::from(click.pos[2]) + 0.5,
                    ],
                    mod_api::SoundSource::Blocks,
                    1.0,
                    1.0,
                    None,
                );
                Some(InteractionResult::Success)
            }
        }
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        match host {
            HostSide::Client(_) => Some(InteractionResult::Success),
            HostSide::Server(host) => {
                let level = host.level(click.dimension.key().id())?;
                let entity = host.block_entity(level, click.pos)?;
                if let Some(stored) = entity.item_slot(&*host, SLOT).ok().flatten() {
                    let facing = crate::display::facing(host, event.state);
                    crate::util::drop_at_block(
                        host,
                        level,
                        click.pos,
                        stored,
                        crate::util::step_back(&facing),
                    );
                    revert(host, level, click.pos, event.state);
                    level.play_sound(
                        host,
                        "minecraft:block.item_frame.remove_item",
                        [
                            f64::from(click.pos[0]) + 0.5,
                            f64::from(click.pos[1]) + 0.5,
                            f64::from(click.pos[2]) + 0.5,
                        ],
                        mod_api::SoundSource::Blocks,
                        0.8,
                        0.8,
                        None,
                    );
                }
                Some(InteractionResult::Success)
            }
        }
    }

    /// Drops the displayed stack when a player breaks it, as `onRemove` does.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut mod_api::OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        let level = host.player(event.player)?.level(host)?;
        let entity = host.block_entity(level, event.pos)?;
        if let Some(stored) = entity.item_slot(&*host, SLOT).ok().flatten() {
            let _ = level.spawn_item(
                host,
                f64::from(event.pos[0]) + 0.5,
                f64::from(event.pos[1]) + 0.3,
                f64::from(event.pos[2]) + 0.5,
                stored,
                10,
            );
        }
        None
    }
}

#[mod_api::sunrise_part]
impl BlockPart for GenericEntityPart {}

#[mod_api::sunrise_part]
impl BlockEntityPart for GenericEntityPart {
    /// `GenericDisplayBlockEntityRenderer`: the displayed item on the plate or in
    /// the bowl, at half size.
    fn block_entity_submit(&self, _host: &dyn mod_api::ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let Some(stack) = event.entity.copy_item_slot(SLOT) else {
            return;
        };
        let bowl = event.block.ends_with("_bowl_block");
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5, if bowl { 0.25 } else { 0.0625 }, 0.5]);
        draw.scale([0.5; 3]);
        let _ = draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_displays_revert_to_their_container() {
        assert_eq!(empty_form(PLATE), "createfood:plate_block");
        assert_eq!(empty_form(BOWL), "createfood:bowl_block");
        assert_eq!(empty_form("anything:else"), "createfood:plate_block");
    }
}
