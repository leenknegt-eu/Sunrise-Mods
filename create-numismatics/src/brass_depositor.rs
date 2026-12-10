//! The brass depositor, ported from upstream's `content/depositor/`
//! (`BrassDepositorBlock`, `BrassDepositorBlockEntity`, `BrassDepositorMenu`)
//! and `SliderStylePriceBehaviour`.
//!
//! Like the andesite depositor it holds a card slot and a coin bag, but it is
//! a payment terminal: a price is set per denomination and a front-face click
//! charges the total, from a card in hand or the coins in the player's
//! inventory, adding the paid coins to the block's bag and pulsing redstone.
//!
//! Upstream sets the price with Create's scroll-value sliders in its screen;
//! this port draws +/- buttons instead (see the module's `menu_button`), and
//! the goggles breakdown is not drawn.

use crate::account::Authorization;
use crate::bank;
use crate::coin::Coin;
use crate::items::{self, card_account, coin_of};
use mod_api::{
    BlockClick, BlockDropsEvent, BlockEntityPart, BlockEntityTickEvent, BlockPart, BlockState,
    BlockUpdateFlags, ClientHost, Compound, DrawContext, Flow, Host, HostSide, InteractionResult,
    HostBlockStates, HostTransaction, ItemPlace, ItemResource, ItemStack, LevelRef, LevelWriteHost, MenuClickedEvent,
    MenuPart, MenuRemovedEvent, MenuReplace, MenuScreen, MenuScreenFrame, MenuScreenLayout,
    MenuScreenOpen, MenuSlotChangedEvent, MenuSlotRulesEvent, ModContainer, ModContainerInsertRule,
    ModMenuOpen, NeighborChangedEvent, PlayerRef, Registrar, ScreenSlot, ServerHost,
    SetPlacedByEvent, Tag, Text, UseItemOnEvent, UseWithoutItemEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub const BLOCK: &str = "numismatics:brass_depositor";
pub const MENU: &str = "numismatics:brass_depositor";

/// The block container: the hopper-insertable coin input and the card slot.
pub const INPUT_SLOT: u32 = 0;
pub const CARD_SLOT: u32 = 1;

/// Menu slots: six coin displays then the card.
const COIN_SLOTS: usize = 6;
const CARD_MENU_SLOT: usize = 6;
const MENU_SLOTS: usize = 7;

const OWNER: &str = "Owner";
const INVENTORY: &str = "Inventory";
const COIN: &str = "Coin";
const PRICES: &str = "Prices";

static BLOCK_KEY: OnceLock<mod_api::BlockKey> = OnceLock::new();

thread_local! {
    /// The open menu's block, keyed by player UUID: `(level, pos, window)`.
    static SESSIONS: RefCell<HashMap<u128, (LevelRef, [i32; 3], i32)>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Debug, PartialEq)]
struct Saved {
    owner: Option<u128>,
    /// Players trusted through ID cards in the trust list.
    trust: Vec<u128>,
    /// Coins held, by denomination.
    coins: [i32; 6],
    /// The denomination the block accepts and deposits.
    coin: Coin,
    /// The price per denomination, in coins.
    prices: [i32; 6],
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            owner: None,
            trust: Vec::new(),
            coins: [0; 6],
            coin: Coin::Spur,
            prices: [0; 6],
        }
    }
}

impl Saved {
    fn read(nbt: &Compound) -> Saved {
        let owner = nbt.get(&OWNER.into()).and_then(crate::account::tag_uuid);
        let mut coins = [0; 6];
        if let Some(Tag::Compound(inventory)) = nbt.get(&INVENTORY.into()) {
            for coin in Coin::ALL {
                if let Some(Tag::Int(count)) = inventory.get(&coin.name().into()) {
                    coins[coin.ordinal()] = *count;
                }
            }
        }
        let coin = match nbt.get(&COIN.into()) {
            Some(Tag::Int(index)) => Coin::from_ordinal(*index),
            _ => Coin::Spur,
        };
        let mut prices = [0; 6];
        if let Some(Tag::Compound(price_tag)) = nbt.get(&PRICES.into()) {
            for coin in Coin::ALL {
                if let Some(Tag::Int(count)) = price_tag.get(&coin.name().into()) {
                    prices[coin.ordinal()] = (*count).max(0);
                }
            }
        }
        let trust = crate::trust_list::trusted(nbt);
        Saved { owner, trust, coins, coin, prices }
    }

    fn value(&self) -> i32 {
        // A corrupt saved count must not overflow the total: saturate instead.
        Coin::ALL.into_iter().fold(0i32, |total, coin| {
            total.saturating_add(coin.to_spurs(self.coins[coin.ordinal()]))
        })
    }

    fn is_empty(&self) -> bool {
        self.value() == 0
    }

    fn count(&self, coin: Coin) -> i32 {
        self.coins[coin.ordinal()]
    }

    fn add(&mut self, coin: Coin, count: i32) {
        self.coins[coin.ordinal()] = self.coins[coin.ordinal()].saturating_add(count);
    }

    fn subtract(&mut self, coin: Coin, count: i32) {
        self.coins[coin.ordinal()] = (self.coins[coin.ordinal()] - count).max(0);
    }

    fn to_data(&self) -> Compound {
        let mut inventory = Compound::new();
        for coin in Coin::ALL {
            let count = self.coins[coin.ordinal()];
            if count > 0 {
                inventory.insert(coin.name().into(), Tag::Int(count));
            }
        }
        let mut data = Compound::new();
        if let Some(owner) = self.owner {
            data.insert(OWNER.into(), crate::account::uuid_tag(owner));
        }
        data.insert(INVENTORY.into(), Tag::Compound(inventory));
        data.insert(COIN.into(), Tag::Int(self.coin.ordinal() as i32));
        let mut price_tag = Compound::new();
        for coin in Coin::ALL {
            price_tag.insert(coin.name().into(), Tag::Int(self.prices[coin.ordinal()]));
        }
        data.insert(PRICES.into(), Tag::Compound(price_tag));
        data
    }

    fn price(&self, coin: Coin) -> i32 {
        self.prices[coin.ordinal()]
    }

    fn total_price(&self) -> i32 {
        Coin::ALL.into_iter().fold(0i32, |total, coin| {
            total.saturating_add(coin.to_spurs(self.price(coin)))
        })
    }
}

pub fn register(r: &mut dyn Registrar) {
    let key = r.block_key(BLOCK);
    let _ = BLOCK_KEY.set(key);
    r.block_container(
        &key,
        ModContainer {
            slots: 2,
            // A hopper above fills the input; the card slot is menu-only.
            faces: [
                Vec::new(),
                vec![INPUT_SLOT as usize],
                Vec::new(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ],
            inputs: vec![INPUT_SLOT as usize],
            outputs: Vec::new(),
            insert_rules: vec![
                ModContainerInsertRule::OnlyWhenEmpty,
                ModContainerInsertRule::OnlyWhenEmpty,
            ],
            menu: None,
        },
    );
    let kind = r
        .block_entity_type("andesite_depositor")
        .blocks(&[BLOCK])
        .build();
    if let Err(e) = r.block_entity_part(&kind, DepositorPart) {
        log::error!("the andesite depositor's block entity was refused: {e:?}");
    }
    r.block_part(key, DepositorPart);
    r.menu_part(MENU, DepositorPart);
    let _ = r.register_menu_screen(MENU, Arc::new(depositor_screen));
}

fn coin_item(coin: Coin) -> Option<mod_api::ItemKey> {
    items::coin_item_key(coin)
}

fn facing(state: BlockState, host: &dyn Host) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .map(str::to_owned)
}

fn state_bool(state: BlockState, host: &dyn Host, key: &str) -> bool {
    let facts = host.block_states();
    state.property(&facts, key).ok().flatten() == Some("true")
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

/// The saved data of the block entity at `pos`, if any.
fn saved_at(
    host: &dyn Host,
    level: LevelRef,
    pos: [i32; 3],
) -> Option<(mod_api::BlockEntityRef, Saved)> {
    let be = host.block_entity(level, pos)?;
    let data = be.data(host)?;
    Some((be, Saved::read(&data)))
}

struct DepositorPart;

impl DepositorPart {
    /// `AbstractDepositorBlock.activate`: sets `powered`, whose two-tick
    /// scheduled tick the block clears.
    fn activate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
        let Some(state) = level.block_state(&*host, pos) else {
            return;
        };
        if state_bool(state, &*host, "powered") || state_bool(state, &*host, "locked") {
            return;
        }
        let _ = level.set_block_property(
            host,
            pos,
            "powered",
            "true",
            BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
        );
        if let Some(block) = BLOCK_KEY.get().copied() {
            // `level.scheduleTick(pos, this, 2)`.
            let _ = level.schedule_block_tick(
                host,
                pos,
                block,
                2,
                mod_api::TickPriority::Normal,
            );
        }
    }
}

#[mod_api::sunrise_part]
impl BlockPart for DepositorPart {
    /// `AndesiteDepositorBlock.useItemOn`: a vertical face opens the menu; the
    /// front face deposits a coin.
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click: BlockClick<'_> = *event.click;
        let vertical = matches!(click.hit.face, [0, 1, 0] | [0, -1, 0]);
        let facing = facing(event.state, host_of(&host));

        if vertical {
            let HostSide::Server(host) = host else {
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
            let Some((be, mut saved)) = saved_at(&*host, level, click.pos) else {
                return Some(InteractionResult::Success);
            };
            // `ensureOwned` then the trust check.
            if saved.owner.is_none() {
                saved.owner = Some(uuid);
                let _ = be.merge_data(host, saved.to_data());
            }
            if is_trusted(&saved, uuid) {
                open_menu(host, player, level, click.pos);
            }
            return Some(InteractionResult::Success);
        }

        // The face away from the front is left to the block behind it.
        if facing.as_deref().map(direction_of) != Some(click.hit.face) {
            return None;
        }

        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let Some(level) = host.level(click.dimension.key().id()) else {
            return Some(InteractionResult::Consume);
        };
        let Some((be, mut saved)) = saved_at(&*host, level, click.pos) else {
            return Some(InteractionResult::Consume);
        };
        let Some(state) = level.block_state(&*host, click.pos) else {
            return Some(InteractionResult::Consume);
        };
        if state_bool(state, &*host, "powered") || state_bool(state, &*host, "locked") {
            return Some(InteractionResult::Fail);
        }
        let Some(player) = host.player(click.player) else {
            return Some(InteractionResult::Consume);
        };
        let Some(uuid) = player.entity().uuid(host) else {
            return Some(InteractionResult::Consume);
        };
        let total = saved.total_price();

        // `SliderStylePriceBehaviour.deduct`: a card in hand pays from its account,
        // else the exact price is taken from the player's coins.
        let stack = click.stack.cloned();
        let paid = if total == 0 {
            true
        } else {
            let from_card = stack
                .as_ref()
                .is_some_and(|stack| pay_card_amount(stack, Some(uuid), total));
            from_card || extract_prices(host, click.player, &saved.prices)
        };
        if paid {
            // `addCoinsToSelf`: the paid coins go into the block's bag.
            for coin in Coin::ALL {
                let count = saved.price(coin);
                if count > 0 {
                    saved.add(coin, count);
                }
            }
            let _ = be.merge_data(host, saved.to_data());
            DepositorPart::activate(host, level, click.pos);
        }
        Some(InteractionResult::Consume)
    }

    /// The same menu from an empty hand.
    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = *event.click;
        let vertical = matches!(click.hit.face, [0, 1, 0] | [0, -1, 0]);
        if !vertical {
            return None;
        }
        let HostSide::Server(host) = host else {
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
        let Some((be, mut saved)) = saved_at(&*host, level, click.pos) else {
            return Some(InteractionResult::Success);
        };
        if saved.owner.is_none() {
            saved.owner = Some(uuid);
            let _ = be.merge_data(host, saved.to_data());
        }
        if is_trusted(&saved, uuid) {
            open_menu(host, player, level, click.pos);
        }
        Some(InteractionResult::Success)
    }

    /// `AbstractDepositorBlock.setPlacedBy`: the placer owns the block.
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

    /// `AbstractDepositorBlock.tick`: the scheduled tick clears `powered`.
    fn tick_block(
        &self,
        level: &mut dyn LevelWriteHost,
        event: &mut mod_api::TickBlockEvent,
    ) -> Flow {
        if Some(event.state.block()) != BLOCK_KEY.get().copied() {
            return Flow::Continue;
        }
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let facts = level.block_states();
        let powered = event
            .state
            .property(&facts, "powered")
            .ok()
            .flatten()
            == Some("true");
        if powered {
            let _ = level.set_block_property(
                pos,
                "powered",
                "false",
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
        }
        Flow::Continue
    }

    /// `AbstractDepositorBlock.neighborChanged`: a neighbour signal locks it.
    fn neighbor_changed(&self, level: &mut dyn LevelWriteHost, event: &mut NeighborChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        let Some(has_signal) = level.has_neighbor_signal(pos) else {
            return;
        };
        let facts = level.block_states();
        let locked = event
            .state
            .property(&facts, "locked")
            .ok()
            .flatten()
            == Some("true");
        if locked != has_signal {
            let _ = level.set_block_property(
                pos,
                "locked",
                if has_signal { "true" } else { "false" },
                BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS,
            );
        }
    }

}

/// `AbstractDepositorBlock.onRemove`: the bag's coins drop too. The card
/// and input are container slots, which the game drops itself.
pub fn block_drops(level: &dyn mod_api::LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if level.state_block(event.state) != Some(BLOCK) {
            return Flow::Continue;
        }
        let Some(data) = event.block_entity_data else {
            return Flow::Continue;
        };
        let saved = Saved::read(data);
        for coin in Coin::ALL {
            let count = saved.count(coin);
            if count <= 0 {
                continue;
            }
            let Some(key) = coin_item(coin) else { continue };
            // Coin items are declared with vanilla's 64 stack size.
            let max = 64;
            let mut left = count;
            while left > 0 {
                let take = left.min(max) as u32;
                let Some(stack) = ItemStack::new(key, take) else { break };
                let at = event.pos;
                let mut drop = mod_api::ItemDrop::new(
                    stack,
                    [
                        f64::from(at.x) + 0.5,
                        f64::from(at.y) + 0.5,
                        f64::from(at.z) + 0.5,
                    ],
                    [0.0; 3],
                    10,
                );
                drop.pickup_delay = 10;
                if event.drops.push(drop).is_err() {
                    break;
                }
                left -= take as i32;
            }
        }
    Flow::Continue
}

/// The face offset a `facing` name is, as `BlockHit.face` reports it.
fn direction_of(facing: &str) -> [i32; 3] {
    match facing {
        "down" => [0, -1, 0],
        "up" => [0, 1, 0],
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

fn host_of<'a, 'b>(host: &'a HostSide<'b>) -> &'a dyn Host {
    match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

/// A card in hand paying `spurs`: a plain card from its account (if the player
/// is authorized), an authorized card from its sub-account.
fn pay_card_amount(stack: &ItemStack, player: Option<u128>, spurs: i32) -> bool {
    if let Some(pair) = items::authorized_pair(stack) {
        let auth = Authorization::Player {
            personal_id: player,
            authorization_id: pair.authorization_id,
        };
        return bank::with(|bank| {
            let Some(account) = bank.get_mut(pair.account_id) else {
                return false;
            };
            account.spend_from_sub_account(&auth, spurs)
        });
    }
    if let Some(account_id) = items::card_account(stack) {
        let Some(player) = player else { return false };
        return bank::with(|bank| {
            let Some(account) = bank.get_mut(account_id) else {
                return false;
            };
            if !account.is_authorized(Some(player)) {
                return false;
            }
            account.deduct(spurs, false)
        });
    }
    false
}

/// `CoinItem.extract(player, hand, prices, false)`: takes the priced coins from
/// the player's whole inventory, all or nothing.
fn extract_prices(host: &mut dyn ServerHost, player: u128, prices: &[i32; 6]) -> bool {
    // What the player carries, slot by slot.
    let mut carries: Vec<(i32, ItemStack)> = Vec::new();
    let mut have = [0i32; 6];
    for slot in 0..36 {
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else {
            continue;
        };
        if let Some(coin) = coin_of(&*host, &stack) {
            have[coin.ordinal()] = have[coin.ordinal()].saturating_add(stack.count() as i32);
            carries.push((slot, stack));
        }
    }
    if Coin::ALL
        .into_iter()
        .any(|coin| have[coin.ordinal()] < prices[coin.ordinal()])
    {
        return false;
    }
    let mut left = *prices;
    let mut takes: Vec<(i32, ItemStack, u32)> = Vec::new();
    for (slot, stack) in carries {
        let Some(coin) = coin_of(&*host, &stack) else {
            continue;
        };
        if left[coin.ordinal()] <= 0 {
            continue;
        }
        let take = (stack.count() as i32).min(left[coin.ordinal()]) as u32;
        left[coin.ordinal()] -= take as i32;
        takes.push((slot, stack, take));
    }
    let committed = host
        .transaction(|host, tx| -> Result<(), ()> {
            for (slot, stack, take) in &takes {
                ItemPlace::PlayerSlot { player, slot: *slot }
                    .extract(host, tx, &ItemResource::of(stack), *take)
                    .map_err(|_| ())?;
            }
            Ok(())
        })
        .is_ok();
    // A refused transaction leaves the coins in place.
    committed && left.iter().all(|n| *n == 0)
}

/// Opens the depositor menu, filling its coin display slots from the bag.
fn open_menu(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, pos: [i32; 3]) -> bool {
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
        Text::translate("block.numismatics.andesite_depositor", Vec::new()),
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
        sessions.insert(player.uuid(), (level, pos, window));
    });
    let items = display_items(host, level, pos);
    let _ = menu.set_items(host, items);
    let prices = saved_at(&*host, level, pos).map(|(_, saved)| saved.prices).unwrap_or([0; 6]);
    for (index, price) in prices.iter().enumerate() {
        let _ = menu.set_data_slot(host, index, *price);
    }
    true
}

/// The menu's seven slots: six coin stacks then the card.
fn display_items(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; MENU_SLOTS];
    let Some((be, saved)) = saved_at(&*host, level, pos) else {
        return items;
    };
    for coin in Coin::ALL {
        let count = saved.count(coin);
        if count <= 0 {
            continue;
        }
        let Some(key) = coin_item(coin) else { continue };
        let max = host.max_stack_size(key).unwrap_or(64);
        let shown = (count as u32).min(max);
        if let Some(mut stack) = ItemStack::new(key, shown) {
            if count as u32 > max {
                let _ = stack.set(&items::IntComponent(items::COIN_DISPLAYED_COUNT), count);
            }
            items[coin.ordinal()] = Some(stack);
        }
    }
    if let Ok(card) = be.item_slot(&*host, CARD_SLOT) {
        items[CARD_MENU_SLOT] = card;
    }
    items
}

fn save_bag(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], saved: &Saved) {
    let Some(be) = host.block_entity(level, pos) else {
        return;
    };
    let _ = be.merge_data(host, saved.to_data());
}

/// Upstream's `AnyCardSlot.BoundAnyCardSlot`: a bank card or authorized card
/// bound to an account.
fn is_bound_card(_host: &dyn Host, stack: &ItemStack) -> bool {
    card_account(stack).is_some() || items::authorized_pair(stack).is_some()
}

#[mod_api::sunrise_part]
impl MenuPart for DepositorPart {
    /// Upstream's virtual slots: a coin slot shows the bag, and clicks move
    /// coins between it and the cursor.
    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        let Some((level, pos, window)) = SESSIONS.with_borrow(|s| s.get(&event.uuid).copied()) else {
            return Flow::Continue;
        };
        if window != event.window {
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
        let Some((_be, mut saved)) = saved_at(&*host, level, pos) else {
            return Flow::Cancel;
        };
        let carried = menu.carried(&*host).flatten();

        // Shift-click from the player's inventory: coins go into the bag.
        if event.mode == 1
            && let Some(mod_api::MenuSlotBacking::Player(index)) =
                menu.slot_backing(&*host, slot)
            && let Some(Some(stack)) = menu.slot(&*host, slot)
            && let Some(coin) = coin_of(&*host, &stack)
        {
            saved.add(coin, stack.count() as i32);
            save_bag(host, level, pos, &saved);
            let place = ItemPlace::PlayerSlot {
                player: event.uuid,
                slot: index as i32,
            };
            let count = stack.count();
            let _ = host.transaction(|host, tx| -> Result<(), ()> {
                place
                    .extract(host, tx, &ItemResource::of(&stack), count)
                    .map_err(|_| ())?;
                Ok(())
            });
            let items = display_items(host, level, pos);
            let _ = menu.set_items(host, items);
            return Flow::Cancel;
        }

        if slot < COIN_SLOTS {
            // Only a pick or a quick move; swaps and drags are refused.
            if event.mode != 0 && event.mode != 1 {
                return Flow::Cancel;
            }
            let coin = Coin::ALL[slot];
            let held = saved.count(coin);
            let one = event.button == 1;
            if event.mode == 1 {
                // Shift-click: move a stack of the bag into the player's inventory.
                if held <= 0 {
                    return Flow::Cancel;
                }
                let max = coin_item(coin)
                    .and_then(|key| host.max_stack_size(key))
                    .unwrap_or(64) as i32;
                let take = held.min(max);
                let moved = give_player_inventory(host, event.uuid, coin, take);
                saved.subtract(coin, moved);
            } else {
                match &carried {
                    Some(stack) if coin_of(&*host, stack) == Some(coin) => {
                        let add = if one { 1 } else { stack.count() as i32 };
                        let moved = take_cursor(host, menu, stack, add);
                        saved.add(coin, moved);
                    }
                    Some(_) => return Flow::Cancel,
                    None => {
                        if held <= 0 {
                            return Flow::Cancel;
                        }
                        let max = coin_item(coin)
                            .and_then(|key| host.max_stack_size(key))
                            .unwrap_or(64) as i32;
                        let take = held.min(if one { 1 } else { max });
                        let moved = give_cursor(host, menu, coin, take);
                        saved.subtract(coin, moved);
                    }
                }
            }
            save_bag(host, level, pos, &saved);
            let items = display_items(host, level, pos);
            let _ = menu.set_items(host, items);
            return Flow::Cancel;
        }

        if slot == CARD_MENU_SLOT
            && let Some(stack) = &carried
            && !is_bound_card(&*host, stack)
        {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// The price buttons the screen sends: `coin * 2` minus, `coin * 2 + 1`
    /// plus; ids over 1000 are a right click, worth eight.
    fn menu_button(&self, event: &mut mod_api::MenuButtonEvent<'_>) {
        if event.context.id == crate::trust_list::OPEN_BUTTON {
            let host = event.subject.host();
            let Some((level, pos, _)) =
                SESSIONS.with_borrow(|s| s.get(&event.context.player).copied())
            else {
                return;
            };
            let Some(player) = host.player(event.context.player) else {
                return;
            };
            crate::trust_list::open(host, player, level, pos, None);
            return;
        }
        let host = event.subject.host();
        let Some((level, pos, _)) = SESSIONS.with_borrow(|s| s.get(&event.context.player).copied())
        else {
            return;
        };
        let Some((be, mut saved)) = saved_at(&*host, level, pos) else {
            return;
        };
        let raw = event.context.id;
        let (id, step) = if raw >= 1000 { (raw - 1000, 8) } else { (raw, 1) };
        let Some(coin) = Coin::ALL.get((id / 2) as usize).copied() else {
            return;
        };
        let current = saved.prices[coin.ordinal()];
        let next = if id % 2 == 1 {
            current.saturating_add(step)
        } else {
            (current - step).max(0)
        };
        saved.prices[coin.ordinal()] = next;
        let _ = be.merge_data(host, saved.to_data());
        if let Some(menu) = host
            .player(event.context.player)
            .and_then(|player| player.container_menu(&*host))
        {
            let _ = menu.set_data_slot(host, coin.ordinal(), next);
        }
    }

    /// The card slot accepts only cards (upstream's `AnyCardSlot`) and holds one.
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.slot != CARD_MENU_SLOT {
            return;
        }
        event.may_place = is_bound_card(host, event.stack);
        event.max_stack = 1;
    }

    /// The card slot changed: write it straight to the block entity, so the
    /// lazy tick keeps seeing it while the menu is open.
    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(pos) = event.context.pos else {
            return;
        };
        let Some(player) = event.context.player else {
            return;
        };
        let Some((level, session_pos, _)) = SESSIONS.with_borrow(|s| s.get(&player).copied()) else {
            return;
        };
        if session_pos != pos {
            return;
        }
        let Some(be) = host.block_entity(level, pos) else {
            return;
        };
        let card = event
            .context
            .slot(mod_api::MenuContainer::Main, CARD_MENU_SLOT);
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            be.set_item_slot(host, tx, CARD_SLOT, card).map_err(|_| ())?;
            Ok(())
        });
        let _ = be.set_changed(host);
    }

    /// The menu closed: put the card slot's final stack back on the block.
    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let Some((level, pos, window)) = SESSIONS.with_borrow_mut(|s| s.remove(&event.uuid)) else {
            return;
        };
        if window != event.window {
            return;
        }
        let card = event.owned_slots.get(CARD_MENU_SLOT).cloned().flatten();
        let Some(be) = host.block_entity(level, pos) else {
            return;
        };
        let _ = host.transaction(|host, tx| -> Result<(), ()> {
            be.set_item_slot(host, tx, CARD_SLOT, card).map_err(|_| ())?;
            Ok(())
        });
        let _ = be.set_changed(host);
    }
}

/// Put `count` coins of `coin` on the cursor, returning how many moved.
fn give_cursor(host: &mut dyn ServerHost, menu: mod_api::MenuRef, coin: Coin, count: i32) -> i32 {
    if count <= 0 {
        return 0;
    }
    let Some(key) = coin_item(coin) else {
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

/// Take up to `count` coins of `stack` off the cursor, returning how many moved.
fn take_cursor(host: &mut dyn ServerHost, menu: mod_api::MenuRef, stack: &ItemStack, count: i32) -> i32 {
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

/// Insert up to `count` coins into the player's inventory, returning how many moved.
fn give_player_inventory(host: &mut dyn ServerHost, player: u128, coin: Coin, count: i32) -> i32 {
    if count <= 0 {
        return 0;
    }
    let Some(key) = coin_item(coin) else {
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

fn depositor_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; MENU_SLOTS];
    // Upstream's AndesiteDepositorMenu: coins at y = 91, card at x = 11.
    for (index, slot) in slots.iter_mut().enumerate().take(COIN_SLOTS) {
        *slot = Some(ScreenSlot {
            position: [29.0 + index as f32 * 18.0, 91.0],
            no_item_icon: None,
            ..Default::default()
        });
    }
    slots[CARD_MENU_SLOT] = Some(ScreenSlot {
        position: [11.0, 91.0],
        // The jar's empty-slot outline for the card slot.
        no_item_icon: Some("numismatics:item/any_card_outline".to_owned()),
        ..Default::default()
    });
    let layout = MenuScreenLayout {
        width: 176.0,
        height: 227.0,
        slots,
        inventory_x: 31.0,
        inventory_y: 99.0,
        own_labels: false,
        own_background: true,
        ..Default::default()
    };
    let mut screen = MenuScreen::new(layout).with_draw(
        |host, frame: MenuScreenFrame<'_>, draw: &mut dyn DrawContext| {
            let [ox, oy] = frame.origin;
            // A plain panel; upstream's GUI texture stays in the jar.
            draw.fill([ox, oy, 176.0, 227.0], 0xFF_C6C6C6);
            draw.fill([ox + 4.0, oy + 4.0, 168.0, 219.0], 0xFF_8B8B8B);
            for index in 0..=COIN_SLOTS {
                draw.sprite(
                    "minecraft:container/slot",
                    [0.0, 0.0, 18.0, 18.0],
                    [ox + 10.0 + index as f32 * 18.0, oy + 90.0, 18.0, 18.0],
                    None,
                );
            }
            // The trust-list button.
            draw.fill([ox + 158.0, oy + 6.0, 12.0, 12.0], 0xFF55_8844);
            draw.text("T", [ox + 161.0, oy + 8.0], 0xFFFF_FFFF, false);
            // The price rows, replacing upstream's scroll-value sliders.
            for coin in Coin::ALL {
                let row = coin.ordinal() as f32;
                let y = oy + 18.0 + row * 14.0;
                let name = host
                    .translate(coin.translation_key().as_str())
                    .unwrap_or_else(|| coin.name().to_owned());
                let price = frame.data.get(coin.ordinal()).copied().unwrap_or(0);
                draw.text(&name, [ox + 92.0, y], 0xFF40_4040, false);
                draw.text(&price.to_string(), [ox + 132.0, y], 0xFF00_0080, false);
                draw.fill([ox + 118.0, y, 8.0, 8.0], 0xFF80_8080);
                draw.text("-", [ox + 120.0, y + 1.0], 0xFFFF_FFFF, false);
                draw.fill([ox + 150.0, y, 8.0, 8.0], 0xFF80_8080);
                draw.text("+", [ox + 152.0, y + 1.0], 0xFFFF_FFFF, false);
            }
        },
    );
    screen = screen.with_click(|_host, frame, right| {
        let [x, y] = frame.at;
        let extra = if right { 1000 } else { 0 };
        if (158.0..170.0).contains(&x) && (6.0..18.0).contains(&y) {
            return Some(crate::trust_list::OPEN_BUTTON);
        }
        for coin in Coin::ALL {
            let row = coin.ordinal() as f32;
            let top = 18.0 + row * 14.0;
            if (x - 118.0).abs() <= 5.0 && (y - top).abs() <= 5.0 {
                return Some(coin.ordinal() as i32 * 2 + extra);
            }
            if (x - 150.0).abs() <= 5.0 && (y - top).abs() <= 5.0 {
                return Some(coin.ordinal() as i32 * 2 + 1 + extra);
            }
        }
        None
    });
    Some(screen)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bag_round_trips_through_the_saved_keys() {
        let mut saved = Saved::default();
        saved.owner = Some(7);
        saved.coin = Coin::Crown;
        saved.add(Coin::Cog, 3);
        saved.add(Coin::Spur, 9);
        let data = saved.to_data();
        assert_eq!(Saved::read(&data), saved);
    }

    #[test]
    fn an_empty_bag_saves_no_coin_entries() {
        let data = Saved::default().to_data();
        let Tag::Compound(inventory) = data.get(&INVENTORY.into()).unwrap() else {
            panic!("inventory is a compound");
        };
        assert!(inventory.is_empty());
        assert_eq!(Saved::read(&data).coins, [0; 6]);
    }

    #[test]
    fn prices_round_trip_and_total_in_spurs() {
        let mut saved = Saved::default();
        saved.prices[Coin::Cog.ordinal()] = 2;
        saved.prices[Coin::Spur.ordinal()] = 3;
        assert_eq!(saved.total_price(), 131);
        let data = saved.to_data();
        assert_eq!(Saved::read(&data), saved);
        // A negative saved price reads as zero.
        let mut prices = Compound::new();
        prices.insert("cog".into(), Tag::Int(-4));
        let mut data = Compound::new();
        data.insert(PRICES.into(), Tag::Compound(prices));
        assert_eq!(Saved::read(&data).price(Coin::Cog), 0);
    }

    #[test]
    fn the_bag_value_sums_its_denominations() {
        let mut saved = Saved::default();
        saved.add(Coin::Cog, 2);
        saved.add(Coin::Bevel, 1);
        assert_eq!(saved.value(), 136);
        saved.subtract(Coin::Cog, 5);
        assert_eq!(saved.value(), 8);
        assert!(!saved.is_empty());
        saved.subtract(Coin::Bevel, 1);
        assert!(saved.is_empty());
    }

    #[test]
    fn an_unknown_coin_ordinal_reads_as_the_last_coin() {
        let mut data = Compound::new();
        data.insert(COIN.into(), Tag::Int(99));
        assert_eq!(Saved::read(&data).coin, Coin::Sun);
        data.insert(COIN.into(), Tag::Int(-4));
        assert_eq!(Saved::read(&data).coin, Coin::Spur);
    }

    #[test]
    fn faces_follow_the_facing_name() {
        assert_eq!(direction_of("north"), [0, 0, -1]);
        assert_eq!(direction_of("south"), [0, 0, 1]);
        assert_eq!(direction_of("west"), [-1, 0, 0]);
        assert_eq!(direction_of("east"), [1, 0, 0]);
        assert_eq!(direction_of("up"), [0, 1, 0]);
        assert_eq!(direction_of("down"), [0, -1, 0]);
        assert_eq!(direction_of("garbage"), [1, 0, 0]);
    }
}

/// The block entity: the input slot empties into the bag every ten ticks and a
/// bound card moves the bag into its account.
#[mod_api::sunrise_part]
impl BlockEntityPart for DepositorPart {
    /// `AndesiteDepositorBlockEntity.lazyTick`, run every ten ticks.
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((me, pos, level, mut saved)) = event
            .subject
            .with_view(|v| (v.handle(), v.position(), v.level(), Saved::read(v.nbt())))
        else {
            return;
        };
        let changed = {
            let host = event.subject.host();
            let Some(game_time) = level.game_time(&*host) else {
                return;
            };
            // Upstream's lazy tick runs every ten ticks.
            if game_time % 10 != 0 {
                return;
            }
            let mut changed = false;

            // The input slot's coins join the bag, and the slot empties.
            if let Ok(Some(input)) = me.item_slot(&*host, INPUT_SLOT) {
                if let Some(coin) = coin_of(&*host, &input) {
                    saved.add(coin, input.count() as i32);
                    changed = true;
                    if coin == saved.coin {
                        DepositorPart::activate(host, level, pos);
                    }
                }
                let _ = host.transaction(|host, tx| me.set_item_slot(host, tx, INPUT_SLOT, None));
            }

            // A bound card moves the bag into its account.
            if let Ok(Some(card)) = me.item_slot(&*host, CARD_SLOT)
                && !saved.is_empty()
            {
                if let Some(pair) = items::authorized_pair(&card) {
                    let auth = Authorization::Automation {
                        personal_id: None,
                        authorization_id: pair.authorization_id,
                    };
                    bank::with(|bank| {
                        let Some(account) = bank.get_mut(pair.account_id) else {
                            return;
                        };
                        for coin in Coin::ALL {
                            let count = saved.count(coin);
                            if count > 0 && account.spend_from_sub_account(&auth, coin.to_spurs(count)) {
                                saved.subtract(coin, count);
                                changed = true;
                            }
                        }
                    });
                } else if let Some(account_id) = items::card_account(&card) {
                    bank::with(|bank| {
                        let Some(account) = bank.get_mut(account_id) else {
                            return;
                        };
                        for coin in Coin::ALL {
                            let count = saved.count(coin);
                            if count > 0 {
                                account.deposit_coin(coin, count);
                                saved.subtract(coin, count);
                                changed = true;
                            }
                        }
                    });
                }
            }
            changed
        };

        if changed {
            let data = saved.to_data();
            event.subject.with_view(|mut v| {
                for (key, value) in data {
                    v.set_nbt(key, Some(value));
                }
            });
            let host = event.subject.host();
            let _ = me.set_changed(host);
        }
    }
}
