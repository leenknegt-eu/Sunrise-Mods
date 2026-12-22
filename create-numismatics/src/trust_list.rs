//! The standalone trust list menu, ported from upstream's
//! `content/backend/trust_list/TrustListMenu` and `TrustListScreen`.
//!
//! Every trusted machine holds a 27-slot list of bound ID cards; the menu's
//! slots are ID cards, and the list of trusted UUIDs is what the cards carry.
//! Opened from a machine's screen for its owner, it edits the machine's list
//! (and, for a bank account, the account's trust list too).

use crate::account;
use crate::bank;
use crate::items;
use mod_api::{
    ClientHost, Compound, DrawContext, Flow, Host, ItemStack, LevelRef,
    MenuClickedEvent, MenuPart, MenuRemovedEvent, MenuReplace, MenuScreen, MenuScreenFrame,
    MenuScreenLayout, MenuScreenOpen, MenuSlotChangedEvent, MenuSlotRulesEvent, ModMenuOpen,
    PlayerRef, Registrar, ScreenSlot, ServerHost, Tag, Text,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

pub const MENU: &str = "numismatics:trust_list";
/// The menu button the machines' screens send to open this menu.
pub const OPEN_BUTTON: i32 = 3000;
pub const TRUST_SLOTS: usize = 27;
/// Upstream's saved container key for the trust-list cards.
pub const TRUST_LIST_KEY: &str = "TrustListInv";

thread_local! {
    static SESSIONS: RefCell<HashMap<u128, Session>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy, Debug)]
struct Session {
    level: LevelRef,
    pos: [i32; 3],
    window: i32,
    account: Option<u128>,
}

pub fn register(r: &mut dyn Registrar) {
    let cards = items::DYE_COLORS.map(|color| {
        let id = format!("numismatics:{color}_id_card");
        let key = r.item_key(&id);
        (id, key)
    });
    let _ = ID_CARDS.set(cards.into());
    r.menu_part(MENU, TrustPart);
    let _ = r.register_menu_screen(MENU, Arc::new(trust_screen));
}

/// Opens the trust list of the block at `pos`. `account` is the bank account
/// whose list it also updates, if any.
pub fn open(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    account: Option<u128>,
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
    let mut request = ModMenuOpen::new(
        key,
        Text::translate("gui.numismatics.trust_list", Vec::new()),
    );
    request.pos = Some(pos);
    request.replace = MenuReplace::CloseFirst;
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    let Some(window) = menu.container_id(&*host) else {
        return false;
    };
    SESSIONS.with_borrow_mut(|sessions| {
        sessions.insert(player.uuid(), Session { level, pos, window, account });
    });
    let items = menu_items(host, level, pos);
    let _ = menu.set_items(host, items);
    true
}

/// The cards a machine's trust list holds, as menu slots.
fn menu_items(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<Option<ItemStack>> {
    let Some(be) = host.block_entity(level, pos) else {
        return vec![None; TRUST_SLOTS];
    };
    let Some(data) = be.data(&*host) else {
        return vec![None; TRUST_SLOTS];
    };
    let mut items = read_cards(&*host, &data);
    items.resize(TRUST_SLOTS, None);
    items
}

/// Reads the saved card container (upstream's `TrustListInv`) as stacks.
pub fn read_cards(host: &dyn Host, data: &Compound) -> Vec<Option<ItemStack>> {
    let Some(Tag::Compound(container)) = data.get(&TRUST_LIST_KEY.into()) else {
        return Vec::new();
    };
    let Some(Tag::List(entries)) = container.get(&"Items".into()) else {
        return Vec::new();
    };
    let mut cards: Vec<(usize, ItemStack)> = Vec::new();
    for entry in entries {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        let mut item = entry.clone();
        item.remove(&"Slot".into());
        let Some(stack) = ItemStack::from_nbt(host, &item) else {
            continue;
        };
        let slot = match entry.get(&"Slot".into()) {
            Some(Tag::Byte(slot)) => (*slot as u8) as usize,
            _ => continue,
        };
        cards.push((slot, stack));
    }
    let mut out: Vec<Option<ItemStack>> = Vec::new();
    for (slot, stack) in cards {
        if out.len() <= slot {
            out.resize(slot + 1, None);
        }
        out[slot] = Some(stack);
    }
    out
}

static ID_CARDS: std::sync::OnceLock<Vec<(String, mod_api::ItemKey)>> = std::sync::OnceLock::new();

/// A component as it was saved.
struct SavedComponent<'a>(&'a str);

impl mod_api::Component for SavedComponent<'_> {
    type Value = Tag;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<Tag> {
        Some(value.clone())
    }

    fn encode(&self, value: Tag) -> Tag {
        value
    }
}

/// The saved cards as stacks, for a removed block's drops, where no host reads items by id.
pub fn card_stacks(data: &Compound) -> Vec<ItemStack> {
    let known = ID_CARDS.get().map(Vec::as_slice).unwrap_or_default();
    cards_known(data, known)
}

fn cards_known(data: &Compound, known: &[(String, mod_api::ItemKey)]) -> Vec<ItemStack> {
    let Some(Tag::Compound(container)) = data.get(&TRUST_LIST_KEY.into()) else {
        return Vec::new();
    };
    let Some(Tag::List(entries)) = container.get(&"Items".into()) else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            let Tag::Compound(entry) = entry else {
                return None;
            };
            let Some(Tag::String(id)) = entry.get(&"id".into()) else {
                return None;
            };
            let id = id.to_string_lossy();
            let (_, key) = known.iter().find(|(card, _)| *card == id)?;
            let mut stack = ItemStack::new(*key, 1)?;
            if let Some(Tag::Compound(components)) = entry.get(&"components".into()) {
                for (id, value) in components {
                    let _ = stack.set(&SavedComponent(&id.to_string_lossy()), value.clone());
                }
            }
            Some(stack)
        })
        .collect()
}

/// The trusted UUIDs a machine's saved data holds: bound ID cards in its trust
/// list container.
pub fn trusted(data: &Compound) -> Vec<u128> {
    let mut ids = Vec::new();
    let Some(Tag::Compound(container)) = data.get(&TRUST_LIST_KEY.into()) else {
        return ids;
    };
    let Some(Tag::List(entries)) = container.get(&"Items".into()) else {
        return ids;
    };
    for entry in entries {
        let Tag::Compound(entry) = entry else {
            continue;
        };
        let uuid = entry
            .get(&"components".into())
            .and_then(|c| match c {
                Tag::Compound(c) => c.get(&"numismatics:id_card_uuid".into()),
                _ => None,
            })
            .and_then(account::tag_uuid);
        if let Some(uuid) = uuid {
            ids.push(uuid);
        }
    }
    ids
}

/// Whether `player` is on the trust list saved in `data`.
#[allow(dead_code)] // The machines read `trusted` into their saved data instead.
pub fn contains(data: &Compound, player: u128) -> bool {
    trusted(data).contains(&player)
}

/// Writes the menu's cards back to the block, and the account's list.
fn write_back(host: &mut dyn ServerHost, session: Session, cards: &[Option<ItemStack>]) {
    // Only the trust slots; a menu's later slots are not trust cards.
    let cards = &cards[..cards.len().min(TRUST_SLOTS)];
    let Some(be) = host.block_entity(session.level, session.pos) else {
        return;
    };
    let container = cards_container(host, cards);
    let _ = be.merge_data(
        host,
        Compound::from([(TRUST_LIST_KEY.into(), Tag::Compound(container))]),
    );
    let _ = be.set_changed(host);

    let Some(account_id) = session.account else {
        return;
    };
    let ids: Vec<u128> = cards
        .iter()
        .flatten()
        .filter_map(items::id_card_owner)
        .collect();
    bank::with(|bank| {
        if let Some(account) = bank.get_mut(account_id) {
            let owner = account.id;
            account.update_trust_list(|list| {
                list.clear();
                list.push(owner);
                list.extend(ids);
            });
        }
    });
}

/// The container compound upstream's `ContainerHelper.saveAllItems` writes.
fn cards_container(host: &dyn Host, cards: &[Option<ItemStack>]) -> Compound {
    let mut entries = Vec::new();
    for (slot, card) in cards.iter().enumerate() {
        let Some(card) = card else { continue };
        let Some(mut nbt) = card.to_nbt(host) else {
            continue;
        };
        nbt.insert("Slot".into(), Tag::Byte(slot as i8));
        entries.push(Tag::Compound(nbt));
    }
    let mut container = Compound::new();
    container.insert("Size".into(), Tag::Int(TRUST_SLOTS as i32));
    container.insert("Items".into(), Tag::List(entries));
    container
}

struct TrustPart;

#[mod_api::sunrise_part]
impl MenuPart for TrustPart {
    fn menu_clicked(&self, _host: &mut dyn ServerHost, _event: &mut MenuClickedEvent<'_>) -> Flow {
        Flow::Continue
    }

    /// Only bound ID cards, each trusted player once.
    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        let uuid = items::id_card_owner(event.stack);
        let duplicate = uuid.is_some_and(|uuid| {
            (0..TRUST_SLOTS).any(|index| {
                index != event.slot
                    && event
                        .context
                        .slot(mod_api::MenuContainer::Main, index)
                        .is_some_and(|stack| items::id_card_owner(&stack) == Some(uuid))
            })
        });
        event.may_place = uuid.is_some() && !duplicate;
        event.max_stack = 1;
    }

    /// Every card change is written straight back, so the list survives a
    /// crash and the machines see it at once.
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else {
            return;
        };
        let Some(session) = SESSIONS.with_borrow(|s| s.get(&player).copied()) else {
            return;
        };
        if !event
            .changed
            .iter()
            .any(|change| change.container == mod_api::MenuContainer::Main)
        {
            return;
        }
        let cards = read_menu_cards(host, player);
        write_back(host, session, &cards);
    }

    /// The menu closed: one last write of every slot.
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let Some(session) = SESSIONS.with_borrow_mut(|s| s.remove(&event.uuid)) else {
            return;
        };
        if session.window != event.window {
            return;
        }
        let cards: Vec<Option<ItemStack>> = event.owned_slots.to_vec();
        write_back(host, session, &cards);
    }
}

/// The open menu's cards.
fn read_menu_cards(host: &mut dyn ServerHost, player: u128) -> Vec<Option<ItemStack>> {
    let mut cards = Vec::with_capacity(TRUST_SLOTS);
    let Some(menu) = host
        .player(player)
        .and_then(|player| player.container_menu(&*host))
    else {
        return cards;
    };
    for slot in 0..TRUST_SLOTS {
        cards.push(menu.slot(&*host, slot).flatten());
    }
    cards
}

fn trust_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 222.0,
        slots: (0..TRUST_SLOTS)
            .map(|index| {
                Some(ScreenSlot {
                    position: [
                        16.0 + (index % 9) as f32 * 18.0,
                        21.0 + (index / 9) as f32 * 18.0,
                    ],
                    no_item_icon: Some("numismatics:item/id_card_outline".to_owned()),
                    ..Default::default()
                })
            })
            .collect(),
        inventory_x: 40.0,
        inventory_y: 130.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    Some(MenuScreen::new(layout).with_draw(
        |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.fill([ox, oy, 176.0, 222.0], 0xFF_C6C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 168.0, 214.0], 0xFF_8B8B8B);
            for index in 0..TRUST_SLOTS {
                draw.sprite(
                    "minecraft:container/slot",
                    [0.0, 0.0, 18.0, 18.0],
                    [
                        ox + 15.0 + (index % 9) as f32 * 18.0,
                        oy + 20.0 + (index / 9) as f32 * 18.0,
                        18.0,
                        18.0,
                    ],
                    None,
                );
            }
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_saved_card_container_reads_back() {
        let mut entry = Compound::new();
        entry.insert("id".into(), Tag::String("numismatics:red_id_card".into()));
        entry.insert(
            "components".into(),
            Tag::Compound(Compound::from([(
                "numismatics:id_card_uuid".into(),
                account::uuid_tag(7),
            )])),
        );
        let container = Compound::from([
            ("Size".into(), Tag::Int(27)),
            ("Items".into(), Tag::List(vec![Tag::Compound(entry)])),
        ]);
        let data = Compound::from([(TRUST_LIST_KEY.into(), Tag::Compound(container))]);
        assert_eq!(trusted(&data), vec![7]);
        assert!(contains(&data, 7));
        assert!(!contains(&data, 8));
    }

    #[test]
    fn no_container_trusts_nobody() {
        let data = Compound::new();
        assert!(trusted(&data).is_empty());
        assert!(!contains(&data, 7));
    }

    #[test]
    fn malformed_entries_are_skipped() {
        let container = Compound::from([(
            "Items".into(),
            Tag::List(vec![
                Tag::Int(1),
                Tag::Compound(Compound::from([("id".into(), Tag::String("x".into()))])),
                Tag::Compound(Compound::from([(
                    "components".into(),
                    Tag::Compound(Compound::from([(
                        "numismatics:id_card_uuid".into(),
                        Tag::Int(3),
                    )])),
                )])),
            ]),
        )]);
        let data = Compound::from([(TRUST_LIST_KEY.into(), Tag::Compound(container))]);
        assert!(trusted(&data).is_empty());
    }
}
