//! The two storage blocks, the cloth sack and the ration box.
//!
//! Upstream's `ClothSackBlock` holds four slots and `RationBoxBlock` five in a
//! `StorageInventory`, opened as a menu with the player's inventory beneath
//! (the screens are 176 x 168). The default config makes sacks take any item
//! but themselves, a full stack per slot, and boxes take only food, one item
//! per slot. A sack opens its lid while its menu is open.

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    BlockPart, ClientHost, DrawContext, Host, HostSide, HostTransaction,
    InteractionResult, ItemStack, JavaString, MenuPart, MenuRemovedEvent, MenuScreen,
    MenuScreenFrame, MenuScreenLayout, MenuScreenOpen, MenuSlotRulesEvent, ModContainer,
    OnDestroyedByPlayerEvent, Registrar, ScreenSlot, ServerHost, Tag, UseWithoutItemEvent,
};

use crate::storage_items::BlockEntityData;

/// Which storage block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageKind {
    ClothSack,
    RationBox,
}

impl StorageKind {
    pub fn block(self) -> &'static str {
        match self {
            Self::ClothSack => "createfood:cloth_sack",
            Self::RationBox => "createfood:ration_box",
        }
    }

    pub fn menu(self) -> &'static str {
        match self {
            Self::ClothSack => "createfood:cloth_sack",
            Self::RationBox => "createfood:ration_box",
        }
    }

    pub fn texture(self) -> &'static str {
        match self {
            Self::ClothSack => "createfood:gui/cloth_sack",
            Self::RationBox => "createfood:gui/ration_box",
        }
    }

    /// `StorageInventory`'s slot count.
    pub fn slots(self) -> usize {
        match self {
            Self::ClothSack => 4,
            Self::RationBox => 5,
        }
    }

    /// `getSlotLimit`: the sack stacks, the box holds one per slot.
    pub fn slot_limit(self) -> u32 {
        match self {
            Self::ClothSack => 64,
            Self::RationBox => 1,
        }
    }

    /// Slot positions in the menu, from the menu classes.
    pub fn slot_positions(self) -> &'static [[f32; 2]] {
        match self {
            Self::ClothSack => &[[71.0, 25.0], [89.0, 25.0], [71.0, 43.0], [89.0, 43.0]],
            Self::RationBox => &[
                [44.0, 35.0],
                [62.0, 35.0],
                [80.0, 35.0],
                [98.0, 35.0],
                [116.0, 35.0],
            ],
        }
    }
}

/// The open menus, by player UUID: the block's position, so closing the menu can
/// close the sack's lid. `MenuRemovedEvent` carries no block position.
static OPEN: Mutex<Option<HashMap<u128, [i32; 3]>>> = Mutex::new(None);

fn opened(player: u128, pos: [i32; 3]) {
    if let Ok(mut open) = OPEN.lock() {
        open.get_or_insert_with(HashMap::new).insert(player, pos);
    }
}

fn closed(player: u128) -> Option<[i32; 3]> {
    OPEN.lock().ok()?.as_mut()?.remove(&player)
}

/// One storage block's behaviour.
pub struct StoragePart {
    pub kind: StorageKind,
}

/// Registers both storage blocks' containers, block entities, menus and screens.
#[allow(clippy::needless_update)]
pub fn register(r: &mut dyn Registrar) {
    for kind in [StorageKind::ClothSack, StorageKind::RationBox] {
        let block = kind.block();
        let key = r.block_key(block);
        let slots: Vec<usize> = (0..kind.slots()).collect();
        r.block_container(
            &key,
            ModContainer {
                slots: kind.slots(),
                faces: [
                    slots.clone(),
                    slots.clone(),
                    slots.clone(),
                    slots.clone(),
                    slots.clone(),
                    slots.clone(),
                ],
                inputs: slots.clone(),
                outputs: slots,
                insert_rules: Vec::new(),
                menu: Some(kind.menu().to_owned()),
                ..Default::default()
            },
            // Keep `..`: ModContainer is non-exhaustive and a later SDK may add fields.
        );
        let _ = r
            .block_entity_type(block.trim_start_matches("createfood:"))
            .blocks(&[block])
            .build();
        r.block_part(key, StoragePart { kind });
        r.menu_part(kind.menu(), StorageMenuPart { kind });
        let _ = r.register_menu_screen(kind.menu(), std::sync::Arc::new(screen));
    }
}

#[mod_api::sunrise_part]
impl BlockPart for StoragePart {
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
                let player = host.player(click.player)?;
                if self.kind == StorageKind::ClothSack {
                    let _ = crate::util::set_prop(host, level, click.pos, "open", "true");
                }
                match player.open_menu(host, entity) {
                    Ok(true) => {
                        opened(click.player, click.pos);
                        level.play_sound(
                            host,
                            if self.kind == StorageKind::ClothSack {
                                "minecraft:item.bundle.insert"
                            } else {
                                "minecraft:block.wood.place"
                            },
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
                        Some(InteractionResult::SuccessServer)
                    }
                    _ => Some(InteractionResult::Fail),
                }
            }
        }
    }

    /// Keeps the container's contents on its item when a player breaks it.
    fn on_destroyed_by_player(
        &self,
        host: &mut dyn ServerHost,
        event: &mut OnDestroyedByPlayerEvent<'_>,
    ) -> Option<bool> {
        keep_contents_on_break(self.kind, host, event)
    }
}

/// The block's contents kept on its item when a player breaks it: upstream's
/// `onRemove` saves the block entity into the dropped item, and placement
/// merges it back. (The engine spills a container's contents separately, so the
/// break is taken over: contents written to the item, slots cleared, block
/// removed.)
fn keep_contents_on_break(
    kind: StorageKind,
    host: &mut dyn ServerHost,
    event: &mut OnDestroyedByPlayerEvent<'_>,
) -> Option<bool> {
    if !event.will_harvest {
        return None;
    }
    let player = host.player(event.player)?;
    let level = player.level(host)?;
    let entity = host.block_entity(level, event.pos)?;
    let mut data = entity.data(host)?;
    let item = host.block_item(event.state.block())?;
    data.insert(
        JavaString::from("id"),
        Tag::String(JavaString::from(kind.block())),
    );
    let mut stack = ItemStack::of(item);
    stack.set(&BlockEntityData, data).ok()?;
    let cleared = host
        .transaction(|host, tx| -> Result<(), ()> {
            for slot in 0..kind.slots() {
                entity
                    .set_item_slot(host, tx, slot as u32, None)
                    .map_err(|_| ())?;
            }
            Ok(())
        })
        .is_ok();
    if !cleared {
        return None;
    }
    let [x, y, z] = event.pos;
    let _ = level.spawn_item(
        host,
        f64::from(x) + 0.5,
        f64::from(y) + 0.5,
        f64::from(z) + 0.5,
        stack,
        10,
    );
    level.remove_block(host, event.pos, false);
    Some(true)
}

/// The menu's part: slot rules and closing the sack's lid.
pub struct StorageMenuPart {
    pub kind: StorageKind,
}

#[mod_api::sunrise_part]
impl MenuPart for StorageMenuPart {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.menu != self.kind.menu() {
            return;
        }
        // The player's own slots are the ones past the container's.
        if event.slot >= self.kind.slots() {
            return;
        }
        event.max_stack = self.kind.slot_limit();
        match self.kind {
            StorageKind::ClothSack => {
                if event
                    .stack
                    .item()
                    .id(host)
                    .is_some_and(|id| id == "createfood:cloth_sack")
                {
                    event.may_place = false;
                }
            }
            StorageKind::RationBox => {
                if host
                    .item_default_component(event.stack.item(), "minecraft:food")
                    .is_none()
                {
                    event.may_place = false;
                }
            }
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        if event.menu != self.kind.menu() {
            return;
        }
        let Some(pos) = closed(event.uuid) else {
            return;
        };
        let Some(player) = event.player else {
            return;
        };
        let Some(level) = player.level(host) else {
            return;
        };
        if self.kind == StorageKind::ClothSack {
            let _ = crate::util::set_prop(host, level, pos, "open", "false");
        }
        level.play_sound(
            host,
            if self.kind == StorageKind::ClothSack {
                "minecraft:item.bundle.remove_one"
            } else {
                "minecraft:block.wood.break"
            },
            [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ],
            mod_api::SoundSource::Blocks,
            1.0,
            1.0,
            None,
        );
    }
}

/// The storage screen: the jar's GUI texture with the block's slots and the
/// player inventory.
#[allow(clippy::needless_update)]
pub fn screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let kind = match open.menu {
        "createfood:cloth_sack" => StorageKind::ClothSack,
        "createfood:ration_box" => StorageKind::RationBox,
        _ => return None,
    };
    let slots = kind
        .slot_positions()
        .iter()
        .map(|position| {
            Some(ScreenSlot {
                position: *position,
                no_item_icon: None,
                ..Default::default()
            })
        })
        .collect();
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 168.0,
        slots,
        inventory_x: 8.0,
        inventory_y: 84.0,
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(
        move |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.sprite(
                kind.texture(),
                [0.0, 0.0, 176.0, 168.0],
                [ox, oy, 176.0, 168.0],
                None,
            );
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_sizes_match_the_menus() {
        assert_eq!(StorageKind::ClothSack.slots(), 4);
        assert_eq!(StorageKind::RationBox.slots(), 5);
        assert_eq!(StorageKind::ClothSack.slot_limit(), 64);
        assert_eq!(StorageKind::RationBox.slot_limit(), 1);
        assert_eq!(StorageKind::ClothSack.slot_positions().len(), 4);
        assert_eq!(StorageKind::RationBox.slot_positions().len(), 5);
    }

    #[test]
    fn open_menus_remember_and_forget_their_block() {
        opened(7, [1, 2, 3]);
        assert_eq!(closed(7), Some([1, 2, 3]));
        assert_eq!(closed(7), None);
    }
}
