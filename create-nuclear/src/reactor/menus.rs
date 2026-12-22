//! The reactor's menus and screens, ported from `ReactorBluePrintMenu`/
//! `ReactorBluePrintItemScreen` and `ReactorRodInputMenu`/`ReactorRodInputScreen`.
//!
//! The blueprint menu is a Create `GhostItemMenu`: its 57 pattern slots hold
//! copies that are never taken from the player, and closing it saves the grid
//! into the blueprint's `createnuclear:reactor_blue_print_data` component.
//! The rod input menu is an ordinary 1-slot menu over the input block.

use mod_api::{
    ClientHost, Compound, DrawContext, Hand, Host, HostTransaction, ItemPlace, ItemResource,
    ItemStack, MenuClickedEvent, MenuKey, MenuPart, MenuRemovedEvent, MenuReplace, MenuScreen,
    MenuScreenFrame, MenuScreenLayout, MenuScreenOpen, MenuSlotContext, MenuSlotRulesEvent,
    ModMenuOpen, PlayerRef, Registrar, ScreenSlot, ServerHost, Text,
};
use std::sync::Arc;

use crate::components::BlueprintComponent;
use crate::reactor::blueprint::{BlueprintData, PatternData, StackRef};
use crate::reactor::logic;

/// The blueprint menu (`CNMenus.REACTOR_BLUEPRINT_MENU`).
pub const BLUEPRINT_MENU: &str = "createnuclear:reactor_blueprint_menu";
/// The rod input menu (`CNMenus.SLOT_ITEM_STORAGE`).
pub const ROD_MENU: &str = "createnuclear:slot_item_menu";

/// Pattern slots of the blueprint grid.
pub const PATTERN_SLOTS: usize = logic::PATTERN_SLOTS;

/// `ReactorBluePrintMenu.POSITIONS`: each pattern slot's `[column, row]` in the
/// 9x9 blueprint grid, index-matched to [`logic::FORMATTED_PATTERN`].
pub const POSITIONS: [[i32; 2]; PATTERN_SLOTS] = [
    [3, 0],
    [4, 0],
    [5, 0],
    [2, 1],
    [3, 1],
    [4, 1],
    [5, 1],
    [6, 1],
    [1, 2],
    [2, 2],
    [3, 2],
    [4, 2],
    [5, 2],
    [6, 2],
    [7, 2],
    [0, 3],
    [1, 3],
    [2, 3],
    [3, 3],
    [4, 3],
    [5, 3],
    [6, 3],
    [7, 3],
    [8, 3],
    [0, 4],
    [1, 4],
    [2, 4],
    [3, 4],
    [4, 4],
    [5, 4],
    [6, 4],
    [7, 4],
    [8, 4],
    [0, 5],
    [1, 5],
    [2, 5],
    [3, 5],
    [4, 5],
    [5, 5],
    [6, 5],
    [7, 5],
    [8, 5],
    [1, 6],
    [2, 6],
    [3, 6],
    [4, 6],
    [5, 6],
    [6, 6],
    [7, 6],
    [2, 7],
    [3, 7],
    [4, 7],
    [5, 7],
    [6, 7],
    [3, 8],
    [4, 8],
    [5, 8],
];

/// The blueprint screen's pattern-slot origin and step.
const PATTERN_X: f32 = 8.0 + 23.0;
const PATTERN_Y: f32 = 45.0;
const SLOT_STEP: f32 = 18.0;
/// The blueprint screen's player inventory origin.
const PLAYER_X: f32 = 31.0;
const PLAYER_Y: f32 = 231.0;
/// `CNGuiTextures.CONFIGURED_PATTERN_GUI`'s size.
const PATTERN_GUI: [f32; 2] = [222.0, 194.0];
/// Vanilla's player inventory texture size.
const PLAYER_INVENTORY: [f32; 2] = [176.0, 90.0];
/// `CNGuiTextures.REACTOR_SLOT_INVENTOR`'s size.
const ROD_GUI: [f32; 2] = [97.0, 75.0];

/// Register both menus and their screens.
pub fn register(r: &mut dyn Registrar) {
    r.menu_part(BLUEPRINT_MENU, BlueprintMenuPart);
    let _ = r.register_menu_screen(BLUEPRINT_MENU, Arc::new(blueprint_screen));
    let _ = r.register_menu_screen(ROD_MENU, Arc::new(rod_screen));
}

/// A pattern slot's position in the blueprint screen, `31 + 18*column,
/// 45 + 18*row`, as upstream's `addPatternSlots`.
pub fn pattern_slot_position(index: usize) -> Option<[f32; 2]> {
    let [col, row] = *POSITIONS.get(index)?;
    Some([
        PATTERN_X + SLOT_STEP * col as f32,
        PATTERN_Y + SLOT_STEP * row as f32,
    ])
}

/// A player inventory slot's position: index `0..27` are the main rows,
/// `27..36` the hotbar (vanilla's `getPlayerInventoryYOffset`, hotbar 58 below).
pub fn player_slot_position(index: usize) -> Option<[f32; 2]> {
    if index >= 36 {
        return None;
    }
    let (col, row) = if index < 27 {
        (index % 9, index / 9)
    } else {
        (index - 27, 3)
    };
    let y = if row < 3 {
        PLAYER_Y + SLOT_STEP * row as f32
    } else {
        PLAYER_Y + 58.0
    };
    Some([PLAYER_X + SLOT_STEP * col as f32, y])
}

/// The menu key of `id` in the current registry.
fn menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys()
        .into_iter()
        .find(|menu| menu.id(host).is_some_and(|name| name.as_str() == id))
}

/// Open the blueprint menu from the blueprint item, seeding its grid from the
/// stack's saved pattern, as `ReactorBluePrintItem.use` opens it.
pub fn open_blueprint_menu(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    hand: Hand,
    stack: &ItemStack,
) -> bool {
    let Some(key) = menu_key(&*host, BLUEPRINT_MENU) else {
        return false;
    };
    let mut request = ModMenuOpen::new(key, Text::translate("reactor.item.gui.name", Vec::new()));
    request.opening_hand = Some(hand);
    request.replace = MenuReplace::CloseFirst;
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    seed_pattern(host, menu, stack);
    true
}

/// Fill the owned pattern slots with the rods saved on `stack`; empty slots
/// stay empty, as `initAndReadInventory` sets them.
fn seed_pattern(host: &mut dyn ServerHost, menu: mod_api::MenuRef, stack: &ItemStack) {
    let data = stack
        .get(&BlueprintComponent)
        .unwrap_or_else(BlueprintData::empty);
    let mut items = Vec::new();
    for (slot, entry) in data.stack_storage().iter().enumerate() {
        let Some(entry) = entry else { continue };
        let Ok(id) = mod_api::Identifier::parse(&entry.item) else {
            continue;
        };
        let Some(key) = host.item_key(&id) else {
            continue;
        };
        let Some(stack) = ItemStack::new(key, entry.count.clamp(1, 99)) else {
            continue;
        };
        if !is_rod_item(&stack, &*host) {
            continue;
        }
        items.push((slot, stack));
    }
    if items.is_empty() {
        return;
    }
    let _ = host.transaction(|host, tx| -> Result<(), mod_api::TransactionError<()>> {
        for (slot, stack) in items {
            let place = ItemPlace::MenuSlot { menu, slot };
            place
                .insert(host, tx, &ItemResource::of(&stack), stack.count())
                .map_err(|_| mod_api::TransactionError::Aborted(()))?;
        }
        Ok(())
    });
}

/// Whether `stack` is a fuel or cooler rod, as `TypeRodPredicate` decides it.
fn is_rod_item(stack: &ItemStack, host: &dyn Host) -> bool {
    let Some(id) = stack.item().id(host) else {
        return false;
    };
    let rod = logic::rod_for_item(id);
    logic::is_fuel(rod) || logic::is_cooled(rod)
}

/// The blueprint grid from the menu's final slot contents, as
/// `ReactorBluePrintMenu.saveData`: stacks with a count outside 1..=99 are
/// dropped, and rods are counted.
pub fn blueprint_from_slots(slots: &[Option<(&str, u32)>]) -> BlueprintData {
    let mut pattern = Vec::with_capacity(PATTERN_SLOTS);
    let mut count_cooled_rod = 0;
    let mut count_fuel_rod = 0;
    for slot in 0..PATTERN_SLOTS {
        let stack = slots.get(slot).copied().flatten();
        match stack {
            Some((item, count)) if (1..=99).contains(&count) => {
                let rod = logic::rod_for_item(item);
                if logic::is_cooled(rod) {
                    count_cooled_rod += 1;
                }
                if logic::is_fuel(rod) {
                    count_fuel_rod += 1;
                }
                pattern.push(PatternData {
                    slot: slot as i32,
                    stack: Some(StackRef::new(item, count)),
                });
            }
            _ => pattern.push(PatternData {
                slot: slot as i32,
                stack: None,
            }),
        }
    }
    BlueprintData {
        count_cooled_rod,
        count_fuel_rod,
        pattern,
    }
}

/// Replace an owned menu slot with `stack` (or empty it).
fn write_owned_slot(
    host: &mut dyn ServerHost,
    menu: mod_api::MenuRef,
    slot: usize,
    stack: Option<ItemStack>,
) {
    let place = ItemPlace::MenuSlot { menu, slot };
    let _ = host.transaction(|host, tx| -> Result<(), mod_api::TransactionError<()>> {
        let amount = place.amount(host);
        if amount > 0 {
            let old = place
                .resource(host)
                .ok_or(mod_api::TransactionError::Aborted(()))?;
            place
                .extract(host, tx, &old, amount)
                .map_err(|_| mod_api::TransactionError::Aborted(()))?;
        }
        if let Some(stack) = &stack {
            let count = stack.count();
            place
                .insert(host, tx, &ItemResource::of(stack), count)
                .map_err(|_| mod_api::TransactionError::Aborted(()))?;
        }
        Ok(())
    });
}

/// The blueprint menu's server behaviour.
pub struct BlueprintMenuPart;

#[mod_api::sunrise_part]
impl MenuPart for BlueprintMenuPart {
    /// `GhostItemMenu.clicked`: a pattern slot takes a copy of the cursor's
    /// item (one of it) and never the cursor itself; throwing does nothing;
    /// a creative middle click copies the slot to the cursor.
    fn menu_clicked(
        &self,
        host: &mut dyn ServerHost,
        event: &mut MenuClickedEvent<'_>,
    ) -> mod_api::Flow {
        if event.slot < 0 || event.slot as usize >= PATTERN_SLOTS {
            return mod_api::Flow::Continue;
        }
        let slot = event.slot as usize;
        let Some(player) = host.player(event.uuid) else {
            return mod_api::Flow::Continue;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return mod_api::Flow::Continue;
        };

        // ClickType: THROW (4) is ignored.
        if event.mode == 4 {
            return mod_api::Flow::Cancel;
        }
        // QUICK_CRAFT (5) and PICKUP_ALL (6) keep the engine's handling:
        // `canDragTo`/`canTakeItemForPickAll` refuse the ghost slots through
        // the slot rules below, as upstream's overrides do.
        if event.mode == 5 || event.mode == 6 {
            return mod_api::Flow::Continue;
        }
        // CLONE (3): in creative with an empty cursor, the slot goes to the
        // cursor at its maximum stack size.
        if event.mode == 3 {
            let cursor_empty = ItemPlace::PlayerCursor { menu }.amount(&mut *host) == 0;
            let creative = player.game_mode(&*host) == Some(mod_api::GameMode::Creative);
            if creative
                && cursor_empty
                && let Some(Some(stack)) = menu.slot(&*host, slot)
            {
                let max = host.max_stack_size(stack.item()).unwrap_or(64);
                let mut stack = stack;
                let _ = stack.set_count(max);
                let place = ItemPlace::PlayerCursor { menu };
                let _ = host
                    .transaction(|host, tx| place.insert(host, tx, &ItemResource::of(&stack), max));
            }
            return mod_api::Flow::Cancel;
        }

        // PICKUP, QUICK_MOVE and SWAP: one copy of the cursor's item.
        let held = ItemPlace::PlayerCursor { menu }
            .with_stack(&mut *host, |view| view.project())
            .flatten();
        let insert = held.map(|mut stack| {
            let _ = stack.set_count(1);
            stack
        });
        write_owned_slot(host, menu, slot, insert);
        mod_api::Flow::Cancel
    }

    /// `GhostItemMenu.canDragTo`/`canTakeItemForPickAll`: the ghost slots take
    /// no drags or double-click gathers; the clicks above fill them.
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        let owned = matches!(event.container, mod_api::MenuContainer::Main);
        if owned {
            event.may_place = false;
            event.may_pickup = false;
        }
    }

    /// `ReactorBluePrintMenu.stillValid`: the blueprint must stay the hand's
    /// item; the opening item's match ignores count.
    fn menu_still_valid(
        &self,
        _context: &dyn mod_api::LoopContext,
        event: &mut mod_api::MenuStillValidEvent<'_>,
    ) {
        if let Some(opening) = event.opening_item
            && !opening.stack_matches
        {
            event.valid = false;
        }
    }

    /// `GhostItemMenu`'s inventory teardown: save the grid into the hand's
    /// blueprint. The player's stacks were never taken, so nothing is returned.
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let (Some(player), Some(hand)) = (event.player, event.opening_hand) else {
            return;
        };
        let mut slots: Vec<Option<(&str, u32)>> = Vec::with_capacity(PATTERN_SLOTS);
        for entry in event.owned_slots.iter().take(PATTERN_SLOTS) {
            match entry {
                Some(stack) => {
                    let id = stack.item().id(&*host);
                    slots.push(id.map(|id| (id, stack.count())));
                }
                None => slots.push(None),
            }
        }
        let data = blueprint_from_slots(&slots);
        let place = ItemPlace::PlayerHand {
            player: player.uuid(),
            hand,
        };
        // The hand may have changed since the menu opened; never write the
        // component onto another item.
        let still_blueprint = place
            .with_stack(host, |view| view.item())
            .is_some_and(crate::reactor::blocks::is_blueprint_item);
        if !still_blueprint {
            return;
        }
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            place
                .edit(host, tx, |editor| {
                    let _ = editor.set(&BlueprintComponent, data.clone());
                })
                .map_err(|_| ())?;
            Ok(())
        });
    }
}

/// The blueprint screen: 222x284, the jar's pattern background at (23, 19),
/// the 57 pattern slots at upstream's grid, and the player inventory below.
fn blueprint_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; PATTERN_SLOTS];
    for (index, slot) in slots.iter_mut().enumerate() {
        *slot = pattern_slot_position(index).map(|position| ScreenSlot {
            position,
            ..Default::default()
        });
    }
    let layout = MenuScreenLayout {
        width: PATTERN_GUI[0],
        height: PATTERN_GUI[1] + PLAYER_INVENTORY[1],
        slots,
        inventory_x: PLAYER_X,
        inventory_y: PLAYER_Y,
        title_label: Some([26.0, 26.0]),
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(
        |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            // `renderBg`: the configured-pattern background, then the slots.
            draw.sprite(
                "createnuclear:gui/configured-pattern-gui",
                [0.0, 0.0, PATTERN_GUI[0], PATTERN_GUI[1]],
                [ox + 23.0, oy + 19.0, PATTERN_GUI[0], PATTERN_GUI[1]],
                None,
            );
            for index in 0..PATTERN_SLOTS {
                let Some([x, y]) = pattern_slot_position(index) else {
                    continue;
                };
                draw.sprite(
                    "minecraft:container/slot",
                    [0.0, 0.0, 18.0, 18.0],
                    [ox + x - 1.0, oy + y - 1.0, 18.0, 18.0],
                    None,
                );
            }
            // The player inventory's slots, with vanilla's texture frames.
            draw_player_slot_frames(draw, ox, oy, PLAYER_X, PLAYER_Y);
        },
    ))
}

/// Draw a slot frame for each of the 36 player inventory slots at
/// `[x, y]` for the first main row (hotbar 58 below).
fn draw_player_slot_frames(draw: &mut dyn DrawContext, ox: f32, oy: f32, x: f32, y: f32) {
    for index in 0..36 {
        let (col, row) = if index < 27 {
            (index % 9, index / 9)
        } else {
            (index - 27, 3)
        };
        let dy = if row < 3 { row as f32 * 18.0 } else { 58.0 };
        let at = [ox + x + col as f32 * 18.0 - 1.0, oy + y + dy - 1.0];
        draw.sprite(
            "minecraft:container/slot",
            [0.0, 0.0, 18.0, 18.0],
            [at[0], at[1], 18.0, 18.0],
            None,
        );
    }
}

/// The rod input screen: the jar's 97x75 storage-slot background with its one
/// machine slot at (42, 29), and the player inventory around it.
fn rod_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; 1];
    slots[0] = Some(ScreenSlot {
        position: [42.0, 29.0],
        ..Default::default()
    });
    let layout = MenuScreenLayout {
        width: ROD_GUI[0],
        height: ROD_GUI[1] + 4.0 + PLAYER_INVENTORY[1],
        slots,
        // `getLeftOfCentered(PLAYER_INVENTORY.getWidth())` relative to the
        // 97-wide window: (97 - 176) / 2 + 8 = -31.5, rounded to -31.
        inventory_x: -31.0,
        inventory_y: ROD_GUI[1] + 4.0 + 18.0,
        title_label: Some([8.0, 6.0]),
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(
        |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.sprite(
                "createnuclear:gui/storage-slot",
                [0.0, 0.0, ROD_GUI[0], ROD_GUI[1]],
                [ox, oy, ROD_GUI[0], ROD_GUI[1]],
                None,
            );
            draw.sprite(
                "minecraft:container/slot",
                [0.0, 0.0, 18.0, 18.0],
                [ox + 41.0, oy + 28.0, 18.0, 18.0],
                None,
            );
            draw_player_slot_frames(draw, ox, oy, -31.0, ROD_GUI[1] + 4.0 + 18.0);
        },
    ))
}

/// The blueprint's 57 slots as the menu's backing, for tests.
pub fn blueprint_menu_slots(data: &BlueprintData) -> Vec<Option<StackRef>> {
    data.stack_storage()
}

/// A menu slot context read, for the parts that need the live slots.
pub fn read_context_slot(context: &MenuSlotContext<'_>, slot: usize) -> Option<ItemStack> {
    context.slot(mod_api::MenuContainer::Main, slot)
}

/// A player's UUID from the menu event.
pub fn event_player(event: &MenuRemovedEvent<'_>) -> u128 {
    event.uuid
}

/// An empty compound for menu data payloads.
pub fn empty_data() -> Compound {
    Compound::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_positions_are_the_57_grid_cells_in_order() {
        assert_eq!(POSITIONS.len(), PATTERN_SLOTS);
        let mut seen = std::collections::BTreeSet::new();
        for [col, row] in POSITIONS {
            assert!((0..9).contains(&col) && (0..9).contains(&row));
            assert!(seen.insert((col, row)), "duplicate cell");
        }
        assert_eq!(seen.len(), PATTERN_SLOTS);
        // The grid is the diamond: row 0 has 3 cells, row 4 has 9.
        assert_eq!(POSITIONS.iter().filter(|p| p[1] == 0).count(), 3);
        assert_eq!(POSITIONS.iter().filter(|p| p[1] == 4).count(), 9);
        // And it matches FORMATTED_PATTERN: slot i sits where that grid has i.
        for (slot, [col, row]) in POSITIONS.iter().enumerate() {
            assert_eq!(
                logic::FORMATTED_PATTERN[*row as usize][*col as usize],
                slot as i32
            );
        }
    }

    #[test]
    fn pattern_slots_are_laid_out_by_column_and_row() {
        assert_eq!(pattern_slot_position(0), Some([31.0 + 3.0 * 18.0, 45.0]));
        assert_eq!(pattern_slot_position(15), Some([31.0, 45.0 + 3.0 * 18.0]));
        assert_eq!(
            pattern_slot_position(56),
            Some([31.0 + 5.0 * 18.0, 45.0 + 8.0 * 18.0])
        );
        assert_eq!(pattern_slot_position(57), None);
    }

    #[test]
    fn player_slots_follow_the_vanilla_inventory() {
        assert_eq!(player_slot_position(0), Some([31.0, 231.0]));
        assert_eq!(player_slot_position(8), Some([31.0 + 8.0 * 18.0, 231.0]));
        assert_eq!(player_slot_position(9), Some([31.0, 249.0]));
        assert_eq!(player_slot_position(27), Some([31.0, 289.0]));
        assert_eq!(player_slot_position(35), Some([31.0 + 8.0 * 18.0, 289.0]));
        assert_eq!(player_slot_position(36), None);
    }

    #[test]
    fn saving_counts_rods_and_keeps_valid_stacks() {
        let slots = vec![
            Some((logic::URANIUM_ROD.item, 3)),
            Some((logic::GRAPHITE_ROD.item, 1)),
            Some(("minecraft:dirt", 5)),
            Some((logic::THORIUM_ROD.item, 0)),
            Some((logic::THORIUM_ROD.item, 100)),
            None,
        ];
        let data = blueprint_from_slots(&slots);
        assert_eq!(data.pattern.len(), PATTERN_SLOTS);
        assert_eq!(data.count_fuel_rod, 1);
        assert_eq!(data.count_cooled_rod, 1);
        // The dirt stays in the pattern (patternAll normalizes it later).
        assert_eq!(
            data.pattern[2].stack,
            Some(StackRef::new("minecraft:dirt", 5))
        );
        // Counts outside 1..=99 are dropped.
        assert_eq!(data.pattern[3].stack, None);
        assert_eq!(data.pattern[4].stack, None);
        assert_eq!(data.pattern[5].stack, None);
        // Slot indices are positional.
        assert_eq!(data.pattern[0].slot, 0);
        assert_eq!(data.pattern[56].slot, 56);
        assert_eq!(data.pattern[56].stack, None);
    }

    #[test]
    fn an_empty_grid_saves_no_rods() {
        let slots = vec![None; PATTERN_SLOTS];
        let data = blueprint_from_slots(&slots);
        assert!(!data.has_rods());
        assert_eq!(data.read_item_counts().len(), 0);
    }

    #[test]
    fn the_saved_grid_reads_back_as_the_menu_seeds_it() {
        let data = BlueprintData {
            count_cooled_rod: 1,
            count_fuel_rod: 1,
            pattern: {
                let mut pattern: Vec<PatternData> = (0..PATTERN_SLOTS)
                    .map(|slot| PatternData {
                        slot: slot as i32,
                        stack: None,
                    })
                    .collect();
                pattern[0].stack = Some(StackRef::new(logic::URANIUM_ROD.item, 8));
                pattern[10].stack = Some(StackRef::new(logic::GRAPHITE_ROD.item, 1));
                pattern
            },
        };
        let storage = blueprint_menu_slots(&data);
        assert_eq!(storage[0], Some(StackRef::new(logic::URANIUM_ROD.item, 8)));
        assert_eq!(
            storage[10],
            Some(StackRef::new(logic::GRAPHITE_ROD.item, 1))
        );
        assert_eq!(storage[1], None);
    }
}

// ---------------------------------------------------------------------------
// The blueprint item's tooltip and chat link (ReactorBluePrintItem)
// ---------------------------------------------------------------------------

/// The wiki page the shift-right-click link opens, as upstream's click event.
pub const WIKI_URL: &str = "https://wiki.createnuclear.net/wiki/block&items/reactor_blueprint_item";

/// `ReactorBluePrintItem.appendHoverText`: two hint lines on the blueprint.
pub fn blueprint_tooltip(host: &dyn ClientHost, event: &mut mod_api::ItemTooltipEvent<'_>) {
    if event.stack.item().id(host) != Some("createnuclear:reactor_blueprint_item") {
        return;
    }
    let mut gray = mod_api::text::TextStyle::default();
    gray.color = Some("gray".into());
    let mut dark = mod_api::text::TextStyle::default();
    dark.color = Some("dark_gray".into());
    let _ = event.lines.push(
        Text::translate("item.createnuclear.reactor_blueprint.tooltip", Vec::new())
            .with_style(gray),
        u32::MAX,
    );
    let hint = Text::translate(
        "item.createnuclear.reactor_blueprint.tooltip_hint",
        vec![
            Text::new(mod_api::text::TextContent::Keybind("key.sneak".into())),
            Text::new(mod_api::text::TextContent::Keybind("key.use".into())),
        ],
    )
    .with_style(dark);
    let _ = event.lines.push(hint, u32::MAX);
}

/// `ReactorBluePrintItem.use` with Shift held: a clickable wiki link in chat,
/// green then an aqua underlined link that opens [`WIKI_URL`].
pub fn blueprint_chat_link() -> Text {
    let mut link_style = mod_api::text::TextStyle::default();
    link_style.color = Some("aqua".into());
    link_style.underlined = Some(true);
    link_style.click = Some(mod_api::text::TextClick::OpenUrl(WIKI_URL.into()));
    let mut green = mod_api::text::TextStyle::default();
    green.color = Some("green".into());
    Text::translate("item.createnuclear.reactor_blueprint.chat_info", Vec::new())
        .with_style(green)
        .append(Text::literal(" "))
        .append(
            Text::translate("item.createnuclear.reactor_blueprint.wiki_link", Vec::new())
                .with_style(link_style),
        )
}

#[cfg(test)]
mod link_tests {
    use super::*;

    #[test]
    fn the_chat_link_opens_the_wiki() {
        let text = blueprint_chat_link();
        let json = format!("{text:?}");
        assert!(json.contains("open_url") || json.contains("OpenUrl"));
        assert!(json.contains("wiki.createnuclear.net"));
    }
}
