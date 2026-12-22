//! The salepoint, ported from upstream's `content/salepoint/`
//! (`SalepointBlock`, `SalepointBlockItem`, `SalepointBlockEntity`,
//! `SalepointConfigMenu`, `SalepointPurchaseMenu`, the item state and
//! `SliderStylePriceBehaviour`).
//!
//! A salepoint vends from a container it is bound to: the salepoint item
//! stores the targeted block's position, and placing the salepoint within 16
//! blocks binds it. The config menu (owner, sneak-click) sets a filter, a price
//! and holds the coin bag; the purchase menu (right-click) pays the price and
//! takes the filtered stack out of the target.
//!
//! The filter slot holds a copy of the clicked stack, and refuses Create's
//! filter items as upstream does.
//!
//! Not ported: the hover tooltip, the
//! energy and fluid target states, upstream's timed multi-step transaction
//! (the purchase is one step here), the target-control protocol
//! (`SalepointTargetBehaviour` wrapped around other blocks' capabilities; this
//! port reads the target's item container directly), and the trust-list
//! screen. The price sliders are +/- buttons.

use crate::account::Authorization;
use crate::bank;
use crate::coin::Coin;
use crate::items;
use crate::machine;
use mod_api::{
    BlockClick, BlockEntityPart, BlockEntityTickEvent, BlockPart, ClientHost, Compound, DrawContext, Flow, Host,
    HostSide, HostTransaction, InteractionResult, ItemPart, ItemStack,
    LevelRandomHost, LevelRef, MenuButtonEvent, MenuClickedEvent, MenuContainer, MenuPart, MenuRemovedEvent,
    MenuReplace, MenuScreen, MenuScreenFrame, MenuScreenLayout, MenuScreenOpen, MenuSlotChangedEvent,
    MenuSlotRulesEvent, ModMenuOpen, PlayerRef, PreRemoveSideEffectsEvent, Registrar, ScreenSlot, ServerHost, SetPlacedByEvent,
    HostBlockStates, SoundSource, Tag, Text, UseItemOnEvent, UseOnEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub const BLOCK: &str = "numismatics:salepoint";
pub const CONFIG_MENU: &str = "numismatics:salepoint_config";
pub const PURCHASE_MENU: &str = "numismatics:salepoint_purchase";

/// Block container: the card, the filter and a four-slot buffer.
const CARD_SLOT: u32 = 0;
const FILTER_SLOT: u32 = 1;
const CONTAINER_SLOTS: usize = 6;

/// Config menu: six coin displays, the card and the filter.
const CFG_COINS: usize = 0;
const CFG_CARD: usize = 6;
const CFG_FILTER: usize = 7;
const CFG_SLOTS: usize = 8;

/// Purchase menu: the payment card and the display.
const BUY_CARD: usize = 0;
const BUY_DISPLAY: usize = 1;
const BUY_SLOTS: usize = 2;
/// The purchase button.
const BUTTON_BUY: i32 = 1;
/// Price buttons: `coin * 2` minus, `coin * 2 + 1` plus; +1000 for a right click.
const RIGHT_CLICK: i32 = 1000;

const OWNER: &str = "Owner";
const COINS: &str = "CoinInventory";
const PRICES: &str = "Prices";
const TARGET: &str = "TargetOffset";

static BLOCK_KEY: OnceLock<mod_api::BlockKey> = OnceLock::new();

thread_local! {
    /// Open menus: `(level, pos, window)` keyed by player, and which menu.
    static SESSIONS: RefCell<HashMap<u128, Session>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy, Debug)]
struct Session {
    level: LevelRef,
    pos: [i32; 3],
    window: i32,
    purchase: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Saved {
    owner: Option<u128>,
    /// Players trusted through ID cards in the trust list.
    trust: Vec<u128>,
    coins: [i32; 6],
    prices: [i32; 6],
    target: Option<[i32; 3]>,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            owner: None,
            trust: Vec::new(),
            coins: [0; 6],
            prices: [0; 6],
            target: None,
        }
    }
}

impl Saved {
    fn read(nbt: &Compound) -> Saved {
        let owner = nbt.get(&OWNER.into()).and_then(crate::account::tag_uuid);
        let mut coins = [0; 6];
        if let Some(Tag::Compound(coin_tag)) = nbt.get(&COINS.into()) {
            for coin in Coin::ALL {
                if let Some(Tag::Int(count)) = coin_tag.get(&coin.name().into()) {
                    coins[coin.ordinal()] = (*count).max(0);
                }
            }
        }
        let mut prices = [0; 6];
        if let Some(Tag::Compound(price_tag)) = nbt.get(&PRICES.into()) {
            for coin in Coin::ALL {
                if let Some(Tag::Int(count)) = price_tag.get(&coin.name().into()) {
                    prices[coin.ordinal()] = (*count).max(0);
                }
            }
        }
        let target = match nbt.get(&TARGET.into()) {
            Some(Tag::IntArray(pos)) if pos.len() == 3 => Some([pos[0], pos[1], pos[2]]),
            _ => None,
        };
        let trust = crate::trust_list::trusted(nbt);
        Saved {
            owner,
            trust,
            coins,
            prices,
            target,
        }
    }

    fn to_data(&self) -> Compound {
        let mut coin_tag = Compound::new();
        for coin in Coin::ALL {
            let count = self.coins[coin.ordinal()];
            if count > 0 {
                coin_tag.insert(coin.name().into(), Tag::Int(count));
            }
        }
        let mut price_tag = Compound::new();
        for coin in Coin::ALL {
            price_tag.insert(coin.name().into(), Tag::Int(self.prices[coin.ordinal()]));
        }
        let mut data = Compound::new();
        if let Some(owner) = self.owner {
            data.insert(OWNER.into(), crate::account::uuid_tag(owner));
        }
        data.insert(COINS.into(), Tag::Compound(coin_tag));
        data.insert(PRICES.into(), Tag::Compound(price_tag));
        if let Some(pos) = self.target {
            data.insert(TARGET.into(), Tag::IntArray(pos.to_vec()));
        }
        data
    }

    fn total_price(&self) -> i32 {
        Coin::ALL.into_iter().fold(0i32, |total, coin| {
            total.saturating_add(coin.to_spurs(self.prices[coin.ordinal()]))
        })
    }

    fn target_pos(&self, pos: [i32; 3]) -> Option<[i32; 3]> {
        let offset = self.target?;
        Some([
            pos[0] + offset[0],
            pos[1] + offset[1],
            pos[2] + offset[2],
        ])
    }
}

fn read_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(mod_api::BlockEntityRef, Saved)> {
    let be = host.block_entity(level, pos)?;
    let data = be.data(host)?;
    Some((be, Saved::read(&data)))
}

fn save(host: &mut dyn ServerHost, be: mod_api::BlockEntityRef, saved: &Saved) {
    machine::save(host, be, saved.to_data());
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    let _ = BLOCK_KEY.set(key);
    r.block_container(
        &key,
        mod_api::ModContainer {
            slots: CONTAINER_SLOTS,
            faces: [Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new()],
            inputs: Vec::new(),
            outputs: Vec::new(),
            insert_rules: vec![mod_api::ModContainerInsertRule::OnlyWhenEmpty; CONTAINER_SLOTS],
            menu: None,
        },
    );
    let kind = r.block_entity_type("salepoint").blocks(&[BLOCK]).build();
    if let Err(e) = r.block_entity_part(&kind, SalepointPart) {
        log::error!("the salepoint's block entity was refused: {e:?}");
    }
    r.menu_part(CONFIG_MENU, SalepointPart);
    r.menu_part(PURCHASE_MENU, SalepointPart);
    let _ = r.register_menu_screen(CONFIG_MENU, Arc::new(config_screen));
    let _ = r.register_menu_screen(PURCHASE_MENU, Arc::new(purchase_screen));
    // The block item's binding behaviour, upstream's `SalepointBlockItem`.
    let item = r.item_key(&format!("{BLOCK}"));
    r.item_part(item, SalepointItemPart);
}

fn facing(state: mod_api::BlockState, host: &dyn Host) -> Option<String> {
    let facts = host.block_states();
    state.property(&facts, "facing").ok().flatten().map(str::to_owned)
}

fn is_trusted(saved: &Saved, player: u128) -> bool {
    if crate::admin::is_admin(player) {
        return true;
    }
    match saved.owner {
        None => true,
        Some(owner) => owner == player || saved.trust.contains(&player),
    }
}

/// A sound at the block.
fn play(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], id: &str) {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ];
    let _ = level.play_sound(host, id, at, SoundSource::Blocks, 0.5, 1.0, None);
}

fn notify(host: &mut dyn ServerHost, player: u128, key: &str) {
    if let Some(player) = host.player(player) {
        let _ = player.action_bar(host, Text::translate(key, Vec::new()));
    }
}

fn open_menu(
    host: &mut dyn ServerHost,
    player: PlayerRef,
    level: LevelRef,
    pos: [i32; 3],
    purchase: bool,
) -> bool {
    let id = if purchase { PURCHASE_MENU } else { CONFIG_MENU };
    let key = {
        let h: &dyn Host = &*host;
        h.menu_keys()
            .into_iter()
            .find(|m| m.id(h).is_some_and(|name| name.as_str() == id))
    };
    let Some(key) = key else {
        return false;
    };
    let mut request = ModMenuOpen::new(
        key,
        Text::translate("block.numismatics.salepoint", Vec::new()),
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
        sessions.insert(
            player.uuid(),
            Session {
                level,
                pos,
                window,
                purchase,
            },
        );
    });
    let items = menu_items(host, level, pos, purchase);
    let _ = menu.set_items(host, items);
    if let Some((_, saved)) = read_at(&*host, level, pos) {
        for (index, price) in saved.prices.iter().enumerate() {
            let _ = menu.set_data_slot(host, index, *price);
        }
        if purchase {
            let _ = menu.set_data_slot(host, 6, saved.total_price());
        }
    }
    true
}

fn menu_items(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    purchase: bool,
) -> Vec<Option<ItemStack>> {
    let count = if purchase { BUY_SLOTS } else { CFG_SLOTS };
    let mut items = vec![None; count];
    let Some(be) = host.block_entity(level, pos) else {
        return items;
    };
    if purchase {
        items[BUY_DISPLAY] = be.item_slot(&*host, FILTER_SLOT).ok().flatten();
        return items;
    }
    let saved = be.data(&*host).map(|d| Saved::read(&d)).unwrap_or_default();
    for coin in Coin::ALL {
        let n = saved.coins[coin.ordinal()];
        if n <= 0 {
            continue;
        }
        let Some(key) = items::coin_item_key(coin) else { continue };
        let max = host.max_stack_size(key).unwrap_or(64);
        items[CFG_COINS + coin.ordinal()] = ItemStack::new(key, (n as u32).min(max));
    }
    items[CFG_CARD] = be.item_slot(&*host, CARD_SLOT).ok().flatten();
    items[CFG_FILTER] = be.item_slot(&*host, FILTER_SLOT).ok().flatten();
    items
}

fn write_block_slot(
    host: &mut dyn ServerHost,
    be: mod_api::BlockEntityRef,
    slot: u32,
    stack: Option<ItemStack>,
) {
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        be.set_item_slot(host, tx, slot, stack).map_err(|_| ())?;
        Ok(())
    });
    let _ = be.set_changed(host);
}

struct SalepointPart;

impl SalepointPart {
    /// Charges the price from the card in the purchase slot, else the
    /// player's coins, adding what was paid to the block's bag.
    fn charge(
        host: &mut dyn ServerHost,
        player: u128,
        card: Option<&ItemStack>,
        prices: [i32; 6],
    ) -> bool {
        let total = Coin::ALL.into_iter().fold(0i32, |sum, coin| {
            sum.saturating_add(coin.to_spurs(prices[coin.ordinal()]))
        });
        if total == 0 {
            return true;
        }
        if let Some(card) = card
            && pay_card(card, Some(player), total)
        {
            return true;
        }
        crate::vendor::extract_coins(host, player, &prices)
    }
}

/// A card paying `spurs`, as the bank commands do.
fn pay_card(stack: &ItemStack, player: Option<u128>, spurs: i32) -> bool {
    if let Some(pair) = items::authorized_pair(stack) {
        let auth = Authorization::Player {
            personal_id: player,
            authorization_id: pair.authorization_id,
        };
        return bank::with(|bank| {
            bank.get_mut(pair.account_id)
                .is_some_and(|account| account.spend_from_sub_account(&auth, spurs))
        });
    }
    if let Some(account_id) = items::card_account(stack) {
        let Some(player) = player else { return false };
        return bank::with(|bank| {
            bank.get_mut(account_id).is_some_and(|account| {
                account.is_authorized(Some(player)) && account.deduct(spurs, false)
            })
        });
    }
    false
}

/// How many filtered items the target holds.
fn count_in_target(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    filter: &ItemStack,
) -> i32 {
    let Some(be) = host.block_entity(level, pos) else {
        return 0;
    };
    let mut total = 0;
    for slot in 0..64u32 {
        let Ok(existing) = be.item_slot(&*host, slot) else {
            break;
        };
        if let Some(stack) = existing
            && machine::same_goods(filter, &stack)
        {
            total += stack.count() as i32;
        }
    }
    total
}

/// Takes `wanted` from the container at `pos`, across its slots.
fn take_from_target(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    filter: &ItemStack,
    wanted: i32,
) -> Vec<ItemStack> {
    let Some(be) = host.block_entity(level, pos) else {
        return Vec::new();
    };
    let mut taken = Vec::new();
    let mut left = wanted;
    let mut writes: Vec<(u32, Option<ItemStack>)> = Vec::new();
    for slot in 0..64u32 {
        if left <= 0 {
            break;
        }
        let Ok(existing) = be.item_slot(&*host, slot) else {
            break;
        };
        let Some(stack) = existing else {
            continue;
        };
        if !machine::same_goods(filter, &stack) {
            continue;
        }
        let take = (stack.count() as i32).min(left);
        left -= take;
        let mut got = stack.clone();
        let _ = got.set_count(take as u32);
        taken.push(got);
        let after = stack.count() as i32 - take;
        writes.push((
            slot,
            if after > 0 {
                let mut rest = stack;
                let _ = rest.set_count(after as u32);
                Some(rest)
            } else {
                None
            },
        ));
    }
    if left > 0 {
        return Vec::new();
    }
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        for (slot, stack) in &writes {
            be.set_item_slot(host, tx, *slot, stack.clone())
                .map_err(|_| ())?;
        }
        Ok(())
    });
    taken
}

#[mod_api::sunrise_part]
impl BlockPart for SalepointPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click: BlockClick<'_> = *event.click;
        if facing(event.state, host_of(&host)).is_none() {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Some(InteractionResult::Consume);
        };
        let Some(player) = host.player(click.player) else {
            return Some(InteractionResult::Consume);
        };
        let Some(uuid) = player.entity().uuid(host) else {
            return Some(InteractionResult::Consume);
        };
        let Some((be, mut saved)) = read_at(&*host, level, click.pos) else {
            return Some(InteractionResult::Consume);
        };
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        if sneaking {
            if saved.owner.is_none() {
                saved.owner = Some(uuid);
                save(host, be, &saved);
            }
            if is_trusted(&saved, uuid) {
                open_menu(host, player, level, click.pos, false);
            }
            return Some(InteractionResult::Success);
        }
        open_menu(host, player, level, click.pos, true);
        Some(InteractionResult::Success)
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(be) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let mut saved = be.data(&*host).map(|d| Saved::read(&d)).unwrap_or_default();
        if let Some(placer) = event.placer
            && let Some(uuid) = placer.uuid(host)
        {
            saved.owner = Some(uuid);
        }
        // The salepoint item carried the target's position.
        if let Some(stack) = event.stack
            && let Some(target) = stack.get(&items::UuidComponent(items::SALEPOINT_SELECTED_POS))
        {
            // The component holds the target position; store it as an offset.
            let target = decode_pos(target).unwrap_or([0, 0, 0]);
            saved.target = Some([
                target[0] - event.pos[0],
                target[1] - event.pos[1],
                target[2] - event.pos[2],
            ]);
        }
        save(host, be, &saved);
    }
}

/// A block position packed into a u128, as the selected-pos component stores it.
pub fn encode_pos(pos: [i32; 3]) -> u128 {
    let mut bytes = [0u8; 16];
    bytes[0..4].copy_from_slice(&pos[0].to_be_bytes());
    bytes[4..8].copy_from_slice(&pos[1].to_be_bytes());
    bytes[8..12].copy_from_slice(&pos[2].to_be_bytes());
    u128::from_be_bytes(bytes)
}

pub fn decode_pos(value: u128) -> Option<[i32; 3]> {
    let bytes = value.to_be_bytes();
    let read = |range: std::ops::Range<usize>| -> Option<i32> {
        Some(i32::from_be_bytes(bytes.get(range)?.try_into().ok()?))
    };
    Some([read(0..4)?, read(4..8)?, read(8..12)?])
}

/// The salepoint block item: clicking a container with it remembers that
/// block, and placing the salepoint binds the two.
struct SalepointItemPart;

#[mod_api::sunrise_part]
impl ItemPart for SalepointItemPart {
    fn use_on(&self, host: HostSide, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(player) = host.player(event.player) else {
            return None;
        };
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        let selected = event
            .stack
            .get(&items::UuidComponent(items::SALEPOINT_SELECTED_POS));
        let Some(level) = host.player(event.player).and_then(|p| p.level(&*host)) else {
            return None;
        };
        if sneaking && selected.is_some() {
            let mut stack = event.stack.clone();
            stack.remove(&items::UuidComponent(items::SALEPOINT_SELECTED_POS));
            if let Some(living) = host.living(player.entity()) {
                let _ = living.set_hand_item(host, event.hand, Some(stack));
            }
            notify(host, event.player, "block.numismatics.salepoint.tooltip.clear");
            return Some(InteractionResult::Success);
        }
        // A clicked block that holds items can be the target.
        let holds_items = host
            .block_entity(level, event.pos)
            .and_then(|be| be.item_slot(&*host, 0).ok())
            .is_some();
        if holds_items {
            let mut stack = event.stack.clone();
            let _ = stack.set(
                &items::UuidComponent(items::SALEPOINT_SELECTED_POS),
                encode_pos(event.pos),
            );
            if let Some(living) = host.living(player.entity()) {
                let _ = living.set_hand_item(host, event.hand, Some(stack));
            }
            notify(host, event.player, "block.numismatics.salepoint.tooltip.set");
            return Some(InteractionResult::Success);
        }
        if selected.is_none() {
            notify(host, event.player, "block.numismatics.salepoint.tooltip.missing");
            return Some(InteractionResult::Fail);
        }
        // Let the placement run, keeping the selection on the stack.
        None
    }
}

fn host_of<'a, 'b>(host: &'a HostSide<'b>) -> &'a dyn Host {
    match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for SalepointPart {
    /// `SalepointBlockEntity.dropContents`: everything but a copied filter.
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        event.effects.set_keep_contents(true);
        let filter = event.entity.copy_item_slot(FILTER_SLOT);
        let real = machine::filter_is_real(event.entity.nbt(), filter.as_ref());
        for slot in (0..CONTAINER_SLOTS as u32).filter(|slot| *slot != FILTER_SLOT || real) {
            if let Some(stack) = event.entity.copy_item_slot(slot) {
                let _ = event.effects.drop_slot(Some(stack));
            }
        }
        let saved = Saved::read(event.entity.nbt());
        machine::drop_bag_and_trust_list(event, &saved.coins);
    }

    /// `SalepointBlockEntity.lazyTick`: a card in the salepoint takes the bag into its account.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((be, level, mut saved)) = event
            .subject
            .with_view(|v| (v.handle(), v.level(), Saved::read(v.nbt())))
        else {
            return;
        };
        let host = event.subject.host();
        if level.game_time(&*host).is_none_or(|now| now % 10 != 0) {
            return;
        }
        let card = be.item_slot(&*host, CARD_SLOT).ok().flatten();
        if machine::deposit_bag(card.as_ref(), &mut saved.coins) {
            save(host, be, &saved);
        }
    }
}

/// `SalepointConfigMenu.clicked` on the filter slot, and `quickMoveStack` from the player's
/// inventory: coins go into the bag, and a stack becomes the filter when there is none.
fn filter_or_shift_clicked(
    host: &mut dyn ServerHost,
    event: &MenuClickedEvent<'_>,
    session: Session,
) -> Flow {
    let Some(menu) = host
        .player(event.uuid)
        .and_then(|player| player.container_menu(&*host))
    else {
        return Flow::Cancel;
    };
    let Some((be, mut saved)) = read_at(&*host, session.level, session.pos) else {
        return Flow::Cancel;
    };
    let old = be.item_slot(&*host, FILTER_SLOT).ok().flatten();
    let copied = if event.slot == CFG_FILTER as i32 {
        let real = be
            .data(&*host)
            .is_some_and(|data| machine::filter_is_real(&data, old.as_ref()));
        if real {
            return Flow::Continue;
        }
        let Some(copied) = machine::filter_click(host, menu, event) else {
            return Flow::Continue;
        };
        copied
    } else {
        let Some((place, stack)) = machine::shifted_stack(&*host, menu, event) else {
            return Flow::Continue;
        };
        if machine::shift_coins(host, &place, &stack, &mut saved.coins) {
            save(host, be, &saved);
            let items = menu_items(host, session.level, session.pos, false);
            let _ = menu.set_items(host, items);
            return Flow::Cancel;
        }
        if old.is_some() || crate::vendor::is_card(&*host, &stack) {
            return Flow::Continue;
        }
        Some(stack)
    };
    // `ItemSalepointState.canChangeFilterTo`.
    let refused = copied
        .as_ref()
        .is_some_and(|stack| machine::is_filter_item(&*host, stack));
    if !refused {
        machine::set_filter_copy(host, be, FILTER_SLOT, copied);
    }
    let items = menu_items(host, session.level, session.pos, false);
    let _ = menu.set_items(host, items);
    Flow::Cancel
}

#[mod_api::sunrise_part]
impl MenuPart for SalepointPart {
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        let Some(session) = SESSIONS.with_borrow(|s| s.get(&event.uuid).copied()) else {
            return Flow::Continue;
        };
        if session.window != event.window {
            return Flow::Continue;
        }
        let Ok(slot) = usize::try_from(event.slot) else {
            return Flow::Continue;
        };
        if session.purchase {
            return Flow::Continue;
        }
        if slot == CFG_FILTER || slot >= CFG_SLOTS {
            return filter_or_shift_clicked(host, event, session);
        }
        if !(CFG_COINS..CFG_COINS + 6).contains(&slot) {
            return Flow::Continue;
        }
        let coin = Coin::ALL[slot - CFG_COINS];
        let Some(player) = host.player(event.uuid) else {
            return Flow::Cancel;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return Flow::Cancel;
        };
        let Some((_be, mut saved)) = read_at(&*host, session.level, session.pos) else {
            return Flow::Cancel;
        };
        let carried = menu.carried(&*host).flatten();
        let held = saved.coins[coin.ordinal()];
        let one = event.button == 1;
        match &carried {
            Some(stack) if items::coin_of(&*host, stack) == Some(coin) => {
                let add = if one { 1 } else { stack.count() as i32 };
                let moved = crate::vendor::take_cursor(host, menu, stack, add);
                saved.coins[coin.ordinal()] += moved;
            }
            Some(_) => return Flow::Cancel,
            None => {
                if held <= 0 {
                    return Flow::Cancel;
                }
                let max = items::coin_item_key(coin)
                    .and_then(|key| host.max_stack_size(key))
                    .unwrap_or(64) as i32;
                let take = held.min(if one { 1 } else { max });
                let moved = crate::vendor::give_cursor(host, menu, coin, take);
                saved.coins[coin.ordinal()] -= moved;
            }
        }
        if let Some(be) = host.block_entity(session.level, session.pos) {
            save(host, be, &saved);
        }
        let items = menu_items(host, session.level, session.pos, false);
        let _ = menu.set_items(host, items);
        Flow::Cancel
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        if event.context.id == crate::trust_list::OPEN_BUTTON {
            let host = event.subject.host();
            let Some(session) = SESSIONS.with_borrow(|s| s.get(&event.context.player).copied())
            else {
                return;
            };
            let (level, pos) = (session.level, session.pos);
            let Some(player) = host.player(event.context.player) else {
                return;
            };
            crate::trust_list::open(host, player, level, pos, None);
            return;
        }
        let host = event.subject.host();
        let Some(session) = SESSIONS.with_borrow(|s| s.get(&event.context.player).copied())
        else {
            return;
        };
        let Some((be, mut saved)) = read_at(&*host, session.level, session.pos) else {
            return;
        };
        let raw = event.context.id;
        if session.purchase && raw == BUTTON_BUY {
            purchase(host, event.context.player, session, be, &mut saved);
            return;
        }
        let (id, step) = if raw >= RIGHT_CLICK {
            (raw - RIGHT_CLICK, 8)
        } else {
            (raw, 1)
        };
        let Some(coin) = Coin::ALL.get((id / 2) as usize).copied() else {
            return;
        };
        let current = saved.prices[coin.ordinal()];
        saved.prices[coin.ordinal()] = if id % 2 == 1 {
            current.saturating_add(step)
        } else {
            (current - step).max(0)
        };
        save(host, be, &saved);
        if let Some(menu) = host
            .player(event.context.player)
            .and_then(|player| player.container_menu(&*host))
        {
            let _ = menu.set_data_slot(host, coin.ordinal(), saved.prices[coin.ordinal()]);
            let _ = menu.set_data_slot(host, 6, saved.total_price());
        }
    }

    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main {
            return;
        }
        match event.slot {
            CFG_CARD | BUY_CARD => {
                event.may_place = event.stack.item().id(_host).is_some_and(|id| {
                    id.starts_with("numismatics:") && id.ends_with("_card")
                });
                event.max_stack = 1;
            }
            // Clicks copy into it; only an old filter comes out.
            CFG_FILTER => event.may_place = false,
            _ => {
                // Coin displays are read-only.
                if event.slot < CFG_COINS + 6 {
                    event.may_place = false;
                }
            }
        }
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else {
            return;
        };
        let Some(session) = SESSIONS.with_borrow(|s| s.get(&player).copied()) else {
            return;
        };
        let Some(be) = host.block_entity(session.level, session.pos) else {
            return;
        };
        for change in event.changed {
            if change.container != MenuContainer::Main {
                continue;
            }
            if !session.purchase && change.slot == CFG_CARD {
                write_block_slot(host, be, CARD_SLOT, change.after.clone());
            } else if !session.purchase && change.slot == CFG_FILTER {
                write_block_slot(host, be, FILTER_SLOT, change.after.clone());
            }
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let Some(session) = SESSIONS.with_borrow_mut(|s| s.remove(&event.uuid)) else {
            return;
        };
        if session.window != event.window {
            return;
        }
        let Some(be) = host.block_entity(session.level, session.pos) else {
            return;
        };
        if session.purchase {
            // The payment card goes back to the player, as upstream clears it.
            if let Some(card) = event.owned_slots.get(BUY_CARD).cloned().flatten()
                && let Some(player) = event.player
            {
                let _ = player.give_stack(host, card);
            }
        } else {
            write_block_slot(
                host,
                be,
                CARD_SLOT,
                event.owned_slots.get(CFG_CARD).cloned().flatten(),
            );
            write_block_slot(
                host,
                be,
                FILTER_SLOT,
                event.owned_slots.get(CFG_FILTER).cloned().flatten(),
            );
        }
    }
}

/// A purchase: charge the price, take the filtered stack from the target and
/// give it to the buyer, then add the paid coins to the bag.
fn purchase(
    host: &mut dyn ServerHost,
    player: u128,
    session: Session,
    _be: mod_api::BlockEntityRef,
    saved: &mut Saved,
) {
    let Some(menu) = host
        .player(player)
        .and_then(|p| p.container_menu(&*host))
    else {
        return;
    };
    let card = menu.slot(&*host, BUY_CARD).flatten();
    let filter = host
        .block_entity(session.level, session.pos)
        .and_then(|be| be.item_slot(&*host, FILTER_SLOT).ok().flatten());
    let Some(filter) = filter else {
        return;
    };
    let Some(target) = saved.target_pos(session.pos) else {
        return;
    };
    let count = filter.count() as i32;
    if count_in_target(host, session.level, target, &filter) < count {
        play(host, session.level, session.pos, "create:deny");
        return;
    }
    if !SalepointPart::charge(host, player, card.as_ref(), saved.prices) {
        play(host, session.level, session.pos, "create:deny");
        return;
    }
    let taken = take_from_target(host, session.level, target, &filter, count);
    if taken.is_empty() {
        play(host, session.level, session.pos, "create:deny");
        return;
    }
    for stack in taken {
        if let Some(player) = host.player(player) {
            let _ = player.give_stack(host, stack);
        }
    }
    for coin in Coin::ALL {
        let price = saved.prices[coin.ordinal()];
        if price > 0 {
            let held = &mut saved.coins[coin.ordinal()];
            *held = held.saturating_add(price);
        }
    }
    if let Some(be) = host.block_entity(session.level, session.pos) {
        save(host, be, saved);
    }
    play(host, session.level, session.pos, "minecraft:entity.arrow.hit_player");
}

fn config_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; CFG_SLOTS];
    for index in 0..6 {
        slots[CFG_COINS + index] = Some(ScreenSlot {
            position: [48.0 + index as f32 * 18.0, 122.0],
            no_item_icon: None,
            ..Default::default()
        });
    }
    slots[CFG_CARD] = Some(ScreenSlot {
        position: [169.0, 122.0],
        no_item_icon: Some("numismatics:item/any_card_outline".to_owned()),
        ..Default::default()
    });
    slots[CFG_FILTER] = Some(ScreenSlot {
        position: [106.0, 60.0],
        no_item_icon: None,
        ..Default::default()
    });
    let layout = MenuScreenLayout {
        width: 236.0,
        height: 250.0,
        slots,
        inventory_x: 59.0,
        inventory_y: 165.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    let mut screen = MenuScreen::new(layout).with_draw(
        |host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.fill([ox, oy, 236.0, 240.0], 0xFF_C6C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 228.0, 232.0], 0xFF_8B8B8B);
            draw.fill([ox + 158.0, oy + 6.0, 12.0, 12.0], 0xFF55_8844);
            draw.text("T", [ox + 161.0, oy + 8.0], 0xFFFF_FFFF, false);
            for coin in Coin::ALL {
                let row = coin.ordinal() as f32;
                let y = oy + 30.0 + row * 14.0;
                let name = host
                    .translate(coin.translation_key().as_str())
                    .unwrap_or_else(|| coin.name().to_owned());
                let price = frame.data.get(coin.ordinal()).copied().unwrap_or(0);
                draw.text(&name, [ox + 14.0, y], 0xFF40_4040, false);
                draw.text(&price.to_string(), [ox + 62.0, y], 0xFF00_0080, false);
                draw.fill([ox + 48.0, y, 8.0, 8.0], 0xFF80_8080);
                draw.text("-", [ox + 50.0, y + 1.0], 0xFFFF_FFFF, false);
                draw.fill([ox + 80.0, y, 8.0, 8.0], 0xFF80_8080);
                draw.text("+", [ox + 82.0, y + 1.0], 0xFFFF_FFFF, false);
            }
        },
    );
    screen = screen.with_click(|_host, frame, right| {
        let [x, y] = frame.at;
        let extra = if right { RIGHT_CLICK } else { 0 };
        if (158.0..170.0).contains(&x) && (6.0..18.0).contains(&y) {
            return Some(crate::trust_list::OPEN_BUTTON);
        }
        for coin in Coin::ALL {
            let row = coin.ordinal() as f32;
            let top = 30.0 + row * 14.0;
            if (x - 48.0).abs() <= 5.0 && (y - top).abs() <= 5.0 {
                return Some(coin.ordinal() as i32 * 2 + extra);
            }
            if (x - 80.0).abs() <= 5.0 && (y - top).abs() <= 5.0 {
                return Some(coin.ordinal() as i32 * 2 + 1 + extra);
            }
        }
        None
    });
    Some(screen)
}

fn purchase_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; BUY_SLOTS];
    slots[BUY_CARD] = Some(ScreenSlot {
        position: [10.0, 114.0],
        no_item_icon: Some("numismatics:item/any_card_outline".to_owned()),
        ..Default::default()
    });
    slots[BUY_DISPLAY] = Some(ScreenSlot {
        position: [120.0, 60.0],
        no_item_icon: None,
        ..Default::default()
    });
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 240.0,
        slots,
        inventory_x: 53.0,
        inventory_y: 157.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    let mut screen = MenuScreen::new(layout).with_draw(
        |_host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            draw.fill([ox, oy, 176.0, 220.0], 0xFF_C6C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 168.0, 212.0], 0xFF_8B8B8B);
            let price = frame.data.get(6).copied().unwrap_or(0);
            draw.text(&format!("Price: {price} spurs"), [ox + 60.0, oy + 90.0], 0xFF40_4040, false);
            draw.fill([ox + 60.0, oy + 110.0, 56.0, 16.0], 0xFF55_8844);
            draw.text("Buy", [ox + 80.0, oy + 114.0], 0xFFFF_FFFF, false);
        },
    );
    screen = screen.with_click(|_host, frame, _right| {
        let [x, y] = frame.at;
        if (60.0..116.0).contains(&x) && (110.0..126.0).contains(&y) {
            return Some(BUTTON_BUY);
        }
        None
    });
    Some(screen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_target_offset_finds_its_block() {
        let saved = Saved {
            target: Some([1, -2, 3]),
            ..Saved::default()
        };
        assert_eq!(saved.target_pos([10, 20, 30]), Some([11, 18, 33]));
        assert_eq!(Saved::default().target_pos([10, 20, 30]), None);
    }

    #[test]
    fn the_salepoint_data_round_trips() {
        let mut saved = Saved::default();
        saved.owner = Some(7);
        saved.coins[Coin::Crown.ordinal()] = 2;
        saved.prices[Coin::Cog.ordinal()] = 5;
        saved.target = Some([0, 1, -1]);
        let data = saved.to_data();
        assert_eq!(Saved::read(&data), saved);
    }

    #[test]
    fn positions_pack_into_a_uuid_sized_value() {
        for pos in [[0, 0, 0], [1, -2, 3], [i32::MAX, i32::MIN, 7]] {
            assert_eq!(decode_pos(encode_pos(pos)), Some(pos));
        }
    }

    #[test]
    fn the_price_total_sums_denominations() {
        let mut saved = Saved::default();
        saved.prices[Coin::Cog.ordinal()] = 2;
        saved.prices[Coin::Spur.ordinal()] = 3;
        assert_eq!(saved.total_price(), 131);
    }
}
