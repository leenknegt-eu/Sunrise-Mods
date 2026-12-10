//! The bank terminal, ported from upstream's `content/bank/BankTerminalBlock`,
//! `BankMenu` and `BankScreen`.
//!
//! Right-clicking opens the account menu: six coin output slots that pay out
//! of the account, one coin input slot, and a card slot that switches the
//! viewed account to a bound card's. The sub-account list and the account's
//! trust list screens are not ported.

use crate::account::{AccountType, BankAccount};
use crate::bank;
use crate::coin::Coin;
use crate::items;
use mod_api::{
    BlockPart, ClientHost, DrawContext, Flow, Host, HostSide, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, MenuClickedEvent, MenuContainer,
    MenuPart, MenuReplace, MenuScreen, MenuScreenFrame, MenuScreenLayout, MenuScreenOpen,
    MenuSlotRulesEvent, ModMenuOpen, PlayerRef, Registrar, ScreenSlot, ServerHost, Text,
    UseItemOnEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;

pub const BLOCK: &str = "numismatics:bank_terminal";
pub const MENU: &str = "numismatics:bank_terminal";

/// Menu slots, in upstream's order: six coin outputs, the coin input, then
/// the card switch slot.
const COIN_OUTPUTS: usize = 6;
const COIN_INPUT: usize = 6;
const CARD_SLOT: usize = 7;
const MENU_SLOTS: usize = 8;

#[derive(Clone, Copy, Debug)]
struct View {
    window: i32,
    account: u128,
}

thread_local! {
    /// The open menu's viewed account, keyed by player UUID.
    static VIEWS: RefCell<HashMap<u128, View>> = RefCell::new(HashMap::new());
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    r.block_part(key, TerminalPart);
    r.menu_part(MENU, TerminalPart);
    let _ = r.register_menu_screen(MENU, std::sync::Arc::new(terminal_screen));
}

/// The account a held bound card names, else the player's own.
fn viewed_account(_host: &mut dyn ServerHost, player: PlayerRef, held: Option<&ItemStack>) -> u128 {
    if let Some(stack) = held
        && let Some(account) = items::card_account(stack)
        && bank::with(|bank| bank.get(account).is_some())
    {
        return account;
    }
    let uuid = player.uuid();
    bank::update(uuid, AccountType::Player, |_| ());
    uuid
}

struct TerminalPart;

#[mod_api::sunrise_part]
impl BlockPart for TerminalPart {
    /// `BankTerminalBlock.useItemOn`: open the held card's account, else the
    /// player's, when they are authorized.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = *event.click;
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(click.player)?;
        let account_id = viewed_account(host, player, click.stack);
        let authorized = bank::with(|bank| {
            bank.get(account_id)
                .is_some_and(|account| account.is_authorized(Some(click.player)))
        });
        if !authorized {
            return Some(InteractionResult::Fail);
        }
        open_menu(host, player, account_id);
        Some(InteractionResult::Success)
    }
}

pub(crate) fn open_menu(host: &mut dyn ServerHost, player: PlayerRef, account_id: u128) -> bool {
    let key = {
        let h: &dyn Host = &*host;
        h.menu_keys()
            .into_iter()
            .find(|m| m.id(h).is_some_and(|id| id.as_str() == MENU))
    };
    let Some(key) = key else {
        return false;
    };
    let mut request = ModMenuOpen::new(
        key,
        Text::translate("block.numismatics.bank_terminal", Vec::new()),
    );
    request.replace = MenuReplace::CloseFirst;
    request.data = vec![bank::with(|bank| bank.get(account_id).map_or(0, BankAccount::balance))];
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    let Some(window) = menu.container_id(&*host) else {
        return false;
    };
    VIEWS.with_borrow_mut(|views| {
        views.insert(player.uuid(), View { window, account: account_id });
    });
    let items = display_items(host, account_id);
    let _ = menu.set_items(host, items);
    true
}

/// The menu's slots: the account's balance broken into coins, an empty input
/// and an empty card switch slot.
fn display_items(host: &mut dyn ServerHost, account_id: u128) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; MENU_SLOTS];
    let balance = bank::with(|bank| bank.get(account_id).map_or(0, BankAccount::balance));
    for coin in Coin::ALL {
        let (count, _) = coin.convert(balance);
        if count <= 0 {
            continue;
        }
        let Some(key) = items::coin_item_key(coin) else { continue };
        let max = host.max_stack_size(key).unwrap_or(64);
        items[coin.ordinal()] = ItemStack::new(key, (count as u32).min(max));
    }
    items
}

fn balance_of(account_id: u128) -> i32 {
    bank::with(|bank| bank.get(account_id).map_or(0, BankAccount::balance))
}

fn refresh(host: &mut dyn ServerHost, menu: mod_api::MenuRef, account_id: u128) {
    let items = display_items(host, account_id);
    let _ = menu.set_items(host, items);
    let _ = menu.set_data_slot(host, 0, balance_of(account_id));
}

#[mod_api::sunrise_part]
impl MenuPart for TerminalPart {
    /// The coin slots move value between the account and the cursor; the
    /// card slot switches the viewed account.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        let Some(view) = VIEWS.with_borrow(|views| views.get(&event.uuid).copied()) else {
            return Flow::Continue;
        };
        if view.window != event.window {
            return Flow::Continue;
        }
        let Ok(slot) = usize::try_from(event.slot) else {
            return Flow::Continue;
        };
        let Some(player) = host.player(event.uuid) else {
            return Flow::Cancel;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return Flow::Cancel;
        };
        let carried = menu.carried(&*host).flatten();

        if slot < COIN_OUTPUTS {
            // A pick takes that coin out of the account; a quick move puts it
            // into the player's inventory.
            if event.mode != 0 && event.mode != 1 {
                return Flow::Cancel;
            }
            let coin = Coin::ALL[slot];
            let balance = balance_of(view.account);
            let (available, _) = coin.convert(balance);
            let max = items::coin_item_key(coin)
                .and_then(|key| host.max_stack_size(key))
                .unwrap_or(64) as i32;
            let take = available.min(if event.button == 1 { 1 } else { max });
            if take <= 0 {
                return Flow::Cancel;
            }
            // Hand the coins out first, then charge exactly what moved, so a
            // refused hand-out cannot lose money.
            let moved = if event.mode == 1 {
                give_inventory(host, event.uuid, coin, take)
            } else {
                give_cursor(host, menu, coin, take)
            };
            if moved > 0 {
                bank::with(|bank| {
                    if let Some(account) = bank.get_mut(view.account) {
                        let _ = account.deduct(coin.to_spurs(moved), false);
                    }
                });
            }
            refresh(host, menu, view.account);
            return Flow::Cancel;
        }

        if slot == COIN_INPUT {
            let Some(stack) = &carried else {
                return Flow::Cancel;
            };
            let Some(coin) = crate::items::coin_of(&*host, stack) else {
                return Flow::Cancel;
            };
            let count = stack.count() as i32;
            let moved = take_cursor(host, menu, stack, count);
            if moved > 0 {
                bank::with(|bank| {
                    if let Some(account) = bank.get_mut(view.account) {
                        account.deposit(coin.to_spurs(moved));
                    }
                });
            }
            refresh(host, menu, view.account);
            return Flow::Cancel;
        }

        if slot == CARD_SLOT {
            return Flow::Continue;
        }
        Flow::Continue
    }

    /// The sub-account button opens the account's sub-account list.
    fn menu_button(&self, event: &mut mod_api::MenuButtonEvent<'_>) {
        if event.context.id != crate::sub_account_list::OPEN_BUTTON {
            return;
        }
        let host = event.subject.host();
        let Some(view) = VIEWS.with_borrow(|views| views.get(&event.context.player).copied())
        else {
            return;
        };
        let Some(player) = host.player(event.context.player) else {
            return;
        };
        crate::sub_account_list::open(host, player, view.account, None);
    }

    /// Only bound bank cards go in the switch slot, one at a time.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.slot != CARD_SLOT || event.container != MenuContainer::Main {
            return;
        }
        event.may_place = items::card_account(event.stack).is_some()
            && event.stack.item().id(host).is_some_and(|id| id.ends_with("_card"));
        event.max_stack = 1;
    }

    /// A card put in the switch slot changes the viewed account.
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else {
            return;
        };
        if VIEWS.with_borrow(|views| views.contains_key(&player)) == false {
            return;
        }
        let card = event
            .context
            .slot(MenuContainer::Main, CARD_SLOT);
        let Some(account_id) = card.and_then(|stack| items::card_account(&stack)) else {
            return;
        };
        let authorized = bank::with(|bank| {
            bank.get(account_id)
                .is_some_and(|account| account.is_authorized(Some(player)))
        });
        if !authorized {
            return;
        }
        VIEWS.with_borrow_mut(|views| {
            if let Some(view) = views.get_mut(&player) {
                view.account = account_id;
            }
        });
        let Some(menu) = host
            .player(player)
            .and_then(|player| player.container_menu(&*host))
        else {
            return;
        };
        refresh(host, menu, account_id);
    }

    /// The menu closed: its slots are displays, and the card switch slot
    /// returns its card to the player as upstream clears it.
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut mod_api::MenuRemovedEvent<'_>) {
        let Some(_view) = VIEWS.with_borrow_mut(|views| views.remove(&event.uuid)) else {
            return;
        };
        if let Some(card) = event.owned_slots.get(CARD_SLOT).cloned().flatten()
            && let Some(player) = event.player
        {
            let _ = player.give_stack(host, card);
        }
    }
}

fn give_cursor(
    host: &mut dyn ServerHost,
    menu: mod_api::MenuRef,
    coin: Coin,
    count: i32,
) -> i32 {
    if count <= 0 {
        return 0;
    }
    let Some(key) = items::coin_item_key(coin) else {
        return 0;
    };
    let Some(stack) = ItemStack::new(key, count as u32) else {
        return 0;
    };
    let place = ItemPlace::PlayerCursor { menu };
    let mut moved = 0;
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        moved = place
            .insert(host, tx, &ItemResource::of(&stack), count as u32)
            .unwrap_or(0);
        Ok(())
    });
    moved as i32
}

fn take_cursor(
    host: &mut dyn ServerHost,
    menu: mod_api::MenuRef,
    stack: &ItemStack,
    count: i32,
) -> i32 {
    let take = count.min(stack.count() as i32).max(0) as u32;
    if take == 0 {
        return 0;
    }
    let cursor = ItemPlace::PlayerCursor { menu };
    let mut moved = 0;
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        moved = cursor
            .extract(host, tx, &ItemResource::of(stack), take)
            .unwrap_or(0);
        Ok(())
    });
    moved as i32
}

fn give_inventory(host: &mut dyn ServerHost, player: u128, coin: Coin, count: i32) -> i32 {
    let Some(key) = items::coin_item_key(coin) else {
        return 0;
    };
    let Some(stack) = ItemStack::new(key, count as u32) else {
        return 0;
    };
    let resource = ItemResource::of(&stack);
    let mut left = count as u32;
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        for slot in 0..36 {
            let place = ItemPlace::PlayerSlot { player, slot };
            left -= place.insert(host, tx, &resource, left).unwrap_or(0);
            if left == 0 {
                break;
            }
        }
        Ok(())
    });
    count - left as i32
}

fn terminal_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; MENU_SLOTS];
    // Upstream's BankMenu: coins at y = 71 from x = 13, input at 159, card at (8, 109).
    for index in 0..COIN_OUTPUTS {
        slots[index] = Some(ScreenSlot {
            position: [13.0 + index as f32 * 18.0, 71.0],
            no_item_icon: None,
            ..Default::default()
        });
    }
    slots[COIN_INPUT] = Some(ScreenSlot {
        position: [159.0, 71.0],
        no_item_icon: None,
        ..Default::default()
    });
    slots[CARD_SLOT] = Some(ScreenSlot {
        position: [8.0, 109.0],
        no_item_icon: Some("numismatics:item/card_outline".to_owned()),
        ..Default::default()
    });
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 236.0,
        slots,
        inventory_x: 40.0,
        inventory_y: 152.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    let mut screen = MenuScreen::new(layout).with_draw(
        |host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.fill([ox, oy, 176.0, 220.0], 0xFF_C6C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 168.0, 212.0], 0xFF_8B8B8B);
            for index in 0..COIN_OUTPUTS {
                draw.sprite(
                    "minecraft:container/slot",
                    [0.0, 0.0, 18.0, 18.0],
                    [ox + 12.0 + index as f32 * 18.0, oy + 70.0, 18.0, 18.0],
                    None,
                );
            }
            draw.sprite(
                "minecraft:container/slot",
                [0.0, 0.0, 18.0, 18.0],
                [ox + 158.0, oy + 70.0, 18.0, 18.0],
                None,
            );
            draw.sprite(
                "minecraft:container/slot",
                [0.0, 0.0, 18.0, 18.0],
                [ox + 7.0, oy + 108.0, 18.0, 18.0],
                None,
            );
            // The balance line, from data slot 0.
            let balance = frame.data.first().copied().unwrap_or(0);
            let (cogs, spurs) = Coin::Cog.convert(balance);
            let coin_name = host
                .translate(if cogs == 1 {
                    "item.numismatics.cog"
                } else {
                    "item.numismatics.cog.plural"
                })
                .unwrap_or_else(|| "cogs".to_owned());
            let template = host
                .translate("gui.numismatics.bank_terminal.balance")
                .unwrap_or_else(|| "Balance: %s %s, %s\u{a4}".to_owned());
            let mut parts = [
                crate::util::format_int(cogs),
                coin_name,
                spurs.to_string(),
            ]
            .into_iter();
            let mut line = template;
            for _ in 0..3 {
                if let Some(part) = parts.next() {
                    line = line.replacen("%s", &part, 1);
                }
            }
            draw.text(&line, [ox + 8.0, oy + 21.0], 0xFFFF_FFFF, false);
            // The sub-account list button.
            draw.fill([ox + 140.0, oy + 6.0, 12.0, 12.0], 0xFF55_8844);
            draw.text("S", [ox + 143.0, oy + 8.0], 0xFFFF_FFFF, false);
        },
    );
    screen = screen.with_click(|_host, frame, _right| {
        let [x, y] = frame.at;
        if (140.0..152.0).contains(&x) && (6.0..18.0).contains(&y) {
            return Some(crate::sub_account_list::OPEN_BUTTON);
        }
        None
    });
    Some(screen)
}
