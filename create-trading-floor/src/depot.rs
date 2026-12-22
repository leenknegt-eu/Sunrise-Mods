//! The trading depot block and its block entity.
//!
//! Upstream's `TradingDepotBlock` is a horizontal depot with an item handler, a filter
//! behaviour and a villager-attached trade behaviour. Here the handler is the engine's
//! [`ModContainer`]: slot 0 is the input, slots 1..=8 the results automation may pull,
//! and slot 9 an internal trade filter. The villager side is driven from the block's own
//! tick: during villagers' work hours, a villager of the profession whose workstation
//! this depot faces trades with it, where upstream's `WorkAtPoi` mixin runs its trades
//! when the villager works at that workstation.

use crate::engine::{self, Depot, FilterRules, Offer, Plan};
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntitySubmitEvent, BlockEntityTickEvent,
    BlockEntityUpdateTagEvent, BlockPart,
    BlockState, BlockUpdateFlags, ClientHost, Compound, ContentsChangedEvent, Hand, Host, HostBlockStates, HostSide,
    HostTransaction, Identifier, InteractionResult, ItemDisplayContext, ItemKey, ItemStack,
    LevelRandomHost, LevelRef, MerchantRef, ModContainer, ModContainerInsertRule, ParticleOptions,
    PlayerRef, PreRemoveSideEffectsEvent,
    Registrar, ServerHost, SoundSource, Tag, Text, UseItemOnEvent, UseWithoutItemEvent,
};
use std::ops::ControlFlow;
use std::sync::OnceLock;

pub const BLOCK: &str = "trading_floor:trading_depot";
/// The input slot, upstream's `TradingDepotBehaviour.offer`.
pub const INPUT: u32 = 0;
/// The result slots, upstream's `result` list.
pub const OUTPUTS: std::ops::RangeInclusive<u32> = 1..=8;
/// The filter slot, upstream's `FilteringBehaviour`.
pub const FILTER: u32 = 9;
pub const SLOTS: usize = 10;
/// How many trades one work cycle makes (`Config.maxTradePerWork`'s default).
pub const MAX_TRADES: u32 = 4;
/// How far from the workstation a working villager may stand.
const REACH: f64 = 3.0;

const OWNER: &str = "Owner";
const LAST_TRADE: &str = "LastTrade";
const LAST_TRADES: &str = "LastTradeCount";
const OUTPUT_TOTAL: &str = "TradeOutputSum";
const TRADED: &str = "CurrentTradeCompletedCount";
/// A copy of the input and results for the client, whose block entity has no item slots.
const SHOWN: &str = "Shown";
/// Set when the filter slot holds a filter item a player put in, not a copy of a held stack.
const FILTER_PUT_IN: &str = "FilterPutIn";

const MONEY_MONEY_MONEY: &str = "trading_floor:money_money_money_builtin";
const DROP_SHIPPER: &str = "trading_floor:drop_shipper_builtin";
const HAPPY_JEFF: &str = "trading_floor:happy_jeff_builtin";

static HAPPY_VILLAGER: OnceLock<mod_api::ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
    #[cfg(not(test))]
    if let Err(error) = create::api::goggles::register_goggle_tooltip(BLOCK, depot_tooltip) {
        log::error!("the trading depot's goggle tooltip was refused: {error}");
    }
    #[cfg(not(test))]
    register_logistics();
    crate::placement::register(r);
    let _ = HAPPY_VILLAGER.set(r.particle_key("minecraft:happy_villager"));
    let key = r.block_key(BLOCK);
    let every: Vec<usize> = (0..=8).collect();
    r.block_container(
        &key,
        ModContainer {
            slots: SLOTS,
            faces: std::array::from_fn(|_| every.clone()),
            inputs: vec![INPUT as usize],
            outputs: OUTPUTS.map(|slot| slot as usize).collect(),
            insert_rules: vec![ModContainerInsertRule::SameKind],
            menu: None,
            ..Default::default()
        },
    );
    let kind = r
        .block_entity_type("trading_depot")
        .blocks(&[BLOCK])
        .build();
    if let Err(e) = r.block_entity_part(&kind, DepotPart) {
        log::error!("the trading depot's block entity was refused: {e:?}");
    }
}

struct DepotPart;

/// The first answer to a depot click, before any block entity work: the face away from
/// the depot's front is left to the block behind it, the client predicts the swing, and
/// the server handles the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClickAnswer {
    /// Leave the click to the block behind the depot.
    Pass,
    /// The client's predicted swing (`InteractionResult::Success`).
    Swing,
    /// The server changes the depot's slots.
    Handle,
}

/// `TradingDepotBlock.useItemOn`'s front check and client branch. The client host allows
/// reads and local effects, not authoritative writes, and upstream's client branch changes
/// no slots either: it answers `SUCCESS` for the predicted swing, and the server's block
/// entity update brings the slots.
fn click_answer(host: &HostSide<'_>, facing: &str, face: [i32; 3]) -> ClickAnswer {
    if face == engine::offset_of(engine::opposite(facing)) {
        return ClickAnswer::Pass;
    }
    match host {
        HostSide::Server(_) => ClickAnswer::Handle,
        HostSide::Client(_) => ClickAnswer::Swing,
    }
}

#[mod_api::sunrise_part]
impl BlockPart for DepotPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let facing = facing(event.state, host_of(&host))?;
        match click_answer(&host, &facing, click.hit.face) {
            ClickAnswer::Pass => return None,
            ClickAnswer::Swing => return Some(InteractionResult::Success),
            ClickAnswer::Handle => {}
        }
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(click.dimension.key().id())?;
        let depot = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        // A wrench turns the depot, or sneaking takes it, as Create's IWrenchable does.
        if let Some(stack) = click.stack
            && is_wrench(&*host, stack)
        {
            let done = if sneaking {
                level
                    .destroy_block(
                        host,
                        click.pos,
                        true,
                        Some(stack),
                        Some(player.entity()),
                        true,
                    )
                    .is_ok()
            } else {
                turn(host, level, click.pos, event.state, &facing, click.hit.face)
            };
            return done.then_some(InteractionResult::Success);
        }

        // Sneaking with an item sets the trade filter.
        if sneaking && click.hand == Hand::Main {
            // `FilteringBehaviour.canShortInteract`: an arm picks its points instead.
            if click
                .stack
                .is_some_and(|stack| stack.item().id(&*host) == Some("create:mechanical_arm"))
            {
                return None;
            }
            let held = click.stack.cloned();
            return set_filter(host, level, depot, player, click.hand, held)
                .then_some(InteractionResult::Success);
        }

        let held = click.stack?.clone();
        put_in(host, level, depot, player, click.hand, &held).then_some(InteractionResult::Success)
    }

    fn use_without_item(
        &self,
        host: HostSide,
        event: &mut UseWithoutItemEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let facing = facing(event.state, host_of(&host))?;
        match click_answer(&host, &facing, click.hit.face) {
            ClickAnswer::Pass => return None,
            ClickAnswer::Swing => return Some(InteractionResult::Success),
            ClickAnswer::Handle => {}
        }
        let HostSide::Server(host) = host else {
            return None;
        };
        let level = host.level(click.dimension.key().id())?;
        let depot = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        // Sneaking with an empty hand clears the trade filter.
        if sneaking && click.hand == Hand::Main {
            return set_filter(host, level, depot, player, click.hand, None)
                .then_some(InteractionResult::Success);
        }
        take_out(host, depot, player, click.pos).then_some(InteractionResult::Success)
    }

    /// `TradingDepotBlock.setPlacedBy`: the player who placed the depot owns its
    /// advancements.
    fn set_placed_by(&self, host: &mut dyn ServerHost, event: &mut mod_api::SetPlacedByEvent<'_>) {
        let Some(placer) = event.placer else { return };
        let Some(living) = host.living(placer) else {
            return;
        };
        let Some(player) = living.player(&*host) else {
            return;
        };
        let Some(uuid) = player.entity().uuid(host) else {
            return;
        };
        let Some(depot) = host.block_entity(event.level, event.pos) else {
            return;
        };
        let data = Saved::with_owner(uuid).to_data(&*host);
        let _ = depot.merge_data_quiet(host, data);
    }

    /// Hoppers, funnels and arms move stacks through the item capability: show the result.
    fn contents_changed(&self, host: &mut dyn ServerHost, event: &mut ContentsChangedEvent) {
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        if event.observer.is_none()
            && let Some(depot) = host.block_entity(event.level, pos)
        {
            show_contents(host, depot);
        }
    }
}

/// The input and results as the client reads them back with [`shown`]. Both keys are always
/// there: an update tag leaves a missing key as the client had it.
fn shown_tag(
    host: &dyn Host,
    input: Option<&ItemStack>,
    outputs: &[ItemStack],
) -> Compound {
    let input = input.and_then(|stack| stack.to_nbt(host)).unwrap_or_default();
    let outputs = outputs
        .iter()
        .filter_map(|stack| stack.to_nbt(host).map(Tag::Compound))
        .collect();
    Compound::from([
        ("Input".into(), Tag::Compound(input)),
        ("Outputs".into(), Tag::List(outputs)),
    ])
}

/// The input and results a depot's data carries for the client.
fn shown(nbt: &Compound, host: &dyn Host) -> (Option<ItemStack>, Vec<ItemStack>) {
    let Some(Tag::Compound(tag)) = nbt.get(&SHOWN.into()) else {
        return (None, Vec::new());
    };
    let stack = |tag: &Tag| match tag {
        Tag::Compound(tag) if !tag.is_empty() => ItemStack::from_nbt(host, tag),
        _ => None,
    };
    let outputs = match tag.get(&"Outputs".into()) {
        Some(Tag::List(list)) => list.iter().filter_map(stack).collect(),
        _ => Vec::new(),
    };
    (tag.get(&"Input".into()).and_then(stack), outputs)
}

/// Copies the depot's stacks into the data the client gets, and sends it when they changed.
fn show_contents(host: &mut dyn ServerHost, depot: BlockEntityRef) {
    let slot = |slot| depot.item_slot(&*host, slot).ok().flatten();
    let input = slot(INPUT);
    let outputs: Vec<ItemStack> = OUTPUTS.filter_map(slot).collect();
    let tag = Tag::Compound(shown_tag(&*host, input.as_ref(), &outputs));
    let Some(mut data) = depot.data(&*host) else {
        return;
    };
    if data.get(&SHOWN.into()) == Some(&tag) {
        return;
    }
    data.insert(SHOWN.into(), tag);
    let _ = depot.replace_data(host, data);
}

/// The depot's saved counters, as upstream's block entity keeps them:
/// `TFAdvancementBehaviour` saves `Owner` as a UUID, and `TradingDepotBlockEntity` saves
/// `LastTrade` as a `MerchantOfferInfo` compound beside its counters.
#[derive(Clone, Debug, Default, PartialEq)]
struct Saved {
    owner: Option<u128>,
    last_trade: Option<Offer>,
    /// The port's old signature string for `LastTrade`, read from worlds it saved
    /// before writing upstream's compound. Never written.
    legacy_last_trade: Option<String>,
    last_trades: i32,
    output_total: i32,
    traded: i32,
}

impl Saved {
    fn read(nbt: &Compound, host: &dyn Host) -> Self {
        let int = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::Int(v)) => *v,
            _ => 0,
        };
        let (last_trade, legacy_last_trade) = match nbt.get(&LAST_TRADE.into()) {
            Some(Tag::Compound(tag)) => (offer_from_nbt(tag, host), None),
            Some(Tag::String(s)) => (None, Some(s.to_string_lossy())),
            _ => (None, None),
        };
        Self {
            // Upstream's UUID int-array, or the port's old hex string.
            owner: nbt.get(&OWNER.into()).and_then(|tag| match tag {
                Tag::IntArray(_) => uuid_from_tag(tag),
                Tag::String(s) => u128::from_str_radix(&s.to_string_lossy(), 16).ok(),
                _ => None,
            }),
            last_trade,
            legacy_last_trade,
            last_trades: int(LAST_TRADES),
            output_total: int(OUTPUT_TOTAL),
            traded: int(TRADED),
        }
    }

    fn with_owner(owner: u128) -> Self {
        Self {
            owner: Some(owner),
            ..Self::default()
        }
    }

    /// The saved fields as upstream writes them: `Owner` as a UUID int-array,
    /// `LastTrade` as a `MerchantOfferInfo` compound, and the counters.
    fn to_data(&self, host: &dyn Host) -> Compound {
        let mut data = Compound::new();
        if let Some(owner) = self.owner {
            data.insert(OWNER.into(), uuid_tag(owner));
        }
        if let Some(last_trade) = &self.last_trade
            && let Some(tag) = offer_to_nbt(last_trade, host)
        {
            data.insert(LAST_TRADE.into(), Tag::Compound(tag));
        }
        data.insert(LAST_TRADES.into(), Tag::Int(self.last_trades));
        data.insert(OUTPUT_TOTAL.into(), Tag::Int(self.output_total));
        data.insert(TRADED.into(), Tag::Int(self.traded));
        data
    }
}

/// `data` with the saved fields written over it. The old `LastTrade` goes as a whole: merged
/// into it, a trade without a second cost would keep the previous trade's.
fn written(mut data: Compound, saved: &Saved, host: &dyn Host) -> Compound {
    for (key, value) in saved.to_data(host) {
        data.insert(key, value);
    }
    data
}

/// A UUID as vanilla's `NbtUtils.createUUID` saves it: four ints, the high and low
/// words of each half.
fn uuid_tag(uuid: u128) -> Tag {
    Tag::IntArray(vec![
        (uuid >> 96) as u32 as i32,
        (uuid >> 64) as u32 as i32,
        (uuid >> 32) as u32 as i32,
        uuid as u32 as i32,
    ])
}

fn uuid_from_tag(tag: &Tag) -> Option<u128> {
    let Tag::IntArray(words) = tag else {
        return None;
    };
    let [a, b, c, d] = words.as_slice() else {
        return None;
    };
    Some(
        (u128::from(*a as u32) << 96)
            | (u128::from(*b as u32) << 64)
            | (u128::from(*c as u32) << 32)
            | u128::from(*d as u32),
    )
}

/// A traded offer as upstream's `MerchantOfferInfo` saves it: the three stacks under
/// `CostA`, `CostB` and `Result`. An empty `CostB` is an empty compound, as
/// `ItemStack.saveOptional` writes it.
fn offer_to_nbt(offer: &Offer, host: &dyn Host) -> Option<Compound> {
    let cost_a = offer.cost_a.to_nbt(host)?;
    let cost_b = offer
        .cost_b
        .as_ref()
        .and_then(|stack| stack.to_nbt(host))
        .unwrap_or_default();
    let result = offer.result.to_nbt(host)?;
    Some(Compound::from([
        ("CostA".into(), Tag::Compound(cost_a)),
        ("CostB".into(), Tag::Compound(cost_b)),
        ("Result".into(), Tag::Compound(result)),
    ]))
}

fn offer_from_nbt(tag: &Compound, host: &dyn Host) -> Option<Offer> {
    let stack = |key: &str| match tag.get(&key.into()) {
        Some(Tag::Compound(compound)) if !compound.is_empty() => {
            ItemStack::from_nbt(host, compound)
        }
        _ => None,
    };
    Some(Offer {
        cost_a: stack("CostA")?,
        cost_b: stack("CostB"),
        result: stack("Result")?,
    })
}

fn trade_update_tag(nbt: &Compound) -> Compound {
    [LAST_TRADE, LAST_TRADES, SHOWN]
        .into_iter()
        .filter_map(|key| nbt.get(&key.into()).map(|value| (key.into(), value.clone())))
        .collect()
}

/// `text` in a named colour (`LangBuilder.style(ChatFormatting)`).
fn colored(text: Text, color: &str) -> Text {
    let mut style = mod_api::text::TextStyle::default();
    style.color = Some(color.into());
    text.with_style(style)
}

/// `TradingDepotBlockEntity.addToGoggleTooltip` (with `TradingDepotBehaviour.addContentsToTooltip`
/// and `TFLang.itemStack`: the gray hover name, then a green ` xN`).
fn depot_tooltip_lines(
    host: &dyn Host,
    input: Option<ItemStack>,
    outputs: Vec<ItemStack>,
    data: &Compound,
    other_depots: usize,
    name_of: impl Fn(&ItemStack) -> Text,
) -> Vec<(Text, u8)> {
    let label = |key| {
        Text::translate(format!("trading_floor.tooltip.trading_depot.{key}"), Vec::new())
    };
    let item = |stack: &ItemStack| {
        Text::literal("")
            .append(colored(name_of(stack), "gray"))
            .append(colored(Text::literal(format!(" x{}", stack.count())), "green"))
    };
    let mut lines = vec![(label("contents"), 0)];
    if let Some(input) = input {
        lines.push((colored(label("contents.input"), "gray"), 1));
        lines.push((colored(item(&input), "gray"), 2));
    }
    if !outputs.is_empty() {
        lines.push((colored(label("contents.output"), "gray"), 1));
        lines.extend(outputs.iter().map(|stack| (colored(item(stack), "gray"), 2)));
    }
    let saved = Saved::read(data, host);
    if let Some(trade) = saved.last_trade {
        let count_color = if saved.last_trades == 0 { "#FF5555" } else { "#55FFFF" };
        lines.push((
            label("last_trade").append(colored(
                Text::literal(format!(" (x{})", saved.last_trades)),
                count_color,
            )),
            0,
        ));
        let mut cost = item(&trade.cost_a);
        if let Some(second) = trade.cost_b {
            cost = cost.append(Text::literal(" + ")).append(item(&second));
        }
        lines.push((colored(cost, "gray"), 1));
        lines.push((colored(Text::literal("→ ").append(item(&trade.result)), "white"), 2));
    }
    if other_depots != 0 {
        let other = if other_depots == 1 {
            "other_trading_depot"
        } else {
            "other_trading_depots"
        };
        lines.push((Text::literal(""), 0));
        lines.push((
            colored(
                label("connected_to_other")
                    .append(colored(Text::literal(format!(" {other_depots} ")), "aqua"))
                    .append(label(other)),
                "dark_gray",
            ),
            0,
        ));
    }
    lines
}

#[cfg(not(test))]
fn depot_tooltip(query: &create::api::goggles::TooltipQuery<'_>, lines: &mut Vec<Text>) -> bool {
    let host = query.host();
    let level = query.level();
    let pos = query.pos();
    let (input, outputs) = shown(query.data, host);
    let others = query.property("facing").map_or(0, |facing| {
        let poi = engine::offset(pos, engine::offset_of(engine::opposite(facing)));
        attached_depots(host, level, poi)
            .iter()
            .filter(|(at, _)| *at != pos)
            .count()
    });
    let tooltip = depot_tooltip_lines(host, input, outputs, query.data, others, |stack| {
        host.hover_name(stack)
            .unwrap_or_else(|_| Text::literal(stack.item().id(host).unwrap_or("")))
    });
    lines.extend(tooltip.into_iter().map(|(line, indent)| create::api::goggles::for_goggles(line, indent)));
    true
}

/// Whether a held stack is a wrench, Create's or one an addon registered.
fn is_wrench(host: &dyn Host, stack: &ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::wrench::is_wrench_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:wrench");
}

/// Whether a stack is one of Create's filter items.
fn is_filter_item(host: &dyn Host, stack: &ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::filter::is_filter_stack(host, stack);
    #[cfg(test)]
    return stack
        .item()
        .id(host)
        .is_some_and(|id| id.starts_with("create:") && id.ends_with("filter"));
}

/// The attached depots' filters, compiled once for a work cycle.
struct Filters<'a> {
    host: &'a dyn Host,
    #[cfg(not(test))]
    compiled: Vec<(ItemStack, create::api::filter::CompiledFilter)>,
}

impl<'a> Filters<'a> {
    fn compile<'s>(host: &'a dyn Host, stacks: impl Iterator<Item = &'s ItemStack>) -> Self {
        #[cfg(not(test))]
        let compiled = stacks
            .map(|stack| {
                let filter = create::api::filter::CompiledFilter::compile(host, stack);
                (stack.clone(), filter)
            })
            .collect();
        #[cfg(test)]
        drop(stacks);
        Self {
            host,
            #[cfg(not(test))]
            compiled,
        }
    }
}

impl FilterRules for Filters<'_> {
    fn is_filter_item(&self, filter: &ItemStack) -> bool {
        is_filter_item(self.host, filter)
    }

    fn test(&self, filter: &ItemStack, stack: &ItemStack) -> bool {
        #[cfg(not(test))]
        return self
            .compiled
            .iter()
            .find(|(of, _)| of == filter)
            .is_some_and(|(_, compiled)| compiled.test(self.host, stack));
        #[cfg(test)]
        return filter.same_item(stack);
    }
}

/// The depot's display link sources and its mechanical arm point.
#[cfg(not(test))]
fn register_logistics() {
    use create::api::arms::{Input, InteractionPoint, register_point};
    use create::api::display::{DisplaySource, SourceQuery, register_source};

    fn saved(query: &SourceQuery<'_>) -> Option<Saved> {
        let depot = query.host.block_entity(query.level, query.pos)?;
        Some(Saved::read(&depot.data(query.host)?, query.host))
    }
    let sources = [
        // `CurrentTradeCompletedCountDisplaySource`.
        DisplaySource::new(
            "trading_floor:trade_completed_count",
            "Trades Completed Count",
            |query| {
                saved(query)
                    .map(|saved| engine::completed_line(saved.last_trade.is_some(), saved.traded))
                    .into_iter()
                    .collect()
            },
        ),
        // `TradeProductSumDisplaySource`.
        DisplaySource::new(
            "trading_floor:trade_product_sum",
            "Trade Products Total",
            |query| {
                let host = query.host;
                saved(query)
                    .map(|saved| {
                        let product = saved.last_trade.map(|trade| {
                            host.hover_name(&trade.result).map_or_else(
                                |_| trade.result.item().id(host).unwrap_or("").to_owned(),
                                |name| host.text_string(&name),
                            )
                        });
                        engine::products_line(product.as_deref(), saved.output_total)
                    })
                    .into_iter()
                    .collect()
            },
        ),
    ];
    for source in sources {
        if let Err(error) = register_source(BLOCK, source) {
            log::error!("a trading depot display source was refused: {error}");
        }
    }

    // `AllArmInteractionPointTypesDepotTypeMixin`: an arm takes it for a depot.
    let point = InteractionPoint::new(|_, _| true, arm_insert)
        .with_input(Input::new(|_, _| SLOTS as u16 - 1, arm_extract))
        .with_top_face();
    if let Err(error) = register_point(BLOCK, point) {
        log::error!("the trading depot's arm point was refused: {error}");
    }
}

#[cfg(not(test))]
fn arm_insert(
    transfer: create::api::arms::Transfer<'_>,
    point: create::api::arms::Point,
    stack: ItemStack,
) -> Option<ItemStack> {
    use create::api::arms::Transfer;
    let host = transfer.host();
    let Some(depot) = host.block_entity(point.level, point.pos) else {
        return Some(stack);
    };
    let current = depot.item_slot(host, INPUT).ok().flatten();
    let max = host.max_stack_size(stack.item()).unwrap_or(64);
    let Some((_, rest)) = engine::merge_input(current.as_ref(), &stack, max) else {
        return Some(stack);
    };
    match transfer {
        Transfer::Simulate(_) => rest,
        Transfer::Commit(host) => insert_input(host, depot, stack),
    }
}

/// `TradingDepotItemHandler.extractItem`: only the results come out.
#[cfg(not(test))]
fn arm_extract(
    transfer: create::api::arms::Transfer<'_>,
    point: create::api::arms::Point,
    slot: u16,
    amount: u8,
) -> Option<ItemStack> {
    use create::api::arms::Transfer;
    let slot = u32::from(slot);
    if !OUTPUTS.contains(&slot) {
        return None;
    }
    let host = transfer.host();
    let depot = host.block_entity(point.level, point.pos)?;
    let held = depot.item_slot(host, slot).ok().flatten()?;
    let mut taken = held.clone();
    taken.set_count(held.count().min(u32::from(amount))).ok()?;
    if let Transfer::Commit(host) = transfer {
        let rest = held.shrink(taken.count());
        host.transaction(|host, tx| depot.set_item_slot(host, tx, slot, rest))
            .ok()?;
        show_contents(host, depot);
    }
    Some(taken)
}

/// `MerchantOfferInfo.equals`: the same items with the same components, counts aside.
fn same_trade(a: &Offer, b: &Offer) -> bool {
    fn same(a: &Option<ItemStack>, b: &Option<ItemStack>) -> bool {
        match (a, b) {
            (Some(a), Some(b)) => a.same_item(b) && a.same_components(b),
            (None, None) => true,
            _ => false,
        }
    }
    a.cost_a.same_item(&b.cost_a)
        && a.cost_a.same_components(&b.cost_a)
        && same(&a.cost_b, &b.cost_b)
        && a.result.same_item(&b.result)
        && a.result.same_components(&b.result)
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DepotPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((me, pos, level, state)) = event
            .subject
            .with_view(|v| (v.handle(), v.position(), v.level(), v.state()))
        else {
            return;
        };
        // Cheap gates first: one work cycle per depot every `WORK_INTERVAL` ticks, and
        // only during villagers' work hours.
        {
            let host = event.subject.host();
            let Some(game_time) = level.game_time(&*host) else {
                return;
            };
            if !engine::cycle_due(game_time, pos) {
                return;
            }
            // Worlds saved before the client's copy existed get it here.
            show_contents(host, me);
            let Some(day_time) = level.day_time(&*host) else {
                return;
            };
            if !engine::work_time(day_time) {
                return;
            }
        }
        let Some(nbt) = event.subject.with_view(|v| v.nbt().clone()) else {
            return;
        };
        let saved = {
            let host = event.subject.host();
            Saved::read(&nbt, &*host)
        };
        let outcome = {
            let host = event.subject.host();
            let Some(facing) = facing(state, &*host) else {
                return;
            };
            // The workstation is behind the depot's front (`AttachedTradingDepotFinder`).
            let poi_pos = engine::offset(pos, engine::offset_of(engine::opposite(&facing)));
            let Some(poi_state) = level.block_state(&*host, poi_pos) else {
                return;
            };
            let Some(poi) = host.block_states().poi_type(poi_state) else {
                return;
            };
            let poi_id = poi.as_str().to_owned();
            let Some(merchant) = working_merchant(&mut *host, level, poi_pos, &poi_id) else {
                return;
            };
            let Some(offers) = merchant.offers(&*host) else {
                return;
            };
            if offers.is_empty() {
                return;
            }

            let attached = attached_depots(&*host, level, poi_pos);
            let mut mine = Depot::default();
            let mut others = Vec::new();
            let mut others_be = Vec::new();
            for (at, be) in &attached {
                let input = be.item_slot(&*host, INPUT).ok().flatten();
                let filter = be.item_slot(&*host, FILTER).ok().flatten();
                if *at == pos {
                    mine = Depot { input, filter };
                } else {
                    others.push(Depot { input, filter });
                    others_be.push(*be);
                }
            }
            let outputs: Vec<Option<ItemStack>> = OUTPUTS
                .map(|slot| me.item_slot(&*host, slot).ok().flatten())
                .collect();
            let maxes: Vec<(ItemKey, u32)> = offers
                .iter()
                .map(|offer| {
                    let item = offer.result.item();
                    (item, host.max_stack_size(item).unwrap_or(64))
                })
                .collect();
            let max_of = |item: ItemKey| {
                maxes
                    .iter()
                    .find(|(key, _)| *key == item)
                    .map_or(64, |(_, max)| *max)
            };
            let plan = {
                let filters = Filters::compile(
                    &*host,
                    std::iter::once(&mine)
                        .chain(&others)
                        .filter_map(|depot| depot.filter.as_ref()),
                );
                engine::plan(&offers, &mine, &others, &outputs, MAX_TRADES, &max_of, &filters)
            };
            let Some(plan) = plan else {
                return;
            };
            let applied = host
                .transaction(|host, tx| -> Result<(), ()> {
                    me.set_item_slot(host, tx, INPUT, plan.input.clone())
                        .map_err(|_| ())?;
                    for (index, stack) in &plan.others {
                        others_be[*index]
                            .set_item_slot(host, tx, INPUT, stack.clone())
                            .map_err(|_| ())?;
                    }
                    for (slot, stack) in OUTPUTS.zip(plan.outputs.iter()) {
                        me.set_item_slot(host, tx, slot, stack.clone())
                            .map_err(|_| ())?;
                    }
                    if plan.xp > 0
                        && let Some(xp) = merchant.xp(&*host)
                    {
                        let _ = merchant.set_xp(host, xp + plan.xp);
                    }
                    Ok(())
                })
                .is_ok();
            if !applied {
                return;
            }
            for (index, _) in &plan.others {
                show_contents(host, others_be[*index]);
            }
            traded(saved, &plan, host)
        };
        {
            let host = event.subject.host();
            if let Some(data) = me.data(&*host) {
                let data = written(data, &outcome, &*host);
                let _ = me.replace_data(host, data);
            }
            show_contents(host, me);
            celebrate(host, level, pos);
        }
    }

    /// `ItemHelper.dropContents` and `FilteringBehaviour.destroy`: the stacks drop, and a filter
    /// item a player put in. A filter that is a copy of a held stack drops nothing.
    fn pre_remove_side_effects(
        &self,
        _level: &mut dyn LevelRandomHost,
        event: &mut PreRemoveSideEffectsEvent<'_>,
    ) {
        event.effects.set_keep_contents(true);
        let filter = put_in_filter(event.entity.nbt()).then_some(FILTER);
        for slot in (INPUT..=*OUTPUTS.end()).chain(filter) {
            if let Some(stack) = event.entity.copy_item_slot(slot) {
                let _ = event.effects.drop_slot(Some(stack));
            }
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(trade_update_tag(event.entity.nbt()))
    }

    /// `TradingDepotRenderer`: the input stack on the depot's tray, and its results.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let facing = facing(event.state, host).unwrap_or_else(|| "north".into());
        let (input, outputs) = shown(event.entity.nbt(), host);
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5, 0.5625, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], tray_rotation(&facing), [0.0, 0.0, 0.0]);
        if let Some(input) = input {
            let _ = draw.item(&input, ItemDisplayContext::Fixed, None, 0);
        }
        draw.pop();
        for (i, stack) in outputs.into_iter().enumerate() {
            let i = i as f32;
            let at = [
                0.5 + (i % 3.0 - 1.0) * 0.25,
                0.2 + (i / 3.0).floor() * 0.06,
                0.2,
            ];
            draw.push();
            draw.translate(at);
            draw.scale([0.4; 3]);
            let _ = draw.item(&stack, ItemDisplayContext::Fixed, None, 0);
            draw.pop();
        }
    }
}

/// Accounts one work cycle's trades, as `TradingDepotBlockEntity.tryTradeWith` does:
/// counters reset when the traded offer changes, and the advancement triggers fire.
fn traded(saved: Saved, plan: &Plan, host: &mut dyn ServerHost) -> Saved {
    let Some(last) = &plan.last else {
        return saved;
    };
    // Upstream compares `MerchantOfferInfo`s; a world the port saved earlier holds the
    // old signature string instead.
    let same = match (&saved.last_trade, &saved.legacy_last_trade) {
        (Some(previous), _) => same_trade(previous, last),
        (None, Some(legacy)) => *legacy == signature(last, &*host),
        (None, None) => false,
    };
    let mut traded = if same { saved.traded } else { 0 };
    let mut output_total = if same { saved.output_total } else { 0 };
    let trades = plan.trades as i32;
    traded += trades;
    output_total += trades * last.result.count() as i32;
    let saved = Saved {
        last_trade: Some(last.clone()),
        legacy_last_trade: None,
        last_trades: trades,
        output_total,
        traded,
        ..saved
    };
    if let Some(owner) = saved.owner
        && let Some(player) = host.player(owner)
    {
        // `tryTradeWith`'s award, and `checkForAwardedAdvancements`' thresholds.
        fire(host, player, MONEY_MONEY_MONEY);
        if last.result.item().id(&*host) == Some("minecraft:emerald") {
            if output_total >= 64 {
                fire(host, player, DROP_SHIPPER);
            }
            if output_total >= 1000 {
                fire(host, player, HAPPY_JEFF);
            }
        }
    }
    saved
}

fn fire(host: &mut dyn ServerHost, player: PlayerRef, trigger: &str) {
    let Ok(id) = Identifier::parse(trigger) else {
        return;
    };
    let _ = player.trigger_criterion(host, &id, &mut Always);
}

/// A criterion with no conditions of its own.
struct Always;

impl mod_api::CriterionTest for Always {
    fn test(
        &mut self,
        _criterion: &dyn mod_api::CriterionContext,
    ) -> Result<bool, mod_api::CriterionTestError> {
        Ok(true)
    }
}

/// What tells one trade from another, as `MerchantOfferInfo`'s equality does.
fn signature(offer: &Offer, host: &dyn Host) -> String {
    let name =
        |stack: &ItemStack| format!("{}x{}", stack.item().id(host).unwrap_or("?"), stack.count());
    let b = offer.cost_b.as_ref().map(name).unwrap_or_default();
    format!("{} + {} -> {}", name(&offer.cost_a), b, name(&offer.result))
}

/// The happy-villager puff and a yes: the trade's celebration.
fn celebrate(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    let at = [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.6,
        f64::from(pos[2]) + 0.5,
    ];
    level.play_sound(
        host,
        "minecraft:entity.villager.celebrate",
        at,
        SoundSource::Neutral,
        0.6,
        1.0,
        None,
    );
    if let Some(particle) = HAPPY_VILLAGER.get() {
        let options = ParticleOptions::simple(*particle);
        let _ = level.send_particles(host, &options, None, at, [0.4, 0.4, 0.4], 0.05, 4);
    }
}

/// The villager working at the workstation: the villager whose claimed job site is
/// that POI (`Brain` memory `minecraft:job_site`), with a profession matching the POI
/// type, standing near it.
fn working_merchant(
    host: &mut dyn ServerHost,
    level: LevelRef,
    poi: [i32; 3],
    poi_id: &str,
) -> Option<MerchantRef> {
    let center = [
        f64::from(poi[0]) + 0.5,
        f64::from(poi[1]) + 0.5,
        f64::from(poi[2]) + 0.5,
    ];
    let min = [center[0] - REACH, center[1] - 3.0, center[2] - REACH];
    let max = [center[0] + REACH, center[1] + 4.0, center[2] + REACH];
    let mut found: Vec<(f64, mod_api::EntityRef)> = Vec::new();
    {
        let read: &dyn ServerHost = &*host;
        let _ = level.visit_entities_in(read, min, max, &mut |entity| {
            if let Some(at) = entity.position(read) {
                let distance = (at[0] - center[0]).powi(2)
                    + (at[1] - center[1]).powi(2)
                    + (at[2] - center[2]).powi(2);
                if distance <= REACH * REACH {
                    found.push((distance, entity));
                }
            }
            ControlFlow::Continue(())
        });
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, entity) in found {
        let Some(merchant) = host.merchant(entity) else {
            continue;
        };
        if merchant.profession(&*host).as_deref() != Some(poi_id) {
            continue;
        }
        // A readable job site must be this workstation; unreadable NBT keeps the
        // profession-and-distance answer.
        match entity.nbt(host).as_ref().and_then(job_site_of) {
            Some(site) => {
                if !site.matches(level.dimension().id(&*host), poi) {
                    continue;
                }
                return Some(merchant);
            }
            None => return Some(merchant),
        }
    }
    None
}

/// A villager's claimed job site, from its saved `Brain` memories: the `GlobalPos` under
/// `Brain.memories.minecraft:job_site.value`, its dimension and block position.
#[derive(Clone, Debug, PartialEq, Eq)]
struct JobSite {
    dimension: String,
    pos: [i32; 3],
}

impl JobSite {
    /// Whether this site is `poi` in `dimension`. An unknown dimension keeps the
    /// position-only answer.
    fn matches(&self, dimension: Option<&str>, poi: [i32; 3]) -> bool {
        self.pos == poi && dimension.is_none_or(|dimension| dimension == self.dimension)
    }
}

fn job_site_of(nbt: &Compound) -> Option<JobSite> {
    let Tag::Compound(brain) = nbt.get(&"Brain".into())? else {
        return None;
    };
    let memories = brain.get(&"memories".into())?;
    let site = memories.get("minecraft:job_site")?;
    let value = site.get("value")?;
    let dimension = match value.get("dimension")? {
        Tag::String(dimension) => dimension.to_string_lossy(),
        _ => return None,
    };
    match value.get("pos")? {
        Tag::IntArray(pos) if pos.len() == 3 => Some(JobSite {
            dimension,
            pos: [pos[0], pos[1], pos[2]],
        }),
        _ => None,
    }
}

/// The depots attached to the workstation: in each horizontal direction, a depot facing it
/// (`AttachedTradingDepotFinder.lookForTradingDepots`).
fn attached_depots(
    host: &dyn Host,
    level: LevelRef,
    poi: [i32; 3],
) -> Vec<([i32; 3], BlockEntityRef)> {
    let mut out = Vec::new();
    for direction in engine::HORIZONTAL {
        let at = engine::offset(poi, engine::offset_of(direction));
        let Some(state) = level.block_state(host, at) else {
            continue;
        };
        if state.block().id(host) != Some(BLOCK) {
            continue;
        }
        let faces = {
            let facts = host.block_states();
            state.property(&facts, "facing").ok().flatten() == Some(direction)
        };
        if !faces {
            continue;
        }
        if let Some(entity) = host.block_entity(level, at) {
            out.push((at, entity));
        }
    }
    out
}

/// `TradingDepotBlock.updateEntityAfterFallOn`: a dropped item resting on the depot goes into
/// its input, as a belt's or funnel's would.
pub fn take_landed_item(
    host: &mut dyn ServerHost,
    dimension: &str,
    entity: mod_api::EntityRef,
) -> bool {
    let Some(at) = entity.position(&*host) else {
        return false;
    };
    let cell = [
        at[0].floor() as i32,
        at[1].floor() as i32,
        at[2].floor() as i32,
    ];
    let Some(level) = host.level(dimension) else {
        return false;
    };
    for below in [cell, [cell[0], cell[1] - 1, cell[2]]] {
        let Some(state) = level.block_state(&*host, below) else {
            continue;
        };
        if state.block().id(&*host) != Some(BLOCK) {
            continue;
        }
        let Some(depot) = host.block_entity(level, below) else {
            continue;
        };
        let Some(item) = host.item_entity(entity) else {
            continue;
        };
        let Some(stack) = item.with_stack(&*host, |view| view.project()).flatten() else {
            continue;
        };
        let left = insert_input(host, depot, stack);
        let _ = item.set_stack(host, left);
        return true;
    }
    false
}

/// Puts as much of `stack` into the input as fits, returning what did not go in.
fn insert_input(
    host: &mut dyn ServerHost,
    depot: BlockEntityRef,
    stack: ItemStack,
) -> Option<ItemStack> {
    let current = depot.item_slot(&*host, INPUT).ok().flatten();
    let max = host.max_stack_size(stack.item()).unwrap_or(64);
    let Some((put, rest)) = engine::merge_input(current.as_ref(), &stack, max) else {
        return Some(stack);
    };
    let wrote = host
        .transaction(|host, tx| depot.set_item_slot(host, tx, INPUT, Some(put)))
        .is_ok();
    if !wrote {
        return Some(stack);
    }
    show_contents(host, depot);
    rest
}

/// The block's `facing` property.
fn facing(state: BlockState, host: &dyn Host) -> Option<String> {
    let facts = host.block_states();
    state
        .property(&facts, "facing")
        .ok()
        .flatten()
        .map(str::to_owned)
}

fn host_of<'a>(side: &'a HostSide<'_>) -> &'a dyn Host {
    match side {
        HostSide::Server(host) => &**host,
        HostSide::Client(host) => &**host,
    }
}

/// The facing a wrench click gives a horizontal-facing block: a quarter turn only when
/// the clicked face is vertical (`IWrenchable.getRotatedBlockState`).
pub fn turned_facing(facing: &str, face: [i32; 3]) -> Option<&'static str> {
    if face[1] == 0 {
        return None;
    }
    Some(match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
    })
}

/// Turns the depot's front a quarter, as Create's wrench does on a facing block: only a
/// click on the top or bottom turns a horizontal facing (`IWrenchable.getRotatedBlockState`).
fn turn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    facing: &str,
    face: [i32; 3],
) -> bool {
    let Some(next) = turned_facing(facing, face) else {
        return false;
    };
    let next_state = {
        let facts = host.block_states();
        state.with(&facts, "facing", next).ok()
    };
    let Some(next_state) = next_state else {
        return false;
    };
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    if level.set_block(host, pos, next_state, flags).is_err() {
        return false;
    }
    level.play_sound(
        host,
        "minecraft:block.lever.click",
        center(pos),
        SoundSource::Blocks,
        0.5,
        1.0,
        None,
    );
    true
}

/// The tray items' turn for a depot facing: `90 - 90 * facing.get2DDataValue()`, as
/// `TradingDepotRenderer` rotates them (south 0, west 1, north 2, east 3).
pub fn tray_rotation(facing: &str) -> f32 {
    let data = match facing {
        "south" => 0,
        "west" => 1,
        "east" => 3,
        _ => 2, // north
    };
    (90 - 90 * data) as f32
}

/// Whether the filter slot holds a filter item a player put in.
fn put_in_filter(nbt: &Compound) -> bool {
    matches!(nbt.get(&FILTER_PUT_IN.into()), Some(Tag::Byte(1)))
}

/// Sets (or clears) the filter slot (`FilteringBehaviour.onShortInteract`): a filter item
/// leaves the hand and the one that was there comes back, any other stack is copied. False
/// when nothing was written.
fn set_filter(
    host: &mut dyn ServerHost,
    level: LevelRef,
    depot: BlockEntityRef,
    player: PlayerRef,
    hand: Hand,
    held: Option<ItemStack>,
) -> bool {
    let Some(data) = depot.data(&*host) else {
        return false;
    };
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    let creative = player.is_creative(&*host) == Some(true);
    let held_is_filter_item = held
        .as_ref()
        .is_some_and(|stack| is_filter_item(&*host, stack));
    let click = engine::filter_click(held_is_filter_item, put_in_filter(&data), creative);
    let old = depot.item_slot(&*host, FILTER).ok().flatten();
    let filter = held.clone().and_then(|mut one| one.set_count(1).ok().map(|()| one));
    let done = host
        .transaction(|host, tx| -> Result<(), ()> {
            depot
                .set_item_slot(host, tx, FILTER, filter)
                .map_err(drop)?;
            if click.take_held
                && let Some(held) = held
            {
                living
                    .set_hand_item(host, hand, held.shrink(1))
                    .map_err(drop)?;
            }
            // Only a filter item that left a hand comes back when the depot breaks.
            let mut marker = Compound::new();
            marker.insert(FILTER_PUT_IN.into(), Tag::Byte(i8::from(click.take_held)));
            depot.merge_data_quiet(host, marker).map_err(drop)?;
            Ok(())
        })
        .is_ok();
    if done
        && click.give_old
        && let Some(old) = old
    {
        let pos = depot.position(&*host).unwrap_or([0, 0, 0]);
        if let Ok(Some(left)) = player.give_stack(host, old) {
            let _ = level.pop_resource(host, pos, left);
        }
    }
    done
}

/// Puts the held stack in the input slot, giving back what was there.
fn put_in(
    host: &mut dyn ServerHost,
    level: LevelRef,
    depot: BlockEntityRef,
    player: PlayerRef,
    hand: Hand,
    held: &ItemStack,
) -> bool {
    let old = depot.item_slot(&*host, INPUT).ok().flatten();
    let Some(living) = host.living(player.entity()) else {
        return false;
    };
    // A slot holds no more than the item's stack limit.
    let max = host.max_stack_size(held.item()).unwrap_or(64);
    let mut put = held.clone();
    if put.count() > max && put.set_count(max).is_err() {
        return false;
    }
    let remainder = held.clone().shrink(put.count());
    let done = host
        .transaction(|host, tx| -> Result<(), ()> {
            depot
                .set_item_slot(host, tx, INPUT, Some(put.clone()))
                .map_err(|_| ())?;
            living
                .set_hand_item(host, hand, remainder.clone())
                .map_err(|_| ())?;
            Ok(())
        })
        .is_ok();
    if !done {
        return false;
    }
    show_contents(host, depot);
    let pos = depot.position(&*host).unwrap_or([0, 0, 0]);
    if let Some(old) = old {
        match player.give_stack(host, old) {
            Ok(Some(left)) => {
                let _ = level.pop_resource(host, pos, left);
            }
            _ => {}
        }
    }
    level.play_sound(
        host,
        "create:depot_slide",
        center(pos),
        SoundSource::Blocks,
        0.5,
        1.0,
        None,
    );
    true
}

/// Takes the results, else the input, into the player's inventory. False when there was
/// nothing to take.
fn take_out(
    host: &mut dyn ServerHost,
    depot: BlockEntityRef,
    player: PlayerRef,
    pos: [i32; 3],
) -> bool {
    let mut any = false;
    for slot in OUTPUTS {
        any |= take_slot(host, depot, player, pos, slot);
    }
    if !any {
        any = take_slot(host, depot, player, pos, INPUT);
    }
    if any {
        show_contents(host, depot);
    }
    any
}

fn take_slot(
    host: &mut dyn ServerHost,
    depot: BlockEntityRef,
    player: PlayerRef,
    pos: [i32; 3],
    slot: u32,
) -> bool {
    host.transaction(|host, tx| -> Result<(), ()> {
        let stack = depot.item_slot(&*host, slot).map_err(drop)?.ok_or(())?;
        depot.set_item_slot(host, tx, slot, None).map_err(drop)?;
        match player.give_stack(host, stack) {
            Ok(None) => Ok(()),
            Ok(Some(left)) => {
                let level = depot.level(&*host).ok_or(())?;
                let _ = level.pop_resource(host, pos, left);
                Ok(())
            }
            Err(_) => Err(()),
        }
    })
    .is_ok()
}

fn center(pos: [i32; 3]) -> [f64; 3] {
    [
        f64::from(pos[0]) + 0.5,
        f64::from(pos[1]) + 0.5,
        f64::from(pos[2]) + 0.5,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids: Vec<Identifier> = [
            "minecraft:emerald",
            "minecraft:book",
            "minecraft:bread",
            "minecraft:wheat",
        ]
        .iter()
        .map(|id| Identifier::parse(id).unwrap())
        .collect();
        host.registries.resolve_items(ids).unwrap();
        host
    }

    fn stack(host: &FakeHost, id: &str, count: u32) -> ItemStack {
        let key = host.item_key(&Identifier::parse(id).unwrap()).unwrap();
        ItemStack::new(key, count).unwrap()
    }

    #[test]
    fn goggles_show_contents_and_the_last_synced_trade() {
        let host = host();
        let emeralds = stack(&host, "minecraft:emerald", 2);
        let books = stack(&host, "minecraft:book", 3);
        let saved = Saved {
            owner: Some(5),
            last_trade: Some(Offer {
                cost_a: emeralds.clone(),
                cost_b: Some(books.clone()),
                result: books.clone(),
            }),
            last_trades: 2,
            ..Saved::default()
        };
        let data = trade_update_tag(&saved.to_data(&host));
        assert_eq!(data.len(), 2);
        let name_of = |stack: &ItemStack| Text::literal(stack.item().id(&host).unwrap());
        let lines = depot_tooltip_lines(&host, Some(emeralds), vec![books], &data, 1, name_of);
        assert_eq!(lines.len(), 10);
        let indents: Vec<u8> = lines.iter().map(|(_, indent)| *indent).collect();
        assert_eq!(indents, [0, 1, 2, 1, 2, 0, 1, 2, 0, 0]);
        // `TFLang.itemStack`: the hover name, then ` xN`.
        assert_eq!(lines[2].0.children[0].content, Text::literal("minecraft:emerald").content);
        assert_eq!(lines[2].0.children[1].content, Text::literal(" x2").content);
        assert_eq!(lines[5].0.children[0].content, Text::literal(" (x2)").content);
        assert_eq!(lines[5].0.children[0].style.color.as_deref(), Some("#55FFFF"));
        assert_eq!(lines[6].0.children[2], Text::literal(" + "));
        assert_eq!(lines[9].0.children[0].content, Text::literal(" 1 ").content);
        assert_eq!(lines[9].0.style.color.as_deref(), Some("dark_gray"));
        assert_eq!(depot_tooltip_lines(&host, None, Vec::new(), &Compound::new(), 0, name_of).len(), 1);
    }

    #[test]
    fn the_client_gets_the_stacks_and_their_absence() {
        let host = host();
        let wheat = stack(&host, "minecraft:wheat", 20);
        let bread = stack(&host, "minecraft:bread", 6);
        let data = |input: Option<&ItemStack>, outputs: &[ItemStack]| {
            let mut data = Compound::new();
            data.insert(SHOWN.into(), Tag::Compound(shown_tag(&host, input, outputs)));
            data.insert("Items".into(), Tag::List(Vec::new()));
            trade_update_tag(&data)
        };
        let sent = data(Some(&wheat), std::slice::from_ref(&bread));
        assert_eq!(shown(&sent, &host), (Some(wheat), vec![bread]));
        assert_eq!(sent.len(), 1, "nothing but what the client reads");
        // An emptied depot says so: an update tag leaves a missing key as it was.
        let emptied = data(None, &[]);
        assert_eq!(emptied.len(), 1);
        assert_eq!(shown(&emptied, &host), (None, Vec::new()));
    }

    #[test]
    fn a_trade_without_a_second_cost_forgets_the_last_ones() {
        let host = host();
        let save = |cost_b| Saved {
            last_trade: Some(Offer {
                cost_a: stack(&host, "minecraft:emerald", 1),
                cost_b,
                result: stack(&host, "minecraft:bread", 6),
            }),
            ..Saved::default()
        };
        let mut data = save(Some(stack(&host, "minecraft:book", 1))).to_data(&host);
        data.insert("Items".into(), Tag::List(Vec::new()));
        let next = save(None);
        let data = written(data, &next, &host);
        assert_eq!(Saved::read(&data, &host), next);
        assert!(data.contains_key(&"Items".into()), "the depot's stacks stay");
    }

    #[test]
    fn only_a_filter_item_put_in_drops() {
        assert!(!put_in_filter(&Compound::new()), "an old world's filter is a copy");
        let marked = |value| Compound::from([(FILTER_PUT_IN.into(), Tag::Byte(value))]);
        assert!(put_in_filter(&marked(1)));
        assert!(!put_in_filter(&marked(0)));
    }

    #[test]
    fn the_owner_saves_as_upstreams_uuid_int_array() {
        let host = host();
        let uuid = 0x1234_abcd_ef01_2345_6789_abcd_ef01_2345u128;
        // `TFAdvancementBehaviour.write`: `tag.putUUID("Owner", uuid)`.
        let data = Saved::with_owner(uuid).to_data(&host);
        let Tag::IntArray(words) = data.get(&OWNER.into()).unwrap() else {
            panic!("Owner is not an int array");
        };
        assert_eq!(words.len(), 4);
        assert_eq!(Saved::read(&data, &host).owner, Some(uuid));

        // A world the port saved with its hex string still reads.
        let mut legacy = Compound::new();
        legacy.insert(
            OWNER.into(),
            Tag::String(format!("{uuid:032x}").as_str().into()),
        );
        assert_eq!(Saved::read(&legacy, &host).owner, Some(uuid));
        assert_eq!(Saved::read(&Compound::new(), &host).owner, None);
    }

    #[test]
    fn the_last_trade_saves_as_upstreams_merchant_offer_info() {
        let host = host();
        let offer = Offer {
            cost_a: stack(&host, "minecraft:emerald", 2),
            cost_b: Some(stack(&host, "minecraft:book", 1)),
            result: stack(&host, "minecraft:bread", 6),
        };
        let saved = Saved {
            last_trade: Some(offer.clone()),
            last_trades: 3,
            output_total: 18,
            traded: 5,
            ..Saved::default()
        };
        let data = saved.to_data(&host);
        let Some(Tag::Compound(last)) = data.get(&LAST_TRADE.into()) else {
            panic!("LastTrade is not a compound");
        };
        // `MerchantOfferInfo.write`: the three stacks under these keys.
        assert!(matches!(last.get(&"CostA".into()), Some(Tag::Compound(_))));
        assert!(matches!(last.get(&"CostB".into()), Some(Tag::Compound(_))));
        assert!(matches!(last.get(&"Result".into()), Some(Tag::Compound(_))));
        let read = Saved::read(&data, &host);
        assert_eq!(read.last_trade, Some(offer));
        assert_eq!(
            (read.last_trades, read.output_total, read.traded),
            (3, 18, 5)
        );

        // The port's old signature string still reads, as a legacy value.
        let mut legacy = Compound::new();
        legacy.insert(
            LAST_TRADE.into(),
            Tag::String("minecraft:emerald x2 + minecraft:book x1 -> minecraft:bread x6".into()),
        );
        let read = Saved::read(&legacy, &host);
        assert_eq!(read.last_trade, None);
        assert!(read.legacy_last_trade.is_some());
    }

    #[test]
    fn an_empty_second_cost_saves_as_an_empty_compound() {
        let host = host();
        let offer = Offer {
            cost_a: stack(&host, "minecraft:wheat", 20),
            cost_b: None,
            result: stack(&host, "minecraft:bread", 6),
        };
        let data = Saved {
            last_trade: Some(offer.clone()),
            ..Saved::default()
        }
        .to_data(&host);
        let Some(Tag::Compound(last)) = data.get(&LAST_TRADE.into()) else {
            panic!("LastTrade is not a compound");
        };
        assert_eq!(
            last.get(&"CostB".into()),
            Some(&Tag::Compound(Compound::new()))
        );
        assert_eq!(Saved::read(&data, &host).last_trade, Some(offer));
    }

    #[test]
    fn a_trade_is_the_same_without_its_counts() {
        // `MerchantOfferInfo.equals` compares items and components, not counts.
        let host = host();
        let a = Offer {
            cost_a: stack(&host, "minecraft:emerald", 1),
            cost_b: None,
            result: stack(&host, "minecraft:bread", 2),
        };
        let b = Offer {
            cost_a: stack(&host, "minecraft:emerald", 9),
            cost_b: None,
            result: stack(&host, "minecraft:bread", 7),
        };
        assert!(same_trade(&a, &b));
        let c = Offer {
            result: stack(&host, "minecraft:wheat", 2),
            ..a.clone()
        };
        assert!(!same_trade(&a, &c));
    }

    #[test]
    fn a_client_click_predicts_the_swing_exactly_as_upstream() {
        let mut host = FakeHost::new();
        let client = HostSide::Client(&mut host);
        // `TradingDepotBlock.useItemOn` returns SUCCESS on the client for every face but
        // the one behind the depot: the predicted swing, with no slot changes.
        for face in [[0, 1, 0], [0, -1, 0], [1, 0, 0], [-1, 0, 0], [0, 0, -1]] {
            assert_eq!(
                click_answer(&client, "north", face),
                ClickAnswer::Swing,
                "{face:?}"
            );
        }
        // The back face is left to the block behind it.
        assert_eq!(click_answer(&client, "north", [0, 0, 1]), ClickAnswer::Pass);

        // The server changes the depot instead.
        let server = HostSide::Server(&mut host);
        assert_eq!(
            click_answer(&server, "north", [0, 1, 0]),
            ClickAnswer::Handle
        );
    }

    #[test]
    fn a_wrench_turns_the_depot_only_from_the_top_or_bottom() {
        // `IWrenchable.getRotatedBlockState`: a horizontal facing turns about y only.
        assert_eq!(turned_facing("north", [0, 1, 0]), Some("east"));
        assert_eq!(turned_facing("west", [0, -1, 0]), Some("north"));
        assert_eq!(turned_facing("north", [1, 0, 0]), None);
        assert_eq!(turned_facing("north", [0, 0, -1]), None);
    }

    #[test]
    fn the_tray_turns_as_upstream_renders_it() {
        // `90 - 90 * get2DDataValue` (south 0, west 1, north 2, east 3).
        assert_eq!(tray_rotation("south"), 90.0);
        assert_eq!(tray_rotation("west"), 0.0);
        assert_eq!(tray_rotation("north"), -90.0);
        assert_eq!(tray_rotation("east"), -180.0);
    }

    #[test]
    fn a_villagers_job_site_reads_dimension_and_position() {
        let site = Tag::compound([
            ("dimension", Tag::String("minecraft:overworld".into())),
            ("pos", Tag::IntArray(vec![10, 64, -3])),
        ]);
        let memory = Tag::compound([("value", site)]);
        let brain = Tag::compound([("memories", Tag::compound([("minecraft:job_site", memory)]))]);
        let nbt = Compound::from([("Brain".into(), brain)]);
        let site = job_site_of(&nbt).unwrap();
        assert_eq!(
            (site.dimension.as_str(), site.pos),
            ("minecraft:overworld", [10, 64, -3])
        );
        assert!(site.matches(Some("minecraft:overworld"), [10, 64, -3]));
        // The same position in another dimension is another workstation.
        assert!(!site.matches(Some("minecraft:the_nether"), [10, 64, -3]));
        // An unknown dimension keeps the position-only answer.
        assert!(site.matches(None, [10, 64, -3]));
        assert!(!site.matches(Some("minecraft:overworld"), [10, 64, -2]));

        // No brain, no job site.
        assert_eq!(job_site_of(&Compound::new()), None);
        let no_site = Compound::from([(
            "Brain".into(),
            Tag::compound([("memories", Tag::Compound(Compound::new()))]),
        )]);
        assert_eq!(job_site_of(&no_site), None);
    }
}
