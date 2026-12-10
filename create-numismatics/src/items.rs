//! The mod's items and the components they carry, ported from upstream's
//! `NumismaticsItems`, `NumismaticsDataComponents`, `CoinItem`, `CardItem`,
//! `IDCardItem` and `AuthorizedCardItem`.

use crate::coin::Coin;
use mod_api::{
    ClientHost, Component, Host, HostSide, InteractionResult, ItemStack, Registrar, Tag, Text,
    TooltipEvent, UseItemEvent,
};

/// Upstream's data component ids.
pub const COIN_DISPLAYED_COUNT: &str = "numismatics:coin_displayed_count";
pub const CARD_ACCOUNT_ID: &str = "numismatics:card_account_id";
pub const ID_CARD_UUID: &str = "numismatics:id_card_uuid";
pub const AUTHORIZATION_PAIR: &str = "numismatics:authorization_pair";
pub const SALEPOINT_SELECTED_POS: &str = "numismatics:salepoint_selected_pos";

/// `DyeColor.values()` in Java order, which is the order the dyed item lists
/// register and show their items in.
pub const DYE_COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

/// A UUID component, as Java's `UUIDUtil.CODEC` stores it: an int array.
pub struct UuidComponent(pub &'static str);

impl Component for UuidComponent {
    type Value = u128;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<u128> {
        crate::account::tag_uuid(value)
    }

    fn encode(&self, value: u128) -> Tag {
        crate::account::uuid_tag(value)
    }
}

/// An integer component.
pub struct IntComponent(pub &'static str);

impl Component for IntComponent {
    type Value = i32;

    fn id(&self) -> &str {
        self.0
    }

    fn decode(&self, value: &Tag) -> Option<i32> {
        match value {
            Tag::Int(v) => Some(*v),
            _ => None,
        }
    }

    fn encode(&self, value: i32) -> Tag {
        Tag::Int(value)
    }
}

/// Upstream's `AuthorizedCardItem.AuthorizationPair`, the account and
/// sub-account a card is bound to. Its codec names the fields `AccountID` and
/// `AuthorizationID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AuthorizationPair {
    pub account_id: u128,
    pub authorization_id: u128,
}

pub struct AuthorizationPairComponent;

impl Component for AuthorizationPairComponent {
    type Value = AuthorizationPair;

    fn id(&self) -> &str {
        AUTHORIZATION_PAIR
    }

    fn decode(&self, value: &Tag) -> Option<AuthorizationPair> {
        let Tag::Compound(tag) = value else {
            return None;
        };
        let account_id = tag.get(&"AccountID".into()).and_then(crate::account::tag_uuid)?;
        let authorization_id = tag
            .get(&"AuthorizationID".into())
            .and_then(crate::account::tag_uuid)?;
        Some(AuthorizationPair {
            account_id,
            authorization_id,
        })
    }

    fn encode(&self, value: AuthorizationPair) -> Tag {
        let mut tag = mod_api::Compound::new();
        tag.insert(
            "AccountID".into(),
            crate::account::uuid_tag(value.account_id),
        );
        tag.insert(
            "AuthorizationID".into(),
            crate::account::uuid_tag(value.authorization_id),
        );
        Tag::Compound(tag)
    }
}

/// Reads the card's bound account, if it is bound.
pub fn card_account(stack: &ItemStack) -> Option<u128> {
    stack.get(&UuidComponent(CARD_ACCOUNT_ID))
}

/// Reads the ID card's bound player UUID, if it is bound.
pub fn id_card_owner(stack: &ItemStack) -> Option<u128> {
    stack.get(&UuidComponent(ID_CARD_UUID))
}

/// Reads the authorized card's bound pair, if it is bound.
pub fn authorized_pair(stack: &ItemStack) -> Option<AuthorizationPair> {
    stack.get(&AuthorizationPairComponent)
}

/// Reads a coin item's denomination by its item id.
pub fn coin_of(host: &dyn Host, stack: &ItemStack) -> Option<Coin> {
    let id = stack.item().id(host)?;
    Coin::ALL
        .into_iter()
        .find(|coin| coin.item_id() == id)
}

/// How many coins a coin stack shows (`COIN_DISPLAYED_COUNT`).
pub fn displayed_count(stack: &ItemStack) -> i32 {
    stack.get(&IntComponent(COIN_DISPLAYED_COUNT)).unwrap_or(0)
}

/// Upstream's `CoinItem.setDisplayedCount`.
#[allow(dead_code)] // Used by unported machine menus.
pub fn set_displayed_count(stack: &mut ItemStack, amount: i32) {
    let _ = stack.set(&IntComponent(COIN_DISPLAYED_COUNT), amount);
}

/// Upstream's `CoinItem.clearDisplayedCount`.
#[allow(dead_code)] // Used by unported machine menus.
pub fn clear_displayed_count(stack: &mut ItemStack) {
    stack.remove(&IntComponent(COIN_DISPLAYED_COUNT));
}

static COIN_KEYS: std::sync::OnceLock<[Option<mod_api::ItemKey>; 6]> = std::sync::OnceLock::new();

/// The registered item of a denomination, once content has loaded.
pub fn coin_item_key(coin: Coin) -> Option<mod_api::ItemKey> {
    COIN_KEYS.get().and_then(|keys| keys[coin.ordinal()])
}

/// Registers a part on every item, by id.
pub fn register(r: &mut dyn Registrar) {
    let _ = COIN_KEYS.set(
        Coin::ALL
            .map(|coin| mod_api::Identifier::parse(coin.item_id()).ok().map(|id| r.item_key(id.as_str()))),
    );
    for coin in Coin::ALL {
        let key = r.item_key(coin.item_id());
        r.item_part(key, CoinPart { coin });
    }
    for color in DYE_COLORS {
        let card = r.item_key(&format!("numismatics:{color}_card"));
        r.item_part(card, CardPart { color });
        let id_card = r.item_key(&format!("numismatics:{color}_id_card"));
        r.item_part(id_card, IdCardPart { color });
        let authorized = r.item_key(&format!("numismatics:{color}_authorized_card"));
        r.item_part(authorized, AuthorizedCardPart { color });
    }
}

struct CoinPart {
    coin: Coin,
}

#[mod_api::sunrise_part]
impl mod_api::ItemPart for CoinPart {
    /// `CoinItem.appendHoverText`: the coin's value, relative to the reference
    /// coin, and a gold line for a displayed count.
    fn tooltip(&self, host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let reference = crate::config::reference_coin();
        let coin = self.coin;
        let line = if coin.value() < reference.value() {
            Text::translate(
                "item.numismatics.coin.tooltip.value.basic",
                vec![Text::literal(coin.value().to_string())],
            )
        } else {
            let relative = coin.value() / reference.value();
            Text::translate(
                "item.numismatics.coin.tooltip.value",
                vec![
                    Text::literal(relative.to_string()),
                    Text::translate(reference.translation_key(), Vec::new()),
                    Text::literal(coin.value().to_string()),
                ],
            )
        };
        let _ = event.lines.push((line, u32::MAX));

        let displayed = displayed_count(event.stack);
        if displayed > 0 {
            let key = if displayed == 1 {
                coin.translation_key()
            } else {
                format!("{}.plural", coin.translation_key())
            };
            let line = Text::translate(
                "item.numismatics.coin.tooltip.count",
                vec![
                    Text::literal(crate::util::format_int(displayed)),
                    Text::translate(key, Vec::new()),
                ],
            );
            // ChatFormatting.GOLD is 0xFFAA00.
            let _ = event.lines.push((line, 0xFFFFAA00));
        }
        let _ = host;
    }
}

/// The two tooltip lines a card shows: bound (to a name when known) or blank.
/// The line a card shows: bound (to a name when known) or blank, in green.
fn card_tooltip_line(bound: bool, bound_to: Option<&str>) -> (Text, u32) {
    let line = match (bound, bound_to) {
        (true, Some(name)) => Text::translate(
            "item.numismatics.card.tooltip.bound.to",
            vec![Text::literal(name.to_owned())],
        ),
        (true, None) => Text::translate("item.numismatics.card.tooltip.bound", Vec::new()),
        (false, _) => Text::translate("item.numismatics.card.tooltip.blank", Vec::new()),
    };
    // ChatFormatting.GREEN.
    (line, 0xFFFF55FF)
}

struct CardPart {
    #[allow(dead_code)]
    color: &'static str,
}

#[mod_api::sunrise_part]
impl mod_api::ItemPart for CardPart {
    /// `CardItem.appendHoverText`.
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let bound = card_account(event.stack);
        let _ = event.lines.push(card_tooltip_line(bound.is_some(), None));
    }

    /// `CardItem.use`: binds the card to the using player, and a sneaking use
    /// clears it.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let bound = card_account(event.stack).is_some();
        let sneaking = match &host {
            HostSide::Server(host) => host
                .player(event.player)
                .and_then(|player| player.entity().is_shift_key_down(&**host))
                == Some(true),
            HostSide::Client(host) => host
                .local_player()
                .and_then(|player| player.entity().is_shift_key_down(&**host))
                == Some(true),
        };
        if bound && !sneaking {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        let mut stack = event.stack.clone();
        if bound {
            stack.remove(&UuidComponent(CARD_ACCOUNT_ID));
            let _ = player.action_bar(
                host,
                Text::translate("item.numismatics.id_card.tooltip.cleared", Vec::new()),
            );
        } else {
            let uuid = player.entity().uuid(host)?;
            let _ = stack.set(&UuidComponent(CARD_ACCOUNT_ID), uuid);
            let _ = player.action_bar(
                host,
                Text::translate("item.numismatics.id_card.tooltip.bound", Vec::new()),
            );
        }
        let living = host.living(player.entity())?;
        let _ = living.set_hand_item(host, event.hand, Some(stack));
        Some(InteractionResult::Success)
    }
}

struct IdCardPart {
    #[allow(dead_code)]
    color: &'static str,
}

#[mod_api::sunrise_part]
impl mod_api::ItemPart for IdCardPart {
    /// `IDCardItem.appendHoverText`.
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let bound = id_card_owner(event.stack);
        let _ = event.lines.push(card_tooltip_line(bound.is_some(), None));
    }

    /// `IDCardItem.use`: binds to the player, or clears when sneaking; an
    /// already bound card used without sneaking refuses.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let bound = id_card_owner(event.stack).is_some();
        if let HostSide::Client(_) = host {
            return Some(InteractionResult::Success);
        }
        let sneaking = match &host {
            HostSide::Server(host) => host
                .player(event.player)
                .and_then(|player| player.entity().is_shift_key_down(&**host))
                == Some(true),
            HostSide::Client(host) => host
                .local_player()
                .and_then(|player| player.entity().is_shift_key_down(&**host))
                == Some(true),
        };
        if bound && !sneaking {
            // Upstream tells the player the card is already bound.
            let HostSide::Server(host) = host else {
                return Some(InteractionResult::Success);
            };
            if let Some(player) = host.player(event.player) {
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "item.numismatics.id_card.tooltip.already_bound",
                        Vec::new(),
                    ),
                );
            }
            return None;
        }
        if !bound && sneaking {
            return None;
        }
        let HostSide::Server(host) = host else {
            return Some(InteractionResult::Success);
        };
        let player = host.player(event.player)?;
        let mut stack = event.stack.clone();
        if bound {
            stack.remove(&UuidComponent(ID_CARD_UUID));
            let _ = player.action_bar(
                host,
                Text::translate("item.numismatics.id_card.tooltip.cleared", Vec::new()),
            );
        } else {
            let uuid = player.entity().uuid(host)?;
            let _ = stack.set(&UuidComponent(ID_CARD_UUID), uuid);
            let _ = player.action_bar(
                host,
                Text::translate("item.numismatics.id_card.tooltip.bound", Vec::new()),
            );
        }
        let living = host.living(player.entity())?;
        let _ = living.set_hand_item(host, event.hand, Some(stack));
        Some(InteractionResult::Success)
    }
}

struct AuthorizedCardPart {
    #[allow(dead_code)]
    color: &'static str,
}

#[mod_api::sunrise_part]
impl mod_api::ItemPart for AuthorizedCardPart {
    /// `AuthorizedCardItem.appendHoverText`: the bound account, then the
    /// sub-account's label.
    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let pair = authorized_pair(event.stack);
        let _ = event.lines.push(card_tooltip_line(pair.is_some(), None));
        if pair.is_some() {
            let line = Text::translate(
                "item.numismatics.authorized_card.tooltip.bound.no_label",
                Vec::new(),
            );
            let _ = event.lines.push((line, 0xFFFF55FF));
        }
    }

    /// `AuthorizedCardItem.use`: a bound card clears when sneaking; an
    /// unbound one points at the bank terminal.
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let bound = authorized_pair(event.stack).is_some();
        let sneaking = match &host {
            HostSide::Server(host) => host
                .player(event.player)
                .and_then(|player| player.entity().is_shift_key_down(&**host))
                == Some(true),
            HostSide::Client(host) => host
                .local_player()
                .and_then(|player| player.entity().is_shift_key_down(&**host))
                == Some(true),
        };
        if bound {
            if !sneaking {
                return None;
            }
            let HostSide::Server(host) = host else {
                return Some(InteractionResult::Success);
            };
            let player = host.player(event.player)?;
            let mut stack = event.stack.clone();
            stack.remove(&AuthorizationPairComponent);
            let _ = player.action_bar(
                host,
                Text::translate("item.numismatics.id_card.tooltip.cleared", Vec::new()),
            );
            let living = host.living(player.entity())?;
            let _ = living.set_hand_item(host, event.hand, Some(stack));
            Some(InteractionResult::Success)
        } else {
            if let HostSide::Server(host) = host
                && let Some(player) = host.player(event.player)
            {
                let _ = player.action_bar(
                    host,
                    Text::translate(
                        "item.numismatics.authorized_card.tooltip.hold_shift",
                        Vec::new(),
                    ),
                );
            }
            Some(InteractionResult::Success)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixteen_colors_in_java_order() {
        assert_eq!(DYE_COLORS.len(), 16);
        assert_eq!(DYE_COLORS[0], "white");
        assert_eq!(DYE_COLORS[15], "black");
    }

    #[test]
    fn a_uuid_component_round_trips() {
        let component = UuidComponent(CARD_ACCOUNT_ID);
        let id = 0x1234_5678_9abc_def0_1122_3344_5566_7788u128;
        assert_eq!(component.decode(&component.encode(id)), Some(id));
        assert_eq!(component.decode(&Tag::Int(1)), None);
    }

    #[test]
    fn an_authorization_pair_round_trips() {
        let pair = AuthorizationPair {
            account_id: 7,
            authorization_id: 9,
        };
        let tag = AuthorizationPairComponent.encode(pair);
        assert_eq!(AuthorizationPairComponent.decode(&tag), Some(pair));
        assert_eq!(AuthorizationPairComponent.decode(&Tag::Int(1)), None);
        // A compound missing one UUID is refused.
        let mut partial = mod_api::Compound::new();
        partial.insert("AccountID".into(), crate::account::uuid_tag(1));
        assert_eq!(
            AuthorizationPairComponent.decode(&Tag::Compound(partial)),
            None
        );
    }

    #[test]
    fn an_int_component_round_trips() {
        let component = IntComponent(COIN_DISPLAYED_COUNT);
        assert_eq!(component.decode(&component.encode(12)), Some(12));
        assert_eq!(component.decode(&Tag::String("12".into())), None);
    }

    #[test]
    fn coin_item_ids_are_the_upstream_ones() {
        let ids: Vec<&str> = Coin::ALL.iter().map(|c| c.item_id()).collect();
        assert_eq!(
            ids,
            vec![
                "numismatics:spur",
                "numismatics:bevel",
                "numismatics:sprocket",
                "numismatics:cog",
                "numismatics:crown",
                "numismatics:sun",
            ]
        );
    }
}
