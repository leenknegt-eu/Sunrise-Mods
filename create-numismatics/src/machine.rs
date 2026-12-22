//! What the machine blocks (depositors, vendor, salepoint) share: writing their data, moving
//! the coin bag to a bound account, dropping what they hold, and the shop filter slot.

use crate::account::BankAccount;
use crate::bank;
use crate::coin::Coin;
use crate::items;
use mod_api::{
    BlockEntityRef, Compound, Host, HostTransaction, ItemPlace, ItemResource, ItemStack,
    MenuClickedEvent, MenuRef, MenuSlotBacking, PreRemoveSideEffectsEvent, ServerHost, Tag,
};

/// `old` with `new`'s keys in place of its own. A merge would go into the nested compounds and
/// keep what they no longer list: a coin taken out of the bag would stay in the saved bag.
pub fn written(mut old: Compound, new: Compound) -> Compound {
    for (key, value) in new {
        old.insert(key, value);
    }
    old
}

/// Saves `data` on the block entity and sends it, keeping the keys `data` doesn't have.
pub fn save(host: &mut dyn ServerHost, be: BlockEntityRef, data: Compound) {
    if let Some(old) = be.data(&*host) {
        let _ = be.replace_data(host, written(old, data));
    }
}

/// `getDepositAccount`: the account a card in a machine's card slot sends the bag to. An
/// authorized card names the account its sub-account belongs to.
pub fn deposit_account(card: &ItemStack) -> Option<u128> {
    items::card_account(card).or_else(|| Some(items::authorized_pair(card)?.account_id))
}

/// The end of `lazyTick`: the whole bag goes into the account. False for an empty bag.
pub fn deposit_into(account: &mut BankAccount, bag: &mut [i32; 6]) -> bool {
    let mut moved = false;
    for coin in Coin::ALL {
        let count = std::mem::take(&mut bag[coin.ordinal()]);
        if count > 0 {
            account.deposit_coin(coin, count);
            moved = true;
        }
    }
    moved
}

/// Moves the bag into the account of the card in the machine. False when nothing moved.
pub fn deposit_bag(card: Option<&ItemStack>, bag: &mut [i32; 6]) -> bool {
    if bag.iter().all(|count| *count <= 0) {
        return false;
    }
    let Some(id) = card.and_then(deposit_account) else {
        return false;
    };
    bank::with(|bank| bank.get_mut(id).is_some_and(|account| deposit_into(account, bag)))
}

/// The bag as coin stacks.
pub fn bag_stacks(bag: &[i32; 6]) -> Vec<ItemStack> {
    let mut stacks = Vec::new();
    for coin in Coin::ALL {
        let Some(key) = items::coin_item_key(coin) else {
            continue;
        };
        let mut left = bag[coin.ordinal()].max(0) as u32;
        while left > 0 {
            // Coin items are declared with vanilla's 64 stack size.
            let count = left.min(64);
            stacks.extend(ItemStack::new(key, count));
            left -= count;
        }
    }
    stacks
}

/// `dropContents`' coins and trust list cards, which are saved outside the item slots.
pub fn drop_bag_and_trust_list(event: &mut PreRemoveSideEffectsEvent<'_>, bag: &[i32; 6]) {
    let cards = crate::trust_list::card_stacks(event.entity.nbt());
    for stack in bag_stacks(bag).into_iter().chain(cards) {
        let _ = event.effects.drop_slot(Some(stack));
    }
}

/// Marks a shop whose filter slot holds a copy. Without it the slot holds a stack a player put
/// in, as the port saved it before, which upstream calls the legacy filter slot.
const FILTER_COPY: &str = "FilterIsCopy";

/// `isFilterSlotLegacy`: the filter is a real stack, to be taken out and dropped.
pub fn filter_is_real(data: &Compound, filter: Option<&ItemStack>) -> bool {
    filter.is_some() && !matches!(data.get(&FILTER_COPY.into()), Some(Tag::Byte(1)))
}

/// What a click on the filter slot copies into it (`VendorMenu.clicked`,
/// `SalepointConfigMenu.clicked`): `None` leaves the click to the game, `Some(None)` empties
/// the slot. A number key copies that stack, any other click the one on the cursor.
pub fn filter_click(
    host: &mut dyn ServerHost,
    menu: MenuRef,
    event: &MenuClickedEvent<'_>,
) -> Option<Option<ItemStack>> {
    const SWAP: i32 = 2;
    const CLONE: i32 = 3;
    match event.mode {
        CLONE => None,
        SWAP => {
            let place = ItemPlace::PlayerSlot {
                player: event.uuid,
                slot: event.button,
            };
            Some(place.with_stack(host, |stack| stack.project()).flatten())
        }
        _ => Some(menu.carried(&*host).flatten()),
    }
}

/// The player inventory stack a shift-click in a machine's menu moves (`quickMoveStack`).
pub fn shifted_stack(
    host: &dyn Host,
    menu: MenuRef,
    event: &MenuClickedEvent<'_>,
) -> Option<(ItemPlace, ItemStack)> {
    const QUICK_MOVE: i32 = 1;
    let slot = usize::try_from(event.slot).ok()?;
    if event.mode != QUICK_MOVE {
        return None;
    }
    let MenuSlotBacking::Player(index) = menu.slot_backing(host, slot)? else {
        return None;
    };
    let place = ItemPlace::PlayerSlot {
        player: event.uuid,
        slot: index as i32,
    };
    Some((place, menu.slot(host, slot)??))
}

/// Moves a shift-clicked coin stack into the bag. False when it stays where it was.
pub fn shift_coins(
    host: &mut dyn ServerHost,
    place: &ItemPlace,
    stack: &ItemStack,
    bag: &mut [i32; 6],
) -> bool {
    let Some(coin) = items::coin_of(&*host, stack) else {
        return false;
    };
    let mut moved = 0;
    let _ = host.transaction(|host, tx| -> Result<(), ()> {
        moved = place
            .extract(host, tx, &ItemResource::of(stack), stack.count())
            .map_err(drop)?;
        Ok(())
    });
    bag[coin.ordinal()] = bag[coin.ordinal()].saturating_add(moved as i32);
    moved > 0
}

/// Puts a copy in the filter slot.
pub fn set_filter_copy(
    host: &mut dyn ServerHost,
    be: BlockEntityRef,
    slot: u32,
    filter: Option<ItemStack>,
) {
    let done = host
        .transaction(|host, tx| be.set_item_slot(host, tx, slot, filter))
        .is_ok();
    if done {
        save(host, be, Compound::from([(FILTER_COPY.into(), Tag::Byte(1))]));
    }
}

/// Whether a stack is one of Create's filter items (`instanceof FilterItem`).
pub fn is_filter_item(host: &dyn Host, stack: &ItemStack) -> bool {
    #[cfg(not(test))]
    return create::api::filter::is_filter_stack(host, stack);
    #[cfg(test)]
    return stack.item().id(host) == Some("create:filter");
}

/// `VendorBlockEntity.matchesFilterItem(ItemStack, ItemStack)`: the same item with the same
/// components, an anvil's repair cost aside.
pub fn same_goods(filter: &ItemStack, other: &ItemStack) -> bool {
    let unworked = |stack: &ItemStack| {
        let mut stack = stack.clone();
        stack.remove(&items::IntComponent("minecraft:repair_cost"));
        stack
    };
    unworked(filter).is_stackable_with(&unworked(other))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::AccountType;
    use crate::items::{IntComponent, UuidComponent};
    use mod_api::Identifier;
    use mod_api::prelude::ItemsHost;
    use mod_api::testing::FakeHost;

    fn stack(id: &str) -> ItemStack {
        let mut host = FakeHost::new();
        let ids = ["minecraft:bread", "minecraft:paper"].map(|id| Identifier::parse(id).unwrap());
        host.registries.resolve_items(ids.to_vec()).unwrap();
        let id = Identifier::parse(id).unwrap();
        ItemStack::new(host.item_key(&id).unwrap(), 1).unwrap()
    }

    #[test]
    fn coins_taken_out_leave_the_saved_bag() {
        let bag = |entries: &[(&str, i32)]| {
            let bag: Compound = entries
                .iter()
                .map(|(coin, count)| ((*coin).into(), Tag::Int(*count)))
                .collect();
            Compound::from([("Inventory".into(), Tag::Compound(bag))])
        };
        let mut old = bag(&[("spur", 5), ("cog", 2)]);
        old.insert("Items".into(), Tag::List(Vec::new()));
        let new = written(old, bag(&[("cog", 2)]));
        let expected = bag(&[("cog", 2)]);
        assert_eq!(new.get(&"Inventory".into()), expected.get(&"Inventory".into()));
        assert!(new.contains_key(&"Items".into()), "other keys stay");
    }

    #[test]
    fn a_bag_goes_into_the_account_of_either_card() {
        let mut card = stack("minecraft:paper");
        assert_eq!(deposit_account(&card), None, "unbound");
        card.set(&UuidComponent(items::CARD_ACCOUNT_ID), 7).unwrap();
        assert_eq!(deposit_account(&card), Some(7));
        let mut authorized = stack("minecraft:paper");
        let pair = items::AuthorizationPair {
            account_id: 9,
            authorization_id: 3,
        };
        authorized.set(&items::AuthorizationPairComponent, pair).unwrap();
        assert_eq!(deposit_account(&authorized), Some(9));

        let mut account = BankAccount::new(9, AccountType::Player);
        let mut bag = [3, 1, 0, 0, 0, 0];
        assert!(deposit_into(&mut account, &mut bag));
        assert_eq!((account.balance(), bag), (11, [0; 6]));
        assert!(!deposit_into(&mut account, &mut bag));
    }

    #[test]
    fn a_filter_is_real_until_a_copy_replaces_it() {
        let bread = stack("minecraft:bread");
        let old = Compound::new();
        assert!(filter_is_real(&old, Some(&bread)), "an old world's filter");
        assert!(!filter_is_real(&old, None));
        let copied = Compound::from([(FILTER_COPY.into(), Tag::Byte(1))]);
        assert!(!filter_is_real(&copied, Some(&bread)));
    }

    #[test]
    fn goods_match_by_components_but_not_repair_cost() {
        let plain = stack("minecraft:paper");
        let mut repaired = plain.clone();
        repaired.set(&IntComponent("minecraft:repair_cost"), 3).unwrap();
        assert!(same_goods(&plain, &repaired));
        let mut worn = plain.clone();
        worn.set(&IntComponent("minecraft:damage"), 3).unwrap();
        assert!(!same_goods(&plain, &worn));
        assert!(!same_goods(&plain, &stack("minecraft:bread")));
    }
}
