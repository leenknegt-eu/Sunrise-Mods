//! The blaze banker, ported from upstream's `content/bank/blaze_banker/`
//! (`BlazeBankerBlock`, `BlazeBankerBlockEntity`, `BankAccountBehaviour`,
//! `BlazeBankerMenu`) and the shared trust list (`content/backend/trust_list/`).
//!
//! The block owns a blaze-banker bank account (created on first use), holds a
//! 27-slot trust list of bound ID cards and a card-writing slot, and opens its
//! menu for the owner or trusted players. Breaking it removes the account and
//! drops its balance as coins.
//!
//! The blaze head renderer and its particles are Create's blaze-burner model
//! and animation, which this port does not draw; the block itself renders
//! from the player's jar.

use crate::account::AccountType;
use crate::bank;
use crate::items::{self, UuidComponent};
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockPart, ClientHost, Compound, DrawContext, Host,
    HostTransaction, ScreenInitPostEvent, TextField,
    InteractionResult, ItemStack, LevelRandomHost, LevelRef, MenuClickedEvent,
    MenuPart, MenuRemovedEvent, MenuReplace, MenuScreen, MenuScreenFrame, MenuScreenLayout,
    MenuScreenOpen, MenuSlotChangedEvent, MenuSlotRulesEvent, MenuSlotWrite, ModMenuOpen,
    PlayerRef, PreRemoveSideEffectsEvent, Registrar, ScreenSlot, ServerHost, SetPlacedByEvent,
    Tag, Text, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

pub const BLOCK: &str = "numismatics:blaze_banker";
pub const MENU: &str = "numismatics:blaze_banker";

/// Container slots: 27 trust-list card slots after the card-writing slot.
const TRUST_SLOT_START: u32 = 1;
const TRUST_SLOTS: usize = 27;
/// Menu slot indices: the trust list, then card writing (upstream's order).
const MENU_TRUST_START: usize = 0;
const MENU_CARD_WRITE: usize = TRUST_SLOTS;
const MENU_SLOTS: usize = TRUST_SLOTS + 1;

const OWNER: &str = "Owner";
const ACCOUNT: &str = "accountUUID";
const LABEL: &str = "Label";

static BLOCK_KEY: OnceLock<mod_api::BlockKey> = OnceLock::new();
static ACCOUNT_COUNTER: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static SESSIONS: RefCell<HashMap<u128, (LevelRef, [i32; 3], i32)>> = RefCell::new(HashMap::new());
    /// The label the screen factory decoded from the opening payload, for
    /// `screen_init_post`.
    static PENDING_LABEL: RefCell<String> = const { RefCell::new(String::new()) };
    /// The label field's latest text per player, applied when its menu closes.
    static LABEL_DRAFTS: RefCell<HashMap<u128, String>> = RefCell::new(HashMap::new());
}

/// A blaze banker's own saved data.
#[derive(Clone, Debug, Default, PartialEq)]
struct Saved {
    owner: Option<u128>,
    account: Option<u128>,
    label: Option<String>,
}

impl Saved {
    fn read(nbt: &Compound) -> Saved {
        Saved {
            owner: nbt.get(&OWNER.into()).and_then(crate::account::tag_uuid),
            account: nbt.get(&ACCOUNT.into()).and_then(crate::account::tag_uuid),
            label: match nbt.get(&LABEL.into()) {
                Some(Tag::String(s)) => {
                    let s = s.to_string_lossy();
                    (!s.is_empty()).then_some(s)
                }
                _ => None,
            },
        }
    }

    fn to_data(&self) -> Compound {
        let mut data = Compound::new();
        if let Some(owner) = self.owner {
            data.insert(OWNER.into(), crate::account::uuid_tag(owner));
        }
        if let Some(account) = self.account {
            data.insert(ACCOUNT.into(), crate::account::uuid_tag(account));
        }
        if let Some(label) = &self.label {
            data.insert(LABEL.into(), Tag::String(label.as_str().into()));
        }
        data
    }
}

fn read_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(BlockEntityRef, Saved)> {
    let be = host.block_entity(level, pos)?;
    let data = be.data(host)?;
    Some((be, Saved::read(&data)))
}

/// The trust list's card UUIDs, from the block's container slots.
fn trust_ids(host: &dyn Host, be: BlockEntityRef) -> Vec<u128> {
    let mut ids = Vec::new();
    for index in 0..TRUST_SLOTS as u32 {
        if let Ok(Some(stack)) = be.item_slot(host, TRUST_SLOT_START + index)
            && let Some(id) = items::id_card_owner(&stack)
            && !ids.contains(&id)
        {
            ids.push(id);
        }
    }
    ids
}

/// Push the block's owner + trust cards into its bank account.
fn sync_account(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let Some((be, saved)) = read_at(&*host, level, pos) else {
        return;
    };
    let Some(account_id) = saved.account else {
        return;
    };
    let trust = trust_ids(&*host, be);
    let owner = saved.owner;
    let label = saved.label.clone();
    bank::with(|bank| {
        let Some(account) = bank.get_mut(account_id) else {
            return;
        };
        account.update_trust_list(|list| {
            list.clear();
            if let Some(owner) = owner {
                list.push(owner);
            }
            list.extend(trust);
        });
        account.set_label(label);
    });
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    let _ = BLOCK_KEY.set(key);
    r.block_container(
        &key,
        mod_api::ModContainer {
            slots: (TRUST_SLOTS + 1) as usize,
            faces: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            inputs: Vec::new(),
            outputs: Vec::new(),
            insert_rules: vec![mod_api::ModContainerInsertRule::OnlyWhenEmpty; TRUST_SLOTS + 1],
            menu: None,
        },
    );
    let kind = r.block_entity_type("blaze_banker").blocks(&[BLOCK]).build();
    if let Err(e) = r.block_entity_part(&kind, BankerPart) {
        log::error!("the blaze banker's block entity was refused: {e:?}");
    }
    r.block_part(key, BankerPart);
    r.menu_part(MENU, BankerPart);
    let _ = r.register_menu_screen(MENU, Arc::new(banker_screen));
}

/// The account UUID of the blaze banker at `pos`, if the block there is one.
pub fn account_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<u128> {
    let state = level.block_state(host, pos)?;
    if state.block().id(host)? != BLOCK {
        return None;
    }
    let be = host.block_entity(level, pos)?;
    Some(Saved::read(&be.data(host)?).account?).filter(|id| *id != 0)
}

struct BankerPart;

impl BankerPart {
    /// The account id, creating the account on first use, as
    /// `BankAccountBehaviour.getAccountUUID` does.
    fn ensure_account(
        host: &mut dyn ServerHost,
        level: LevelRef,
        pos: [i32; 3],
        be: BlockEntityRef,
    ) -> Option<u128> {
        let mut saved = be
            .data(&*host)
            .map(|data| Saved::read(&data))
            .unwrap_or_default();
        let id = match saved.account {
            Some(id) => id,
            None => {
                let time = level.game_time(&*host).unwrap_or(0);
                let counter = ACCOUNT_COUNTER.fetch_add(1, Ordering::Relaxed);
                let id = crate::util::account_id(time, pos, counter);
                saved.account = Some(id);
                let _ = be.merge_data(host, saved.to_data());
                id
            }
        };
        // `getOrCreateAccount(id, BLAZE_BANKER)`.
        bank::update(id, AccountType::BlazeBanker, |_| ());
        Some(id)
    }

}

#[mod_api::sunrise_part]
impl BlockPart for BankerPart {
    /// `BlazeBankerBlock.useWithoutItem`: claim the block, then open its menu.
    fn use_without_item(
        &self,
        host: mod_api::HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = *event.click;
        let mod_api::HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Some(InteractionResult::Success);
        };
        let Some(player) = host.player(click.player) else {
            return Some(InteractionResult::Success);
        };
        let Some(uuid) = player.entity().uuid(host) else {
            return Some(InteractionResult::Success);
        };
        let Some((be, mut saved)) = read_at(&*host, level, click.pos) else {
            return Some(InteractionResult::Success);
        };
        if saved.owner.is_none() {
            saved.owner = Some(uuid);
            let _ = be.merge_data(host, saved.to_data());
        }
        let Some(account) = BankerPart::ensure_account(host, level, click.pos, be) else {
            return Some(InteractionResult::Success);
        };
        // Trusted: the owner or anyone on the account's trust list.
        let trusted = crate::admin::is_admin(uuid)
            || saved.owner == Some(uuid)
            || bank::with(|bank| {
                bank.get(account)
                    .is_some_and(|a| a.is_authorized(Some(uuid)))
            });
        if trusted {
            open_menu(host, player, level, click.pos, account);
        }
        Some(InteractionResult::Success)
    }

    /// `BlazeBankerBlock.setPlacedBy`: the placer owns the block.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let Some(uuid) = placer.uuid(host) else { return };
        let Some(be) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let mut saved = be
            .data(&*host)
            .map(|data| Saved::read(&data))
            .unwrap_or_default();
        saved.owner = Some(uuid);
        let _ = be.merge_data(host, saved.to_data());
    }

}

fn drop_coins(event: &mut PreRemoveSideEffectsEvent<'_>, coin: crate::coin::Coin, count: i32) {
    let Some(key) = items::coin_item_key(coin) else {
        return;
    };
    let Some(stack) = ItemStack::new(key, count as u32) else {
        return;
    };
    let pos = event.pos;
    let at = [
        f64::from(pos.x) + 0.5,
        f64::from(pos.y) + 0.5,
        f64::from(pos.z) + 0.5,
    ];
    let _ = event.effects.spawn_item(stack, at, None);
}

/// Opens the blaze banker menu, filling the trust slots and card-writing slot.
fn open_menu(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    account: u128,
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
        Text::translate("block.numismatics.blaze_banker", Vec::new()),
    );
    request.pos = Some(pos);
    // The label field's initial value rides in the opening payload, as
    // upstream's `getLabelNonNull` shows it.
    let label = read_at(&*host, level, pos)
        .and_then(|(_, saved)| saved.label)
        .unwrap_or_else(|| "Blaze Banker".to_owned());
    request.extra = label.into_bytes();
    request.replace = MenuReplace::CloseFirst;
    let Ok(Some(menu)) = player.open_mod_menu(host, request) else {
        return false;
    };
    let Some(window) = menu.container_id(&*host) else {
        return false;
    };
    SESSIONS.with_borrow_mut(|sessions| {
        sessions.insert(player.uuid(), (level, pos, window));
    });
    let items = menu_items(host, level, pos);
    let _ = menu.set_items(host, items);
    let _ = account;
    true
}

/// The menu's 28 slots: 27 trust cards then the card-writing slot.
fn menu_items(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; MENU_SLOTS];
    let Some(be) = host.block_entity(level, pos) else {
        return items;
    };
    for index in 0..TRUST_SLOTS as u32 {
        if let Ok(card) = be.item_slot(&*host, TRUST_SLOT_START + index) {
            items[MENU_TRUST_START + index as usize] = card;
        }
    }
    items
}

/// Write one menu slot's stack into the block's container slot.
fn write_block_slot(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    slot: u32,
    stack: Option<ItemStack>,
) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        be.set_item_slot(host, tx, slot, stack).map_err(|_| ())?;
        Ok(())
    });
    let _ = be.set_changed(host);
}

#[mod_api::sunrise_part]
impl MenuPart for BankerPart {
    fn menu_clicked(&self, _host: &mut dyn ServerHost, _event: &mut MenuClickedEvent<'_>) -> mod_api::Flow {
        mod_api::Flow::Continue
    }

    /// Trust slots take bound ID cards not already trusted; the writing slot
    /// takes an unbound bank card.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != mod_api::MenuContainer::Main {
            return;
        }
        if event.slot < TRUST_SLOTS {
            let bound = items::id_card_owner(event.stack);
            // Not already trusted in another slot.
            let duplicate = bound.is_some_and(|id| {
                (0..TRUST_SLOTS).any(|index| {
                    index != event.slot
                        && event
                            .context
                            .slot(mod_api::MenuContainer::Main, index)
                            .is_some_and(|stack| items::id_card_owner(&stack) == Some(id))
                })
            });
            let _ = host;
            event.may_place = bound.is_some() && !duplicate;
            event.max_stack = 1;
        } else if event.slot == MENU_CARD_WRITE {
            event.may_place = items::card_account(event.stack).is_none()
                && is_bank_card(host, event.stack);
            event.max_stack = 1;
        }
    }

    /// A card put in the writing slot is bound to the account; trust slots
    /// are mirrored into the block.
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else {
            return;
        };
        let Some((level, pos, _)) = SESSIONS.with_borrow(|s| s.get(&player).copied()) else {
            return;
        };
        let Some((be, saved)) = read_at(&*host, level, pos) else {
            return;
        };
        let mut sync = false;
        for change in event.changed {
            if change.container != mod_api::MenuContainer::Main {
                continue;
            }
            if change.slot < TRUST_SLOTS {
                write_block_slot(
                    host,
                    level,
                    pos,
                    TRUST_SLOT_START + change.slot as u32,
                    change.after.clone(),
                );
                sync = true;
            } else if change.slot == MENU_CARD_WRITE {
                if let Some(stack) = &change.after
                    && items::card_account(stack).is_none()
                    && let Some(account) = saved.account
                {
                    let mut bound = stack.clone();
                    if bound
                        .set(&UuidComponent(items::CARD_ACCOUNT_ID), account)
                        .is_ok()
                    {
                        event.outputs.push(MenuSlotWrite::new(
                            mod_api::MenuContainer::Main,
                            MENU_CARD_WRITE,
                            Some(bound),
                        ));
                    }
                }
            }
        }
        let _ = be;
        if sync {
            sync_account(host, level, pos);
        }
    }

    /// The menu closed: mirror every trust slot once more and hand the writing
    /// slot's card back to the player (upstream's `clearContainer`).
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let Some((level, pos, window)) = SESSIONS.with_borrow_mut(|s| s.remove(&event.uuid)) else {
            return;
        };
        if window != event.window {
            return;
        }
        // The label field's last text, as upstream's `removed` syncs it.
        apply_label_draft(host, event.uuid);
        for index in 0..TRUST_SLOTS {
            let stack = event.owned_slots.get(index).cloned().flatten();
            write_block_slot(host, level, pos, TRUST_SLOT_START + index as u32, stack);
        }
        sync_account(host, level, pos);
        if let Some(card) = event.owned_slots.get(MENU_CARD_WRITE).cloned().flatten()
            && let Some(player) = event.player
        {
            let _ = player.give_stack(host, card);
        }
    }
}

/// Mounts the label field, upstream's `EditBox` in `BlazeBankerScreen.init`.
pub fn screen_init(_host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
    if event.screen.menu != Some(MENU) {
        return;
    }
    let [x, y, width, _height] = event.screen.rect;
    let label = PENDING_LABEL.with_borrow(|pending| pending.clone());
    event.widgets.add_text_field(
        TextField::new([x + 23.0, y + 4.0, width - 20.0, 10.0], 25)
            .value(label)
            .bordered(false)
            .hint(Text::translate("block.numismatics.blaze_banker", Vec::new()))
            .on_change(|text, host| {
                if let Some(opening) = crate::text_input::opening(host) {
                    crate::text_input::send(
                        host,
                        crate::text_input::ClientToServer::SetBankerLabelDraft {
                            opening,
                            text: text.to_owned(),
                        },
                    );
                }
            })
            .on_submit(|text, host| {
                if let Some(opening) = crate::text_input::opening(host) {
                    crate::text_input::send(
                        host,
                        crate::text_input::ClientToServer::SetBankerLabel {
                            opening,
                            text: text.to_owned(),
                        },
                    );
                }
            }),
    );
}

/// Keeps the label field's text for when its menu closes.
pub fn set_label_draft(player: u128, text: String) {
    LABEL_DRAFTS.with_borrow_mut(|drafts| {
        drafts.insert(player, text);
    });
}

/// Applies the kept draft, if any, when the menu closes.
fn apply_label_draft(host: &mut dyn ServerHost, player: u128) {
    let draft = LABEL_DRAFTS.with_borrow_mut(|drafts| drafts.remove(&player));
    if let Some(text) = draft
        && let Some(player_ref) = host.player(player)
    {
        apply_label(host, player_ref, text);
    }
}

/// Applies the label field's edit: the block's label and its account's, as
/// `setLabel` does. An emptied field becomes "Blaze Banker", as upstream's
/// Enter handler sets it.
pub fn apply_label(host: &mut dyn ServerHost, player: PlayerRef, text: String) {
    let uuid = player.uuid();
    let Some((level, pos, _)) = SESSIONS.with_borrow(|s| s.get(&uuid).copied()) else {
        return;
    };
    let text = if text.is_empty() { "Blaze Banker".to_owned() } else { text };
    let Some((be, mut saved)) = read_at(&*host, level, pos) else {
        return;
    };
    if saved.label.as_deref() == Some(text.as_str()) {
        return;
    }
    saved.label = crate::text_input::label(&text);
    let account = saved.account;
    let _ = be.merge_data(host, saved.to_data());
    if let Some(account) = account {
        bank::with(|bank| {
            if let Some(account) = bank.get_mut(account) {
                account.set_label(crate::text_input::label(&text));
            }
        });
    }
}

fn is_bank_card(host: &dyn Host, stack: &ItemStack) -> bool {
    let Some(id) = stack.item().id(host) else {
        return false;
    };
    id.starts_with("numismatics:") && id.ends_with("_card") && !id.ends_with("_id_card")
}

fn banker_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    PENDING_LABEL.with_borrow_mut(|pending| {
        *pending = String::from_utf8_lossy(open.extra).into_owned();
    });
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; MENU_SLOTS];
    for index in 0..TRUST_SLOTS {
        slots[index] = Some(ScreenSlot {
            position: [16.0 + (index % 9) as f32 * 18.0, 21.0 + (index / 9) as f32 * 18.0],
            no_item_icon: Some("numismatics:item/id_card_outline".to_owned()),
            ..Default::default()
        });
    }
    slots[MENU_CARD_WRITE] = Some(ScreenSlot {
        position: [7.0, 87.0],
        no_item_icon: Some("numismatics:item/card_outline".to_owned()),
        ..Default::default()
    });
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 222.0,
        slots,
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
            draw.sprite(
                "minecraft:container/slot",
                [0.0, 0.0, 18.0, 18.0],
                [ox + 6.0, oy + 86.0, 18.0, 18.0],
                None,
            );
        },
    ))
}

#[mod_api::sunrise_part]
impl BlockEntityPart for BankerPart {
    /// `BankAccountBehaviour.destroy`: the account goes and its balance drops
    /// as coins. The trust list cards are base container contents, scattered
    /// by the game.
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        let saved = Saved::read(event.entity.nbt());
        let Some(account_id) = saved.account else {
            return;
        };
        let Some(account) = bank::with(|bank| bank.remove(account_id)) else {
            return;
        };
        let mut spurs = account.total_balance().clamp(0, i64::from(i32::MAX)) as i32;
        for coin in crate::coin::Coin::values_high_to_low() {
            if spurs == 0 {
                break;
            }
            let (mut amount, remainder) = coin.convert(spurs);
            spurs = remainder;
            while amount > 64 {
                drop_coins(event, coin, 64);
                amount -= 64;
            }
            if amount > 0 {
                drop_coins(event, coin, amount);
            }
        }
    }

    /// `BlazeBankerBlockEntity.lazyTick`: a trust list that lost its owner is
    /// rebuilt, and the balance change is synced. Run every ten ticks.
    fn block_entity_tick(&self, event: &mut mod_api::BlockEntityTickEvent<'_>) {
        let Some((pos, level)) = event
            .subject
            .with_view(|v| (v.position(), v.level()))
        else {
            return;
        };
        let host = event.subject.host();
        let Some(game_time) = level.game_time(&*host) else {
            return;
        };
        if game_time % 10 != 0 {
            return;
        }
        // Only when the owner is missing from the trust list.
        let Some((be, saved)) = read_at(&*host, level, pos) else {
            return;
        };
        let Some(owner) = saved.owner else {
            return;
        };
        let Some(account) = saved.account else {
            return;
        };
        let needs_fix = bank::with(|bank| {
            bank.get(account).is_some_and(|a| !a.is_authorized(Some(owner)))
        });
        if needs_fix {
            let _ = be;
            sync_account(host, level, pos);
        }
        // `read` calls `setLabel`, which writes the saved label to the account.
        let label = saved.label.clone();
        bank::with(|bank| {
            if let Some(account) = bank.get_mut(account)
                && account.label() != label.as_deref()
            {
                account.set_label(label);
            }
        });
    }
}
