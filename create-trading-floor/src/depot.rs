//! The trading depot block and its block entity.
//!
//! Upstream's `TradingDepotBlock` is a horizontal depot with an item handler, a filter
//! behaviour and a villager-attached trade behaviour. Here the handler is the engine's
//! [`ModContainer`]: slot 0 is the input, slots 1..=8 the results automation may pull,
//! and slot 9 an internal trade filter. The villager side is driven from the block's own
//! tick: during villagers' work hours, a villager of the profession whose workstation
//! this depot faces trades with it, where upstream's `WorkAtPoi` mixin runs its trades
//! when the villager works at that workstation.

use crate::engine::{self, Depot, Offer, Plan};
use mod_api::{
    BlockEntityPart, BlockEntityRef, BlockEntitySubmitEvent, BlockEntityTickEvent, BlockPart,
    BlockState, BlockUpdateFlags, ClientHost, Compound, Hand, Host, HostBlockStates, HostSide,
    HostTransaction, Identifier, InteractionResult, ItemDisplayContext, ItemKey, ItemStack,
    LevelRef, MerchantRef, ModContainer, ModContainerInsertRule, ParticleOptions, PlayerRef,
    Registrar, ServerHost, SoundSource, Tag, UseItemOnEvent, UseWithoutItemEvent,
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

const MONEY_MONEY_MONEY: &str = "trading_floor:money_money_money_builtin";
const DROP_SHIPPER: &str = "trading_floor:drop_shipper_builtin";
const HAPPY_JEFF: &str = "trading_floor:happy_jeff_builtin";

static HAPPY_VILLAGER: OnceLock<mod_api::ParticleKey> = OnceLock::new();

pub fn register(r: &mut dyn Registrar) {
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
    r.block_part(key, DepotPart);
}

struct DepotPart;

#[mod_api::sunrise_part]
impl BlockPart for DepotPart {
    fn use_item_on(
        &self,
        host: HostSide,
        event: &mut UseItemOnEvent<'_>,
    ) -> Option<InteractionResult> {
        let click = event.click;
        let facing = facing(event.state, host_of(&host))?;
        // `TradingDepotBlock.useItemOn`: the face away from the depot's front is left to
        // the block behind it.
        if click.hit.face == engine::offset_of(engine::opposite(&facing)) {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let depot = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);

        // A wrench turns the depot, or sneaking takes it, as Create's IWrenchable does.
        if let Some(stack) = click.stack
            && stack.item().id(&*host) == Some("create:wrench")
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
                turn(host, level, click.pos, event.state, &facing)
            };
            return done.then_some(InteractionResult::Success);
        }

        // Sneaking with an item sets the trade filter.
        if sneaking && click.hand == Hand::Main {
            let held = click.stack.cloned();
            return set_filter(host, depot, held).then_some(InteractionResult::Success);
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
        if click.hit.face == engine::offset_of(engine::opposite(&facing)) {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let level = host.level(click.dimension.key().id())?;
        let depot = host.block_entity(level, click.pos)?;
        let player = host.player(click.player)?;
        let sneaking = player.entity().is_shift_key_down(&*host) == Some(true);
        // Sneaking with an empty hand clears the trade filter.
        if sneaking && click.hand == Hand::Main {
            return set_filter(host, depot, None).then_some(InteractionResult::Success);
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
        let _ = depot.merge_data_quiet(host, Saved::with_owner(uuid).to_data());
    }
}

/// The depot's saved counters, as upstream's block entity keeps them.
#[derive(Clone, Debug, Default, PartialEq)]
struct Saved {
    owner: Option<u128>,
    last_trade: Option<String>,
    last_trades: i32,
    output_total: i32,
    traded: i32,
}

impl Saved {
    fn read(nbt: &Compound) -> Self {
        let text = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        };
        let int = |key: &str| match nbt.get(&key.into()) {
            Some(Tag::Int(v)) => *v,
            _ => 0,
        };
        Self {
            owner: text(OWNER).and_then(|s| u128::from_str_radix(&s, 16).ok()),
            last_trade: text(LAST_TRADE),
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

    fn to_data(&self) -> Compound {
        let mut data = Compound::new();
        if let Some(owner) = self.owner {
            data.insert(
                OWNER.into(),
                Tag::String(format!("{owner:032x}").as_str().into()),
            );
        }
        data
    }

    fn write(&self, view: &mut mod_api::BlockEntityView<'_>) {
        view.set_nbt(
            OWNER.into(),
            self.owner
                .map(|owner| Tag::String(format!("{owner:032x}").as_str().into())),
        );
        view.set_nbt(
            LAST_TRADE.into(),
            self.last_trade
                .clone()
                .map(|s| Tag::String(s.as_str().into())),
        );
        view.set_nbt(LAST_TRADES.into(), Some(Tag::Int(self.last_trades)));
        view.set_nbt(OUTPUT_TOTAL.into(), Some(Tag::Int(self.output_total)));
        view.set_nbt(TRADED.into(), Some(Tag::Int(self.traded)));
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for DepotPart {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((me, pos, level, state, saved)) = event.subject.with_view(|v| {
            (
                v.handle(),
                v.position(),
                v.level(),
                v.state(),
                Saved::read(v.nbt()),
            )
        }) else {
            return;
        };
        let outcome = {
            let host = event.subject.host();
            let Some(game_time) = level.game_time(&*host) else {
                return;
            };
            // Cheap gates first: one work cycle per depot every `WORK_INTERVAL` ticks, and
            // only during villagers' work hours.
            if !engine::cycle_due(game_time, pos) {
                return;
            }
            let Some(day_time) = level.day_time(&*host) else {
                return;
            };
            if !engine::work_time(day_time) {
                return;
            }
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
            let Some(plan) = engine::plan(&offers, &mine, &others, &outputs, MAX_TRADES, &max_of)
            else {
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
            traded(saved, &plan, host)
        };
        event.subject.with_view(|mut v| outcome.write(&mut v));
        {
            let host = event.subject.host();
            let _ = me.set_changed(host);
            celebrate(host, level, pos);
        }
    }

    /// `TradingDepotRenderer`: the input stack on the depot's tray, and its results.
    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        let facing = facing(event.state, host).unwrap_or_else(|| "north".into());
        let turn = match facing.as_str() {
            "east" => 90.0,
            "south" => 180.0,
            "west" => 270.0,
            _ => 0.0,
        };
        let draw = &mut *event.draw;
        draw.push();
        draw.translate([0.5, 0.5625, 0.5]);
        draw.rotate_about([0.0, 1.0, 0.0], turn, [0.0, 0.0, 0.0]);
        if let Some(input) = event.entity.copy_item_slot(INPUT) {
            let _ = draw.item(&input, ItemDisplayContext::Fixed, None, 0);
        }
        draw.pop();
        for (i, stack) in OUTPUTS
            .filter_map(|slot| event.entity.copy_item_slot(slot))
            .enumerate()
        {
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
    let signature = signature(last, &*host);
    let same = saved.last_trade.as_deref() == Some(signature.as_str());
    let mut traded = if same { saved.traded } else { 0 };
    let mut output_total = if same { saved.output_total } else { 0 };
    let trades = plan.trades as i32;
    traded += trades;
    output_total += trades * last.result.count() as i32;
    let saved = Saved {
        last_trade: Some(signature),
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
            Some(claimed) if claimed != poi => continue,
            _ => return Some(merchant),
        }
    }
    None
}

/// A villager's claimed job site, from its saved `Brain` memories
/// (`Brain.memories.minecraft:job_site.value.pos`).
fn job_site_of(nbt: &Compound) -> Option<[i32; 3]> {
    let Tag::Compound(brain) = nbt.get(&"Brain".into())? else {
        return None;
    };
    let memories = brain.get(&"memories".into())?;
    let site = memories.get("minecraft:job_site")?;
    match site.get("value")?.get("pos")? {
        Tag::IntArray(pos) if pos.len() == 3 => Some([pos[0], pos[1], pos[2]]),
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
    let original = stack.clone();
    let current = depot.item_slot(&*host, INPUT).ok().flatten();
    let max = host.max_stack_size(stack.item()).unwrap_or(64);
    let (put, rest) = match current {
        Some(mut held) if held.same_item(&stack) && held.same_components(&stack) => {
            let n = max.saturating_sub(held.count()).min(stack.count());
            if n == 0 {
                (None, Some(stack))
            } else {
                if held.grow(n).is_err() {
                    return Some(stack);
                }
                (Some(held), stack.shrink(n))
            }
        }
        None => (Some(stack), None),
        Some(_) => (None, Some(stack)),
    };
    let Some(put) = put else {
        return rest;
    };
    let wrote = host
        .transaction(|host, tx| depot.set_item_slot(host, tx, INPUT, Some(put)))
        .is_ok();
    if wrote { rest } else { Some(original) }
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

/// Turns the depot's front a quarter, as Create's wrench does on a facing block.
fn turn(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: [i32; 3],
    state: BlockState,
    facing: &str,
) -> bool {
    let next = match facing {
        "north" => "east",
        "east" => "south",
        "south" => "west",
        _ => "north",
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

/// Sets (or clears) the filter slot. False when nothing was written.
fn set_filter(host: &mut dyn ServerHost, depot: BlockEntityRef, filter: Option<ItemStack>) -> bool {
    let filter = filter.and_then(|stack| {
        let mut one = stack;
        one.set_count(1).ok().map(|()| one)
    });
    host.transaction(|host, tx| depot.set_item_slot(host, tx, FILTER, filter))
        .is_ok()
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

    #[test]
    fn the_owner_and_counters_read_back() {
        let data = Saved::with_owner(0x1234_abcd_ef01).to_data();
        assert_eq!(Saved::read(&data).owner, Some(0x1234_abcd_ef01));

        let mut nbt = Compound::new();
        nbt.insert(
            LAST_TRADE.into(),
            Tag::String("minecraft:wheat -> minecraft:bread".into()),
        );
        nbt.insert(LAST_TRADES.into(), Tag::Int(3));
        nbt.insert(OUTPUT_TOTAL.into(), Tag::Int(64));
        nbt.insert(TRADED.into(), Tag::Int(5));
        let saved = Saved::read(&nbt);
        assert_eq!(
            (saved.last_trades, saved.output_total, saved.traded),
            (3, 64, 5)
        );
        assert_eq!(
            saved.last_trade.as_deref(),
            Some("minecraft:wheat -> minecraft:bread")
        );
        assert_eq!(
            (saved.owner, Saved::read(&Compound::new()).owner),
            (None, None)
        );
    }

    #[test]
    fn a_villagers_job_site_reads_from_its_brain_memories() {
        let site = Tag::compound([
            ("dimension", Tag::String("minecraft:overworld".into())),
            ("pos", Tag::IntArray(vec![10, 64, -3])),
        ]);
        let memory = Tag::compound([("value", site)]);
        let brain = Tag::compound([("memories", Tag::compound([("minecraft:job_site", memory)]))]);
        let nbt = Compound::from([("Brain".into(), brain)]);
        assert_eq!(job_site_of(&nbt), Some([10, 64, -3]));

        // No brain, no job site.
        assert_eq!(job_site_of(&Compound::new()), None);
        let no_site = Compound::from([(
            "Brain".into(),
            Tag::compound([("memories", Tag::Compound(Compound::new()))]),
        )]);
        assert_eq!(job_site_of(&no_site), None);
    }
}
