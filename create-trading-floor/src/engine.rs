//! The depot's trade matching and the workstation work cycle, kept plain so they run
//! without the game.
//!
//! `TradingDepotBlockEntity.tryTakeMerchantOffer` is the rule followed here: a villager
//! offer trades when this depot's input slot holds its first payment and the depots
//! attached to the same workstation hold its second; the input is consumed and
//! `MerchantOffer.assemble`'s result joins the outputs. Like upstream, an offer's uses
//! and demand are left as they are.

use mod_api::{ItemKey, ItemStack};

/// Output slots after the input slot (`TradingDepotBehaviour.result`'s stacks).
pub const OUTPUT_SLOTS: usize = 8;

/// One depot as the trade reads it: its input stack and its trade filter.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Depot {
    pub input: Option<ItemStack>,
    pub filter: Option<ItemStack>,
}

/// What one work cycle did, for the block entity to write.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    /// This depot's input after the trades.
    pub input: Option<ItemStack>,
    /// The depots whose input the trades took from, by index into the `others` given,
    /// with what they hold after.
    pub others: Vec<(usize, Option<ItemStack>)>,
    /// Every output slot after the trades.
    pub outputs: Vec<Option<ItemStack>>,
    /// How many trades completed.
    pub trades: u32,
    /// Villager experience the trades earn.
    pub xp: i32,
    /// The last offer traded, for the depot's counters and advancement triggers.
    pub last: Option<Offer>,
}

/// The parts of a traded offer the depot keeps.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub cost_a: ItemStack,
    pub cost_b: Option<ItemStack>,
    pub result: ItemStack,
}

impl Offer {
    pub fn of(offer: &mod_api::MerchantOffer) -> Self {
        Self {
            cost_a: offer.base_cost_a.stack.clone(),
            cost_b: offer.cost_b(),
            result: offer.result.clone(),
        }
    }
}

/// How a depot's filter answers. The rules of Create's filter items come from
/// `create::api::filter`, which this module leaves to its caller.
pub trait FilterRules {
    /// Whether `filter` is one of Create's filter items (`instanceof FilterItem`).
    fn is_filter_item(&self, filter: &ItemStack) -> bool;
    /// `FilteringBehaviour.test`: `FilterItemStack.test(level, stack)`.
    fn test(&self, filter: &ItemStack, stack: &ItemStack) -> bool;
}

/// Whether the trading depot's own filter lets an offer's result through
/// (`TradingDepotBlockEntity.tryTradeWith`): no filter takes all, a filter item is asked, and
/// any other stack wants the same item with the same components (`isRequiredItem`).
pub fn own_filter_accepts(
    rules: &dyn FilterRules,
    filter: Option<&ItemStack>,
    result: &ItemStack,
) -> bool {
    filter.is_none_or(|filter| {
        if rules.is_filter_item(filter) {
            rules.test(filter, result)
        } else {
            filter.same_item(result) && filter.same_components(result)
        }
    })
}

/// Whether another depot at the workstation may pay for an offer
/// (`TradingDepotBehaviour.canBeUsedFor`).
pub fn other_filter_accepts(
    rules: &dyn FilterRules,
    filter: Option<&ItemStack>,
    result: &ItemStack,
) -> bool {
    filter.is_none_or(|filter| rules.test(filter, result))
}

/// What a click with a stack on the filter does with items (`FilteringBehaviour.onShortInteract`):
/// Create's filter items are really put in and given back, any other stack is only copied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilterClick {
    /// One of the held stack goes into the depot.
    pub take_held: bool,
    /// The filter item that was there goes back to the player.
    pub give_old: bool,
}

/// `held_is_filter_item`: the clicked stack is a filter item. `old_was_put_in`: the depot holds
/// a filter item a player put in. A creative player keeps what is in hand.
pub fn filter_click(held_is_filter_item: bool, old_was_put_in: bool, creative: bool) -> FilterClick {
    FilterClick {
        take_held: held_is_filter_item && !creative,
        give_old: old_was_put_in && !creative,
    }
}

/// `TradingDepotItemHandler.insertItem`: the input after `offered` is put on it, and what did
/// not fit. `max` is the item's stack size. `None` when nothing goes in.
pub fn merge_input(
    current: Option<&ItemStack>,
    offered: &ItemStack,
    max: u32,
) -> Option<(ItemStack, Option<ItemStack>)> {
    let held = match current {
        Some(held) if !held.is_stackable_with(offered) => return None,
        Some(held) => held.count(),
        None => 0,
    };
    let put = max.saturating_sub(held).min(offered.count());
    if put == 0 {
        return None;
    }
    let mut next = offered.clone();
    next.set_count(held + put).ok()?;
    Some((next, offered.clone().shrink(put)))
}

/// The two display link lines (`CurrentTradeCompletedCountDisplaySource`,
/// `TradeProductSumDisplaySource`) before any trade
/// (`display_link.trading_depot.no_trade`).
pub const NO_TRADE: &str = "No Trade";

/// `CurrentTradeCompletedCountDisplaySource.provideLine`.
pub fn completed_line(traded: bool, completed: i32) -> String {
    if traded { completed.to_string() } else { NO_TRADE.to_owned() }
}

/// `TradeProductSumDisplaySource.provideLine`: the summed count right before the product's name
/// (`TFLang.itemStackAlt` puts no space between them).
pub fn products_line(product: Option<&str>, sum: i32) -> String {
    product.map_or_else(|| NO_TRADE.to_owned(), |name| format!("{sum}{name}"))
}

/// Plans one work cycle, or `None` when no offer could be traded.
///
/// `offers` is the working villager's offer list, `me` this depot, `others` every
/// other depot attached to the same workstation, and `outputs` this depot's output
/// slots. `max_stack` is a traded result's stack limit, for merging outputs, and `rules` how
/// the depots' filters answer.
pub fn plan(
    offers: &[mod_api::MerchantOffer],
    me: &Depot,
    others: &[Depot],
    outputs: &[Option<ItemStack>],
    max_trades: u32,
    max_stack: &dyn Fn(ItemKey) -> u32,
    rules: &dyn FilterRules,
) -> Option<Plan> {
    // `TradingDepotBlockEntity.tryTradeWith` first requires an empty output.
    if outputs.iter().any(Option::is_some) {
        return None;
    }
    let mut input = me.input.clone();
    let mut other_inputs: Vec<Option<ItemStack>> =
        others.iter().map(|depot| depot.input.clone()).collect();
    let mut out: Vec<Option<ItemStack>> = vec![None; OUTPUT_SLOTS];
    let mut trades = 0;
    let mut xp = 0;
    let mut last: Option<Offer> = None;

    'offers: for offer in offers {
        if !own_filter_accepts(rules, me.filter.as_ref(), &offer.result) {
            continue;
        }
        // The other depots this offer may take from: their filters must accept its result.
        let usable: Vec<usize> = (0..others.len())
            .filter(|&i| other_filter_accepts(rules, others[i].filter.as_ref(), &offer.result))
            .collect();
        loop {
            if trades >= max_trades {
                break 'offers;
            }
            let Some((bought, result)) = take(offer, &input, &mut other_inputs, &usable) else {
                break;
            };
            // All or nothing: a result that would not fit stops the cycle, and a
            // half-merged trial is thrown away.
            let mut trial = out.clone();
            if put(&mut trial, result, max_stack).is_some() {
                break 'offers;
            }
            out = trial;
            input = bought.input;
            for (index, stack) in bought.others {
                other_inputs[index] = stack;
            }
            trades += 1;
            xp += offer.xp;
            last = Some(Offer::of(offer));
        }
        // Upstream stops after the first offer it traded.
        if trades > 0 {
            break;
        }
    }
    if trades == 0 {
        return None;
    }
    let others = other_inputs
        .into_iter()
        .enumerate()
        .filter(|(i, stack)| *stack != others[*i].input)
        .collect();
    Some(Plan {
        input,
        others,
        outputs: out,
        trades,
        xp,
        last,
    })
}

/// What taking one offer leaves behind.
struct Bought {
    input: Option<ItemStack>,
    others: Vec<(usize, Option<ItemStack>)>,
}

/// `tryTakeMerchantOffer`: takes one offer's payments from the input and the usable
/// depots, when together they hold them.
fn take(
    offer: &mod_api::MerchantOffer,
    input: &Option<ItemStack>,
    others: &mut [Option<ItemStack>],
    usable: &[usize],
) -> Option<(Bought, ItemStack)> {
    let cost_a = &offer.base_cost_a.stack;
    let held = input.as_ref()?;
    if !fits(cost_a, held) {
        return None;
    }
    let mut cost_b_total = 0u32;
    if let Some(cost_b) = offer.cost_b() {
        // The count of every usable depot's matching stack, as upstream sums them.
        let mut first = None;
        for &i in usable {
            if let Some(stack) = &others[i]
                && stack.same_item(&cost_b)
            {
                cost_b_total += stack.count();
                first.get_or_insert(i);
            }
        }
        if first.is_none() || cost_b_total < cost_b.count() {
            return None;
        }
    }
    let new_input = if cost_a.count() >= held.count() {
        None
    } else {
        let mut rest = held.clone();
        rest.set_count(held.count() - cost_a.count()).ok()?;
        Some(rest)
    };
    let mut taken = Vec::new();
    let mut left = offer.cost_b().map_or(0, |cost| cost.count());
    for &i in usable {
        if left == 0 {
            break;
        }
        let Some(stack) = &others[i] else { continue };
        // Upstream filters the sources to stacks of the cost's item: a depot holding
        // something else pays nothing.
        if !offer
            .cost_b()
            .is_some_and(|cost| stack.same_item(&cost))
        {
            continue;
        }
        let n = left.min(stack.count());
        let rest = if n >= stack.count() {
            None
        } else {
            let mut rest = stack.clone();
            rest.set_count(stack.count() - n).ok()?;
            Some(rest)
        };
        taken.push((i, rest));
        left -= n;
    }
    Some((
        Bought {
            input: new_input,
            others: taken,
        },
        offer.result.clone(),
    ))
}

/// Puts a result into the output slots, merging with the same item first. `None` when
/// it all went in, else what did not fit.
fn put(
    out: &mut [Option<ItemStack>],
    stack: ItemStack,
    max_stack: &dyn Fn(ItemKey) -> u32,
) -> Option<ItemStack> {
    let mut stack = stack;
    for slot in out.iter_mut() {
        if stack.count() == 0 {
            return None;
        }
        if let Some(held) = slot
            && held.same_item(&stack)
            && held.same_components(&stack)
        {
            let room = max_stack(held.item()).saturating_sub(held.count());
            let n = room.min(stack.count());
            if n > 0 {
                if held.grow(n).is_err() {
                    return Some(stack);
                }
                stack = stack.shrink(n)?;
            }
        }
    }
    for slot in out.iter_mut() {
        if slot.is_none() {
            *slot = Some(stack);
            return None;
        }
    }
    Some(stack)
}

/// Whether `have` is `need`'s item with the same components and at least its count
/// (`ItemStack.isSameItemSameComponents` plus the count, as upstream's
/// `satisfiedBaseCostBy`).
fn fits(need: &ItemStack, have: &ItemStack) -> bool {
    have.same_item(need) && have.same_components(need) && have.count() >= need.count()
}

/// Whether a depot works this tick: one work cycle every `WORK_INTERVAL` ticks,
/// offset by its position so nearby depots spread out.
pub const WORK_INTERVAL: i64 = 100;

pub fn cycle_due(game_time: i64, pos: [i32; 3]) -> bool {
    let phase =
        i64::from(pos[0].wrapping_mul(31) ^ pos[2].wrapping_mul(17)).rem_euclid(WORK_INTERVAL);
    (game_time + phase).rem_euclid(WORK_INTERVAL) == 0
}

/// Villagers' work hours: the `WORK` activity runs from 2000 to 9000 of a 24000 day.
pub fn work_time(day_time: i64) -> bool {
    (2000..9000).contains(&day_time.rem_euclid(24000))
}

/// The step from a block to its neighbour in `direction` (`north`, `south`, `east`, `west`).
pub fn offset_of(direction: &str) -> [i32; 3] {
    match direction {
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "east" => [1, 0, 0],
        "west" => [-1, 0, 0],
        _ => [0, 0, 0],
    }
}

pub fn opposite(direction: &str) -> &'static str {
    match direction {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        "west" => "east",
        _ => "north",
    }
}

pub fn offset(pos: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    [pos[0] + by[0], pos[1] + by[1], pos[2] + by[2]]
}

/// The horizontal directions, in the order the depot finder checks them: vanilla's
/// `Direction.values()` order (north, south, west, east), as `AttachedTradingDepotFinder`
/// streams it.
pub const HORIZONTAL: [&str; 4] = ["north", "south", "west", "east"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_happens_in_work_hours_only() {
        assert!(!work_time(0), "midnight");
        assert!(!work_time(1999));
        assert!(work_time(2000));
        assert!(work_time(5000));
        assert!(work_time(8999));
        assert!(!work_time(9000));
        assert!(!work_time(12000), "sleeping");
        assert!(work_time(24000 + 3000), "the next morning");
        assert!(work_time(-22000), "negative time is wrapped");
    }

    #[test]
    fn each_depot_has_one_cycle_per_interval() {
        let due: Vec<i64> = (0..200).filter(|t| cycle_due(*t, [3, 64, 7])).collect();
        assert_eq!(due.len(), 2);
        assert_eq!(due[1] - due[0], WORK_INTERVAL);
        // A neighbour trades at another tick.
        assert_ne!(
            (0..100).find(|t| cycle_dots(*t, [0, 64, 0])),
            (0..100).find(|t| cycle_dots(*t, [1, 64, 0]))
        );
    }

    fn cycle_dots(t: i64, pos: [i32; 3]) -> bool {
        cycle_due(t, pos)
    }

    #[test]
    fn directions_step_and_face_back() {
        // Direction.values() order for the horizontals, as the depot finder iterates it.
        assert_eq!(HORIZONTAL, ["north", "south", "west", "east"]);
        assert_eq!(offset_of("north"), [0, 0, -1]);
        assert_eq!(offset([5, 70, -2], offset_of("east")), [6, 70, -2]);
        for direction in HORIZONTAL {
            assert_eq!(
                offset(
                    offset([0, 0, 0], offset_of(direction)),
                    offset_of(opposite(direction))
                ),
                [0, 0, 0]
            );
        }
        assert_eq!(offset_of("up"), [0, 0, 0]);
    }

    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;
    use mod_api::{Identifier, ItemCost, ItemStack, MerchantOffer};

    fn host() -> FakeHost {
        let mut host = FakeHost::new();
        let ids: Vec<Identifier> = [
            "minecraft:emerald",
            "minecraft:book",
            "minecraft:wheat",
            "minecraft:bread",
            "minecraft:paper",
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

    fn offer(
        host: &FakeHost,
        cost: (&str, u32),
        second: Option<(&str, u32)>,
        result: (&str, u32),
    ) -> MerchantOffer {
        MerchantOffer::new(
            ItemCost::new(stack(host, cost.0, cost.1)),
            second.map(|(id, n)| ItemCost::new(stack(host, id, n))),
            stack(host, result.0, result.1),
            12,
            5,
            0.0,
        )
    }

    /// Create's rule for a stack that is no filter item: the same item.
    struct Plain;

    impl FilterRules for Plain {
        fn is_filter_item(&self, _: &ItemStack) -> bool {
            false
        }
        fn test(&self, filter: &ItemStack, stack: &ItemStack) -> bool {
            filter.same_item(stack)
        }
    }

    /// Paper stands for a Create filter item that lets anything but bread through.
    struct NoBread<'a>(&'a FakeHost);

    impl FilterRules for NoBread<'_> {
        fn is_filter_item(&self, filter: &ItemStack) -> bool {
            filter.item().id(self.0) == Some("minecraft:paper")
        }
        fn test(&self, _: &ItemStack, stack: &ItemStack) -> bool {
            stack.item().id(self.0) != Some("minecraft:bread")
        }
    }

    fn empty_outputs() -> Vec<Option<ItemStack>> {
        vec![None; OUTPUT_SLOTS]
    }

    #[test]
    fn a_matching_offer_trades_and_consumes_the_input() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:wheat", 10)),
            filter: None,
        };
        let offers = [offer(
            &host,
            ("minecraft:wheat", 20),
            None,
            ("minecraft:bread", 6),
        )];
        // Not enough wheat for the 20 the offer wants.
        assert_eq!(plan(&offers, &me, &[], &empty_outputs(), 4, &|_| 64, &Plain), None);

        let me = Depot {
            input: Some(stack(&host, "minecraft:wheat", 30)),
            ..me
        };
        let plan = plan(&offers, &me, &[], &empty_outputs(), 4, &|_| 64, &Plain).unwrap();
        assert_eq!(plan.trades, 1);
        assert_eq!(plan.input, Some(stack(&host, "minecraft:wheat", 10)));
        assert_eq!(plan.outputs[0], Some(stack(&host, "minecraft:bread", 6)));
        assert_eq!(plan.xp, 5);
        assert_eq!(
            plan.last.unwrap().result,
            stack(&host, "minecraft:bread", 6)
        );
    }

    #[test]
    fn a_second_payment_comes_from_the_other_depots() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:book", 1)),
            filter: None,
        };
        let other = Depot {
            input: Some(stack(&host, "minecraft:emerald", 3)),
            filter: None,
        };
        let offers = [offer(
            &host,
            ("minecraft:book", 1),
            Some(("minecraft:emerald", 5)),
            ("minecraft:emerald", 2),
        )];
        // Only 3 emeralds beside it: no trade.
        assert_eq!(
            plan(&offers, &me, &[other.clone()], &empty_outputs(), 4, &|_| 64, &Plain),
            None
        );

        let other = Depot {
            input: Some(stack(&host, "minecraft:emerald", 5)),
            ..other
        };
        let plan = plan(&offers, &me, &[other], &empty_outputs(), 4, &|_| 64, &Plain).unwrap();
        assert_eq!(plan.trades, 1);
        assert_eq!(plan.input, None);
        assert_eq!(plan.others, vec![(0, None)]);
        assert_eq!(plan.outputs[0], Some(stack(&host, "minecraft:emerald", 2)));
    }

    #[test]
    fn a_second_payment_comes_only_from_depots_holding_it() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:book", 1)),
            filter: None,
        };
        // The first attached depot holds something else; only the second has the payment.
        let paper = Depot {
            input: Some(stack(&host, "minecraft:paper", 5)),
            filter: None,
        };
        let emeralds = Depot {
            input: Some(stack(&host, "minecraft:emerald", 5)),
            filter: None,
        };
        let offers = [offer(
            &host,
            ("minecraft:book", 1),
            Some(("minecraft:emerald", 5)),
            ("minecraft:emerald", 2),
        )];
        let plan = plan(
            &offers,
            &me,
            &[paper, emeralds],
            &empty_outputs(),
            4,
            &|_| 64,
            &Plain,
        )
        .unwrap();
        // Upstream charges the depot holding the cost, never the paper beside it.
        assert_eq!(plan.others, vec![(1, None)]);
    }

    #[test]
    fn the_first_payment_must_match_the_inputs_components() {
        let host = host();
        let mut damaged = stack(&host, "minecraft:book", 1);
        damaged.set_damage(3);
        let me = Depot {
            input: Some(damaged),
            filter: None,
        };
        let offers = [offer(
            &host,
            ("minecraft:book", 1),
            None,
            ("minecraft:paper", 1),
        )];
        // Same item, different components: upstream's isSameItemSameComponents refuses it.
        assert_eq!(plan(&offers, &me, &[], &empty_outputs(), 4, &|_| 64, &Plain), None);
    }

    #[test]
    fn a_filter_takes_only_its_own_item() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:wheat", 30)),
            filter: Some(stack(&host, "minecraft:bread", 1)),
        };
        let offers = [offer(
            &host,
            ("minecraft:wheat", 20),
            None,
            ("minecraft:paper", 3),
        )];
        assert_eq!(plan(&offers, &me, &[], &empty_outputs(), 4, &|_| 64, &Plain), None);
        let offers = [offer(
            &host,
            ("minecraft:wheat", 20),
            None,
            ("minecraft:bread", 6),
        )];
        assert!(plan(&offers, &me, &[], &empty_outputs(), 4, &|_| 64, &Plain).is_some());
    }

    #[test]
    fn a_full_output_or_pending_result_stops_the_trades() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:wheat", 30)),
            filter: None,
        };
        let offers = [offer(
            &host,
            ("minecraft:wheat", 20),
            None,
            ("minecraft:bread", 6),
        )];
        let mut outputs = empty_outputs();
        outputs[3] = Some(stack(&host, "minecraft:bread", 1));
        assert_eq!(
            plan(&offers, &me, &[], &outputs, 4, &|_| 64, &Plain),
            None,
            "outputs wait"
        );

        let mut outputs = empty_outputs();
        outputs[7] = Some(stack(&host, "minecraft:paper", 64));
        assert_eq!(
            plan(&offers, &me, &[], &outputs, 4, &|_| 64, &Plain),
            None,
            "outputs wait"
        );
    }

    #[test]
    fn one_work_cycle_trades_up_to_the_cap() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:wheat", 100)),
            filter: None,
        };
        let offers = [offer(
            &host,
            ("minecraft:wheat", 20),
            None,
            ("minecraft:bread", 6),
        )];
        let plan = plan(&offers, &me, &[], &empty_outputs(), 4, &|_| 64, &Plain).unwrap();
        assert_eq!(plan.trades, 4);
        assert_eq!(plan.input, Some(stack(&host, "minecraft:wheat", 20)));
        assert_eq!(plan.outputs[0], Some(stack(&host, "minecraft:bread", 24)));
        assert_eq!(plan.xp, 20);
    }

    #[test]
    fn a_filter_item_decides_by_its_own_rules() {
        let host = host();
        let me = Depot {
            input: Some(stack(&host, "minecraft:wheat", 40)),
            filter: Some(stack(&host, "minecraft:paper", 1)),
        };
        let offers = [
            offer(&host, ("minecraft:wheat", 20), None, ("minecraft:bread", 6)),
            offer(&host, ("minecraft:wheat", 20), None, ("minecraft:book", 1)),
        ];
        let plan = plan(&offers, &me, &[], &empty_outputs(), 1, &|_| 64, &NoBread(&host)).unwrap();
        assert_eq!(plan.last.unwrap().result, stack(&host, "minecraft:book", 1));
    }

    #[test]
    fn a_plain_filter_tells_components_apart_only_on_the_depot_itself() {
        let host = host();
        let mut worn = stack(&host, "minecraft:book", 1);
        worn.set_damage(3);
        let book = stack(&host, "minecraft:book", 1);
        // `isRequiredItem` on the trading depot, `FilterItemStack.test` on the others.
        assert!(!own_filter_accepts(&Plain, Some(&book), &worn));
        assert!(own_filter_accepts(&Plain, Some(&book), &book));
        assert!(other_filter_accepts(&Plain, Some(&book), &worn));
        assert!(own_filter_accepts(&Plain, None, &worn));
    }

    #[test]
    fn only_filter_items_change_hands() {
        let click = |held, old, creative| {
            let click = filter_click(held, old, creative);
            (click.take_held, click.give_old)
        };
        // An ordinary stack is only copied, so there is nothing to give back or drop.
        assert_eq!(click(false, false, false), (false, false));
        assert_eq!(click(true, false, false), (true, false));
        assert_eq!(click(true, true, false), (true, true));
        assert_eq!(click(false, true, false), (false, true));
        assert_eq!(click(true, true, true), (false, false));
    }

    #[test]
    fn the_input_merges_up_to_a_stack() {
        let host = host();
        let wheat = |n| stack(&host, "minecraft:wheat", n);
        assert_eq!(merge_input(None, &wheat(10), 64), Some((wheat(10), None)));
        assert_eq!(
            merge_input(Some(&wheat(60)), &wheat(10), 64),
            Some((wheat(64), Some(wheat(6))))
        );
        assert_eq!(merge_input(Some(&wheat(64)), &wheat(1), 64), None);
        assert_eq!(
            merge_input(Some(&stack(&host, "minecraft:book", 1)), &wheat(1), 64),
            None
        );
        // An unstackable item goes in one at a time.
        assert_eq!(merge_input(None, &wheat(3), 1), Some((wheat(1), Some(wheat(2)))));
    }

    #[test]
    fn display_links_read_the_trades() {
        assert_eq!(completed_line(false, 0), "No Trade");
        assert_eq!(completed_line(true, 7), "7");
        assert_eq!(products_line(None, 0), "No Trade");
        assert_eq!(products_line(Some("Bread"), 24), "24Bread");
    }
}
