//! The controller's frequency menu: 50 ghost slots, two per frequency, shown
//! two pages at a time, editing the frequency items on the held controller.
//!
//! Upstream's `TweakedLinkedControllerMenu` extends Create's `GhostItemMenu`:
//! a ghost slot shows the carried stack as a copy (the carried stack is not
//! consumed), and clicking it with an empty hand clears it. The menu is saved
//! back to the item when it closes. Its client screen is ported here too, with
//! the two upstream background pages and slot positions; the live controller
//! picture (joysticks, digits, the held item) is left out, as it needs the
//! unported client input code.
//!
//! The menu type declares its 50 slots as `owned_slots` of one item each: a
//! transient container the engine treats as ordinary slots. This part takes
//! their clicks itself to keep upstream's copy-don't-consume rule.

use mod_api::{
    ClientHost, DrawContext, Hand, Host, HostTransaction, ItemPlace, ItemResource, ItemStack, MenuButtonEvent,
    MenuClickedEvent, MenuPart, MenuRemovedEvent, MenuReplace, MenuScreen, MenuScreenFrame,
    MenuScreenLayout, MenuScreenOpen, MenuSlotBacking, MenuStillValidEvent, ModMenuOpen,
    PlayerRef, Registrar, ScreenSlot, ServerHost, Text, TransactionContext,
};

/// The menu type's id.
pub const MENU: &str = "create_tweaked_controllers:tweaked_linked_controller";

/// The ghost slots, as `TweakedLinkedControllerItem.FREQUENCY_SLOTS`.
const SLOTS: usize = 50;

/// Slot positions of page 0 (30 slots, buttons) then page 1 (20 slots, axes),
/// as upstream's `guiItemSlots`: x, y per position, two slots each 18 apart.
const GUI_ITEM_SLOTS: [[i32; 20]; 2] = [
    [
        36, 34, 84, 34, 60, 34, 12, 34, 167, 97, 191, 97, 131, 34, 155, 34, 179, 34, 119, 97,
    ],
    [48, 34, 72, 34, 96, 34, 120, 34, 48, 97, 72, 97, 96, 97, 120, 97, 191, 34, 191, 97],
];
// The remaining page-0 positions, after the 20 above.
const GUI_ITEM_SLOTS_PAGE_0_REST: [i32; 10] = [143, 97, 12, 97, 84, 97, 36, 97, 60, 97];

/// The two background textures' size (`ModGuiTextures`): 227 by 172.
const BACKGROUND: [f32; 2] = [227.0, 172.0];
/// The player inventory below it, at upstream's `addPlayerSlots(32, 194)`.
const INVENTORY: [f32; 2] = [32.0, 194.0];
/// The window: the background, 4 pixels, then the player inventory.
const SCREEN: [f32; 2] = [227.0, 266.0];

/// A menu button: clear every slot.
const BUTTON_CLEAR: i32 = 0;
/// A menu button: close the menu.
const BUTTON_DONE: i32 = 1;

/// Register the menu's behaviour and screen.
pub fn register(r: &mut dyn Registrar) {
    r.menu_part(MENU, ControllerMenuPart);
    let _ = r.register_menu_screen(MENU, std::sync::Arc::new(controller_screen));
}

/// `TweakedLinkedControllerItem.use`: open the controller's frequency menu.
pub fn open(host: &mut dyn ServerHost, player: PlayerRef, hand: Hand) -> bool {
    let held = {
        let Some(living) = host.living(player.entity()) else {
            return false;
        };
        living
            .with_hand_item(&*host, hand, |stack| stack.project())
            .flatten()
    };
    let Some(held) = held else {
        return false;
    };
    if held.item().id(&*host) != Some(crate::controller::ITEM) {
        return false;
    }
    let key = {
        let h: &dyn Host = &*host;
        h.menu_keys()
            .into_iter()
            .find(|m| m.id(h).is_some_and(|id| id.as_str() == MENU))
    };
    let Some(key) = key else {
        return false;
    };
    let title = Text::translate(
        "item.create_tweaked_controllers.tweaked_linked_controller",
        vec![],
    );
    let mut request = ModMenuOpen::new(key, title);
    request.opening_hand = Some(hand);
    request.replace = MenuReplace::CloseFirst;
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    // Fill the owned slots with the controller's frequency items.
    let slots = crate::controller::frequency_items(&*host, &held);
    let filled = host.transaction(|host, tx| {
        for (index, stack) in slots.iter().enumerate().take(SLOTS) {
            let place = ItemPlace::MenuSlot { menu, slot: index };
            replace_place(host, tx, &place, stack.as_ref())?;
        }
        Ok::<(), ()>(())
    });
    filled.is_ok()
}

/// A click on a menu slot, as `ClickType` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Pickup,
    QuickMove,
    Swap,
    Clone,
    Throw,
    QuickCraft,
    PickupAll,
}

impl Click {
    pub fn of(mode: i32) -> Option<Self> {
        Some(match mode {
            0 => Click::Pickup,
            1 => Click::QuickMove,
            2 => Click::Swap,
            3 => Click::Clone,
            4 => Click::Throw,
            5 => Click::QuickCraft,
            6 => Click::PickupAll,
            _ => return None,
        })
    }
}

/// What a click does to the ghost slots, as `GhostItemMenu.clicked` does:
/// a pick or swap copies one of the carried stack into the slot, or clears it
/// with an empty hand; a quick move fills the first empty slot from a stack;
/// a throw does nothing. Returns the slot's new stack.
pub fn ghost_click(
    current: Option<&ItemStack>,
    click: Click,
    carried: Option<&ItemStack>,
) -> Option<ItemStack> {
    match click {
        Click::Throw => current.cloned(),
        Click::Clone => current.cloned(),
        _ => carried.and_then(|stack| with_count(stack, 1)),
    }
}

/// The first empty ghost slot, for a quick move.
pub fn first_empty(slots: &[Option<ItemStack>]) -> Option<usize> {
    slots.iter().position(Option::is_none)
}

/// A copy of `stack` with `count` items, if the count is valid.
fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    let mut copy = stack.clone();
    copy.set_count(count).ok()?;
    Some(copy)
}

/// Take what `place` holds, then put `to` there.
fn replace_place(
    host: &mut dyn ServerHost,
    tx: &TransactionContext,
    place: &ItemPlace,
    to: Option<&ItemStack>,
) -> Result<(), ()> {
    if let Some(old) = place.with_stack(host, |s| s.project()).flatten() {
        let n = old.count();
        if place.extract(host, tx, &ItemResource::of(&old), n) != Ok(n) {
            return Err(());
        }
    }
    if let Some(new) = to {
        let n = new.count();
        if place.insert(host, tx, &ItemResource::of(new), n) != Ok(n) {
            return Err(());
        }
    }
    Ok(())
}

struct ControllerMenuPart;

#[mod_api::sunrise_part]
impl MenuPart for ControllerMenuPart {
    fn menu_clicked(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuClickedEvent<'_>,
    ) -> mod_api::Flow {
        let Some(player) = host.player(event.uuid) else {
            return mod_api::Flow::Cancel;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return mod_api::Flow::Cancel;
        };
        if menu.container_id(&*host) != Some(event.window) {
            return mod_api::Flow::Continue;
        }
        let Ok(slot) = usize::try_from(event.slot) else {
            return mod_api::Flow::Continue;
        };
        let Some(click) = Click::of(event.mode) else {
            return mod_api::Flow::Cancel;
        };
        let carried = menu.carried(&*host).flatten();
        let creative = player.is_creative(&*host) == Some(true);
        match menu.slot_backing(&*host, slot) {
            Some(MenuSlotBacking::Owned(ghost)) => {
                let place = ItemPlace::MenuSlot { menu, slot: ghost };
                let current = place.with_stack(host, |s| s.project()).flatten();
                if click == Click::Clone && creative && carried.is_none() {
                    // A creative clone takes the slot's stack at full size.
                    if let Some(stack) = &current {
                        let max = host.max_stack_size(stack.item()).unwrap_or(64);
                        let clone = with_count(stack, max);
                        let cursor = menu.cursor();
                        let _ = host.transaction(|host, tx| {
                            replace_place(host, tx, &cursor, clone.as_ref())
                        });
                    }
                } else {
                    let next = ghost_click(current.as_ref(), click, carried.as_ref());
                    let written =
                        host.transaction(|host, tx| replace_place(host, tx, &place, next.as_ref()));
                    if written.is_err() {
                        log::debug!("the controller menu could not write slot {ghost}");
                    }
                }
                mod_api::Flow::Cancel
            }
            Some(MenuSlotBacking::Player(_)) if click == Click::QuickMove => {
                // A shift-click fills the first empty ghost slot with a copy.
                let Some(stack) = menu.slot(&*host, slot).flatten() else {
                    return mod_api::Flow::Continue;
                };
                let ghosts: Vec<Option<ItemStack>> = (0..SLOTS)
                    .map(|index| {
                        let place = ItemPlace::MenuSlot { menu, slot: index };
                        place.with_stack(host, |s| s.project()).flatten()
                    })
                    .collect();
                let Some(empty) = first_empty(&ghosts) else {
                    return mod_api::Flow::Cancel;
                };
                let place = ItemPlace::MenuSlot { menu, slot: empty };
                let one = with_count(&stack, 1);
                let _ = host.transaction(|host, tx| replace_place(host, tx, &place, one.as_ref()));
                mod_api::Flow::Cancel
            }
            _ => mod_api::Flow::Continue,
        }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let host = event.subject.host();
        let Some(player) = host.player(event.context.player) else {
            return;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return;
        };
        match event.context.id {
            BUTTON_CLEAR => {
                let cleared = host.transaction(|host, tx| {
                    for slot in 0..SLOTS {
                        let place = ItemPlace::MenuSlot { menu, slot };
                        replace_place(host, tx, &place, None)?;
                    }
                    Ok::<(), ()>(())
                });
                let _ = cleared;
            }
            BUTTON_DONE => {
                let _ = menu.close_container(host);
            }
            _ => {}
        }
    }

    fn menu_still_valid(
        &self,
        _context: &dyn mod_api::LoopContext,
        event: &mut MenuStillValidEvent<'_>,
    ) {
        if let Some(opening) = &event.opening_item
            && !opening.stack_matches
        {
            event.valid = false;
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let (Some(player), Some(hand)) = (event.player, event.opening_hand) else {
            return;
        };
        let Some(living) = host.living(player.entity()) else {
            return;
        };
        let Some(mut stack) = living
            .with_hand_item(&*host, hand, |stack| stack.project())
            .flatten()
        else {
            return;
        };
        if stack.item().id(&*host) != Some(crate::controller::ITEM) {
            return;
        }
        let slots: Vec<Option<ItemStack>> = (0..SLOTS)
            .map(|index| event.owned_slots.get(index).cloned().flatten())
            .collect();
        if crate::controller::set_frequency_items(&*host, &mut stack, &slots) {
            let _ = living.set_hand_item(host, hand, Some(stack));
        }
    }
}

fn controller_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    // The page shown: 0 buttons, 1 axes. Shared by the draw and click callbacks.
    let page = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut slots: Vec<Option<ScreenSlot>> = (0..SLOTS).map(|_| None).collect();
    for (index, page_index) in slot_positions().into_iter().enumerate() {
        slots[index] = (page_index == 0).then_some(ScreenSlot {
            position: slot_position(index),
            no_item_icon: None,
            ..Default::default()
        });
    }
    let layout = MenuScreenLayout {
        width: SCREEN[0],
        height: SCREEN[1],
        slots,
        inventory_x: INVENTORY[0],
        inventory_y: INVENTORY[1],
        title_label: Some([15.0, 4.0]),
        own_background: true,
        ..Default::default()
    };
    let draw_page = page.clone();
    let click_page = page.clone();
    Some(
        MenuScreen::new(layout)
            .with_draw(move |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
                let [ox, oy] = frame.origin;
                let second = draw_page.load(std::sync::atomic::Ordering::Relaxed) == 1;
                let background = if second {
                    "create_tweaked_controllers:gui/tweaked_linked_controller_1"
                } else {
                    "create_tweaked_controllers:gui/tweaked_linked_controller_0"
                };
                draw.sprite(
                    background,
                    [0.0, 0.0, BACKGROUND[0], BACKGROUND[1]],
                    [ox, oy, BACKGROUND[0], BACKGROUND[1]],
                    None,
                );
                // The player inventory panel under the controller.
                draw.sprite(
                    "minecraft:gui/container/inventory",
                    [0.0, 0.0, 176.0, 90.0],
                    [ox + INVENTORY[0] - 8.0, oy + INVENTORY[1] - 18.0, 176.0, 90.0],
                    None,
                );
                // Page tabs, from the mod's icon atlas: a controller and its axes.
                draw.sprite(
                    "create_tweaked_controllers:gui/icons",
                    [0.0, 0.0, 16.0, 16.0],
                    [ox + 17.0, oy + BACKGROUND[1] - 27.0, 16.0, 16.0],
                    (!second).then_some(0xFFFF_FFFF),
                );
                draw.sprite(
                    "create_tweaked_controllers:gui/icons",
                    [16.0, 0.0, 16.0, 16.0],
                    [ox + 42.0, oy + BACKGROUND[1] - 27.0, 16.0, 16.0],
                    second.then_some(0xFFFF_FFFF),
                );
                // Clear and done, where upstream draws Create's trash and confirm icons.
                button(draw, [ox + BACKGROUND[0] - 62.0, oy + BACKGROUND[1] - 24.0], "Clear");
                button(draw, [ox + BACKGROUND[0] - 33.0, oy + BACKGROUND[1] - 24.0], "Done");
            })
            .with_click(move |host, frame: MenuScreenFrame<'_>, _right: bool| {
                let [x, y] = frame.at;
                let [ox, oy] = frame.origin;
                let at = |bx: f32, by: f32| {
                    x >= ox + bx && x < ox + bx + 18.0 && y >= oy + by && y < oy + by + 18.0
                };
                if at(17.0, BACKGROUND[1] - 27.0) {
                    show_page(host, click_page.as_ref(), 0);
                } else if at(42.0, BACKGROUND[1] - 27.0) {
                    show_page(host, click_page.as_ref(), 1);
                } else if at(BACKGROUND[0] - 62.0, BACKGROUND[1] - 24.0) {
                    return Some(BUTTON_CLEAR);
                } else if at(BACKGROUND[0] - 33.0, BACKGROUND[1] - 24.0) {
                    return Some(BUTTON_DONE);
                }
                None
            }),
    )
}

/// Switches the visible page and hides the other page's slots.
fn show_page(host: &dyn ClientHost, page: &std::sync::atomic::AtomicUsize, to: usize) {
    if page.swap(to, std::sync::atomic::Ordering::Relaxed) == to {
        return;
    }
    for (index, page_index) in slot_positions().into_iter().enumerate() {
        let pos = (page_index == to).then(|| slot_position(index));
        let _ = host.set_screen_slot(MENU, index, pos);
    }
}

fn button(draw: &mut dyn DrawContext, at: [f32; 2], label: &str) {
    draw.fill([at[0], at[1], 18.0, 18.0], 0xFF_2b2b2b);
    draw.text_scaled(label, [at[0] + 1.0, at[1] + 6.0], 0.5, 0xFF_FFFFFF, false);
}

/// Which page each slot belongs to, in slot order.
fn slot_positions() -> Vec<usize> {
    let mut out = vec![0; 30];
    out.extend(std::iter::repeat_n(1, 20));
    out
}

/// Slot `index`'s position, as `addSlots` lays it out.
fn slot_position(index: usize) -> [f32; 2] {
    let (page, within) = if index < 30 { (0, index) } else { (1, index - 30) };
    let pair = within / 2;
    let row = within % 2;
    let (x, y) = if page == 0 {
        if pair < 10 {
            (GUI_ITEM_SLOTS[0][pair * 2], GUI_ITEM_SLOTS[0][pair * 2 + 1])
        } else {
            let rest = pair - 10;
            (
                GUI_ITEM_SLOTS_PAGE_0_REST[rest * 2],
                GUI_ITEM_SLOTS_PAGE_0_REST[rest * 2 + 1],
            )
        }
    } else {
        (GUI_ITEM_SLOTS[1][pair * 2], GUI_ITEM_SLOTS[1][pair * 2 + 1])
    };
    [x as f32, (y + row as i32 * 18) as f32]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::testing::FakeHost;

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        use mod_api::prelude::ItemsHost;
        let id = mod_api::Identifier::parse(id).unwrap();
        ItemStack::new(host.item_key(&id).unwrap(), count).unwrap()
    }

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        host.registries
            .resolve_items([mod_api::Identifier::parse("minecraft:stone").unwrap()])
            .unwrap();
        host
    }

    #[test]
    fn the_ghost_slot_takes_one_copy_of_the_carried_stack() {
        let host = host();
        let carried = stack(&host, "minecraft:stone", 12);
        assert_eq!(
            ghost_click(None, Click::Pickup, Some(&carried)),
            Some(stack(&host, "minecraft:stone", 1))
        );
    }

    #[test]
    fn the_ghost_slot_is_cleared_by_an_empty_hand() {
        let host = host();
        let there = stack(&host, "minecraft:stone", 1);
        assert_eq!(ghost_click(Some(&there), Click::Pickup, None), None);
    }

    #[test]
    fn a_quick_move_on_a_ghost_slot_takes_the_carried_stack() {
        let host = host();
        let carried = stack(&host, "minecraft:stone", 4);
        assert_eq!(
            ghost_click(None, Click::QuickMove, Some(&carried)),
            Some(stack(&host, "minecraft:stone", 1))
        );
    }

    #[test]
    fn throwing_keeps_the_slot() {
        let host = host();
        let there = stack(&host, "minecraft:stone", 1);
        assert_eq!(
            ghost_click(Some(&there), Click::Throw, None),
            Some(there.clone())
        );
    }

    #[test]
    fn a_quick_move_finds_the_first_empty_slot() {
        let host = host();
        let filled = stack(&host, "minecraft:stone", 1);
        let mut slots = vec![Some(filled.clone()); 3];
        slots.push(None);
        assert_eq!(first_empty(&slots), Some(3));
        slots.resize(SLOTS, None);
        assert_eq!(first_empty(&slots), Some(3));
        assert_eq!(first_empty(&vec![Some(filled); SLOTS]), None);
    }

    #[test]
    fn pages_hold_thirty_then_twenty_slots() {
        let pages = slot_positions();
        assert_eq!(pages.iter().filter(|p| **p == 0).count(), 30);
        assert_eq!(pages.iter().filter(|p| **p == 1).count(), 20);
    }

    #[test]
    fn the_first_page_positions_are_upstreams() {
        // Page 0's first positions, two rows each.
        assert_eq!(slot_position(0), [36.0, 34.0]);
        assert_eq!(slot_position(1), [36.0, 52.0]);
        assert_eq!(slot_position(2), [84.0, 34.0]);
        assert_eq!(slot_position(3), [84.0, 52.0]);
        // Page 1 starts at slot 30 with 48,34.
        assert_eq!(slot_position(30), [48.0, 34.0]);
        assert_eq!(slot_position(49), [191.0, 115.0]);
    }

    #[test]
    fn every_slot_has_a_distinct_position_on_its_page() {
        for page in 0..2 {
            let mut seen: Vec<[f32; 2]> = Vec::new();
            for index in (0..SLOTS).filter(|i| slot_positions()[*i] == page) {
                let pos = slot_position(index);
                assert!(!seen.contains(&pos), "slot {index} repeats a position");
                seen.push(pos);
            }
        }
    }

    #[test]
    fn click_modes_are_vanillas() {
        assert_eq!(Click::of(0), Some(Click::Pickup));
        assert_eq!(Click::of(1), Some(Click::QuickMove));
        assert_eq!(Click::of(2), Some(Click::Swap));
        assert_eq!(Click::of(3), Some(Click::Clone));
        assert_eq!(Click::of(4), Some(Click::Throw));
        assert_eq!(Click::of(5), Some(Click::QuickCraft));
        assert_eq!(Click::of(6), Some(Click::PickupAll));
        assert_eq!(Click::of(7), None);
    }
}
