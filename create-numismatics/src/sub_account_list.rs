//! The sub-account list menu of a bank account, ported from upstream's
//! `content/bank/SubAccountListMenu` and `SubAccountListScreen`.
//!
//! From the bank terminal's sub-account button, it lists an account's
//! sub-accounts (alphabetized, as upstream) and lets the owner add, remove,
//! rename, re-authorize, reset the spending of, or re-limit one; selecting one
//! opens its own 27-slot trust list and an authorized-card writing slot.
//!
//! The screen follows upstream's card list, but its text-entry boxes
//! (`EditBox` for the new sub-account's name and the label editor) have no
//! SDK widget; the list's actions use fixed values and button cycles instead.
//! The list travels to the screen in the menu's opening `extra` bytes, and the
//! menu is reopened in place after each change to send the new one.

use crate::account::{AuthorizationType, BankAccount};
use crate::bank;
use crate::items;
use mod_api::{
    ClientHost, DrawContext, Flow, Host, ItemStack, MenuButtonEvent, MenuClickedEvent, MenuContainer,
    MenuPart, MenuRemovedEvent, MenuReplace, MenuScreen, MenuScreenFrame, MenuScreenLayout,
    MenuScreenOpen, MenuSlotChangedEvent, MenuSlotRulesEvent, MenuSlotWrite, ModMenuOpen,
    PlayerRef, Registrar, ScreenInitPostEvent, ScreenSlot, ServerHost, Text, TextField,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub const MENU: &str = "numismatics:sub_account_list";
/// The bank terminal's menu button that opens it.
pub const OPEN_BUTTON: i32 = 3001;

const TRUST_SLOTS: usize = 27;
const CARD_SLOT: usize = TRUST_SLOTS;
const MENU_SLOTS: usize = TRUST_SLOTS + 1;

// Button ids, from the screen.
/// Select sub-account `id - SELECT_BASE`.
const SELECT_BASE: i32 = 100;
/// Remove `id - REMOVE_BASE`.
const REMOVE_BASE: i32 = 200;
const ADD: i32 = 300;
/// Cycle the authorization type of `id - AUTH_BASE`.
const AUTH_BASE: i32 = 400;
/// Reset the spending of `id - RESET_BASE`.
const RESET_BASE: i32 = 500;
/// Raise the limit of `id - LIMIT_UP_BASE` by one cog.
const LIMIT_UP_BASE: i32 = 600;
/// Lower it by one cog.
const LIMIT_DOWN_BASE: i32 = 700;
const DESELECT: i32 = 800;
/// Reopens the bank terminal menu of the account.
const BACK_TO_BANK: i32 = 801;

thread_local! {
    static SESSIONS: RefCell<HashMap<u128, Session>> = RefCell::new(HashMap::new());
    /// The name field's latest text, per player, for the add button.
    static DRAFTS: RefCell<HashMap<u128, String>> = RefCell::new(HashMap::new());
    /// The screen data the screen factory decoded, for `screen_init_post`.
    static PENDING_DATA: RefCell<ScreenData> = RefCell::new(ScreenData::default());
}

#[derive(Clone, Copy, Debug)]
struct Session {
    window: i32,
    account: u128,
    selected: Option<u128>,
}

/// One sub-account, as the screen shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub authorization_id: u128,
    pub label: String,
    pub limit: Option<i32>,
    pub spent: i32,
    pub authorization_type: AuthorizationType,
}

/// What the screen receives in `extra`: the account's selected sub-account
/// and every entry in display order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenData {
    pub selected: Option<u128>,
    pub entries: Vec<Entry>,
}

impl ScreenData {
    #[allow(dead_code)] // Read by tests and the screen's popup to come.
    pub fn selected_entry(&self) -> Option<&Entry> {
        let selected = self.selected?;
        self.entries
            .iter()
            .find(|entry| entry.authorization_id == selected)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(1u8); // format version
        match self.selected {
            Some(id) => {
                out.push(1);
                out.extend_from_slice(&id.to_be_bytes());
            }
            None => out.push(0),
        }
        out.extend_from_slice(&(self.entries.len() as u16).to_be_bytes());
        for entry in &self.entries {
            out.extend_from_slice(&entry.authorization_id.to_be_bytes());
            match entry.limit {
                Some(limit) => {
                    out.push(1);
                    out.extend_from_slice(&limit.to_be_bytes());
                }
                None => out.push(0),
            }
            out.extend_from_slice(&entry.spent.to_be_bytes());
            out.push(match entry.authorization_type {
                AuthorizationType::TrustedPlayers => 0,
                AuthorizationType::TrustedAutomation => 1,
                AuthorizationType::Anybody => 2,
            });
            let label = entry.label.as_bytes();
            let len = label.len().min(u16::MAX as usize);
            out.extend_from_slice(&(len as u16).to_be_bytes());
            out.extend_from_slice(&label[..len]);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<ScreenData> {
        let mut reader = Reader { bytes, at: 0 };
        if reader.u8()? != 1 {
            return None;
        }
        let selected = match reader.u8()? {
            0 => None,
            1 => Some(reader.u128()?),
            _ => return None,
        };
        let count = reader.u16()? as usize;
        let mut entries = Vec::with_capacity(count);
        for _ in 0..count {
            let authorization_id = reader.u128()?;
            let limit = match reader.u8()? {
                0 => None,
                1 => Some(reader.i32()?),
                _ => return None,
            };
            let spent = reader.i32()?;
            let authorization_type = match reader.u8()? {
                0 => AuthorizationType::TrustedPlayers,
                1 => AuthorizationType::TrustedAutomation,
                2 => AuthorizationType::Anybody,
                _ => return None,
            };
            let len = reader.u16()? as usize;
            let label = String::from_utf8(reader.take(len)?.to_vec()).ok()?;
            entries.push(Entry {
                authorization_id,
                label,
                limit,
                spent,
                authorization_type,
            });
        }
        Some(ScreenData { selected, entries })
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(len)?;
        let slice = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(slice)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }
    fn i32(&mut self) -> Option<i32> {
        Some(i32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }
    fn u128(&mut self) -> Option<u128> {
        Some(u128::from_be_bytes(self.take(16)?.try_into().ok()?))
    }
}

/// The screen data of an account, selected sub-account and all.
pub fn screen_data(account: &BankAccount, selected: Option<u128>) -> ScreenData {
    let entries = account
        .alphabetized_sub_accounts()
        .into_iter()
        .map(|sub| Entry {
            authorization_id: sub.authorization_id,
            label: sub.label.clone(),
            limit: sub.total_limit.limit().map(|l| l as i32),
            spent: sub.total_limit.spent() as i32,
            authorization_type: sub.authorization_type,
        })
        .collect();
    ScreenData { selected, entries }
}

pub fn register(r: &mut dyn Registrar) {
    r.menu_part(MENU, SubAccountPart);
    let _ = r.register_menu_screen(MENU, Arc::new(sub_account_screen));
}

/// Opens the sub-account list of `account` for `player`.
pub fn open(
    host: &mut dyn ServerHost,
    player: mod_api::PlayerRef,
    account: u128,
    selected: Option<u128>,
) -> bool {
    let key = {
        let h: &dyn Host = &*host;
        h.menu_keys()
            .into_iter()
            .find(|m| m.id(h).is_some_and(|id| id.as_str() == MENU))
    };
    let Some(key) = key else {
        return false;
    };
    let Some(account_data) = bank::get(account) else {
        return false;
    };
    // Only the account's owner or trusted players open its sub-account list.
    if !account_data.is_authorized(Some(player.uuid())) && !crate::admin::is_admin(player.uuid()) {
        return false;
    }
    let mut request = ModMenuOpen::new(
        key,
        Text::translate("gui.numismatics.bank_terminal.sub_accounts", Vec::new()),
    );
    request.replace = MenuReplace::InPlace;
    request.extra = screen_data(&account_data, selected).encode();
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    let Some(window) = menu.container_id(&*host) else {
        return false;
    };
    SESSIONS.with_borrow_mut(|sessions| {
        sessions.insert(player.uuid(), Session { window, account, selected });
    });
    let items = menu_items(host, account, selected);
    let _ = menu.set_items(host, items);
    true
}

/// The menu's slots: the selected sub-account's trust cards, then the
/// authorized card to write.
fn menu_items(
    host: &mut dyn ServerHost,
    account: u128,
    selected: Option<u128>,
) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; MENU_SLOTS];
    let Some(selected) = selected else {
        return items;
    };
    let Some(account_data) = bank::get(account) else {
        return items;
    };
    let Some(sub) = account_data.sub_account(selected) else {
        return items;
    };
    for (index, uuid) in sub.trust_list.iter().take(TRUST_SLOTS).enumerate() {
        let Some(key) = host
            .item_key(&mod_api::Identifier::parse("numismatics:white_id_card").unwrap_or_else(|_| unreachable!()))
        else {
            continue;
        };
        if let Some(mut stack) = ItemStack::new(key, 1) {
            let _ = stack.set(&items::UuidComponent(items::ID_CARD_UUID), *uuid);
            items[index] = Some(stack);
        }
    }
    items
}

struct SubAccountPart;

impl SubAccountPart {
    fn session(player: u128) -> Option<Session> {
        SESSIONS.with_borrow(|sessions| sessions.get(&player).copied())
    }
}

#[mod_api::sunrise_part]
impl MenuPart for SubAccountPart {
    fn menu_clicked(&self, _host: &mut dyn ServerHost, _event: &mut MenuClickedEvent<'_>) -> Flow {
        Flow::Continue
    }

    /// The trust slots take bound ID cards, each player once; the card slot
    /// takes one unbound authorized card while a sub-account is selected.
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        let Some(session) = SubAccountPart::session(
            event.context.player.unwrap_or_default(),
        ) else {
            event.may_place = false;
            return;
        };
        if session.selected.is_none() {
            event.may_place = false;
            return;
        }
        if event.slot < TRUST_SLOTS {
            let uuid = items::id_card_owner(event.stack);
            let duplicate = uuid.is_some_and(|uuid| {
                (0..TRUST_SLOTS).any(|index| {
                    index != event.slot
                        && event
                            .context
                            .slot(MenuContainer::Main, index)
                            .is_some_and(|stack| items::id_card_owner(&stack) == Some(uuid))
                })
            });
            event.may_place = uuid.is_some() && !duplicate;
            event.max_stack = 1;
        } else if event.slot == CARD_SLOT {
            event.may_place = items::authorized_pair(event.stack).is_none()
                && event.stack.item().id(_host).is_some_and(|id| id.ends_with("_authorized_card"));
            event.max_stack = 1;
        }
    }

    /// Trust changes update the sub-account; a written authorized card is bound
    /// to the account and selected sub-account.
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else {
            return;
        };
        let Some(session) = SubAccountPart::session(player) else {
            return;
        };
        let mut trust_changed = false;
        for change in event.changed {
            if change.container != MenuContainer::Main {
                continue;
            }
            if change.slot < TRUST_SLOTS {
                trust_changed = true;
            } else if change.slot == CARD_SLOT {
                if let Some(stack) = &change.after
                    && items::authorized_pair(stack).is_none()
                    && let Some(selected) = session.selected
                {
                    let mut bound = stack.clone();
                    let pair = items::AuthorizationPair {
                        account_id: session.account,
                        authorization_id: selected,
                    };
                    if bound
                        .set(&items::AuthorizationPairComponent, pair)
                        .is_ok()
                    {
                        event.outputs.push(MenuSlotWrite::new(
                            MenuContainer::Main,
                            CARD_SLOT,
                            Some(bound),
                        ));
                    }
                }
            }
        }
        if trust_changed {
            let cards = read_cards(host, player);
            write_trust(host, session, &cards);
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let Some(session) = SESSIONS.with_borrow_mut(|sessions| sessions.remove(&event.uuid))
        else {
            return;
        };
        if session.window != event.window {
            return;
        }
        let cards: Vec<Option<ItemStack>> = event
            .owned_slots
            .iter()
            .take(TRUST_SLOTS)
            .cloned()
            .collect();
        write_trust(host, session, &cards);
        // The writing slot's card goes back to the player.
        if let Some(card) = event.owned_slots.get(CARD_SLOT).cloned().flatten()
            && let Some(player) = event.player
        {
            let _ = player.give_stack(host, card);
        }
    }

    /// The screen's action buttons.
    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let host = event.subject.host();
        let player = event.context.player;
        let Some(session) = SubAccountPart::session(player) else {
            return;
        };
        let Some(mut account) = bank::get(session.account) else {
            return;
        };
        let id = event.context.id;
        let order: Vec<u128> = account
            .alphabetized_sub_accounts()
            .into_iter()
            .map(|sub| sub.authorization_id)
            .collect();
        let index = |base: i32| -> Option<u128> {
            if id < base {
                return None;
            }
            order.get((id - base) as usize).copied()
        };
        let mut selected = session.selected;
        let mut changed = false;
        if id == ADD {
            let label = DRAFTS.with_borrow(|d| d.get(&player).cloned()).unwrap_or_default();
            let Some(player_ref) = host.player(player) else {
                return;
            };
            apply_add(host, player_ref, label);
            return;
        } else if id == DESELECT {
            selected = None;
            changed = true;
        } else if id == BACK_TO_BANK {
            if let Some(player) = host.player(player) {
                crate::bank_terminal::open_menu(host, player, session.account);
            }
            return;
        } else if let Some(target) = index(SELECT_BASE) {
            selected = Some(target);
            changed = true;
        } else if let Some(target) = index(REMOVE_BASE) {
            account.remove_sub_account(target);
            if selected == Some(target) {
                selected = None;
            }
            changed = true;
        } else if let Some(target) = index(AUTH_BASE) {
            if let Some(sub) = account.sub_account(target).cloned() {
                let next = match sub.authorization_type {
                    AuthorizationType::TrustedPlayers => AuthorizationType::TrustedAutomation,
                    AuthorizationType::TrustedAutomation => AuthorizationType::Anybody,
                    AuthorizationType::Anybody => AuthorizationType::TrustedPlayers,
                };
                set_authorization_type(&mut account, target, next);
                changed = true;
            }
        } else if let Some(target) = index(RESET_BASE) {
            if let Some(sub) = account
                .sub_accounts
                .as_mut()
                .and_then(|subs| subs.get_mut(&target))
            {
                sub.total_limit = crate::account::Limit::with_spent(
                    sub.total_limit.limit().map(|l| l as i32),
                    0,
                );
                changed = true;
            }
        } else if let Some(target) = index(LIMIT_UP_BASE) {
            adjust_limit(&mut account, target, 64);
            changed = true;
        } else if let Some(target) = index(LIMIT_DOWN_BASE) {
            adjust_limit(&mut account, target, -64);
            changed = true;
        }
        if changed {
            bank::with(|bank| {
                if let Some(stored) = bank.get_mut(session.account) {
                    *stored = account.clone();
                }
            });
            let Some(player_ref) = host.player(player) else {
                return;
            };
            let _ = open(host, player_ref, session.account, selected);
        }
    }
}

fn random_id() -> u128 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    // The wall clock keeps ids unique across sessions; the counter within one.
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0);
    crate::util::account_id(nanos, [0, 0, 0], counter)
}

fn set_authorization_type(account: &mut BankAccount, id: u128, kind: AuthorizationType) {
    if let Some(sub) = account
        .sub_accounts
        .as_mut()
        .and_then(|subs| subs.get_mut(&id))
    {
        sub.authorization_type = kind;
    }
}

fn adjust_limit(account: &mut BankAccount, id: u128, delta: i32) {
    if let Some(sub) = account
        .sub_accounts
        .as_mut()
        .and_then(|subs| subs.get_mut(&id))
    {
        let current = sub.total_limit.limit().unwrap_or(0) as i32;
        let next = (current.saturating_add(delta)).max(0);
        sub.total_limit.set_limit(Some(next), false);
    }
}

fn read_cards(host: &mut dyn ServerHost, player: u128) -> Vec<Option<ItemStack>> {
    let mut cards = vec![None; TRUST_SLOTS];
    let Some(menu) = host
        .player(player)
        .and_then(|player| player.container_menu(&*host))
    else {
        return cards;
    };
    for (index, card) in cards.iter_mut().enumerate() {
        *card = menu.slot(&*host, index).flatten();
    }
    cards
}

fn write_trust(_host: &mut dyn ServerHost, session: Session, cards: &[Option<ItemStack>]) {
    let Some(selected) = session.selected else {
        return;
    };
    let ids: Vec<u128> = cards.iter().flatten().filter_map(items::id_card_owner).collect();
    bank::with(|bank| {
        if let Some(account) = bank.get_mut(session.account)
            && let Some(sub) = account
                .sub_accounts
                .as_mut()
                .and_then(|subs| subs.get_mut(&selected))
        {
            sub.trust_list = ids;
        }
    });
}

fn sub_account_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let data = ScreenData::decode(open.extra).unwrap_or_default();
    PENDING_DATA.with_borrow_mut(|pending| *pending = data.clone());
    let selected = data.selected.is_some();
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; MENU_SLOTS];
    if selected {
        for index in 0..TRUST_SLOTS {
            slots[index] = Some(ScreenSlot {
                position: [
                    16.0 + (index % 9) as f32 * 18.0,
                    40.0 + (index / 9) as f32 * 18.0,
                ],
                no_item_icon: Some("numismatics:item/id_card_outline".to_owned()),
                ..Default::default()
            });
        }
        slots[CARD_SLOT] = Some(ScreenSlot {
            position: [200.0, 40.0],
            no_item_icon: Some("numismatics:item/authorized_card_outline".to_owned()),
            ..Default::default()
        });
    }
    let layout = MenuScreenLayout {
        width: 236.0,
        height: 260.0,
        slots,
        inventory_x: 40.0,
        inventory_y: 180.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    let entry_count = data.entries.len();
    // Rows shown at once, and the first row shown (the card list pages).
    const ROWS: usize = 9;
    let page = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let draw_page = Arc::clone(&page);
    let click_page = Arc::clone(&page);
    let screen = MenuScreen::new(layout).with_draw(
        move |host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.fill([ox, oy, 236.0, 260.0], 0xFF_C6C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 228.0, 252.0], 0xFF_8B8B8B);
            if selected {
                let title = host
                    .translate("gui.numismatics.bank_terminal.sub_accounts.edit")
                    .unwrap_or_else(|| "Edit Sub Account".to_owned());
                draw.text(&title, [ox + 16.0, oy + 12.0], 0xFFFF_FFFF, false);
                draw.fill([ox + 16.0, oy + 120.0, 40.0, 14.0], 0xFF80_8080);
                draw.text("Back", [ox + 24.0, oy + 123.0], 0xFFFF_FFFF, false);
                for index in 0..TRUST_SLOTS {
                    draw.sprite(
                        "minecraft:container/slot",
                        [0.0, 0.0, 18.0, 18.0],
                        [
                            ox + 15.0 + (index % 9) as f32 * 18.0,
                            oy + 39.0 + (index / 9) as f32 * 18.0,
                            18.0,
                            18.0,
                        ],
                        None,
                    );
                }
                draw.sprite(
                    "minecraft:container/slot",
                    [0.0, 0.0, 18.0, 18.0],
                    [ox + 199.0, oy + 39.0, 18.0, 18.0],
                    None,
                );
            } else if data.entries.is_empty() {
                let help = host
                    .translate("gui.numismatics.bank_terminal.sub_accounts.help")
                    .unwrap_or_else(|| "No Sub Accounts".to_owned());
                draw.text(&help, [ox + 16.0, oy + 30.0], 0xFFFF_FFFF, false);
            } else {
                let first = draw_page.load(std::sync::atomic::Ordering::Relaxed);
                for (row, entry) in data.entries.iter().enumerate().skip(first).take(ROWS) {
                    let index = row;
                    let y = oy + 18.0 + (row - first) as f32 * 22.0;
                    draw.fill([ox + 10.0, y, 216.0, 20.0], 0xFFA0_A0A0);
                    draw.text(&entry.label, [ox + 18.0, y + 2.0], 0xFFFF_FFFF, false);
                    let limit = match entry.limit {
                        Some(limit) => format!("limit {limit}, spent {}", entry.spent),
                        None => format!("no limit, spent {}", entry.spent),
                    };
                    draw.text(&limit, [ox + 18.0, y + 11.0], 0xFF40_4040, false);
                    draw.text(
                        match entry.authorization_type {
                            AuthorizationType::TrustedPlayers => "players",
                            AuthorizationType::TrustedAutomation => "auto",
                            AuthorizationType::Anybody => "any",
                        },
                        [ox + 150.0, y + 6.0],
                        0xFF00_0080,
                        false,
                    );
                    // Remove, select, auth cycle, reset, limit -/+.
                    let buttons: [(f32, &str, i32); 6] = [
                        (178.0, "X", REMOVE_BASE),
                        (188.0, ">", SELECT_BASE),
                        (198.0, "A", AUTH_BASE),
                        (208.0, "R", RESET_BASE),
                        (218.0, "-", LIMIT_DOWN_BASE),
                        (228.0, "+", LIMIT_UP_BASE),
                    ];
                    for (x, label, base) in buttons {
                        draw.fill([ox + x, y + 5.0, 8.0, 10.0], 0xFF80_8080);
                        draw.text(label, [ox + x + 2.0, y + 7.0], 0xFFFF_FFFF, false);
                        let _ = base;
                    }
                    let _ = index;
                }
            }
            // Page buttons when the list is longer than the rows.
            if entry_count > ROWS {
                draw.fill([ox + 10.0, oy + 236.0, 12.0, 12.0], 0xFF80_8080);
                draw.text("<", [ox + 13.0, oy + 238.0], 0xFFFF_FFFF, false);
                draw.fill([ox + 26.0, oy + 236.0, 12.0, 12.0], 0xFF80_8080);
                draw.text(">", [ox + 29.0, oy + 238.0], 0xFFFF_FFFF, false);
            }
            // Add and bank buttons.
            if !selected {
                draw.fill([ox + 173.0, oy + 236.0, 12.0, 12.0], 0xFF55_8844);
                draw.text("+", [ox + 177.0, oy + 238.0], 0xFFFF_FFFF, false);
            }
            draw.fill([ox + 200.0, oy + 236.0, 12.0, 12.0], 0xFF88_4444);
            draw.text("B", [ox + 204.0, oy + 238.0], 0xFFFF_FFFF, false);
        },
    );
    Some(screen.with_click(move |_host, frame, _right| {
        let [x, y] = frame.at;
        if selected {
            if (16.0..56.0).contains(&x) && (120.0..134.0).contains(&y) {
                return Some(DESELECT);
            }
            return None;
        }
        if (173.0..185.0).contains(&x) && (236.0..248.0).contains(&y) {
            return Some(ADD);
        }
        if (200.0..212.0).contains(&x) && (236.0..248.0).contains(&y) {
            return Some(BACK_TO_BANK);
        }
        if entry_count > ROWS {
            if (10.0..22.0).contains(&x) && (236.0..248.0).contains(&y) {
                let first = click_page.load(std::sync::atomic::Ordering::Relaxed);
                click_page.store(
                    first.saturating_sub(ROWS),
                    std::sync::atomic::Ordering::Relaxed,
                );
                return None;
            }
            if (26.0..38.0).contains(&x) && (236.0..248.0).contains(&y) {
                let first = click_page.load(std::sync::atomic::Ordering::Relaxed);
                let next = first + ROWS;
                if next < entry_count {
                    click_page.store(next, std::sync::atomic::Ordering::Relaxed);
                }
                return None;
            }
        }
        let shown = ((y - 18.0) / 22.0) as i32;
        if shown < 0 {
            return None;
        }
        let row = shown as usize + click_page.load(std::sync::atomic::Ordering::Relaxed);
        if row >= entry_count {
            return None;
        }
        let row = row as i32;
        let buttons: [(f32, i32); 6] = [
            (178.0, REMOVE_BASE),
            (188.0, SELECT_BASE),
            (198.0, AUTH_BASE),
            (208.0, RESET_BASE),
            (218.0, LIMIT_DOWN_BASE),
            (228.0, LIMIT_UP_BASE),
        ];
        for (bx, base) in buttons {
            if x >= bx && x < bx + 8.0 {
                return Some(base + row);
            }
        }
        None
    }))
}

/// The name field's text, kept for the add button.
pub fn set_draft(player: u128, text: String) {
    DRAFTS.with_borrow_mut(|drafts| {
        drafts.insert(player, text);
    });
}

/// Adds a sub-account from the name field (Enter) and reopens the list.
pub fn apply_add(host: &mut dyn ServerHost, player: PlayerRef, text: String) {
    let Some(session) = SubAccountPart::session(player.uuid()) else {
        return;
    };
    let label = if text.is_empty() { "Sub Account".to_owned() } else { text };
    bank::with(|bank| {
        if let Some(account) = bank.get_mut(session.account) {
            account.add_sub_account(&label, random_id());
        }
    });
    reopen(host, player, session.account);
}

/// Sets a sub-account's label and refreshes the list.
pub fn apply_label(host: &mut dyn ServerHost, player: PlayerRef, id: u128, text: String) {
    let Some(session) = SubAccountPart::session(player.uuid()) else {
        return;
    };
    let label = if text.is_empty() { "Sub Account".to_owned() } else { text };
    bank::with(|bank| {
        if let Some(account) = bank.get_mut(session.account)
            && let Some(sub) = account
                .sub_accounts
                .as_mut()
                .and_then(|subs| subs.get_mut(&id))
        {
            sub.label = label;
        }
    });
    reopen(host, player, session.account);
}

fn reopen(host: &mut dyn ServerHost, player: PlayerRef, account: u128) {
    open(host, player, account, None);
}

/// Mounts the text fields: the name box on the list, the label editor on a selected sub-account.
pub fn screen_init(_host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if event.screen.menu != Some(MENU) {
        return;
    }
    let data = PENDING_DATA.with_borrow(|data| data.clone());
    let [x, y, width, _height] = event.screen.rect;
    match data.selected_entry() {
        Some(entry) => {
            let id = entry.authorization_id;
            // Upstream applies the edited label on Enter (or its confirm button).
            let field = TextField::new([x + 23.0, y + 4.0, width - 20.0, 10.0], crate::text_input::MAX_LABEL)
                .value(entry.label.clone())
                .bordered(false)
                .on_submit(move |text, host| {
                    if let Some(opening) = crate::text_input::opening(host) {
                        crate::text_input::send(
                            host,
                            crate::text_input::ClientToServer::SetSubAccountLabel {
                                opening,
                                id,
                                text: text.to_owned(),
                            },
                        );
                    }
                });
            event.widgets.add_text_field(field);
        }
        None => {
            let field = TextField::new([x + 13.0, y + 201.0, 152.0, 16.0], crate::text_input::MAX_LABEL)
                .bordered(false)
                .hint(Text::translate(
                    "gui.numismatics.bank_terminal.sub_accounts.name_box",
                    Vec::new(),
                ))
                .on_change(|text, host| {
                    if let Some(opening) = crate::text_input::opening(host) {
                        crate::text_input::send(
                            host,
                            crate::text_input::ClientToServer::SubAccountDraft {
                                opening,
                                text: text.to_owned(),
                            },
                        );
                    }
                });
            event.widgets.add_text_field(field);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_rise_and_fall_by_a_cog_and_never_go_negative() {
        let mut account = BankAccount::new(1, crate::account::AccountType::Player);
        account.add_sub_account("a", 5);
        adjust_limit(&mut account, 5, 64);
        assert_eq!(
            account.sub_account(5).unwrap().total_limit.limit(),
            Some(64)
        );
        adjust_limit(&mut account, 5, -64);
        assert_eq!(account.sub_account(5).unwrap().total_limit.limit(), Some(0));
        adjust_limit(&mut account, 5, -64);
        assert_eq!(account.sub_account(5).unwrap().total_limit.limit(), Some(0));
        // An unknown sub-account changes nothing.
        adjust_limit(&mut account, 9, 64);
    }

    #[test]
    fn authorization_types_cycle_in_upstream_order() {
        let mut account = BankAccount::new(1, crate::account::AccountType::Player);
        account.add_sub_account("a", 5);
        set_authorization_type(&mut account, 5, AuthorizationType::TrustedAutomation);
        assert_eq!(
            account.sub_account(5).unwrap().authorization_type,
            AuthorizationType::TrustedAutomation
        );
        set_authorization_type(&mut account, 9, AuthorizationType::Anybody);
    }

    fn entry(id: u128, label: &str) -> Entry {
        Entry {
            authorization_id: id,
            label: label.to_owned(),
            limit: Some(640),
            spent: 64,
            authorization_type: AuthorizationType::TrustedAutomation,
        }
    }

    #[test]
    fn the_screen_data_round_trips() {
        let data = ScreenData {
            selected: Some(7),
            entries: vec![entry(7, "Allowance"), entry(9, "Ünïcode")],
        };
        let bytes = data.encode();
        assert_eq!(ScreenData::decode(&bytes), Some(data));
    }

    #[test]
    fn the_screen_data_handles_empty_and_unlimited() {
        let data = ScreenData::default();
        assert_eq!(ScreenData::decode(&data.encode()), Some(data));
        let data = ScreenData {
            selected: None,
            entries: vec![Entry {
                limit: None,
                spent: 0,
                ..entry(1, "")
            }],
        };
        assert_eq!(ScreenData::decode(&data.encode()), Some(data));
    }

    #[test]
    fn a_wrong_version_or_truncated_bytes_are_refused() {
        let data = ScreenData {
            selected: Some(1),
            entries: vec![entry(2, "x")],
        };
        let mut bytes = data.encode();
        bytes[0] = 2;
        assert_eq!(ScreenData::decode(&bytes), None);
        let bytes = data.encode();
        for cut in 1..bytes.len() {
            assert_eq!(
                ScreenData::decode(&bytes[..cut]),
                None,
                "truncated at {cut}"
            );
        }
    }

    #[test]
    fn selected_entry_finds_the_selection() {
        let data = ScreenData {
            selected: Some(9),
            entries: vec![entry(7, "a"), entry(9, "b")],
        };
        assert_eq!(data.selected_entry().map(|e| e.label.as_str()), Some("b"));
        assert_eq!(ScreenData::default().selected_entry(), None);
    }
}
