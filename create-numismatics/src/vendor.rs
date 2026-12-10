//! The vendor (and its creative variant), ported from upstream's
//! `content/vendor/` (`VendorBlock`, `VendorBlockEntity`, `VendorMenu`,
//! `VendorScreen`, `FilteringSlot`) and `SliderStylePriceBehaviour`.
//!
//! A vendor is a player shop with nine stock slots, a filter, a card slot, a
//! coin bag and a per-denomination price. Right-clicking trades: in SELL mode
//! the player pays the price and gets the filtered stock, in BUY mode the
//! player hands over the filtered item and is paid. Shift-right-clicking opens
//! the configuration menu for the owner.
//!
//! Not ported: Create's special `FilterItem` filters (matching is by item and
//! components), the goggles tooltip, the trust-list screen, and the item
//! renderer on the block. The price sliders are +/- buttons in the menu.

use crate::account::Authorization;
use crate::bank;
use crate::coin::Coin;
use crate::items;
use mod_api::{
    BlockClick, BlockEntityPart, BlockPart, ClientHost, Compound, DrawContext, Flow, Hand, Host,
    HostBlockStates,
    HostSide, HostTransaction, InteractionResult, ItemPlace, ItemResource, ItemStack, LevelRef,
    MenuButtonEvent, MenuClickedEvent, MenuContainer, MenuPart, MenuRemovedEvent, MenuReplace,
    MenuScreen, MenuScreenFrame, MenuScreenLayout, MenuScreenOpen, MenuSlotChangedEvent,
    MenuSlotRulesEvent, ModMenuOpen, PlayerRef, Registrar, ScreenSlot, ServerHost, SetPlacedByEvent,
    SoundSource, Tag, Text, UseItemOnEvent,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};

pub const VENDOR: &str = "numismatics:vendor";
pub const CREATIVE_VENDOR: &str = "numismatics:creative_vendor";
pub const MENU: &str = "numismatics:vendor";

/// Block container slots: nine stock slots, the card and the filter.
const STOCK_SLOTS: usize = 9;
const CARD_SLOT: u32 = 9;
const FILTER_SLOT: u32 = 10;
const CONTAINER_SLOTS: usize = 11;

/// Menu slots: six coin displays, the card, the filter, then the nine stock slots.
const MENU_COINS: usize = 0;
const MENU_CARD: usize = 6;
const MENU_FILTER: usize = 7;
const MENU_STOCK: usize = 8;
const MENU_SLOTS: usize = MENU_STOCK + STOCK_SLOTS;

/// Button ids: `coin * 2` minus, `coin * 2 + 1` plus, plus 1000 for a right
/// click; the mode and extraction toggles sit above that.
const BUTTON_MODE: i32 = 2000;
const BUTTON_EXTRACTION: i32 = 2001;
const RIGHT_CLICK: i32 = 1000;

const OWNER: &str = "Owner";
const COINS: &str = "CoinInventory";
const PRICES: &str = "Prices";
const MODE: &str = "Mode";
const EXTRACTION: &str = "EnableAutomatedExtraction";

static BLOCK_KEYS: OnceLock<(mod_api::BlockKey, mod_api::BlockKey)> = OnceLock::new();

thread_local! {
    static SESSIONS: RefCell<HashMap<u128, (LevelRef, [i32; 3], i32)>> = RefCell::new(HashMap::new());
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Sell,
    Buy,
}

impl Mode {
    fn ordinal(self) -> i32 {
        match self {
            Mode::Sell => 0,
            Mode::Buy => 1,
        }
    }

    fn from_ordinal(value: i32) -> Mode {
        if value == 1 { Mode::Buy } else { Mode::Sell }
    }

    fn opposite(self) -> Mode {
        match self {
            Mode::Sell => Mode::Buy,
            Mode::Buy => Mode::Sell,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Saved {
    owner: Option<u128>,
    /// Players trusted through ID cards in the trust list.
    trust: Vec<u128>,
    coins: [i32; 6],
    prices: [i32; 6],
    mode: Mode,
    extraction: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            owner: None,
            trust: Vec::new(),
            coins: [0; 6],
            prices: [0; 6],
            mode: Mode::Sell,
            extraction: true,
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
                    coins[coin.ordinal()] = *count;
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
        let mode = match nbt.get(&MODE.into()) {
            Some(Tag::Int(value)) => Mode::from_ordinal(*value),
            _ => Mode::Sell,
        };
        let extraction = match nbt.get(&EXTRACTION.into()) {
            Some(Tag::Byte(value)) => *value != 0,
            _ => true,
        };
        let trust = crate::trust_list::trusted(nbt);
        Saved {
            owner,
            trust,
            coins,
            prices,
            mode,
            extraction,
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
            price_tag.insert(
                coin.name().into(),
                Tag::Int(self.prices[coin.ordinal()]),
            );
        }
        let mut data = Compound::new();
        if let Some(owner) = self.owner {
            data.insert(OWNER.into(), crate::account::uuid_tag(owner));
        }
        data.insert(COINS.into(), Tag::Compound(coin_tag));
        data.insert(PRICES.into(), Tag::Compound(price_tag));
        data.insert(MODE.into(), Tag::Int(self.mode.ordinal()));
        data.insert(EXTRACTION.into(), Tag::Byte(self.extraction as i8));
        data
    }

    #[allow(dead_code)] // Read by tests and the goggles/purchase display to come.
    fn total_price(&self) -> i32 {
        Coin::ALL.into_iter().fold(0i32, |total, coin| {
            total.saturating_add(coin.to_spurs(self.prices[coin.ordinal()]))
        })
    }
}

fn read_at(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<(mod_api::BlockEntityRef, Saved)> {
    let be = host.block_entity(level, pos)?;
    let data = be.data(host)?;
    Some((be, Saved::read(&data)))
}

fn save(host: &mut dyn ServerHost, be: mod_api::BlockEntityRef, saved: &Saved) {
    let _ = be.merge_data(host, saved.to_data());
}

fn is_creative(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level
        .block_state(host, pos)
        .and_then(|state| state.block().id(host))
        .is_some_and(|id| id == CREATIVE_VENDOR)
}

pub fn register(r: &mut dyn Registrar) {
    let vendor = r.block_key(VENDOR);
    let creative = r.block_key(CREATIVE_VENDOR);
    let _ = BLOCK_KEYS.set((vendor, creative));
    for key in [vendor, creative] {
        r.block_container(
            &key,
            mod_api::ModContainer {
                slots: CONTAINER_SLOTS,
                faces: std::array::from_fn(|_| (0..CONTAINER_SLOTS).collect()),
                inputs: (0..CONTAINER_SLOTS).collect(),
                outputs: (0..CONTAINER_SLOTS).collect(),
                insert_rules: vec![mod_api::ModContainerInsertRule::OnlyWhenEmpty; CONTAINER_SLOTS],
                menu: None,
            },
        );
        let kind = r
            .block_entity_type(if key == vendor { "vendor" } else { "creative_vendor" })
            .blocks(&[
                if key == vendor { VENDOR } else { CREATIVE_VENDOR },
            ])
            .build();
        // The two blocks share one block entity type upstream; give each its own
        // kind here, both handled by the same part.
        if let Err(e) = r.block_entity_part(&kind, VendorPart) {
            log::error!("the vendor's block entity was refused: {e:?}");
        }
        r.block_part(key, VendorPart);
    }
    r.menu_part(MENU, VendorPart);
    let _ = r.register_menu_screen(MENU, Arc::new(vendor_screen));
}

fn facing(state: mod_api::BlockState, host: &dyn Host) -> Option<String> {
    let facts = host.block_states();
    state.property(&facts, "facing").ok().flatten().map(str::to_owned)
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

/// A sound at the block, if the level is reachable.
fn play(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], id: &str) {
    let _ = level.play_sound(host, id, center(pos), SoundSource::Blocks, 0.5, 1.0, None);
}

/// Upstream's `matchesFilterItem(ItemStack, ItemStack)`: same item and the
/// same components (the repair-cost component aside, which the API does not
/// expose separately; item and components is the close match).
pub(crate) fn matches_filter(_host: &dyn Host, filter: &ItemStack, other: &ItemStack) -> bool {
    matches_filter_stack(filter, other)
}

/// The host-free matching rule.
pub(crate) fn matches_filter_stack(filter: &ItemStack, other: &ItemStack) -> bool {
    if filter.count() == 0 || other.count() == 0 {
        return false;
    }
    if filter.item() != other.item() {
        return false;
    }
    filter.components().map(|c| c.as_nbt()) == other.components().map(|c| c.as_nbt())
}

fn stock(host: &mut dyn ServerHost, be: mod_api::BlockEntityRef) -> [Option<ItemStack>; STOCK_SLOTS] {
    std::array::from_fn(|index| {
        be.item_slot(&*host, index as u32).ok().flatten()
    })
}

fn set_stock(
    host: &mut dyn ServerHost,
    be: mod_api::BlockEntityRef,
    index: usize,
    stack: Option<ItemStack>,
) {
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        be.set_item_slot(host, tx, index as u32, stack).map_err(|_| ())?;
        Ok(())
    });
}

/// The total matching stock count.
fn stock_count(host: &mut dyn ServerHost, be: mod_api::BlockEntityRef, filter: &ItemStack) -> i32 {
    stock(host, be)
        .into_iter()
        .flatten()
        .filter(|stack| matches_filter(&*host, filter, stack))
        .map(|stack| stack.count() as i32)
        .sum()
}

/// How many more filtered items fit, as `getSpace`.
fn space_for(host: &mut dyn ServerHost, be: mod_api::BlockEntityRef, filter: &ItemStack, max_multiplier: i32) -> i32 {
    let max = host.max_stack_size(filter.item()).unwrap_or(64) as i32;
    let mut space = 0;
    for existing in stock(host, be) {
        match existing {
            None => space += max,
            Some(stack) if matches_filter(&*host, filter, &stack) => {
                space += max - stack.count() as i32;
            }
            Some(_) => {}
        }
    }
    let mut multiplier = max_multiplier;
    while multiplier > 0 && space < filter.count() as i32 * multiplier {
        multiplier -= 1;
    }
    multiplier
}

struct VendorPart;

impl VendorPart {
    /// A card account paying `spurs`, if the card in hand names one.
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

    /// The price paid from the player: a card in hand first, then their coins.
    fn charge(
        host: &mut dyn ServerHost,
        player: u128,
        hand: Hand,
        prices: [i32; 6],
        times: i32,
    ) -> bool {
        let total = Coin::ALL.into_iter().fold(0i32, |sum, coin| {
            sum.saturating_add(coin.to_spurs(prices[coin.ordinal()] * times))
        });
        if total == 0 {
            return true;
        }
        let held = host
            .player(player)
            .map(|player| player.entity())
            .and_then(|entity| host.living(entity))
            .and_then(|living| living.with_hand_item(&*host, hand, |s| s.project()).flatten());
        if let Some(stack) = &held
            && VendorPart::pay_card(stack, Some(player), total)
        {
            return true;
        }
        // Then the exact coins, from the whole inventory.
        let mut wanted = [0i32; 6];
        for coin in Coin::ALL {
            wanted[coin.ordinal()] = prices[coin.ordinal()].saturating_mul(times);
        }
        extract_coins(host, player, &wanted)
    }
}

/// Takes the wanted coins from the player's inventory, all or nothing.
pub(crate) fn extract_coins(host: &mut dyn ServerHost, player: u128, wanted: &[i32; 6]) -> bool {
    let mut carries: Vec<(i32, ItemStack)> = Vec::new();
    let mut have = [0i32; 6];
    for slot in 0..36 {
        let place = ItemPlace::PlayerSlot { player, slot };
        let Some(stack) = place.with_stack(host, |s| s.project()).flatten() else {
            continue;
        };
        if let Some(coin) = items::coin_of(&*host, &stack) {
            have[coin.ordinal()] = have[coin.ordinal()].saturating_add(stack.count() as i32);
            carries.push((slot, stack));
        }
    }
    if Coin::ALL
        .into_iter()
        .any(|coin| have[coin.ordinal()] < wanted[coin.ordinal()])
    {
        return false;
    }
    let mut left = *wanted;
    let mut takes: Vec<(i32, ItemStack, u32)> = Vec::new();
    for (slot, stack) in carries {
        let Some(coin) = items::coin_of(&*host, &stack) else {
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
    committed && left.iter().all(|n| *n == 0)
}

fn give_player(host: &mut dyn ServerHost, player: u128, stack: ItemStack) {
    if let Some(player) = host.player(player) {
        let _ = player.give_stack(host, stack);
    }
}

/// The filter stack of a vendor, from its container slot.
fn filter_of(host: &dyn Host, be: mod_api::BlockEntityRef) -> Option<ItemStack> {
    be.item_slot(host, FILTER_SLOT).ok().flatten()
}

/// Pays `times` repetitions of the price out of the block's bag, then a card
/// account, returning how many repetitions could be paid.
fn pay_out(
    _host: &mut dyn ServerHost,
    be: mod_api::BlockEntityRef,
    saved: &mut Saved,
    card: Option<&ItemStack>,
    times: i32,
) -> i32 {
    let mut paid = 0;
    for _ in 0..times {
        // First check everything can be paid.
        let mut from_bag = [0i32; 6];
        let mut from_card = 0i32;
        for coin in Coin::ALL {
            let price = saved.prices[coin.ordinal()];
            if price <= 0 {
                continue;
            }
            let bag = saved.coins[coin.ordinal()];
            let take = bag.min(price);
            from_bag[coin.ordinal()] = take;
            from_card = from_card.saturating_add(coin.to_spurs(price - take));
        }
        let card_ok = from_card == 0
            || card.is_some_and(|card| VendorPart::pay_card(card, saved.owner, from_card));
        if !card_ok {
            break;
        }
        for coin in Coin::ALL {
            saved.coins[coin.ordinal()] -= from_bag[coin.ordinal()];
        }
        paid += 1;
    }
    let _ = be;
    paid
}

/// The coins of one price repetition, split into stacks.
fn price_stacks(host: &mut dyn ServerHost, prices: [i32; 6]) -> Vec<ItemStack> {
    let mut stacks = Vec::new();
    for coin in Coin::ALL {
        let mut left = prices[coin.ordinal()];
        let Some(key) = items::coin_item_key(coin) else {
            continue;
        };
        let max = host.max_stack_size(key).unwrap_or(64) as i32;
        while left > 0 {
            let count = left.min(max);
            if let Some(stack) = ItemStack::new(key, count as u32) {
                stacks.push(stack);
            }
            left -= count;
        }
    }
    stacks
}

#[mod_api::sunrise_part]
impl BlockPart for VendorPart {
    /// `VendorBlock.useItemOn`: a sneak opens the menu for the owner, any
    /// other click trades.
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
        let sneaking =
            player.entity().is_shift_key_down(&*host) == Some(true);
        let creative = is_creative(&*host, level, click.pos);

        let trusted = crate::admin::is_admin(uuid)
            || if creative {
                player.is_creative(&*host) == Some(true)
            } else {
                saved.owner.is_none()
                    || saved.owner == Some(uuid)
                    || saved.trust.contains(&uuid)
            };
        if sneaking {
            if saved.owner.is_none() {
                saved.owner = Some(uuid);
                save(host, be, &saved);
            }
            if trusted {
                open_menu(host, player, level, click.pos);
                return Some(InteractionResult::Success);
            }
        }

        let Some(filter) = filter_of(&*host, be) else {
            return Some(InteractionResult::Consume);
        };

        match saved.mode {
            Mode::Sell => {
                if filter.count() == 0 {
                    return Some(InteractionResult::Consume);
                }
                let mut multiplier = if sneaking {
                    (host.max_stack_size(filter.item()).unwrap_or(64) as i32)
                        / filter.count() as i32
                } else {
                    1
                };
                let available = if creative {
                    i32::MAX
                } else {
                    stock_count(host, be, &filter)
                };
                while multiplier > 0 && multiplier * filter.count() as i32 > available {
                    multiplier -= 1;
                }
                if multiplier <= 0 {
                    notify(host, uuid, "gui.numismatics.vendor.out_of_stock");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                let paid = VendorPart::charge(
                    host,
                    uuid,
                    click.hand,
                    saved.prices,
                    multiplier,
                );
                if !paid {
                    notify(host, uuid, "gui.numismatics.vendor.insufficient_funds");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                // Hand out the stock (or the filter's stack on a creative vendor).
                if creative {
                    let mut output = filter.clone();
                    let _ = output.set_count(filter.count() * multiplier as u32);
                    give_player(host, uuid, output);
                } else {
                    let mut left = filter.count() as i32 * multiplier;
                    for index in 0..STOCK_SLOTS {
                        if left <= 0 {
                            break;
                        }
                        let Some(stack) = be.item_slot(&*host, index as u32).ok().flatten() else {
                            continue;
                        };
                        if !matches_filter(&*host, &filter, &stack) {
                            continue;
                        }
                        let take = (stack.count() as i32).min(left);
                        left -= take;
                        let remaining = stack.count() as i32 - take;
                        set_stock(
                            host,
                            be,
                            index,
                            if remaining > 0 {
                                let mut rest = stack.clone();
                                let _ = rest.set_count(remaining as u32);
                                Some(rest)
                            } else {
                                None
                            },
                        );
                    }
                }
                // The vendor's coins go to the bag, as addCoinsToSelf does.
                for coin in Coin::ALL {
                    let count = saved.prices[coin.ordinal()] * multiplier;
                    if count > 0 {
                        saved.coins[coin.ordinal()] += count;
                    }
                }
                save(host, be, &saved);
                play(host, level, click.pos, "minecraft:entity.arrow.hit_player");
            }
            Mode::Buy => {
                if filter.count() == 0 {
                    return Some(InteractionResult::Consume);
                }
                let Some(held) = click.stack.cloned() else {
                    notify(host, uuid, "gui.numismatics.vendor.no_item_in_hand");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                };
                if !matches_filter(&*host, &filter, &held) {
                    notify(host, uuid, "gui.numismatics.vendor.incorrect_item");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                let mut multiplier = if sneaking {
                    (host.max_stack_size(filter.item()).unwrap_or(64) as i32)
                        / filter.count() as i32
                } else {
                    1
                };
                while multiplier > 0 && multiplier * filter.count() as i32 > held.count() as i32 {
                    multiplier -= 1;
                }
                multiplier = space_for(host, be, &filter, multiplier);
                if multiplier <= 0 {
                    notify(host, uuid, "gui.numismatics.vendor.full");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                let card = be.item_slot(&*host, CARD_SLOT).ok().flatten();
                let Some(living) = host.living(player.entity()) else {
                    return Some(InteractionResult::Consume);
                };
                let paid = if creative {
                    multiplier
                } else {
                    pay_out(host, be, &mut saved, card.as_ref(), multiplier)
                };
                if paid <= 0 {
                    notify(host, uuid, "gui.numismatics.vendor.out_of_stock.funds");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                // Take the items from the player's hand.
                let mut after = held.clone();
                let taken = filter.count() * paid as u32;
                let _ = after.set_count(held.count() - taken);
                let next = if after.count() == 0 { None } else { Some(after) };
                let _ = living.set_hand_item(host, click.hand, next);
                // Put them in the stock.
                add_to_stock(host, be, &filter, taken);
                // Pay the player.
                for _ in 0..paid {
                    for stack in price_stacks(host, saved.prices) {
                        give_player(host, uuid, stack);
                    }
                }
                save(host, be, &saved);
                play(host, level, click.pos, "minecraft:entity.arrow.hit_player");
            }
        }
        Some(InteractionResult::Consume)
    }

    /// `VendorBlock.getAnalogOutputSignal`: a comparator reads the container.
    fn analog_output(
        &self,
        level: &mut dyn mod_api::LevelRandomHost,
        event: &mut mod_api::AnalogOutputEvent,
    ) {
        analog_output(level, event);
    }

    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let Some(uuid) = placer.uuid(host) else { return };
        let Some(be) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let mut saved = be.data(&*host).map(|d| Saved::read(&d)).unwrap_or_default();
        saved.owner = Some(uuid);
        save(host, be, &saved);
    }

}

/// `VendorBlock.getAnalogOutputSignal`: vanilla's container comparator
/// signal. The port's container also holds the card and filter slots, so the
/// signal can differ from upstream's nine-slot one.
pub fn analog_output(level: &mut dyn mod_api::LevelRandomHost, event: &mut mod_api::AnalogOutputEvent) {
    let key = event.state.block();
    let Some((vendor, creative)) = BLOCK_KEYS.get().copied() else {
        return;
    };
    if key != vendor && key != creative {
        return;
    }
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    if let Some(signal) = level.container_signal(pos) {
        event.output = signal;
    }
}

/// Adds bought items to the vendor's stock.
fn add_to_stock(
    host: &mut dyn ServerHost,
    be: mod_api::BlockEntityRef,
    filter: &ItemStack,
    mut count: u32,
) {
    let max = host.max_stack_size(filter.item()).unwrap_or(64);
    for index in 0..STOCK_SLOTS {
        if count == 0 {
            break;
        }
        let existing = be.item_slot(&*host, index as u32).ok().flatten();
        let room = match &existing {
            None => max,
            Some(stack) if matches_filter(&*host, filter, stack) => max.saturating_sub(stack.count()),
            Some(_) => 0,
        };
        if room == 0 {
            continue;
        }
        let add = room.min(count);
        count -= add;
        let mut next = existing.unwrap_or_else(|| filter.clone());
        let _ = next.set_count(next.count() + add);
        set_stock(host, be, index, Some(next));
    }
}

fn notify(host: &mut dyn ServerHost, player: u128, key: &str) {
    if let Some(player) = host.player(player) {
        let _ = player.action_bar(host, Text::translate(key, Vec::new()));
    }
}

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
        Text::translate("block.numismatics.vendor", Vec::new()),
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
    let items = menu_items(host, level, pos);
    let _ = menu.set_items(host, items);
    if let Some((_, saved)) = read_at(&*host, level, pos) {
        for (index, price) in saved.prices.iter().enumerate() {
            let _ = menu.set_data_slot(host, index, *price);
        }
    }
    true
}

/// The menu's 17 slots: the bag's coins, the card, the filter and the stock.
fn menu_items(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> Vec<Option<ItemStack>> {
    let mut items = vec![None; MENU_SLOTS];
    let Some(be) = host.block_entity(level, pos) else {
        return items;
    };
    let saved = be.data(&*host).map(|d| Saved::read(&d)).unwrap_or_default();
    for coin in Coin::ALL {
        let count = saved.coins[coin.ordinal()];
        if count <= 0 {
            continue;
        }
        let Some(key) = items::coin_item_key(coin) else { continue };
        let max = host.max_stack_size(key).unwrap_or(64);
        items[MENU_COINS + coin.ordinal()] =
            ItemStack::new(key, (count as u32).min(max));
    }
    items[MENU_CARD] = be.item_slot(&*host, CARD_SLOT).ok().flatten();
    items[MENU_FILTER] = be.item_slot(&*host, FILTER_SLOT).ok().flatten();
    for index in 0..STOCK_SLOTS {
        items[MENU_STOCK + index] = be.item_slot(&*host, index as u32).ok().flatten();
    }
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

#[mod_api::sunrise_part]
impl BlockEntityPart for VendorPart {
    /// `VendorBlockEntity.canPlaceItemThroughFace`: stock only goes in while
    /// selling, and only what the filter matches.
    fn can_place_item(&self, event: &mut mod_api::CanPlaceItemEvent<'_>) -> Option<bool> {
        let saved = Saved::read(&event.entity.nbt);
        if saved.mode != Mode::Sell {
            return Some(false);
        }
        let filter = event
            .entity
            .items
            .get(FILTER_SLOT as usize)
            .cloned()
            .flatten();
        Some(filter.is_some_and(|filter| matches_filter_stack(&filter, event.stack)))
    }

    /// `canTakeItemThroughFace`: automation may pull bought stock only in BUY
    /// mode, and only when extraction is enabled.
    fn can_take_item_through_face(
        &self,
        _host: &dyn Host,
        event: &mut mod_api::CanTakeItemThroughFaceEvent<'_>,
    ) -> Option<bool> {
        let saved = Saved::read(&event.entity.nbt);
        Some(saved.mode == Mode::Buy && saved.extraction)
    }
}

#[mod_api::sunrise_part]
impl MenuPart for VendorPart {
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
        if !(MENU_COINS..MENU_COINS + 6).contains(&slot) {
            return Flow::Continue;
        }
        let coin = Coin::ALL[slot - MENU_COINS];
        let Some(player) = host.player(event.uuid) else {
            return Flow::Cancel;
        };
        let Some(menu) = player.container_menu(&*host) else {
            return Flow::Cancel;
        };
        let Some((_be, mut saved)) = read_at(&*host, level, pos) else {
            return Flow::Cancel;
        };
        let carried = menu.carried(&*host).flatten();
        let held = saved.coins[coin.ordinal()];
        let one = event.button == 1;
        match &carried {
            Some(stack) if items::coin_of(&*host, stack) == Some(coin) => {
                let add = if one { 1 } else { stack.count() as i32 };
                let moved = take_cursor(host, menu, stack, add);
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
                let moved = give_cursor(host, menu, coin, take);
                saved.coins[coin.ordinal()] -= moved;
            }
        }
        if let Some(be) = host.block_entity(level, pos) {
            save(host, be, &saved);
        }
        let items = menu_items(host, level, pos);
        let _ = menu.set_items(host, items);
        Flow::Cancel
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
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
        let Some((be, mut saved)) = read_at(&*host, level, pos) else {
            return;
        };
        let raw = event.context.id;
        if raw == BUTTON_MODE {
            saved.mode = saved.mode.opposite();
        } else if raw == BUTTON_EXTRACTION {
            saved.extraction = !saved.extraction;
        } else {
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
        }
        save(host, be, &saved);
        if let Some(menu) = host
            .player(event.context.player)
            .and_then(|player| player.container_menu(&*host))
        {
            for (index, price) in saved.prices.iter().enumerate() {
                let _ = menu.set_data_slot(host, index, *price);
            }
        }
    }

    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.slot >= MENU_STOCK && event.slot < MENU_STOCK + STOCK_SLOTS {
            // Upstream's FilteringSlot: stock takes only what the filter matches.
            let filter = event
                .context
                .slot(MenuContainer::Main, MENU_FILTER);
            event.may_place =
                filter.is_some_and(|filter| matches_filter_stack(&filter, event.stack));
            return;
        }
        if event.slot == MENU_CARD {
            event.may_place = event.stack.item().id(_host).is_some_and(|id| {
                id.starts_with("numismatics:") && id.ends_with("_card")
            });
            event.max_stack = 1;
            return;
        }
        if event.slot == MENU_FILTER {
            event.may_place = true;
            event.max_stack = 1;
            return;
        }
        // Coin displays are read-only.
        event.may_place = false;
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        let Some(player) = event.context.player else {
            return;
        };
        let Some((level, pos, _)) = SESSIONS.with_borrow(|s| s.get(&player).copied()) else {
            return;
        };
        let Some(be) = host.block_entity(level, pos) else {
            return;
        };
        for change in event.changed {
            if change.container != MenuContainer::Main {
                continue;
            }
            if (MENU_STOCK..MENU_STOCK + STOCK_SLOTS).contains(&change.slot) {
                write_block_slot(
                    host,
                    be,
                    (change.slot - MENU_STOCK) as u32,
                    change.after.clone(),
                );
            } else if change.slot == MENU_CARD {
                write_block_slot(host, be, CARD_SLOT, change.after.clone());
            } else if change.slot == MENU_FILTER {
                write_block_slot(host, be, FILTER_SLOT, change.after.clone());
            }
        }
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        let Some((level, pos, window)) = SESSIONS.with_borrow_mut(|s| s.remove(&event.uuid)) else {
            return;
        };
        if window != event.window {
            return;
        }
        let Some(be) = host.block_entity(level, pos) else {
            return;
        };
        for index in 0..STOCK_SLOTS {
            let stack = event.owned_slots.get(MENU_STOCK + index).cloned().flatten();
            write_block_slot(host, be, index as u32, stack);
        }
        write_block_slot(host, be, CARD_SLOT, event.owned_slots.get(MENU_CARD).cloned().flatten());
        write_block_slot(host, be, FILTER_SLOT, event.owned_slots.get(MENU_FILTER).cloned().flatten());
    }
}

pub(crate) fn take_cursor(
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

pub(crate) fn give_cursor(host: &mut dyn ServerHost, menu: mod_api::MenuRef, coin: Coin, count: i32) -> i32 {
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

fn host_of<'a, 'b>(host: &'a HostSide<'b>) -> &'a dyn Host {
    match host {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

fn vendor_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let mut slots: Vec<Option<ScreenSlot>> = vec![None; MENU_SLOTS];
    // Upstream's VendorMenu: coins at (52, 128), card at (192, 128), filter at
    // (167, 128), stock 3x3 at (96.., 60..).
    for index in 0..6 {
        slots[MENU_COINS + index] = Some(ScreenSlot {
            position: [52.0 + index as f32 * 18.0, 128.0],
            no_item_icon: None,
            ..Default::default()
        });
    }
    slots[MENU_CARD] = Some(ScreenSlot {
        position: [192.0, 128.0],
        no_item_icon: Some("numismatics:item/any_card_outline".to_owned()),
        ..Default::default()
    });
    slots[MENU_FILTER] = Some(ScreenSlot {
        position: [167.0, 128.0],
        no_item_icon: None,
        ..Default::default()
    });
    for index in 0..STOCK_SLOTS {
        slots[MENU_STOCK + index] = Some(ScreenSlot {
            position: [
                96.0 + (index % 3) as f32 * 18.0,
                60.0 + (index / 3) as f32 * 18.0,
            ],
            no_item_icon: None,
            ..Default::default()
        });
    }
    let layout = MenuScreenLayout {
        width: 236.0,
        height: 260.0,
        slots,
        inventory_x: 67.0,
        inventory_y: 171.0,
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
            // Price rows with +/- buttons.
            for coin in Coin::ALL {
                let row = coin.ordinal() as f32;
                let y = oy + 20.0 + row * 14.0;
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
            draw.text("Mode / Extract", [ox + 130.0, oy + 20.0], 0xFF40_4040, false);
            draw.fill([ox + 130.0, oy + 30.0, 24.0, 10.0], 0xFF80_8080);
            draw.fill([ox + 160.0, oy + 30.0, 24.0, 10.0], 0xFF80_8080);
        },
    );
    screen = screen.with_click(|_host, frame, right| {
        let [x, y] = frame.at;
        let extra = if right { RIGHT_CLICK } else { 0 };
        if (158.0..170.0).contains(&x) && (6.0..18.0).contains(&y) {
            return Some(crate::trust_list::OPEN_BUTTON);
        }
        if (x - 133.0).abs() <= 12.0 && (y - 35.0).abs() <= 5.0 {
            return Some(BUTTON_MODE);
        }
        if (x - 163.0).abs() <= 12.0 && (y - 35.0).abs() <= 5.0 {
            return Some(BUTTON_EXTRACTION);
        }
        for coin in Coin::ALL {
            let row = coin.ordinal() as f32;
            let top = 20.0 + row * 14.0;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_price_total_sums_denominations() {
        let mut saved = Saved::default();
        saved.prices[Coin::Cog.ordinal()] = 2;
        saved.prices[Coin::Spur.ordinal()] = 3;
        assert_eq!(saved.total_price(), 131);
    }

    #[test]
    fn the_vendor_data_round_trips() {
        let mut saved = Saved::default();
        saved.owner = Some(7);
        saved.mode = Mode::Buy;
        saved.extraction = false;
        saved.coins[Coin::Sun.ordinal()] = 2;
        saved.prices[Coin::Bevel.ordinal()] = 4;
        let data = saved.to_data();
        assert_eq!(Saved::read(&data), saved);
        assert_eq!(Saved::read(&Compound::new()).mode, Mode::Sell);
        assert_eq!(Saved::read(&Compound::new()).extraction, true);
    }

    #[test]
    fn modes_have_upstreams_ordinals() {
        assert_eq!(Mode::Sell.ordinal(), 0);
        assert_eq!(Mode::Buy.ordinal(), 1);
        assert_eq!(Mode::from_ordinal(1), Mode::Buy);
        assert_eq!(Mode::from_ordinal(99), Mode::Sell);
        assert_eq!(Mode::Sell.opposite(), Mode::Buy);
        assert_eq!(Mode::Buy.opposite(), Mode::Sell);
    }
}
