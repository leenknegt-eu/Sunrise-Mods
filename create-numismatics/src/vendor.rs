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
//! The filter slot holds a copy of the clicked stack, and its count is the
//! amount of one trade. In SELL mode it may be one of Create's filter items.
//!
//! Not ported: the hover tooltip and the item renderer on the block. The price sliders are +/- buttons in the menu.

use crate::account::Authorization;
use crate::bank;
use crate::coin::Coin;
use crate::items;
use crate::machine;
use mod_api::{
    BlockClick, BlockEntityPart, BlockEntityTickEvent, BlockPart, ClientHost, Compound, DrawContext, Flow, Hand, Host,
    HostBlockStates,
    HostSide, HostTransaction, InteractionResult, ItemKey, ItemPlace, ItemResource, ItemStack, LevelRandomHost,
    LevelRef,
    MenuButtonEvent, MenuClickedEvent, MenuContainer, MenuPart, MenuRemovedEvent, MenuReplace,
    MenuScreen, MenuScreenFrame, MenuScreenLayout, MenuScreenOpen, MenuSlotChangedEvent,
    MenuSlotRulesEvent, ModMenuOpen, PlayerRef, PreRemoveSideEffectsEvent, Registrar, ScreenSlot, ServerHost, SetPlacedByEvent,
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
/// Create's filter items, for the hopper check, which gets no host to read ids with.
static FILTER_ITEMS: OnceLock<[ItemKey; 3]> = OnceLock::new();

const MONEY_LAUNDERING: &str = "numismatics:money_laundering_builtin";
const IS_THIS_LEGAL: &str = "numismatics:is_this_legal_builtin";
const QUESTIONABLE_INVESTMENT: &str = "numismatics:questionable_investment_builtin";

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
    machine::save(host, be, saved.to_data());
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
    let _ = FILTER_ITEMS.set([
        r.item_key("create:filter"),
        r.item_key("create:attribute_filter"),
        r.item_key("create:package_filter"),
    ]);
    for key in [vendor, creative] {
        r.block_container(
            &key,
            mod_api::ModContainer {
                slots: CONTAINER_SLOTS,
                // `getSlotsForFace`: the stock only, never the card or the filter.
                faces: std::array::from_fn(|_| (0..STOCK_SLOTS).collect()),
                inputs: (0..STOCK_SLOTS).collect(),
                outputs: (0..STOCK_SLOTS).collect(),
                insert_rules: vec![mod_api::ModContainerInsertRule::SameKind; CONTAINER_SLOTS],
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

/// Whether the vendor's filter is a Create filter item that decides by its rules
/// (`filterActsSpecial`): only a copied one, on a selling vendor that isn't creative.
fn filter_acts_special(filter_item: bool, real: bool, creative: bool, mode: Mode) -> bool {
    filter_item && !real && !creative && mode == Mode::Sell
}

/// A vendor's filter as it stands, and what it lets through (`matchesFilterItem`).
struct Goods {
    filter: ItemStack,
    special: bool,
}

impl Goods {
    fn of(host: &dyn Host, be: mod_api::BlockEntityRef, saved: &Saved, creative: bool) -> Option<Goods> {
        let filter = filter_of(host, be)?;
        let real = machine::filter_is_real(&be.data(host)?, Some(&filter));
        let special = filter_acts_special(
            machine::is_filter_item(host, &filter),
            real,
            creative,
            saved.mode,
        );
        Some(Goods { filter, special })
    }

    fn accepts(&self, host: &dyn Host, stacks: &[Option<ItemStack>]) -> Vec<bool> {
        #[cfg(not(test))]
        let compiled = self
            .special
            .then(|| create::api::filter::CompiledFilter::compile(host, &self.filter));
        #[cfg(test)]
        let _ = host;
        stacks
            .iter()
            .map(|stack| {
                stack.as_ref().is_some_and(|stack| {
                    #[cfg(not(test))]
                    if let Some(compiled) = &compiled {
                        return compiled.test(host, stack);
                    }
                    machine::same_goods(&self.filter, stack)
                })
            })
            .collect()
    }

    fn accepts_one(&self, host: &dyn Host, stack: &ItemStack) -> bool {
        self.accepts(host, &[Some(stack.clone())])[0]
    }
}

/// `getStackToSell` over the condensed stock, and how many trades it allows: a filter item sells
/// the first kind it lets through, an ordinary filter the one it has most of. `unit` is one
/// trade's count, and sneaking buys up to a full stack.
fn sale(
    stock: &[Option<ItemStack>],
    accepted: &[bool],
    special: bool,
    unit: u32,
    sneaking: bool,
    max_stack: &dyn Fn(ItemKey) -> u32,
) -> Option<(ItemStack, u32)> {
    let mut candidates = stock
        .iter()
        .zip(accepted)
        .filter_map(|(stack, accepted)| stack.as_ref().filter(|_| *accepted));
    let available = |kind: &ItemStack| -> u32 {
        let total: u32 = stock
            .iter()
            .flatten()
            .filter(|stack| stack.is_stackable_with(kind))
            .map(ItemStack::count)
            .sum();
        total.min(max_stack(kind.item()))
    };
    let kind = if special {
        candidates.next()?
    } else {
        candidates.max_by_key(|kind| available(kind))?
    };
    let times = trades(unit, available(kind), max_stack(kind.item()), sneaking);
    (times > 0).then(|| (kind.clone(), times))
}

/// How many trades of `unit` items one click makes, of `available` items at `max` a stack.
fn trades(unit: u32, available: u32, max: u32, sneaking: bool) -> u32 {
    if unit == 0 {
        return 0;
    }
    let wanted = if sneaking { max / unit } else { 1 };
    wanted.min(available.min(max) / unit)
}

/// Takes `count` items of `kind` out of the stock: the slots that change, with what stays.
fn taken_from(
    stock: &[Option<ItemStack>],
    kind: &ItemStack,
    count: u32,
) -> Vec<(usize, Option<ItemStack>)> {
    let mut left = count;
    let mut changed = Vec::new();
    for (index, stack) in stock.iter().enumerate() {
        let Some(stack) = stack.as_ref().filter(|stack| stack.is_stackable_with(kind)) else {
            continue;
        };
        if left == 0 {
            break;
        }
        let take = stack.count().min(left);
        left -= take;
        changed.push((index, stack.clone().shrink(take)));
    }
    changed
}

/// `giveSellingAdvancements`: the triggers for selling `count` of `coin` at `price` spurs.
fn selling_triggers(coin: Coin, count: i32, price: i32) -> Vec<&'static str> {
    let value = coin.to_spurs(count);
    let mut triggers = vec![MONEY_LAUNDERING];
    match value.cmp(&price) {
        std::cmp::Ordering::Greater => triggers.push(IS_THIS_LEGAL),
        std::cmp::Ordering::Less => triggers.push(QUESTIONABLE_INVESTMENT),
        std::cmp::Ordering::Equal => {}
    }
    triggers
}

fn give_selling_advancements(host: &mut dyn ServerHost, player: PlayerRef, filter: &ItemStack, price: i32) {
    struct Always;
    impl mod_api::CriterionTest for Always {
        fn test(
            &mut self,
            _: &dyn mod_api::CriterionContext,
        ) -> Result<bool, mod_api::CriterionTestError> {
            Ok(true)
        }
    }
    let Some(coin) = items::coin_of(&*host, filter) else {
        return;
    };
    for trigger in selling_triggers(coin, filter.count() as i32, price) {
        if let Ok(id) = mod_api::Identifier::parse(trigger) {
            let _ = player.trigger_criterion(host, &id, &mut Always);
        }
    }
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

/// How many more filtered items fit, as `getSpace`.
fn space_for(host: &mut dyn ServerHost, be: mod_api::BlockEntityRef, filter: &ItemStack, max_multiplier: i32) -> i32 {
    let max = host.max_stack_size(filter.item()).unwrap_or(64) as i32;
    let mut space = 0;
    for existing in stock(host, be) {
        match existing {
            None => space += max,
            Some(stack) if machine::same_goods(filter, &stack) => {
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

    /// `SliderStylePriceBehaviour.deduct`: pays the price up to `times` times, each from a card
    /// in hand or else the player's coins. Returns how often it was paid.
    fn charge(
        host: &mut dyn ServerHost,
        player: u128,
        hand: Hand,
        saved: &Saved,
        times: u32,
    ) -> u32 {
        let total = saved.total_price();
        if total == 0 {
            return times;
        }
        let held = host
            .player(player)
            .map(|player| player.entity())
            .and_then(|entity| host.living(entity))
            .and_then(|living| living.with_hand_item(&*host, hand, |s| s.project()).flatten());
        let mut paid = 0;
        while paid < times
            && (held
                .as_ref()
                .is_some_and(|card| VendorPart::pay_card(card, Some(player), total))
                || extract_coins(host, player, &saved.prices))
        {
            paid += 1;
        }
        paid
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

        let Some(goods) = Goods::of(&*host, be, &saved, creative) else {
            return Some(InteractionResult::Consume);
        };
        let filter = goods.filter.clone();

        match saved.mode {
            Mode::Sell => {
                if filter.count() == 0 {
                    return Some(InteractionResult::Consume);
                }
                let stock = stock(host, be);
                let max_stack = |item| host.max_stack_size(item).unwrap_or(64);
                let sale = if creative {
                    let max = max_stack(filter.item());
                    let times = trades(filter.count(), max, max, sneaking);
                    (times > 0).then(|| (filter.clone(), times))
                } else {
                    let accepted = goods.accepts(&*host, &stock);
                    sale(&stock, &accepted, goods.special, filter.count(), sneaking, &max_stack)
                };
                let Some((mut output, times)) = sale else {
                    notify(host, uuid, "gui.numismatics.vendor.out_of_stock");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                };
                let paid = VendorPart::charge(host, uuid, click.hand, &saved, times);
                if paid == 0 {
                    notify(host, uuid, "gui.numismatics.vendor.insufficient_funds");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                let count = filter.count() * paid;
                if !creative {
                    for (index, stack) in taken_from(&stock, &output, count) {
                        set_stock(host, be, index, stack);
                    }
                    // `addCoinsToSelf`; a creative vendor keeps nothing.
                    for coin in Coin::ALL {
                        let held = &mut saved.coins[coin.ordinal()];
                        *held = held.saturating_add(
                            saved.prices[coin.ordinal()].saturating_mul(paid as i32),
                        );
                    }
                }
                if output.set_count(count).is_ok() {
                    give_player(host, uuid, output);
                }
                give_selling_advancements(host, player, &filter, saved.total_price());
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
                if !machine::same_goods(&filter, &held) {
                    notify(host, uuid, "gui.numismatics.vendor.incorrect_item");
                    play(host, level, click.pos, "create:deny");
                    return Some(InteractionResult::Consume);
                }
                if held.count() < filter.count() {
                    notify(host, uuid, "gui.numismatics.vendor.too_few_items");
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
                if !creative {
                    multiplier = space_for(host, be, &filter, multiplier);
                }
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
                if !creative {
                    add_to_stock(host, be, &filter, taken);
                }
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
            Some(stack) if machine::same_goods(filter, stack) => max.saturating_sub(stack.count()),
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
        let nbt = &event.entity.nbt;
        let saved = Saved::read(nbt);
        if saved.mode != Mode::Sell || event.slot >= STOCK_SLOTS {
            return Some(false);
        }
        let Some(filter) = event.entity.items.get(FILTER_SLOT as usize)?.as_ref() else {
            return Some(false);
        };
        // A filter item's rules need a host, which this hook doesn't get: nothing goes in.
        let filter_item = FILTER_ITEMS
            .get()
            .is_some_and(|items| items.contains(&filter.item()));
        let creative = BLOCK_KEYS
            .get()
            .is_some_and(|(_, creative)| event.state.block() == *creative);
        let real = machine::filter_is_real(nbt, Some(filter));
        if filter_acts_special(filter_item, real, creative, saved.mode) {
            return Some(false);
        }
        Some(machine::same_goods(filter, event.stack))
    }

    /// `VendorBlockEntity.dropContents`: everything but a copied filter.
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        event.effects.set_keep_contents(true);
        let filter = event.entity.copy_item_slot(FILTER_SLOT);
        let real = machine::filter_is_real(event.entity.nbt(), filter.as_ref());
        for slot in (0..=CARD_SLOT).chain(real.then_some(FILTER_SLOT)) {
            if let Some(stack) = event.entity.copy_item_slot(slot) {
                let _ = event.effects.drop_slot(Some(stack));
            }
        }
        let saved = Saved::read(event.entity.nbt());
        machine::drop_bag_and_trust_list(event, &saved.coins);
    }

    /// `VendorBlockEntity.lazyTick`: a card in the vendor takes the bag into its account.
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

/// `VendorMenu.clicked` on the filter slot, and `quickMoveStack` from the player's inventory:
/// coins go into the bag, and a stack becomes the filter when there is none.
fn filter_or_shift_clicked(
    host: &mut dyn ServerHost,
    event: &MenuClickedEvent<'_>,
    level: LevelRef,
    pos: [i32; 3],
) -> Flow {
    let Some(menu) = host
        .player(event.uuid)
        .and_then(|player| player.container_menu(&*host))
    else {
        return Flow::Cancel;
    };
    let Some((be, mut saved)) = read_at(&*host, level, pos) else {
        return Flow::Cancel;
    };
    let old = filter_of(&*host, be);
    let copied = if event.slot == MENU_FILTER as i32 {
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
            let items = menu_items(host, level, pos);
            let _ = menu.set_items(host, items);
            return Flow::Cancel;
        }
        if old.is_some() || is_card(&*host, &stack) {
            return Flow::Continue;
        }
        Some(stack)
    };
    // `canAcceptFilterStack`: Create's filter items only where they act by their rules.
    let creative = is_creative(&*host, level, pos);
    let refused = copied.as_ref().is_some_and(|stack| {
        machine::is_filter_item(&*host, stack)
            && !filter_acts_special(true, false, creative, saved.mode)
    });
    if !refused {
        machine::set_filter_copy(host, be, FILTER_SLOT, copied);
    }
    let items = menu_items(host, level, pos);
    let _ = menu.set_items(host, items);
    Flow::Cancel
}

pub(crate) fn is_card(host: &dyn Host, stack: &ItemStack) -> bool {
    stack
        .item()
        .id(host)
        .is_some_and(|id| id.starts_with("numismatics:") && id.ends_with("_card"))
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
        if slot == MENU_FILTER || slot >= MENU_SLOTS {
            return filter_or_shift_clicked(host, event, level, pos);
        }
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
            // `setMode`: a Create filter item only works for selling.
            let special = Goods::of(&*host, be, &saved, is_creative(&*host, level, pos))
                .is_some_and(|goods| goods.special);
            saved.mode = if special { Mode::Sell } else { saved.mode.opposite() };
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

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.slot >= MENU_STOCK && event.slot < MENU_STOCK + STOCK_SLOTS {
            // Upstream's FilteringSlot: stock takes only what the filter matches.
            let filter = event
                .context
                .slot(MenuContainer::Main, MENU_FILTER);
            // The server knows the vendor; a client goes by the filter alone.
            let vendor = event.context.player.and_then(|player| {
                let (level, pos, _) = SESSIONS.with_borrow(|s| s.get(&player).copied())?;
                let (be, saved) = read_at(host, level, pos)?;
                Goods::of(host, be, &saved, is_creative(host, level, pos))
            });
            let goods = vendor.or_else(|| {
                filter.map(|filter| Goods {
                    special: machine::is_filter_item(host, &filter),
                    filter,
                })
            });
            event.may_place = goods.is_some_and(|goods| goods.accepts_one(host, event.stack));
            return;
        }
        if event.slot == MENU_CARD {
            event.may_place = is_card(host, event.stack);
            event.max_stack = 1;
            return;
        }
        if event.slot == MENU_FILTER {
            // Clicks copy into it (`filter_or_shift_clicked`); only an old filter comes out.
            event.may_place = false;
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

    fn stack(id: &str, count: u32) -> ItemStack {
        use mod_api::prelude::ItemsHost;
        let mut host = mod_api::testing::FakeHost::new();
        let ids: Vec<mod_api::Identifier> = ["minecraft:stone", "minecraft:dirt", "minecraft:egg"]
            .iter()
            .map(|id| mod_api::Identifier::parse(id).unwrap())
            .collect();
        host.registries.resolve_items(ids).unwrap();
        let key = host.item_key(&mod_api::Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    #[test]
    fn a_filter_item_only_decides_for_a_selling_vendor() {
        assert!(filter_acts_special(true, false, false, Mode::Sell));
        assert!(!filter_acts_special(true, false, false, Mode::Buy));
        assert!(!filter_acts_special(true, false, true, Mode::Sell), "creative");
        assert!(!filter_acts_special(true, true, false, Mode::Sell), "an old filter");
        assert!(!filter_acts_special(false, false, false, Mode::Sell));
    }

    #[test]
    fn a_click_sells_the_filters_count_and_a_sneak_a_stack() {
        assert_eq!(trades(8, 64, 64, false), 1);
        assert_eq!(trades(8, 64, 64, true), 8);
        assert_eq!(trades(8, 20, 64, true), 2);
        assert_eq!(trades(8, 7, 64, false), 0);
        assert_eq!(trades(20, 64, 16, false), 0, "more than a stack");
        assert_eq!(trades(0, 64, 64, true), 0);
    }

    #[test]
    fn a_filter_item_sells_one_kind_across_its_slots() {
        let stock = [
            Some(stack("minecraft:dirt", 10)),
            None,
            Some(stack("minecraft:stone", 64)),
            Some(stack("minecraft:dirt", 10)),
        ];
        let all = [true, false, true, true];
        let (kind, times) = sale(&stock, &all, true, 16, true, &|_| 64).unwrap();
        assert_eq!((kind.item(), times), (stock[0].as_ref().unwrap().item(), 1));
        assert_eq!(
            taken_from(&stock, &kind, 16),
            [(0, None), (3, Some(stack("minecraft:dirt", 4)))]
        );
        assert!(sale(&stock, &[false; 4], true, 1, false, &|_| 64).is_none());
        // One trade never mixes kinds.
        assert!(sale(&stock[..2], &all[..2], true, 16, false, &|_| 64).is_none());
    }

    #[test]
    fn selling_coins_fires_upstreams_triggers() {
        assert_eq!(selling_triggers(Coin::Cog, 1, 64), [MONEY_LAUNDERING]);
        assert_eq!(selling_triggers(Coin::Cog, 1, 63), [MONEY_LAUNDERING, IS_THIS_LEGAL]);
        assert_eq!(
            selling_triggers(Coin::Cog, 1, 65),
            [MONEY_LAUNDERING, QUESTIONABLE_INVESTMENT]
        );
    }
}
